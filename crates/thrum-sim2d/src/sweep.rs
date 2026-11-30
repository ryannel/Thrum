use thrum_core::profile::{Number as N, Vector};

use crate::{QueryError, valid};

/// Relative contact tolerance for sweeps, scaled by the largest coordinate or size, at least one.
pub const CONTACT_TOLERANCE: N = N::literal(1.0 / 1_048_576.0);

/// A circle's centre over one straight leg.
#[derive(Clone, Copy, Debug)]
pub struct CircleMotion {
    /// Centre at the start.
    pub from: Vector,
    /// Centre at the end.
    pub to: Vector,
    /// Radius throughout the leg.
    pub radius: N,
}

/// First contact between two straight circle paths, in the mover's coordinates.
#[derive(Clone, Copy, Debug)]
pub struct CircleContact {
    /// Fraction of the leg elapsed when contact occurred.
    pub fraction: N,
    /// Position of the mover's centre at contact.
    pub mover_position: Vector,
    /// Point on the struck circle closest to the mover's centre.
    pub point: Vector,
    /// Unit direction out of the struck circle. Coincident centres use positive y.
    pub normal: Vector,
    /// Starting penetration along the normal, or zero for contact without penetration.
    pub depth: N,
    /// Displacement from the contact position to the end of the mover's leg.
    pub remaining_motion: Vector,
    /// Relative displacement along the normal over the full leg, positive for closing.
    pub approach: N,
}

/// Find first contact along two simultaneous, straight paths.
///
/// A contact present at the start is reported for any direction of travel.
///
/// # Errors
/// A path has a non-finite or out-of-domain endpoint or radius.
pub fn sweep_circles(
    mover: CircleMotion,
    struck: CircleMotion,
) -> Result<Option<CircleContact>, QueryError> {
    if !mover.valid() || !struck.valid() {
        return Err(QueryError::Query);
    }
    Ok(contact(mover, struck))
}

fn contact(mover: CircleMotion, struck: CircleMotion) -> Option<CircleContact> {
    let start = sub(mover.from, struck.from);
    let motion = sub(mover.to, mover.from);
    let struck_motion = sub(struck.to, struck.from);
    let relative = sub(motion, struck_motion);
    let radius = mover.radius + struck.radius;
    let distance = length(start);
    let separation = distance - radius;
    let tolerance = CONTACT_TOLERANCE * mover.scale().max(struck.scale());
    let (fraction, depth) = if separation <= tolerance {
        let depth = if separation < -tolerance {
            -separation
        } else {
            N::ZERO
        };
        (N::ZERO, depth)
    } else {
        (first_fraction(start, relative, radius, distance)?, N::ZERO)
    };
    let struck_position = if fraction == N::ZERO {
        struck.from
    } else {
        add_scaled(struck.from, struck_motion, fraction)
    };
    let normal = unit(add_scaled(start, relative, fraction));
    let point = add_scaled(struck_position, normal, struck.radius);
    Some(pack_contact(
        mover, relative, fraction, normal, point, depth,
    ))
}

impl CircleMotion {
    fn valid(self) -> bool {
        [self.from.x, self.from.y, self.to.x, self.to.y, self.radius]
            .into_iter()
            .all(valid)
            && self.radius >= N::ZERO
    }

    fn scale(self) -> N {
        self.from
            .x
            .abs()
            .max(self.from.y.abs())
            .max(self.radius)
            .max(N::ONE)
    }
}

fn first_fraction(start: Vector, relative: Vector, radius: N, distance: N) -> Option<N> {
    let travel = length(relative);
    if travel == N::ZERO {
        return None;
    }
    let direction = unit(relative);
    let ahead = -dot(start, direction);
    if ahead <= N::ZERO {
        return None;
    }
    let side = (start.x * direction.y - start.y * direction.x).abs();
    if side > radius {
        return None;
    }

    // Use the smaller root as c / (b + sqrt(discriminant)) to avoid cancelling
    // the displacement to an early contact. Distances in this domain cannot
    // overflow binary32 when squared.
    let half_chord = ((radius - side) * (radius + side)).sqrt();
    let along = (distance - radius) * ((distance + radius) / (ahead + half_chord));
    let fraction = along / travel;
    (fraction <= N::ONE).then_some(fraction)
}

pub(crate) fn sub(a: Vector, b: Vector) -> Vector {
    Vector {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}

fn dot(a: Vector, b: Vector) -> N {
    a.x * b.x + a.y * b.y
}

pub(crate) fn add_scaled(a: Vector, b: Vector, scale: N) -> Vector {
    Vector {
        x: a.x + b.x * scale,
        y: a.y + b.y * scale,
    }
}

pub(crate) fn length(vector: Vector) -> N {
    let scale = vector.x.abs().max(vector.y.abs());
    if scale == N::ZERO {
        return N::ZERO;
    }
    let unit = Vector {
        x: vector.x / scale,
        y: vector.y / scale,
    };
    scale * dot(unit, unit).sqrt()
}

pub(crate) fn unit(vector: Vector) -> Vector {
    let scale = vector.x.abs().max(vector.y.abs());
    if scale == N::ZERO {
        return Vector {
            x: N::ZERO,
            y: N::ONE,
        };
    }
    let scaled = Vector {
        x: vector.x / scale,
        y: vector.y / scale,
    };
    let scaled_length = dot(scaled, scaled).sqrt();
    Vector {
        x: scaled.x / scaled_length,
        y: scaled.y / scaled_length,
    }
}

/// Sweep a circle against a closed shape translating by the given displacement.
///
/// # Errors
/// An endpoint, displacement or shape is outside the query domain.
pub fn sweep_circle_shape(
    mover: CircleMotion,
    shape: crate::Shape,
    displacement: Vector,
) -> Result<Option<CircleContact>, QueryError> {
    if !mover.valid() || !shape.valid() || !valid(displacement.x) || !valid(displacement.y) {
        return Err(QueryError::Query);
    }
    if let crate::Shape::Circle { centre, radius } = shape {
        let hit = sweep_circles(
            mover,
            CircleMotion {
                from: centre,
                to: add_scaled(centre, displacement, N::ONE),
                radius,
            },
        )?;
        return Ok(hit.map(|hit| {
            if hit.fraction == N::ZERO || displacement.x != N::ZERO || displacement.y != N::ZERO {
                return hit;
            }
            let radial = sub(hit.mover_position, centre);
            let normal = if radial.x == N::ZERO && radial.y == N::ZERO {
                hit.normal
            } else {
                unit(radial)
            };
            let travel = sub(mover.to, mover.from);
            let centre_contact =
                place_fixed_contact(hit, mover.to, travel, centre, normal, mover.radius + radius);
            CircleContact {
                point: add_scaled(centre, centre_contact.normal, radius),
                ..centre_contact
            }
        }));
    }
    let round = match shape {
        crate::Shape::Capsule { radius, .. } => radius,
        _ => N::ZERO,
    };
    let relative = sub(sub(mover.to, mover.from), displacement);
    let (from_min, from_max) = shape.bounds();
    let scale = mover
        .scale()
        .max(from_min.x.abs())
        .max(from_min.y.abs())
        .max(from_max.x.abs())
        .max(from_max.y.abs());
    let tolerance = CONTACT_TOLERANCE * scale;
    let (anchor, initial_normal, separation) = surface(mover.from, shape);
    let gap = separation - mover.radius;
    if gap <= tolerance {
        return Ok(Some(pack_contact(
            mover,
            relative,
            N::ZERO,
            initial_normal,
            anchor,
            if gap < -tolerance { -gap } else { N::ZERO },
        )));
    }

    let radius = mover.radius + round;
    let mut first = None;
    let mut consider = |fraction: N, face: Option<Vector>| {
        if first.is_none_or(|(prior, _)| prior > fraction) {
            first = Some((fraction, face));
        }
    };
    match shape {
        crate::Shape::Box { minimum, maximum } => {
            let vertices = crate::shape::corners(minimum, maximum);
            for (a, b) in crate::shape::edges(vertices) {
                if let Some((fraction, _)) = face_impact(mover.from, relative, a, b, radius) {
                    consider(fraction, None);
                }
            }
            for point in vertices {
                if let Some(fraction) = point_fraction(mover.from, relative, point, radius) {
                    consider(fraction, None);
                }
            }
        }
        crate::Shape::Capsule { start, end, .. } => {
            for (a, b) in [(start, end), (end, start)] {
                if let Some((fraction, normal)) = face_impact(mover.from, relative, a, b, radius) {
                    // At a point-ray impact on a zero-width segment, the
                    // contact position cannot distinguish its two faces.
                    consider(fraction, (radius == N::ZERO).then_some(normal));
                }
            }
            for point in [start, end] {
                if let Some(fraction) = point_fraction(mover.from, relative, point, radius) {
                    consider(fraction, None);
                }
            }
        }
        crate::Shape::Circle { .. } => unreachable!("circles use both centre paths"),
    }
    Ok(first.map(|(fraction, face)| {
        let relative_position = add_scaled(mover.from, relative, fraction);
        let (anchor, normal, _) = surface(relative_position, shape);
        let normal = face.unwrap_or(normal);
        let hit = pack_contact(
            mover,
            relative,
            fraction,
            normal,
            add_scaled(anchor, displacement, fraction),
            N::ZERO,
        );
        if displacement.x == N::ZERO && displacement.y == N::ZERO {
            place_fixed_contact(hit, mover.to, relative, anchor, normal, mover.radius)
        } else {
            hit
        }
    }))
}

fn pack_contact(
    mover: CircleMotion,
    relative: Vector,
    fraction: N,
    normal: Vector,
    point: Vector,
    depth: N,
) -> CircleContact {
    let mover_position = if fraction == N::ZERO {
        mover.from
    } else {
        add_scaled(mover.from, sub(mover.to, mover.from), fraction)
    };
    CircleContact {
        fraction,
        mover_position,
        point,
        normal,
        depth,
        remaining_motion: sub(mover.to, mover_position),
        approach: -dot(relative, normal),
    }
}

// A rounded contact fraction can lose normal distance when interpolated
// from a faraway start. Place a fixed impact on its surface so the next
// sweep begins within the local resting tolerance.
fn place_fixed_contact(
    mut hit: CircleContact,
    end: Vector,
    travel: Vector,
    anchor: Vector,
    normal: Vector,
    radius: N,
) -> CircleContact {
    hit.mover_position = add_scaled(anchor, normal, radius);
    hit.remaining_motion = sub(end, hit.mover_position);
    let radial = sub(hit.mover_position, anchor);
    hit.normal = if radius > N::ZERO
        && normal.x != N::ZERO
        && normal.y != N::ZERO
        && (radial.x != N::ZERO || radial.y != N::ZERO)
    {
        // Use the representable position's normal, as a new sweep from
        // a rounded corner does.
        unit(radial)
    } else {
        normal
    };
    hit.approach = -dot(travel, hit.normal);
    hit
}

/// Sweep a rounded box against the outward side of one axis-aligned face.
///
/// The contact covers the flat span. A curved corner is a separate feature.
///
/// # Errors
/// The motion, half extents or face are invalid, or the normal is not an axis unit vector.
pub fn sweep_axis_face(
    mover: CircleMotion,
    half: Vector,
    start: Vector,
    end: Vector,
    normal: Vector,
) -> Result<Option<CircleContact>, QueryError> {
    let vertical = normal.x != N::ZERO;
    let coordinates = |point: Vector| {
        if vertical {
            (point.x, point.y)
        } else {
            (point.y, point.x)
        }
    };
    let (direction, across) = coordinates(normal);
    let (plane, low) = coordinates(start);
    let (end_plane, high) = coordinates(end);
    let (outset, extend) = coordinates(half);
    if !mover.valid()
        || ![start.x, start.y, end.x, end.y, outset, extend]
            .into_iter()
            .all(valid)
        || direction.abs() != N::ONE
        || across != N::ZERO
        || plane != end_plane
        || low > high
        || outset < N::ZERO
        || extend < N::ZERO
    {
        return Err(QueryError::Query);
    }

    let (start_axis, start_along) = coordinates(mover.from);
    let motion = sub(mover.to, mover.from);
    let (step_axis, step_along) = coordinates(motion);
    let support = outset + mover.radius;
    let gap = (start_axis - plane) * direction - support;
    let normal_step = step_axis * direction;
    let lower = low - extend;
    let upper = high + extend;
    let tolerance = CONTACT_TOLERANCE
        * mover
            .scale()
            .max(plane.abs())
            .max(low.abs())
            .max(high.abs())
            .max(support)
            .max(extend + mover.radius);
    let along_gap = start_along - start_along.clamp(lower, upper);
    let fraction = if gap.abs() <= tolerance
        && (along_gap == N::ZERO
            || length(Vector {
                x: gap,
                y: along_gap,
            }) <= tolerance)
    {
        N::ZERO
    } else {
        // Start beside the finite face? The path can still enter its
        // span before crossing the plane.
        if gap < N::ZERO || normal_step >= N::ZERO {
            return Ok(None);
        }
        let fraction = -gap / normal_step;
        if fraction > N::ONE {
            return Ok(None);
        }
        let along = start_along + step_along * fraction;
        if along < lower || along > upper {
            return Ok(None);
        }
        fraction
    };
    let along = start_along + step_along * fraction;
    let position = |axis, tangent| {
        if vertical {
            Vector {
                x: axis,
                y: tangent,
            }
        } else {
            Vector {
                x: tangent,
                y: axis,
            }
        }
    };
    let hit = pack_contact(
        mover,
        motion,
        fraction,
        normal,
        position(plane, along.clamp(low, high)),
        N::ZERO,
    );
    Ok(Some(if fraction == N::ZERO {
        hit
    } else {
        place_fixed_contact(
            hit,
            mover.to,
            motion,
            position(plane + direction * outset, along),
            normal,
            mover.radius,
        )
    }))
}

// The closest surface point, its outward normal and signed distance.
fn surface(point: Vector, shape: crate::Shape) -> (Vector, Vector, N) {
    match shape {
        crate::Shape::Box { minimum, maximum } => {
            let anchor = Vector {
                x: point.x.clamp(minimum.x, maximum.x),
                y: point.y.clamp(minimum.y, maximum.y),
            };
            let gap = sub(point, anchor);
            if gap.x != N::ZERO || gap.y != N::ZERO {
                (anchor, unit(gap), length(gap))
            } else {
                box_interior(point, minimum, maximum)
            }
        }
        crate::Shape::Capsule { start, end, radius } => {
            let segment = sub(end, start);
            let segment_length = length(segment);
            let direction = unit(segment);
            let amount = dot(sub(point, start), direction).clamp(N::ZERO, segment_length);
            let axis = add_scaled(start, direction, amount);
            let gap = sub(point, axis);
            let magnitude = length(gap);
            let normal = if magnitude == N::ZERO && segment_length > N::ZERO {
                perpendicular(direction)
            } else {
                unit(gap)
            };
            (add_scaled(axis, normal, radius), normal, magnitude - radius)
        }
        crate::Shape::Circle { .. } => unreachable!("circles use both centre paths"),
    }
}

fn box_interior(point: Vector, minimum: Vector, maximum: Vector) -> (Vector, Vector, N) {
    let right = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let up = Vector {
        x: N::ZERO,
        y: N::ONE,
    };
    let left = Vector {
        x: -N::ONE,
        y: N::ZERO,
    };
    let down = Vector {
        x: N::ZERO,
        y: -N::ONE,
    };
    let candidates = [
        (maximum.y - point.y, up),
        (maximum.x - point.x, right),
        (point.y - minimum.y, down),
        (point.x - minimum.x, left),
    ];
    let (mut depth, mut normal) = candidates[0];
    for (distance, direction) in candidates.into_iter().skip(1) {
        if distance < depth {
            (depth, normal) = (distance, direction);
        }
    }
    (add_scaled(point, normal, depth), normal, -depth)
}

fn perpendicular(direction: Vector) -> Vector {
    Vector {
        x: direction.y,
        y: -direction.x,
    }
}

fn face_impact(
    point: Vector,
    motion: Vector,
    a: Vector,
    b: Vector,
    radius: N,
) -> Option<(N, Vector)> {
    let edge = sub(b, a);
    let width = length(edge);
    if width == N::ZERO {
        return None;
    }
    let direction = unit(edge);
    let normal = perpendicular(direction);
    let speed = dot(motion, normal);
    if speed >= N::ZERO {
        return None;
    }
    let offset = sub(point, a);
    let fraction = (radius - dot(offset, normal)) / speed;
    if fraction < N::ZERO || fraction > N::ONE {
        return None;
    }
    let projection = dot(add_scaled(offset, motion, fraction), direction);
    (projection >= N::ZERO && projection <= width).then_some((fraction, normal))
}

fn point_fraction(point: Vector, motion: Vector, centre: Vector, radius: N) -> Option<N> {
    let start = sub(point, centre);
    first_fraction(start, motion, radius, length(start))
}

/// Sweep an axis-aligned box with rounded corners against a fixed segment.
/// The box core is given by its half extents and the corner radius is held
/// in the centre motion.
///
/// # Errors
/// The mover or the segment is outside the spatial query domain.
pub fn sweep_box_segment(
    mover: CircleMotion,
    half: Vector,
    from: Vector,
    to: Vector,
) -> Result<Option<CircleContact>, QueryError> {
    use crate::Shape;
    let segment = Shape::Capsule {
        start: from,
        end: to,
        radius: N::ZERO,
    };
    if !segment.valid()
        || !mover.valid()
        || !valid(half.x)
        || !valid(half.y)
        || half.x < N::ZERO
        || half.y < N::ZERO
    {
        return Err(QueryError::Query);
    }
    let zero = Vector {
        x: N::ZERO,
        y: N::ZERO,
    };
    if half == zero {
        return sweep_circle_shape(mover, segment, zero);
    }

    let hull = expanded_segment(half, from, to);
    let mut contact = if hull.len() <= 2 {
        sweep_circle_shape(
            mover,
            Shape::Capsule {
                start: hull[0],
                end: hull[hull.len() - 1],
                radius: N::ZERO,
            },
            zero,
        )?
    } else {
        sweep_convex(mover, &hull)
    };
    if let Some(hit) = &mut contact {
        let near = Vector {
            x: hit.mover_position.x - sign(hit.normal.x) * half.x,
            y: hit.mover_position.y - sign(hit.normal.y) * half.y,
        };
        hit.point = closest_on_segment(near, from, to);
    }
    Ok(contact)
}

fn sign(number: N) -> N {
    if number < N::ZERO {
        -N::ONE
    } else if number > N::ZERO {
        N::ONE
    } else {
        N::ZERO
    }
}

fn cross(a: Vector, b: Vector) -> N {
    a.x * b.y - a.y * b.x
}

struct Hull {
    rows: [Vector; 16],
    count: usize,
}
impl std::ops::Deref for Hull {
    type Target = [Vector];
    fn deref(&self) -> &Self::Target {
        &self.rows[..self.count]
    }
}

fn expanded_segment(half: Vector, from: Vector, to: Vector) -> Hull {
    let corners = crate::shape::corners(
        Vector {
            x: -half.x,
            y: -half.y,
        },
        half,
    );
    let mut points = [from; 8];
    for (index, corner) in corners.into_iter().enumerate() {
        points[index] = add_scaled(from, corner, N::ONE);
        points[index + 4] = add_scaled(to, corner, N::ONE);
    }
    points.sort_unstable_by(|a, b| {
        a.x.partial_cmp(&b.x)
            .expect("finite x")
            .then_with(|| a.y.partial_cmp(&b.y).expect("finite y"))
    });
    let mut hull = Hull {
        rows: [from; 16],
        count: 0,
    };
    let mut append = |points: &mut dyn Iterator<Item = Vector>| {
        let first = hull.count;
        for point in points {
            while hull.count >= first + 2 {
                let a = hull.rows[hull.count - 2];
                let b = hull.rows[hull.count - 1];
                if cross(sub(b, a), sub(point, b)) > N::ZERO {
                    break;
                }
                hull.count -= 1;
            }
            hull.rows[hull.count] = point;
            hull.count += 1;
        }
        hull.count -= 1; // The opposite chain starts here.
    };
    append(&mut points.into_iter());
    append(&mut points.into_iter().rev());
    hull
}

fn closest_on_segment(point: Vector, from: Vector, to: Vector) -> Vector {
    let edge = sub(to, from);
    let direction = unit(edge);
    let amount = dot(sub(point, from), direction).clamp(N::ZERO, length(edge));
    add_scaled(from, direction, amount)
}

fn convex_surface(point: Vector, hull: &[Vector]) -> (Vector, Vector, N) {
    let mut closest = None;
    let mut face = None;
    let edges = hull
        .iter()
        .copied()
        .zip(hull.iter().copied().cycle().skip(1));
    let mut inside = true;
    for (from, to) in edges {
        let normal = perpendicular(unit(sub(to, from)));
        let distance = dot(sub(point, from), normal);
        inside &= distance <= N::ZERO;
        if face.is_none_or(|(previous, _)| distance > previous) {
            face = Some((distance, normal));
        }
        let anchor = closest_on_segment(point, from, to);
        let gap = sub(point, anchor);
        let distance = length(gap);
        if closest.is_none_or(|(previous, _, _)| distance < previous) {
            closest = Some((distance, anchor, gap));
        }
    }
    if inside {
        let (distance, normal) = face.expect("convex face");
        (add_scaled(point, normal, -distance), normal, distance)
    } else {
        let (distance, anchor, gap) = closest.expect("convex edge");
        (anchor, unit(gap), distance)
    }
}

fn sweep_convex(mover: CircleMotion, hull: &[Vector]) -> Option<CircleContact> {
    let travel = sub(mover.to, mover.from);
    let (anchor, normal, distance) = convex_surface(mover.from, hull);
    let gap = distance - mover.radius;
    let scale = hull.iter().fold(mover.scale(), |scale, point| {
        scale.max(point.x.abs()).max(point.y.abs())
    });
    let tolerance = CONTACT_TOLERANCE * scale;
    if gap <= tolerance {
        let depth = if gap < -tolerance { -gap } else { N::ZERO };
        return Some(pack_contact(mover, travel, N::ZERO, normal, anchor, depth));
    }
    let vertices = hull.iter().copied();
    let edges = vertices.clone().zip(vertices.clone().cycle().skip(1));
    let fraction = edges
        .filter_map(|(a, b)| face_impact(mover.from, travel, a, b, mover.radius).map(|hit| hit.0))
        .chain(vertices.filter_map(|point| point_fraction(mover.from, travel, point, mover.radius)))
        .min_by(|a, b| a.partial_cmp(b).expect("finite fraction"))?;
    let (anchor, normal, _) = convex_surface(add_scaled(mover.from, travel, fraction), hull);
    let hit = pack_contact(mover, travel, fraction, normal, anchor, N::ZERO);
    Some(place_fixed_contact(
        hit,
        mover.to,
        travel,
        anchor,
        normal,
        mover.radius,
    ))
}
