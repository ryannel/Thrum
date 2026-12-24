//! A body's turn as a unit quaternion.
use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::{UnitTurn, Vector3};

/// Tolerance on `|norm - 1|` for accepting a unit quaternion in the rules profile.
const UNIT_TURN_TOLERANCE_DENOMINATOR: i32 = 1 << 16;

/// A body's turn: a unit quaternion `w + xi + yj + zk`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Turn {
    /// Scalar part.
    pub w: N,
    /// First vector part.
    pub x: N,
    /// Second vector part.
    pub y: N,
    /// Third vector part.
    pub z: N,
}

impl Default for Turn {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl From<UnitTurn> for Turn {
    fn from(turn: UnitTurn) -> Self {
        Self {
            w: turn.w,
            x: turn.x,
            y: turn.y,
            z: turn.z,
        }
    }
}

impl From<Turn> for UnitTurn {
    fn from(turn: Turn) -> Self {
        Self {
            w: turn.w,
            x: turn.x,
            y: turn.y,
            z: turn.z,
        }
    }
}

impl Turn {
    /// No turn.
    pub const IDENTITY: Self = Self {
        w: N::ONE,
        x: N::ZERO,
        y: N::ZERO,
        z: N::ZERO,
    };

    /// The unit quaternion in the direction of the four parts, or `None` when they are
    /// all zero or one is not finite.
    pub fn new(w: N, x: N, y: N, z: N) -> Option<Self> {
        let turn = Self { w, x, y, z };
        if !turn.is_finite() {
            return None;
        }
        let size = turn.size();
        (size.is_finite() && size > N::ZERO).then(|| turn.divided(size))
    }

    /// Whether every component is finite and the quaternion has unit length within tolerance.
    pub fn is_unit(self) -> bool {
        if !self.is_finite() {
            return false;
        }
        let size = self.size();
        size.is_finite()
            && (size - N::ONE).abs() <= N::ONE / N::from_i32(UNIT_TURN_TOLERANCE_DENOMINATOR)
    }

    /// Convert to `SIM-3D`'s [`UnitTurn`].
    pub fn to_unit_turn(self) -> UnitTurn {
        UnitTurn::from(self)
    }

    fn size(self) -> N {
        (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    fn divided(self, size: N) -> Self {
        Self {
            w: self.w / size,
            x: self.x / size,
            y: self.y / size,
            z: self.z / size,
        }
    }

    fn axis(self) -> Vector3 {
        Vector3::new(self.x, self.y, self.z)
    }

    /// Turn a vector by this rotation.
    #[must_use]
    pub fn rotate(self, v: Vector3) -> Vector3 {
        let two = N::from_i32(2);
        let t = self.axis().cross(v) * two;
        v + t * self.w + self.axis().cross(t)
    }

    /// Turn a vector back by this rotation.
    #[must_use]
    pub fn unrotate(self, v: Vector3) -> Vector3 {
        self.conjugate().rotate(v)
    }

    pub(crate) fn conjugate(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// This turn followed by `other`, renormalised.
    pub fn then(self, other: Self) -> Self {
        let (a, b) = (other, self);
        let product = Self {
            w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
            x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        };
        product.normalised()
    }

    /// Advance by an angular velocity for a time: `q + h/2 (0, ω) q`, renormalised.
    pub(crate) fn advance(self, angular: Vector3, h: N) -> Self {
        if angular == Vector3::ZERO {
            return self;
        }
        let half = h / N::from_i32(2);
        let axis = self.axis();
        let w = -angular.dot(axis);
        let v = angular * self.w + angular.cross(axis);
        Self {
            w: self.w + half * w,
            x: self.x + half * v.x,
            y: self.y + half * v.y,
            z: self.z + half * v.z,
        }
        .normalised()
    }

    /// Length of the difference between two unit turns: half the angle between them, for a
    /// small one.
    pub(crate) fn distance(self, other: Self) -> N {
        Self {
            w: self.w - other.w,
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
        .size()
    }

    fn normalised(self) -> Self {
        let size = self.size();
        if size > N::ZERO {
            self.divided(size)
        } else {
            Self::IDENTITY
        }
    }
}

impl StateEncode for Turn {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.w.encode(digest);
        self.x.encode(digest);
        self.y.encode(digest);
        self.z.encode(digest);
    }
}

impl StateDecode for Turn {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let turn = Self {
            w: N::decode(reader)?,
            x: N::decode(reader)?,
            y: N::decode(reader)?,
            z: N::decode(reader)?,
        };
        if turn.is_unit() {
            Ok(turn)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}
