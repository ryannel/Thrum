//! The course's rules, held to a calculation made apart from them.

use helm_course::{
    game,
    playtests::STEERED_TICKS,
    rules::{
        BASE_THRUST, CourseState, DRAG_RETENTION, Pilot, REFERENCE_MAX_TICKS,
        SETTLE_CONSECUTIVE_TICKS, SETTLE_TOLERANCE, TARGET_X,
    },
};
use thrum::prelude::*;

/// Steer right for the plan's ticks and let go, in the game itself.
fn play(seed: u64) -> Result<CourseState> {
    let mut course = game().test_setup().seed(seed).start()?;
    for tick in 0..REFERENCE_MAX_TICKS {
        course.steer(Pilot::STEER, i32::from(tick < STEERED_TICKS));
        course.step()?;
    }
    course.resource::<CourseState>()
}

/// The same with no wind, in plain single precision.
fn calculate() -> (f32, Option<u64>) {
    let (mut x, mut velocity, mut peak, mut held, mut settled) =
        (0.0_f32, 0.0_f32, 0.0_f32, 0, None);
    for tick in 1..=REFERENCE_MAX_TICKS {
        let steer = if tick <= STEERED_TICKS { 1.0 } else { 0.0 };
        velocity = velocity * DRAG_RETENTION + steer * BASE_THRUST;
        x += velocity;
        peak = peak.max(x);
        held = if (x - TARGET_X).abs() <= SETTLE_TOLERANCE {
            held + 1
        } else {
            0
        };
        if held == SETTLE_CONSECUTIVE_TICKS && settled.is_none() {
            settled = Some(tick + 1 - u64::from(SETTLE_CONSECUTIVE_TICKS));
        }
    }
    (peak, settled)
}

#[test]
fn a_calm_day_matches_the_calculation_and_wind_does_not() -> Result {
    let (peak, settled) = calculate();
    assert_eq!(settled, Some(8));
    let (mut calm, mut windy) = (0, 0);
    for seed in 0..40 {
        let course = play(seed)?;
        if course.gust_accel == 0 {
            calm += 1;
            assert_eq!(
                (course.peak_x, course.settling_tick),
                (num(peak), settled),
                "seed {seed}"
            );
        } else {
            windy += 1;
            assert_ne!(course.peak_x, num(peak), "seed {seed}");
        }
    }
    assert!(
        calm > 0 && windy > calm,
        "{calm} calm days and {windy} windy ones"
    );
    Ok(())
}
