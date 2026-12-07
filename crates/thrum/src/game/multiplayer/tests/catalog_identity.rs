use crate::prelude::*;

use super::{baseline::assert_rule_set_refused, fixture_game};

#[derive(Resource, Default)]
struct Seen(u32);

#[derive(Content)]
struct EnemyData {
    health: u32,
}

const RECORDS: &str = r#"{"assets/content/normal/bat.ron":"(health: 10)","assets/content/hard/bat.ron":"(health: 25)"}"#;
const EDITED: &str = r#"{"assets/content/normal/bat.ron":"(health: 25)","assets/content/hard/bat.ron":"(health: 25)"}"#;

fn catalog_game(folder: &str, records: &'static str) -> Game {
    fn read(data: Content<'_, EnemyData>, mut seen: ResMut<'_, Seen>) {
        seen.0 = data.get(data.find("bat").unwrap()).health;
    }

    Game::new("Match catalog")
        .add(crate::RulesModule::declared(
            module_path!(),
            "crate::game::multiplayer::tests::catalog_identity",
            None,
            None,
            (None, Some(records), "thrum-engine", None),
        ))
        .multiplayer(Multiplayer::players(1..=2))
        .max_entities(8)
        .content::<EnemyData>(folder)
        .resource(Seen::default())
        .scene(|scene: &mut Scene| scene.rules(read))
}

#[test]
fn hello_compares_registered_catalogs_and_loaded_record_bytes() {
    let standard = || catalog_game("normal", RECORDS);
    assert_rule_set_refused(standard(), catalog_game("hard", RECORDS));
    assert_rule_set_refused(standard(), catalog_game("normal", EDITED));

    let mut table = TestMatch::new(standard).unwrap();
    let guest = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.5)).unwrap();
    for _ in 0..3 {
        table.step_for(seconds(1.0 / 60.0)).unwrap();
        assert_eq!(table.host().resource::<Seen>().unwrap().0, 10);
        assert_eq!(table.peer(guest).resource::<Seen>().unwrap().0, 10);
        assert!(table.digests_agree());
    }
    println!("Hello refused different content selections and selected record bytes before play");
    println!(
        "Independently loaded matching catalogs both read health 10 with matching confirmed digests"
    );
}

#[test]
fn a_shared_fixture_does_not_replace_each_ends_file_catalog() {
    use std::{fs, path::PathBuf, sync::OnceLock};

    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    fn game() -> Game {
        use super::fixture_game;
        fixture_game(
            Game::new("File and fixture")
                .max_entities(8)
                .multiplayer(Multiplayer::players(1..=2))
                .content::<EnemyData>(FOLDER.get().unwrap())
                .scene(|_: &mut Scene| {}),
        )
    }

    let scratch = thrum_test_support::Scratch::new("wp5-file-catalog");
    FOLDER.set(scratch.path().to_path_buf()).unwrap();
    let record = scratch.join("bat.ron");
    fs::write(&record, "(health: 10)").unwrap();
    let mut table = TestMatch::setup(game)
        .with_content("moth", EnemyData { health: 3 })
        .start_match()
        .unwrap();
    table.step_for(seconds(0.25)).unwrap();
    let bat = test_id::<EnemyData>("bat");
    let moth = test_id::<EnemyData>("moth");
    fs::write(&record, "(health: 25)").unwrap();
    assert_eq!(game().test().unwrap().content(bat).unwrap().health, 25);
    assert_eq!(table.join(Link::default()).unwrap_err().code(), "T0802");
    assert_eq!(table.host().players().count(), 1);
    assert_eq!(table.host().content(bat).unwrap().health, 10);
    assert_eq!(table.host().content(moth).unwrap().health, 3);

    fs::write(&record, "(health: 10)").unwrap();
    let peer = table.join(Link::default()).unwrap();
    let before = table.peer(peer).committed_tick();
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.peer(peer).committed_tick() > before + 10);
    assert_eq!(table.host().players().count(), 2);
    assert_eq!(table.peer(peer).players().count(), 2);
    let read = |game: &crate::TestGame| {
        (
            game.content(bat).unwrap().health,
            game.content(moth).unwrap().health,
        )
    };
    assert_eq!(read(table.host()), (10, 3));
    assert_eq!(read(table.peer(peer)), (10, 3));
    assert!(table.digests_agree());
    println!(
        "Hello refused changed file-backed health despite the shared fixture. Matching file and fixture peers read 10 and 3 and advanced from tick {before} to {}.",
        table.peer(peer).committed_tick()
    );
}

#[test]
fn hello_compares_resolved_prefab_defaults_and_children() {
    use std::process::Command;

    // Prefab declarations are linked for the whole process. Isolate this
    // game's declarations from the other SDK rehearsals in the same binary.
    const CHILD: &str = "THRUM_TEST_MATCH_PREFAB_IDENTITY";
    if std::env::var_os(CHILD).is_some() {
        check_prefab_recipes();
    } else {
        let (_, module) = module_path!().split_once("::").unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("{module}::hello_compares_resolved_prefab_defaults_and_children"),
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let witness = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && witness.contains("1 passed; 0 failed"),
            "{witness}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        print!("{witness}");
    }
}

fn check_prefab_recipes() {
    use crate::__derive::Declaration;
    use std::sync::atomic::{AtomicU8, Ordering};

    #[derive(Component)]
    struct Health(u32);
    static BASE: Declaration =
        Declaration::new("match enemy", module_path!(), "BASE", <()>::SCHEMA_ID);
    static ELITE: Declaration =
        Declaration::new("match elite", module_path!(), "ELITE", <()>::SCHEMA_ID);
    const ENEMY: Prefab = Prefab::__declared(&BASE);
    const VARIANT: Prefab = Prefab::__declared(&ELITE);
    static RECIPE: AtomicU8 = AtomicU8::new(0);

    fn spawn(mut age: ResMut<'_, Seen>, mut entities: Entities<'_>) {
        age.0 += 1;
        if age.0 == 40 {
            entities.spawn(VARIANT.at(2, 3));
        }
    }

    fn configured() -> Game {
        let recipe = RECIPE.load(Ordering::Relaxed);
        let initial = if recipe == 1 { 25 } else { 10 };
        let part = if recipe == 3 { "claw" } else { "wing" };
        let child = if recipe == 2 { 9 } else { 4 };
        fixture_game(
            Game::new("Match prefab")
                .max_entities(8)
                .multiplayer(Multiplayer::players(1..=2))
                .resource(Seen::default())
                .prefab(ENEMY, (Health(initial),))
                .prefab(
                    VARIANT,
                    ENEMY
                        .variant()
                        .tweak(|health: &mut Health| health.0 += 2)
                        .part(Part::new(part), (Health(child),)),
                )
                .scene(|scene: &mut Scene| scene.rules(spawn)),
        )
    }

    fn health(game: &crate::TestGame) -> Vec<u32> {
        let mut health: Vec<_> = game
            .find::<With<Health>>()
            .into_iter()
            .map(|entity| game.get::<Health>(entity).unwrap().0)
            .collect();
        health.sort_unstable();
        health
    }

    BASE.__register();
    ELITE.__register();
    for different in [1, 2, 3] {
        RECIPE.store(0, Ordering::Relaxed);
        let host = configured();
        RECIPE.store(different, Ordering::Relaxed);
        assert_rule_set_refused(host, configured());
    }
    RECIPE.store(0, Ordering::Relaxed);
    let mut table = TestMatch::new(configured).unwrap();
    let guest = table.join(Link::default()).unwrap();
    table.step_for(seconds(1)).unwrap();
    assert_eq!(health(table.host()), [4, 12]);
    assert_eq!(health(table.peer(guest)), [4, 12]);
    assert!(table.digests_agree());
    println!(
        "Hello refused different inherited prefab defaults, child defaults and part names before play"
    );
    println!(
        "Matching peers spawned inherited health 12 and child health 4 with matching confirmed digests"
    );
}
