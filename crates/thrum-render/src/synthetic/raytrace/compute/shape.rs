//! The shape of a mesh as a shader traces it: a box, a solid turned round its upright axis, or a
//! tree of triangles.
//!
//! Most pieces of a level are boxes, balls, tubes, cones and domes. A formula of a few steps finds
//! where a ray meets one of those, where a ball's triangles are a tree of hundreds. So a mesh that
//! fills such a solid is traced as the solid, whatever made it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Affine3A, Vec3, Vec4};

use super::super::normals::Facing;
use super::tree::{self, Bounds};
use crate::records::RayNode;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// How far each solid is grown, in metres. Two pieces that share a face then leave no crack between
/// them for a ray to see the sky through, however their places were rounded.
const JOINT: f32 = 1e-4;
/// Triangles in a leaf of a mesh's tree.
const LEAF: usize = 4;
/// How far out a turned solid is at each height between -1 and 1: x² + z² is at most a + by + cy².
/// A ball, a tube, a cone and the upper half of a ball.
const TURNED: [[f32; 3]; 4] = [
    [1.0, 0.0, -1.0],
    [1.0, 0.0, 0.0],
    [0.25, -0.5, 0.25],
    [0.75, -0.5, -0.25],
];
/// The least of a solid that a mesh made of flat faces has to fill to be traced as the solid. A
/// tube of sixteen sides does, and one of twelve is meant to be seen as what it is.
const FILLED: f32 = 0.96;

/// The shape of one mesh, for a device whose hardware traces no rays.
///
/// Cloning is cheap (`Arc`). Replacing a mesh creates a new `RayShape` with a distinct identity.
#[derive(Clone)]
pub struct RayShape(Arc<Shape>);

pub(super) struct Shape {
    id: u64,
    /// The box round the mesh in its own space.
    bounds: Bounds,
    pub(super) form: Form,
    /// The mesh closes no volume, so its back is no sign of being inside it.
    pub(super) sheet: bool,
}

#[derive(Debug)]
pub(super) enum Form {
    /// What fills the shape's box.
    Box,
    /// A solid in the shape's box, by its profile.
    Turned([f32; 3]),
    Mesh(Mesh),
}

/// A mesh's triangles, each a corner and the two sides from it, in the order of its tree.
#[derive(Debug)]
pub(super) struct Mesh {
    pub(super) nodes: Box<[RayNode]>,
    pub(super) triangles: Box<[[[f32; 4]; 3]]>,
}

impl std::fmt::Debug for RayShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let form: &dyn std::fmt::Debug = match &self.0.form {
            Form::Mesh(mesh) => &mesh.triangles.len(),
            form => form,
        };
        f.debug_struct("RayShape")
            .field("id", &self.0.id)
            .field("form", form)
            .finish()
    }
}

impl PartialEq for RayShape {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl RayShape {
    /// The shape of an indexed triangle mesh. Triangles without an area, and those with an index
    /// or a corner that is none, are left out.
    #[must_use]
    pub fn from_triangles(positions: &[[f32; 3]], indices: &[u32]) -> Self {
        let corner = |index: u32| {
            let at = Vec3::from_array(*positions.get(index as usize)?);
            at.is_finite().then_some(at)
        };
        let mut facing = Facing::default();
        let corners: Vec<[Vec3; 3]> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|&[a, b, c]| Some([corner(a)?, corner(b)?, corner(c)?]))
            .filter(|&[a, b, c]| facing.add((b - a).cross(c - a)) > 0.0)
            .collect();
        let bounds = Bounds::round(corners.iter().flatten().copied());
        let form = solid(&corners, bounds)
            .filter(|_| facing.is_closed())
            .unwrap_or_else(|| Form::Mesh(Mesh::new(&corners)));
        Self(Arc::new(Shape {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            bounds,
            form,
            sheet: facing.is_sheet(),
        }))
    }

    pub(super) fn id(&self) -> u64 {
        self.0.id
    }

    pub(super) fn shape(&self) -> &Shape {
        &self.0
    }

    /// The way from the world to the space the shape is traced in, for a mesh that stands at
    /// `placed`, and the box round it in the world. A solid's space has it between -1 and 1. None
    /// for a mesh squashed flat or put nowhere.
    pub(super) fn place(&self, placed: Affine3A) -> Option<(Affine3A, Bounds)> {
        let Bounds { low, high } = self.0.bounds;
        let (centre, half) = ((low + high) * 0.5, (high - low) * 0.5);
        let widths = Vec3::from_array(
            [
                placed.matrix3.x_axis,
                placed.matrix3.y_axis,
                placed.matrix3.z_axis,
            ]
            .map(glam::Vec3A::length),
        );
        let filled = placed
            * Affine3A::from_scale_rotation_translation(
                half + Vec3::splat(JOINT) / widths,
                glam::Quat::IDENTITY,
                centre,
            );
        let reach =
            filled.matrix3.x_axis.abs() + filled.matrix3.y_axis.abs() + filled.matrix3.z_axis.abs();
        let bounds = Bounds {
            low: (filled.translation - reach).into(),
            high: (filled.translation + reach).into(),
        };
        let to_world = match self.0.form {
            Form::Mesh(_) => placed,
            Form::Box | Form::Turned(_) => filled,
        };
        let to_shape = to_world.inverse();
        (to_shape.is_finite() && bounds.low.is_finite() && bounds.high.is_finite())
            .then_some((to_shape, bounds))
    }
}

/// The solid that a mesh fills, if its corners all lie on the solid and its faces cut little off.
fn solid(corners: &[[Vec3; 3]], bounds: Bounds) -> Option<Form> {
    const NEAR: f32 = 1e-3;
    let half = (bounds.high - bounds.low) * 0.5;
    if half.min_element() <= NEAR * half.max_element() {
        return None;
    }
    let unit = |at: Vec3| (at - bounds.low) / half - 1.0;
    let at_end = |along: f32| along.abs() > 1.0 - NEAR;
    let volume = corners
        .iter()
        .map(|face| face.map(unit))
        .map(|[a, b, c]| a.dot(b.cross(c)) / 6.0)
        .sum::<f32>();
    let filled = |full: f32| (FILLED..1.0 + NEAR).contains(&(volume / full));
    let every = |on: &dyn Fn(Vec3) -> bool| corners.iter().flatten().all(|&at| on(unit(at)));
    if filled(8.0) && every(&|at| at.to_array().into_iter().all(at_end)) {
        return Some(Form::Box);
    }
    TURNED
        .into_iter()
        .find(|&[a, b, c]| {
            filled(std::f32::consts::TAU * (a + c / 3.0))
                && every(&|at| {
                    let out = at.x * at.x + at.z * at.z - (a + at.y * (b + at.y * c));
                    out.abs() < 2.0 * NEAR || out < 0.0 && at_end(at.y)
                })
        })
        .map(Form::Turned)
}

impl Mesh {
    fn new(corners: &[[Vec3; 3]]) -> Self {
        let boxes: Vec<_> = corners.iter().copied().map(Bounds::round).collect();
        let tree = tree::grow(&boxes, LEAF);
        let triangles = tree
            .order
            .iter()
            .map(|&item| {
                let [a, b, c] = corners[item as usize];
                [a, b - a, c - a].map(|side| Vec4::from((side, 0.0)).to_array())
            })
            .collect();
        Self {
            nodes: tree.nodes.into(),
            triangles,
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A mesh's corners and the three of each face.
    pub(in super::super) type Faces = (Vec<[f32; 3]>, Vec<u32>);

    fn shape((positions, indices): &Faces) -> RayShape {
        RayShape::from_triangles(positions, indices)
    }

    /// A solid's surface in flat faces: `sides` round it and rings from top to bottom.
    pub(in super::super) fn turned(sides: u16, profile: &[[f32; 2]]) -> Faces {
        let mut positions = Vec::new();
        for &[radius, height] in profile {
            for side in 0..sides {
                let angle = std::f32::consts::TAU * f32::from(side) / f32::from(sides);
                positions.push([radius * angle.cos(), height, radius * angle.sin()]);
            }
        }
        let sides = u32::from(sides);
        let mut indices = Vec::new();
        for ring in 0..u32::try_from(profile.len() - 1).expect("a few rings") {
            for side in 0..sides {
                let [here, next] = [side, (side + 1) % sides].map(|side| ring * sides + side);
                indices.extend([here, next, here + sides]);
                indices.extend([next, next + sides, here + sides]);
            }
        }
        (positions, indices)
    }

    /// Rings of a ball of radius one half, down to an angle.
    fn arc(rings: u16, angle: f32) -> Vec<[f32; 2]> {
        (0..=rings)
            .map(|ring| {
                let (sin, cos) = (angle * f32::from(ring) / f32::from(rings)).sin_cos();
                [0.5 * sin, 0.5 * cos]
            })
            .collect()
    }

    pub(in super::super) fn cuboid(low: Vec3, high: Vec3) -> Faces {
        let positions: [[f32; 3]; 8] = std::array::from_fn(|at| {
            std::array::from_fn(|axis| if at >> axis & 1 == 0 { low } else { high }[axis])
        });
        let faces = [
            [0, 2, 6, 4],
            [1, 5, 7, 3],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 1, 3, 2],
            [4, 6, 7, 5],
        ];
        let mut indices = faces.map(|[a, b, c, d]| [a, b, c, a, c, d]).concat();
        // Faces outward, seen from outside turning left.
        for face in indices.as_chunks_mut::<3>().0 {
            face.swap(1, 2);
        }
        (positions.to_vec(), indices)
    }

    #[test]
    fn a_mesh_that_fills_a_solid_is_traced_as_the_solid() {
        let form = |faces: &Faces| match shape(faces).0.form {
            Form::Box => "box",
            Form::Turned(profile) => ["ball", "tube", "cone", "dome"][TURNED
                .iter()
                .position(|each| each.map(f32::to_bits) == profile.map(f32::to_bits))
                .expect("a profile of the list")],
            Form::Mesh(_) => "mesh",
        };
        let wall = cuboid(Vec3::new(-4.0, 0.0, -0.075), Vec3::new(4.0, 2.5, 0.075));
        assert_eq!(form(&wall), "box");
        assert!(!shape(&wall).0.sheet);
        let ball = arc(16, std::f32::consts::PI);
        assert_eq!(form(&turned(32, &ball)), "ball");
        let tube = [[0.0, 0.5], [0.5, 0.5], [0.5, -0.5], [0.0, -0.5]];
        assert_eq!(form(&turned(32, &tube)), "tube");
        assert_eq!(form(&turned(6, &tube)), "mesh", "a pencil has six sides");
        let cone = [[0.0, 0.5], [0.25, 0.0], [0.5, -0.5], [0.0, -0.5]];
        assert_eq!(form(&turned(32, &cone)), "cone");
        let mut dome = arc(8, std::f32::consts::FRAC_PI_2);
        dome.push([0.0, 0.0]);
        assert_eq!(form(&turned(32, &dome)), "dome");
        let vase = [[0.0, 0.5], [0.5, 0.5], [0.3, 0.0], [0.5, -0.5], [0.0, -0.5]];
        assert_eq!(form(&turned(32, &vase)), "mesh");
        // A pipe's ends are open, and a plane is a sheet.
        assert_eq!(form(&turned(32, &tube[1..3])), "mesh");
        let plane = RayShape::from_triangles(
            &[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
            &[0, 1, 2, 0, 2, 3, 0, 0, 1, 7, 8, 9],
        );
        assert!(plane.0.sheet);
        assert!(matches!(&plane.0.form, Form::Mesh(mesh) if mesh.triangles.len() == 2));
    }

    #[test]
    fn a_placed_solid_reaches_just_past_its_faces() {
        let wall = shape(&cuboid(
            Vec3::new(-4.0, 0.0, -0.075),
            Vec3::new(4.0, 2.5, 0.075),
        ));
        let placed = Affine3A::from_scale_rotation_translation(
            Vec3::new(0.5, 2.0, 1.0),
            glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(10.0, 1.0, -3.0),
        );
        let (to_shape, bounds) = wall.place(placed).expect("a wall with a size");
        let corner = placed.transform_point3(Vec3::new(4.0, 2.5, 0.075));
        let unit = to_shape.transform_point3(corner);
        assert!((unit - Vec3::ONE).abs().max_element() < 0.002, "{unit}");
        assert!(unit.max_element() < 1.0, "the corner is inside: {unit}");
        assert!(bounds.high.cmpge(corner).all() || bounds.low.cmple(corner).all());
        assert!((bounds.high - bounds.low - Vec3::new(0.15, 5.0, 4.0)).max_element() < 0.001);
        let flat = Affine3A::from_scale(Vec3::new(1.0, 0.0, 1.0));
        assert!(
            wall.place(flat).is_none(),
            "a wall squashed flat stops no ray"
        );
    }
}
