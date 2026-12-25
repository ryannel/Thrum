//! A run that nobody sees: the game's clock, its input and the frame functions of its pictures, with
//! no graphics chip. What a player would have heard is made as in a window, in a few seconds for a
//! minute of play.

use std::{path::Path, sync::Arc, time::Duration};

use thrum_app::GameError;
use thrum_render::runtime::{FrameError, FrameWorld as _};

#[cfg(feature = "ui")]
use super::interface;
use super::{Hosted, SceneState, World, clock_of, rejected};

/// A game that plays without being drawn.
pub(in crate::game::play) struct Unseen {
    world: World,
    /// The screen's clock at the last picture.
    clock: Duration,
    extent: [u32; 2],
}

impl Hosted {
    /// Keep all that a player would have heard of this run, for whoever listens to it.
    pub(in crate::game::play) fn keep_heard(&mut self) {
        if let Some(game) = &mut self.game
            && let Some(output) = &mut game.screen.speaker.get_mut().output
        {
            output.keep_all();
        }
    }

    /// Play this game without drawing it, for pictures of this size.
    pub(in crate::game::play) fn unseen(mut self, extent: [u32; 2]) -> Result<Unseen, GameError> {
        let game = self
            .game
            .take()
            .ok_or_else(|| rejected("game was already prepared"))?;
        let clock = clock_of(&game)?;
        #[cfg(feature = "ui")]
        let interface = self
            .has_interface
            .then(|| interface::Display::new(&game.theme))
            .transpose()?
            .map(SceneState::new);
        let world = World {
            #[cfg(feature = "ui")]
            interface,
            #[cfg(feature = "ui")]
            window_interface: None,
            #[cfg(feature = "ui")]
            pointer_position: [0.0; 2],
            #[cfg(feature = "ui")]
            pointer_buttons: [false; 3],
            scene_entry: self.scene_entry.take(),
            proof_input: None,
            window_record: None,
            game: SceneState::new(game),
            input: Arc::clone(&self.input),
            clock,
            host_paused: false,
            #[cfg(feature = "dev")]
            dev_frames: None,
            #[cfg(feature = "dev")]
            next_dev_frame: None,
            #[cfg(feature = "dev")]
            overlay: None,
            overload: None,
            pad: self.pad.take(),
            loading: None,
            held: false,
        };
        Ok(Unseen {
            world,
            clock: Duration::ZERO,
            extent,
        })
    }
}

impl Unseen {
    /// Come to this moment of the screen's clock, and do all that a picture does but draw it.
    #[expect(clippy::cast_precision_loss, reason = "picture dimensions fit a float")]
    pub(in crate::game::play) fn picture(&mut self, now: Duration) -> Result<(), FrameError> {
        self.world.advance(now)?;
        let alpha = self.world.presentation_alpha_at(Duration::ZERO);
        let dt = now.saturating_sub(self.clock).as_secs_f32();
        self.clock = now;
        let mut game = self.world.game.borrow_mut();
        let extent = self.extent.map(|axis| axis as f32);
        game.draw_sample(dt, Some(alpha), Some(extent))
            .map_err(|error| FrameError::Scene(error.to_string()))?;
        #[cfg(feature = "ui")]
        if let Some(interface) = &self.world.interface {
            // What the player's keys and mouse reach is where it was laid out.
            let mut interface = interface.borrow_mut();
            interface.enlarge(&game);
            let draft = game.screen.interface.borrow();
            drop(interface.paint(self.extent, &draft.draft, None, |_| {}));
        }
        game.screen().__picture_submitted();
        #[cfg(feature = "ui")]
        if let Some(interface) = &self.world.interface {
            let focus = game.screen.interface.borrow().focus;
            interface.borrow_mut().submitted(focus, now);
        }
        Ok(())
    }

    /// The last committed tick.
    pub(in crate::game::play) fn tick(&self) -> u64 {
        self.world.game.borrow_mut().committed_tick()
    }

    /// Whether the recording that plays the game has ended.
    pub(in crate::game::play) fn is_over(&self) -> bool {
        self.world.game.borrow_mut().replay_finished
    }

    pub(in crate::game::play) fn world(&self) -> &World {
        &self.world
    }
}

impl World {
    /// Write what a player would have heard of this run.
    pub(in crate::game::play) fn write_heard(&self, file: &Path) -> crate::Result {
        let heard = self.game.borrow_mut().hear_last(f64::INFINITY);
        let heard = heard.ok_or_else(|| {
            crate::Error::invalid("listen", "this game has no cooked sounds or music to hear")
        })?;
        heard.save(file)
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use std::time::Duration;

    use super::Hosted;
    use crate::{game::assets::Assets, prelude::*};

    #[test]
    fn the_ticks_go_on_after_a_saved_change_however_long_the_game_ran() {
        let game = Game::new("Long").scene(|_: &mut Scene| {}).test();
        let hosted = Hosted::new(game.expect("a game"), Assets::default(), None).expect("a host");
        let mut unseen = hosted.unseen([640, 360]).expect("a run");
        let play = |unseen: &mut super::Unseen, pictures: std::ops::Range<u32>| {
            let before = unseen.tick();
            for picture in pictures {
                let now = Duration::from_micros(16_667) * picture;
                unseen.picture(now).expect("a picture");
            }
            unseen.tick() - before
        };
        assert_eq!(play(&mut unseen, 0..200), 199);
        unseen
            .world
            .renew_clock()
            .expect("the next program's clock");
        assert_eq!(play(&mut unseen, 200..300), 99);
        // The pause is taken by one more tick.
        unseen.world.game.borrow_mut().pause();
        assert_eq!(play(&mut unseen, 300..302), 1);
        unseen
            .world
            .renew_clock()
            .expect("the next program's clock");
        assert_eq!(play(&mut unseen, 302..400), 0);
    }
}
