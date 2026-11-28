//! Four players and a portable crowd, described through the game SDK.

pub mod rehearsal;
mod rules;

use thrum::prelude::*;

/// Describe the full 10,000-body arena.
pub fn game() -> Game {
    crowd(10_000)
}

/// Describe an arena with the requested initial body count.
pub fn crowd(bodies: u32) -> Game {
    with_capacity(bodies, bodies + 128)
}

fn with_capacity(bodies: u32, capacity: u32) -> Game {
    Game::new("Crowd")
        .add(rules_module!(crate::rules))
        .max_entities(capacity)
        .resource(rules::CrowdSize(bodies))
        .scene(rules::arena)
        .add(rules::prefabs)
}
