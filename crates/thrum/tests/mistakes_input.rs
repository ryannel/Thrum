use thrum::{TestGame, prelude::*};

use crate::support::check_game;

fn text(error: &Error, expected: &[&str]) {
    let text = error.to_string();
    for part in expected {
        assert!(text.contains(part), "{part:?} was absent from {text}");
    }
}

#[test]
fn compile_time_input_mistakes_name_the_cause_and_repair() {
    let cases: &[(&str, &[&str])] = &[
        (
            "#[derive(Actions)] struct Controls { jump: Button }",
            &[
                "T0231",
                "Controls::jump",
                "no input source",
                "#[bind(..)] or #[sent]",
            ],
        ),
        (
            "#[derive(LocalActions)] struct Menu { #[bind(Key::M)] map: Button } fn inspect(_: Inputs<'_, Menu>) {}",
            &[
                "T0230",
                "Menu",
                "unavailable to rules",
                "only from the screen",
            ],
        ),
        (
            "#[derive(Component)] struct Motion(f32);",
            &["T0101", "f32", "portable world representation", "Num"],
        ),
        (
            "fn spawn(_: PlayersMut<'_>) -> impl Spawn { () } fn play(scene: &mut Scene) { scene.players().spawn(spawn); }",
            &["T0240", "PlayersMut", "not a read-only", "Move writes"],
        ),
        (
            "#[derive(Resource)] struct Score(u32); fn spawn(_: ResMut<'_, Score>) -> impl Spawn { () } fn play(scene: &mut Scene) { scene.players().spawn(spawn); }",
            &["T0240", "ResMut", "not a read-only", "Move writes"],
        ),
        (
            "fn spawn(_: Entities<'_>) -> impl Spawn { () } fn play(scene: &mut Scene) { scene.players().spawn(spawn); }",
            &["T0240", "Entities", "not a read-only", "Move writes"],
        ),
        (
            "fn play(mut entities: Entities<'_>) { entities.spawn((Player::FIRST,)); }",
            &[
                "T0232",
                "Player",
                "cannot be written",
                "component of the game's own",
            ],
        ),
        (
            "fn play(mut entities: Entities<'_>, entity: Entity) { entities.insert(entity, Player::FIRST); }",
            &[
                "T0232",
                "Player",
                "cannot be written",
                "component of the game's own",
            ],
        ),
        (
            "fn play(mut entities: Entities<'_>, entity: Entity) { entities.remove::<Player>(entity); }",
            &[
                "T0232",
                "Player",
                "cannot be written",
                "component of the game's own",
            ],
        ),
        (
            "fn play(_: Query<'_, &mut Player>) {}",
            &[
                "T0232",
                "Player",
                "cannot be written",
                "component of the game's own",
            ],
        ),
    ];
    let bound: &[(&str, &[&str])] = &[
        (
            "#[derive(Actions)] struct Pilot { #[bind(Key::Spcae)] fire: Button }",
            &["T0244", "Key::Spcae", "Did you mean Key::Space?"],
        ),
        (
            "#[derive(Actions)] struct Pilot { #[bind(Key::Space, Keys::WASD)] fire: Button }",
            &[
                "T0244",
                "Keys::WASD fills a Stick",
                "Pilot::fire is another kind",
            ],
        ),
    ];
    for (code, diagnostics) in cases.iter().chain(bound) {
        let output = check_game(&format!("use thrum::prelude::*; {code} fn main() {{}}"));
        assert!(!output.status.success(), "{code}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        for needle in *diagnostics {
            assert!(
                stderr.contains(needle),
                "missing {needle:?} for {code}: {stderr}"
            );
        }
    }
}

#[derive(Actions)]
struct Full {
    #[bind(Keys::WASD)]
    walk: Stick,
    #[bind(Pointer::LOOK)]
    heading: Heading,
    #[bind(Key::A)]
    a: Button,
    #[bind(Key::B)]
    b: Button,
    #[bind(Key::C)]
    c: Button,
    #[bind(Key::D)]
    d: Button,
}

#[derive(Actions)]
struct Overfull {
    #[bind(Keys::WASD)]
    walk: Stick,
    #[bind(Keys::ARROWS)]
    aim: Stick,
}

fn holds(_: Inputs<'_, Full>) {}
fn exceeds(_: Inputs<'_, Overfull>) {}
fn duplicate(_: &Transform2d, _: &mut Transform2d) {}
fn control(_: &mut Transform2d) {}
fn second_control(_: &mut Transform2d) {}
fn spawn() -> impl Spawn {
    (Transform2d::at(0, 0),)
}
fn overlapping(_: &mut Transform2d, _: Query<'_, &Transform2d>) {}

#[derive(Scene, Default)]
struct Arena;

#[test]
fn startup_checks_capacity_unique_spawn_and_control_projections() -> Result {
    Game::new("full")
        .scene(|scene: &mut Scene| scene.rules(holds))
        .test()?
        .step()?;
    let setup = Game::new("overfull").scene(|scene: &mut Scene| scene.rules(exceeds));
    text(
        &setup.test().err().unwrap(),
        &[
            "T0233",
            "Overfull",
            "65 axis bits",
            "48 axis bits",
            "Reduce",
        ],
    );
    let setup = Game::new("duplicate").scene(|scene: &mut Scene| {
        scene.players().spawn(spawn).control(duplicate);
    });
    text(
        &setup.test().err().unwrap(),
        &[
            "T0236",
            "duplicate",
            "Transform2d",
            "one writes",
            "Drop one access",
        ],
    );
    let setup = Game::new("duplicate").scene(|scene: &mut Scene<Arena>| {
        scene.players().spawn(spawn);
        scene.players().spawn(spawn);
    });
    text(
        &setup.test().err().unwrap(),
        &["T0238", "Arena", "two players().spawn", "Keep one"],
    );
    let setup = Game::new("duplicate").scene(|scene: &mut Scene<Arena>| {
        scene.players().spawn(spawn).control(control);
        scene.players().control(second_control);
    });
    text(
        &setup.test().err().unwrap(),
        &[
            "T0239",
            "Arena",
            "control",
            "second_control",
            "same phase",
            "different phases",
        ],
    );
    let setup = Game::new("overlapping").scene(|scene: &mut Scene| {
        scene.players().spawn(spawn).control(overlapping);
    });
    text(
        &setup.test().err().unwrap(),
        &[
            "T0237",
            "overlapping",
            "Transform2d",
            "query reaches its own character",
            "excludes",
        ],
    );
    Ok(())
}

#[derive(Component)]
struct Enemy;

#[derive(Component)]
struct Marker;

#[derive(Resource, Default)]
struct Candidate(Option<Entity>);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn filtered_control(at: &mut Transform2d, enemies: Query<'_, &Transform2d, With<Enemy>>) {
    let _ = enemies.count();
    at.position.x += Num::ONE;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn possess(mut players: PlayersMut<'_>, entity: Res<'_, Candidate>) {
    if let Some(entity) = entity.0 {
        assert!(players.possess(Player::FIRST, entity));
    }
}

fn setup() -> Result<TestGame> {
    Game::new("filtered")
        .component::<Marker>()
        .resource(Candidate::default())
        .scene(|scene: &mut Scene| {
            scene.rules(possess);
            scene.players().spawn(spawn).control(filtered_control);
        })
        .test()
}

#[test]
fn filtered_control_keeps_ownership_atomic_on_a_refused_tick() -> Result {
    let mut game = setup()?;
    game.step()?;
    let old = game.character(Player::FIRST)?;
    let missing = game.spawn((Marker,))?;
    game.set_resource(Candidate(Some(missing)))?;
    let before = game.digest();
    text(
        &game.step().unwrap_err(),
        &[
            "T0234",
            "filtered_control",
            "Transform2d",
            "lacks",
            "Spawn or possess",
        ],
    );
    assert_eq!(game.character(Player::FIRST)?, old);
    assert_eq!(game.digest(), before);
    let enemy = game.spawn((Enemy, Transform2d::at(0, 0)))?;
    game.set_resource(Candidate(Some(enemy)))?;
    let before = game.digest();
    text(
        &game.step().unwrap_err(),
        &[
            "T0237",
            "filtered_control",
            "parameter 2",
            "Transform2d",
            "Player",
            "entity",
            "query reaches",
            "excludes",
        ],
    );
    assert_eq!(game.character(Player::FIRST)?, old);
    assert_eq!(game.digest(), before);
    let outside_filter = game.spawn((Transform2d::at(10, 0),))?;
    game.set_resource(Candidate(Some(outside_filter)))?;
    game.step()?;
    assert_eq!(game.character(Player::FIRST)?, outside_filter);
    assert_eq!(
        game.get::<Transform2d>(outside_filter)?.position,
        vec2(11, 0)
    );
    Ok(())
}

fn insert_enemy(mut entities: Entities<'_>, players: Players<'_>) {
    entities.insert(
        players.character(Player::FIRST).expect("initial hero"),
        Enemy,
    );
}

#[test]
fn an_insert_making_a_character_match_its_query_refuses_the_tick() -> Result {
    let mut game = Game::new("filtered")
        .scene(|scene: &mut Scene| {
            scene.rules(insert_enemy);
            scene.players().spawn(spawn).control(filtered_control);
        })
        .test()?;
    let before = game.digest();
    text(
        &game.step().unwrap_err(),
        &[
            "T0237",
            "filtered_control",
            "parameter 2",
            "Transform2d",
            "Player",
            "entity",
            "query reaches",
            "excludes",
        ],
    );
    assert_eq!(game.digest(), before);
    Ok(())
}

#[test]
fn activating_a_phase_revalidates_characters_for_its_control() -> Result {
    #[derive(Phase)]
    enum Stage {
        Lobby,
        Driving,
    }

    let mut game = Game::new("phase controls")
        .scene(|scene: &mut Scene| {
            scene.phases(Stage::Lobby);
            scene.phase(Stage::Lobby).rules(insert_enemy);
            scene
                .players()
                .spawn(spawn)
                .control(filtered_control)
                .during(Stage::Driving);
        })
        .test()?;
    game.step()?;
    let character = game.character(Player::FIRST)?;
    let before = game.digest();
    text(
        &game.go_to_phase(Stage::Driving).unwrap_err(),
        &[
            "T0237",
            "filtered_control",
            "parameter 2",
            "Transform2d",
            "Player",
            "entity",
            "query reaches",
            "excludes",
        ],
    );
    assert_eq!(game.digest(), before);
    assert_eq!(game.character(Player::FIRST)?, character);
    assert_eq!(game.get::<Transform2d>(character)?.position, Vec2::ZERO);
    Ok(())
}
