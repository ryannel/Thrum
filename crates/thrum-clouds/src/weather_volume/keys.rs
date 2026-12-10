//! Stage a weather snapshot without changing the pair visible to readers.
use crate::RowStamp;
use thrum_render::contribution::{EffectState, EffectStep, EffectTime};

pub(super) const KEY_COUNT: usize = 3;

pub(super) type PartWrites = [Option<RowStamp>; KEY_COUNT];

#[derive(Clone, Copy, Debug)]
struct Staging {
    slot: usize,
    filled: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Keys {
    pub(super) shown: u64,
    reset: u64,
    stamps: [RowStamp; KEY_COUNT],
    pub(super) pair: [usize; 2],
    staging: Option<Staging>,
}

impl Keys {
    pub(super) fn published(self) -> [RowStamp; 2] {
        self.pair.map(|slot| self.stamps[slot])
    }

    pub(super) fn blend(self) -> f32 {
        let [older, newer] = self.published().map(|stamp| stamp.tick);
        if older == newer {
            return 0.0;
        }
        let elapsed = self.shown.saturating_sub(older).min(newer - older);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "normalized interpolation weight"
        )]
        let weight = (elapsed as f64 / (newer - older) as f64) as f32;
        weight
    }

    pub(super) fn stamp(self, part: usize, slot: usize) -> Option<RowStamp> {
        let staged = self
            .staging
            .is_some_and(|key| key.slot == slot && part < key.filled);
        (self.pair.contains(&slot) || staged).then_some(self.stamps[slot])
    }

    /// Every stamp held in a slot: the published pair and the staged key.
    pub(super) fn held(self) -> [Option<RowStamp>; KEY_COUNT] {
        std::array::from_fn(|slot| {
            (self.pair.contains(&slot) || self.staging.is_some_and(|key| key.slot == slot))
                .then_some(self.stamps[slot])
        })
    }

    fn stage(&mut self, stamp: RowStamp) {
        let slot = (0..KEY_COUNT)
            .find(|slot| !self.pair.contains(slot))
            .expect("two published slots leave one to fill");
        self.stamps[slot] = stamp;
        self.staging = Some(Staging { slot, filled: 0 });
    }

    fn publish(&mut self, slot: usize) {
        self.pair = [self.pair[1], slot];
        self.staging = None;
    }
}

pub(super) struct Schedule {
    clock: EffectState,
    delay: u32,
    submitted: Option<Keys>,
    recording: Option<Keys>,
    writes: Vec<PartWrites>,
    reset: bool,
}

impl Schedule {
    pub(super) fn new(delay: u32, part_count: u32) -> Self {
        Self {
            clock: EffectState::new(0),
            delay,
            submitted: None,
            recording: None,
            writes: vec![[None; KEY_COUNT]; part_count as usize],
            reset: false,
        }
    }

    pub(super) fn rebuild(&mut self, generation: u64, epoch: u64) {
        self.clock.rebuild(generation, epoch);
    }

    pub(super) fn invalidate(&mut self) {
        self.clock.invalidate();
    }

    pub(super) fn begin(&mut self, time: EffectTime, stamp: RowStamp) {
        self.recording = None;
        self.writes.fill([None; KEY_COUNT]);
        self.reset = false;
        match self.clock.begin(time, u64::from(self.delay), [0; 2]) {
            EffectStep::Keep => {}
            EffectStep::Reset => {
                self.recording = Some(Keys {
                    reset: stamp.tick,
                    shown: stamp.tick,
                    stamps: [stamp; KEY_COUNT],
                    pair: [0, 1],
                    staging: None,
                });
                self.reset = true;
                self.writes.fill([Some(stamp), None, None]);
            }
            EffectStep::Advance { .. } => {
                let spacing = u64::from(self.delay / 2);
                let mut keys = self.submitted.expect("an advance follows a reset");
                keys.shown = stamp
                    .tick
                    .saturating_sub(u64::from(self.delay))
                    .max(keys.reset);

                let missed_endpoint = keys.shown > keys.published()[1].tick;
                self.fill_due(&mut keys, stamp.tick, spacing, missed_endpoint);
                let newer = keys.published()[1];
                if keys.staging.is_none() && stamp.tick - newer.tick >= spacing {
                    keys.stage(stamp);
                    // A hitch can already have passed the last endpoint.
                    if keys.shown > newer.tick {
                        self.fill_due(&mut keys, stamp.tick, spacing, true);
                    }
                }
                self.recording = Some(keys);
            }
        }
    }

    fn fill_due(&mut self, keys: &mut Keys, tick: u64, spacing: u64, finish: bool) {
        let Some(staging) = &mut keys.staging else {
            return;
        };
        let stamp = keys.stamps[staging.slot];
        let elapsed = if finish {
            spacing
        } else {
            (tick - stamp.tick).min(spacing)
        };
        let count = self.writes.len() as u64;
        let due = usize::try_from(elapsed * count / spacing).expect("no more than all parts");
        for part in &mut self.writes[staging.filled..due] {
            part[staging.slot] = Some(stamp);
        }
        staging.filled = due;
        let slot = staging.slot;
        if due == self.writes.len() && keys.shown >= keys.stamps[keys.pair[1]].tick {
            keys.publish(slot);
        }
    }

    pub(super) fn recording(&self) -> Option<(&Keys, &[PartWrites], bool)> {
        Some((self.recording.as_ref()?, &self.writes, self.reset))
    }

    pub(super) fn submitted(&mut self) {
        self.clock.submitted();
        if let Some(keys) = self.recording.take() {
            self.submitted = Some(keys);
        }
    }

    pub(super) fn dropped_ticks(&self) -> u64 {
        self.clock.dropped_ticks()
    }

    pub(super) fn committed(&self) -> Option<&Keys> {
        self.submitted.as_ref()
    }
}
