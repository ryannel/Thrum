use std::ops::{Add, Div, Mul, Sub};

use thrum_core::profile::{StateEncode, Vector, normalize_turn, rotate_horizontal, rotate_vector};

use crate::{Component, Data, Num, Vec2, num, vec2};

/// Three portable coordinates.
#[derive(Data, Copy, Default)]
/// ```
/// use thrum::prelude::*;
/// assert_eq!(vec3(2, 3, 4), Vec3 { x: Num::from(2), y: Num::from(3), z: Num::from(4) });
/// ```
pub struct Vec3 {
    /// The first coordinate.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(2, 3, 4).x, Num::from(2));
    /// ```
    pub x: Num,
    /// The upward coordinate.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(2, 3, 4).y, Num::from(3));
    /// ```
    pub y: Num,
    /// The third coordinate.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(2, 3, 4).z, Num::from(4));
    /// ```
    pub z: Num,
}

impl Vec3 {
    /// A vector with all coordinates at zero.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec3::ZERO, vec3(0, 0, 0));
    /// ```
    pub const ZERO: Self = Self {
        x: Num::ZERO,
        y: Num::ZERO,
        z: Num::ZERO,
    };

    /// Make a vector of authored constants rounded to binary32.
    /// ```
    /// use thrum::prelude::*;
    /// const SIZE: Vec3 = Vec3::lit(1.0, 2.0, 3.0);
    /// assert_eq!(SIZE, vec3(1, 2, 3));
    /// ```
    pub const fn lit(x: f32, y: f32, z: f32) -> Self {
        Self {
            x: num(x),
            y: num(y),
            z: num(z),
        }
    }

    /// Sum the component-wise products.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(2, 3, 4).dot(vec3(0, 1, 0)), num(3.0));
    /// ```
    pub fn dot(self, other: Self) -> Num {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Squared distance from the origin.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(3, 0, 4).length_squared(), num(25.0));
    /// ```
    pub fn length_squared(self) -> Num {
        self.dot(self)
    }

    /// Distance from the origin.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(3, 0, 4).length(), num(5.0));
    /// ```
    pub fn length(self) -> Num {
        self.length_squared().sqrt()
    }

    /// Distance from another point.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec3::ZERO.distance(vec3(3, 0, 4)), num(5.0));
    /// ```
    pub fn distance(self, other: Self) -> Num {
        (self - other).length()
    }

    /// Rescale to unit length, returning zero for a zero vector.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(0, 0, 2).normalized_or_zero(), vec3(0, 0, 1));
    /// ```
    pub fn normalized_or_zero(self) -> Self {
        let length = self.length();
        if length == Num::ZERO {
            Self::ZERO
        } else {
            self / length
        }
    }

    /// Limit a vector's length while preserving its direction.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(0, 3, 0).clamp_length(1), vec3(0, 1, 0));
    /// ```
    pub fn clamp_length(self, limit: impl Into<Num>) -> Self {
        let limit = limit.into().max(0);
        let length = self.length();
        if length > limit {
            self * (limit / length)
        } else {
            self
        }
    }

    /// Interpolate by a fraction of the distance to another point.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec3::ZERO.lerp(vec3(2, 4, 6), 0.5), vec3(1, 2, 3));
    /// ```
    pub fn lerp(self, other: Self, fraction: impl Into<Num>) -> Self {
        self + (other - self) * fraction
    }

    /// The horizontal right of this heading in the xz plane.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(0, 0, -1).right(), vec3(1, 0, 0));
    /// ```
    pub fn right(self) -> Self {
        vec3(-self.z, 0, self.x).normalized_or_zero()
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        vec3(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        vec3(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl<T: Into<Num>> Mul<T> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: T) -> Self {
        let rhs = rhs.into();
        vec3(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl<T: Into<Num>> Div<T> for Vec3 {
    type Output = Self;
    fn div(self, rhs: T) -> Self {
        let rhs = rhs.into();
        vec3(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

/// Make a vector from three portable coordinates.
/// ```
/// use thrum::prelude::*;
/// assert_eq!(vec3(0, 0, 0), Vec3::ZERO);
/// ```
pub fn vec3(x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> Vec3 {
    Vec3 {
        x: x.into(),
        y: y.into(),
        z: z.into(),
    }
}

/// A portable angle, with a full turn represented by one.
#[derive(Data, Copy, Default)]
/// ```
/// use thrum::prelude::*;
/// assert_eq!(Angle::degrees(90), Angle::turns(Num::ONE / Num::from(4)));
/// ```
pub struct Angle(Num);

impl Angle {
    pub(crate) fn input_bits(self) -> u32 {
        self.0.0.to_bits()
    }

    pub(crate) fn from_input_bits(bits: u32) -> Self {
        Self::turns(num(f32::from_bits(bits)))
    }

    /// The angle of zero turns.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::ZERO, Angle::turns(0));
    /// ```
    pub const ZERO: Self = Self(Num::ZERO);

    /// Make an angle from degrees.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::degrees(360), Angle::ZERO);
    /// ```
    pub fn degrees(degrees: impl Into<Num>) -> Self {
        Self::turns(degrees.into() / Num::from(360))
    }

    /// Make an angle from turns.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::turns(2), Angle::ZERO);
    /// ```
    pub fn turns(turns: impl Into<Num>) -> Self {
        Self(Num(normalize_turn(turns.into().0)))
    }

    fn plus(self, other: Self) -> Self {
        Self::turns(self.0 + other.0)
    }

    fn inverse(self) -> Self {
        Self::turns(-self.0)
    }

    /// Rotate a vector anticlockwise in the xy plane.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::degrees(90).rotate(vec2(2, 0)), vec2(0, 2));
    /// ```
    pub fn rotate(self, point: Vec2) -> Vec2 {
        let Self(Num(turn)) = self;
        let rotated = rotate_vector(
            turn,
            Vector {
                x: point.x.0,
                y: point.y.0,
            },
        );
        vec2(Num(rotated.x), Num(rotated.y))
    }

    /// The unit vector pointing along this angle in the xy plane.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::ZERO.direction(), vec2(1, 0));
    /// ```
    pub fn direction(self) -> Vec2 {
        self.rotate(vec2(1, 0))
    }

    /// The unit vector pointing along this heading in the xz plane.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::ZERO.direction_xz(), vec3(0, 0, -1));
    /// ```
    pub fn direction_xz(self) -> Vec3 {
        let direction = self.direction();
        vec3(-direction.y, 0, -direction.x)
    }

    /// The sine of this angle.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::degrees(90).sin(), num(1.0));
    /// ```
    pub fn sin(self) -> Num {
        self.direction().y
    }

    /// The cosine of this angle.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::ZERO.cos(), num(1.0));
    /// ```
    pub fn cos(self) -> Num {
        self.direction().x
    }

    /// The direction of a vector in the xy plane. A zero vector points along x.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::of(vec2(0, 2)), Angle::degrees(90));
    /// ```
    pub fn of(direction: Vec2) -> Self {
        let x = direction.x.abs();
        let y = direction.y.abs();
        if (x == 0) && (y == 0) {
            return Self::ZERO;
        }
        let octant = |ratio: Num| {
            // Range reduction keeps the argument of the arctangent series below 0.42.
            const OCTANT: Num = num(0.125);
            const REDUCE_AT: Num = num(0.414_213_57);
            const INV_TAU: Num = num(0.159_154_94);
            let (base, argument) = if ratio > REDUCE_AT {
                (OCTANT, (ratio - 1) / (ratio + 1))
            } else {
                (Num::ZERO, ratio)
            };
            let square = argument * argument;
            let mut series = Num::ZERO;
            for term in [15, 13, 11, 9, 7, 5, 3, 1] {
                series = Num::ONE / term - square * series;
            }
            base + argument * series * INV_TAU
        };
        let quadrant = if y <= x {
            octant(y / x)
        } else {
            num(0.25) - octant(x / y)
        };
        let half = if direction.x < 0 {
            num(0.5) - quadrant
        } else {
            quadrant
        };
        Self::turns(if direction.y < 0 { -half } else { half })
    }

    /// The anticlockwise turn from one xy direction to another.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::between(vec2(1, 0), vec2(0, 1)), Angle::degrees(90));
    /// ```
    pub fn between(from: Vec2, to: Vec2) -> Self {
        Self::of(to) - Self::of(from)
    }

    /// Take the shortest turn towards a heading, limited to the given angular step.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::ZERO.toward(Angle::degrees(90), Angle::degrees(45)), Angle::degrees(45));
    /// ```
    pub fn toward(self, target: Self, at_most: Self) -> Self {
        let mut delta = (target - self).0;
        if delta > 0.5 {
            delta -= Num::ONE;
        }
        Self::turns(self.0 + delta.clamp(-at_most.0, at_most.0))
    }
}

impl Add for Angle {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        self.plus(rhs)
    }
}

impl Sub for Angle {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::turns(self.0 - rhs.0)
    }
}

impl<T: Into<Num>> Mul<T> for Angle {
    type Output = Self;
    fn mul(self, rhs: T) -> Self {
        Self::turns(self.0 * rhs)
    }
}

/// A rotation about the upward axis.
#[derive(Data, Copy, Default)]
/// ```
/// use thrum::prelude::*;
/// let turn = Rot3::about_y(Angle::degrees(90));
/// assert_ne!(turn, Rot3::IDENTITY);
/// ```
pub struct Rot3(Angle);

impl Rot3 {
    /// The rotation that leaves a vector where it is.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::IDENTITY, Rot3::about_y(Angle::ZERO));
    /// ```
    pub const IDENTITY: Self = Self(Angle::ZERO);

    /// Turn by an angle about the upward axis.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::at(1, 2, 3).turned_y(Angle::degrees(90)).rotation, Rot3::about_y(Angle::degrees(90)));
    /// ```
    pub const fn about_y(angle: Angle) -> Self {
        Self(angle)
    }

    /// Turn to face a horizontal direction.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::facing(vec3(0, 0, -1)), Rot3::IDENTITY);
    /// ```
    pub fn facing(direction: Vec3) -> Self {
        Self::about_y(Angle::of(vec2(-direction.z, -direction.x)))
    }

    /// The rotation's horizontal heading.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::IDENTITY.heading(), Angle::ZERO);
    /// ```
    pub const fn heading(self) -> Angle {
        self.0
    }

    /// The direction of the rotated forward vector.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::IDENTITY.forward(), vec3(0, 0, -1));
    /// ```
    pub fn forward(self) -> Vec3 {
        self.0.direction_xz()
    }

    /// Rotate a three-dimensional vector around y.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Rot3::about_y(Angle::degrees(90)).rotate(vec3(0, 0, -2)), vec3(-2, 0, 0));
    /// ```
    pub fn rotate(self, point: Vec3) -> Vec3 {
        let Self(Angle(Num(turn))) = self;
        let rotated = rotate_horizontal(
            turn,
            Vector {
                x: point.x.0,
                y: point.z.0,
            },
        );
        vec3(Num(rotated.x), point.y, Num(rotated.y))
    }
}

impl Mul for Rot3 {
    type Output = Self;

    #[expect(
        clippy::suspicious_arithmetic_impl,
        reason = "composing turns adds their angles"
    )]
    fn mul(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

/// The local position, turn and uniform scale of a 2D entity.
#[derive(Component)]
/// ```
/// use thrum::prelude::*;
/// let at = Transform2d::at(1, 2).scaled(2);
/// assert_eq!(at.position, vec2(1, 2));
/// ```
pub struct Transform2d {
    /// The position relative to the parent, or in world space at the root.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform2d::at(1, 2).position, vec2(1, 2));
    /// ```
    pub position: Vec2,
    /// The local rotation.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform2d::ORIGIN.turn, Angle::ZERO);
    /// ```
    pub turn: Angle,
    /// The local uniform scale.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform2d::ORIGIN.scale, Num::ONE);
    /// ```
    pub scale: Num,
}

/// The local position, rotation and uniform scale of a 3D entity.
#[derive(Component)]
/// ```
/// use thrum::prelude::*;
/// let at = Transform3d::at(1, 2, 3).scaled(2);
/// assert_eq!(at.position, vec3(1, 2, 3));
/// ```
pub struct Transform3d {
    /// The position relative to the parent, or in world space at the root.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::at(1, 2, 3).position, vec3(1, 2, 3));
    /// ```
    pub position: Vec3,
    /// The local rotation.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::ORIGIN.rotation, Rot3::IDENTITY);
    /// ```
    pub rotation: Rot3,
    /// The local uniform scale.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::ORIGIN.scale, Num::ONE);
    /// ```
    pub scale: Num,
}

impl Transform2d {
    /// The unturned origin with unit scale.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform2d::ORIGIN, Transform2d::at(0, 0));
    /// ```
    pub const ORIGIN: Self = Self {
        position: Vec2::ZERO,
        turn: Angle::ZERO,
        scale: Num::ONE,
    };

    /// Place an entity at two coordinates.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform2d::at(5, -1).position, vec2(5, -1));
    /// ```
    pub fn at(x: impl Into<Num>, y: impl Into<Num>) -> Self {
        Self {
            position: vec2(x, y),
            ..Self::ORIGIN
        }
    }

    /// Set the local turn.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let turn = Angle::degrees(90);
    /// assert_eq!(Transform2d::ORIGIN.turned(turn).turn, turn);
    /// ```
    pub fn turned(mut self, turn: Angle) -> Self {
        self.turn = turn;
        self
    }

    /// Set the uniform scale.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform2d::ORIGIN.scaled(2).scale, Num::from(2));
    /// ```
    pub fn scaled(mut self, scale: impl Into<Num>) -> Self {
        self.scale = scale.into();
        self
    }

    /// Move immediately to a different point.
    /// ```
    /// use thrum::prelude::*;
    /// let mut at = Transform2d::ORIGIN;
    /// at.teleport(vec2(3, 4));
    /// assert_eq!(at.position, vec2(3, 4));
    /// ```
    pub fn teleport(&mut self, point: Vec2) {
        self.position = point;
    }
}

impl Transform3d {
    /// The unturned origin with unit scale.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::ORIGIN, Transform3d::at(0, 0, 0));
    /// ```
    pub const ORIGIN: Self = Self {
        position: Vec3::ZERO,
        rotation: Rot3::IDENTITY,
        scale: Num::ONE,
    };

    /// Place an entity at three coordinates.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::at(5, -1, 2).position, vec3(5, -1, 2));
    /// ```
    pub fn at(x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> Self {
        Self {
            position: vec3(x, y, z),
            ..Self::ORIGIN
        }
    }

    /// Set the turn about the upward axis.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let angle = Angle::degrees(90);
    /// assert_eq!(Transform3d::ORIGIN.turned_y(angle).rotation, Rot3::about_y(angle));
    /// ```
    pub fn turned_y(mut self, angle: Angle) -> Self {
        self.rotation = Rot3::about_y(angle);
        self
    }

    /// Set the uniform scale.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Transform3d::ORIGIN.scaled(2).scale, Num::from(2));
    /// ```
    pub fn scaled(mut self, scale: impl Into<Num>) -> Self {
        self.scale = scale.into();
        self
    }

    /// Move immediately to a different point.
    /// ```
    /// use thrum::prelude::*;
    /// let mut at = Transform3d::ORIGIN;
    /// at.teleport(vec3(3, 4, 5));
    /// assert_eq!(at.position, vec3(3, 4, 5));
    /// ```
    pub fn teleport(&mut self, point: Vec3) {
        self.position = point;
    }
}

pub(crate) trait Transform: Component + Copy {
    const ORIGIN: Self;
    fn compose(self, local: Self) -> Self;
    fn local(self, world: Self) -> Self;
    fn scale(self) -> Num;
    fn residual(self, expected: Self, parent: Self) -> (Num, Num);
}

impl Transform for Transform2d {
    const ORIGIN: Self = Self::ORIGIN;

    fn compose(self, local: Self) -> Self {
        Self {
            position: self.position + self.turn.rotate(local.position * self.scale),
            turn: self.turn.plus(local.turn),
            scale: self.scale * local.scale,
        }
    }

    fn local(self, world: Self) -> Self {
        let delta = self.turn.inverse().rotate(world.position - self.position);
        Self {
            position: vec2(delta.x / self.scale, delta.y / self.scale),
            turn: self.turn.inverse().plus(world.turn),
            scale: world.scale / self.scale,
        }
    }

    fn scale(self) -> Num {
        self.scale
    }

    fn residual(self, expected: Self, parent: Self) -> (Num, Num) {
        let p = self.position;
        let e = expected.position;
        let b = parent.position;
        residual(
            &[p.x, p.y],
            &[e.x, e.y],
            &[b.x, b.y],
            self.turn,
            expected.turn,
            self.scale,
            expected.scale,
        )
    }
}

impl Transform for Transform3d {
    const ORIGIN: Self = Self::ORIGIN;

    fn compose(self, local: Self) -> Self {
        let turn = self.rotation.0;
        let plane = turn.rotate(vec2(local.position.x, -local.position.z) * self.scale);
        Self {
            position: vec3(
                self.position.x + plane.x,
                self.position.y + local.position.y * self.scale,
                self.position.z - plane.y,
            ),
            rotation: Rot3(turn.plus(local.rotation.0)),
            scale: self.scale * local.scale,
        }
    }

    fn local(self, world: Self) -> Self {
        let turn = self.rotation.0.inverse();
        let plane = turn.rotate(vec2(
            world.position.x - self.position.x,
            self.position.z - world.position.z,
        ));
        Self {
            position: vec3(
                plane.x / self.scale,
                (world.position.y - self.position.y) / self.scale,
                -plane.y / self.scale,
            ),
            rotation: Rot3(turn.plus(world.rotation.0)),
            scale: world.scale / self.scale,
        }
    }

    fn scale(self) -> Num {
        self.scale
    }

    fn residual(self, expected: Self, parent: Self) -> (Num, Num) {
        let p = self.position;
        let e = expected.position;
        let b = parent.position;
        residual(
            &[p.x, p.y, p.z],
            &[e.x, e.y, e.z],
            &[b.x, b.y, b.z],
            self.rotation.0,
            expected.rotation.0,
            self.scale,
            expected.scale,
        )
    }
}

fn maximum(a: Num, b: Num) -> Num {
    if a >= b { a } else { b }
}

fn max_abs(values: impl IntoIterator<Item = Num>) -> Num {
    values
        .into_iter()
        .fold(Num::ZERO, |a, b| maximum(a, Num(b.0.abs())))
}

fn residual(
    actual: &[Num],
    expected: &[Num],
    parent: &[Num],
    turn: Angle,
    expected_turn: Angle,
    scale: Num,
    expected_scale: Num,
) -> (Num, Num) {
    let delta = max_abs(actual.iter().zip(expected).map(|(&a, &b)| a - b));
    let extent = maximum(Num::ONE, max_abs(expected.iter().chain(parent).copied()));
    let basis = vec2(Num::ONE, Num::ZERO);
    let linear = turn.rotate(basis) * scale - expected_turn.rotate(basis) * expected_scale;
    let relative = max_abs([linear.x, linear.y, scale - expected_scale])
        / maximum(Num::ONE, Num(expected_scale.0.abs()));
    (maximum(delta / extent, relative), Num::ratio(1, 1 << 17))
}

pub(crate) fn preserve<T: Transform>(
    parent: Option<T>,
    before: T,
    child: crate::Entity,
    attachment: Option<crate::Entity>,
) -> crate::Result<T> {
    let subject = || match attachment {
        Some(parent) => format!("child {child:?}, parent {parent:?}"),
        None => format!("child {child:?} detaching to the world"),
    };
    let scale = Num(parent.unwrap_or(T::ORIGIN).scale().0.abs());
    if !(Num::ratio(1, 10_000)..=Num::from(10_000)).contains(&scale) {
        return Err(crate::Error::refused(
            "T0311",
            subject(),
            format!(
                "keep_world parent scale {} is outside 1/10,000 to 10,000",
                scale.float()
            ),
            "Use keep_local or a parent with a supported world scale.",
        ));
    }
    // A root's local value is already its world value, including signed zeros.
    let local = parent.map_or(before, |parent| parent.local(before));
    let recomposed = parent.map_or(local, |parent| parent.compose(local));
    let (error, bound) = recomposed.residual(before, parent.unwrap_or(T::ORIGIN));
    if crate::data::Stored(local).is_finite()
        && crate::data::Stored(recomposed).is_finite()
        && error <= bound
    {
        Ok(local)
    } else {
        let error = if crate::data::Stored(recomposed).is_finite() {
            error.float().to_string()
        } else {
            String::from("non-finite")
        };
        Err(crate::Error::refused(
            "T0312",
            subject(),
            format!(
                "keep_world residual {error} exceeds bound {}",
                bound.float()
            ),
            "Use keep_local or choose a better-conditioned parent.",
        ))
    }
}
