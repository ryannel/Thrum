//! The volume clock is independent of weather speed and of the map's row age.
use crate::RowStamp;
use thrum_render::contribution::{EffectState, EffectStep, EffectTime};

#[derive(Clone, Copy, Debug)]
pub(super) struct PartKeys {
    pub(super) stamps: [RowStamp; 2],
    pub(super) newer: usize,
}

impl PartKeys {
    pub(super) fn blend(self, shown: u64) -> f32 {
        let older = self.stamps[1 - self.newer].tick;
        let newer = self.stamps[self.newer].tick;
        if older == newer {
            return 0.0;
        }
        let elapsed = shown.saturating_sub(older).min(newer - older);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "normalized interpolation weight"
        )]
        let weight = (elapsed as f64 / (newer - older) as f64) as f32;
        weight
    }
}

#[derive(Clone, Debug)]
struct Keys {
    reset: u64,
    shown: u64,
    parts: Vec<PartKeys>,
}

type Recording<'a> = (u64, &'a [PartKeys], &'a [[bool; 2]]);

pub(super) struct Schedule {
    clock: EffectState,
    interval: u32,
    submitted: Option<Keys>,
    recording: Option<Keys>,
    writes: Vec<[bool; 2]>,
}

impl Schedule {
    pub(super) fn new(interval: u32, part_count: u32) -> Self {
        Self {
            interval,
            clock: EffectState::new(0),
            submitted: None,
            recording: None,
            writes: vec![[false; 2]; part_count as usize],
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
        self.writes.fill([false; 2]);
        let interval = u64::from(self.interval);
        match self.clock.begin(time, interval, [0; 2]) {
            EffectStep::Keep => {}
            EffectStep::Reset => {
                let keys = PartKeys {
                    stamps: [stamp; 2],
                    newer: 1,
                };
                self.recording = Some(Keys {
                    reset: stamp.tick,
                    shown: stamp.tick,
                    parts: vec![keys; self.writes.len()],
                });
                self.writes.fill([true; 2]);
            }
            EffectStep::Advance { ticks, dropped } => {
                let mut keys = self.submitted.clone().expect("an advance follows a reset");
                keys.shown = stamp.tick.saturating_sub(interval).max(keys.reset);
                let crossed = (ticks + dropped).min(interval);
                let part_count = keys.parts.len() as u64;
                for (part, (keys, writes)) in
                    keys.parts.iter_mut().zip(&mut self.writes).enumerate()
                {
                    let turn = (part as u64 * interval / part_count + 1) % interval;
                    let since_turn = (stamp.tick % interval + interval - turn) % interval;
                    if since_turn < crossed {
                        keys.newer = 1 - keys.newer;
                        keys.stamps[keys.newer] = stamp;
                        writes[keys.newer] = true;
                    }
                }
                self.recording = Some(keys);
            }
        }
    }

    pub(super) fn recording(&self) -> Option<Recording<'_>> {
        self.recording
            .as_ref()
            .map(|keys| (keys.shown, keys.parts.as_slice(), self.writes.as_slice()))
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

    pub(super) fn committed(&self) -> Option<(u64, &[PartKeys])> {
        self.submitted
            .as_ref()
            .map(|keys| (keys.shown, keys.parts.as_slice()))
    }
}
