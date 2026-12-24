//! Headless steering course with inertia, drag and a seeded lateral gust.

pub mod playtests;
pub mod rules;

use thrum::prelude::*;

/// Describe the helm-course game and its authoritative rules.
pub fn game() -> Game {
    Game::new("Helm Course")
        .add(rules_module!(crate::rules))
        .settings::<rules::Helm>()
        .resource(rules::CourseState::default())
        .scene(rules::course)
        .playtest(playtests::reach_the_mark)
}
