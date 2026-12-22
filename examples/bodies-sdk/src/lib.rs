//! Rocks, wells and a yard of crates on rigid bodies, described through the game SDK.
//!
//! Three hundred rocks fall under gravity and are pulled by two wells, and a rule shatters a
//! rock when a contact presses it hard enough. Beside them, a yard holds a stack of crates, a
//! crate the player's upright character pushes, a lift a rule moves with a crate on it, and a
//! pile that sleeps and is woken.

pub mod rehearsal;
mod rules;

use thrum::prelude::*;

pub use rules::Walk;

/// Describe the field with its 300 rocks.
pub fn game() -> Game {
    bodies(300)
}

/// Describe the field with the requested number of rocks.
pub fn bodies(rocks: u32) -> Game {
    Game::new("Bodies")
        .add(rules_module!(crate::rules))
        .max_entities(rocks * 8 + 256)
        .resource(rules::Count(rocks))
        .scene(rules::field)
        .scene(rules::bay)
}
