//! A body's inertia tensor: a symmetric 3×3 matrix.
use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

/// A symmetric 3×3 matrix: a body's inertia tensor about its centre of mass in its own
/// axes, in kilogram square metres, or the inverse of one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[must_use]
pub struct Inertia {
    /// Moment about the first axis.
    pub xx: N,
    /// Moment about the second axis.
    pub yy: N,
    /// Moment about the third axis.
    pub zz: N,
    /// Product of the first and second axes.
    pub xy: N,
    /// Product of the first and third axes.
    pub xz: N,
    /// Product of the second and third axes.
    pub yz: N,
}

impl Inertia {
    /// A tensor with only principal moments.
    pub fn principal(xx: N, yy: N, zz: N) -> Self {
        Self {
            xx,
            yy,
            zz,
            ..Self::default()
        }
    }

    /// A solid box of a mass and half extents, about its centre.
    pub fn cuboid(mass: N, half_extents: Vector3) -> Self {
        let (x, y, z) = (
            half_extents.x * half_extents.x,
            half_extents.y * half_extents.y,
            half_extents.z * half_extents.z,
        );
        let third = mass / N::from_i32(3);
        Self::principal(third * (y + z), third * (x + z), third * (x + y))
    }

    /// A solid ball of a mass and radius, about its centre.
    pub fn sphere(mass: N, radius: N) -> Self {
        let moment = N::from_i32(2) * mass * radius * radius / N::from_i32(5);
        Self::principal(moment, moment, moment)
    }

    /// The product with a vector.
    #[must_use]
    pub fn apply(self, v: Vector3) -> Vector3 {
        Vector3::new(
            self.xx * v.x + self.xy * v.y + self.xz * v.z,
            self.xy * v.x + self.yy * v.y + self.yz * v.z,
            self.xz * v.x + self.yz * v.y + self.zz * v.z,
        )
    }

    /// The inverse, or `None` for a tensor that is not positive definite or not finite.
    pub fn inverse(self) -> Option<Self> {
        let Self {
            xx,
            yy,
            zz,
            xy,
            xz,
            yz,
        } = self;
        let c_xx = yy * zz - yz * yz;
        let c_xy = xz * yz - xy * zz;
        let c_xz = xy * yz - xz * yy;
        let det = xx * c_xx + xy * c_xy + xz * c_xz;
        // Leading minors positive: the tensor is positive definite.
        let definite = xx > N::ZERO && xx * yy - xy * xy > N::ZERO && det > N::ZERO;
        if !self.is_finite() || !det.is_finite() || !definite {
            return None;
        }
        let inverse = Self {
            xx: c_xx / det,
            yy: (xx * zz - xz * xz) / det,
            zz: (xx * yy - xy * xy) / det,
            xy: c_xy / det,
            xz: c_xz / det,
            yz: (xy * xz - xx * yz) / det,
        };
        inverse.is_finite().then_some(inverse)
    }
}

impl StateEncode for Inertia {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.xx.encode(digest);
        self.yy.encode(digest);
        self.zz.encode(digest);
        self.xy.encode(digest);
        self.xz.encode(digest);
        self.yz.encode(digest);
    }
}

impl StateDecode for Inertia {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            xx: N::decode(reader)?,
            yy: N::decode(reader)?,
            zz: N::decode(reader)?,
            xy: N::decode(reader)?,
            xz: N::decode(reader)?,
            yz: N::decode(reader)?,
        })
    }
}
