//! The pictures that tools ask of a running game. One is taken at a time, and the rest wait: the
//! person who keeps what they just played may press the key while an agent looks on.
use serde_json::json;

use crate::{
    TestGame,
    dev::{Connection, PictureAsk},
};

/// The most pictures that wait.
const MOST: usize = 64;

impl TestGame {
    /// Take a picture once those before it are taken. False when nothing here can.
    pub(super) fn ask_picture(&mut self, asked: PictureAsk) -> bool {
        let hosted = self.hosted;
        let link = self.dev_link.as_mut().filter(|_| hosted);
        let Some(link) = link.filter(|link| link.pictures.len() < MOST) else {
            return false;
        };
        link.pictures.push_back(asked);
        self.begin_pictures();
        true
    }

    /// Begin the next picture that waits, if none is being taken.
    pub(super) fn begin_pictures(&mut self) {
        let next = |link: &mut Connection| {
            let free = link.picture.is_none();
            free.then(|| link.pictures.pop_front()).flatten()
        };
        while let Some(asked) = self.dev_link.as_deref_mut().and_then(next) {
            let ready = self.check_picture_steps(asked.step);
            let ready = ready.and_then(|()| self.check_layers(asked.show));
            let ready = ready.and_then(|()| self.size_pictures(asked.size));
            if ready.is_ok() && asked.starts {
                self.start_bodies();
            }
            let tick = self.runtime.tick();
            let link = self.dev_link.as_mut().expect("attached tool");
            if let Err(error) = ready {
                link.send(&json!({"id": asked.id, "tick": tick, "error": error.to_string(), "error_code": error.code()}));
                continue;
            }
            link.picture = Some(asked.id);
            link.picture_steps = asked.step;
            link.picture_shows = asked.show;
            #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
            {
                link.walking = false;
                link.fresh = asked.fresh || asked.size.is_some();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    #[test]
    fn a_picture_waits_for_the_one_that_somebody_else_asked_for() {
        use super::{MOST, PictureAsk};
        use crate::{Game, Scene, dev::Layers};
        use serde_json::json;

        let asked = |id| PictureAsk {
            id,
            step: 0,
            show: Layers::default(),
            fresh: false,
            starts: false,
            size: None,
        };
        let mut game = Game::new("Watched")
            .scene(|_: &mut Scene| {})
            .test()
            .unwrap();
        let tool = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        game.__dev_connect(tool.local_addr().unwrap()).unwrap();
        assert!(!game.ask_picture(asked(1)), "nothing draws it");
        game.hosted = true;
        // An agent looks on, and the person presses the key.
        assert!(game.ask_picture(asked(1)) && game.ask_picture(asked(2)));
        // One that this game cannot take is refused in its turn, and holds nobody up.
        let minds = Layers {
            minds: true,
            ..Layers::default()
        };
        let refused = PictureAsk {
            show: minds,
            ..asked(3)
        };
        assert!(game.ask_picture(refused) && game.ask_picture(asked(4)));
        for id in [1, 2, 4] {
            assert_eq!(game.dev_link.as_ref().unwrap().picture, Some(id));
            game.publish_dev_picture(id, Ok(json!({"newer_tick": 0})));
        }
        assert_eq!(game.dev_link.as_ref().unwrap().picture, None);
        let all = (0..200).filter(|&id| game.ask_picture(asked(id))).count();
        assert_eq!(all, MOST + 1);
    }
}
