//! Checks that an edit under a retired parent rolls back its batch.

extern crate thrum_engine as thrum;

use thrum::prelude::*;
prefabs! { const RELIC: Prefab = "relic"; }
fn main() -> Result {
    let mut game = Game::new("retired parent")
        .prefab(RELIC, ())
        .scene(|_: &mut Scene| {})
        .test()?;
    let parent = game.spawn(())?;
    let before = game.digest();
    let error = game
        .run(move |mut entities: Entities<'_>| {
            assert!(entities.despawn(parent));
            entities.spawn(RELIC.at_local(1, 0).under(parent));
        })
        .expect_err("the retired parent cannot take a child");
    let message = error.to_string();
    assert_eq!(error.code(), "T0313");
    assert!(message.contains(&format!("entity {parent}")));
    assert!(message.contains("live or reserved entity"));
    assert_eq!(game.digest(), before);
    assert!(game.alive(parent));
    let child = game.spawn(RELIC.at_local(1, 0).under(parent))?;
    assert!(game.alive(child));
    game.despawn(parent)?;
    assert!(!game.alive(child));
    assert_eq!(
        game.run(move |mut all: Query<'_, Entity>| all.under(parent).count())?,
        0
    );
    Ok(())
}
