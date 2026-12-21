//! The page keeps the normal handle, with a consumer that forwards commands to the worklet.

use std::sync::atomic::Ordering;

use super::Handle;
use crate::{Fate, Mix, MusicId, Outcome, Record, SoundId, mix::Command};

impl Handle {
    pub(crate) fn web_music_version(&self, id: MusicId) -> Option<(u32, usize, usize)> {
        let slot = self.track_slot(id).ok()?;
        let track = self.tracks.get(slot);
        Some((track.key, slot, track.data.layout().header_bytes()))
    }

    pub(crate) fn web_music_pinned(&self, slot: usize, key: u32) -> bool {
        self.tracks.is_pinned(slot) && self.tracks.get(slot).key == key
    }

    pub(crate) fn web_progressive_advance(&self, id: MusicId, consumed: usize) {
        if let Ok(slot) = self.track_slot(id)
            && let crate::tracks::Data::Progressive(queue) = &self.tracks.get(slot).data
        {
            queue.advance_head_to(consumed);
        }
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
            if let Command::Play(_, outcome, _, _, _) = command {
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
