//! The keys that work the tools and never reach the game: one opens their page, and one keeps what
//! was just played.
use super::{DeviceEvent, Hosted, key, mouse_key};
use crate::{Key, TestGame};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    OpenTools,
    KeepMoment,
}

/// Each key with what it does, and whether it is down. None in a game that no tool started.
pub(super) struct Keys(Vec<(Key, Work, bool)>);

impl Keys {
    pub(super) fn of(game: &TestGame) -> Self {
        let tools = game.dev_key.filter(|_| game.dev_link.is_some());
        Self(tools.map_or_else(Vec::new, |tools| {
            // The key beside it, or the first when the tools have moved there. A key that the game
            // has an action on is the game's.
            let (keep, name) = if tools == Key::F2 {
                (Key::F1, "Key::F1")
            } else {
                (Key::F2, "Key::F2")
            };
            let mut keys = vec![(tools, Work::OpenTools, false)];
            if !game.authority.state.input.binds(name) {
                keys.push((keep, Work::KeepMoment, false));
            }
            keys
        }))
    }

    pub(super) fn let_go(&mut self) {
        for (_, _, down) in &mut self.0 {
            *down = false;
        }
    }
}

impl Hosted {
    pub(in crate::game::play) fn is_tools_key(&self, code: thrum_app::KeyCode) -> bool {
        key(code).is_some_and(|key| self.tools_keys.0.iter().any(|(known, ..)| *known == key))
    }

    pub(super) fn tools_key(&mut self, code: thrum_app::KeyCode, pressed: bool) -> bool {
        key(code).is_some_and(|key| self.tools_press(key, pressed))
    }

    pub(in crate::game::play) fn tools_pointer(&mut self, button: usize, pressed: bool) -> bool {
        mouse_key(button).is_some_and(|key| self.tools_press(key, pressed))
    }

    fn tools_press(&mut self, key: Key, pressed: bool) -> bool {
        let known = self
            .tools_keys
            .0
            .iter_mut()
            .find(|(known, ..)| *known == key);
        let Some((_, work, down)) = known else {
            return false;
        };
        let begins = pressed && !*down;
        *down = pressed;
        let work = *work;
        if begins {
            match work {
                Work::OpenTools => self.open_tools(),
                Work::KeepMoment => self.push(DeviceEvent::KeepMoment),
            }
        }
        true
    }

    fn push(&self, event: DeviceEvent) {
        self.input.lock().expect("platform input").push(event);
    }

    #[cfg_attr(
        not(any(target_os = "macos", target_arch = "wasm32")),
        expect(
            clippy::unused_self,
            reason = "no tool opens a page beside such a game"
        )
    )]
    fn open_tools(&self) {
        #[cfg(target_os = "macos")]
        self.push(DeviceEvent::OpenTools);
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window()
            && let Some(url) = &self.tools_url
        {
            drop(window.open_with_url_and_target_and_features(
                url,
                "_blank",
                "popup,noopener,width=760,height=760",
            ));
        }
    }
}
