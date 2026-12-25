//! The unit shapes a `Model` is made of. Each fills one metre on every axis about its centre.
//!
//! Every surface is closed: neighbouring faces meet at the very same points, which the shadow
//! passes need to know how thick a caster is.
use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use thrum_render::synthetic::{SyntheticMesh, SyntheticVertex};

/// Which unit mesh a row draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mesh {
    Cuboid,
    Ball,
    Tube,
    Cone,
    /// The upper half of a ball, for a capsule's ends.
    Dome,
    /// The two parts of a car's own wheel, with their axle upright.
    Tyre,
    Rim,
}

impl Mesh {
    pub(super) const ALL: [Self; 7] = [
        Self::Cuboid,
        Self::Ball,
        Self::Tube,
        Self::Cone,
        Self::Dome,
        Self::Tyre,
        Self::Rim,
    ];

    pub(super) fn build(self) -> SyntheticMesh {
        match self {
            Self::Cuboid => cuboid(),
            Self::Ball => lathe(&arc(2 * QUARTER, PI)),
            Self::Tube => lathe(&[
                ring(0.0, 0.5, [0.0, 1.0]),
                ring(0.5, 0.5, [0.0, 1.0]),
                ring(0.5, 0.5, [1.0, 0.0]),
                ring(0.5, -0.5, [1.0, 0.0]),
                ring(0.5, -0.5, [0.0, -1.0]),
                ring(0.0, -0.5, [0.0, -1.0]),
            ]),
            // The side of a cone as tall as it is wide leans out by one for every two down. Its
            // light runs evenly round only in quads, so few of its faces are the tip's triangles.
            Self::Cone => lathe(&[
                ring(0.0, 0.5, [2.0, 1.0]),
                ring(0.0625, 0.375, [2.0, 1.0]),
                ring(0.25, 0.0, [2.0, 1.0]),
                ring(0.5, -0.5, [2.0, 1.0]),
                ring(0.5, -0.5, [0.0, -1.0]),
                ring(0.0, -0.5, [0.0, -1.0]),
            ]),
            Self::Dome => {
                let mut profile = arc(QUARTER, PI / 2.0);
                profile.push(ring(0.5, 0.0, [0.0, -1.0]));
                profile.push(ring(0.0, 0.0, [0.0, -1.0]));
                lathe(&profile)
            }
            Self::Tyre => super::wheels::tyre(),
            Self::Rim => super::wheels::rim(),
        }
    }
}

/// Steps from the top of a ball to its middle, and around it.
const QUARTER: u32 = 8;
const TURNS: u32 = 32;

/// A radius, a height and an outward normal.
type Ring = ([f32; 2], [f32; 2]);

const fn ring(radius: f32, height: f32, normal: [f32; 2]) -> Ring {
    ([radius, height], normal)
}

/// Rings of a ball from its top through an angle.
#[expect(clippy::cast_precision_loss, reason = "a ball has a few dozen steps")]
fn arc(steps: u32, angle: f32) -> Vec<Ring> {
    (0..=steps)
        .map(|step| {
            let (sin, cos) = (angle * step as f32 / steps as f32).sin_cos();
            // The poles and the middle close exactly, whatever the sine of a rounded angle says.
            let (sin, cos) = match step {
                0 => (0.0, 1.0),
                _ if step == 2 * QUARTER => (0.0, -1.0),
                _ if step == QUARTER => (1.0, 0.0),
                _ => (sin, cos),
            };
            ring(0.5 * sin, 0.5 * cos, [sin, cos])
        })
        .collect()
}

pub(super) fn vertex(position: Vec3, normal: Vec3, uv: [f32; 2]) -> SyntheticVertex {
    let axis = if normal.z.abs() < 0.9 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let tangent = axis.cross(normal).normalize();
    SyntheticVertex {
        position: position.to_array(),
        normal: normal.to_array(),
        uv,
        tangent: tangent.extend(1.0).to_array(),
    }
}

fn cuboid() -> SyntheticMesh {
    let (mut vertices, mut indices) = (Vec::with_capacity(24), Vec::with_capacity(36));
    for (axis, sign) in [
        (0, -1.0),
        (0, 1.0),
        (1, -1.0),
        (1, 1.0),
        (2, -1.0),
        (2, 1.0),
    ] {
        let mut normal = Vec3::ZERO;
        normal[axis] = sign;
        let mut across = Vec3::ZERO;
        across[(axis + 1) % 3] = 1.0;
        let up = normal.cross(across);
        let base = u32::try_from(vertices.len()).expect("24 vertices");
        for [a, b] in [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]] {
            let position = normal * 0.5 + across * a + up * b;
            vertices.push(vertex(position, normal, [a + 0.5, b + 0.5]));
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
    }
    SyntheticMesh { vertices, indices }
}

/// Turn a profile, from the top down, about the upright axis.
#[expect(clippy::cast_precision_loss, reason = "a mesh has a few dozen steps")]
pub(super) fn lathe(profile: &[Ring]) -> SyntheticMesh {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (row, &([radius, height], normal)) in profile.iter().enumerate() {
        let normal = Vec2::from_array(normal).normalize();
        for turn in 0..=TURNS {
            let (sin, cos) = (TAU * (turn % TURNS) as f32 / TURNS as f32).sin_cos();
            vertices.push(vertex(
                Vec3::new(radius * cos, height, radius * sin),
                Vec3::new(normal.x * cos, normal.y, normal.x * sin),
                [
                    turn as f32 / TURNS as f32,
                    row as f32 / (profile.len() - 1) as f32,
                ],
            ));
        }
    }
    let at = |index: u32| Vec3::from_array(vertices[index as usize].position);
    for row in 0..u32::try_from(profile.len() - 1).expect("a short profile") {
        for turn in 0..TURNS {
            let above = row * (TURNS + 1) + turn;
            let below = above + TURNS + 1;
            for corners in [[above, above + 1, below], [above + 1, below + 1, below]] {
                let [a, b, c] = corners.map(at);
                if (b - a).cross(c - a).length_squared() > 1e-12 {
                    indices.extend(corners);
                }
            }
        }
    }
    SyntheticMesh { vertices, indices }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// How many edges of a mesh are not shared by two faces that run opposite ways.
    pub(in crate::game::play::hosted) fn open_edges(mesh: &SyntheticMesh) -> usize {
        // An exact key, with one zero.
        let key = |index: u32| {
            mesh.vertices[index as usize]
                .position
                .map(|axis| (axis + 0.0).to_bits())
        };
        let mut edges = std::collections::HashMap::<_, i32>::new();
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                let (from, to) = (key(from), key(to));
                let (edge, way) = if from < to {
                    ((from, to), 1)
                } else {
                    ((to, from), -1)
                };
                *edges.entry(edge).or_default() += way;
            }
        }
        edges.values().filter(|ways| **ways != 0).count()
    }

    #[test]
    fn every_mesh_is_closed_faces_outward_and_fits_its_unit() {
        for mesh in Mesh::ALL {
            let built = mesh.build();
            let mut volume = 0.0;
            for &[a, b, c] in built.indices.as_chunks::<3>().0 {
                let [p, q, r] = [a, b, c]
                    .map(|index| Vec3::from_array(built.vertices[index as usize].position));
                volume += p.dot(q.cross(r)) / 6.0;
                let face = (q - p).cross(r - p);
                let normal = Vec3::from_array(built.vertices[a as usize].normal);
                assert!(
                    face.dot(normal) > 0.0,
                    "{mesh:?} has a face turned inside out"
                );
            }
            assert_eq!(open_edges(&built), 0, "{mesh:?} is open");
            let full = match mesh {
                Mesh::Cuboid => 1.0,
                Mesh::Ball => PI / 6.0,
                Mesh::Tube => PI / 4.0,
                Mesh::Cone | Mesh::Dome => PI / 12.0,
                // Half of the disc that the tyre is cut from, and a rim that is mostly air.
                Mesh::Tyre => 0.346,
                Mesh::Rim => 0.085,
            };
            assert!(
                (volume / full - 1.0).abs() < 0.03,
                "{mesh:?} holds {volume}"
            );
        }
    }
}
