use thrum_core::profile::Number;

use crate::{
    Shape, SweepGap, Vector3,
    hull::{Hull, Vertex},
    n,
    predicates::{
        conditioned, conditioned_parts, cross_parts, dot_parts, dot_sum, radial_gap, scale_parts,
    },
};

use super::{finite_sphere, sphere_overrun};

pub(super) fn cast(
    ends: [Vector3; 2],
    radius: Number,
    start: Vector3,
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let [a, b] = ends;
    let offsets = Vertex::relative(a, start).parts();
    let edge = Vertex::relative(b, a).parts();
    let length = motion.length();
    if let Some(hit) = side(offsets, edge, radius, motion, direction, length) {
        // Both cap spheres lie in the infinite cylinder. When the first
        // cylinder intersection is on the side, neither cap can be earlier.
        return Some(hit);
    }

    let shape = Shape::Capsule { ends, radius };
    let Hull::Segment(end_offsets) = Hull::at_ray_end(shape, start, motion) else {
        unreachable!("capsule hull is a segment");
    };
    ends.into_iter()
        .zip(end_offsets)
        .filter_map(|(center, end)| finite_sphere(center - start, end, radius, motion, length))
        .min_by(|first, second| first.0.partial_cmp(&second.0).expect("finite fractions"))
        .or_else(|| {
            // For equal cap radii the entry on a ray inside the cylinder is
            // the cap on the start side of the segment.
            let [near, far] = if dot_sum(direction, edge) >= Number::ZERO {
                end_offsets
            } else {
                [end_offsets[1], end_offsets[0]]
            };
            sphere_overrun(near, radius, motion, direction)
                .or_else(|| sphere_overrun(far, radius, motion, direction))
                .map(|normal| (Number::ONE, normal))
        })
}

fn side(
    [offset, tail]: [Vector3; 2],
    edge: [Vector3; 2],
    radius: Number,
    motion: Vector3,
    direction: Vector3,
    length: Number,
) -> Option<(Number, Vector3)> {
    let axis = edge[0].unit()?;
    let edge_length = edge[0].length();
    let edge = bounded_parts(edge);
    let line = conditioned(motion);
    let transverse = cross_parts([line], edge);
    let rate = transverse[0].length() / line.length();
    if rate == Number::ZERO {
        return None;
    }
    let transverse = bounded_parts(transverse);
    let speed = transverse[0].length();
    let radius_vector = scale_parts(edge, radius);
    let one = [Vector3::AXES[0], Vector3::ZERO];
    let start = cross_parts([offset, tail], edge);
    let start_gap = radial_gap(start, radius_vector, one);
    let projected = dot_parts(start, transverse) / speed;
    if start_gap <= Number::ZERO || projected <= Number::ZERO {
        return None;
    }

    // In the cylinder's cross-section, |v × q|² / |v|² is the
    // squared distance of closest approach. Keep the subtraction
    // from the squared radius in the unnormalised section.
    let perpendicular = cross_parts(start, transverse);
    let chord_squared = -radial_gap(perpendicular, radius_vector, transverse);
    if chord_squared < Number::ZERO {
        return None;
    }
    let chord = chord_squared.sqrt() / speed;
    let end = cross_parts([offset, tail, -motion], edge);
    let projected_end = dot_parts(end, transverse) / speed;
    let endpoint_gap = radial_gap(end, radius_vector, one);
    let remaining = if projected_end > Number::ZERO {
        // The rationalised near root keeps a small endpoint overrun
        // even when almost all the motion is parallel to the axis.
        endpoint_gap / (projected_end + chord)
    } else {
        projected_end - chord
    };
    if remaining > SweepGap::Tolerance.units() * rate {
        return None;
    }

    let fraction = if remaining >= Number::ZERO {
        Number::ONE
    } else {
        (start_gap / (projected + chord) / (rate * length)).min(Number::ONE)
    };
    let beyond = remaining.max(Number::ZERO) / rate;
    let along = dot_sum(
        axis,
        [-offset, -tail, motion * fraction, direction * beyond],
    );
    if along < Number::ZERO || along > edge_length {
        return None;
    }
    // Form the radial direction at entry in the local section, where a
    // rounded world hit point cannot perturb the normal of a small capsule.
    let closest = cross_parts(transverse, perpendicular)[0] / (speed * speed);
    let entry = closest + transverse[0] * (chord / speed);
    let normal = cross_parts([entry], edge)[0].unit().unwrap_or(-direction);
    Some((fraction, normal))
}

// Powers of two keep the line unchanged and bound the products in the chord.
fn bounded_parts(parts: [Vector3; 2]) -> [Vector3; 2] {
    let mut parts = conditioned_parts(parts);
    while parts[0].max_component() >= n(2) {
        parts = parts.map(|part| part / n(2));
    }
    parts
}
