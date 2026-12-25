//! What stands in a scene, as two trees that a shader takes rays down.
//!
//! One tree holds what rests and is made once. The other holds what moves and is made again
//! whenever one of them has moved. A level of thousands of pieces then costs nothing more while a
//! door opens in it, and a crowd costs its own number, wherever it is.

use std::collections::{HashMap, HashSet};

use bytemuck::cast_slice;
use glam::{Affine3A, Mat4};

use super::super::RayMotion;
use super::shape::{Form, RayShape};
use super::tree::{self, Bounds, Tree};
use crate::records::{RayNode, RayThing};

/// Pictures after which a thing that moved counts as at rest again.
const SETTLED: u32 = 60;
/// The least change that what rests is worth a new tree for, beside an eighth of all there is.
const MANY: usize = 64;
/// A thing's kind, whether it is a sheet and whether it is a lamp's body, in its flags above the rays
/// that see it.
const TURNED: u32 = 1 << 8;
const MESH: u32 = 2 << 8;
const SHEET: u32 = 1 << 10;
const LAMP: u32 = 1 << 11;

/// What a ray that meets a thing learns of its surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub(super) color: [f32; 3],
    pub(super) emission: [f32; 3],
    /// What it gives off is the light of a lamp in there.
    pub(super) lamp: bool,
    /// Which rays see it, as the instance masks of a hardware structure say.
    pub(super) mask: u8,
    pub(super) motion: RayMotion,
}

impl Look {
    fn flags(self) -> u32 {
        u32::from(self.mask) | if self.lamp { LAMP } else { 0 } | self.motion.flags()
    }
}

/// What a ray finds in one place.
struct Thing {
    shape: RayShape,
    to_world: Affine3A,
    look: Look,
}

impl Thing {
    fn record(&self, to_shape: Affine3A, address: [u32; 2]) -> RayThing {
        let shape = self.shape.shape();
        let (kind, profile) = match shape.form {
            Form::Box => (0, [0.0; 3]),
            Form::Turned(profile) => (TURNED, profile),
            Form::Mesh(_) => (MESH, [0.0; 3]),
        };
        let rows = Mat4::from(to_shape).transpose().to_cols_array_2d();
        RayThing {
            to_shape: [rows[0], rows[1], rows[2]],
            color: self.look.color,
            shape: address[0],
            emission: self.look.emission,
            flags: self.look.flags() | kind | if shape.sheet { SHEET } else { 0 },
            profile,
            triangles: address[1],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// At this leaf of what rests, or at none for a thing squashed flat, which stops no ray.
    Resting(Option<u32>),
    Moving,
}

struct Known {
    thing: Thing,
    /// Where its mesh's nodes and triangles start, or none if the device has no room for them.
    address: Option<[u32; 2]>,
    place: Place,
    /// The pictures it was last offered in and last moved in. The second is none for one that has
    /// not moved since it came.
    offered: u32,
    moved: Option<u32>,
}

impl Known {
    fn is_quiet(&self, picture: u32) -> bool {
        self.moved
            .is_none_or(|moved| picture.wrapping_sub(moved) >= SETTLED)
    }
}

/// One of the two trees, with the things at its leaves in the leaves' order.
#[derive(Default)]
struct Side {
    nodes: Vec<RayNode>,
    things: Vec<RayThing>,
    bounds: Option<Bounds>,
}

impl Side {
    /// Make the tree again over the things of these keys, and answer whose each leaf is.
    fn make(&mut self, known: &[Option<Known>], keys: &[u32]) -> Vec<u32> {
        let mut placed = Vec::with_capacity(keys.len());
        let mut boxes = Vec::with_capacity(keys.len());
        for &key in keys {
            let Some(known) = &known[key as usize] else {
                continue;
            };
            let at = known.thing.shape.place(known.thing.to_world);
            if let Some(((to_shape, bounds), address)) = at.zip(known.address) {
                placed.push((key, known.thing.record(to_shape, address)));
                boxes.push(bounds);
            }
        }
        let Tree { nodes, order } = tree::grow(&boxes, 1);
        self.nodes = nodes;
        self.bounds = boxes.into_iter().reduce(Bounds::with);
        let leaves = order.iter().map(|&item| placed[item as usize]);
        self.things = leaves.clone().map(|(_, thing)| thing).collect();
        leaves.map(|(key, _)| key).collect()
    }
}

/// The meshes that things of the scene are made of, each in one place however many share it.
struct Meshes {
    held: HashMap<u64, (RayShape, Option<[u32; 2]>)>,
    /// Nodes and triangles held, how many there is room for, and how many the device can hold.
    used: [u32; 2],
    room: [u32; 2],
    most: [u32; 2],
}

impl Meshes {
    fn new(most: [u32; 2]) -> Self {
        Self {
            held: HashMap::new(),
            used: [0; 2],
            room: [0; 2],
            most,
        }
    }

    /// Where a shape's nodes and triangles start. A new one goes after the rest, past the room
    /// there is if need be, and has no place where the device can hold no more.
    fn address(&mut self, shape: &RayShape) -> Option<[u32; 2]> {
        let Form::Mesh(mesh) = &shape.shape().form else {
            return Some([0; 2]);
        };
        self.held
            .entry(shape.id())
            .or_insert_with(|| {
                let start = self.used;
                let end = [
                    start[0].saturating_add(count(mesh.nodes.len())),
                    start[1].saturating_add(count(mesh.triangles.len())),
                ];
                let fits = end[0] <= self.most[0] && end[1] <= self.most[1];
                if fits {
                    self.used = end;
                }
                (shape.clone(), fits.then_some(start))
            })
            .1
    }

    fn overflows(&self) -> bool {
        (0..2).any(|at| self.used[at] > self.room[at])
    }

    /// Whether a mesh that got no place would have one beside those in use, once the others are forgotten.
    fn has_room_for_one_more(&self, known: &[Option<Known>]) -> bool {
        if self.held.values().all(|(_, address)| address.is_some()) {
            return false;
        }
        let sizes = |placed: bool| {
            let known = known.iter().flatten();
            let meshes = known.filter(move |known| known.address.is_some() == placed);
            let mut seen = HashSet::new();
            meshes.filter_map(move |known| {
                let shape = &known.thing.shape;
                let Form::Mesh(mesh) = &shape.shape().form else {
                    return None;
                };
                seen.insert(shape.id())
                    .then(|| [count(mesh.nodes.len()), count(mesh.triangles.len())])
            })
        };
        let used = sizes(true).fold([0_u32; 2], |used, size| {
            std::array::from_fn(|at| used[at].saturating_add(size[at]))
        });
        sizes(false).any(|size| (0..2).all(|at| used[at].saturating_add(size[at]) <= self.most[at]))
    }

    /// Forget the meshes no thing is made of, close the gaps and make room to grow.
    fn pack(&mut self, known: &mut [Option<Known>]) {
        *self = Self::new(self.most);
        // Whoever has a place keeps one.
        for placed in [true, false] {
            for known in known.iter_mut().flatten() {
                if known.address.is_some() == placed {
                    known.address = self.address(&known.thing.shape);
                }
            }
        }
        self.room = std::array::from_fn(|at| {
            let used = self.used[at];
            (used + used / 4).next_power_of_two().min(self.most[at])
        });
    }
}

/// What a picture changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Changes {
    /// The meshes have moved, and with them everything else.
    meshes: bool,
    /// Meshes that came and fit where there was room.
    came: Vec<u64>,
    /// What rests has a new tree, so what moves has one too.
    resting: bool,
    moving: bool,
    /// Leaves of the tree of what rests that look different or hold nothing now.
    patched: Vec<u32>,
}

impl Changes {
    /// All of it, for a device that holds nothing yet.
    pub(super) fn everything() -> Self {
        Self {
            meshes: true,
            resting: true,
            moving: true,
            ..Self::default()
        }
    }
}

/// The three arrays that the device holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Array {
    Nodes,
    Things,
    Triangles,
}

/// Everything in the scene that a ray may meet.
pub(super) struct Things {
    known: Vec<Option<Known>>,
    held: usize,
    picture: u32,
    /// Things offered in this picture so far.
    offered: usize,
    resting: Side,
    moving: Side,
    /// Leaves of what rests that nothing is at any more.
    left: usize,
    meshes: Meshes,
    changes: Changes,
}

impl Things {
    /// Nothing yet, for a device that can hold this many nodes and triangles of meshes.
    pub(super) fn new(most: [u32; 2]) -> Self {
        Self {
            known: Vec::new(),
            held: 0,
            picture: 0,
            offered: 0,
            resting: Side::default(),
            moving: Side::default(),
            left: 0,
            meshes: Meshes::new(most),
            changes: Changes::default(),
        }
    }

    /// Offer what stands in the scene in this picture. `key` names a thing from picture to picture.
    pub(super) fn offer(&mut self, key: usize, shape: &RayShape, to_world: Affine3A, look: Look) {
        self.offered += 1;
        if self.known.len() <= key {
            self.known.resize_with(key + 1, || None);
        }
        let picture = self.picture;
        let Some(known) = &mut self.known[key] else {
            let meshes = self.meshes.held.len();
            let address = self.meshes.address(shape);
            if self.meshes.held.len() > meshes {
                self.changes.came.push(shape.id());
            }
            self.known[key] = Some(Known {
                thing: Thing {
                    shape: shape.clone(),
                    to_world,
                    look,
                },
                address,
                place: Place::Moving,
                offered: picture,
                moved: None,
            });
            self.held += 1;
            self.changes.moving = true;
            return;
        };
        known.offered = picture;
        let thing = &mut known.thing;
        let stays = thing.shape == *shape && thing.to_world == to_world;
        if stays && thing.look == look {
            return;
        }
        if thing.shape != *shape {
            let meshes = self.meshes.held.len();
            known.address = self.meshes.address(shape);
            if self.meshes.held.len() > meshes {
                self.changes.came.push(shape.id());
            }
            thing.shape = shape.clone();
        }
        (thing.to_world, thing.look) = (to_world, look);
        if !stays {
            known.moved = Some(picture);
        }
        match known.place {
            Place::Resting(leaf) if stays => {
                if let Some(leaf) = leaf {
                    let record = &mut self.resting.things[leaf as usize];
                    (record.color, record.emission) = (look.color, look.emission);
                    record.flags = record.flags & !(0xff | RayMotion::MASK | LAMP) | look.flags();
                    self.changes.patched.push(leaf);
                }
            }
            Place::Resting(leaf) => {
                known.place = Place::Moving;
                self.leave(leaf);
                self.changes.moving = true;
            }
            Place::Moving => self.changes.moving = true,
        }
    }

    /// Let rays pass a leaf that nothing is at now.
    fn leave(&mut self, leaf: Option<u32>) {
        if let Some(leaf) = leaf {
            self.resting.things[leaf as usize].flags = 0;
            self.left += 1;
            self.changes.patched.push(leaf);
        }
    }

    /// Close the picture: whatever was not offered in it is gone.
    pub(super) fn finish(&mut self) -> Changes {
        let (picture, held) = (self.picture, self.held);
        if self.offered != held {
            for key in 0..self.known.len() {
                let Some(gone) = self.known[key].take_if(|known| known.offered != picture) else {
                    continue;
                };
                self.held -= 1;
                match gone.place {
                    Place::Resting(leaf) => self.leave(leaf),
                    Place::Moving => self.changes.moving = true,
                }
            }
        }
        let changed = self.offered != held || !self.changes.came.is_empty();
        if self.meshes.overflows() || changed && self.meshes.has_room_for_one_more(&self.known) {
            self.meshes.pack(&mut self.known);
            self.changes = Changes::everything();
        }
        if self.changes.moving || !self.changes.patched.is_empty() {
            self.arrange(picture);
        }
        self.picture = picture.wrapping_add(1);
        self.offered = 0;
        std::mem::take(&mut self.changes)
    }

    /// Make the trees again that this picture made untrue.
    fn arrange(&mut self, picture: u32) {
        let mut movers: Vec<u32> = (0..)
            .zip(&self.known)
            .filter(|(_, known)| {
                known
                    .as_ref()
                    .is_some_and(|known| known.place == Place::Moving)
            })
            .map(|(key, _)| key)
            .collect();
        let quiet =
            |known: &Option<Known>| known.as_ref().is_some_and(|known| known.is_quiet(picture));
        let settled = movers
            .iter()
            .filter(|&&key| quiet(&self.known[key as usize]))
            .count();
        let worth = MANY.max(self.held / 8);
        // The first things of a scene rest until they move.
        if self.changes.resting
            || settled >= worth
            || self.left >= worth
            || self.resting.things.is_empty() && settled > 0
        {
            let resting: Vec<u32> = (0..)
                .zip(&self.known)
                .filter(|(_, known)| quiet(known))
                .map(|(key, _)| key)
                .collect();
            movers.retain(|&key| !quiet(&self.known[key as usize]));
            let leaves = self.resting.make(&self.known, &resting);
            let placed = (resting.into_iter().map(|key| (key, None)))
                .chain(leaves.into_iter().zip((0..).map(Some)));
            for (key, leaf) in placed {
                if let Some(known) = &mut self.known[key as usize] {
                    known.place = Place::Resting(leaf);
                }
            }
            self.left = 0;
            self.changes.resting = true;
            self.changes.moving = true;
            self.changes.patched.clear();
        }
        if self.changes.moving {
            self.moving.make(&self.known, &movers);
        }
    }

    /// The node that every ray starts from. The trees come after the meshes and their room.
    pub(super) fn root(&self) -> u32 {
        self.meshes.room[0]
    }

    /// How many of each array there are.
    pub(super) fn lengths(&self) -> [usize; 3] {
        [
            self.root() as usize + 1 + self.resting.nodes.len() + self.moving.nodes.len(),
            self.resting.things.len() + self.moving.things.len(),
            self.meshes.room[1] as usize,
        ]
    }

    /// Hand what a picture changed to `write`: the array, the first that is new, and the bytes.
    pub(super) fn send(&self, changes: &Changes, mut write: impl FnMut(Array, usize, &[u8])) {
        let mut mesh = |(shape, start): &(RayShape, Option<[u32; 2]>)| {
            if let (Form::Mesh(mesh), Some([nodes, triangles])) = (&shape.shape().form, start) {
                write(Array::Nodes, *nodes as usize, cast_slice(&mesh.nodes));
                write(
                    Array::Triangles,
                    *triangles as usize,
                    cast_slice(&mesh.triangles),
                );
            }
        };
        if changes.meshes {
            self.meshes.held.values().for_each(&mut mesh);
        } else {
            let came = changes
                .came
                .iter()
                .filter_map(|id| self.meshes.held.get(id));
            came.for_each(&mut mesh);
        }
        let start = self.root() + 1;
        let moving = start + count(self.resting.nodes.len());
        if changes.resting {
            let nodes = placed(&self.resting, start, 0);
            write(Array::Nodes, start as usize, cast_slice(&nodes));
            write(Array::Things, 0, cast_slice(&self.resting.things));
        } else {
            let mut leaves = changes.patched.clone();
            leaves.sort_unstable();
            leaves.dedup();
            for run in leaves.chunk_by(|a, b| a + 1 == *b) {
                let first = run[0] as usize;
                let things = &self.resting.things[first..first + run.len()];
                write(Array::Things, first, cast_slice(things));
            }
        }
        if changes.moving {
            let rested = self.resting.things.len();
            let nodes = placed(&self.moving, moving, count(rested));
            write(Array::Nodes, moving as usize, cast_slice(&nodes));
            write(Array::Things, rested, cast_slice(&self.moving.things));
            let root = RayNode {
                branches: [(&self.resting, start), (&self.moving, moving)]
                    .map(|(side, at)| side.bounds.unwrap_or(Bounds::NOTHING).branch(at)),
            };
            write(Array::Nodes, start as usize - 1, bytemuck::bytes_of(&root));
        }
    }
}

/// A side's nodes where they stand on the device.
fn placed(side: &Side, nodes: u32, things: u32) -> Vec<RayNode> {
    side.nodes
        .iter()
        .map(|node| tree::moved(node, nodes, things))
        .collect()
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::super::shape::tests::{Faces, cuboid, turned};
    use super::*;
    use crate::contribution::{RAY_MASK_OPAQUE, RAY_MASK_REFLECTED};
    use crate::synthetic::raytrace::compute::tree::tests::leaf;

    /// What the device holds, written as the renderer writes it.
    #[derive(Default)]
    struct Device {
        nodes: Vec<RayNode>,
        things: Vec<RayThing>,
        triangles: Vec<[[f32; 4]; 3]>,
        root: u32,
    }

    impl Device {
        /// Take one picture's changes, and say how many bytes it was sent.
        fn take(&mut self, things: &Things, changes: Changes) -> usize {
            let lengths = things.lengths();
            let held = [self.nodes.len(), self.things.len(), self.triangles.len()];
            let changes = if lengths.iter().zip(held).any(|(&needs, held)| needs > held) {
                let room = lengths.map(|length| length + length / 2);
                self.nodes = vec![bytemuck::Zeroable::zeroed(); room[0]];
                self.things = vec![bytemuck::Zeroable::zeroed(); room[1]];
                self.triangles = vec![bytemuck::Zeroable::zeroed(); room[2]];
                Changes::everything()
            } else {
                changes
            };
            let mut sent = 0;
            things.send(&changes, |array, first, bytes| {
                sent += bytes.len();
                match array {
                    Array::Nodes => {
                        let new = bytemuck::pod_collect_to_vec::<u8, RayNode>(bytes);
                        self.nodes[first..first + new.len()].copy_from_slice(&new);
                    }
                    Array::Things => {
                        let new = bytemuck::pod_collect_to_vec::<u8, RayThing>(bytes);
                        self.things[first..first + new.len()].copy_from_slice(&new);
                    }
                    Array::Triangles => {
                        let new = bytemuck::pod_collect_to_vec::<u8, [[f32; 4]; 3]>(bytes);
                        self.triangles[first..first + new.len()].copy_from_slice(&new);
                    }
                }
            });
            self.root = things.root();
            sent
        }

        /// The colour and the distance of what a ray meets first, down the trees.
        fn first(&self, origin: Vec3, along: Vec3) -> Option<([f32; 3], f32)> {
            let mut best = None;
            self.walk(self.root, 0, origin, along, &mut best, &mut |item, best| {
                let thing = &self.things[item as usize];
                let row = |at: usize, to: Vec3, w: f32| {
                    let row = thing.to_shape[at];
                    Vec3::new(row[0], row[1], row[2]).dot(to) + row[3] * w
                };
                let here = Vec3::from_array(std::array::from_fn(|at| row(at, origin, 1.0)));
                let on = Vec3::from_array(std::array::from_fn(|at| row(at, along, 0.0)));
                let mut near = None;
                if thing.flags & u32::from(RAY_MASK_REFLECTED) == 0 {
                    // Nothing is there any more.
                } else if thing.flags & MESH == 0 {
                    // The ray meets the far side of a box that it starts in.
                    let (enter, leave) = slab(Vec3::NEG_ONE, Vec3::ONE, here, on);
                    if enter.max(0.0) <= leave {
                        near = Some(if enter > 0.0 { enter } else { leave });
                    }
                } else {
                    let first = thing.triangles;
                    self.walk(0, thing.shape, here, on, &mut near, &mut |item, near| {
                        let [corner, one, two] = self.triangles[(first + item) as usize]
                            .map(|side| Vec3::new(side[0], side[1], side[2]));
                        nearer(near, meets(here, on, corner, one, two));
                    });
                }
                if let Some(distance) = near
                    && best.is_none_or(|(_, before)| distance < before)
                {
                    *best = Some((thing.color, distance));
                }
            });
            best
        }

        fn walk<T>(
            &self,
            node: u32,
            nodes: u32,
            origin: Vec3,
            along: Vec3,
            best: &mut T,
            visit: &mut dyn FnMut(u32, &mut T),
        ) {
            for branch in self.nodes[(nodes + node) as usize].branches {
                if !enters(branch.low.into(), branch.high.into(), origin, along) {
                    continue;
                }
                match leaf(branch.leads_to) {
                    Some(items) => items.for_each(|item| visit(item, best)),
                    None => self.walk(branch.leads_to, nodes, origin, along, best, visit),
                }
            }
        }
    }

    fn nearer(near: &mut Option<f32>, met: Option<f32>) {
        *near = match (*near, met) {
            (Some(near), Some(met)) => Some(near.min(met)),
            (near, met) => near.or(met),
        };
    }

    /// How far along a ray a box starts and ends.
    fn slab(low: Vec3, high: Vec3, origin: Vec3, along: Vec3) -> (f32, f32) {
        let (a, b) = ((low - origin) / along, (high - origin) / along);
        (a.min(b).max_element(), a.max(b).min_element())
    }

    /// Whether a ray as long as any goes into a branch, as `ray_box` of trace.wgsl has it.
    fn enters(low: Vec3, high: Vec3, origin: Vec3, along: Vec3) -> bool {
        let (enter, leave) = slab(low, high, origin, along);
        enter.max(0.0) <= leave.min(1e9) * 1.000_001
    }

    fn meets(origin: Vec3, along: Vec3, corner: Vec3, one: Vec3, two: Vec3) -> Option<f32> {
        let across = along.cross(two);
        let scale = one.dot(across).recip();
        let around = (origin - corner).cross(one);
        let (u, v) = (
            (origin - corner).dot(across) * scale,
            along.dot(around) * scale,
        );
        let distance = two.dot(around) * scale;
        (scale.is_finite() && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && distance > 0.0)
            .then_some(distance)
    }

    /// Numbers that look random and are the same in every run.
    struct Dice(u32);

    impl Dice {
        fn roll(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / 16_777_216.0
        }

        fn place(&mut self, reach: f32) -> Vec3 {
            (Vec3::new(self.roll(), self.roll(), self.roll()) - 0.5) * 2.0 * reach
        }

        fn one_of(&mut self, count: u16) -> bool {
            self.roll() * f32::from(count) < 1.0
        }
    }

    struct Piece {
        faces: Faces,
        shape: RayShape,
        to_world: Affine3A,
        color: [f32; 3],
        /// Its triangles in the world, each a corner and the two sides from it.
        placed: Vec<[Vec3; 3]>,
    }

    impl Piece {
        fn new(dice: &mut Dice) -> Self {
            // A wall, a vase and a plane: a solid, a mesh and a sheet.
            let faces = match dice.roll() {
                roll if roll < 0.6 => cuboid(Vec3::new(-1.0, 0.0, -0.1), Vec3::new(1.0, 2.0, 0.1)),
                roll if roll < 0.8 => {
                    let vase = [[0.0, 0.5], [0.5, 0.5], [0.3, 0.0], [0.5, -0.5], [0.0, -0.5]];
                    turned(9 + if roll < 0.7 { 0 } else { 4 }, &vase)
                }
                _ => (
                    vec![[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 0.0, 1.0]],
                    vec![0, 1, 2],
                ),
            };
            let shape = RayShape::from_triangles(&faces.0, &faces.1);
            let mut piece = Self {
                faces,
                shape,
                to_world: Affine3A::IDENTITY,
                color: [dice.roll(), dice.roll(), dice.roll()],
                placed: Vec::new(),
            };
            piece.go(dice);
            piece
        }

        fn go(&mut self, dice: &mut Dice) {
            self.to_world = Affine3A::from_scale_rotation_translation(
                Vec3::splat(0.5 + dice.roll()),
                glam::Quat::from_rotation_y(dice.roll() * 6.0),
                dice.place(12.0),
            );
            let (positions, faces) = &self.faces;
            let corner = |at| {
                self.to_world
                    .transform_point3(Vec3::from_array(positions[at]))
            };
            let faces = faces.as_chunks::<3>().0.iter();
            self.placed = faces
                .map(|face| face.map(|at| corner(at as usize)))
                .map(|[a, b, c]| [a, b - a, c - a])
                .collect();
        }

        fn meets(&self, origin: Vec3, along: Vec3) -> Option<f32> {
            let mut near = None;
            for &[corner, one, two] in &self.placed {
                nearer(&mut near, meets(origin, along, corner, one, two));
            }
            near
        }
    }

    #[test]
    fn a_ray_meets_what_stands_there_now_after_any_change() {
        let mut dice = Dice(7);
        let mut pieces: Vec<Option<Piece>> = Vec::new();
        let (mut things, mut device) = (Things::new([u32::MAX; 2]), Device::default());
        let (mut met, mut most) = (0, 0);
        for picture in 0..260_u32 {
            // A level arrives, pieces of it move, change colour, go and come, and then all is quiet.
            if picture < 40 || (120..150).contains(&picture) {
                pieces.extend((0..5).map(|_| Some(Piece::new(&mut dice))));
            }
            let busy = picture < 180;
            for piece in &mut pieces {
                match piece {
                    Some(_) if busy && dice.one_of(300) => *piece = None,
                    Some(piece) if busy && dice.one_of(40) => piece.go(&mut dice),
                    Some(piece) if busy && dice.one_of(60) => piece.color[0] = dice.roll(),
                    None if busy && dice.one_of(30) => *piece = Some(Piece::new(&mut dice)),
                    _ => {}
                }
            }
            for (key, piece) in pieces.iter().enumerate() {
                if let Some(piece) = piece {
                    let look = Look {
                        color: piece.color,
                        emission: [0.0; 3],
                        lamp: false,
                        mask: RAY_MASK_OPAQUE,
                        motion: RayMotion::default(),
                    };
                    things.offer(key, &piece.shape, piece.to_world, look);
                }
            }
            let changes = things.finish();
            let sent = device.take(&things, changes);
            if picture > 245 {
                assert_eq!(sent, 0, "nothing changed in picture {picture}");
            }
            for _ in 0..if picture % 3 == 0 { 12 } else { 0 } {
                let (origin, toward) = (dice.place(30.0), dice.place(10.0));
                let along = (toward - origin).normalize();
                let nearest = pieces
                    .iter()
                    .flatten()
                    .filter_map(|piece| Some((piece.color, piece.meets(origin, along)?)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let first = device.first(origin, along);
                match (nearest, first) {
                    (None, None) => {}
                    (Some((color, distance)), Some((found, at)))
                        if (distance - at).abs() < 0.002 =>
                    {
                        assert_eq!(color, found, "picture {picture}");
                        met += 1;
                    }
                    // A ray along a wall's edge may meet the hair's breadth that a solid is grown by.
                    (_, Some((_, at))) if grazes(&pieces, origin, along, at) => {}
                    differ => panic!("picture {picture}: {differ:?}"),
                }
            }
            most = most.max(pieces.iter().flatten().count());
        }
        assert!(
            met > 500 && most > 200,
            "{met} rays met one of {most} things"
        );
        // What went leaves nothing behind.
        assert_eq!(things.held, pieces.iter().flatten().count());
        for _ in 0..2 {
            let changes = things.finish();
            device.take(&things, changes);
        }
        assert_eq!(
            (things.held, device.first(Vec3::splat(30.0), Vec3::NEG_ONE)),
            (0, None)
        );
    }

    #[test]
    fn a_mesh_that_the_device_cannot_hold_stops_no_ray_and_the_rest_do() {
        let faces = turned(
            9,
            &[[0.0, 0.5], [0.5, 0.5], [0.3, 0.0], [0.5, -0.5], [0.0, -0.5]],
        );
        let shapes = [(); 3].map(|()| RayShape::from_triangles(&faces.0, &faces.1));
        let look = Look {
            color: [1.0; 3],
            emission: [0.0; 3],
            lamp: false,
            mask: RAY_MASK_OPAQUE,
            motion: RayMotion::default(),
        };
        let Form::Mesh(vase) = &shapes[0].shape().form else {
            panic!("a vase fills no solid")
        };
        let room_for_two = [1000, count(vase.triangles.len()) * 5 / 2];
        let (mut things, mut device) = (Things::new(room_for_two), Device::default());
        for picture in 0..=SETTLED {
            for (key, shape) in shapes.iter().enumerate() {
                let to_world = Affine3A::from_translation(Vec3::X * key as f32 * 3.0);
                things.offer(key, shape, to_world, look);
            }
            let changes = things.finish();
            device.take(&things, changes);
            let met = [0.0, 3.0, 6.0].map(|x| {
                let above = Vec3::new(x + 0.01, 5.0, 0.01);
                device.first(above, Vec3::NEG_Y).is_some()
            });
            assert_eq!(met, [true, true, false], "picture {picture}");
        }
    }

    #[test]
    fn a_mesh_takes_the_room_of_those_that_went() {
        let faces = turned(9, &[[0.0, 0.5], [0.5, 0.5], [0.3, 0.0], [0.0, -0.5]]);
        let shapes = [(); 6].map(|()| RayShape::from_triangles(&faces.0, &faces.1));
        let look = Look {
            color: [1.0; 3],
            emission: [0.0; 3],
            lamp: false,
            mask: RAY_MASK_OPAQUE,
            motion: RayMotion::default(),
        };
        let Form::Mesh(vase) = &shapes[0].shape().form else {
            panic!("a vase fills no solid")
        };
        let room_for_two = [1000, count(vase.triangles.len()) * 5 / 2];
        let (mut things, mut device) = (Things::new(room_for_two), Device::default());
        // Two stand there and a third finds no room. Then one goes, and another takes the place of the other.
        for (here, seen) in [
            ([0, 1, 2], [true, true, false]),
            ([0, 1, 2], [true, true, false]),
            ([0, 9, 2], [true, false, true]),
            ([3, 9, 2], [true, false, true]),
            ([3, 4, 5], [true, true, false]),
            ([9, 4, 5], [false, true, true]),
        ] {
            for (key, shape) in here.into_iter().enumerate() {
                let to_world = Affine3A::from_translation(Vec3::X * key as f32 * 3.0);
                if let Some(shape) = shapes.get(shape) {
                    things.offer(key, shape, to_world, look);
                }
            }
            let changes = things.finish();
            device.take(&things, changes);
            let met = [0.0, 3.0, 6.0].map(|x| {
                let above = Vec3::new(x + 0.01, 5.0, 0.01);
                device.first(above, Vec3::NEG_Y).is_some()
            });
            assert_eq!(met, seen, "{here:?}");
        }
    }

    /// Whether a ray meets some piece at a distance once it is moved by the width of a joint.
    fn grazes(pieces: &[Option<Piece>], origin: Vec3, along: Vec3, at: f32) -> bool {
        (0..26_u8).any(|way| {
            let aside = Vec3::new(
                f32::from(way % 3) - 1.0,
                f32::from(way / 3 % 3) - 1.0,
                f32::from(way / 9) - 1.0,
            );
            pieces.iter().flatten().any(|piece| {
                piece
                    .meets(origin + aside * 4e-4, along)
                    .is_some_and(|distance| (distance - at).abs() < 0.02)
            })
        })
    }
}
