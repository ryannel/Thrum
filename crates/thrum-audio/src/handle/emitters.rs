use std::cmp::Ordering;

use crate::{EmitterId, Listener, SoundId, VoiceSettings, spatial};

pub(super) struct Emitter {
    pub(super) identity: EmitterId,
    pub(super) sound: SoundId,
    pub(super) settings: VoiceSettings,
    pub(super) priority: i32,
    pub(super) effective_pitch: f32,
    pub(super) phase: f64,
    pub(super) phase_frame: u64,
    pub(super) prev_position: Option<[f32; 3]>,
    pub(super) discontinuity: bool,
    pub(super) held: bool,
    pub(super) path: crate::rooms::Path,
    pub(super) revision: u64,
    slot: Option<usize>,
}

impl Emitter {
    pub(super) fn sync_phase(&mut self, mix_frames: u64, sound_frames: u32) {
        let elapsed = mix_frames.saturating_sub(self.phase_frame);
        self.phase_frame = mix_frames;
        if self.held || elapsed == 0 || sound_frames == 0 {
            return;
        }
        let length = f64::from(sound_frames);
        let next = self.phase + (elapsed as f64) * f64::from(self.effective_pitch);
        let mut wrapped = next - (next / length).floor() * length;
        if wrapped >= length {
            wrapped -= length;
        }
        if wrapped < 0.0 {
            wrapped = 0.0;
        }
        self.phase = wrapped;
    }
}

#[derive(Clone, Copy)]
struct Ranked {
    index: usize,
    priority: i32,
    loudness: f32,
    serial: u64,
}

fn loudest_first(a: &Ranked, b: &Ranked) -> Ordering {
    b.priority
        .cmp(&a.priority)
        .then_with(|| b.loudness.total_cmp(&a.loudness))
        .then(a.serial.cmp(&b.serial))
}

pub(super) struct Emitters {
    entries: Vec<Option<Emitter>>,
    free: Vec<usize>,
    slots: Vec<Option<usize>>,
    /// How many of the slots may hold a voice.
    limit: usize,
    pub(super) range_exits: Vec<Option<EmitterId>>,
    candidates: Vec<Ranked>,
    holders: Vec<Ranked>,
    vacancies: Vec<usize>,
    serial: u64,
    pub(super) count: usize,
    pub(super) eligible: usize,
}

impl Emitters {
    pub(super) fn new(slots: usize) -> Self {
        Self {
            entries: Vec::new(),
            free: Vec::new(),
            slots: vec![None; slots],
            limit: slots,
            range_exits: vec![None; slots],
            candidates: Vec::new(),
            holders: Vec::with_capacity(slots),
            vacancies: Vec::with_capacity(slots),
            serial: 0,
            count: 0,
            eligible: 0,
        }
    }

    pub(super) fn set_limit(&mut self, limit: usize) {
        self.limit = limit.min(self.slots.len());
        for slot in &mut self.slots[self.limit..] {
            if let Some(entry) = slot.take().and_then(|index| self.entries[index].as_mut()) {
                entry.slot = None;
            }
        }
    }

    pub(super) fn start(
        &mut self,
        sound: SoundId,
        settings: VoiceSettings,
        priority: i32,
        mix_frames: u64,
    ) -> EmitterId {
        let index = self.free.pop().unwrap_or(self.entries.len());
        if index == self.entries.len() {
            self.entries.push(None);
            self.free.reserve(self.entries.len() - self.free.len());
            self.candidates
                .reserve(self.entries.len() - self.candidates.len());
        }
        self.serial += 1;
        let identity = EmitterId(index, self.serial);
        self.entries[index] = Some(Emitter {
            identity,
            sound,
            settings,
            priority,
            effective_pitch: settings.pitch,
            phase: 0.0,
            phase_frame: mix_frames,
            prev_position: None,
            discontinuity: false,
            held: false,
            path: crate::rooms::Path::Dry,
            revision: 1,
            slot: None,
        });
        self.count += 1;
        identity
    }

    pub(super) fn get_mut(&mut self, identity: EmitterId) -> Option<&mut Emitter> {
        self.entries
            .get_mut(identity.0)?
            .as_mut()
            .filter(|e| e.identity == identity)
    }

    pub(super) fn get(&self, identity: EmitterId) -> Option<&Emitter> {
        self.entries
            .get(identity.0)?
            .as_ref()
            .filter(|e| e.identity == identity)
    }

    pub(super) fn end(&mut self, identity: EmitterId) -> bool {
        if self.get(identity).is_none() {
            return false;
        }
        self.remove(identity.0);
        true
    }

    pub(super) fn remove_sound(&mut self, sound: SoundId) {
        for index in 0..self.entries.len() {
            if self.entries[index]
                .as_ref()
                .is_some_and(|entry| entry.sound == sound)
            {
                self.remove(index);
            }
        }
    }

    fn remove(&mut self, index: usize) {
        let entry = self.entries[index].take().expect("removed a live emitter");
        if let Some(slot) = entry.slot {
            self.slots[slot] = None;
        }
        self.free.push(index);
        self.count -= 1;
    }

    pub(super) fn get_slot(&self, slot: usize) -> Option<&Emitter> {
        self.entries[self.slots[slot]?].as_ref()
    }

    pub(super) fn voiced(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub(super) fn update_motion(
        &mut self,
        listener_pos: [f32; 3],
        prev_listener_pos: Option<[f32; 3]>,
        listener_discontinuity: bool,
        dt: f32,
        sound_speed: Option<f32>,
        crowd: bool,
        mix_frames: u64,
        mut sound_frames: impl FnMut(SoundId) -> u32,
    ) {
        for entry in self.entries.iter_mut().flatten() {
            if let Some(place) = entry.settings.place {
                let next_pitch = if listener_discontinuity || entry.discontinuity {
                    entry.settings.pitch
                } else if let (Some(prev_l), Some(prev_s), Some(c)) =
                    (prev_listener_pos, entry.prev_position, sound_speed)
                {
                    spatial::doppler_pitch(
                        entry.settings.pitch,
                        c,
                        dt,
                        prev_s,
                        place.position,
                        prev_l,
                        listener_pos,
                    )
                } else {
                    entry.settings.pitch
                };
                if next_pitch.to_bits() != entry.effective_pitch.to_bits() {
                    if crowd {
                        entry.sync_phase(mix_frames, sound_frames(entry.sound));
                    }
                    entry.effective_pitch = next_pitch;
                    entry.revision += 1;
                }
                entry.prev_position = Some(place.position);
                entry.discontinuity = false;
            } else {
                if entry.effective_pitch.to_bits() != entry.settings.pitch.to_bits() {
                    if crowd {
                        entry.sync_phase(mix_frames, sound_frames(entry.sound));
                    }
                    entry.effective_pitch = entry.settings.pitch;
                    entry.revision += 1;
                }
                entry.prev_position = None;
                entry.discontinuity = false;
            }
        }
    }

    pub(super) fn update(
        &mut self,
        listener: Listener,
        margin: f32,
        crowd: bool,
        mix_frames: u64,
        mut sound_frames: impl FnMut(SoundId) -> u32,
    ) {
        self.candidates.clear();
        self.holders.clear();
        self.eligible = 0;
        // Step 1: release ineligible holders while collecting the ranks of eligible emitters.
        for (index, entry) in self.entries.iter_mut().enumerate() {
            let Some(entry) = entry else { continue };
            if let Some(loudness) = spatial::loudness(entry.settings, listener) {
                // A loop turned all the way down keeps a voice nobody else wants, and asks for none.
                self.eligible += usize::from(loudness > 0.0);
                let rank = Ranked {
                    index,
                    priority: if crowd { entry.priority } else { 0 },
                    loudness,
                    serial: entry.identity.1,
                };
                if entry.slot.is_some() {
                    self.holders.push(rank);
                } else {
                    self.candidates.push(rank);
                }
            } else if let Some(slot) = entry.slot.take() {
                if crowd {
                    entry.sync_phase(mix_frames, sound_frames(entry.sound));
                }
                self.range_exits[slot].get_or_insert(entry.identity);
                self.slots[slot] = None;
            }
        }
        let count = self.candidates.len().min(self.limit);
        if count == 0 {
            return;
        }
        if count < self.candidates.len() {
            self.candidates.select_nth_unstable_by(count, loudest_first);
        }
        self.candidates[..count].sort_unstable_by(loudest_first);
        self.vacancies.clear();
        self.vacancies.extend(
            self.slots[..self.limit]
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| slot.is_none().then_some(i)),
        );

        // Step 2: the remaining candidates rank below every newly admitted holder.
        let fill = count.min(self.vacancies.len());
        for i in 0..fill {
            let index = self.candidates[i].index;
            if crowd && let Some(entry) = self.entries[index].as_mut() {
                entry.sync_phase(mix_frames, sound_frames(entry.sound));
            }
            self.assign(self.vacancies[i], index);
        }

        // Step 3: only original holders can lose a slot. Every evicted holder was quieter
        // than all remaining holders, so cannot be the next successful challenger.
        self.holders.sort_unstable_by(|a, b| loudest_first(b, a));
        for i in 0..(count - fill).min(self.holders.len()) {
            let candidate = self.candidates[fill + i];
            let holder = self.holders[i];
            let beats = if crowd && candidate.priority != holder.priority {
                candidate.priority > holder.priority
            } else {
                candidate.loudness > holder.loudness * (1.0 + margin)
            };
            if !beats {
                break;
            }
            let holder_entry = self.entries[holder.index]
                .as_mut()
                .expect("ranked a live holder");
            if crowd {
                holder_entry.sync_phase(mix_frames, sound_frames(holder_entry.sound));
            }
            let slot = holder_entry.slot.take().expect("ranked a voiced emitter");
            if crowd && let Some(entry) = self.entries[candidate.index].as_mut() {
                entry.sync_phase(mix_frames, sound_frames(entry.sound));
            }
            self.assign(slot, candidate.index);
        }
    }

    fn assign(&mut self, slot: usize, index: usize) {
        self.slots[slot] = Some(index);
        self.entries[index]
            .as_mut()
            .expect("ranked a live emitter")
            .slot = Some(slot);
    }
}
