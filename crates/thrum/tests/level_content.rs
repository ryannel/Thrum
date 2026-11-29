use std::path::PathBuf;

use thrum::prelude::*;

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
fn an_id_in_an_untaken_branch_is_admitted_at_startup() {
    let source = format!(
        r#"
        use thrum::prelude::*;
        #[derive(Content)] struct DeclaredRecord {{ speed: Num }}
        ids! {{ const FOUNDRY: Id<DeclaredRecord> = "fondry"; }}
        fn use_only_later(tick: Tick, levels: Content<DeclaredRecord>) {{
            if tick.seconds() > seconds(100) {{
                assert!(levels.get(FOUNDRY).speed > 0);
            }}
        }}
        fn main() {{
            let without_source = Game::new("Untaken ID")
                .scene(|scene: &mut Scene| scene.rules(use_only_later))
                .test().err().expect("linked declaration without a source");
            assert_eq!(without_source.code(), "T0602");
            let error = Game::new("Untaken ID").content::<DeclaredRecord>({:?})
                .scene(|scene: &mut Scene| scene.rules(use_only_later))
                .test().err().expect("linked declaration without a matching record");
            assert_eq!(error.code(), "T0602");
            println!("{{error}}");
        }}
    "#,
        folder("missing-id").display().to_string()
    );
    let output = crate::prefabs::rustc(&source, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let message = String::from_utf8_lossy(&output.stdout);
    for word in [
        "FOUNDRY",
        "fondry",
        "nearest name is \"foundry\"",
        "Use the name",
    ] {
        assert!(message.contains(word), "{message}");
    }
}

#[test]
fn refuses_an_unresolved_prefab_and_raw_float_fields() {
    use crate::prefabs::rustc;
    let source = format!(
        r#"
        use thrum::prelude::*;
        prefabs! {{ const BAT: Prefab = "bat"; }}
        #[derive(Content)] struct SpawnRecord {{ enemy: Prefab }}
        fn main() {{
            let error = Game::new("Unresolved prefab").prefab(BAT, ())
                .content::<SpawnRecord>({:?}).scene(|_: &mut Scene| {{}}).test()
                .err().expect("refuse unresolved prefab");
            assert_eq!(error.code(), "T0603");
            println!("{{error}}");
        }}
    "#,
        folder("unresolved-prefab").display().to_string()
    );
    let run = rustc(&source, true);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let message = String::from_utf8_lossy(&run.stdout);
    for expected in [
        "rooftops.ron",
        "field enemy",
        "unknown prefab \"bt\"",
        "nearest name is \"bat\"",
        "Correct",
    ] {
        assert!(message.contains(expected), "{message}");
    }
    let raw = rustc(
        r"
        use thrum::prelude::*;
        #[derive(Content)] struct Record { speed: f32 }
        fn main() {}
    ",
        false,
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
