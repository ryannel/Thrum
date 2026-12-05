#![expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]

use super::rules;
use thrum::{TestGame, prelude::*};

const GROUND: Layer = Layer::new("ground");

prefabs! {
    const COIN: Prefab = "coin";
    const MOTH: Prefab = "moth";
}

#[derive(Content)]
struct Maps {
    map: Tilemap,
}
#[derive(Scene, Default)]
struct Level;
#[derive(Component)]
struct Coin;
#[derive(Component)]
struct Moth;

#[derive(Save)]
struct Old;
#[derive(Save)]
#[save(version = 2, from = Old)]
struct Progress {
    coins: Kept<Transform2d>,
}

impl From<Old> for Progress {
    fn from(_: Old) -> Self {
        Self {
            coins: Kept::none(),
        }
    }
}

fn capture(keep: Keep<'_>) -> Progress {
    Progress {
        coins: keep.all(COIN),
    }
}

fn load(maps: Content<'_, Maps>, mut level: LevelMut2d<'_>) {
    level.load(&maps.get(test_id("room")).map);
}

fn respawn(restored: Restored<'_, Progress>, mut entities: Entities<'_>) {
    if let Some(value) = restored.get() {
        entities.respawn(value);
    }
}

fn together(
    maps: Content<'_, Maps>,
    level: LevelMut2d<'_>,
    restored: Restored<'_, Progress>,
    entities: Entities<'_>,
) {
    load(maps, level);
    respawn(restored, entities);
}

fn left_to_load(
    maps: Content<'_, Maps>,
    level: LevelMut2d<'_>,
    restored: Restored<'_, Progress>,
    entities: Entities<'_>,
) {
    respawn(restored, entities);
    load(maps, level);
}

pub(super) fn register(game: Game) -> Game {
    game.prefab(COIN, (Coin,)).prefab(MOTH, (Moth,))
}

fn setup(one_rule: bool, late: bool) -> thrum::TestSetup {
    Game::new("Keep the authored level")
        .prefab(COIN, (Coin,))
        .prefab(MOTH, (Moth,))
        .prefab(rules::CRATE, (Transform2d::ORIGIN,))
        .save(capture)
        .scene(move |scene: &mut Scene<Level>| {
            scene.accepts::<Level>();
            scene.tiles(
                Tileset::new("stone")
                    .solid('#', GROUND)
                    .spawns('o', COIN)
                    .spawns('m', MOTH),
            );
            if late {
                scene.on_enter(left_to_load);
            } else if one_rule {
                scene.on_enter(together);
            } else {
                scene.on_enter((load, respawn));
            }
        })
        .test_setup()
        .with_content(
            "rooftops",
            rules::LevelRecord {
                tiles: Tilemap::from_rows([" "]),
                amount: 0,
            },
        )
        .with_content(
            "room",
            Maps {
                map: Tilemap::from_rows(["oom", "###"]),
            },
        )
}

fn remove_coin(game: &mut TestGame) -> Result {
    let coin = game
        .find::<With<Coin>>()
        .into_iter()
        .next()
        .expect("map yielded coins");
    game.despawn(coin).map(drop)
}

pub(super) fn prove() -> Result {
    for one_rule in [true, false] {
        let mut game = setup(one_rule, false).start()?;
        remove_coin(&mut game)?;
        let survivor = game.get::<Transform2d>(game.single::<With<Coin>>()?)?;
        let kept = game.save::<Progress>()?;
        game.restore(Level, kept)?;
        assert_eq!(game.count::<With<Coin>>(), 1);
        assert_eq!(game.count::<With<Moth>>(), 1);
        assert_eq!(
            game.get::<Transform2d>(game.single::<With<Coin>>()?)?,
            survivor
        );
        let move_down = game
            .level2d()
            .move_shape(survivor.position, &Collider2d::circle(0.25), vec2(0, -3))
            .on(GROUND);
        assert!(move_down.blocked(), "the map floor survived");
        remove_coin(&mut game)?;
        let all_collected = game.save::<Progress>()?;
        game.restore(Level, all_collected)?;
        assert_eq!(game.count::<With<Coin>>(), 0);
        assert_eq!(game.count::<With<Moth>>(), 1);
        game.restore(Level, Progress::from(Old))?;
        assert_eq!(game.count::<With<Coin>>(), 2);

        let mut late = setup(one_rule, true).start()?;
        let kept = Progress {
            coins: Kept::none(),
        };
        late.restore(Level, kept)?;
        assert_eq!(late.count::<With<Coin>>(), 2);
    }
    Ok(())
}
