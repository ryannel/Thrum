//! The meshes of the shapes that a game makes, put in the running scene when one is first seen from so
//! near. Each stays until another needs its room and nothing shows it.
use std::{
    cell::RefCell,
    collections::{HashMap, hash_map::Entry},
};

use glam::Vec3;
use thrum_render::synthetic::{
    SyntheticMesh, SyntheticVertex,
    mesh_rows::{MeshRowGeometry, MeshRows},
};

use super::meshes::{Mesh, vertex};
use crate::{
    Num,
    frame::{
        camera3d::View,
        model::{Made, Shape},
    },
};

/// Different meshes that a picture may show. A shape takes one for each distance it is seen from.
const PLACES: usize = 384;
/// Vertices and indices in all of them together: 20 MiB and 8 MiB.
const ROOM: [u32; 2] = [436_906, 2_097_152];
/// Corners that one mesh may have. A shape with more is drawn a step plainer, so that one coil does not take
/// the room of everything else.
const CORNERS: usize = 5_000;
/// A piece of a level that has more a step plainer than it asks is drawn so. A step makes about three times as
/// many, and all the pieces are there at once, however far off.
const CORNERS_IN_LEVEL: usize = 300;
/// Extractions until a mesh that had no room is tried again.
const PATIENCE: u64 = 64;
/// Pixels from the middle of the picture to its top, on a large screen.
const LINES: f32 = 800.0;

/// How near a shape is seen: pixels that a metre of it covers, as a power of four.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Near(u8);

impl Near {
    /// For what somebody may walk up to.
    pub(super) const LEVEL: Self = Self(5);
    const NEAREST: u8 = 6;

    /// For a shape that is within `reach` of a place, seen by this view. One that goes a little farther
    /// off than its last mesh is for keeps that, so that nothing changes to and fro.
    pub(super) fn seen(self, view: Option<View>, at: [f32; 3], reach: f32) -> Self {
        let Some(view) = view else {
            return Self::LEVEL;
        };
        let far = Vec3::from_array(view.eye).distance(Vec3::from_array(at)) - reach;
        let metre = LINES / (view.fov.to_radians() / 2.0).tan().max(0.01) / far.max(0.1);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small power"
        )]
        let power = |slack: f32| {
            let power = metre.max(1.0).log2() / 2.0 + slack;
            Self(power.ceil().clamp(1.0, f32::from(Self::NEAREST)) as u8)
        };
        self.clamp(power(0.0), power(0.3))
    }

    /// Sides that keep a round within a third of a pixel, in fours.
    fn sides(self, radius: Num) -> i32 {
        let pixels = radius.float() * 4.0_f32.powi(i32::from(self.0));
        #[expect(clippy::cast_possible_truncation, reason = "a small number")]
        let fours = (0.95 * pixels.max(0.0).sqrt()).ceil() as i32;
        (fours * 4).clamp(8, 96)
    }
}

/// What a mesh is asked for by, which says how long it stays in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum For {
    /// A row of this extraction, which the next one asks for again.
    Tick,
    /// A piece of the level, whose rows stand until the level is laid anew.
    Level,
}

/// The meshes of made shapes in a scene.
pub(super) struct Shelf {
    meshes: MeshRows,
    /// The largest buffer the device binds.
    binding: u64,
    held: RefCell<Held>,
}

struct Held {
    places: HashMap<(u128, Near), Place>,
    /// The fewest corners of a mesh that no room was left for a short while ago. Nothing larger is tried.
    short: usize,
    /// How many corners each mesh has that was ever built, and how wide each shape casts.
    corners: HashMap<(u128, Near), usize>,
    widths: HashMap<u128, f32>,
    /// The mesh that was built last, which is most often the one to be drawn.
    last: Option<((u128, Near), SyntheticMesh)>,
    /// The scene's entry, and counts of the extractions and of the times the level was laid.
    entry: Option<u64>,
    tick: u64,
    laid: u64,
    /// How much plainer everything is drawn than its distance asks, since the room ran out, and the extraction
    /// and the laying of the level that asked for it.
    eased: (u8, [u64; 2]),
    crowded: bool,
    told: bool,
}

/// What there is too little of for a mesh.
#[derive(PartialEq, Eq)]
enum Short {
    Places,
    Room,
}

struct Place {
    mesh: u32,
    /// The extraction and the laying of the level that last asked for it.
    tick: u64,
    laid: u64,
}

impl Held {
    /// The mesh that is here already.
    fn find(&mut self, key: (u128, Near), by: For) -> Option<u32> {
        let place = self.places.get_mut(&key)?;
        match by {
            For::Tick => place.tick = self.tick,
            For::Level => place.laid = self.laid,
        }
        Some(place.mesh)
    }

    /// How many corners the mesh of a shape has, seen from so near.
    fn corners(&mut self, made: Made, near: Near) -> usize {
        let key = (made.0.id(), near);
        if let Some(corners) = self.corners.get(&key) {
            return *corners;
        }
        let mesh = surface(made.0, near);
        let corners = mesh.vertices.len();
        self.corners.insert(key, corners);
        self.last = Some((key, mesh));
        corners
    }

    fn built(&mut self, made: Made, near: Near) -> SyntheticMesh {
        let last = self.last.take();
        let same = last.filter(|(key, _)| *key == (made.0.id(), near));
        same.map_or_else(|| surface(made.0, near), |(_, mesh)| mesh)
    }

    /// Give up every mesh that is not in use, so that their room is in one piece.
    fn make_room(&mut self, meshes: &MeshRows) -> bool {
        let any = self.give_up_one(meshes);
        while self.give_up_one(meshes) {}
        any
    }

    /// Give up what a shape was drawn with until now, for a plainer mesh of it.
    fn give_up_finer(&mut self, meshes: &MeshRows, id: u128, than: u8) {
        for near in than + 1..=Near::NEAREST {
            let key = (id, Near(near));
            let idle = |place: &Place| place.tick != self.tick && place.laid != self.laid;
            if self.places.get(&key).is_some_and(idle) {
                self.give_up(meshes, key);
            }
        }
    }

    fn give_up(&mut self, meshes: &MeshRows, key: (u128, Near)) {
        if let Some(place) = self.places.remove(&key) {
            meshes.unshelve(place.mesh);
            self.short = usize::MAX;
        }
    }

    /// Give up the mesh that was in use longest ago, if one is not in use. What the last extraction showed
    /// may well be asked for in this one.
    fn give_up_one(&mut self, meshes: &MeshRows) -> bool {
        let idle = |place: &&Place| place.tick + 1 < self.tick && place.laid != self.laid;
        let places = self.places.iter().filter(|(_, place)| idle(place));
        let oldest = places.min_by_key(|(key, place)| (place.tick, place.laid, **key));
        let Some(&key) = oldest.map(|(key, _)| key) else {
            return false;
        };
        self.give_up(meshes, key);
        true
    }

    /// Draw everything plainer from the next extraction on. What this one shows has to leave first, so that
    /// the next step is taken only if this one was not enough.
    fn ease(&mut self) {
        let (eased, [tick, laid]) = self.eased;
        if eased + 1 < Near::NEAREST && (eased == 0 || self.tick > tick + 2 || self.laid != laid) {
            self.eased = (eased + 1, [self.tick, self.laid]);
            self.short = usize::MAX;
        }
    }
}

impl Shelf {
    /// Places beside a scene's `others`, before the scene is prepared with them.
    pub(super) fn new(meshes: MeshRows, binding: u64, others: &[SyntheticMesh]) -> Self {
        // A device that binds little keeps half of what the other meshes leave for replacing those.
        let room = |most: u32, bytes: usize, count: fn(&SyntheticMesh) -> usize| {
            let used: u64 = others.iter().map(|mesh| count(mesh) as u64).sum();
            let left = (binding / bytes as u64).saturating_sub(used) / 2;
            u32::try_from(left).unwrap_or(most).min(most)
        };
        let vertices = room(ROOM[0], size_of::<SyntheticVertex>(), |mesh| {
            mesh.vertices.len()
        });
        let indices = room(ROOM[1], size_of::<u32>(), |mesh| mesh.indices.len());
        Self::with_room(meshes, binding, [vertices, indices])
    }

    fn with_room(meshes: MeshRows, binding: u64, [vertices, indices]: [u32; 2]) -> Self {
        Self {
            meshes: meshes.with_shelf(PLACES, vertices, indices),
            binding,
            held: RefCell::new(Held {
                places: HashMap::new(),
                short: usize::MAX,
                corners: HashMap::new(),
                widths: HashMap::new(),
                last: None,
                entry: None,
                tick: 2,
                laid: 1,
                eased: (0, [0; 2]),
                crowded: false,
                told: false,
            }),
        }
    }

    /// An extraction begins, in this entry of a scene. Nothing that another scene's rows showed is in use.
    pub(super) fn begin(&self, entry: u64) {
        let mut held = self.held.borrow_mut();
        held.tick += 1;
        if held.entry.replace(entry) != Some(entry) {
            held.tick += 1;
            held.eased = (0, [0; 2]);
            held.short = usize::MAX;
        }
        if held.tick.is_multiple_of(PATIENCE) {
            held.short = usize::MAX;
        }
    }

    /// The level is laid anew, so its pieces ask for their meshes again.
    pub(super) fn lay_level(&self) {
        self.held.borrow_mut().laid += 1;
    }

    /// How much plainer everything is drawn than it asks.
    pub(super) fn eased(&self) -> u8 {
        self.held.borrow().eased.0
    }

    /// The mesh of a shape seen from so near, among the scene's. Where no room is left for it, the next
    /// plainer one that has room.
    pub(super) fn mesh(&self, made: Made, near: Near, by: For) -> u32 {
        let mut held = self.held.borrow_mut();
        let id = made.0.id();
        let plain = if made.0.is_round() {
            Mesh::Tube as u32
        } else {
            Mesh::Cuboid as u32
        };
        if made.0.is_nothing() {
            return plain;
        }
        if held.eased.0 == 0
            && let Some(mesh) = held.find((id, near), by)
        {
            return mesh;
        }
        let near = Self::light_enough(&mut held, made, near, by);
        let near = near.saturating_sub(held.eased.0).max(1);
        if held.eased.0 > 0 {
            held.give_up_finer(&self.meshes, id, near);
        }
        let mut places = true;
        for plainer in (1..=near).rev().map(Near) {
            if let Some(mesh) = held.find((id, plainer), by) {
                return mesh;
            }
            if !places {
                continue;
            }
            match self.put(&mut held, made, plainer, by) {
                Ok(mesh) => return mesh,
                Err(short) => {
                    held.crowded = true;
                    places = short == Short::Room;
                    if places {
                        held.ease();
                    }
                }
            }
        }
        let mut finer = (near + 1..=Near::NEAREST).map(Near);
        let finer = finer.find_map(|near| held.find((id, near), by));
        finer.unwrap_or(plain)
    }

    /// The finest that a shape is drawn at when it is seen from so near.
    fn light_enough(held: &mut Held, made: Made, Near(near): Near, by: For) -> u8 {
        let plainer = near.saturating_sub(1).max(1);
        let spare = by == For::Level && held.corners(made, Near(plainer)) > CORNERS_IN_LEVEL;
        let mut steps = (2..=if spare { plainer } else { near }).rev();
        let light = steps.find(|near| held.corners(made, Near(*near)) <= CORNERS);
        light.unwrap_or(1)
    }

    /// The triangles of a shape seen from so near. All of them cast as wide as the plainest does.
    fn geometry(&self, held: &mut Held, made: Made, near: Near) -> Option<MeshRowGeometry> {
        let width = match held.widths.entry(made.0.id()) {
            Entry::Occupied(width) => *width.get(),
            Entry::Vacant(place) => {
                let plainest = MeshRowGeometry::new(surface(made.0, Near(1)), self.binding).ok()?;
                *place.insert(plainest.cast_width())
            }
        };
        MeshRowGeometry::with_cast_width(held.built(made, near), self.binding, width).ok()
    }

    fn put(&self, held: &mut Held, made: Made, near: Near, by: For) -> Result<u32, Short> {
        let key = (made.0.id(), near);
        if held.places.len() >= PLACES && !held.give_up_one(&self.meshes) {
            return Err(Short::Places);
        }
        let corners = held.corners(made, near);
        if corners >= held.short {
            return Err(Short::Room);
        }
        let geometry = self.geometry(held, made, near);
        let mesh = geometry.and_then(|geometry| {
            let shelve = || self.meshes.shelve(&geometry).ok();
            shelve().or_else(|| held.make_room(&self.meshes).then(shelve).flatten())
        });
        let Some(mesh) = mesh else {
            held.short = corners;
            return Err(Short::Room);
        };
        let place = Place {
            mesh,
            tick: 0,
            laid: 0,
        };
        held.places.insert(key, place);
        held.find(key, by).ok_or(Short::Places)
    }

    /// Say once that shapes are not drawn as finely as they should be.
    pub(super) fn take_notice(&self) -> Option<String> {
        let mut held = self.held.borrow_mut();
        let news = held.crowded && !held.told;
        held.told |= news;
        news.then(|| {
            format!(
                "this scene shows more made shapes than there is room for, so they are drawn with fewer \
                 sides, or as plain boxes and cylinders. There is room for {PLACES} different ones at once, and for fewer that \
                 are large and finely bent. Give one shape to many entities: another `.size(..)` or scale \
                 is still the same shape, and other numbers in `Model::lathe` or `.rounded` are not."
            )
        })
    }
}

/// The mesh of a shape that is drawn many times over, such as a tree of a wood.
#[cfg(feature = "outdoors")]
pub(super) fn planted(made: Made) -> SyntheticMesh {
    surface(made.0, Near(4))
}

/// A made shape that fills one metre on each axis, as every mesh of a model does.
fn surface(shape: &Shape, near: Near) -> SyntheticMesh {
    let built = shape.build(|radius| near.sides(radius));
    let size = Vec3::from_array(shape.size().f32());
    let own = size.max(Vec3::splat(1e-6));
    let round = shape.is_round().then(|| shape.round().float().max(1e-6));
    let vertices = built.corners.iter().map(|corner| {
        let [at, normal] = [corner.at, corner.normal].map(|at| Vec3::from_array(at.f32()));
        let [u, v] = corner.uv.map(Num::float);
        let uv = [u / round.unwrap_or(1.0), v];
        SyntheticVertex {
            // Long enough that the row's stretch brings it back to a metre.
            normal: (normal * own).to_array(),
            ..vertex(at / own, normal, uv)
        }
    });
    SyntheticMesh {
        vertices: vertices.collect(),
        indices: built.triangles.concat(),
    }
}

#[cfg(test)]
mod tests;
