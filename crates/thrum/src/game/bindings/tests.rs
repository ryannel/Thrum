use thrum_test_support::Scratch;

use crate::{TestGame, prelude::*};

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape)]
    close: Button,
    #[bind(Key::R)]
    remap: Button,
}

#[derive(Settings)]
struct View {
    #[toggle(default = true)]
    shake: bool,
}

/// The game as the Mac and the iPhone open it, on the folder they keep a player's choices in.
fn opened(folder: &std::path::Path) -> TestGame {
    let mut game = Game::new("Remapped")
        .local_settings::<View>()
        .scene(|scene: &mut Scene| {
            scene.each_frame(
                |menu: MyInput<'_, Menu>,
                 mut bindings: Bindings<'_>,
                 mut closed: Screen<'_, u32>,
                 mut ui: Ui<'_>| {
                    if menu.remap.pressed {
                        bindings.rebind(Menu::CLOSE, Key::Q);
                    }
                    *closed += u32::from(menu.close.pressed);
                    ui.text(format!("closed {}", *closed));
                },
            );
        })
        .test()
        .expect("test fixture");
    game.use_choices_in(folder).expect("test fixture");
    game
}

fn tap(game: &mut TestGame, key: Key) {
    game.screen().key(key, true);
    game.screen().key(key, false);
    game.screen().advance(seconds(0.01)).expect("test fixture");
    game.screen().picture(true).expect("test fixture");
}

fn closes(game: &mut TestGame, key: Key) -> bool {
    let count = |game: &mut TestGame| {
        (0..9).find(|count| game.screen().has_text(&format!("closed {count}")))
    };
    let before = count(game);
    tap(game, key);
    count(game) != before
}

#[test]
fn remapped_controls_and_settings_survive_a_restart() {
    let folder = Scratch::new("choices");
    let mut game = opened(folder.path());
    assert!(!closes(&mut game, Key::Q));
    tap(&mut game, Key::R);
    game.screen().edit_setting("view.shake", false).unwrap();
    drop(game);
    let mut game = opened(folder.path());
    assert!(closes(&mut game, Key::Q));
    assert!(!closes(&mut game, Key::Escape));
    let panel = game.screen().settings_panel().unwrap();
    assert_eq!(panel.value("view.shake"), Some(false.into()));
}

#[test]
fn bindings_that_cannot_be_read_are_kept_beside_the_new_ones() {
    let folder = Scratch::new("bad-bindings");
    std::fs::write(folder.join("bindings.json"), "{\"fields\": [").unwrap();
    let mut game = opened(folder.path());
    assert!(closes(&mut game, Key::Escape));
    let said = game.screen().diagnostics().join("\n");
    assert_eq!(said.matches("T0315: controls").count(), 1, "{said}");
    tap(&mut game, Key::R);
    drop(game);
    let kept = std::fs::read_to_string(folder.join("bindings.unreadable.json")).unwrap();
    assert_eq!(kept, "{\"fields\": [");
    assert!(closes(&mut opened(folder.path()), Key::Q));
}
