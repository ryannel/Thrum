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
                close: window.leaves,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{PictureOptions, WindowState};
    use crate::prelude::*;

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
