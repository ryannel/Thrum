//! People who find their own way, described through the game SDK.
//!
//! In the house one walker visits two hundred places while walls are raised across his way. In the
//! square two hundred people go from stall to stall, a player walks through them and stands in a
//! door. In the manor six guards walk rounds through nine rooms and fourteen doors. The town is what
//! a cost is measured on. A run is the same on every machine, whatever is
//! rewound, saved or replayed on the way.
#![expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]

pub mod judge;
mod manor;
pub mod rehearsal;
mod rules;

use thrum::prelude::*;

/// Describe the square, as it opens, and the same square seen by somebody who stands in it.
pub fn game() -> Game {
    square(200).scene(rules::street)
}

pub use rules::{Street, Walk};

/// Describe the house and its one visitor.
pub fn house() -> Game {
    Game::new("House")
        .add(rules_module!(crate::rules))
        .resource(rules::Tour::default())
        .scene(rules::house)
}

/// Describe the manor and its six guards.
pub fn manor() -> Game {
    Game::new("Manor")
        .add(rules_module!(crate::manor))
        .scene(manor::manor)
}

/// Describe the square with the requested number of people.
pub fn square(people: u32) -> Game {
    Game::new("Square")
        .add(rules_module!(crate::rules))
        .component::<rules::Hero>()
        .component::<rules::Crate>()
        .max_entities(people + 64)
        .resource(rules::People(people))
        .scene(rules::square)
}

/// Describe a scene for a number of people, with a rule before and one after the walkers' step to time
/// it: up to 200 are in the square and more in the town.
pub fn timed(
    people: u32,
    before: impl Fn() + Copy + Send + Sync + 'static,
    after: impl Fn() + Copy + Send + Sync + 'static,
) -> Game {
    Game::new("Timed")
        .component::<rules::Hero>()
        .component::<rules::Crate>()
        .max_entities(people + 64)
        .resource(rules::People(people))
        .scene(move |scene: &mut Scene| {
            if people <= 200 {
                rules::lay_square(scene);
            } else {
                rules::lay_town(scene);
            }
            scene.rules((rules::shop, before, walkers3d::step, after, physics3d::step));
        })
}

/// Describe a town of eighty houses on 200 by 200 m with the requested number of people.
pub fn town(people: u32) -> Game {
    Game::new("Town")
        .add(rules_module!(crate::rules))
        .component::<rules::Hero>()
        .component::<rules::Crate>()
        .max_entities(people + 64)
        .resource(rules::People(people))
        .scene(rules::town)
}
