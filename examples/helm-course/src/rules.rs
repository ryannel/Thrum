//! Authoritative rules for the helm course: ship inertia, drag, steering and seeded gust.

use thrum::prelude::*;

/// Target horizontal position the ship aims to reach and hold.
pub const TARGET_X: f32 = 1.0;

/// Half-width of the settling band around [`TARGET_X`].
pub const SETTLE_TOLERANCE: f32 = 0.05;

/// Consecutive ticks within [`SETTLE_TOLERANCE`] of [`TARGET_X`] required to count as settled.
pub const SETTLE_CONSECUTIVE_TICKS: u32 = 10;

/// First tick (1-based) on which the seeded lateral gust acts.
pub const GUST_START_TICK: u64 = 7;

/// Last tick (1-based, inclusive) on which the seeded lateral gust acts.
pub const GUST_END_TICK: u64 = 10;

/// Default tick limit for the reference scenario.
pub const REFERENCE_MAX_TICKS: u64 = 120;

/// Velocity retention factor per tick (`1 - drag`, with `drag = 0.5`).
pub const DRAG_RETENTION: f32 = 0.5;

/// Base steering acceleration per tick at `Helm::steering = 1.0` (`11 / 128`, exact in binary32).
pub const BASE_THRUST: f32 = 0.085_937_5;

/// Number of seed classes used to draw the gust; class `0` has no wind.
pub const WIND_SEED_CLASSES: u32 = 10;

/// Minimum per-tick gust acceleration magnitude when wind is present.
pub const MIN_GUST_ACCEL: f32 = 0.002;

/// Maximum per-tick gust acceleration magnitude when wind is present.
pub const MAX_GUST_ACCEL: f32 = 0.025;

/// Player actions for steering the course ship.
#[derive(Actions)]
pub struct Pilot {
    /// Horizontal steering axis (`-1` left, `+1` right).
    #[bind(Keys::A_D, Keys::LEFT_RIGHT)]
    pub steer: Axis,
}

/// Shared steering setting tuned without rebuilding the game.
#[derive(Settings)]
pub struct Helm {
    /// Multiplier on the ship's steering thrust.
    #[slider(0.25..=2.0, default = 1.0, label = "Steering")]
    pub steering: Num,
}

/// Per-ship motion state with inertia.
#[derive(Component, Default)]
pub struct Ship {
    /// Current horizontal velocity in world units per tick.
    pub velocity_x: Num,
}

/// Course progress and seeded gust state tracked across ticks.
#[derive(Resource, Default)]
pub struct CourseState {
    /// Number of ticks stepped so far.
    pub tick: u64,
    /// Peak horizontal position observed so far.
    pub peak_x: Num,
    /// Current streak of consecutive ticks within [`SETTLE_TOLERANCE`] of [`TARGET_X`].
    pub in_band_streak: u32,
    /// First tick of the first ten-tick settling streak, if reached.
    pub settling_tick: Option<u64>,
    /// Whether the ship has satisfied the settling stop condition.
    pub settled: bool,
    /// Whether the seed's gust parameters have been drawn.
    pub gust_initialized: bool,
    /// Per-tick acceleration applied during ticks [`GUST_START_TICK`]..=[`GUST_END_TICK`].
    pub gust_accel: Num,
    /// Steering control value read by [`step_ship`] on the most recent tick.
    pub last_steer_read: Num,
}

/// Spawn the course ship at the origin with zero initial velocity.
pub fn ship() -> impl Spawn {
    (Transform2d::at(0, 0), Ship::default())
}

/// Configure the course scene with its player ship and step rule.
pub fn course(scene: &mut Scene) {
    scene.players().spawn(ship).control(step_ship);
}

/// Advance the ship by one tick with inertia, drag, steering thrust and the seeded gust.
#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule signatures pass Res, ResMut and Random by value"
)]
pub fn step_ship(
    at: &mut Transform2d,
    ship: &mut Ship,
    pilot: &Pilot,
    helm: Res<'_, Helm>,
    mut state: ResMut<'_, CourseState>,
    mut rng: Random,
) {
    state.tick += 1;

    if !state.gust_initialized {
        state.gust_initialized = true;
        let class = rng.below(WIND_SEED_CLASSES);
        if class == 0 {
            state.gust_accel = Num::ZERO;
        } else {
            let sign = if rng.below(2) == 0 {
                Num::ONE
            } else {
                -Num::ONE
            };
            let strength = rng.between(num(MIN_GUST_ACCEL), num(MAX_GUST_ACCEL));
            state.gust_accel = sign * strength;
        }
    }

    let gust = if (GUST_START_TICK..=GUST_END_TICK).contains(&state.tick) {
        state.gust_accel
    } else {
        Num::ZERO
    };

    let thrust = pilot.steer * helm.steering * num(BASE_THRUST);
    state.last_steer_read = *pilot.steer;
    ship.velocity_x = ship.velocity_x * num(DRAG_RETENTION) + thrust + gust;
    at.position.x += ship.velocity_x;

    if at.position.x > state.peak_x {
        state.peak_x = at.position.x;
    }

    let distance = (at.position.x - num(TARGET_X)).abs();
    if distance <= num(SETTLE_TOLERANCE) {
        state.in_band_streak += 1;
        if state.settling_tick.is_none() && state.in_band_streak >= SETTLE_CONSECUTIVE_TICKS {
            state.settling_tick = Some(state.tick + 1 - u64::from(SETTLE_CONSECUTIVE_TICKS));
            state.settled = true;
        }
    } else {
        state.in_band_streak = 0;
    }
}
