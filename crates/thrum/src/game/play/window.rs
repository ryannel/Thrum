//! What a player's menu asks of the window or the page, and what these say of themselves.

use thrum_app::{WindowAsk, WindowState};

use crate::{
    frame::menu::{Pace, PictureOptions},
    game::TestGame,
};

impl TestGame {
    /// The shell says how its window stands.
    pub(super) fn window_is(&mut self, state: WindowState) {
        let window = self.screen.window.get_mut();
        let first = window.full_screen.is_none();
        let changed = window.full_screen != state.full_screen;
        window.full_screen = state.full_screen;
        window.paces = state.paces;
        window.makes_up = state.makes_up;
        window.closes = state.closes;
        let Some(is) = state.full_screen else { return };
        // A window opens as its player left it. After that it is as they have it, by the menu or
        // by its own button. A page fills the screen only as they press something, and says no
        // to any other wish.
        if cfg!(target_arch = "wasm32") || changed && !first {
            self.screen
                .change_value::<PictureOptions>(|picture| picture.full_screen = is);
        }
    }

    /// What the player wants of it now.
    pub(super) fn window_ask(&self) -> WindowAsk {
        let window = *self.screen.window.borrow();
        self.screen
            .with_value(|picture: Option<&PictureOptions>| WindowAsk {
                full_screen: picture
                    .map(|picture| picture.full_screen)
                    .filter(|wished| window.full_screen.is_some_and(|is| is != *wished)),
                sixty: window.paces && picture.is_some_and(|picture| picture.pace == Pace::Sixty),
                make_up: window.makes_up && picture.is_some_and(|picture| picture.makes_up),
                close: window.leaves,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{PictureOptions, WindowState};
    use crate::prelude::*;

    #[derive(crate::Actions)]
    struct Walk {
        #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK)]
        go: Stick,
        #[bind(Key::Space, Pad::SOUTH)]
        #[label("Jump, or climb what is in front")]
        jump: Button,
        #[bind(Key::Q, Pad::WEST)]
        #[hold]
        run: Button,
        #[bind(Mouse::look(), Pad::RIGHT_STICK)]
        look: Aim,
    }

    #[expect(clippy::needless_pass_by_value, reason = "the engine supplies it")]
    fn walk(input: Inputs<'_, Walk>) {
        let walk = input.of(Player::FIRST);
        let _ = (walk.go, walk.jump, walk.run, walk.look);
    }

    fn ring(mut audio: Audio<'_>, mut camera: Screen<'_, Camera3d>, frame: Frame) {
        if frame.seconds() > 1000.0 {
            audio.play(SoundAsset::new("sounds/bell"));
            camera.shake(0.1);
        }
    }

    #[cfg(feature = "ui")]
    #[test]
    fn every_page_has_room_for_its_words_on_every_screen_at_every_size() {
        let mut game = Game::new("Room")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.rules(walk);
                scene.each_frame(ring);
                scene.pause_menu(PauseMenu::new());
            })
            .test()
            .unwrap();
        game.window_is(WindowState {
            full_screen: Some(false),
            paces: true,
            makes_up: true,
            closes: true,
        });
        let mut screen = game.screen();
        screen.key(Key::Escape, true);
        screen.picture(true).unwrap();
        screen.click("Options").unwrap();
        screen.picture(true).unwrap();
        for size in ["Standard", "Large", "Largest"] {
            screen.click("Accessibility").unwrap();
            screen.picture(true).unwrap();
            screen.set("Text size", size).unwrap();
            for page in ["Sound", "Controls", "Picture", "Accessibility"] {
                screen.click(page).unwrap();
                screen.picture(true).unwrap();
                if page == "Picture" {
                    for row in [
                        "Full screen",
                        "Pictures a second",
                        "Make up every second picture",
                        "Brightness",
                    ] {
                        assert!(screen.has_text(row), "{row}");
                    }
                }
                let laptop = [([960, 540], 1.0), ([1920, 1080], 1.0), ([1280, 720], 2.0)];
                for (extent, density) in laptop
                    .into_iter()
                    .chain([([1170, 2532], 3.0), ([2532, 1170], 3.0)])
                {
                    let cut = screen.cut_text(extent, density).unwrap();
                    assert!(cut.is_empty(), "{page} at {size} on {extent:?}: {cut:?}");
                }
            }
        }
    }

    #[test]
    fn a_window_opens_as_its_player_left_it_and_then_says_how_it_is() {
        let mut game = Game::new("Room")
            .scene(|scene: &mut Scene| scene.pause_menu(PauseMenu::new()))
            .test()
            .unwrap();
        let wishes = |game: &crate::TestGame| {
            let wish = |picture: Option<&PictureOptions>| picture.unwrap().full_screen;
            game.screen.with_value(wish)
        };
        let window = |full_screen| WindowState {
            full_screen: Some(full_screen),
            paces: false,
            makes_up: false,
            closes: true,
        };
        assert_eq!(game.window_ask().full_screen, None, "no window yet");
        game.screen
            .change_value::<PictureOptions>(|picture| picture.full_screen = true);
        game.window_is(window(false));
        assert_eq!(game.window_ask().full_screen, Some(true));
        game.window_is(window(true));
        assert_eq!(game.window_ask().full_screen, None);
        // The window's own button.
        game.window_is(window(false));
        assert!(!wishes(&game));
        assert_eq!(game.window_ask().full_screen, None);
    }
}
