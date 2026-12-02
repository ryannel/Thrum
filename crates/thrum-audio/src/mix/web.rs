//! Worklet queue and epoch boundary. The native pull remains the only rendering path.

use std::num::NonZeroUsize;

use super::{Command, Mix, music::checkpoint::MusicCheckpoint, snapshot::Snapshot};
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

    pub(crate) fn web_release_snapshot_music(&mut self) {
        if let Some(reader) = self.state_reader.as_mut() {
            reader.current().music = None;
        }
    }

    pub(crate) fn web_start(&mut self, epoch: u64, snapshot: &mut Snapshot, phases: &[(u64, f64)]) {
        debug_assert!(!self.record.pulling);
        self.record.epoch = epoch;
        self.record.pulling = true;
        self.restore_state(Some(snapshot));
        if !phases.is_empty() {
            for voice in self.emitters.slots.iter_mut().flatten() {
                if let Some(id) = voice.emitter
                    && let Ok(index) = phases.binary_search_by_key(&id, |&(id, _)| id)
                {
                    voice.web_restore_position(phases[index].1);
                }
            }
        }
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

    pub(crate) fn web_seed_record(&mut self, mut record: Record) {
        record.voices = 0;
        self.record = record;
    }

    pub(crate) fn web_music_checkpoint(&self) -> MusicCheckpoint {
        self.music.checkpoint()
    }

    pub(crate) fn web_emitter_sources(&self) -> impl Iterator<Item = (u64, f64, usize)> + '_ {
        self.emitters.slots.iter().flatten().filter_map(|voice| {
            let (phase, key) = voice.web_source();
            voice.emitter.map(|id| (id, phase, key))
        })
    }

    pub(crate) fn web_restore_music(&mut self, checkpoint: MusicCheckpoint) {
        self.music
            .restore(checkpoint, self.record.music_underrun_frames);
        self.resume.restart(self.config.ramp_frames);
    }
}
