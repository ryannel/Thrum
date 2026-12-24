use crate::{TestGame, prelude::*};

#[derive(Data, Default, Copy)]
enum Difficulty {
    Easy,
    #[default]
    Normal,
    #[label("As hard as it gets")]
    VeryHard,
}

struct Held {
    music: f32,
    view: f32,
    subtitles: bool,
    difficulty: Difficulty,
    changes: u32,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            music: 0.5,
            view: 75.0,
            subtitles: false,
            difficulty: Difficulty::default(),
            changes: 0,
        }
    }
}

fn menu(mut ui: Ui<'_>, mut held: Screen<'_, Held>) {
    let held = &mut *held;
    ui.modal("Options", |ui| {
        ui.slider("Music", &mut held.music, 0.0..=1.0);
        ui.slider("Field of view", &mut held.view, 60.0..=100.0)
            .step(5.0)
            .unit("°");
        ui.toggle("Subtitles", &mut held.subtitles);
        if ui.choice("Difficulty", &mut held.difficulty).changed() {
            held.changes += 1;
        }
        ui.toggle("Locked", &mut false).enabled(false);
        ui.text(format!("{} changes", held.changes));
    });
}

fn opened() -> TestGame {
    let mut game = Game::new("Options")
        .scene(|scene: &mut Scene| {
            scene.each_frame(menu);
        })
        .test()
        .expect("test fixture");
    game.screen().picture(true).expect("test fixture");
    game
}

fn tap(game: &mut TestGame, key: Key) {
    game.screen().key(key, true);
    game.screen().key(key, false);
    game.screen().picture(true).expect("test fixture");
}

fn shown(game: &mut TestGame, label: &str) -> String {
    game.screen().shown(label).expect("a control that is there")
}

#[test]
fn keys_go_down_a_menu_and_change_the_value_they_stand_on() {
    let mut game = opened();
    tap(&mut game, Key::Right);
    tap(&mut game, Key::Right);
    tap(&mut game, Key::Left);
    assert_eq!(shown(&mut game, "Music"), "55%");
    tap(&mut game, Key::Down);
    tap(&mut game, Key::Right);
    assert_eq!(shown(&mut game, "Field of view"), "80°");
    tap(&mut game, Key::Down);
    tap(&mut game, Key::Enter);
    assert_eq!(shown(&mut game, "Subtitles"), "On");
    tap(&mut game, Key::Left);
    tap(&mut game, Key::Left);
    assert_eq!(shown(&mut game, "Subtitles"), "Off");
    tap(&mut game, Key::Down);
    for difficulty in ["As hard as it gets", "Easy", "Normal"] {
        tap(&mut game, Key::Right);
        assert_eq!(shown(&mut game, "Difficulty"), difficulty);
    }
    tap(&mut game, Key::Left);
    assert_eq!(shown(&mut game, "Difficulty"), "Easy");
    assert!(game.screen().has_text("4 changes"));
    // The one that is off is passed over, as a button is.
    tap(&mut game, Key::Down);
    tap(&mut game, Key::Enter);
    assert_eq!(shown(&mut game, "Difficulty"), "Normal");
}

#[test]
fn a_value_stops_at_the_ends_of_its_slider() {
    let mut game = opened();
    for _ in 0..30 {
        tap(&mut game, Key::Right);
    }
    assert_eq!(shown(&mut game, "Music"), "100%");
    for _ in 0..30 {
        tap(&mut game, Key::Left);
    }
    assert_eq!(shown(&mut game, "Music"), "0%");
}

#[test]
fn a_test_sets_a_value_by_the_words_on_the_screen() {
    let mut game = opened();
    let mut screen = game.screen();
    for (label, value, shown) in [
        ("Music", "0.4", "40%"),
        ("Music", "35%", "35%"),
        ("Field of view", "90", "90°"),
        ("Field of view", "65°", "65°"),
        ("Subtitles", "on", "On"),
        ("Difficulty", "as hard as it gets", "As hard as it gets"),
    ] {
        screen.set(label, value).unwrap();
        assert_eq!(screen.shown(label).as_deref(), Some(shown), "{label}");
    }
    screen.click("Subtitles").unwrap();
    assert_eq!(screen.shown("Subtitles").as_deref(), Some("Off"));
    let refused = |screen: &mut crate::TestScreen<'_>, label: &str, value: &str| {
        screen.set(label, value).unwrap_err().to_string()
    };
    let why = refused(&mut screen, "Difficulty", "Hrad");
    assert!(why.contains("Easy, Normal, As hard as it gets"), "{why}");
    let why = refused(&mut screen, "Field of view", "120");
    assert!(why.contains("from 60° to 100°"), "{why}");
    let why = refused(&mut screen, "Locked", "on");
    assert!(why.contains("disabled"), "{why}");
    let why = screen.click("Music").unwrap_err().to_string();
    assert!(why.contains("not pressed"), "{why}");
}
