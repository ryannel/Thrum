use std::{env, path::PathBuf, process::Command};

use thrum::prelude::*;

mod startup;

fn folder(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/levels")
        .join(name)
}

#[derive(Content)]
#[content(validate = count_marks)]
struct LevelRecord {
    speed: Num,
    next: Option<Id<LevelRecord>>,
    tiles: Tilemap,
}

fn count_marks(record: &LevelRecord) -> Result {
    if record.tiles.cells_with('@').count() == 2 {
        Ok(())
    } else {
        Err(Error::invalid("tiles", "expected exactly two start glyphs"))
    }
}

fn scene(scene: &mut Scene) {
    scene.tiles(
        Tileset::new("stone")
            .marks('@', Mark::new("start"))
            .solid('#', Layer::new("walls")),
    );
}

fn description() -> Game {
    Game::new("Typed levels").scene(scene)
}

fn diagnostic(result: Result<thrum::TestGame>, code: &str, parts: &[&str]) {
    let error = result.err().expect("startup refused invalid content");
    assert_eq!(error.code(), code);
    let text = error.to_string();
    for part in parts {
        assert!(text.contains(part), "{part:?} missing from {text}");
    }
}

#[derive(Content)]
struct Enemy {
    speed: Num,
}

#[test]
fn out_of_order_fixtures_bind_by_name_and_refuse_a_duplicate_at_its_source() -> Result {
    let setup = || {
        description()
            .test_setup()
            .with_content("wing-2", Enemy { speed: num(3.0) })
            .with_content("wing", Enemy { speed: num(1.0) })
            .with_content("wing-1", Enemy { speed: num(2.0) })
    };
    let mut game = setup().start()?;
    game.run(|enemies: Content<'_, Enemy>| {
        assert_eq!(enemies.iter().len(), 3);
        for ((id, enemy), name) in enemies.iter().zip(["wing", "wing-1", "wing-2"]) {
            assert_eq!(enemies.find(name), Some(id));
            assert_eq!(enemies.get(id).speed, enemy.speed);
        }
    })?;
    diagnostic(
        setup()
            .with_content("wing-1", Enemy { speed: num(4.0) })
            .start(),
        "T0600",
        &["fixture wing-1", "duplicate record name"],
    );
    Ok(())
}

#[derive(Content)]
#[content(validate = has_enemy)]
struct EnemyLevel {
    enemy: String,
}
fn has_enemy(level: &EnemyLevel, enemies: Content<'_, Enemy>) -> Result {
    if let Some(enemy) = enemies.find(&level.enemy) {
        assert!(enemies.get(enemy).speed > 0);
        Ok(())
    } else {
        Err(Error::invalid(
            "enemy",
            format!("no enemy named {}", level.enemy),
        ))
    }
}

#[test]
fn validates_types_glyphs_records_and_cross_record_references() -> Result {
    let game = description()
        .content::<LevelRecord>(folder("valid"))
        .test()?;
    let record = game.content(test_id::<LevelRecord>("rooftops"))?;
    assert_eq!(record.speed, num(9.125));
    assert_eq!(record.tiles.size(), (3, 1));
    assert_eq!(game.content(record.next.unwrap())?.speed, 4);

    diagnostic(
        description()
            .content::<LevelRecord>(folder("bad-field"))
            .test(),
        "T0601",
        &["rooftops.ron", "field speed", "float", "Correct"],
    );
    diagnostic(
        description()
            .content::<LevelRecord>(folder("unknown-glyph"))
            .test(),
        "T0604",
        &["rooftops.ron", "field tiles", "glyph '?'", "Declare"],
    );
    diagnostic(
        description()
            .content::<LevelRecord>(folder("bad-count"))
            .test(),
        "T0605",
        &["rooftops.ron", "field tiles", "two start glyphs", "Correct"],
    );

    diagnostic(
        description()
            .content::<EnemyLevel>(folder("missing-enemy"))
            .test(),
        "T0605",
        &[
            "rooftops.ron",
            "field enemy",
            "no enemy named bat",
            "Correct",
        ],
    );
    Ok(())
}

#[test]
fn startup_refuses_unresolved_prefabs_and_ids_in_rules_and_prefab_defaults() -> Result {
    const CHILD: &str = "THRUM_TEST_LEVEL_CONTENT_STARTUP";
    if env::var_os(CHILD).is_some_and(|value| value == "1") {
        return startup::check();
    }
    // The declarations apply to every game in a process. Reuse the Cargo-built
    // executable in a fresh process so the other SDK tests never see them.
    let test = concat!(
        module_path!(),
        "::startup_refuses_unresolved_prefabs_and_ids_in_rules_and_prefab_defaults"
    );
    let (_, test) = test.split_once("::").expect("integration test module");
    let output = Command::new(env::current_exe().expect("locate the integration test"))
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .expect("run the isolated content startup cases");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{stderr}"
    );
    Ok(())
}

#[test]
fn refuses_raw_float_fields() {
    let raw = crate::support::check_game(
        r"
        use thrum::prelude::*;
        #[derive(Content)] struct Record { speed: f32 }
        fn main() {}
    ",
    );
    assert!(!raw.status.success());
    let diagnostic = String::from_utf8_lossy(&raw.stderr);
    assert!(
        diagnostic.contains("T0601") && diagnostic.contains("Use Num"),
        "{diagnostic}"
    );
}

#[test]
fn a_fixture_reaches_a_manual_rule_through_the_same_catalog() -> Result {
    let mut game = description()
        .test_setup()
        .with_content(
            "yard",
            LevelRecord {
                speed: num(7.25),
                next: None,
                tiles: Tilemap::from_rows(["@@"]),
            },
        )
        .start()?;
    let id = test_id::<LevelRecord>("yard");
    let speed = game.content(id)?.speed;
    assert_eq!(
        game.run(move |levels: Content<'_, LevelRecord>| {
            assert_eq!(levels.find("yard"), Some(id));
            levels.get(id).speed + speed
        })?,
        num(14.5)
    );
    Ok(())
}

#[test]
fn an_unknown_field_names_its_nearest_declared_field() {
    diagnostic(
        description().content::<Enemy>(folder("field-typo")).test(),
        "T0601",
        &[
            "bat.ron",
            "field speeed",
            "nearest name is \"speed\"",
            "Correct",
        ],
    );
}

#[derive(Content)]
struct Facing {
    facing: Side,
}

#[derive(Content)]
enum Route {
    Return,
    Continue,
}

#[derive(Content)]
struct Routes {
    next: Vec<Route>,
}

#[test]
fn an_unknown_variant_names_its_nearest_declared_variant() {
    diagnostic(
        description()
            .content::<Facing>(folder("variant-typo"))
            .test(),
        "T0601",
        &[
            "hall.ron",
            "field facing",
            "unknown variant \"Rihgt\"",
            "nearest name is \"Right\"",
            "Correct",
        ],
    );
    diagnostic(
        description()
            .content::<Routes>(folder("nested-variant-typo"))
            .test(),
        "T0601",
        &[
            "hall.ron",
            "field next[1]",
            "unknown variant \"Retun\"",
            "nearest name is \"Return\"",
            "Correct",
        ],
    );
}

#[derive(Content)]
struct Checkpoint {
    destination: Mark,
    layer: Layer,
    socket: Part,
    label: Text<10>,
    when: TickNumber,
    facing: Rot3,
    map: Tilemap,
}

#[test]
fn authored_world_values_reach_rules_and_level_queries() -> Result {
    let mut game = Game::new("Authored checkpoint")
        .tick_rate(60)
        .content::<Checkpoint>(folder("checkpoint"))
        .scene(|scene: &mut Scene| {
            scene.tiles(
                Tileset::new("stone")
                    .marks('@', Mark::new("start"))
                    .solid('#', Layer::new("walls")),
            );
            scene.on_enter(
                |checkpoints: Content<'_, Checkpoint>, mut level: LevelMut2d<'_>| {
                    level.load(&checkpoints.get(test_id("rooftops")).map);
                },
            );
        })
        .test()?;
    let checkpoint = game.content(test_id::<Checkpoint>("rooftops"))?;
    let level = game.level2d();
    assert_eq!(level.mark(checkpoint.destination), vec2(0.5, 0.5));
    let hit = level
        .ray(vec2(0, 0.5), vec2(2, 0.5))
        .on(checkpoint.layer)
        .first_hit()
        .unwrap();
    assert_eq!(hit.layer, Layer::new("walls"));
    assert_eq!(hit.point, vec2(1, 0.5));
    assert_eq!(checkpoint.socket, Part::new("wing"));
    assert_eq!(checkpoint.label.as_str(), "Rooftop ");
    game.run(|checkpoints: Content<'_, Checkpoint>, tick: Tick| {
        let checkpoint = checkpoints.get(test_id("rooftops"));
        assert_eq!(checkpoint.when, tick.after(seconds(2)));
        assert_eq!(checkpoint.facing, Rot3::about_y(Angle::degrees(90)));
    })
}

#[derive(Resource)]
struct StartingEnemy(Option<[Id<Enemy>; 1]>);

#[test]
fn only_fixture_ids_referenced_by_starting_data_have_to_resolve() -> Result {
    let missing = test_id::<Enemy>("bt");
    let start = |id| {
        Game::new("Fixture IDs")
            .resource(StartingEnemy(Some([id])))
            .scene(|scene: &mut Scene| {
                scene.on_enter(|id: Res<'_, StartingEnemy>, enemies: Content<'_, Enemy>| {
                    assert_eq!(enemies.get(id.0.unwrap()[0]).speed, 4);
                });
            })
            .test_setup()
            .with_content("bat", Enemy { speed: num(4.0) })
            .start()
    };
    diagnostic(
        start(missing),
        "T0602",
        &[
            "StartingEnemy",
            "unknown record \"bt\"",
            "nearest name is \"bat\"",
        ],
    );
    let game = start(test_id("bat"))?;
    assert_eq!(
        game.content(game.resource::<StartingEnemy>()?.0.unwrap()[0])?
            .speed,
        4
    );
    Ok(())
}

#[derive(Content)]
#[content(validate = check_spawn)]
struct SpawnCount {
    enemy: Id<Enemy>,
    count: u32,
}

fn check_spawn(spawn: &SpawnCount, enemies: Content<'_, Enemy>) -> Result {
    assert_eq!(enemies.get(spawn.enemy).speed, 4);
    if spawn.count > 0 {
        Ok(())
    } else {
        Err(Error::invalid("count", "must be positive"))
    }
}

#[derive(Content)]
struct Encounters {
    waves: [(Option<SpawnCount>, Side); 2],
    offset: (i32, i32),
    slots: [u32; 2],
}

#[test]
fn arrays_tuples_and_sides_load_and_nested_validators_run_after_reference_binding() -> Result {
    let start = |fixture| {
        description()
            .content::<Encounters>(folder(fixture))
            .test_setup()
            .with_content("bat", Enemy { speed: num(4.0) })
            .start()
    };
    let valid = start("nested-valid")?;
    let value = valid.content(test_id::<Encounters>("room"))?;
    assert_eq!(value.offset, (-2, 9));
    assert_eq!(value.slots, [1, 8]);
    assert_eq!(value.waves[0].1, Side::Right);
    assert_eq!(value.waves[1].1, Side::Left);
    assert_eq!(value.waves[1].0.as_ref().unwrap().count, 3);
    diagnostic(
        start("nested-invalid"),
        "T0605",
        &["room.ron", "field waves[1][0].count", "must be positive"],
    );
    diagnostic(
        start("nested-bad-id"),
        "T0602",
        &[
            "room.ron",
            "field waves[1][0].enemy",
            "nearest name is \"bat\"",
        ],
    );
    Ok(())
}
