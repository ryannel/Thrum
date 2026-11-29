//! The page keeps the normal handle, with a consumer that forwards commands to the worklet.

use std::sync::atomic::Ordering;

use super::Handle;
use crate::{Error, Fate, Mix, MusicId, Outcome, Record, SoundId, mix::Command};

impl Handle {
    pub(crate) fn web_begin_music(&mut self, id: MusicId, first_piece: &[u8]) -> Result<(), Error> {
        let index = id.index();
        if index >= self.config.sounds || self.tracks.get(id).is_some() {
            return Err(Error::UnknownMusic);
        }
        let (track, next) = Self::music_transfer(first_piece)?;
        self.tracks.insert(id, track)?;
        self.track_progress
            .resize(self.track_progress.len().max(index + 1), 0);
        self.track_progress[index] = next;
        Ok(())
    }

    pub(crate) fn web_credit(&mut self, outstanding: usize) {
        self.web_outstanding = outstanding;
    }

    pub(crate) fn web_sound_capacity(&self) -> usize {
        self.samples.capacity()
    }

    pub(crate) fn web_sound_slot(&self, sound: SoundId) -> Option<usize> {
        self.sample_index(sound)
    }

    pub(crate) fn web_sound_pinned(&self, slot: usize) -> bool {
        self.samples.is_pinned(slot)
    }

    pub(crate) fn web_received(&self, outcome: Outcome) {
        let serial = self.transport.serial.fetch_add(1, Ordering::SeqCst);
        self.transport.outcomes.push(serial, outcome);
    }

    pub(crate) fn web_publish_record(&mut self, record: &Record) {
        self.web_outcomes_lost = record.outcomes_lost;
        self.transport.stats.publish(record);
    }

    pub(crate) fn web_start(&self, epoch: u64) {
        self.transport.begin_start();
        assert!(self.transport.try_start(epoch, self.state_revision));
    }

    pub(crate) fn web_stop(&mut self, mix: &mut Mix, epoch: u64) {
        self.transport.stop(epoch);
        while let Some(command) = mix.web_pop() {
            if let Command::Play(_, outcome, _) = command {
                self.finish_local(outcome, Fate::Interrupted);
            }
        }
    }

    pub(crate) fn web_expire(&mut self, outcome: Outcome) {
        self.finish_local(outcome, Fate::Interrupted);
    }

    pub(crate) fn web_enqueue(&mut self, command: Command) {
        assert!(self.send(command), "the sender reserved a command slot");
    }
}
