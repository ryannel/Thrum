use crate::{Frame, Key, PointerCapture, Result, Seconds, Tick, TickNumber, frame::EventRing};

use super::TestGame;

#[derive(Clone, Copy)]
pub(super) struct SceneView {
    pub(super) camera: crate::Camera2d,
    pub(super) background: crate::Color,
    pub(super) context: crate::InputContext,
}

impl TestGame {
    pub(super) fn sync_input_state(&mut self) {
        let state = &self.authority.state;
        self.screen.input.paused(state.paused());
        let scene = (state.scene, state.scene_entered);
        if self.input_scene != Some(scene) {
            let context = self.views[state.scene].context;
            self.screen.set_value(context);
            self.screen.input.context(context);
            self.input_scene = Some(scene);
        }
    }

    /// Get the first player's screen in this test.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().advance(seconds(0.02)).unwrap();
    /// ```
    pub fn screen(&mut self) -> TestScreen<'_> {
        TestScreen(self)
    }

    pub(super) fn capture_request(&self) -> Option<PointerCapture> {
        self.screen.input.request(self.wants_pointer())
    }

    pub(super) fn wants_pointer(&self) -> bool {
        let scene = self.authority.state.scene;
        self.screen.wants_capture(
            &self.frames[scene],
            self.authority.state.input.capture_bindings(),
        )
    }

    pub(super) fn draw(&mut self, dt: f32) -> Result {
        if !self.publish_screen_page() {
            return Err(crate::Error::invalid(
                "screen",
                "no current publication is available",
            ));
        }
        self.draw_sample(dt, None)
    }

    pub(super) fn publish_screen_page(&mut self) -> bool {
        self.runtime
            .publish_current_if_available(&mut self.authority, &mut self.candidate)
    }

    pub(super) fn draw_sample(&mut self, dt: f32, sample_alpha: Option<f32>) -> Result {
        let state = &self.authority.state;
        let world = self.runtime.read();
        let screen = &mut self.screen;
        screen
            .looks
            .get_mut()
            .dressing
            .retain(|entity, _| world.handle(entity.stable()).is_some());
        let scene = (state.scene, state.scene_entered);
        if self.shown_scene != Some(scene) {
            let view = self.views[state.scene];
            screen.set_value(view.camera);
            self.shown_scene = Some(scene);
        }
        let page = self.runtime.latest().expect("published SDK world");
        let committed = page.id().tick;
        if screen.last_page != Some((page.id(), page.timeline())) {
            screen.since_tick = 0.0;
        }
        screen.since_tick += dt;
        screen.seconds += dt;
        let rate = self.authority.program.rate();
        let tick = Tick {
            number: TickNumber(state.tick_number(committed)),
            rate,
            scene_entered: TickNumber(state.scene_entered),
            phase_time: state.phase_clock.time(rate),
        };
        let adjacent = !state.paused() && page.previous_id().is_some();
        let alpha =
            sample_alpha.unwrap_or_else(|| (screen.since_tick / tick.dt().float()).clamp(0.0, 1.0));
        let frame = Frame::sample(tick, alpha, adjacent, screen.seconds, dt);
        let empty = EventRing::default();
        screen.draw(
            &mut self.frames[state.scene],
            state,
            self.frames_events.as_ref().unwrap_or(&empty),
            committed,
            frame,
            &page,
            alpha,
        )?;
        if let Some(pause) = screen.requested_pause.take() {
            self.inputs.pause = Some(pause);
            screen.input.paused(pause);
        }
        Ok(())
    }
}

/// The local screen of a windowless game.
///
/// ```
/// use thrum::prelude::*;
/// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
/// let _screen = game.screen();
/// ```
pub struct TestScreen<'t>(&'t mut TestGame);

impl TestScreen<'_> {
    /// Offer a physical key transition to the screen.
    ///
    /// ```
    /// use thrum::{Game, Key, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().key(Key::D, true);
    /// ```
    pub fn key(&mut self, key: Key, pressed: bool) {
        self.0.screen.input.key(key, pressed);
    }

    /// Sample relative pointer motion.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().move_pointer(5.0, 0.0);
    /// ```
    pub fn move_pointer(&mut self, dx: f32, dy: f32) {
        self.0.screen.input.pointer([dx, dy], dx);
    }

    /// Inspect the requested capture transition.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.screen().pointer_capture(), None);
    /// ```
    pub fn pointer_capture(&mut self) -> Option<PointerCapture> {
        self.0.capture_request()
    }

    /// Report a platform capture transition to the screen.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pointer_captured(true);
    /// ```
    pub fn pointer_captured(&mut self, captured: bool) {
        self.0.screen.input.captured(captured);
    }

    /// Offer a pointer click, with the option for the platform to capture on that gesture.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pointer_click(true);
    /// ```
    pub fn pointer_click(&mut self, gesture_capture: bool) {
        if gesture_capture && self.0.capture_request() == Some(PointerCapture::Acquire) {
            self.0.screen.input.captured(true);
        } else {
            self.key(Key::MouseLeft, true);
            self.key(Key::MouseLeft, false);
        }
    }

    /// Read the places where a burst is visible in this picture.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().bursts().is_empty());
    /// ```
    pub fn bursts(&self) -> Vec<crate::Vec2> {
        self.0
            .screen
            .looks
            .borrow()
            .bursts
            .iter()
            .map(|burst| burst.position)
            .collect()
    }

    /// Read the picture-only tint and elapsed clip time for this entity.
    ///
    /// ```
    /// fn shown(screen: &thrum::TestScreen<'_>, entity: thrum::Entity) {
    ///     let _ = screen.__sprite_dressing(entity);
    /// }
    /// ```
    #[doc(hidden)]
    pub fn __sprite_dressing(&self, entity: crate::Entity) -> (Option<crate::Color>, Option<f32>) {
        let looks = self.0.screen.looks.borrow();
        let dressing = looks.dressing.get(&entity);
        (
            dressing.and_then(|value| value.tint),
            dressing
                .and_then(|value| value.playing)
                .map(|playing| self.0.screen.seconds - playing.since),
        )
    }

    /// Record that the picture was submitted.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().__picture_submitted();
    /// ```
    #[doc(hidden)]
    pub fn __picture_submitted(&mut self) {
        let screen = &mut self.0.screen;
        screen.looks.get_mut().submitted(screen.seconds);
    }

    /// Draw a picture at the given interval on the screen's own clock.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().advance(seconds(0.1)).unwrap();
    /// ```
    ///
    /// # Errors
    /// A frame parameter could not be read.
    pub fn advance(&mut self, time: Seconds) -> Result {
        self.0.draw(time.num().float())
    }
}
