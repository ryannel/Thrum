use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::cloth::length;

/// A part of a body that cloth stays out of: a cone with round ends.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limb {
    /// The middles of its two ends.
    pub ends: [Vector3; 2],
    /// How thick it is at each.
    pub radii: [Number; 2],
}

/// How a point is to a limb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    /// How far inside the limb it is. Under zero, it is that far outside.
    pub deep: Number,
    /// The shortest way out.
    pub out: Vector3,
    /// Where along the limb, from 0 at its first end to 1.
    pub along: Number,
}

/// A limb with what every question about it needs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cone {
    from: Vector3,
    way: Vector3,
    long: Number,
    /// The tangent of the angle between its axis and its side.
    slope: Number,
    thick: Number,
    /// How much thicker its far end is.
    grows: Number,
}

impl Limb {
    /// This limb `share` of the way to where `to` has it.
    pub(crate) fn toward(&self, to: &Self, share: Number) -> Self {
        let part = |end: usize| self.ends[end] + (to.ends[end] - self.ends[end]) * share;
        Self {
            ends: [part(0), part(1)],
            radii: to.radii,
        }
    }

    pub(crate) fn thicker(mut self, by: Number) -> Self {
        self.radii = self.radii.map(|radius| radius + by);
        self
    }

    pub(crate) fn cone(&self) -> Cone {
        let [from, to] = self.ends;
        let [thick, end] = self.radii;
        let way = to - from;
        let long = length(way);
        if long < Number::literal(1e-6) {
            return Cone {
                from,
                way: Vector3::AXES[1],
                long: Number::ZERO,
                slope: Number::ZERO,
                thick,
                grows: Number::ZERO,
            };
        }
        // A side steeper than this is all but a ball about the thicker end.
        let steepest = Number::literal(0.95);
        let sine = ((thick - end) / long).clamp(-steepest, steepest);
        Cone {
            from,
            way: way / long,
            long,
            slope: sine / (Number::ONE - sine * sine).sqrt(),
            thick,
            grows: end - thick,
        }
    }

    /// How a point is to this limb.
    pub fn touch(&self, at: Vector3) -> Touch {
        self.cone().touch(at)
    }
}

impl Cone {
    /// A point `t` along the axis and `r` out of it is nearest to the ball at `t - r tan(a)`.
    #[inline]
    pub(crate) fn touch(&self, at: Vector3) -> Touch {
        let from = at - self.from;
        let t = from.dot(self.way);
        let r = length(from - self.way * t);
        let s = (t - r * self.slope).clamp(Number::ZERO, self.long);
        let away = from - self.way * s;
        let far = length(away);
        let along = if self.long > Number::ZERO {
            s / self.long
        } else {
            Number::ZERO
        };
        Touch {
            deep: self.thick + self.grows * along - far,
            out: if far > Number::literal(1e-6) {
                away / far
            } else {
                Vector3::AXES[1]
            },
            along,
        }
    }
}
