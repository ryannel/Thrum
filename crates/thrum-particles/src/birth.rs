use glam::{Vec2, Vec3};

/// An authored value with symmetric uniform variation about its centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// Mean of the draws.
    pub centre: f32,
    /// Maximum absolute departure from the mean.
    pub radius: f32,
}

impl Spread {
    /// The same value for every particle.
    pub const fn fixed(value: f32) -> Self {
        Self {
            centre: value,
            radius: 0.0,
        }
    }

    pub(crate) fn max(self) -> f32 {
        self.centre + self.radius
    }

    fn valid(self) -> bool {
        self.radius >= 0.0 && self.centre >= self.radius && self.max().is_finite()
    }

    fn sample(self, unit: f32) -> f32 {
        self.centre + self.radius * unit
    }
}

/// How a drop or a puff scatters light, stretches and fades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// Radius at birth and at expiry, in metres.
    pub radius: [f32; 2],
    /// Fractional half-range of the radius. Each particle keeps one
    /// draw over its lifetime. Zero gives identical-sized drops.
    pub radius_spread: f32,
    /// Central opacity at birth and at expiry, in the range zero to one.
    /// With increasing radius, the fading part of that coverage dilutes
    /// over the expanding disc. Constant and rising opacity stay linear.
    pub opacity: [f32; 2],
    /// Fraction of the radius fading to the edge, in (0, 1].
    pub softness: f32,
    /// Seconds of motion represented by the long axis. Coverage is
    /// spread along the trail, preserving the projected area of the drop.
    pub stretch: f32,
    /// Share of scattered light in the forward lobe, in the range zero to one.
    pub forward: f32,
}

/// A scene declares kinds in compositing order, once at preparation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    /// Particle slots reserved for simultaneously living births.
    pub capacity: u32,
    /// Linear drag toward the wind in inverse seconds.
    pub drag: Spread,
    /// Downward acceleration in metres per second squared.
    pub gravity: Spread,
    /// Multiplier on the wind at birth.
    pub wind: Spread,
    /// Lifetime in seconds.
    pub lifetime: Spread,
    /// Optical properties.
    pub appearance: Appearance,
}

impl Kind {
    pub(crate) fn valid(self) -> bool {
        let a = self.appearance;
        self.capacity > 0
            && self.drag.valid()
            && self.wind.valid()
            && self.gravity.valid()
            && self.lifetime.valid()
            && self.lifetime.centre > self.lifetime.radius
            && a.radius.iter().all(|r| r.is_finite() && *r >= 0.0)
            && a.radius.iter().any(|r| *r > 0.0)
            && (0.0..1.0).contains(&a.radius_spread)
            && a.radius
                .iter()
                .all(|r| (r * (1.0 + a.radius_spread)).is_finite())
            && a.opacity.iter().all(|v| (0.0..=1.0).contains(v))
            && a.softness > 0.0
            && a.softness <= 1.0
            && (0.0..=1.0).contains(&a.forward)
            && a.stretch >= 0.0
            && a.stretch.is_finite()
    }
}

/// One cause at one committed tick. A source publishes records in stable order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Birth {
    /// Index into the scene's kinds.
    pub kind: usize,
    /// Stable identity of the event or emitter, independent of the camera.
    pub cause: u64,
    /// Number to launch as a group. A birth is accepted or refused whole.
    pub count: u32,
    /// World origin, in metres.
    pub position: Vec3,
    /// Per-axis half-width about the origin.
    pub position_spread: Vec3,
    /// Mean launch velocity, in metres per second.
    pub velocity: Vec3,
    /// Per-axis half-width about the launch velocity.
    pub velocity_spread: Vec3,
    /// Stop drawing below this height in metres, e.g. the receiving water.
    pub level: Option<f32>,
}

impl Birth {
    pub(crate) fn valid(self) -> bool {
        let finite = |mean: Vec3, spread: Vec3| {
            spread.cmpge(Vec3::ZERO).all() && (mean.abs() + spread).is_finite()
        };
        self.count != 0
            && finite(self.position, self.position_spread)
            && finite(self.velocity, self.velocity_spread)
            && self.level.is_none_or(f32::is_finite)
    }

    /// Display a stable prefix of this birth. All indices are already drawn
    /// independently from the cause's seed. A positive budget preserves at
    /// least its first cue. Selecting it changes no capacity decision.
    pub fn draw_count(self, percent: u32) -> Option<u32> {
        if percent > 100 {
            return None;
        }
        // Split before multiplying so the same expression fits a shader u32.
        Some(self.count / 100 * percent + (self.count % 100 * percent).div_ceil(100))
    }

    /// The index-th draw from this birth. Wind is the scene's horizontal
    /// velocity in X,Z order at the birth position and tick.
    pub fn particle(self, kind: &Kind, tick: u64, index: u32, wind: Vec2) -> Option<Particle> {
        if index >= self.count {
            return None;
        }
        let seed = mix(birth_key(self.cause, tick) ^ index);
        let mut state = seed;
        let mut signed = || {
            state = state.wrapping_add(0x9e37_79b9);
            (mix(state) >> 8) as f32 * (1.0 / 8_388_608.0) - 1.0
        };
        let position =
            self.position + self.position_spread * Vec3::new(signed(), signed(), signed());
        let velocity =
            self.velocity + self.velocity_spread * Vec3::new(signed(), signed(), signed());
        Some(Particle {
            position,
            velocity,
            drag: kind.drag.sample(signed()),
            gravity: kind.gravity.sample(signed()),
            wind: Vec3::new(wind.x, 0.0, wind.y) * kind.wind.sample(signed()),
            lifetime: kind.lifetime.sample(signed()),
            radius_scale: 1.0 + kind.appearance.radius_spread * signed(),
            level: self.level.unwrap_or(f32::MIN),
            seed,
        })
    }
}

/// A single draw. No evolving position or velocity is stored between frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// Launch point in world space.
    pub position: Vec3,
    /// Launch velocity.
    pub velocity: Vec3,
    /// Drag coefficient.
    pub drag: f32,
    /// Downward acceleration.
    pub gravity: f32,
    /// Effective wind at birth.
    pub wind: Vec3,
    /// Age at expiry, in seconds.
    pub lifetime: f32,
    /// Size relative to the radius curve for this kind.
    pub radius_scale: f32,
    /// Lowest visible world height.
    pub level: f32,
    /// Stable order for taking subsets of a birth at lower quality.
    pub seed: u32,
}

// An integer permutation. Keep high bits of both identifiers and consume
// consecutive indices in different orders at different births.
fn mix(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

pub(crate) fn birth_key(cause: u64, tick: u64) -> u32 {
    let halves = |v: u64| {
        let [a, b, c, d, e, f, g, h] = v.to_le_bytes();
        [
            u32::from_le_bytes([a, b, c, d]),
            u32::from_le_bytes([e, f, g, h]),
        ]
    };
    halves(cause)
        .into_iter()
        .chain(halves(tick))
        .fold(0x243f_6a88, |key, word| mix(key ^ word))
}
