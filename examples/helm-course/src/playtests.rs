//! What `thrum playtest` plays, such as
//! `thrum playtest reach_the_mark --compare helm.steering=0.9,1,1.1`.

use thrum::{Playtest, prelude::*};

use crate::rules::{CourseState, Pilot, TARGET_X};

/// Ticks the plan steers right before it lets go.
pub const STEERED_TICKS: u64 = 6;

/// Steer right for six ticks, let go, and see whether the ship comes to rest on the mark.
pub fn reach_the_mark(test: &mut Playtest) {
    test.lasts(seconds(2));
    test.bot(|game, _| {
        game.steer(
            Pilot::STEER,
            i32::from(game.committed_tick() < STEERED_TICKS),
        );
        Ok(())
    });
    test.goal("settled", |game| {
        Ok(game.resource::<CourseState>()?.settled)
    });
    test.number("overshoot", |game| {
        let past = game.resource::<CourseState>()?.peak_x - num(TARGET_X);
        Ok(past.max(Num::ZERO))
    })
    .less_is_better();
    test.number("settling tick", |game| {
        Ok(game.resource::<CourseState>()?.settling_tick)
    })
    .less_is_better();
}
