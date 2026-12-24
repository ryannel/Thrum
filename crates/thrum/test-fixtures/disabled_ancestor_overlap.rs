//! Checks query overlap on a prefab under a disabled ancestor.

extern crate thrum_engine as thrum;

use thrum::prelude::*;
#[derive(Component)]
struct Charge(u32);
prefabs! {
    const RELIC: Prefab = "relic";
    const PACK: Prefab = "pack";
    const KEEPER: Prefab = "keeper";
}
#[derive(Params)]
#[expect(
    dead_code,
    reason = "startup checks these parameter declarations before the rule can run"
)]
struct SharedCharge<'a> {
    writer: Query<'a, &'a mut Charge, Disabled>,
    reader: Query<'a, &'a Charge, Disabled>,
}
fn conflicting(_: SharedCharge<'_>) {}
#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn main() {
    let game = Game::new("authored disabling")
        .prefab(RELIC, (Charge(1),))
        .prefab(PACK, PrefabDef::new(()).child(RELIC.at_local(1, 0)))
        .prefab(
            KEEPER,
            PrefabDef::new(()).child(PACK.at_local(0, 0).disabled()),
        )
        .scene(|scene: &mut Scene| scene.rules(conflicting));
    println!(
        "{}",
        game.test()
            .err()
            .expect("inherited overlap must refuse at startup")
    );
}
