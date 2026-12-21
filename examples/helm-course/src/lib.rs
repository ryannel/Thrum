//! Headless steering course with inertia, drag and a seeded lateral gust.

pub mod course;
pub mod rules;

use thrum::prelude::*;

/// Describe the helm-course game and its authoritative rules.
pub fn game() -> Game {
    Game::new("Helm Course")
        .add(rules_module!(crate::rules))
        .settings::<rules::Helm>()
        .resource(rules::CourseState::default())
        .scene(rules::course)
}

/// Stable rule-set identity string for the helm-course build.
pub fn rule_set_id() -> String {
    game()
        .__rules_digest()
        .unwrap_or("helm-course-rules")
        .to_owned()
}
