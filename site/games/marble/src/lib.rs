//! Rollaway: a heavy ball, a small course in the sky, and a clock.

mod art;
pub mod rules;
mod screen;
pub mod survey;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Rollaway")
        .add(rules_module!(crate::rules))
        .saved::<rules::Best>(rules::BEST)
        .scene((rules::course, screen::look, survey::survey))
}
