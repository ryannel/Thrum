//! What a player keeps on this machine, when a saved change replaces the game that runs.
use thrum_test_support::Scratch;

use super::{RunningGame, content};
use crate::{TestGame, game::assets::Assets, prelude::*, save::Backend};

const RECORDS: Slot = Slot::new("records");

#[derive(Save, Default)]
struct Records(u32);

#[derive(Resource)]
struct More;

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape)]
    close: Button,
}

#[derive(Settings)]
struct View {
    #[toggle(default = true)]
    shake: bool,
}

fn bank(mut records: ResMut<'_, Records>) {
    records.0 += 1;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are lent by value"
)]
fn close(menu: MyInput<'_, Menu>, mut closed: Screen<'_, u32>) {
    *closed += u32::from(menu.close.pressed);
}

/// The game, or with `more` a build whose changed world cannot take the running one over.
fn build(more: bool) -> Game {
    let game = Game::new("Progress")
        .saved::<Records>(RECORDS)
        .local_options::<View>()
        .scene(|scene: &mut Scene| {
            scene.rules(bank);
            scene.each_frame(close);
        });
    if more { game.resource(More) } else { game }
}

fn running(game: TestGame) -> RunningGame {
    #[cfg(feature = "multiplayer")]
    return RunningGame::Solo(Box::new(game));
    #[cfg(not(feature = "multiplayer"))]
    game
}

fn closes(game: &mut TestGame, key: Key) -> bool {
    let closed = |game: &TestGame| game.screen.value::<u32>().unwrap_or_default();
    let before = closed(game);
    game.screen().key(key, true);
    game.screen().key(key, false);
    game.screen().advance(seconds(0.01)).expect("a picture");
    game.screen().picture(true).expect("a picture");
    closed(game) != before
}

/// Go on in the next build, as a saved change does.
fn change(game: &mut RunningGame, more: bool) {
    let handoff = game.take_reload_handoff().expect("a world to hand over");
    let (next, outcome) = content::start(game, build(more), handoff).expect("the next build");
    assert_eq!(outcome.kept_world, !more);
    content::replace(game, next, &Assets::default());
}

/// The records on the disk, once every write has ended.
fn on_disk(folder: &std::path::Path) -> u32 {
    let mut game = build(false);
    game.description.save_setup.backend = Backend::native(folder.to_owned());
    game.test()
        .expect("a game")
        .saved::<Records>()
        .expect("records")
        .0
}

#[test]
fn a_saved_change_keeps_what_the_player_keeps() {
    for (choices_kept, more) in [(true, false), (true, true), (false, false)] {
        let folder = Scratch::new("kept-over-a-reload");
        let mut first = build(false);
        first.description.save_setup.backend = Backend::native(folder.path().to_owned());
        let mut first = first.test().expect("a game");
        if choices_kept {
            first.use_choices_in(folder.path()).expect("a folder");
        }
        first.step_ticks(5).expect("ticks");
        first
            .screen()
            .edit_setting("view.shake", false)
            .expect("a setting");
        let close = crate::frame::pad::field_key(crate::names::type_name::<Menu>(), "close");
        let remap = first.screen.input.remap.get_mut();
        remap.bindings.push((close, vec!["Key::Q".to_owned()]));
        remap.changed = true;
        let mut game = running(first);
        assert!(closes(&mut game, Key::Q));

        // Twice, since the second build has to hand on what it was handed.
        for ticks in [15, 25] {
            change(&mut game, more && ticks == 15);
            assert!(closes(&mut game, Key::Q), "the player's own control");
            assert!(!closes(&mut game, Key::Escape));
            let panel = game.screen().settings_panel().expect("a panel");
            assert_eq!(panel.value("view.shake"), Some(false.into()));
            assert_eq!(game.saved::<Records>().expect("records").0, ticks - 10);
            game.step_ticks(10).expect("ticks");
            assert_eq!(game.saved::<Records>().expect("records").0, ticks);
            if more {
                break;
            }
        }
        game.screen()
            .edit_setting("view.shake", true)
            .expect("a setting");
        game.screen()
            .edit_setting("view.shake", false)
            .expect("a setting");
        drop(game);
        assert_eq!(on_disk(folder.path()), if more { 15 } else { 25 });
        let kept = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        assert_eq!(kept("settings.json").is_some(), choices_kept);
        if choices_kept {
            assert!(kept("settings.json").unwrap().contains("false"));
            assert!(kept("bindings.json").unwrap().contains("Key::Q"));
        }
    }
}
