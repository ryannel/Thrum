//! The meshes of the shapes that a game makes, added to the running scene when one is first seen from so
//! near.
use std::{cell::RefCell, collections::HashMap};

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

/// Meshes that a scene keeps places for. A shape takes one for each distance it is seen from, and there
/// are six of those.
pub(super) const PLACES: usize = 384;
/// Pixels from the middle of the picture to its top, on a large screen.
const LINES: f32 = 800.0;

/// How near a shape is seen: pixels that a metre of it covers, as a power of four.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Near(u8);

impl Near {
    /// For a piece of a level, which somebody may walk up to.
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

/// The meshes of made shapes in a scene.
pub(super) struct Shelf {
    meshes: MeshRows,
    /// The largest buffer the device binds.
    binding: u64,
    held: RefCell<Held>,
}

#[derive(Default)]
struct Held {
    places: HashMap<(u128, Near), u32>,
    crowded: bool,
}

impl Shelf {
    pub(super) fn new(meshes: MeshRows, binding: u64) -> Self {
        Self {
            meshes,
            binding,
            held: RefCell::default(),
        }
    }

    /// The mesh of a shape seen from so near, among the scene's.
    pub(super) fn mesh(&self, made: Made, near: Near) -> u32 {
        let mut held = self.held.borrow_mut();
        let id = made.0.id();
        if let Some(&mesh) = held.places.get(&(id, near)) {
            return mesh;
        }
        let added = (held.places.len() < PLACES)
            .then(|| MeshRowGeometry::new(surface(made.0, near), self.binding).ok())
            .flatten()
            .and_then(|geometry| self.meshes.add(geometry).ok());
        if let Some(mesh) = added {
            held.places.insert((id, near), mesh);
            return mesh;
        }
        held.crowded = true;
        // The same shape for another distance is better than none.
        let others = (0..=Near::NEAREST).rev().map(Near);
        let mut others = others.filter_map(|near| held.places.get(&(id, near)).copied());
        others.next().unwrap_or(Mesh::Cuboid as u32)
    }

    /// Say once that some shapes have no mesh of their own.
    pub(super) fn take_notice(&self) -> Option<String> {
        std::mem::take(&mut self.held.borrow_mut().crowded).then(|| {
            format!(
                "the scene has shown {PLACES} meshes of made shapes and has no room for more, so some \
                 are drawn as boxes. Make each shape once, and not a new one for every entity or tick."
            )
        })
    }
}

/// The mesh of a shape that is drawn many times over, such as a tree of a wood.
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
mod tests {
    use super::*;
    use crate::{Model, frame::model::Solid};

    fn made(model: &Model) -> Made {
        let Solid::Made(made) = model.solid else {
            panic!("{model:?} is a made shape");
        };
        made
    }

    #[test]
    fn a_shape_gets_more_triangles_the_nearer_it_is_seen_and_one_mesh_for_each_distance() {
        let shelf = Shelf::new(
            MeshRows::new(vec![Mesh::Cuboid.build()]).with_spare_meshes(9),
            1 << 27,
        );
        let cup = made(&Model::cylinder(0.04, 0.09).hollow(0.004));
        let [far, near] = [Near(3), Near(6)].map(|near| surface(cup.0, near).indices.len());
        assert!(near > 2 * far, "{near} {far}");
        let first = shelf.mesh(cup, Near(3));
        assert_eq!(first, 1, "after the scene's own");
        assert_eq!(shelf.mesh(cup, Near(3)), first);
        assert_ne!(shelf.mesh(cup, Near(6)), first);
        assert!(shelf.take_notice().is_none());
    }

    #[test]
    fn a_shape_that_goes_to_and_fro_keeps_its_mesh() {
        let view = |far: f32| {
            Some(View {
                eye: [0.0, 0.0, far],
                rotation: glam::Quat::IDENTITY,
                fov: 60.0,
                near: 0.1,
                bend: 0.0,
            })
        };
        let from = |was: Near, far: f32| was.seen(view(far), [0.0; 3], 0.0);
        let first = from(Near(1), 5.0);
        let turned = (50..200).map(|far| 0.1 * f64::from(far));
        #[expect(clippy::cast_possible_truncation, reason = "a few metres")]
        let turned = turned
            .map(|far| far as f32)
            .find(|far| from(first, *far) != first);
        let turned = turned.expect("another mesh from farther off");
        assert_ne!(
            from(Near(1), turned - 0.1),
            first,
            "it was kept for a while"
        );
        assert_eq!(from(from(first, turned), turned - 0.1), from(first, turned));
    }

    #[test]
    fn a_mesh_fills_its_metre_and_its_rows_stretch_gives_true_normals() {
        for model in [
            Model::ring(0.5, 0.1),
            Model::cuboid(3, 1, 0.2).rounded(0.05),
            Model::stairs(1, 0.6, 0.9, 3),
        ] {
            let shape = made(&model).0;
            let size = Vec3::from_array(shape.size().f32());
            let mesh = surface(shape, Near::LEVEL);
            assert_eq!(
                super::super::meshes::tests::open_edges(&mesh),
                0,
                "{model:?}"
            );
            for corner in &mesh.vertices {
                let at = Vec3::from_array(corner.position);
                assert!(at.abs().max_element() < 0.501, "{model:?} {at}");
                // As the inverse of the row's stretch turns it.
                let normal = Vec3::from_array(corner.normal) / size;
                assert!((normal.length() - 1.0).abs() < 1e-2, "{model:?} {normal}");
            }
        }
    }
}
