//! A point in the plane avoidance is solved in, with the few operations the solver needs.

use std::ops::{Add, Mul, Neg, Sub};

use thrum_core::profile::{Number, StateEncode, Vector};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct P {
    pub(crate) x: Number,
    pub(crate) y: Number,
}

impl P {
    pub(crate) const ZERO: Self = Self {
        x: Number::ZERO,
        y: Number::ZERO,
    };

    pub(crate) fn new(x: Number, y: Number) -> Self {
        Self { x, y }
    }

    pub(crate) fn dot(self, other: Self) -> Number {
        self.x * other.x + self.y * other.y
    }

    /// The two-dimensional cross product: positive when `other` lies to the left of `self`.
    pub(crate) fn det(self, other: Self) -> Number {
        self.x * other.y - self.y * other.x
    }

    pub(crate) fn abs_sq(self) -> Number {
        self.dot(self)
    }

    pub(crate) fn length(self) -> Number {
        self.abs_sq().sqrt()
    }

    /// Unit vector, or none for the zero vector or one too short to give a direction.
    pub(crate) fn unit(self) -> Option<Self> {
        let scale = self.x.abs().max(self.y.abs());
        if scale == Number::ZERO || !scale.is_finite() {
            return None;
        }
        let scaled = Self::new(self.x / scale, self.y / scale);
        let length = scaled.length();
        Some(Self::new(scaled.x / length, scaled.y / length))
    }

    /// The vector turned a quarter turn to the left.
    pub(crate) fn left(self) -> Self {
        Self::new(-self.y, self.x)
    }

    /// Scaled down to a length, leaving a shorter one as it is, so rounding never lands above it.
    pub(crate) fn clamp_length(self, limit: Number) -> Self {
        if self.length() <= limit {
            return self;
        }
        self.unit().map_or(Self::ZERO, |direction| {
            direction * (limit * crate::shrink())
        })
    }
}

impl From<Vector> for P {
    fn from(value: Vector) -> Self {
        Self::new(value.x, value.y)
    }
}

impl From<P> for Vector {
    fn from(value: P) -> Self {
        Self {
            x: value.x,
            y: value.y,
        }
    }
}

impl Add for P {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for P {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<Number> for P {
    type Output = Self;
    fn mul(self, rhs: Number) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Neg for P {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}
