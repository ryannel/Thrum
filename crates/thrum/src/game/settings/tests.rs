use std::path::Path;

use thrum_test_support::Scratch;

use crate::{TestGame, prelude::*, save::file::KeptFile};

#[derive(Settings)]
struct View {
    #[slider(60.0..=90.0, default = 75.0)]
    angle: f32,
    #[toggle(default = true)]
    shake: bool,
    #[readout]
    opened: u32,
}

fn game(file: &Path) -> TestGame {
    let mut game = Game::new("Settings")
        .local_settings::<View>()
        .scene(|_: &mut Scene| {})
        .test()
        .expect("test fixture");
    game.use_settings(KeptFile::at(file.to_owned()))
        .expect("test fixture");
    game
}

fn shown(game: &mut TestGame, key: &str) -> Option<crate::__derive::SettingValue> {
    game.screen()
        .settings_panel()
        .expect("test fixture")
        .value(key)
}

#[test]
fn a_settings_file_that_cannot_be_read_opens_the_game_on_its_defaults() {
    let folder = Scratch::new("bad-settings");
    let file = folder.join("settings.json");
    for bad in [&b"{\"view.angle\": 6"[..], b"[1, 2]", b"\xff\xfe\0"] {
        std::fs::write(&file, bad).unwrap();
        let mut game = game(&file);
        assert_eq!(shown(&mut game, "view.angle"), Some(75.0.into()));
        for _ in 0..3 {
            game.screen().picture(true).unwrap();
        }
        let said = game.screen().diagnostics().join("\n");
        assert_eq!(said.matches("T0315: settings").count(), 1, "{said}");
        game.screen().edit_setting("view.angle", 80.0).unwrap();
        drop(game);
        let kept = folder.join("settings.unreadable.json");
        assert_eq!(std::fs::read(&kept).unwrap(), bad);
        std::fs::remove_file(kept).unwrap();
        let mut again = self::game(&file);
        assert_eq!(shown(&mut again, "view.angle"), Some(80.0.into()));
    }
}

#[test]
fn a_stored_value_is_held_to_todays_range_and_type() {
    let folder = Scratch::new("narrowed-settings");
    let file = folder.join("settings.json");
    std::fs::write(
        &file,
        br#"{"view.angle": 140.0, "view.shake": 3, "view.opened": "soon", "gone.key": true}"#,
    )
    .unwrap();
    let mut game = game(&file);
    assert_eq!(shown(&mut game, "view.angle"), Some(90.0.into()));
    assert_eq!(shown(&mut game, "view.shake"), Some(true.into()));
    let (_, clamps) = game.settings_panel_clamping(false).unwrap();
    assert!(clamps.is_empty(), "the value itself is out of its range");
    drop(game);
    // A setting this build does not have may belong to a newer one, so its value stays.
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(written["gone.key"], true);
    assert_eq!(written["view.angle"], 90.0);
}

/// The message says where the old file goes, and the file is there once the game has written its own.
#[test]
fn a_game_with_no_local_settings_leaves_the_file_alone() {
    let folder = Scratch::new("no-local-settings");
    let file = folder.join("settings.json");
    std::fs::write(&file, "{bad").unwrap();
    let mut game = Game::new("Plain").scene(|_: &mut Scene| {}).test().unwrap();
    game.use_settings(KeptFile::at(file.clone())).unwrap();
    game.step().unwrap();
    game.screen().picture(true).unwrap();
    assert_eq!(game.screen().diagnostics(), <&[String]>::default());
    drop(game);
    assert_eq!(std::fs::read(&file).unwrap(), b"{bad");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}
