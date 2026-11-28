use thrum_core::profile::Number;

use crate::{
    QueryError, Shape, SweepGap, Vector3,
    hull::{Hull, Vertex, box_axes, closest_on_segment},
    n,
    pair::pair,
    predicates::{
        conditioned, conditioned_parts, cross, cylinder_gap, determinant_sum, dot_sum, squared_gap,
    },
    shape::validate_point,
};

/// First contact of a ray with a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// Fraction of the supplied motion from zero through one.
    pub fraction: Number,
    /// Point on the ray, in world coordinates.
    pub point: Vector3,
    /// Unit direction out of the struck shape.
    pub normal: Vector3,
    /// Initial depth, or zero for an exterior hit.
    pub depth: Number,
}

/// Cast from `start` to `start + motion` against a shape. A forward entry
/// within the contact tolerance along the ray beyond its end is reported at
/// fraction one, with the entry normal.
///
/// # Errors
/// Returns the input fault for an invalid shape, start or motion.
pub fn ray(start: Vector3, motion: Vector3, shape: Shape) -> Result<Option<RayHit>, QueryError> {
    shape.validate()?;
    validate_point(start)?;
    if !motion.is_finite() {
        return Err(QueryError::NonFinite);
    }
    let point = Shape::Sphere {
        center: start,
        radius: Number::ZERO,
    };
    point.validate_motion_end(motion)?;
    if !matches!(shape, Shape::Triangle { .. }) {
        let contact = pair(point, shape);
        if contact.gap == Number::ZERO {
            return Ok(Some(RayHit {
                fraction: Number::ZERO,
                point: start,
                normal: contact.normal,
                depth: contact.depth,
            }));
        }
    }
    let Some(direction) = motion.unit() else {
        return Ok(None);
    };
    let contact = match shape {
        Shape::Triangle { corners } => triangle(corners, start, motion),
        Shape::Sphere { center, radius } if radius == Number::ZERO => {
            point_hit(center, start, motion, direction)
        }
        Shape::Capsule {
            ends: [a, b],
            radius,
        } if a == b && radius == Number::ZERO => point_hit(a, start, motion, direction),
        Shape::Cuboid { center, half_edges } if half_edges == [Vector3::ZERO; 3] => {
            point_hit(center, start, motion, direction)
        }
        _ => {
            let end = Hull::at_ray_end(shape, start, motion);
            solid_hit(shape, Hull::new(shape, start), end, motion, direction)
                .or_else(|| solid_overrun(shape, end, motion, direction))
        }
    };
    Ok(contact.map(|(fraction, normal)| RayHit {
        fraction,
        point: start + motion * fraction,
        normal,
        depth: Number::ZERO,
    }))
}

fn point_hit(
    center: Vector3,
    start: Vector3,
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let line = conditioned(motion);
    let offset = Vertex::relative(center, start).parts();
    let scaled_offset = conditioned_parts(offset);
    if Vector3::AXES
        .into_iter()
        .any(|axis| determinant_sum(scaled_offset, [line, Vector3::ZERO], [axis]) != Number::ZERO)
    {
        return None;
    }
    // Once collinearity is known, use the dominant coordinate for the time
    // and for the signed overrun. Subtraction tails still matter at the end.
    let axis = Vector3::AXES.into_iter().max_by(|a, b| {
        motion
            .dot(*a)
            .abs()
            .partial_cmp(&motion.dot(*b).abs())
            .expect("finite motion")
    })?;
    let axis = if motion.dot(axis) < Number::ZERO {
        -axis
    } else {
        axis
    };
    let [distance, tail] = offset;
    let projected = dot_sum(axis, [distance, tail]);
    if projected < Number::ZERO {
        return None;
    }
    let remaining = dot_sum(axis, [distance, tail, -motion]);
    if remaining > SweepGap::Tolerance.units() * direction.dot(axis) {
        return None;
    }
    let fraction = if remaining >= Number::ZERO {
        Number::ONE
    } else {
        (projected / motion.dot(axis)).min(Number::ONE)
    };
    Some((fraction, -direction))
}

fn solid_overrun(
    shape: Shape,
    end: Hull,
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let tolerance = SweepGap::Tolerance.units();
    let sphere_center = match (end, shape) {
        (Hull::Point(center), _) => Some(center),
        (Hull::Segment([center, _]), Shape::Capsule { ends: [a, b], .. }) if a == b => Some(center),
        _ => None,
    };
    if let Some(center) = sphere_center {
        let (distance, normal) = sphere(center, shape.radius(), motion)?;
        return (distance <= tolerance).then_some((Number::ONE, normal));
    }
    // Cover the allowance in the endpoint frame with a power-of-two copy of
    // the input motion. Normalising the displacement would change its line.
    let line = conditioned(motion);
    let mut length = line.length();
    let mut scale = Number::ONE;
    while length >= tolerance * n(2) {
        scale = scale / n(2);
        length = length / n(2);
    }
    let span = line * scale;
    let (fraction, normal) = solid_hit(shape, end, end.translated(-span), span, direction)?;
    (fraction * length <= tolerance).then_some((Number::ONE, normal))
}

fn solid_hit(
    shape: Shape,
    start: Hull,
    end: Hull,
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let radius = shape.radius();
    match (start, end, shape) {
        (Hull::Point(center), Hull::Point(end_center), _) => {
            finite_sphere(center, end_center, radius, motion, motion.length())
        }
        (Hull::Segment(ends), Hull::Segment(end_offsets), Shape::Capsule { ends: [a, b], .. }) => {
            capsule(ends, end_offsets, b - a, radius, motion, direction)
        }
        (
            Hull::Box { center, half_edges },
            Hull::Box {
                center: end_center, ..
            },
            _,
        ) => cuboid(center, end_center, half_edges, motion, direction),
        _ => unreachable!("both ray frames contain the same solid"),
    }
}

fn finite_sphere(
    center: Vector3,
    end_center: Vector3,
    radius: Number,
    direction: Vector3,
    length: Number,
) -> Option<(Number, Vector3)> {
    // Ahead of the closest approach the endpoint must already be inside the
    // sphere. Compare in the endpoint's local frame before rounding a time.
    let toward = dot_sum(conditioned(direction), [end_center]);
    if toward >= Number::ZERO {
        let side = squared_gap(Vector3::ZERO, end_center, radius);
        if side > Number::ZERO {
            return None;
        }
        if side == Number::ZERO {
            let normal = (-end_center).unit().or_else(|| (-direction).unit())?;
            return Some((Number::ONE, normal));
        }
    }
    let (time, normal) = sphere(center, radius, direction)?;
    Some(((time / length).min(Number::ONE), normal))
}

fn sphere(center: Vector3, radius: Number, motion: Vector3) -> Option<(Number, Vector3)> {
    let direction = motion.unit()?;
    let projected = center.dot(direction);
    // Keep the supplied direction for the parallel test. Rounding it to a
    // unit vector first can make a ray miss an exactly collinear point.
    let motion = conditioned(motion);
    let perpendicular = cross(motion, center) / motion.length();
    let across = perpendicular.length();
    if projected < Number::ZERO || across > radius {
        return None;
    }
    let offset = ((radius - across) * (radius + across)).sqrt();
    let time = projected - offset;
    positive_hit(
        time,
        (-direction * offset + direction.cross(perpendicular))
            .unit()
            .unwrap_or(-direction),
    )
}

fn capsule(
    ends: [Vector3; 2],
    end_offsets: [Vector3; 2],
    edge: Vector3,
    radius: Number,
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let [a, b] = ends;
    let [end_a, end_b] = end_offsets;
    let Some(axis) = edge.unit() else {
        return finite_sphere(a, end_a, radius, motion, motion.length());
    };
    let mut hit = [(a, end_a), (b, end_b)]
        .into_iter()
        .filter_map(|(center, end)| finite_sphere(center, end, radius, motion, motion.length()))
        .min_by(|first, second| first.0.partial_cmp(&second.0).expect("finite times"));
    let line = conditioned(motion);
    let edge_direction = conditioned(edge);
    let transverse = cross(line, edge_direction);
    if transverse != Vector3::ZERO {
        let edge_length = edge_direction.length();
        let center = cross(a, edge_direction) / edge_length;
        let speed = transverse.length() / (line.length() * edge_length);
        let toward = dot_sum(transverse, [cross(end_a, edge_direction)]);
        let fraction = if toward >= Number::ZERO {
            let gap = cylinder_gap(end_a, edge_direction, radius);
            if gap > Number::ZERO {
                return hit;
            }
            (gap == Number::ZERO).then_some(Number::ONE)
        } else {
            None
        };
        let fraction = fraction.or_else(|| {
            let (when, _) = sphere(center, radius, transverse)?;
            Some((when / (speed * motion.length())).min(Number::ONE))
        });
        if let Some(fraction) = fraction {
            let point = motion * fraction;
            let along = (point - a).dot(axis);
            if along >= Number::ZERO
                && along <= edge.length()
                && hit.is_none_or(|(previous, _)| fraction < previous)
            {
                let normal = if radius == Number::ZERO {
                    // A line has no radial displacement at contact. Use the
                    // incoming direction in the plane perpendicular to it.
                    transverse.cross(axis).unit().unwrap_or(-direction)
                } else {
                    let nearest = closest_on_segment(ends, point);
                    (point - nearest).unit().unwrap_or(-direction)
                };
                hit = Some((fraction, normal));
            }
        }
    }
    hit
}

fn cuboid(
    center: Vector3,
    end_center: Vector3,
    half_edges: [Vector3; 3],
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let mut lower = Number::ZERO;
    let mut upper = Number::ONE;
    let mut normal = -direction;
    for axis in box_axes(half_edges) {
        let along = axis.scaled_direction();
        let speed = dot_sum(along, [motion]);
        let to_near = dot_sum(along, [center, -axis.edge]);
        let to_far = dot_sum(along, [center, axis.edge]);
        if speed == Number::ZERO {
            if to_near > Number::ZERO || to_far < Number::ZERO {
                return None;
            }
            continue;
        }
        let (entry, exit, entry_edge, outward) = if speed > Number::ZERO {
            (to_near, to_far, -axis.edge, -axis.direction)
        } else {
            (to_far, to_near, axis.edge, axis.direction)
        };
        let remaining = dot_sum(along, [end_center, entry_edge]);
        if (remaining > Number::ZERO && speed > Number::ZERO)
            || (remaining < Number::ZERO && speed < Number::ZERO)
        {
            return None;
        }
        let near = if remaining == Number::ZERO {
            Number::ONE
        } else {
            (entry / speed).min(Number::ONE)
        };
        let far = exit / speed;
        if near > lower {
            lower = near;
            normal = outward;
        }
        upper = upper.min(far);
        if lower > upper {
            return None;
        }
    }
    positive_hit(lower, normal)
}

fn triangle([a, b, c]: [Vector3; 3], start: Vector3, motion: Vector3) -> Option<(Number, Vector3)> {
    let [first, second] =
        [b, c].map(|corner| conditioned_parts(Vertex::relative(corner, a).parts()));
    let line = conditioned(motion);
    let speed = determinant_sum(first, second, [line]);
    if speed == Number::ZERO {
        return None;
    }
    let forward = speed > Number::ZERO;
    let [offset, tail] = Vertex::relative(a, start).parts();
    let toward_plane = determinant_sum(first, second, [offset, tail]);
    if toward_plane != Number::ZERO && (toward_plane > Number::ZERO) != forward {
        return None;
    }
    let remaining = determinant_sum(first, second, [offset, tail, -motion]);
    let beyond_end = remaining != Number::ZERO && (remaining > Number::ZERO) == forward;
    if beyond_end {
        let rate = speed.abs() / line.length();
        if remaining.abs() > rate * SweepGap::Tolerance.units() {
            return None;
        }
    }
    // The determinant of each edge and the ray gives the sign of the
    // opposite barycentric coordinate without rounding a point onto the plane.
    let [a, b, c] =
        [a, b, c].map(|corner| conditioned_parts(Vertex::relative(corner, start).parts()));
    for (from, to) in [(a, b), (b, c), (c, a)] {
        let side = determinant_sum(from, to, [line]);
        if side != Number::ZERO && (side > Number::ZERO) != forward {
            return None;
        }
    }
    let fraction = if toward_plane == Number::ZERO {
        Number::ZERO
    } else if remaining == Number::ZERO || beyond_end {
        Number::ONE
    } else {
        let motion_scale = motion.max_component() / line.max_component();
        (toward_plane / (speed * motion_scale)).min(Number::ONE)
    };
    let [x, y, z] = Vector3::AXES.map(|axis| determinant_sum(first, second, [axis]));
    let normal = Vector3::new(x, y, z).unit()?;
    Some((fraction, if forward { -normal } else { normal }))
}

fn positive_hit(time: Number, normal: Vector3) -> Option<(Number, Vector3)> {
    (time >= Number::ZERO).then_some((time, normal))
}
