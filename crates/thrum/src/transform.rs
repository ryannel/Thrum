use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use thrum_core::profile::{StateEncode, Vector, direction_turn, normalize_turn, rotate_vector};

use crate::{Component, Data, Num, Vec2, num, vec2};

mod rotation;
/// An orientation in three dimensions, calculated with portable numbers.
///
/// ```
/// use thrum::prelude::*;
/// let up_slope = Rot3::facing(vec3(0, 1, -1));
/// assert!(up_slope.forward().y > 0.7);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rot3(rotation::Orientation);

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

impl std::fmt::Display for Vec3 {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::number::show_parts(&[self.x, self.y, self.z], output)
    }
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

    /// The unit vector straight up.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec3::UP * 3, vec3(0, 3, 0));
    /// ```
    pub const UP: Self = Self {
        x: Num::ZERO,
        y: Num::ONE,
        z: Num::ZERO,
    };

    /// The unit vector along x, to the right of someone facing forward.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec3::X * 3, vec3(3, 0, 0));
    /// ```
    pub const X: Self = Self {
        x: Num::ONE,
        ..Self::ZERO
    };

    /// The unit vector along y, which is [`Vec3::UP`].
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec3::Y, Vec3::UP);
    /// ```
    pub const Y: Self = Self::UP;

    /// The unit vector along z, which points backwards: forward is `-Vec3::Z`.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(-Vec3::Z, Rot3::IDENTITY.forward());
    /// ```
    pub const Z: Self = Self {
        z: Num::ONE,
        ..Self::ZERO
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

    /// The vector at right angles to both, by the right-hand rule. It is zero for parallel vectors.
    /// ```
    /// use thrum::prelude::*;
    /// let forward = vec3(0, 0, -1);
    /// assert_eq!(forward.cross(Vec3::UP), forward.right());
    /// ```
    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        vec3(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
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

    /// Convert all three coordinates to raw `f32` values for a frame function.
    ///
    /// Rules keep a [`Vec3`]; `thrum check` refuses `.f32()` in rules.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec3(1.5, -2.5, 4.0).f32(), [1.5_f32, -2.5_f32, 4.0_f32]);
    /// ```
    #[must_use]
    pub fn f32(self) -> [f32; 3] {
        [self.x.f32(), self.y.f32(), self.z.f32()]
    }
}

impl From<Vec3> for [f32; 3] {
    /// The way or place as a screen has it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let up: [f32; 3] = Vec3::UP.into();
    /// assert_eq!(up, [0.0, 1.0, 0.0]);
    /// ```
    fn from(vector: Vec3) -> Self {
        vector.f32()
    }
}

impl<T: Into<Num>> From<[T; 3]> for Vec3 {
    fn from([x, y, z]: [T; 3]) -> Self {
        vec3(x, y, z)
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        vec3(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        vec3(-self.x, -self.y, -self.z)
    }
}

impl Mul<Vec3> for Num {
    type Output = Vec3;
    fn mul(self, rhs: Vec3) -> Vec3 {
        rhs * self
    }
}

impl std::iter::Sum for Vec3 {
    fn sum<I: Iterator<Item = Self>>(values: I) -> Self {
        values.fold(Self::ZERO, |total, value| total + value)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        vec3(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl<T: Into<Num>> Mul<T> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: T) -> Self {
        let rhs = rhs.into();
        vec3(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl<T: Into<Num>> MulAssign<T> for Vec3 {
    fn mul_assign(&mut self, rhs: T) {
        *self = *self * rhs;
    }
}

impl<T: Into<Num>> Div<T> for Vec3 {
    type Output = Self;
    fn div(self, rhs: T) -> Self {
        let rhs = rhs.into();
        vec3(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

impl<T: Into<Num>> DivAssign<T> for Vec3 {
    fn div_assign(&mut self, rhs: T) {
        *self = *self / rhs;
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

    pub(crate) fn turns_now(self) -> Num {
        self.0
    }

    /// The turn from just over −½ to ½, for a comparison either side of zero.
    pub(crate) fn signed_turns(self) -> Num {
        if self.0 > 0.5 {
            self.0 - Num::ONE
        } else {
            self.0
        }
    }

    pub(crate) fn turns_f32(self) -> f32 {
        self.0.float()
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

    /// This angle in degrees, from just over -180 to 180.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Angle::degrees(270).to_degrees(), -90);
    /// ```
    pub fn to_degrees(self) -> Num {
        self.signed_turns() * 360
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
        Self(Num(direction_turn(Vector {
            x: direction.x.0,
            y: direction.y.0,
        })))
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

impl Neg for Angle {
    type Output = Self;
    fn neg(self) -> Self {
        self.inverse()
    }
}

impl AddAssign for Angle {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for Angle {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl<T: Into<Num>> Mul<T> for Angle {
    type Output = Self;
    fn mul(self, rhs: T) -> Self {
        Self::turns(self.0 * rhs)
    }
}

/// The local position, turn and uniform scale of a 2D entity.
#[derive(Data, Copy)]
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

impl Component for Transform2d {}
impl crate::data::WritableComponent for Transform2d {}

impl Component for Transform3d {}
impl crate::data::WritableComponent for Transform3d {}

/// The local position, rotation and uniform scale of a 3D entity.
#[derive(Data, Copy)]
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
        crate::space::path::teleport(self, point);
    }

    /// Stand at a move's endpoint and retain its timed path through this tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn step(at: &mut Transform2d, moved: &thrum::Moved2d) { at.follow(moved); }
    /// ```
    pub fn follow(&mut self, moved: &crate::space::Moved2d) {
        crate::space::path::follow(self, &moved.path, moved.position);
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

    /// Set a turn about the axis to the right, which tips the front up. A quarter lays a log along `z`.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let log = Transform3d::ORIGIN.turned_x(Angle::degrees(90));
    /// assert!(log.rotation.rotate(Vec3::UP).distance(Vec3::Z) < 0.001);
    /// ```
    pub fn turned_x(self, angle: Angle) -> Self {
        self.rotated(Rot3::about(Vec3::X, angle))
    }

    /// Set a turn about the axis to the back, which tips the thing to its left. A quarter lays a log along `x`.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let log = Transform3d::ORIGIN.turned_z(Angle::degrees(90));
    /// assert!(log.rotation.rotate(Vec3::UP).distance(-Vec3::X) < 0.001);
    /// ```
    pub fn turned_z(self, angle: Angle) -> Self {
        self.rotated(Rot3::about(Vec3::Z, angle))
    }

    /// Set the orientation while building a transform.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let overturned = Rot3::about(Vec3::X, Angle::degrees(180));
    /// let place = vec3(1, 2, 3);
    /// let at = Transform3d::from(place).rotated(overturned);
    /// assert_eq!((at.position, at.rotation), (place, overturned));
    /// ```
    #[must_use]
    pub fn rotated(mut self, rotation: Rot3) -> Self {
        self.rotation = rotation;
        self
    }

    /// Set the orientation so forward points along the given vector.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut at = Transform3d::ORIGIN;
    /// at.face(vec3(0, 1, -1));
    /// assert!(at.rotation.forward().y > 0.7);
    /// ```
    pub fn face(&mut self, direction: Vec3) {
        self.rotation = Rot3::facing(direction);
    }

    /// Set the orientation while building a transform.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let at = Transform3d::ORIGIN.facing(vec3(0, 0, 1));
    /// assert_eq!(at.rotation.forward(), vec3(0, 0, 1));
    /// ```
    #[must_use]
    pub fn facing(mut self, direction: Vec3) -> Self {
        self.face(direction);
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

    /// Move immediately to a different point. The next picture shows the entity there at once: it
    /// and a camera that follows it do not glide over the way between.
    /// ```
    /// use thrum::prelude::*;
    /// let mut at = Transform3d::ORIGIN;
    /// at.teleport(vec3(3, 4, 5));
    /// assert_eq!(at.position, vec3(3, 4, 5));
    /// ```
    pub fn teleport(&mut self, point: Vec3) {
        crate::space::path::teleport(self, point);
    }

    /// Stand at a move's endpoint and retain its timed path through this tick.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn step(at: &mut Transform3d, moved: &thrum::Moved3d) { at.follow(moved); }
    /// ```
    pub fn follow(&mut self, moved: &crate::Moved3d) {
        crate::space::path::follow(self, moved.path(), moved.position);
    }

    /// Turn further about the upward axis, keeping any tilt. A positive angle turns left.
    /// ```
    /// use thrum::prelude::*;
    /// let mut at = Transform3d::ORIGIN;
    /// at.turn_y(Angle::degrees(90));
    /// assert_eq!(at.rotation.forward(), vec3(-1, 0, 0));
    /// ```
    pub fn turn_y(&mut self, angle: Angle) {
        self.rotation = Rot3::about_y(angle) * self.rotation;
    }

    /// Shift the position while building a transform, whatever way it is turned.
    /// ```
    /// use thrum::prelude::*;
    /// let above = Transform3d::at(2, 0, 0).moved(Vec3::UP * 3);
    /// assert_eq!(above.position, vec3(2, 3, 0));
    /// ```
    #[must_use]
    pub fn moved(mut self, offset: Vec3) -> Self {
        self.position += offset;
        self
    }
}

impl From<Vec3> for Transform3d {
    fn from(position: Vec3) -> Self {
        Self {
            position,
            ..Self::ORIGIN
        }
    }
}

pub(crate) trait Transform: Component + Copy {
    const ORIGIN: Self;
    fn compose(self, local: Self) -> Self;
    fn local(self, world: Self) -> Self;
    fn scale(self) -> Num;
    fn residual(self, expected: Self, parent: Self) -> (Num, Num);
    /// Whether both turn and size what is attached to them alike.
    fn keeps_frame(self, other: Self) -> bool;
    /// Whether both stand in one place, turned alike, whatever their scales.
    fn same_place(self, other: Self) -> bool;
}

impl Transform for Transform2d {
    const ORIGIN: Self = Self::ORIGIN;

    fn keeps_frame(self, other: Self) -> bool {
        self.turn == other.turn && self.scale == other.scale
    }

    fn same_place(self, other: Self) -> bool {
        self.position == other.position && self.turn == other.turn
    }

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

    fn keeps_frame(self, other: Self) -> bool {
        self.rotation == other.rotation && self.scale == other.scale
    }

    fn same_place(self, other: Self) -> bool {
        self.position == other.position && self.rotation == other.rotation
    }

    fn compose(self, local: Self) -> Self {
        Self {
            position: self.position + self.rotation.rotate(local.position * self.scale),
            rotation: self.rotation * local.rotation,
            scale: self.scale * local.scale,
        }
    }

    fn local(self, world: Self) -> Self {
        let inverse = self.rotation.inverse();
        Self {
            position: inverse.rotate(world.position - self.position) / self.scale,
            rotation: inverse * world.rotation,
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
        let delta = max_abs([p.x - e.x, p.y - e.y, p.z - e.z]);
        let extent = maximum(Num::ONE, max_abs([e.x, e.y, e.z, b.x, b.y, b.z]));
        let linear = [vec3(1, 0, 0), vec3(0, 1, 0), vec3(0, 0, 1)]
            .into_iter()
            .map(|basis| {
                let error = self.rotation.rotate(basis) * self.scale
                    - expected.rotation.rotate(basis) * expected.scale;
                max_abs([error.x, error.y, error.z])
            });
        let relative = max_abs(linear.chain([self.scale - expected.scale]))
            / maximum(Num::ONE, expected.scale.abs());
        (maximum(delta / extent, relative), Num::ratio(1, 1 << 17))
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
