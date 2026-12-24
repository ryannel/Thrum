//! Checks a linked prefab missing beside a definition, as a base, or as a part.

extern crate thrum_engine as thrum;

use thrum::prelude::*;

prefabs! {
    const BAT: Prefab = "bat";
    const LOST: Prefab = "lost";
}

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
    let game = Game::new("missing prefab").tick_rate(1);
    let game = match std::env::args().nth(1).as_deref() {
        Some("sibling") => game.prefab(BAT, ()).scene(late_spawn),
        Some("base") => game.prefab(BAT, LOST.variant()).scene(|_: &mut Scene| {}),
        Some("part") => game
            .prefab(
                BAT,
                PrefabDef::new(()).part(Part::new("eye"), LOST.at_local(1, 2)),
            )
            .scene(|_: &mut Scene| {}),
        other => panic!("unknown fixture case {other:?}"),
    };
    let error = game.test().err().expect("must refuse at startup");
    println!("{error}");
}
