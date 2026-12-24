use thrum::{Hit, prelude::*};

const WALLS: Layer = Layer::new("walls");
const START: Mark = Mark::new("start");
const MISSING: Mark = Mark::new("missing");

#[derive(Content)]
struct Room {
    tiles: Tilemap,
}

#[derive(Component)]
struct PlacedToken;

#[derive(Resource, Default)]
struct Gate(Option<LevelPiece>);

#[derive(Resource, Default)]
struct Edit(u32);

#[derive(Resource)]
struct Destination(Mark);

#[test]
fn a_resource_keeps_the_level_mark_through_rewind() -> Result {
    let mut game = Game::new("Destinations")
        .resource(Destination(START))
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").marks('@', START).marks('o', MISSING));
            scene.on_enter(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("marks")).tiles);
            });
            scene.rules(|mut mark: ResMut<'_, Destination>| mark.0 = MISSING);
        })
        .test_setup()
        .with_content(
            "marks",
            Room {
                tiles: Tilemap::from_rows(["@o"]),
            },
        )
        .start()?;
    let read = |level: Level2d<'_>, destination: Res<'_, Destination>| level.mark(destination.0);
    assert_eq!(game.run(read)?, vec2(0.5, 0.5));
    game.step()?;
    assert_eq!(game.run(read)?, vec2(1.5, 0.5));
    game.rewind(1)?;
    assert_eq!(game.resource::<Destination>()?.0, START);
    assert_eq!(game.run(read)?, vec2(0.5, 0.5));
    Ok(())
}

fn plus_map(room: Content<'_, Room>, mut level: LevelMut2d<'_>, mut gate: ResMut<'_, Gate>) {
    let map = &room.get(test_id("hall")).tiles;
    level.load(map);
    level.add_tiles(map, vec2(10, 0));
    gate.0 = Some(level.add_rect(Rect::new(vec2(20, 0), vec2(21, 1)), WALLS));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn remove(mut level: LevelMut2d<'_>, gate: Res<'_, Gate>, edit: Res<'_, Edit>) {
    if edit.0 == 1 {
        let piece = gate.0.expect("placed gate");
        assert!(level.remove(piece));
        assert!(!level.remove(piece));
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn refuse(room: Content<'_, Room>, edit: Res<'_, Edit>, mut level: LevelMut2d<'_>) {
    if (2..=3).contains(&edit.0) {
        level.add_tiles(&room.get(test_id("hall")).tiles, vec2(30, 0));
    }
    if edit.0 == 2 || edit.0 == 4 {
        level.add_rect(Rect::new(vec2(40, 0), vec2(42, 1)), WALLS);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn check_marks(level: Level2d<'_>, edit: Res<'_, Edit>) {
    match edit.0 {
        3 => {
            level.mark(MISSING);
        }
        4 => {
            level.mark(START);
        }
        _ => {}
    }
}

fn look(game: &mut thrum::TestGame, offset: i32) -> Result<(Option<Hit>, Vec2)> {
    game.run(move |level: Level2d<'_>| {
        let from = vec2(offset - 2, 0.5);
        let to = vec2(offset + 2, 0.5);
        let ray = level.ray(from, to).on(WALLS).first_hit();
        let moved = level
            .move_shape(from, &Collider2d::circle(0.25), to - from)
            .on(WALLS);
        (ray, moved.position)
    })
}

#[test]
fn edits_land_atomically_and_are_restored_by_rewind() -> Result {
    let mut game = Game::new("Level recipe")
        .resource(Gate::default())
        .resource(Edit::default())
        .component::<PlacedToken>()
        .scene(|scene: &mut Scene| {
            scene.level_shapes(3);
            scene.tiles(
                Tileset::new("stone")
                    .solid('#', WALLS)
                    .marks('@', START)
                    .spawns('o', |placed: Placed| {
                        (PlacedToken, Transform2d::at(placed.at.x, placed.at.y))
                    }),
            );
            scene.on_enter(plus_map);
            scene.rules((remove, refuse, check_marks));
        })
        .test_setup()
        .with_content(
            "hall",
            Room {
                tiles: Tilemap::from_rows(["#@o"]),
            },
        )
        .start()?;
    assert_eq!(game.level2d().piece_count(), 3);
    assert_eq!(
        game.level2d().marks(START).collect::<Vec<_>>(),
        [vec2(1.5, 0.5), vec2(11.5, 0.5)]
    );
    for wall in [0, 10, 20] {
        let (hit, moved) = look(&mut game, wall)?;
        assert_eq!(hit.unwrap().mover_position, vec2(wall, 0.5));
        assert_eq!(moved, vec2(Num::from(wall) - 0.25, 0.5));
    }
    assert_eq!(game.count::<With<PlacedToken>>(), 2);
    game.set_resource(Edit(1))?;
    game.step()?;
    let removed = game.digest();
    assert_eq!(game.level2d().piece_count(), 2);
    assert_eq!(look(&mut game, 20)?, (None, vec2(22, 0.5)));
    game.rewind(1)?;
    assert_eq!(game.level2d().piece_count(), 3);
    assert!(look(&mut game, 20)?.0.is_some());
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), removed);
    assert_eq!(game.level2d().piece_count(), 2);

    for (action, code, occurrences) in [
        (2, "T0607", None),
        (3, "T0608", Some("0 occurrences")),
        (4, "T0608", Some("2 occurrences")),
    ] {
        game.set_resource(Edit(action))?;
        let digest = game.digest();
        let wall = look(&mut game, 10)?;
        let placed = game.find::<With<PlacedToken>>();
        let error = game.step().expect_err("the tick must be refused");
        assert_eq!(error.code(), code);
        if let Some(occurrences) = occurrences {
            assert!(error.to_string().contains(occurrences), "{error}");
        }
        assert_eq!(game.digest(), digest);
        assert_eq!(game.level2d().piece_count(), 2);
        assert_eq!(game.find::<With<PlacedToken>>(), placed);
        assert_eq!(look(&mut game, 10)?, wall);
        assert_eq!(look(&mut game, 20)?, (None, vec2(22, 0.5)));
        assert_eq!(look(&mut game, 30)?, (None, vec2(32, 0.5)));
    }
    Ok(())
}
