//! A crowd walks a yard of walls, slopes, stairs and hills, described through the game SDK.
//!
//! Every walker is one `Space3d::move_shape` a tick. Around it stand the things that catch a
//! character out: corners, a doorway, low ceilings, a 30 and a 60 degree slope, stairs of 0.3 m
//! steps with a gap between them, blocks just too high to step on, columns, a dome, rolling ground,
//! a gate that shuts and a deck that rises. The yard is the engine's proof that nobody falls
//! through any of it, sinks into the deck, walks over a barrier or stops on open ground.

pub mod rehearsal;
mod rules;

use thrum::prelude::*;

pub use rules::Walk;

/// Describe the yard with the requested number of walkers beside the player's own.
pub fn course(walkers: u32) -> Game {
    Game::new("Course")
        .add(rules_module!(crate::rules))
        .max_entities(walkers + 64)
        .resource(rules::Crowd(walkers))
        .scene(rules::walk_the_course)
}

/// The yard as it is walked by default.
pub fn game() -> Game {
    course(24)
}
