//! Checks a conflicting query against a tuple part's components.

extern crate thrum_engine as thrum;

use thrum::prelude::*;
#[derive(Component)]
struct Charge(u32);
prefabs! { const PACK: Prefab = "field pack"; }
#[derive(Params)]
#[expect(
    dead_code,
    reason = "startup checks these parameter declarations before the rule can run"
)]
struct Access<'a> {
    writer: Query<'a, &'a mut Charge>,
    reader: Query<'a, &'a Charge>,
}
fn conflicting(_: Access<'_>) {}
#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn main() {
    let game = Game::new("tuple part overlap")
        .prefab(
            PACK,
            PrefabDef::new(()).part(Part::new("battery"), (Charge(1),)),
        )
        .scene(|scene: &mut Scene| scene.rules(conflicting));
    println!(
        "{}",
        game.test().err().expect("overlap must refuse at startup")
    );
}
