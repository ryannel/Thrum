//! Simple solid shapes drawn beside the mesh, so a viewer can see what is solid: opaque, depth-tested
//! and lit by a fixed light.

use bytemuck::{Pod, Zeroable};
use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::batch::{Payload, rgba};

/// A solid shape the overlay draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlaySolid {
    /// An oriented box: `center` plus or minus each half edge, as `thrum_sim3d`'s `solid_box` takes them.
    Box {
        /// Its centre.
        center: Vector3,
        /// Its three half edges.
        half_edges: [Vector3; 3],
        /// Linear RGB as it should look on screen; alpha is ignored, the box is opaque.
        colour: [f32; 4],
    },
    /// An upright capsule standing on `base`.
    Capsule {
        /// The lowest point of its foot.
        base: Vector3,
        /// From its foot to its top, both caps included.
        height: Number,
        /// Its radius.
        radius: Number,
        /// Linear RGB as it should look on screen; alpha is ignored, the capsule is opaque.
        colour: [f32; 4],
    },
}

/// One corner of a lit solid triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct SolidVertex {
    pub(crate) position: [f32; 3],
    pub(crate) colour: u32,
    pub(crate) normal: [f32; 3],
    pub(crate) padding: u32,
}

/// Segments round a capsule.
pub(crate) const CAPSULE_SEGMENTS: usize = 16;
/// Bands from a capsule's foot to its top across both caps; the cylinder adds one more.
pub(crate) const CAPSULE_BANDS: usize = 8;

fn float(value: Number) -> f32 {
    f32::from_bits(value.to_bits())
}

fn point(vector: Vector3) -> [f32; 3] {
    [float(vector.x), float(vector.y), float(vector.z)]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f32; 3], by: f32) -> [f32; 3] {
    [a[0] * by, a[1] * by, a[2] * by]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let length = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if length > 0.0 {
        scale(a, 1.0 / length)
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn finite(points: &[[f32; 3]]) -> bool {
    points.iter().flatten().all(|value| value.is_finite())
}

fn solid_box(out: &mut Vec<SolidVertex>, center: Vector3, half_edges: [Vector3; 3], colour: u32) {
    let c = point(center);
    let e = half_edges.map(point);
    if !finite(&[c, e[0], e[1], e[2]]) {
        return;
    }
    // Each face: its axis, then the two axes across it.
    for (axis, across) in [(0, [1, 2]), (1, [2, 0]), (2, [0, 1])] {
        for sign in [1.0_f32, -1.0] {
            let middle = add(c, scale(e[axis], sign));
            let normal = unit(scale(e[axis], sign));
            let (u, w) = (e[across[0]], scale(e[across[1]], sign));
            let corner = |a: f32, b: f32| add(add(middle, scale(u, a)), scale(w, b));
            let quad = [
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ];
            for index in [0, 1, 2, 0, 2, 3] {
                out.push(SolidVertex {
                    position: quad[index],
                    colour,
                    normal,
                    padding: 0,
                });
            }
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "small segment and band counts")]
fn capsule(out: &mut Vec<SolidVertex>, base: Vector3, height: Number, radius: Number, colour: u32) {
    let foot = point(base);
    let (height, radius) = (float(height), float(radius));
    if !(finite(&[foot]) && radius > 0.0 && radius.is_finite() && height.is_finite()) {
        return;
    }
    let radius = radius.min(height * 0.5).max(1e-4);
    let low = add(foot, [0.0, radius, 0.0]);
    let high = add(foot, [0.0, height.max(2.0 * radius) - radius, 0.0]);
    // Rings from the foot to the top; the equator appears twice, once on each cap's centre.
    let half = CAPSULE_BANDS / 2;
    let rings: Vec<(f32, [f32; 3])> = (0..=half)
        .map(|ring| (ring, low))
        .chain((half..=CAPSULE_BANDS).map(|ring| (ring, high)))
        .map(|(ring, centre)| {
            let latitude = (ring as f32 / CAPSULE_BANDS as f32 - 0.5) * std::f32::consts::PI;
            (latitude, centre)
        })
        .collect();
    let at = |(latitude, centre): (f32, [f32; 3]), segment: usize| {
        let longitude = segment as f32 / CAPSULE_SEGMENTS as f32 * std::f32::consts::TAU;
        let normal = [
            latitude.cos() * longitude.cos(),
            latitude.sin(),
            latitude.cos() * longitude.sin(),
        ];
        SolidVertex {
            position: add(centre, scale(normal, radius)),
            colour,
            normal,
            padding: 0,
        }
    };
    for pair in rings.windows(2) {
        for segment in 0..CAPSULE_SEGMENTS {
            let next = (segment + 1) % CAPSULE_SEGMENTS;
            let quad = [
                at(pair[0], segment),
                at(pair[0], next),
                at(pair[1], next),
                at(pair[1], segment),
            ];
            out.extend([0, 2, 1, 0, 3, 2].map(|index| quad[index]));
        }
    }
}

/// Every solid as lit triangles.
pub(crate) fn solids(list: &[OverlaySolid]) -> Payload {
    let mut vertices = Vec::new();
    for solid in list {
        match *solid {
            OverlaySolid::Box {
                center,
                half_edges,
                colour,
            } => solid_box(&mut vertices, center, half_edges, rgba(opaque(colour))),
            OverlaySolid::Capsule {
                base,
                height,
                radius,
                colour,
            } => capsule(&mut vertices, base, height, radius, rgba(opaque(colour))),
        }
    }
    Payload {
        bytes: bytemuck::cast_slice(&vertices).to_vec(),
        counts: [u32::try_from(vertices.len()).unwrap_or(u32::MAX), 0, 0, 0],
    }
}

fn opaque([r, g, b, _]: [f32; 4]) -> [f32; 4] {
    [r, g, b, 1.0]
}

#[cfg(test)]
mod tests;
