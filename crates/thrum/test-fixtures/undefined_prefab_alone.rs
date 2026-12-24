//! Checks a linked prefab declared with no prefab definitions in the game.

extern crate thrum_engine as thrum;

use thrum::prelude::*;

prefabs! { const LOST: Prefab = "lost"; }

fn late_spawn(scene: &mut Scene) {
    scene.rules(|tick: Tick, mut entities: Entities<'_>| {
        if tick.seconds() == seconds(100) {
            entities.spawn(LOST.at(0, 0));
        }
    });
}

#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn main() {
    let error = Game::new("missing prefab")
        .tick_rate(1)
        .scene(late_spawn)
        .test()
        .err()
        .expect("must refuse at startup");
    println!("{error}");
}
