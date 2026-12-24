//! Checks a conflicting query against authored prefab components.

extern crate thrum_engine as thrum;

use thrum::prelude::*;
#[derive(Component)]
struct Health(u32);
#[derive(Component)]
struct Left;
#[derive(Component)]
struct Right;
prefabs! { const BAT: Prefab = "bat"; }
#[derive(Params)]
#[expect(
    dead_code,
    reason = "startup checks these parameter declarations before the rule can run"
)]
struct Fetch<'a> {
    left: Query<'a, Option<&'a mut Health>, With<Left>>,
    right: Query<'a, &'a Health, With<Right>>,
}
fn conflicting(_: Fetch<'_>) {}
#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn main() {
    let game = Game::new("query overlap")
        .prefab(BAT, (Left, Right, Health(3)))
        .scene(|scene: &mut Scene| scene.rules(conflicting));
    println!(
        "{}",
        game.test().err().expect("overlap must refuse at startup")
    );
}
