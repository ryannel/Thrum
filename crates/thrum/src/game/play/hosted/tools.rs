//! What the host does for the tools that are attached: it hears them between pictures, and says
//! when it owes them another one.

#[cfg(target_os = "macos")]
use std::time::Duration;

use thrum_render::runtime::FrameError;

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
use super::World;
use super::{DevFrames, SceneState, TestGame, loading::Loading, overlay::Overlay};

/// Send the picture that is ready, answer what can be answered now, and note the picture that is
/// asked for next.
pub(super) fn hear(
    frames: &DevFrames,
    overlay: Option<&Overlay>,
    loading: Option<&SceneState<Loading>>,
    game: &mut TestGame,
) -> Result<(), FrameError> {
    let mut pictures = frames.pictures.lock().expect("dev pictures");
    pictures.publish(game);
    game.__dev_pump();
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    game.cut_after_unseen_ticks()
        .map_err(|error| FrameError::World(error.to_string()))?;
    // The picture is taken of the first frame that draws what it should show.
    let drawn = overlay
        .map_or(Ok(true), |overlay| overlay.begin(game))
        .map_err(|error| FrameError::World(error.to_string()))?;
    let missing = loading.map(SceneState::borrow_mut);
    let missing = missing.filter(|loading| loading.waits());
    let link = game.dev_link.as_ref().filter(|_| drawn);
    let request = link.and_then(|link| {
        // The frame after this one is the one that is taken.
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        if link.settling > 2 || link.walking && link.picture_steps > 2 {
            return None;
        }
        // The frame of a new mark is where the last picture had the thing.
        if link.pointing.unplaced() {
            return None;
        }
        link.picture
    });
    pictures.ask(request, missing.map(|loading| loading.missing()));
    if pictures.request.is_none() {
        pictures.endpoints.clear();
    }
    // With the picture itself, whose frame may be the next to be drawn.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    if let Some(link) = &mut game.dev_link {
        frames
            .costs
            .lock()
            .expect("frame costs")
            .hear(&mut link.costs);
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
impl World {
    pub(super) fn publish_picture(&self, game: &mut TestGame) {
        if let Some(frames) = &self.dev_frames {
            frames.pictures.lock().expect("dev pictures").publish(game);
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl World {
    /// Hand the page what is ready to send, and answer at once each request it brought that needs
    /// no frame.
    pub(in crate::game::play) fn exchange_dev(&self, input: &str) -> String {
        let mut game = self.game.borrow_mut();
        self.publish_picture(&mut game);
        let Some(link) = &mut game.dev_link else {
            return String::new();
        };
        link.browser_receive(input);
        if !input.is_empty()
            && let Some(frames) = &self.dev_frames
        {
            // The request that failed waits still, and stops the next frame, which says why.
            drop(hear(
                frames,
                self.overlay.as_ref(),
                self.loading.as_ref(),
                &mut game,
            ));
        }
        let link = game.dev_link.as_mut();
        link.map_or_default(|link| link.browser_send())
    }
}

#[cfg(target_os = "macos")]
impl World {
    pub(in crate::game::play) fn dev_attached(&self) -> bool {
        self.game.borrow_mut().dev_link.is_some()
    }

    /// How large the tools want the pictures.
    pub(in crate::game::play) fn wished_extent(&self) -> Option<[u32; 2]> {
        let game = self.game.borrow_mut();
        game.dev_link.as_ref()?.offscreen_extent
    }

    /// Send the picture that is ready.
    pub(in crate::game::play) fn send_picture(&self) {
        self.publish_picture(&mut self.game.borrow_mut());
    }

    /// Wait at most `interval` for a request, and answer it if it needs no frame. Returns whether
    /// one came.
    pub(in crate::game::play) fn hear_tools(&self, interval: Duration) -> Result<bool, FrameError> {
        let mut game = self.game.borrow_mut();
        let Some(link) = &game.dev_link else {
            return Ok(false);
        };
        let heard = link
            .wait_for_input(interval)
            .map_err(|error| FrameError::World(error.to_string()))?;
        if heard && let Some(frames) = &self.dev_frames {
            hear(
                frames,
                self.overlay.as_ref(),
                self.loading.as_ref(),
                &mut game,
            )?;
        }
        Ok(heard)
    }

    /// Whether a tool's request waits for a frame, though the clock stands.
    pub(in crate::game::play) fn tool_waits(&self) -> bool {
        let game = self.game.borrow_mut();
        let link = game.dev_link.as_ref();
        link.is_some_and(|link| link.waits_for_a_frame())
    }

    /// Whether another thread still works for a tool, whose answer the next frames give.
    pub(in crate::game::play) fn tool_works(&self) -> bool {
        let game = self.game.borrow_mut();
        let link = game.dev_link.as_ref();
        link.is_some_and(|link| link.pending_engine_shaders.is_some())
    }

    /// Whether the next frame only builds a picture up, so that it can be prepared while the graphics
    /// chip still draws the last one.
    pub(in crate::game::play) fn builds_up(&self) -> bool {
        let game = self.game.borrow_mut();
        let link = game.dev_link.as_ref();
        link.is_some_and(|link| link.still_builds_up())
    }

    /// The pixel an agent asked about since the last look.
    pub(in crate::game::play) fn asked_pixel(&self) -> Option<super::pixel::AskedPixel> {
        super::pixel::AskedPixel::of(&self.game)
    }
}
