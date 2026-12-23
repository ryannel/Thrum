//! Exact motion in a constant wind. The GPU uses the same two time integrals.
use super::Particle;
use glam::Vec3;
use thrum_render::contribution::EffectTime;

/// Seconds from a committed birth to the display sample. Subtract integers
/// first, even when the frame is many months into a run. Negative is unborn.
pub fn age_seconds(time: EffectTime, born: u64) -> f32 {
    let ticks = i128::from(time.tick) - i128::from(born);
    let phase = if time.capture {
        1.0
    } else {
        time.display_phase
    };
    (ticks as f32 - 1.0 + phase) * time.tick_duration.as_secs_f32()
}

/// Position and velocity of a live particle, in metres and metres per second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// World position.
    pub position: Vec3,
    /// World velocity, also used to orient and stretch a drop.
    pub velocity: Vec3,
}

impl Particle {
    /// Sample at an age in seconds. A drop that reaches its lower bound
    /// leaves the draw. Wind is horizontal, so it cannot come back up.
    pub fn at(self, age: f32) -> Option<Motion> {
        if !(0.0..self.lifetime).contains(&age) || self.position.y < self.level {
            return None;
        }
        let z = age * self.drag;
        // A = integral of exp(-k t), B = integral of A. Direct evaluation
        // of B loses its leading term for short ages and nearly ballistic drops.
        let (a, b) = if z < 0.1 {
            let b = 0.5 - z * (1.0 / 6.0 - z * (1.0 / 24.0 - z * (1.0 / 120.0 - z / 720.0)));
            (age * (1.0 - z * b), age * age * b)
        } else {
            let a = -(-z).exp_m1() / self.drag;
            (a, (age - a) / self.drag)
        };
        let accel = -Vec3::Y * self.gravity;
        let relative = self.velocity - self.wind;
        let position = self.position + self.velocity * a + (self.wind * self.drag + accel) * b;
        let velocity = self.velocity + (accel - relative * self.drag) * a;
        (position.y >= self.level).then_some(Motion { position, velocity })
    }
}
