use thrum::prelude::*;

const STONE: Layer = Layer::new("stone");

#[derive(Content)]
struct Maps {
    first: Tilemap,
    second: Tilemap,
    rooms: Vec<Tilemap>,
}

fn first(maps: Content<'_, Maps>, mut level: LevelMut2d<'_>) {
    level.load(&maps.get(test_id("rooms")).first);
}

fn rotate(tick: Tick, maps: Content<'_, Maps>, mut level: LevelMut2d<'_>) {
    let maps = maps.get(test_id("rooms"));
    if tick.seconds() == seconds(1) {
        level.load(&maps.second);
    } else if tick.seconds() == seconds(2) {
        level.load(&maps.rooms[0]);
        level.add_tiles(&maps.rooms[1], vec2(10, 0));
    }
}

fn setup(sheet: &'static str) -> thrum::TestSetup {
    Game::new("Map identity")
        .tick_rate(1)
        .scene(move |scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', STONE));
            scene.on_enter(first);
            scene.rules(move |maps: Content<'_, Maps>, mut level: LevelMut2d<'_>| {
                level
                    .load(&maps.get(test_id("rooms")).first)
                    .drawn_with(sheet);
            });
        })
        .test_setup()
        .with_content(
            "rooms",
            Maps {
                first: Tilemap::from_rows(["#   "]),
                second: Tilemap::from_rows([" #  "]),
                rooms: vec![Tilemap::from_rows(["  # "]), Tilemap::from_rows(["   #"])],
            },
        )
}

fn wall(level: Level2d<'_>, from: i32) -> (Option<Num>, Num) {
    let start = vec2(from, 0.5);
    let end = start + vec2(7, 0);
    (
        level
            .ray(start, end)
            .on(STONE)
            .first_hit()
            .map(|hit| hit.mover_position.x),
        level
            .move_shape(start, &Collider2d::circle(0.25), end - start)
            .on(STONE)
            .position
            .x,
    )
}

#[test]
fn fields_and_list_entries_have_distinct_wall_positions() -> Result {
    let mut game = Game::new("Map identity replay")
        .tick_rate(1)
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', STONE));
            scene.on_enter(first);
            scene.rules(rotate);
        })
        .test_setup()
        .with_content(
            "rooms",
            Maps {
                first: Tilemap::from_rows(["#   "]),
                second: Tilemap::from_rows([" #  "]),
                rooms: vec![Tilemap::from_rows(["  # "]), Tilemap::from_rows(["   #"])],
            },
        )
        .start()?;
    assert_eq!(wall(game.level2d(), -2), (Some(num(0.0)), num(-0.25)));
    game.step()?;
    let second = game.digest();
    assert_eq!(wall(game.level2d(), -2), (Some(num(1.0)), num(0.75)));
    game.step()?;
    let list = game.digest();
    assert_eq!(wall(game.level2d(), -2), (Some(num(2.0)), num(1.75)));
    assert_eq!(wall(game.level2d(), 8), (Some(num(13.0)), num(12.75)));
    assert_eq!(game.level_builds(), 3);
    game.rewind(1)?;
    assert_eq!(game.digest(), second);
    assert_eq!(wall(game.level2d(), -2), (Some(num(1.0)), num(0.75)));
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), list);
    assert_eq!(wall(game.level2d(), 8), (Some(num(13.0)), num(12.75)));
    assert_eq!(game.level_builds(), 3);
    Ok(())
}

#[test]
fn the_drawing_sheet_changes_the_digest_and_shares_collision() -> Result {
    let mut digests = Vec::new();
    for sheet in ["oak", "slate"] {
        let mut game = setup(sheet).start()?;
        let original = game.digest();
        let before = wall(game.level2d(), -2);
        assert_eq!(game.level_builds(), 1);
        game.step()?;
        assert_eq!(wall(game.level2d(), -2), before);
        assert_eq!(game.level_builds(), 1);
        digests.push(game.digest());
        game.rewind(1)?;
        assert_eq!(game.digest(), original);
        assert_eq!(wall(game.level2d(), -2), before);
        assert_eq!(game.level_builds(), 1);
    }
    assert_ne!(digests[0], digests[1], "only the named sheet differs");
    Ok(())
}
