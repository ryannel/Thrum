use thrum_core::profile::Number;

use crate::{
    QueryError, Shape, SweepGap, Vector3,
    hull::{Hull, box_axes, closest_on_segment},
    pair::pair,
    predicates::{conditioned, cross, cylinder_gap, determinant, dot_sum, squared_gap},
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
    let end = Hull::at_ray_end(shape, start, motion);
    let contact =
        finite_hit(shape, Hull::new(shape, start), end, motion, direction).or_else(|| {
            if matches!(shape, Shape::Triangle { .. }) {
                return None;
            }
            // Cast the allowance in the endpoint frame, without extending the
            // input motion or rounding the endpoint into a new world position.
            let allowance = direction * SweepGap::Tolerance.units();
            finite_hit(shape, end, end.translated(-allowance), allowance, direction)
                .map(|(_, normal)| (Number::ONE, normal))
        });
    Ok(contact.map(|(fraction, normal)| RayHit {
        fraction,
        point: start + motion * fraction,
        normal,
        depth: Number::ZERO,
    }))
}

fn finite_hit(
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
        (
            Hull::Triangle(offsets),
            Hull::Triangle([end_a, _, _]),
            Shape::Triangle { corners: [a, b, c] },
        ) => triangle(
            offsets.map(|vertex| vertex.point),
            end_a.point,
            [b - a, c - a],
            motion,
        ),
        _ => unreachable!("both ray frames contain the same shape"),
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
                let nearest = closest_on_segment(ends, point);
                hit = Some((fraction, (point - nearest).unit().unwrap_or(-direction)));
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

fn triangle(
    [a, b, c]: [Vector3; 3],
    end_a: Vector3,
    edges: [Vector3; 2],
    motion: Vector3,
) -> Option<(Number, Vector3)> {
    let [first, second] = edges.map(conditioned);
    let speed = determinant(first, second, motion);
    if speed == Number::ZERO {
        return None;
    }
    let forward = speed > Number::ZERO;
    let toward_plane = determinant(first, second, a);
    if toward_plane != Number::ZERO && (toward_plane > Number::ZERO) != forward {
        return None;
    }
    let remaining = determinant(first, second, end_a);
    let beyond_end = remaining != Number::ZERO && (remaining > Number::ZERO) == forward;
    if beyond_end {
        // The determinant grows linearly along the supplied ray. Scaling by
        // powers of two retains its direction even for a very short motion.
        let line = conditioned(motion);
        let rate = determinant(first, second, line).abs() / line.length();
        if remaining.abs() > rate * SweepGap::Tolerance.units() {
            return None;
        }
    }
    // The determinant of each edge and the ray gives the sign of the
    // opposite barycentric coordinate without rounding a point onto the plane.
    for (from, to) in [(a, b), (b, c), (c, a)] {
        let side = determinant(conditioned(from), conditioned(to), conditioned(motion));
        if side != Number::ZERO && (side > Number::ZERO) != forward {
            return None;
        }
    }
    let fraction = if remaining == Number::ZERO || beyond_end {
        Number::ONE
    } else {
        (toward_plane / speed).min(Number::ONE)
    };
    let normal = cross(first, second).unit()?;
    Some((fraction, if forward { -normal } else { normal }))
}

fn positive_hit(time: Number, normal: Vector3) -> Option<(Number, Vector3)> {
    (time >= Number::ZERO).then_some((time, normal))
}
