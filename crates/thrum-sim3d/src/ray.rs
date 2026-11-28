use thrum_core::profile::Number;

use crate::{
    QueryError, Shape, SweepGap, Vector3,
    hull::{Hull, Vertex, box_axes},
    n,
    pair::pair,
    predicates::{
        conditioned, conditioned_parts, cross, cylinder_gap, determinant_sum, dot_sum, squared_gap,
        squared_gap_with_terms,
    },
    shape::validate_point,
};

mod capsule;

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
    validate_ray(start, motion)?;
    Ok(ray_validated(start, motion, shape))
}

pub(crate) fn validate_ray(start: Vector3, motion: Vector3) -> Result<(), QueryError> {
    validate_point(start)?;
    if !motion.is_finite() {
        return Err(QueryError::NonFinite);
    }
    let point = Shape::Sphere {
        center: start,
        radius: Number::ZERO,
    };
    point.validate_motion_end(motion)
}

pub(crate) fn ray_validated(start: Vector3, motion: Vector3, shape: Shape) -> Option<RayHit> {
    let point = Shape::Sphere {
        center: start,
        radius: Number::ZERO,
    };
    if !matches!(shape, Shape::Triangle { .. }) {
        let contact = pair(point, shape);
        if contact.gap == Number::ZERO {
            return Some(RayHit {
                fraction: Number::ZERO,
                point: start,
                normal: contact.normal,
                depth: contact.depth,
            });
        }
    }
    let direction = motion.unit()?;
    let contact = match shape {
        Shape::Triangle { corners } => triangle(corners, start, motion),
        Shape::Sphere { center, radius } if radius == Number::ZERO => {
            point_hit(center, start, motion, direction)
        }
        Shape::Capsule {
            ends: [a, b],
            radius,
        } if a == b && radius == Number::ZERO => point_hit(a, start, motion, direction),
        Shape::Capsule {
            ends: [a, b],
            radius,
        } if radius == Number::ZERO => {
            let edge = Vertex::relative(b, a).parts();
            let normal = cross(conditioned(motion), conditioned(edge[0]))
                .cross(conditioned(edge[0]))
                .unit()
                .unwrap_or(-direction);
            segment_hit(
                [a, b].map(|end| {
                    let [head, tail] = Vertex::relative(end, start).parts();
                    [head, tail, Vector3::ZERO]
                }),
                edge,
                motion,
                direction,
                normal,
            )
        }
        Shape::Capsule {
            ends: [a, b],
            radius,
        } if a != b => capsule::cast([a, b], radius, start, motion, direction),
        Shape::Cuboid { center, half_edges } => {
            let mut edges = half_edges.into_iter().filter(|&edge| edge != Vector3::ZERO);
            match (edges.next(), edges.next()) {
                (None, _) => point_hit(center, start, motion, direction),
                (Some(edge), None) => {
                    let [center, tail] = Vertex::relative(center, start).parts();
                    let normal = box_axes(half_edges)
                        .into_iter()
                        .skip(1)
                        .find_map(|axis| {
                            let speed = dot_sum(axis.direction, [motion]);
                            (speed != Number::ZERO).then(|| {
                                if speed > Number::ZERO {
                                    -axis.direction
                                } else {
                                    axis.direction
                                }
                            })
                        })
                        .unwrap_or(-direction);
                    segment_hit(
                        [[center, tail, -edge], [center, tail, edge]],
                        [edge, Vector3::ZERO],
                        motion,
                        direction,
                        normal,
                    )
                }
                _ => cast_solid(shape, start, motion, direction),
            }
        }
        _ => cast_solid(shape, start, motion, direction),
    };
    contact.map(|(fraction, normal)| RayHit {
        fraction,
        point: start + motion * fraction,
        normal,
        depth: Number::ZERO,
    })
}

fn cast_solid(
    shape: Shape,
    start: Vector3,
    motion: Vector3,
    direction: Vector3,
) -> Option<(Number, Vector3)> {
    let end = Hull::at_ray_end(shape, start, motion);
    solid_hit(shape, Hull::new(shape, start), end, motion, direction)
        .or_else(|| solid_overrun(shape, end, motion, direction))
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
    let axis = dominant_axis(motion);
    let [head, tail] = offset;
    point_travel([head, tail, Vector3::ZERO], motion, direction, axis)
        .map(|fraction| (fraction, -direction))
}

fn dominant_axis(motion: Vector3) -> Vector3 {
    let axis = Vector3::AXES
        .into_iter()
        .max_by(|a, b| {
            motion
                .dot(*a)
                .abs()
                .partial_cmp(&motion.dot(*b).abs())
                .expect("finite motion")
        })
        .expect("three axes");
    if motion.dot(axis) < Number::ZERO {
        -axis
    } else {
        axis
    }
}

fn point_travel(
    [head, tail, extent]: [Vector3; 3],
    motion: Vector3,
    direction: Vector3,
    axis: Vector3,
) -> Option<Number> {
    let projected = dot_sum(axis, [head, tail, extent]);
    if projected < Number::ZERO {
        return None;
    }
    let remaining = dot_sum(axis, [head, tail, extent, -motion]);
    if remaining > SweepGap::Tolerance.units() * direction.dot(axis) {
        return None;
    }
    Some(if remaining >= Number::ZERO {
        Number::ONE
    } else {
        (projected / motion.dot(axis)).min(Number::ONE)
    })
}

fn segment_hit(
    ends: [[Vector3; 3]; 2],
    edge: [Vector3; 2],
    motion: Vector3,
    direction: Vector3,
    normal: Vector3,
) -> Option<(Number, Vector3)> {
    let line = conditioned(motion);
    let edge = conditioned_parts(edge);
    let ray = [line, Vector3::ZERO];
    let (axis, rate) = Vector3::AXES
        .map(|axis| (axis, determinant_sum(ray, edge, [axis])))
        .into_iter()
        .max_by(|a, b| {
            a.1.abs()
                .partial_cmp(&b.1.abs())
                .expect("finite determinants")
        })?;
    let [a, b] = ends;
    if rate == Number::ZERO {
        // A parallel ray hits only if it shares the segment's line.
        if Vector3::AXES
            .into_iter()
            .any(|axis| determinant_sum(ray, [axis, Vector3::ZERO], a) != Number::ZERO)
        {
            return None;
        }
        let axis = dominant_axis(motion);
        return [a, b]
            .into_iter()
            .filter_map(|end| point_travel(end, motion, direction, axis))
            .min_by(|a, b| a.partial_cmp(b).expect("finite fractions"))
            .map(|fraction| (fraction, -direction));
    }
    // Intersect the two lines in their most transverse coordinate plane.
    // In that plane the segment endpoints must straddle the ray, and in
    // three dimensions the lines must be coplanar.
    let axis = [
        if rate > Number::ZERO { axis } else { -axis },
        Vector3::ZERO,
    ];
    if determinant_sum(ray, edge, a) != Number::ZERO
        || determinant_sum(ray, axis, a) < Number::ZERO
        || determinant_sum(ray, axis, b) > Number::ZERO
    {
        return None;
    }
    let travel = determinant_sum(edge, axis, a);
    if travel < Number::ZERO {
        return None;
    }
    let [head, tail, extent] = a;
    let remaining = determinant_sum(edge, axis, [head, tail, extent, -motion]);
    if remaining > rate.abs() / line.length() * SweepGap::Tolerance.units() {
        return None;
    }
    let fraction = if remaining >= Number::ZERO {
        Number::ONE
    } else {
        let motion_scale = motion.max_component() / line.max_component();
        (travel / (rate.abs() * motion_scale)).min(Number::ONE)
    };
    Some((fraction, normal))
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
        return sphere_overrun(center, shape.radius(), motion, direction)
            .map(|normal| (Number::ONE, normal));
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

fn sphere_overrun(
    center: Vector3,
    radius: Number,
    motion: Vector3,
    direction: Vector3,
) -> Option<Vector3> {
    let tolerance = SweepGap::Tolerance.units();
    let line = conditioned(motion);
    let length = line.length();
    let projected = dot_sum(line, [center]) / length;
    if projected < Number::ZERO {
        return None;
    }
    // If closest approach is past the allowance, the ray is still
    // approaching at the cutoff. Expand the squared distance there using
    // the projection so rounding a unit displacement cannot move the cutoff.
    if projected > tolerance
        && squared_gap_with_terms(
            Vector3::ZERO,
            center,
            radius,
            [tolerance * tolerance, -(tolerance + tolerance) * projected],
        ) > Number::ZERO
    {
        return None;
    }
    let chord_squared = -cylinder_gap(center, line, radius);
    if chord_squared < Number::ZERO {
        return None;
    }
    let half_chord = chord_squared.sqrt() / length;
    let perpendicular = cross(line, center) / length;
    (-direction * half_chord + direction.cross(perpendicular)).unit()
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
        (Hull::Point(center), Hull::Point(end_center), _)
        | (Hull::Segment([center, _]), Hull::Segment([end_center, _]), _) => {
            finite_sphere(center, end_center, radius, motion, motion.length())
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
    let length = motion.length();
    let perpendicular = cross(motion, center) / length;
    let across = perpendicular.length();
    if projected < Number::ZERO {
        return None;
    }
    // Near tangency a rounded perpendicular length can erase a crossing
    // or move its entry by much more than the length's own roundoff.
    let difference = radius - across;
    let offset = if difference.abs() < radius / n(1024) {
        let chord_squared = -cylinder_gap(center, motion, radius);
        if chord_squared < Number::ZERO {
            return None;
        }
        chord_squared.sqrt() / length
    } else {
        if difference < Number::ZERO {
            return None;
        }
        (difference * (radius + across)).sqrt()
    };
    let time = projected - offset;
    positive_hit(
        time,
        (-direction * offset + direction.cross(perpendicular))
            .unit()
            .unwrap_or(-direction),
    )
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
