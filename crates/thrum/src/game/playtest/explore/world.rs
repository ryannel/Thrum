//! A world kept whole in memory, and put back in any game of the same rules.

use thrum_core::sim::{RuntimeCapture, RuntimeHistory};

use crate::{
    Error, Result,
    game::TestGame,
    runtime::{Operation, State},
};

/// Everything the rules can read at one tick. It holds nothing of the game that made it, so a game
/// of the same rules on another thread can play on from it.
pub(super) struct World {
    capture: RuntimeCapture,
    state: State,
}

impl World {
    pub(super) fn tick(&self) -> u64 {
        self.capture.tick()
    }

    /// The memory its components take. What the resources hold is small beside it.
    pub(super) fn bytes(&self) -> usize {
        self.capture.reserved_bytes()
    }
}

impl TestGame {
    pub(super) fn keep_world(&self) -> World {
        World {
            capture: self.runtime.capture(),
            state: self.authority.state.clone(),
        }
    }

    /// Go on from a world that was kept, as if play had led there. This is
    /// [`rewind`](Self::rewind) to a tick that need not be of this game's own past, and lets go of
    /// the same things.
    pub(super) fn put_back(&mut self, world: &World) -> Result {
        self.runtime
            .restore_published_twin(&world.capture)
            .map_err(|why| Error::invalid("kept world", why.to_string()))?;
        self.authority.state.clone_from(&world.state);
        *self.authority.operation.get_mut().expect("operation") = Operation::Tick;
        self.runtime
            .publish_initial(&mut self.authority, &mut self.candidate);
        self.history = RuntimeHistory::new(&self.runtime, &self.authority, self.history_ticks);
        self.candidate
            .discard_levels_before(self.history.oldest_tick());
        self.pending_commands.clear();
        self.storage.rewind(&self.authority.state, world.tick())?;
        self.restore = None;
        self.recording = None;
        self.recorded_file = None;
        self.screen.requested_restore.get_mut().take();
        self.screen.outbox.get_mut().clear();
        self.screen.reset_pose_cuts();
        self.screen.drop_kicks();
        self.authority.events.clear();
        if let Some(events) = &mut self.frames_events {
            *events = crate::frame::events::EventRing::default();
            let none = events.counts_through(None);
            for callback in self.frames.iter_mut().flatten() {
                callback.rewind(world.tick(), &none, true);
            }
        }
        self.inputs.roster.clear();
        self.inputs.pause.clear();
        self.inputs.scene = None;
        self.inputs.settings.clear();
        *self.screen.requested_scene.get_mut() = None;
        // The next scene may have the number of the last, and its screen starts anew.
        self.input_scene = None;
        self.hold_on();
        self.settle_seats();
        self.sync_input_state();
        Ok(())
    }

    /// Hold what the last tick was given, as a test that goes on from it would. Every attempt begins
    /// so, and so does its part of a play that goes the whole way again.
    pub(super) fn hold_on(&mut self) {
        self.sampler.resume(&self.authority.state.input);
    }
}
