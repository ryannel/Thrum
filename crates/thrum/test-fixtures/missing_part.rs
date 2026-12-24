//! Checks refusal and rollback when a rule asks for an undefined part.

extern crate thrum_engine as thrum;

use thrum::prelude::*;
prefabs! { const BAT: Prefab = "bat"; }
const EYE: Part = Part::new("eye");
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn inspect(bat: Single<'_, Entity>, mut entities: Entities<'_>) {
    entities.part(*bat, EYE);
    entities.despawn(*bat);
}
#[expect(
    clippy::print_stdout,
    reason = "the integration test reads the fixture output"
)]
fn main() -> Result {
    let mut game = Game::new("missing part")
        .max_entities(4)
        .prefab(BAT, ())
        .scene(|scene: &mut Scene| scene.rules(inspect))
        .test()?;
    let bat = game.spawn(BAT.at(2, 3))?;
    let digest = game.digest();
    let error = game.step().expect_err("the bat's prefab has no eye");
    assert_eq!(game.digest(), digest);
    assert!(game.alive(bat));
    assert_eq!(game.get::<Transform2d>(bat)?, Transform2d::at(2, 3));
    println!("{error}");
    Ok(())
}
