//! What a scene had yet to tell when the world left it.
//!
//! A picture tells what a tick did once it shows the tick's end, and the picture after a scene change is
//! the new scene's. So the frame functions of the scene that was left read what they were on the way to,
//! as in a last picture of it that nobody sees: its sounds are heard and what it keeps on this screen is
//! kept, and what it drew goes with it.
use super::{TestGame, screen::finish_sound};
use crate::{
    Frame,
    frame::{FrameCallback, Picture, events::at_the_end, menu::Offered},
    runtime::Transition,
};

impl TestGame {
    /// Read the last events of a scene that this commit left, before the new one's are kept.
    pub(super) fn tell_the_scene_that_was_left(&mut self) {
        if !matches!(self.candidate.transition, Some(Transition::Scene(..))) {
            return;
        }
        let stepped = self.history.latest_tick() == self.runtime.tick()
            && self.history.committed_state().scene_entry == self.authority.state.scene_entry;
        let left = if stepped {
            self.history.previous_state()
        } else {
            // A change between ticks, which the history does not have yet.
            Some(self.history.committed_state())
        };
        let tick = self.runtime.tick().checked_sub(u64::from(stepped));
        let (Some(state), Some(tick), Some(events)) = (left, tick, &self.frames_events) else {
            return;
        };
        // A scene that no picture showed tells nobody anything.
        if self.shown_scene != Some(state.scene_entry) {
            return;
        }
        let through = at_the_end(tick);
        #[cfg(feature = "multiplayer")]
        let ahead = {
            let told = &mut self.screen.predicted_events;
            told.reach(through) || told.has_certain()
        };
        #[cfg(not(feature = "multiplayer"))]
        let ahead = false;
        let waits = |callback: &FrameCallback| {
            callback.reads_events && ahead || callback.waits_for(events, through)
        };
        let callbacks = &mut self.frames[state.scene];
        if !callbacks.iter().any(waits) {
            return;
        }
        let page = [self.runtime.latest(), self.runtime.previous()]
            .into_iter()
            .flatten()
            .find(|page| page.id().tick == tick);
        let Some(page) = page else {
            return;
        };
        let rate = self.authority.program.rate();
        let tick = state.shown_tick(tick, rate);
        let alpha = state.way_through(1.0);
        let picture = Picture {
            world: state,
            confirmed: None,
            names: self.authority.program.names(),
            events,
            reached: through,
            frame: Frame::sample(tick, alpha, false, self.screen.seconds, 0.0),
            runtime: &self.runtime,
            page: &page,
            alpha,
            saves: (
                &self.storage,
                &self.authority.program.content,
                &self.authority.program.prefabs,
            ),
            offered: Offered {
                local: &self.local_settings,
                shared: &self.shared_settings,
                world_is_theirs: false,
            },
        };
        let screen = &mut self.screen;
        // Where the game goes from here, and whether it waits, is no longer this scene's to ask.
        let pause = screen.requested_pause.take();
        let restore = screen.requested_restore.get_mut().take();
        // What the player pressed since is for the new scene's first picture.
        let pressed = screen.input.put_presses_by();
        let interface = screen.interface.get_mut();
        interface.activation = None;
        interface.edits.clear();
        let has_menu = callbacks.iter().any(FrameCallback::is_menu);
        let waiting = callbacks.iter_mut().filter(|callback| waits(callback));
        let told = screen.call(waiting, has_menu, picture);
        screen.input.give_presses_back(pressed);
        screen.requested_pause.set(pause);
        screen.requested_restore.replace(restore);
        if let Err(fault) = told {
            screen.diagnostics.push(fault.to_string());
        }
        finish_sound(
            screen,
            state,
            &self.runtime,
            &page,
            Some(events),
            [alpha, 0.0],
            self.hosted,
        );
    }
}
