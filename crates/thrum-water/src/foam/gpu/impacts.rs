//! A burst belongs to one admitted impact. Transport can hold a tick
//! or re-sample its windows while contacts keep arriving from the wake.
//! Stage the same bounded batch for both foam and airborne water.

use super::{IMPACT_LIMIT, Settings};
use thrum_water_model::Impulse;

#[derive(Clone, Copy, Default)]
struct Strike {
    shape: [f32; 4],
    salt: f32,
    tick: u64,
}

#[derive(Default, Clone)]
pub(super) struct Impacts {
    hits: [Strike; IMPACT_LIMIT],
    len: usize,
    next_slot: usize,
    pub(super) dropped: u64,
}

impl Impacts {
    /// Called only on a recording. The committed queue is immutable
    /// until submission, so a failed submission cannot eat a burst.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the 16-bit seed is exact and the column uses f32 metres"
    )]
    pub(super) fn stage(&mut self, previous: &Self, reset: bool, hits: &[Impulse]) {
        self.len = if reset { 0 } else { previous.len };
        self.next_slot = if reset { 0 } else { previous.next_slot };
        self.dropped = previous.dropped;
        self.hits[..self.len].copy_from_slice(&previous.hits[..self.len]);
        let take = hits.len().min(IMPACT_LIMIT - self.len);
        self.dropped = self.dropped.saturating_add((hits.len() - take) as u64);
        for hit in &hits[..take] {
            let [x, z] = hit.place.map(|v| v as f32);
            self.hits[self.len] = Strike {
                shape: [x, z, hit.radius as f32, hit.vertical as f32],
                salt: (hit.id & 65535) as f32,
                tick: hit.tick,
            };
            self.len += 1;
        }
    }

    /// The launch stamp keeps the age of an event on a held tick.
    /// Advance the ring once per hit, even for simultaneous events.
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded ages and the 16 slots fit f32"
    )]
    pub(super) fn release(
        &mut self,
        settings: &mut Settings,
        tick: u64,
        seconds: f32,
        dt: f32,
    ) -> usize {
        for (i, strike) in self.hits[..self.len].iter().enumerate() {
            settings.strikes[i] = strike.shape;
            let age = tick.saturating_sub(strike.tick) as f32 * dt;
            settings.release[i] = [seconds - age, strike.salt, self.next_slot as f32, 0.0];
            self.next_slot = (self.next_slot + 1) % IMPACT_LIMIT;
        }
        settings.hold[3] = self.len as f32;
        std::mem::take(&mut self.len)
    }
}
