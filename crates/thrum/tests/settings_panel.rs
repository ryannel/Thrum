use std::sync::{Arc, Mutex};

use thrum::prelude::*;
use thrum_test_support::Scratch;

#[derive(Settings)]
struct Sun {
    #[slider(-8.0..=60.0, default = 25.0, step = 0.5, label = "Sun elevation", unit = "°")]
    elevation: f32,
    #[readout]
    measured: f32,
    #[readout]
    frames: u64,
}

#[derive(Settings)]
struct Feel {
    #[slider(0.0..=9.0, default = 2.0)]
    speed: Num,
    #[readout]
    count: u32,
}

#[derive(Resource, Default)]
struct Seen {
    ordinary: Num,
    marked: Num,
}

#[derive(Default)]
struct Picture {
    seen: f32,
    edit: Option<f32>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "typed SDK rule parameters are passed by value"
)]
fn ordinary(mut seen: ResMut<'_, Seen>, feel: Res<'_, Feel>) {
    seen.ordinary = feel.speed;
}

fn marked(mut seen: ResMut<'_, Seen>, mut feel: ResMut<'_, Feel>) {
    seen.marked = feel.speed;
    feel.count += 1;
}

fn describe(probe: Arc<Mutex<Picture>>) -> Game {
    Game::new("Settings")
        .local_options::<Sun>()
        .settings::<Feel>()
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            scene.rules((ordinary, marked.even_when_paused()));
            scene.each_frame(move |mut sun: Screen<'_, Sun>| {
                let mut probe = probe.lock().expect("picture probe");
                probe.seen = sun.elevation;
                if let Some(value) = probe.edit.take() {
                    sun.elevation = value;
                    sun.measured = 46.0;
                    sun.frames = (1_u64 << 40) + 1;
                }
            });
        })
}

fn elevation(game: &mut thrum::TestGame) -> f32 {
    let model = game.screen().settings_panel().expect("typed controls");
    assert_eq!(model.label("sun.elevation"), Some("Sun elevation"));
    match model.value("sun.elevation") {
        Some(thrum::__derive::SettingValue::Number(value)) => value,
        value => panic!("expected numeric control, got {value:?}"),
    }
}

#[test]
fn local_panel_frame_and_storage_share_one_value_without_a_world_change() {
    let scratch = Scratch::new("sdk-local-settings");
    let file = scratch.join("settings.json");
    let probe = Arc::new(Mutex::new(Picture::default()));
    let mut game = describe(Arc::clone(&probe))
        .test_setup()
        .settings_file(&file)
        .start()
        .unwrap();
    assert_eq!(elevation(&mut game), 25.0);
    let digest = game.digest();
    game.screen().edit_setting("sun.elevation", 42.24).unwrap();
    assert_eq!(elevation(&mut game), 42.0);
    assert_eq!(
        elevation(
            &mut describe(Arc::clone(&probe))
                .test_setup()
                .settings_file(&file)
                .start()
                .unwrap()
        ),
        42.0
    );

    probe.lock().expect("picture probe").edit = Some(31.125);
    game.screen().picture(true).unwrap();
    assert_eq!(probe.lock().expect("picture probe").seen, 42.0);
    assert_eq!(elevation(&mut game), 31.125);
    let measured = Some(thrum::__derive::SettingValue::Number(46.0));
    assert_eq!(
        game.screen()
            .settings_panel()
            .unwrap()
            .value("sun.measured"),
        measured
    );
    assert!(game.screen().edit_setting("sun.measured", 1.0).is_err());
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["sun.frames"], (1_u64 << 40) + 1);
    assert_eq!(game.digest(), digest);

    let mut reopened = describe(Arc::clone(&probe))
        .test_setup()
        .settings_file(file)
        .start()
        .unwrap();
    assert_eq!(elevation(&mut reopened), 31.125);
    assert_eq!(
        reopened
            .screen()
            .settings_panel()
            .unwrap()
            .value("sun.measured"),
        measured
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(scratch.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["sun.frames"], (1_u64 << 40) + 1);
    reopened.screen().picture(true).unwrap();
    assert_eq!(probe.lock().expect("picture probe").seen, 31.125);
    assert_eq!(reopened.digest(), digest);
}

#[test]
fn shared_panel_edits_are_tick_inputs_even_under_pause_and_replay() {
    assert!(Feel::default().validate().is_ok());
    let mut game = describe(Arc::default()).test().unwrap();
    game.screen().edit_setting("feel.speed", 4.0).unwrap();
    assert_eq!(game.resource::<Feel>().unwrap().speed, 2);
    game.step().unwrap();
    assert_eq!(game.resource::<Seen>().unwrap().ordinary, 4);
    assert_eq!(game.resource::<Seen>().unwrap().marked, 4);
    assert_eq!(
        game.screen().settings_panel().unwrap().value("feel.count"),
        Some(thrum::__derive::SettingValue::Number(1.0))
    );
    assert!(game.screen().edit_setting("feel.count", 20.0).is_err());

    game.pause();
    game.step().unwrap();
    game.screen().edit_setting("feel.speed", 7.0).unwrap();
    assert_eq!(game.resource::<Feel>().unwrap().speed, 4);
    game.step().unwrap();
    assert_eq!(game.resource::<Feel>().unwrap().speed, 7);
    assert_eq!(game.resource::<Seen>().unwrap().ordinary, 4);
    assert_eq!(game.resource::<Seen>().unwrap().marked, 7);
    let committed = game.digest();
    game.rewind(1).unwrap();
    assert_eq!(game.resource::<Feel>().unwrap().speed, 4);
    assert!(game.replay_next().unwrap());
    assert_eq!(game.resource::<Feel>().unwrap().speed, 7);
    assert_eq!(game.digest(), committed);
}

#[test]
fn the_compiler_keeps_screen_state_and_raw_floats_out_of_shared_rules() {
    for (source, expected) in [
        (
            r#"
            use thrum::prelude::*;
            #[derive(Settings)]
            struct Sun { #[slider(0.0..=90.0, default = 25.0)] angle: f32 }
            fn main() {
                let _ = Game::new("Room").scene(|scene: &mut Scene| {
                    scene.rules(|_: Screen<'_, Sun>| {});
                });
            }
        "#,
            "Screen",
        ),
        (
            r#"
            use thrum::prelude::*;
            #[derive(Settings)]
            struct Sun { #[slider(0.0..=90.0, default = 25.0)] angle: f32 }
            fn main() { let _ = Game::new("Room").settings::<Sun>(); }
        "#,
            "T0101:",
        ),
    ] {
        let output = super::support::check_game(source);
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(diagnostic.contains(expected), "{diagnostic}");
    }
}

mod display {
    #[derive(thrum::Settings)]
    pub(super) struct Options {
        #[toggle]
        pub(super) labels: bool,
    }
}

mod diagnostic {
    // Same short group name, with a different control belonging to another local type.
    #[derive(thrum::Settings)]
    pub(super) struct Options {
        #[toggle]
        pub(super) warnings: bool,
    }
}

mod difficulty {
    #[derive(thrum::Settings)]
    pub(super) struct Options {
        #[toggle]
        pub(super) assist: bool,
    }
}

#[test]
fn settings_with_the_same_group_keep_the_owner_of_each_control() {
    let scratch = Scratch::new("sdk-control-owners");
    let file = scratch.join("settings.json");
    let open = || {
        Game::new("Control owners")
            .local_options::<display::Options>()
            .local_options::<diagnostic::Options>()
            .settings::<difficulty::Options>()
            .scene(|_: &mut Scene| {})
            .test_setup()
            .settings_file(&file)
            .start()
            .unwrap()
    };
    let mut game = open();
    let digest = game.digest();
    for key in ["options.labels", "options.warnings", "options.assist"] {
        game.screen().edit_setting(key, true).unwrap();
    }
    assert_eq!(game.digest(), digest);
    assert!(!game.resource::<difficulty::Options>().unwrap().assist);
    game.step().unwrap();
    assert!(game.resource::<difficulty::Options>().unwrap().assist);

    let mut reopened = open();
    for key in ["options.labels", "options.warnings"] {
        assert_eq!(
            reopened.screen().settings_panel().unwrap().value(key),
            Some(thrum::__derive::SettingValue::Toggle(true))
        );
    }
    assert!(!reopened.resource::<difficulty::Options>().unwrap().assist);
}

#[derive(Data, Default, Copy)]
enum Difficulty {
    Easy,
    #[default]
    Normal,
    VeryHard,
}

#[derive(Settings)]
struct Rules {
    #[choice]
    difficulty: Difficulty,
    #[slider(1.0..=9.0, default = 3.0, step = 1.0)]
    lives: Num,
}

#[derive(Settings)]
struct Tuning {
    #[slider(0.0..=9.0, default = 2.0)]
    jump: Num,
}

#[derive(Settings)]
struct Glare {
    #[slider(0.0..=9.0, default = 2.0)]
    amount: f32,
}

#[derive(Resource, Default)]
struct Started(Option<(Difficulty, Num)>);

#[expect(
    clippy::needless_pass_by_value,
    reason = "typed SDK rule parameters are passed by value"
)]
fn begin(rules: Res<'_, Rules>, mut started: ResMut<'_, Started>) {
    started.0 = Some((rules.difficulty, rules.lives));
}

#[test]
fn a_players_options_are_back_before_the_first_rule_and_a_tuning_value_is_not_kept() {
    let scratch = Scratch::new("sdk-options");
    let file = scratch.join("settings.json");
    let open = || {
        Game::new("Options")
            .options::<Rules>()
            .settings::<Tuning>()
            .local_settings::<Glare>()
            .resource(Started::default())
            .scene(|scene: &mut Scene| scene.on_enter(begin))
            .test_setup()
            .settings_file(&file)
            .start()
            .unwrap()
    };
    let mut game = open();
    game.step().unwrap();
    let started = |game: &thrum::TestGame| game.resource::<Started>().unwrap().0;
    assert_eq!(started(&game), Some((Difficulty::Normal, num(3.0))));
    let mut screen = game.screen();
    screen
        .edit_setting("rules.difficulty", Difficulty::VeryHard)
        .unwrap();
    for (key, value) in [
        ("rules.lives", 7.0),
        ("tuning.jump", 5.0),
        ("glare.amount", 4.0),
    ] {
        screen.edit_setting(key, value).unwrap();
    }
    // Two chosen before a tick are both admitted by it, and written once it has them.
    game.step().unwrap();
    game.screen().picture(true).unwrap();
    drop(game);
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        kept,
        serde_json::json!({"rules.difficulty": "VeryHard", "rules.lives": 7.0})
    );

    let mut again = open();
    again.step().unwrap();
    assert_eq!(started(&again), Some((Difficulty::VeryHard, num(7.0))));
    assert_eq!(again.resource::<Tuning>().unwrap().jump, 2);
}

#[test]
fn a_choice_that_is_gone_leaves_the_games_own() {
    let scratch = Scratch::new("sdk-gone-choice");
    let file = scratch.join("settings.json");
    std::fs::write(
        &file,
        r#"{"rules.difficulty": "Nightmare", "rules.lives": 40}"#,
    )
    .unwrap();
    let mut game = Game::new("Options")
        .options::<Rules>()
        .scene(|_: &mut Scene| {})
        .test_setup()
        .settings_file(&file)
        .start()
        .unwrap();
    game.step().unwrap();
    let rules = game.resource::<Rules>().unwrap();
    assert_eq!(
        (rules.difficulty, rules.lives),
        (Difficulty::Normal, num(9.0))
    );
    let said = game.screen().diagnostics().join("\n");
    assert!(said.contains("Easy, Normal, Very hard"), "{said}");
}
