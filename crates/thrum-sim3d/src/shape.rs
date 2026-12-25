use std::fmt;

use thrum_core::profile::{Number, StateEncode};

use crate::{
    ConvexHull, Vector3,
    convex::{Solid, core},
    n,
    predicates::{affine_within, sum},
    tree::Bounds,
};

/// Inclusive bound of the query domain on each axis, in world units.
pub const DOMAIN_BOUND: i32 = 32_768;

/// Shapes accepted by the pair tests. A triangle is a two-sided surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A centre and a nonnegative radius.
    Sphere {
        /// Centre in world coordinates.
        center: Vector3,
        /// Radius in world units.
        radius: Number,
    },
    /// A segment thickened by a nonnegative radius.
    Capsule {
        /// Ends of the segment in world coordinates.
        ends: [Vector3; 2],
        /// Radius in world units.
        radius: Number,
    },
    /// An oriented box with mutually perpendicular nonzero half-edges.
    Cuboid {
        /// Centre in world coordinates.
        center: Vector3,
        /// The three half-edges. A zero edge collapses one dimension.
        half_edges: [Vector3; 3],
    },
    /// A solid with flat faces and no hollow.
    Hull {
        /// Its corners and faces, about the middle of its mass.
        hull: &'static ConvexHull,
        /// Where that middle is in world coordinates.
        center: Vector3,
        /// Where the hull's own axes point, each as long as the hull is sized along it.
        axes: [Vector3; 3],
    },
    /// A two-sided triangular surface.
    Triangle {
        /// Corners in world coordinates.
        corners: [Vector3; 3],
    },
}

/// Invalid input to a collision query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryError {
    /// A coordinate or radius is not finite.
    NonFinite,
    /// A shape or query origin lies outside the domain.
    OutsideDomain,
    /// A radius is negative.
    NegativeRadius,
    /// A motion places an endpoint outside the domain.
    MotionOutsideDomain,
    /// A half-gap sweep exceeds the allowed motion length.
    HalfGapMotionTooLong,
    /// A triangle was supplied as the moving shape.
    TriangleMover,
    /// The nonzero half-edges of a cuboid are not perpendicular.
    SkewedCuboid,
    /// The axes of a hull have no volume or mirror it.
    FlatHull,
    /// The kinematic up direction is not a unit vector.
    MoveUpNotUnit,
    /// The kinematic slope limit is outside zero through one.
    MoveSlopeOutsideRange,
    /// The kinematic step height or snap distance is negative.
    MoveDistanceNegative,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonFinite => "collision input is not finite",
            Self::OutsideDomain => "collision input is outside the query domain",
            Self::NegativeRadius => "collision radius is negative",
            Self::MotionOutsideDomain => "collision motion ends outside the query domain",
            Self::HalfGapMotionTooLong => "half-gap sweep exceeds 4,096 units",
            Self::TriangleMover => "a triangle cannot be the mover",
            Self::SkewedCuboid => "cuboid half-edges must be perpendicular",
            Self::FlatHull => "the axes of a hull must have a volume and not mirror it",
            Self::MoveUpNotUnit => "move up must be a unit vector",
            Self::MoveSlopeOutsideRange => "move slope cosine must be between zero and one",
            Self::MoveDistanceNegative => "move step height and snap distance must be nonnegative",
        })
    }
}

impl std::error::Error for QueryError {}

impl Shape {
    /// Translate the shape using the same coordinate operations as a sweep.
    #[must_use]
    pub fn translated(self, displacement: Vector3) -> Self {
        match self {
            Self::Sphere { center, radius } => Self::Sphere {
                center: center + displacement,
                radius,
            },
            Self::Capsule { ends, radius } => Self::Capsule {
                ends: ends.map(|end| end + displacement),
                radius,
            },
            Self::Cuboid { center, half_edges } => Self::Cuboid {
                center: center + displacement,
                half_edges,
            },
            Self::Hull { hull, center, axes } => Self::Hull {
                hull,
                center: center + displacement,
                axes,
            },
            Self::Triangle { corners } => Self::Triangle {
                corners: corners.map(|corner| corner + displacement),
            },
        }
    }

    /// Least and greatest corners of the axis-aligned box that encloses the shape.
    pub fn bounds(self) -> (Vector3, Vector3) {
        let bounds = Bounds::shape(self);
        (bounds.min, bounds.max)
    }

    /// How far a hull or a box holds a ball about its middle, or zero for the other shapes.
    #[must_use]
    pub fn inner_radius(self) -> Number {
        let (Self::Hull { center, .. } | Self::Cuboid { center, .. }) = self else {
            return Number::ZERO;
        };
        let solid = Solid::new(self, center);
        let heights = solid.faces().filter_map(|face| {
            let normal = solid.normal(face)?;
            Some(solid.corner(face[0]).dot(normal))
        });
        heights.reduce(Number::min).unwrap_or(Number::ZERO)
    }

    /// The middle and the half edges of the box round a hull, on the hull's own axes. Another shape
    /// gives the box round it on the world's.
    #[must_use]
    pub fn boxed(self) -> (Vector3, [Vector3; 3]) {
        let half = Number::ONE / n(2);
        let (low, high, center, axes) = match self {
            Self::Hull { hull, center, axes } => (hull.low, hull.high, center, axes),
            _ => {
                let (low, high) = self.bounds();
                (low, high, Vector3::ZERO, Vector3::AXES)
            }
        };
        let [middle, extent] = [(low + high) * half, (high - low) * half];
        let along = |[x, y, z]: [Vector3; 3]| [x * extent.x, y * extent.y, z * extent.z];
        let middle = axes[0] * middle.x + axes[1] * middle.y + axes[2] * middle.z;
        (center + middle, along(axes))
    }

    /// The corner that is farthest along a direction. A round shape gives the middle of its end.
    #[must_use]
    pub fn farthest(self, along: Vector3) -> Vector3 {
        let from = self.reference();
        let solid = Solid::new(self, from);
        from + solid.corners()[solid.farthest(along)]
    }

    /// The point of the shape without its radius that is nearest to another.
    #[must_use]
    pub fn nearest(self, at: Vector3) -> Vector3 {
        let point = Self::Sphere {
            center: at,
            radius: Number::ZERO,
        };
        core(&Solid::new(point, at), &Solid::new(self, at)).map_or(at, |[_, near]| at + near)
    }

    pub(crate) fn radius(self) -> Number {
        match self {
            Self::Sphere { radius, .. } | Self::Capsule { radius, .. } => radius,
            _ => Number::ZERO,
        }
    }

    pub(crate) fn reference(self) -> Vector3 {
        match self {
            Self::Sphere { center, .. }
            | Self::Cuboid { center, .. }
            | Self::Hull { center, .. } => center,
            Self::Capsule { ends, .. } => ends[0],
            Self::Triangle { corners } => corners[0],
        }
    }

    /// Distance down from the reference point to the lowest point of the shape.
    pub(crate) fn foot(self, up: Vector3) -> Number {
        match self {
            Self::Sphere { radius, .. } => radius,
            Self::Capsule {
                ends: [a, b],
                radius,
            } => radius + (a - b).dot(up).max(Number::ZERO),
            Self::Cuboid { half_edges, .. } => half_edges
                .into_iter()
                .fold(Number::ZERO, |reach, edge| reach + edge.dot(up).abs()),
            Self::Hull { center, .. } => Solid::new(self, center).reach(-up),
            Self::Triangle { corners } => {
                corners.into_iter().fold(Number::ZERO, |reach, corner| {
                    reach.max((corners[0] - corner).dot(up))
                })
            }
        }
    }

    /// Outward normals of the flat faces that meet at a point on the surface. A triangle has two
    /// sides, so it gives both. A rounded shape has no flat face.
    pub(crate) fn rim_faces(self, point: Vector3) -> [Option<Vector3>; 6] {
        let mut faces = [None; 6];
        match self {
            Self::Sphere { .. } | Self::Capsule { .. } => {}
            Self::Triangle { corners: [a, b, c] } => {
                let normal = (b - a).cross(c - a).unit();
                faces[0] = normal;
                faces[1] = normal.map(|normal| -normal);
            }
            Self::Hull { center, .. } => {
                let solid = Solid::new(self, center);
                let near = Number::ONE / n(256);
                let meets = solid.faces().filter_map(|face| {
                    let normal = solid.normal(face)?;
                    let height = (point - center - solid.corner(face[0])).dot(normal);
                    (height >= -near).then_some(normal)
                });
                for (slot, normal) in faces.iter_mut().zip(meets) {
                    *slot = Some(normal);
                }
            }
            Self::Cuboid { center, half_edges } => {
                let near = Number::ONE / n(256);
                for (axis, edge) in half_edges.into_iter().enumerate() {
                    let Some(normal) = edge.unit() else { continue };
                    let along = (point - center).dot(normal);
                    if along.abs() >= edge.length() - near {
                        faces[axis] = Some(if along < Number::ZERO {
                            -normal
                        } else {
                            normal
                        });
                    }
                }
            }
        }
        faces
    }

    pub(crate) fn validate(self) -> Result<(), QueryError> {
        let radius = self.radius();
        if !radius.is_finite() {
            return Err(QueryError::NonFinite);
        }
        if radius < Number::ZERO {
            return Err(QueryError::NegativeRadius);
        }

        if let Self::Cuboid { half_edges, .. } = self {
            for edge in half_edges {
                validate_point(edge)?;
            }
            let directions = half_edges.map(Vector3::unit);
            for (index, first) in directions.iter().enumerate() {
                for second in directions.iter().skip(index + 1) {
                    if let (Some(first), Some(second)) = (first, second)
                        && first.dot(*second).abs() > Number::ONE / n(1 << 20)
                    {
                        return Err(QueryError::SkewedCuboid);
                    }
                }
            }
        }
        if let Self::Hull { axes, .. } = self {
            for axis in axes {
                validate_point(axis)?;
            }
            let volume = axes[0].cross(axes[1]).dot(axes[2]);
            if !volume.is_finite() || volume <= Number::ZERO {
                return Err(QueryError::FlatHull);
            }
        }
        self.validate_bounds(Vector3::ZERO)
    }

    /// Also test the exact endpoint so rounding the translation onto a domain
    /// face cannot hide a coordinate outside it.
    pub(crate) fn validate_motion_end(self, motion: Vector3) -> Result<(), QueryError> {
        if motion == Vector3::ZERO {
            return Ok(());
        }
        if motion.max_component() > n(2 * DOMAIN_BOUND) {
            return Err(QueryError::MotionOutsideDomain);
        }
        self.validate_bounds(motion)
            .and_then(|()| self.translated(motion).validate_bounds(Vector3::ZERO))
            .map_err(|_| QueryError::MotionOutsideDomain)
    }

    fn validate_bounds(self, motion: Vector3) -> Result<(), QueryError> {
        let check = |point, extents| validate_extent(point, motion, extents);
        match self {
            Self::Sphere { center, radius } => {
                check(center, [splat(radius), Vector3::ZERO, Vector3::ZERO])
            }
            Self::Capsule { ends, radius } => {
                for end in ends {
                    check(end, [splat(radius), Vector3::ZERO, Vector3::ZERO])?;
                }
                Ok(())
            }
            Self::Triangle { corners } => {
                for corner in corners {
                    check(corner, [Vector3::ZERO; 3])?;
                }
                Ok(())
            }
            Self::Cuboid { center, half_edges } => check(center, half_edges),
            Self::Hull { center, .. } => {
                let solid = Solid::new(self, center);
                let corners = solid.corners().iter();
                let reach = |along: fn(&Vector3) -> Number| {
                    corners
                        .clone()
                        .map(along)
                        .fold(Number::ZERO, |a, b| a.max(b.abs()))
                };
                let half = Vector3::new(reach(|at| at.x), reach(|at| at.y), reach(|at| at.z));
                check(center, [half, Vector3::ZERO, Vector3::ZERO])
            }
        }
    }
}

fn splat(value: Number) -> Vector3 {
    Vector3::new(value, value, value)
}

fn validate_extent(
    center: Vector3,
    motion: Vector3,
    extents: [Vector3; 3],
) -> Result<(), QueryError> {
    validate_point(center)?;
    let [a, b, c] = extents;
    let bound = n(DOMAIN_BOUND);
    for (coordinate, displacement, edges) in [
        (center.x, motion.x, [a.x, b.x, c.x]),
        (center.y, motion.y, [a.y, b.y, c.y]),
        (center.z, motion.z, [a.z, b.z, c.z]),
    ] {
        let [a, b, c] = edges.map(Number::abs);
        if [a, b, c].into_iter().any(|extent| extent > bound) {
            return Err(QueryError::OutsideDomain);
        }
        for sign in [Number::ONE, -Number::ONE] {
            let at = sign * coordinate;
            let delta = sign * displacement;
            let rounded = (at + delta) + ((a + b) + c);
            // Away from a face the rounded sum already decides the result.
            // Near it, preserve the remainder in the sum of the input words.
            let margin = Number::ONE / n(32);
            if rounded > bound + margin
                || ((rounded - bound).abs() <= margin
                    && sum([at, delta, a, b, c, -bound]) > Number::ZERO)
            {
                return Err(QueryError::OutsideDomain);
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_point(point: Vector3) -> Result<(), QueryError> {
    if !point.is_finite() {
        return Err(QueryError::NonFinite);
    }
    if point.max_component() > n(DOMAIN_BOUND) {
        return Err(QueryError::OutsideDomain);
    }
    Ok(())
}

/// Admit a placed coordinate only if both the stored point and the unrounded
/// sum of the input words fit. A term-wise bound avoids expansions far inside.
pub(crate) fn validate_affine_coordinate<const N: usize>(
    origin: Number,
    offsets: [(Number, Number); N],
    placed: Number,
) -> Result<(), QueryError> {
    let bound = n(DOMAIN_BOUND);
    if !placed.is_finite() || placed.abs() > bound {
        return Err(QueryError::OutsideDomain);
    }
    let maximum = offsets
        .iter()
        .fold(origin.abs(), |extent, &(scale, coordinate)| {
            extent + (scale * coordinate).abs()
        });
    // At most three products and three additions contribute to the stored
    // coordinate. This allowance covers their rounding even after cancellation.
    if placed.abs() + maximum / n(1 << 20) >= bound && !affine_within(origin, offsets, bound) {
        return Err(QueryError::OutsideDomain);
    }
    Ok(())
}
