//! Skylark's windowless platformer rules.

/// The generated sprite, animation and tile catalog.
pub mod art;
pub mod rules;
mod screen;

use thrum::prelude::*;

/// Describe Skylark and its authored levels.
pub fn game() -> Game {
    Game::new("Skylark")
        .add(rules_module!(crate::rules))
        .settings::<rules::Feel>()
        .content::<rules::LevelDef>("levels")
        .scene((rules::level, screen::level))
        .add(rules::prefabs)
}
