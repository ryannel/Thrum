//! The clearing's world: each fixture animal's committed transform on every published tick.
//!
//! The example stands in for the world a game runs. It commits a route for each animal, seeded
//! and fixed, from a speed and turn rate that ease between keys. Nothing here poses a body:
//! `thrum-animation` reads the committed motion and chooses, advances and plants the gaits.
use std::sync::Arc;

use thrum_asset_gpu::Published;

/// Published ticks per second.
pub(super) const TICK_RATE: f32 = 60.0;

/// One key of a route: from `at` seconds, ease to this speed (metres per second) and turn rate
/// (radians per second, positive to the left) over `ease` seconds.
#[derive(Clone, Copy)]
struct Key {
    at: f32,
    ease: f32,
    speed: f32,
    rate: f32,
}

const fn key(at: f32, ease: f32, speed: f32, rate: f32) -> Key {
    Key {
        at,
        ease,
        speed,
        rate,
    }
}

/// A fixture animal's route: stand, walk, quicken to a trot, slow, turn in an arc, stop and
/// turn on the spot to each side. The second animal starts later and keeps other speeds.
fn keys(animal: u32) -> (Published, Vec<Key>) {
    if animal == 0 {
        (
            Published::at([-4.6, 0.0, 0.25], 0.0),
            vec![
                key(1.6, 1.4, 0.45, 0.0),
                key(5.0, 1.2, 1.3, 0.0),
                key(8.2, 1.4, 0.5, 0.0),
                key(9.8, 0.8, 0.5, 0.45),
                key(13.0, 1.6, 0.0, 0.0),
                key(15.6, 0.5, 0.0, 0.75),
                key(17.8, 0.5, 0.0, 0.0),
                key(18.8, 0.5, 0.0, -0.75),
                key(21.0, 0.5, 0.0, 0.0),
            ],
        )
    } else {
        (
            Published::at([-5.6, 0.0, 1.7], 0.0),
            vec![
                key(2.3, 1.6, 0.36, 0.0),
                key(5.6, 1.4, 1.5, 0.0),
                key(8.4, 1.6, 0.4, 0.0),
                key(10.2, 0.8, 0.42, 0.32),
                key(13.4, 1.8, 0.0, 0.0),
                key(16.0, 0.5, 0.0, -0.6),
                key(18.3, 0.5, 0.0, 0.0),
                key(19.2, 0.5, 0.0, 0.6),
                key(21.4, 0.5, 0.0, 0.0),
            ],
        )
    }
}

/// Seconds the routes run before every animal stands still for good.
pub(super) const ROUTE_SECONDS: f32 = 23.0;

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The committed transform on every tick of one animal's route.
#[derive(Clone)]
pub(super) struct Route(Arc<[Published]>);

impl Route {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a route of a few thousand positive ticks"
    )]
    pub(super) fn new(animal: u32) -> Self {
        let (start, keys) = keys(animal);
        let dt = 1.0 / TICK_RATE;
        let ticks = (ROUTE_SECONDS * TICK_RATE) as usize;
        let mut at = start;
        let mut out = Vec::with_capacity(ticks + 1);
        out.push(at);
        let (mut speed, mut rate) = (0.0, 0.0);
        let mut from = (0.0, 0.0);
        let mut next = 0;
        for tick in 1..=ticks {
            let t = tick as f32 * dt;
            while next < keys.len() && keys[next].at <= t {
                from = (speed, rate);
                next += 1;
            }
            if let Some(k) = next.checked_sub(1).map(|i| keys[i]) {
                let u = smooth((t - k.at) / k.ease);
                speed = from.0 + (k.speed - from.0) * u;
                rate = from.1 + (k.rate - from.1) * u;
            }
            at.yaw += rate * dt;
            let forward = [at.yaw.cos(), 0.0, -at.yaw.sin()];
            at = Published::at(
                [
                    at.position.x + forward[0] * speed * dt,
                    0.0,
                    at.position.z + forward[2] * speed * dt,
                ],
                at.yaw,
            );
            out.push(at);
        }
        Self(out.into())
    }

    /// The committed transform at `tick`; the last one holds after the route ends.
    #[expect(clippy::cast_possible_truncation, reason = "ticks of a short route")]
    pub(super) fn at(&self, tick: u64) -> Published {
        self.0[(tick as usize).min(self.0.len() - 1)]
    }

    /// The transform drawn at `tick` and fraction `alpha`.
    pub(super) fn presented(&self, tick: u64, alpha: f32) -> [f32; 3] {
        let (a, b) = (self.at(tick).position, self.at(tick + 1).position);
        (a + (b - a) * alpha).to_array()
    }
}

/// The published tick and fraction shown for scenario `seconds`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "scenario seconds are finite and not negative"
)]
pub(super) fn tick_at(seconds: f32) -> (u64, f32) {
    let ticks = f64::from(seconds.max(0.0)) * f64::from(TICK_RATE);
    (ticks.floor() as u64, (ticks - ticks.floor()) as f32)
}
