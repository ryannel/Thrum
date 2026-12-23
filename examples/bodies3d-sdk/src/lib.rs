//! A yard on 3D rigid bodies, described through the game SDK.
//!
//! A tower of ten crates and a pyramid fall asleep and are knocked over, a rain of balls,
//! capsules, boxes and hammers lands on rolling ground, a character pushes crates, a lift turns
//! as it rises with a load on it, and a doorway counts who goes through. The run is the same on
//! every machine, whatever is rewound on the way.

pub mod rehearsal;
mod rules;

use thrum::prelude::*;

/// Describe the yard with sixty loose things, as it opens.
pub fn game() -> Game {
    yard(60)
}

pub use rules::Walk;

/// Describe the yard with the requested number of loose things in its rain.
pub fn yard(loose: u32) -> Game {
    Game::new("Yard")
        .add(rules_module!(crate::rules))
        .max_entities(loose + 128)
        .resource(rules::Rain(loose))
        .scene(rules::yard)
}

/// Describe that number of loose crates over level ground in columns of ten, a little apart, so
/// that they fall, pile up and come to rest. It is what a cost is measured on.
pub fn heap(crates: u32) -> Game {
    Game::new("Heap")
        .add(rules_module!(crate::rules))
        .max_entities(crates + 16)
        .resource(rules::Rain(crates))
        .scene(rules::heap)
}
