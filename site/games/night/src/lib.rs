//! The Long Corridor: five rooms, a corridor, three keys, and something that walks there at night.

mod art;
pub mod rules;
mod view;

use thrum::prelude::*;

pub fn game() -> Game {
    Game::new("The Long Corridor")
        .add(rules_module!(crate::rules))
        .theme(
            Theme::new()
                .ink(Color::hex(0xe9dfca))
                .accent(Color::hex(0xd9a441))
                .panel(Color::rgba(0.004, 0.003, 0.003, 0.55))
                .border(0.0, Color::BLACK)
                .corner(2.0),
        )
        .look(Look::standard().exposure(-0.3).bloom(1.4).contact(thrum::Contact::Traced))
        .local_options::<view::Captions>()
        .max_entities(1_000)
        .scene((rules::title, view::title))
        .scene((rules::night, view::night))
        .scene((rules::morning, view::morning))
        .add(rules::prefabs)
}
