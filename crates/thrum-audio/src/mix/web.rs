//! Worklet queue and epoch boundary. The native pull remains the only rendering path.

use std::num::NonZeroUsize;

use super::{Command, Mix, snapshot::Snapshot};
use crate::{PlayNumber, Record};

pub(super) struct PlayObservation {
    number: PlayNumber,
    pub(crate) sample: Option<(u64, f32, Option<NonZeroUsize>)>,
}

impl PlayObservation {
    pub(super) fn record(
        &mut self,
        number: PlayNumber,
        frame: u64,
        pitch: f32,
        limit: Option<NonZeroUsize>,
    ) {
        if self.number == number {
            self.sample = Some((frame, pitch, limit));
        }
    }
}

impl Mix {
    pub(crate) fn web_observe(&mut self, number: PlayNumber) {
        self.web_observation = Some(PlayObservation {
            number,
            sample: None,
        });
    }

    pub(crate) fn web_observed(&self) -> Option<(u64, f32, Option<NonZeroUsize>)> {
        self.web_observation.as_ref()?.sample
    }

    pub(crate) fn web_pending(&self) -> usize {
        self.commands.slots()
    }

    pub(crate) fn web_peek(&self) -> Option<&Command> {
        self.commands.peek().ok()
    }

    pub(crate) fn web_pop(&mut self) -> Option<Command> {
        self.commands.pop().ok()
    }

    pub(crate) fn web_snapshot(&mut self) -> &Snapshot {
        let reader = self
            .state_reader
            .as_mut()
            .expect("page owns the subscriber");
        reader.refresh();
        reader.current()
    }

    pub(crate) fn web_start(&mut self, epoch: u64, snapshot: &mut Snapshot) {
        debug_assert!(!self.record.pulling);
        self.record.epoch = epoch;
        self.record.pulling = true;
        self.restore_state(Some(snapshot));
    }

    pub(crate) fn web_stop(&mut self, epoch: u64) {
        self.stop_pulling();
        self.record.epoch = epoch;
        // Plays delivered after the stop message are drained on the next message or pull.
        self.apply_waiting();
        self.publish();
    }

    pub(crate) fn web_record(&self) -> Record {
        self.record
    }
}
