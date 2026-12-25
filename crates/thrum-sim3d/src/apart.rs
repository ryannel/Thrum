//! A cheap test that a pair is out of reach, asked before the exact one.
//!
//! Most of the ground a character's bounds reach is not ground it touches. One separating
//! direction, guessed from rounded closest points, proves that in a few operations. The proof
//! holds for any direction, and the margin is far wider than its rounding, so a pair that is
//! called apart is one the exact test would also refuse.

use thrum_core::profile::Number;

use crate::{Shape, Vector3, hull::closest_on_segment, n};

/// Beyond this many metres the margin is too wide for the test to be worth asking.
const FAR: i32 = 512;

/// The convex core of a shape about an origin: up to three corners, and a box's half edges.
struct Core {
    corners: [Vector3; 3],
    half_edges: [Vector3; 3],
    radius: Number,
}

impl Core {
    fn new(shape: Shape, origin: Vector3) -> Self {
        let mut half_edges = [Vector3::ZERO; 3];
        let corners = match shape {
            Shape::Sphere { center, .. } => [center; 3],
            Shape::Capsule { ends: [a, b], .. } => [a, b, b],
            Shape::Cuboid {
                center,
                half_edges: edges,
            } => {
                half_edges = edges;
                [center; 3]
            }
            // The box round it reaches at least as far.
            Shape::Hull { hull, center, axes } => {
                let half = Number::ONE / n(2);
                let [middle, extent] = [hull.high + hull.low, hull.high - hull.low];
                let [middle, extent] = [middle, extent].map(|v| [v.x, v.y, v.z]);
                half_edges = std::array::from_fn(|axis| axes[axis] * (extent[axis] * half));
                let places = axes.iter().zip(middle);
                [places.fold(center, |at, (&axis, along)| at + axis * (along * half)); 3]
            }
            Shape::Triangle { corners } => corners,
        };
        Self {
            corners: corners.map(|corner| corner - origin),
            half_edges,
            radius: shape.radius(),
        }
    }

    /// A point of the core close to another, near enough to give a direction.
    fn near(&self, point: Vector3) -> Vector3 {
        let [a, b, c] = self.corners;
        if b != c {
            return near_triangle(self.corners, point);
        }
        let mut near = if a == b {
            a
        } else {
            closest_on_segment([a, b], point)
        };
        for edge in self.half_edges {
            let square = edge.dot(edge);
            if square > Number::ZERO {
                let along = ((point - a).dot(edge) / square).clamp(-Number::ONE, Number::ONE);
                near = near + edge * along;
            }
        }
        near
    }

    /// How far the core and its radius reach along a direction.
    fn reach(&self, axis: Vector3) -> Number {
        let corners = self.corners.map(|corner| corner.dot(axis));
        self.half_edges
            .iter()
            .fold(corners[0].max(corners[1]).max(corners[2]), |reach, edge| {
                reach + edge.dot(axis).abs()
            })
            + self.radius
    }

    fn scale(&self) -> Number {
        self.corners
            .iter()
            .chain(&self.half_edges)
            .fold(self.radius, |scale, vector| {
                scale.max(vector.max_component())
            })
    }
}

/// Clamp the point into the triangle, over a face or over an edge.
fn near_triangle([a, b, c]: [Vector3; 3], point: Vector3) -> Vector3 {
    let normal = (b - a).cross(c - a);
    let square = normal.dot(normal);
    let mut best = a;
    let mut distance = None;
    let mut inside = square > Number::ZERO;
    for [start, end] in [[a, b], [b, c], [c, a]] {
        let outward = normal.cross(end - start).dot(point - start) < Number::ZERO;
        if outward {
            inside = false;
            let candidate = closest_on_segment([start, end], point);
            let offset = point - candidate;
            let square = offset.dot(offset);
            if distance.is_none_or(|distance| square < distance) {
                best = candidate;
                distance = Some(square);
            }
        }
    }
    if inside {
        point - normal * ((point - a).dot(normal) / square)
    } else {
        best
    }
}

/// Whether a mover certainly stays further than `gap` from a shape all the way along a motion.
/// A false answer says nothing.
pub(crate) fn apart(mover: Shape, motion: Vector3, struck: Shape, gap: Number) -> bool {
    let origin = mover.reference();
    let mover = Core::new(mover, origin);
    let struck = Core::new(struck, origin);
    let scale = mover
        .scale()
        .max(struck.scale())
        .max(motion.max_component());
    if scale > n(FAR) {
        return false;
    }
    // Two steps between the closest points settle on a pair that is good enough.
    let square = motion.dot(motion);
    let (mut from, mut on) = (Vector3::ZERO, struck.corners[0]);
    let mut time = Number::ONE / n(2);
    for _ in 0..2 {
        let near = mover.near(on - motion * time);
        if square > Number::ZERO {
            time = ((on - near).dot(motion) / square).clamp(Number::ZERO, Number::ONE);
        }
        from = near + motion * time;
        on = struck.near(from);
    }
    let Some(axis) = (from - on).unit() else {
        return false;
    };
    let margin = Number::ONE / n(512) + scale / n(1 << 16);
    let low = motion.dot(axis).min(Number::ZERO) - mover.reach(-axis);
    low - struck.reach(axis) > gap + margin
}
