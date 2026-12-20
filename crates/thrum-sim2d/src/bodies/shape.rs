//! A body's one shape: a circle, a box, a capsule or a convex polygon of up to eight
//! points, each centred on the body's position.
use super::math::{cross, dot, half, length, scale, sub, vector};
use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
};

/// The most points a convex polygon may have.
pub const MAX_POLYGON_POINTS: usize = 8;

/// Why a shape was refused when its body was made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShapeError {
    /// A size or the density is not positive and finite, or is beyond 2^20.
    NotPositive,
    /// A polygon has fewer than three points.
    TooFewPoints(usize),
    /// A polygon has more than eight points.
    TooManyPoints(usize),
    /// A polygon's points do not go round a convex outline, or three of them lie on a line.
    NotConvex,
}

impl std::fmt::Display for ShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotPositive => write!(f, "a size or the density is not positive and finite"),
            Self::TooFewPoints(count) => {
                write!(f, "a polygon needs at least three points, not {count}")
            }
            Self::TooManyPoints(count) => write!(
                f,
                "a polygon has at most {MAX_POLYGON_POINTS} points, not {count}"
            ),
            Self::NotConvex => write!(f, "a polygon's points are not convex"),
        }
    }
}
impl std::error::Error for ShapeError {}

/// A convex polygon of three to eight points, anticlockwise about its centroid, which is
/// the body's position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Polygon {
    count: u8,
    points: [Vector; MAX_POLYGON_POINTS],
}

impl Polygon {
    /// A polygon from its points in either winding, moved so that its centroid is the
    /// body's position.
    ///
    /// # Errors
    /// Fewer than three or more than eight points, points that are not finite, or points
    /// that are not convex.
    pub fn new(points: &[Vector]) -> Result<Self, ShapeError> {
        let polygon = Self::checked(points)?;
        let (_, _, centre) = polygon.moments();
        let mut moved = polygon;
        for point in moved.points_mut() {
            *point = sub(*point, centre);
        }
        // Moving may round a point; the outline must still be convex.
        Self::checked(moved.points())
    }

    /// Validate without moving, turning a clockwise outline anticlockwise.
    fn checked(points: &[Vector]) -> Result<Self, ShapeError> {
        let count = points.len();
        if count < 3 {
            return Err(ShapeError::TooFewPoints(count));
        }
        if count > MAX_POLYGON_POINTS {
            return Err(ShapeError::TooManyPoints(count));
        }
        let limit = N::from_i32(1 << 20);
        if points
            .iter()
            .any(|p| !p.is_finite() || p.x.abs() > limit || p.y.abs() > limit)
        {
            return Err(ShapeError::NotPositive);
        }
        let turn = |i: usize| {
            let a = points[i];
            let b = points[(i + 1) % count];
            let c = points[(i + 2) % count];
            cross(sub(b, a), sub(c, b))
        };
        let anticlockwise = turn(0) > N::ZERO;
        let mut ordered = [Vector::default(); MAX_POLYGON_POINTS];
        for (slot, point) in ordered.iter_mut().zip(0..count) {
            *slot = points[if anticlockwise {
                point
            } else {
                count - 1 - point
            }];
        }
        let polygon = Self {
            count: u8::try_from(count).expect("eight points"),
            points: ordered,
        };
        // Every point lies strictly inside every edge it is not on, so the outline is
        // convex, turns once and has no three points on a line.
        let points = polygon.points();
        for edge in 0..count {
            let start = points[edge];
            let end = points[(edge + 1) % count];
            for (index, point) in points.iter().enumerate() {
                if index == edge || index == (edge + 1) % count {
                    continue;
                }
                if cross(sub(end, start), sub(*point, start)) <= N::ZERO {
                    return Err(ShapeError::NotConvex);
                }
            }
        }
        Ok(polygon)
    }

    /// The points, anticlockwise about the body's position.
    pub fn points(&self) -> &[Vector] {
        &self.points[..usize::from(self.count)]
    }
    fn points_mut(&mut self) -> &mut [Vector] {
        &mut self.points[..usize::from(self.count)]
    }

    /// Area, second moment about the origin and centroid.
    fn moments(&self) -> (N, N, Vector) {
        let points = self.points();
        let origin = points[0];
        let third = N::ONE / N::from_i32(3);
        let mut area = N::ZERO;
        let mut centre = Vector::default();
        let mut second = N::ZERO;
        for i in 1..points.len() - 1 {
            let e1 = sub(points[i], origin);
            let e2 = sub(points[i + 1], origin);
            let d = cross(e1, e2);
            let triangle = d * half();
            area = area + triangle;
            centre = super::math::add(centre, scale(super::math::add(e1, e2), triangle * third));
            let x = e1.x * e1.x + e2.x * e1.x + e2.x * e2.x;
            let y = e1.y * e1.y + e2.y * e1.y + e2.y * e2.y;
            second = second + (d * third / N::from_i32(4)) * (x + y);
        }
        let local = scale(centre, N::ONE / area);
        let centroid = super::math::add(origin, local);
        // Second moment about the origin of the polygon's own frame.
        let about_origin = second + area * (dot(centroid, centroid) - dot(local, local));
        (area, about_origin, centroid)
    }

    fn bound(&self) -> N {
        self.points()
            .iter()
            .fold(N::ZERO, |far, point| far.max(length(*point)))
    }
}

/// A body's one shape, centred on its position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyShape {
    /// A circle of a positive radius.
    Circle {
        /// Radius.
        radius: N,
    },
    /// A box with positive half extents along the body's own axes.
    Box {
        /// Half width and half height.
        half: Vector,
    },
    /// Two half circles joined by a box, along the body's own x axis.
    Capsule {
        /// Half the distance between the two circles' centres.
        half_length: N,
        /// Radius.
        radius: N,
    },
    /// A convex polygon of three to eight points.
    Polygon(Polygon),
}

impl BodyShape {
    /// A convex polygon from its points, in either winding; see [`Polygon::new`].
    ///
    /// # Errors
    /// Fewer than three or more than eight points, or points that are not convex.
    pub fn polygon(points: &[Vector]) -> Result<Self, ShapeError> {
        Polygon::new(points).map(Self::Polygon)
    }

    /// The radius of the circle about the centre that holds the shape.
    pub fn bound(&self) -> N {
        match self {
            Self::Circle { radius } => *radius,
            Self::Box { half } => length(*half),
            Self::Capsule {
                half_length,
                radius,
            } => *half_length + *radius,
            Self::Polygon(polygon) => polygon.bound(),
        }
    }

    pub(super) fn check(&self) -> Result<(), ShapeError> {
        let fine = |n: N| n.is_finite() && n > N::ZERO && n <= N::from_i32(1 << 20);
        let fine = match self {
            Self::Circle { radius } => fine(*radius),
            Self::Box { half } => fine(half.x) && fine(half.y),
            Self::Capsule {
                half_length,
                radius,
            } => fine(*half_length) && fine(*radius),
            Self::Polygon(_) => true,
        };
        if fine {
            Ok(())
        } else {
            Err(ShapeError::NotPositive)
        }
    }

    /// Mass and rotational inertia about the centre for a density.
    pub(super) fn mass(&self, density: N) -> (N, N) {
        let pi = N::literal(std::f32::consts::PI);
        match *self {
            Self::Circle { radius } => {
                let mass = density * pi * radius * radius;
                (mass, mass * radius * radius * half())
            }
            Self::Box { half } => {
                let mass = density * N::from_i32(4) * half.x * half.y;
                (
                    mass,
                    mass * (half.x * half.x + half.y * half.y) / N::from_i32(3),
                )
            }
            Self::Capsule {
                half_length,
                radius,
            } => {
                // After Box2D 3: two half circles, each moved by the parallel-axis theorem
                // from its own centroid to the end of the box.
                let rr = radius * radius;
                let length = half_length * N::from_i32(2);
                let circle = density * pi * rr;
                let block = density * N::from_i32(2) * radius * length;
                let lc = N::from_i32(4) * radius / (N::from_i32(3) * pi);
                let circle_inertia = circle
                    * (rr * half() + half_length * half_length + N::from_i32(2) * half_length * lc);
                let block_inertia =
                    block * (N::from_i32(4) * rr + length * length) / N::from_i32(12);
                (circle + block, circle_inertia + block_inertia)
            }
            Self::Polygon(polygon) => {
                let (area, second, _) = polygon.moments();
                (density * area, density * second)
            }
        }
    }

    pub(super) fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::Circle { radius } => {
                0_u8.encode(digest);
                radius.encode(digest);
            }
            Self::Box { half } => {
                1_u8.encode(digest);
                half.encode(digest);
            }
            Self::Capsule {
                half_length,
                radius,
            } => {
                2_u8.encode(digest);
                half_length.encode(digest);
                radius.encode(digest);
            }
            Self::Polygon(polygon) => {
                3_u8.encode(digest);
                polygon.count.encode(digest);
                for point in polygon.points() {
                    point.encode(digest);
                }
            }
        }
    }

    pub(super) fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let shape = match u8::decode(reader)? {
            0 => Self::Circle {
                radius: N::decode(reader)?,
            },
            1 => Self::Box {
                half: Vector::decode(reader)?,
            },
            2 => Self::Capsule {
                half_length: N::decode(reader)?,
                radius: N::decode(reader)?,
            },
            3 => {
                let count = usize::from(u8::decode(reader)?);
                if !(3..=MAX_POLYGON_POINTS).contains(&count) {
                    return Err(StateDecodeError::Invalid);
                }
                let mut points = [Vector::default(); MAX_POLYGON_POINTS];
                for point in &mut points[..count] {
                    *point = Vector::decode(reader)?;
                }
                let polygon =
                    Polygon::checked(&points[..count]).map_err(|_| StateDecodeError::Invalid)?;
                // An encoded polygon is already anticlockwise.
                if polygon.points() != &points[..count] {
                    return Err(StateDecodeError::Invalid);
                }
                Self::Polygon(polygon)
            }
            _ => return Err(StateDecodeError::Invalid),
        };
        shape.check().map_err(|_| StateDecodeError::Invalid)?;
        Ok(shape)
    }
}

/// A shape as points with a rounding radius, in a frame at `origin` turned as the world,
/// for the collider. A box has four points, a capsule two and a polygon its own.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hull {
    pub(super) count: usize,
    pub(super) points: [Vector; MAX_POLYGON_POINTS],
    pub(super) normals: [Vector; MAX_POLYGON_POINTS],
    pub(super) radius: N,
}

impl Hull {
    /// The hull of a non-circle shape placed at `centre` with `rotation`, relative to `origin`.
    pub(super) fn of(
        shape: &BodyShape,
        centre: Vector,
        rotation: super::Rotation,
        origin: Vector,
    ) -> Option<Self> {
        let mut hull = Self {
            count: 0,
            points: [Vector::default(); MAX_POLYGON_POINTS],
            normals: [Vector::default(); MAX_POLYGON_POINTS],
            radius: N::ZERO,
        };
        let shift = sub(centre, origin);
        let mut local = [Vector::default(); MAX_POLYGON_POINTS];
        let mut local_normals = [Vector::default(); MAX_POLYGON_POINTS];
        match *shape {
            BodyShape::Circle { .. } => return None,
            BodyShape::Box { half } => {
                hull.count = 4;
                local[..4].copy_from_slice(&[
                    vector(-half.x, -half.y),
                    vector(half.x, -half.y),
                    vector(half.x, half.y),
                    vector(-half.x, half.y),
                ]);
                local_normals[..4].copy_from_slice(&[
                    vector(N::ZERO, -N::ONE),
                    vector(N::ONE, N::ZERO),
                    vector(N::ZERO, N::ONE),
                    vector(-N::ONE, N::ZERO),
                ]);
            }
            BodyShape::Capsule {
                half_length,
                radius,
            } => {
                hull.count = 2;
                hull.radius = radius;
                local[0] = vector(-half_length, N::ZERO);
                local[1] = vector(half_length, N::ZERO);
                local_normals[0] = vector(N::ZERO, -N::ONE);
                local_normals[1] = vector(N::ZERO, N::ONE);
            }
            BodyShape::Polygon(polygon) => {
                let points = polygon.points();
                hull.count = points.len();
                local[..points.len()].copy_from_slice(points);
                for i in 0..points.len() {
                    let edge = sub(points[(i + 1) % points.len()], points[i]);
                    let size = length(edge);
                    local_normals[i] = vector(edge.y / size, -(edge.x / size));
                }
            }
        }
        for i in 0..hull.count {
            hull.points[i] = super::math::add(shift, rotation.rotate(local[i]));
            hull.normals[i] = rotation.rotate(local_normals[i]);
        }
        Some(hull)
    }
}
