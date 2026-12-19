//! A level's glyph callback that refuses or panics leaves the game able to
//! step again, and the refusal reports its own words.

use std::sync::atomic::{AtomicBool, Ordering};

use thrum::prelude::*;

#[derive(Content)]
struct Room(Tilemap);

#[derive(Component)]
struct Hero;

#[derive(Component)]
struct Coin;

/// Refuses while the level has no hero: `Single` matches nothing.
fn coin_beside_hero(_: Placed, _: Single<'_, Entity, With<Hero>>) -> impl Spawn + use<> {
    (Coin,)
}

static PANICKED: AtomicBool = AtomicBool::new(false);

/// Panics the first time it is called, then places a coin.
fn coin_after_a_panic(_: Placed) -> impl Spawn + use<> {
    assert!(
        PANICKED.swap(true, Ordering::SeqCst),
        "the coin's glyph callback panicked on purpose"
    );
    (Coin,)
}

fn level(kit: fn() -> Tileset) -> Result<thrum::TestGame> {
    Game::new("refused glyph")
        .component::<Hero>()
        .component::<Coin>()
        .scene(move |scene: &mut Scene| {
            scene.tiles(kit());
            scene.rules(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("room")).0);
            });
        })
        .test_setup()
        .with_content("room", Room(Tilemap::from_rows(["c"])))
        .start()
}

#[test]
fn refused_glyph_callback_reports_its_own_error_and_steps_again() -> Result {
    let mut game = level(|| Tileset::new("kit").spawns('c', coin_beside_hero))?;
    let before = game.digest();
    for attempt in 0..2 {
        let error = game
            .step()
            .expect_err("the callback's Single matches no hero");
        let text = error.to_string();
        assert_eq!(error.code(), "T0304", "attempt {attempt}: {text}");
        for part in ["coin_beside_hero", "Single matched 0 entities"] {
            assert!(
                text.contains(part),
                "attempt {attempt}: missing {part:?} in {text}"
            );
        }
        assert!(!text.contains("directory loans"), "{text}");
        assert_eq!(game.digest(), before);
    }
    Ok(())
}

#[test]
fn refused_glyph_callback_panic_reports_the_panic_and_steps_again() -> Result {
    PANICKED.store(false, Ordering::SeqCst);
    let mut game = level(|| Tileset::new("kit").spawns('c', coin_after_a_panic))?;
    let before = game.digest();
    let error = game.step().expect_err("the callback panics once");
    let text = error.to_string();
    for part in [
        "coin_after_a_panic",
        "glyph 'c'",
        "panicked: the coin's glyph callback panicked on purpose",
    ] {
        assert!(text.contains(part), "missing {part:?} in {text}");
    }
    assert_eq!(game.digest(), before);
    game.step()?;
    assert_eq!(game.count::<With<Coin>>(), 1);
    Ok(())
}
