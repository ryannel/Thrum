use std::{
    fmt,
    iter::Sum,
    ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign},
};

use thrum_core::profile::Number;

use crate::{
    Data,
    data::{DataReader, DataWriter, InvalidData},
};

use thrum_core::profile::{StateDecode, StateEncode};

/// A portable number used in a rule.
/// ```
/// use thrum::Num;
/// assert_eq!(Num::from(2) + Num::ONE, Num::from(3));
/// ```
///
/// Whole numbers and literals mix with it on either side.
///
/// ```
/// use thrum::prelude::*;
/// let (column, row) = (num(2.5), num(1.0));
/// assert_eq!(column * 0.5 - (4 - row) * 0.25, 0.5);
/// ```
///
/// It prints as the number it is.
///
/// ```
/// use thrum::prelude::*;
/// assert_eq!(format!("{} {:.1} {}", num(2.5), num(1.0), vec2(1, 2)), "2.5 1.0 (1, 2)");
/// ```
#[derive(Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct Num(pub(crate) Number);

impl fmt::Display for Num {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.float(), output)
    }
}

impl fmt::Debug for Num {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.float(), output)
    }
}

/// Print a vector as `(1, 2.5)`, each part as the format asks.
pub(crate) fn show_parts(parts: &[Num], output: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (index, part) in parts.iter().enumerate() {
        output.write_str(if index == 0 { "(" } else { ", " })?;
        fmt::Display::fmt(part, output)?;
    }
    output.write_str(")")
}

impl fmt::Display for Vec2 {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        show_parts(&[self.x, self.y], output)
    }
}

/// Round an authored number to the portable binary32 representation.
///
/// ```
/// use thrum::{Num, num};
/// const GRAVITY: Num = num(-30.0);
/// assert_eq!(GRAVITY, Num::from(-30));
/// ```
#[inline]
pub const fn num(value: f32) -> Num {
    Num(Number::literal(value))
}

impl Num {
    /// The portable number zero.
    /// ```
    /// assert_eq!(thrum::Num::ZERO, thrum::Num::from(0));
    /// ```
    pub const ZERO: Self = Self(Number::ZERO);

    /// The portable number one.
    /// ```
    /// assert_eq!(thrum::Num::ONE, thrum::Num::from(1));
    /// ```
    pub const ONE: Self = Self(Number::ONE);

    /// Convert to an integer, truncating the fraction.
    /// ```
    /// assert_eq!(thrum::Num::ONE.to_i32(), 1);
    /// ```
    pub fn to_i32(self) -> i32 {
        self.0.to_i32()
    }

    /// Convert to a raw `f32` for a frame function.
    ///
    /// Rules keep a [`Num`]; `thrum check` refuses `.f32()` in rules.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(2.5).f32(), 2.5_f32);
    /// ```
    #[must_use]
    pub fn f32(self) -> f32 {
        self.float()
    }

    /// Raise this number to an integer power by repeated multiplication in one fixed order.
    ///
    /// `powi(0)` is [`Num::ONE`]. For a positive exponent `n`, it multiplies from `Num::ONE`
    /// left to right (`(((Num::ONE * self) * self) ...)`). For a negative exponent, it divides
    /// `Num::ONE` by the positive power of `-n`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(2.0).powi(3), num(8.0));
    /// assert_eq!(num(2.0).powi(0), Num::ONE);
    /// assert_eq!(num(2.0).powi(-2), num(0.25));
    /// ```
    #[must_use]
    pub fn powi(self, exponent: i32) -> Self {
        if exponent == 0 {
            return Self::ONE;
        }
        let count = exponent.unsigned_abs();
        let power = if self == -Self::ONE {
            if count.is_multiple_of(2) {
                Self::ONE
            } else {
                -Self::ONE
            }
        } else {
            let mut product = Self::ONE;
            for _ in 0..count {
                let next = product * self;
                if next.0.to_bits() == product.0.to_bits() {
                    break;
                }
                product = next;
            }
            product
        };
        if exponent < 0 {
            Self::ONE / power
        } else {
            power
        }
    }

    /// Square root, rounded once.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(4.0).sqrt(), num(2.0));
    /// ```
    #[inline]
    pub fn sqrt(self) -> Self {
        Self(self.0.sqrt())
    }

    /// Magnitude.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(-3.0).abs(), num(3.0));
    /// ```
    #[inline]
    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }

    /// Round towards negative infinity.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(-1.25).floor(), num(-2.0));
    /// ```
    #[inline]
    pub fn floor(self) -> Self {
        Self(self.0.floor())
    }

    /// Round towards positive infinity.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(-1.25).ceil(), num(-1.0));
    /// ```
    #[inline]
    pub fn ceil(self) -> Self {
        Self(self.0.ceil())
    }

    /// Round to the nearest integer with ties away from zero.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(1.5).round(), num(2.0));
    /// ```
    #[inline]
    pub fn round(self) -> Self {
        Self(self.0.round())
    }

    /// Choose the smaller value.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(2.0).min(1.0), num(1.0));
    /// ```
    #[inline]
    pub fn min(self, other: impl Into<Self>) -> Self {
        Self(self.0.min(other.into().0))
    }

    /// Choose the larger value.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(2.0).max(3.0), num(3.0));
    /// ```
    #[inline]
    pub fn max(self, other: impl Into<Self>) -> Self {
        Self(self.0.max(other.into().0))
    }

    /// Constrain the value to the inclusive range.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(4.0).clamp(0.0, 1.0), num(1.0));
    /// ```
    #[inline]
    pub fn clamp(self, low: impl Into<Self>, high: impl Into<Self>) -> Self {
        Self(self.0.clamp(low.into().0, high.into().0))
    }

    /// Interpolate by a fraction of the distance from this value to another.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(0.0).lerp(num(8.0), 0.25), num(2.0));
    /// ```
    #[inline]
    pub fn lerp(self, other: impl Into<Self>, fraction: impl Into<Self>) -> Self {
        self + (other.into() - self) * fraction.into()
    }

    /// Give minus one, zero or one according to the value's sign.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(num(-9.0).sign(), num(-1.0));
    /// ```
    #[inline]
    pub fn sign(self) -> Self {
        Self::from(i32::from(self > Self::ZERO) - i32::from(self < Self::ZERO))
    }

    pub(crate) fn ratio(value: u64, scale: u64) -> Self {
        Self::from_u64(value) / Self::from_u64(scale)
    }

    fn from_u64(value: u64) -> Self {
        // Horner conversion stays inside the profile's portable operations.
        let limb = |value| Self::from(i32::from(value));
        let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
        let [lo, mid_lo, mid_hi, hi] = [[a, b], [c, d], [e, f], [g, h]].map(u16::from_le_bytes);
        let shift = Self::from(65_536);
        ((limb(hi) * shift + limb(mid_hi)) * shift + limb(mid_lo)) * shift + limb(lo)
    }

    pub(crate) fn float(self) -> f32 {
        f32::from_bits(self.0.to_bits())
    }
}

impl From<i32> for Num {
    #[inline]
    fn from(value: i32) -> Self {
        Self(Number::from_i32(value))
    }
}

impl From<f32> for Num {
    #[inline]
    fn from(value: f32) -> Self {
        num(value)
    }
}

macro_rules! integer_conversions {
    ($convert:expr; $($integer:ty),+) => {$(
        impl From<$integer> for Num {
            #[inline]
            fn from(value: $integer) -> Self {
                Self(Number::literal($convert(value)))
            }
        }
    )+};
}
integer_conversions!(f32::from; u8, u16, i8, i16);
integer_conversions!(|value| value as f32; u32, u64, u128, usize, i64, i128, isize);

macro_rules! arithmetic {
    ($trait:ident, $method:ident, $operator:tt) => {
        impl<Rhs: Into<Num>> $trait<Rhs> for Num {
            type Output = Self;

            #[inline]
            fn $method(self, rhs: Rhs) -> Self {
                Self(self.0 $operator rhs.into().0)
            }
        }
    };
}
arithmetic!(Add, add, +);
arithmetic!(Sub, sub, -);
arithmetic!(Mul, mul, *);
arithmetic!(Div, div, /);

// One integer type and one float type, so that a literal on the left still finds its own type.
macro_rules! scalar_arithmetic {
    ($($scalar:ty),+) => {$(
        impl Add<Num> for $scalar {
            type Output = Num;
            #[inline]
            fn add(self, rhs: Num) -> Num {
                Num::from(self) + rhs
            }
        }
        impl Sub<Num> for $scalar {
            type Output = Num;
            #[inline]
            fn sub(self, rhs: Num) -> Num {
                Num::from(self) - rhs
            }
        }
        impl Mul<Num> for $scalar {
            type Output = Num;
            #[inline]
            fn mul(self, rhs: Num) -> Num {
                Num::from(self) * rhs
            }
        }
        impl Div<Num> for $scalar {
            type Output = Num;
            #[inline]
            fn div(self, rhs: Num) -> Num {
                Num::from(self) / rhs
            }
        }
        impl Mul<Vec2> for $scalar {
            type Output = Vec2;
            #[inline]
            fn mul(self, rhs: Vec2) -> Vec2 {
                rhs * self
            }
        }
        impl Mul<crate::Vec3> for $scalar {
            type Output = crate::Vec3;
            #[inline]
            fn mul(self, rhs: crate::Vec3) -> crate::Vec3 {
                rhs * self
            }
        }
    )+};
}
scalar_arithmetic!(f32, i32);

impl Mul<Vec2> for Num {
    type Output = Vec2;
    #[inline]
    fn mul(self, rhs: Vec2) -> Vec2 {
        rhs * self
    }
}

macro_rules! scalar_comparison {
    ($($scalar:ty),+) => {$(
        impl PartialEq<$scalar> for Num {
            #[inline]
            fn eq(&self, other: &$scalar) -> bool {
                *self == Self::from(*other)
            }
        }

        impl PartialOrd<$scalar> for Num {
            #[inline]
            fn partial_cmp(&self, other: &$scalar) -> Option<std::cmp::Ordering> {
                self.partial_cmp(&Self::from(*other))
            }
        }
    )+};
}
scalar_comparison!(f32, i32);

impl Neg for Num {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

macro_rules! assignment {
    ($trait:ident, $method:ident, $operator:tt) => {
        impl<Rhs: Into<Num>> $trait<Rhs> for Num {
            #[inline]
            fn $method(&mut self, rhs: Rhs) {
                *self = *self $operator rhs;
            }
        }
    };
}
assignment!(AddAssign, add_assign, +);
assignment!(SubAssign, sub_assign, -);
assignment!(MulAssign, mul_assign, *);
assignment!(DivAssign, div_assign, /);

/// Add numbers in the order they come, which every machine keeps.
impl Sum for Num {
    fn sum<I: Iterator<Item = Self>>(values: I) -> Self {
        values.fold(Self::ZERO, |total, value| total + value)
    }
}

impl Sum for Vec2 {
    fn sum<I: Iterator<Item = Self>>(values: I) -> Self {
        values.fold(Self::ZERO, |total, value| total + value)
    }
}

impl Data for Num {
    const SCHEMA: &'static str = "thrum::Num(binary32)";
    const MAX_ENCODED_BYTES: usize = 4;

    #[inline]
    fn same_encoding(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }

    #[inline]
    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        if writer.who.is_none() {
            self.0.encode(writer.digest);
        }
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::Value::from(self.float())
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        let number = crate::dev::scalar::<f32>(&[], value)?;
        if !number.is_finite() {
            return Err(crate::Error::invalid("Num", "expected a finite number"));
        }
        Ok(number.into())
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Number::decode(reader.0).map(Self).map_err(|_| InvalidData)
    }
}

/// Two portable coordinates.
/// ```
/// use thrum::{Num, Vec2, vec2};
/// assert_eq!(vec2(1, 2), Vec2 { x: Num::ONE, y: Num::from(2) });
/// ```
#[derive(Data, Copy, Default)]
pub struct Vec2 {
    /// The first coordinate.
    /// ```
    /// assert_eq!(thrum::vec2(1, 2).x, thrum::Num::ONE);
    /// ```
    pub x: Num,
    /// The second coordinate.
    /// ```
    /// assert_eq!(thrum::vec2(1, 2).y, thrum::Num::from(2));
    /// ```
    pub y: Num,
}

impl Vec2 {
    /// A vector with both coordinates at zero.
    /// ```
    /// assert_eq!(thrum::Vec2::ZERO, thrum::vec2(0, 0));
    /// ```
    pub const ZERO: Self = Self {
        x: Num::ZERO,
        y: Num::ZERO,
    };

    /// One to the right.
    ///
    /// ```
    /// assert_eq!(thrum::Vec2::X * 3, thrum::vec2(3, 0));
    /// ```
    pub const X: Self = Self {
        x: Num::ONE,
        y: Num::ZERO,
    };
    /// One up.
    ///
    /// ```
    /// assert_eq!(thrum::Vec2::Y * 3, thrum::vec2(0, 3));
    /// ```
    pub const Y: Self = Self {
        x: Num::ZERO,
        y: Num::ONE,
    };

    /// Make a vector of authored constants rounded to binary32.
    /// ```
    /// use thrum::prelude::*;
    /// const SIZE: Vec2 = Vec2::lit(0.5, 2.0);
    /// assert_eq!(SIZE, vec2(0.5, 2.0));
    /// ```
    pub const fn lit(x: f32, y: f32) -> Self {
        Self {
            x: num(x),
            y: num(y),
        }
    }

    /// Sum the component-wise products.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec2(2, 3).dot(vec2(1, 0)), num(2.0));
    /// ```
    #[inline]
    pub fn dot(self, other: Self) -> Num {
        self.x * other.x + self.y * other.y
    }

    /// Squared distance from the origin.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec2(3, 4).length_squared(), num(25.0));
    /// ```
    #[inline]
    pub fn length_squared(self) -> Num {
        self.dot(self)
    }

    /// Distance from the origin.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec2(3, 4).length(), num(5.0));
    /// ```
    #[inline]
    pub fn length(self) -> Num {
        self.length_squared().sqrt()
    }

    /// Distance from another point.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec2(1, 1).distance(vec2(4, 5)), num(5.0));
    /// ```
    #[inline]
    pub fn distance(self, other: Self) -> Num {
        (self - other).length()
    }

    /// Rescale to unit length, returning zero for a zero vector.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec2(0, 2).normalized_or_zero(), vec2(0, 1));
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
    /// assert_eq!(vec2(0, 3).clamp_length(1), vec2(0, 1));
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

    /// Clamp both coordinates to the bounds of a rectangle.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// let screen = Rect::new(vec2(0, 0), vec2(9, 6));
    /// assert_eq!(vec2(12, 1).clamp_to(screen), vec2(9, 1));
    /// ```
    pub fn clamp_to(self, rect: crate::Rect) -> Self {
        vec2(
            self.x.clamp(rect.min.x, rect.max.x),
            self.y.clamp(rect.min.y, rect.max.y),
        )
    }

    /// Interpolate by a fraction of the distance to another point.
    #[must_use]
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Vec2::ZERO.lerp(vec2(2, 4), 0.5), vec2(1, 2));
    /// ```
    #[inline]
    pub fn lerp(self, other: Self, fraction: impl Into<Num>) -> Self {
        self + (other - self) * fraction.into()
    }

    /// Convert both coordinates to raw `f32` values for a frame function.
    ///
    /// Rules keep a [`Vec2`]; `thrum check` refuses `.f32()` in rules.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(vec2(1.5, -2.5).f32(), [1.5_f32, -2.5_f32]);
    /// ```
    #[must_use]
    pub fn f32(self) -> [f32; 2] {
        [self.x.f32(), self.y.f32()]
    }
}

/// Make a vector from two portable coordinates.
/// ```
/// assert_eq!(thrum::vec2(0, 0), thrum::Vec2::ZERO);
/// ```
#[inline]
pub fn vec2(x: impl Into<Num>, y: impl Into<Num>) -> Vec2 {
    Vec2 {
        x: x.into(),
        y: y.into(),
    }
}

impl<T: Into<Num>> From<[T; 2]> for Vec2 {
    fn from([x, y]: [T; 2]) -> Self {
        vec2(x, y)
    }
}

impl Add for Vec2 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        vec2(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        vec2(self.x - rhs.x, self.y - rhs.y)
    }
}

impl<T: Into<Num>> Mul<T> for Vec2 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: T) -> Self {
        let rhs = rhs.into();
        vec2(self.x * rhs, self.y * rhs)
    }
}

impl<T: Into<Num>> Div<T> for Vec2 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: T) -> Self {
        let rhs = rhs.into();
        vec2(self.x / rhs, self.y / rhs)
    }
}

impl Neg for Vec2 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        vec2(-self.x, -self.y)
    }
}

impl AddAssign for Vec2 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for Vec2 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl<T: Into<Num>> MulAssign<T> for Vec2 {
    #[inline]
    fn mul_assign(&mut self, rhs: T) {
        *self = *self * rhs;
    }
}

impl<T: Into<Num>> DivAssign<T> for Vec2 {
    #[inline]
    fn div_assign(&mut self, rhs: T) {
        *self = *self / rhs;
    }
}
