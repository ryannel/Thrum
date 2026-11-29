//! Skylark's windowless platformer rules.

pub mod rules;

use thrum::prelude::*;

/// Describe Skylark and its authored levels.
pub fn game() -> Game {
    Game::new("Skylark")
        .add(rules_module!(crate::rules))
        .settings::<rules::Feel>()
        .content::<rules::LevelDef>("levels")
        .scene(rules::level)
        .add(rules::prefabs)
}
