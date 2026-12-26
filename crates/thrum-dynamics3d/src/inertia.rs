//! A body's inertia tensor: a symmetric 3×3 matrix.
use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::Turn;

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
    /// No resistance and no response to any turn.
    pub const ZERO: Self = Self {
        xx: N::ZERO,
        yy: N::ZERO,
        zz: N::ZERO,
        xy: N::ZERO,
        xz: N::ZERO,
        yz: N::ZERO,
    };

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

    /// A thing whose mass has these second moments about its centre: `xx yy zz xy xz yz`.
    pub fn of_moments([xx, yy, zz, xy, xz, yz]: [N; 6]) -> Self {
        Self {
            xx: yy + zz,
            yy: xx + zz,
            zz: xx + yy,
            xy: -xy,
            xz: -xz,
            yz: -yz,
        }
    }

    /// A solid ball of a mass and radius, about its centre.
    pub fn sphere(mass: N, radius: N) -> Self {
        let moment = N::from_i32(2) * mass * radius * radius / N::from_i32(5);
        Self::principal(moment, moment, moment)
    }

    /// A solid uniform capsule along local Y (`-half_height..=+half_height`, radius `radius`),
    /// computed as a cylinder plus two hemispherical caps shifted by the parallel-axis theorem.
    pub fn capsule(mass: N, half_height: N, radius: N) -> Self {
        let pi = N::literal(std::f32::consts::PI);
        let r2 = radius * radius;
        let h2 = half_height * half_height;
        let v_cyl = N::from_i32(2) * pi * r2 * half_height;
        let v_sph = N::from_i32(4) * pi * r2 * radius / N::from_i32(3);
        let v_total = v_cyl + v_sph;
        let m_cyl = mass * (v_cyl / v_total);
        let m_sph = mass * (v_sph / v_total);

        let iy = m_cyl * r2 / N::from_i32(2) + N::from_i32(2) * m_sph * r2 / N::from_i32(5);
        let ix = m_cyl * (r2 / N::from_i32(4) + h2 / N::from_i32(3))
            + m_sph
                * (N::from_i32(2) * r2 / N::from_i32(5)
                    + h2
                    + N::from_i32(3) * half_height * radius / N::from_i32(4));
        Self::principal(ix, iy, ix)
    }

    /// Rotate this inertia tensor by `turn`: `R I Rᵀ`.
    pub fn rotated(self, turn: Turn) -> Self {
        let c0 = turn.rotate(self.apply(turn.unrotate(Vector3::AXES[0])));
        let c1 = turn.rotate(self.apply(turn.unrotate(Vector3::AXES[1])));
        let c2 = turn.rotate(self.apply(turn.unrotate(Vector3::AXES[2])));
        let half = N::ONE / N::from_i32(2);
        Self {
            xx: c0.x,
            yy: c1.y,
            zz: c2.z,
            xy: (c0.y + c1.x) * half,
            xz: (c0.z + c2.x) * half,
            yz: (c1.z + c2.y) * half,
        }
    }

    /// Shift this inertia tensor from its own centre of mass by `offset` using the
    /// parallel-axis theorem: `I + m ((d·d) E - d dᵀ)`.
    pub fn shifted(self, mass: N, offset: Vector3) -> Self {
        let d2 = offset.dot(offset);
        Self {
            xx: self.xx + mass * (d2 - offset.x * offset.x),
            yy: self.yy + mass * (d2 - offset.y * offset.y),
            zz: self.zz + mass * (d2 - offset.z * offset.z),
            xy: self.xy - mass * offset.x * offset.y,
            xz: self.xz - mass * offset.x * offset.z,
            yz: self.yz - mass * offset.y * offset.z,
        }
    }

    /// Sum two inertia tensors about the same reference point and axes.
    pub fn combined(self, other: Self) -> Self {
        Self {
            xx: self.xx + other.xx,
            yy: self.yy + other.yy,
            zz: self.zz + other.zz,
            xy: self.xy + other.xy,
            xz: self.xz + other.xz,
            yz: self.yz + other.yz,
        }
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
