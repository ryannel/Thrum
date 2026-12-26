//! Evenfall: a walk round a lake while the Sun goes down, with six lanterns to light on the way.

mod art;
pub mod rules;
mod screen;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("Evenfall")
        .add(rules_module!(crate::rules))
        .scene((rules::lake, screen::lake))
        .add(rules::prefabs)
}
