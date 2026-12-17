//! Monotonically non-decreasing day clock in world state, supporting dynamic rate changes and
//! exact arithmetic lookup of the first tick reaching a target moment.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};

use crate::{NpcError, n};

/// One constant-rate segment of a [`DayClock`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct ClockSegment {
    start_tick: u64,
    start_moment: Number,
    rate: Number,
}

impl StateEncode for ClockSegment {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.start_tick.encode(digest);
        self.start_moment.encode(digest);
        self.rate.encode(digest);
    }

    fn is_finite(&self) -> bool {
        self.start_moment.is_finite() && self.rate.is_finite()
    }
}

impl StateDecode for ClockSegment {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let start_tick = u64::decode(reader)?;
        let start_moment = Number::decode(reader)?;
        let rate = Number::decode(reader)?;
        Ok(Self {
            start_tick,
            start_moment,
            rate,
        })
    }
}

/// Convert a non-negative `u64` tick delta into a [`Number`].
pub(crate) fn num_u64(value: u64) -> Number {
    if let Ok(v) = i32::try_from(value) {
        return n(v);
    }
    let hi = value >> 20;
    let lo = value & ((1 << 20) - 1);
    let hi_n = n(i32::try_from(hi).unwrap_or(i32::MAX));
    let lo_n = n(lo as i32);
    hi_n * n(1 << 20) + lo_n
}

/// The host's day clock: a count in world state that only rises, at a rate a rule may change.
///
/// Waits until a moment of the day clock compare against [`DayClock::moment`]. Rate changes are
/// recorded as segments so dormant itineraries can find the exact first tick a moment was reached
/// by arithmetic without stepping tick by tick.
#[derive(Clone, Debug, PartialEq)]
pub struct DayClock {
    tick: u64,
    moment: Number,
    rate: Number,
    segments: Vec<ClockSegment>,
}

impl DayClock {
    /// Create a day clock starting at `start_moment` at tick 0, rising by `rate` per tick.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] when `start_moment` or `rate` is not finite, or `rate < 0`.
    pub fn new(start_moment: Number, rate: Number) -> Result<Self, NpcError> {
        if !start_moment.is_finite() || !rate.is_finite() || rate < Number::ZERO {
            return Err(NpcError::Tiers);
        }
        Ok(Self {
            tick: 0,
            moment: start_moment,
            rate,
            segments: vec![ClockSegment {
                start_tick: 0,
                start_moment,
                rate,
            }],
        })
    }

    /// Current moment of the day clock.
    pub const fn moment(&self) -> Number {
        self.moment
    }

    /// Current rise per tick.
    pub const fn rate(&self) -> Number {
        self.rate
    }

    /// Last tick to which the clock was advanced.
    pub const fn tick(&self) -> u64 {
        self.tick
    }

    /// Advance the clock to `tick`. If `tick <= self.tick`, this is a no-op.
    pub fn advance(&mut self, tick: u64) {
        if tick <= self.tick {
            return;
        }
        self.tick = tick;
        if let Some(seg) = self.segments.last() {
            self.moment =
                seg.start_moment + seg.rate * num_u64(tick.saturating_sub(seg.start_tick));
        }
    }

    /// Change the clock's rise per tick from `tick` onward. Advances to `tick` first if needed.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] when `rate` is not finite or negative.
    pub fn set_rate(&mut self, tick: u64, rate: Number) -> Result<(), NpcError> {
        if !rate.is_finite() || rate < Number::ZERO {
            return Err(NpcError::Tiers);
        }
        if tick > self.tick {
            self.advance(tick);
        }
        self.rate = rate;
        if let Some(last) = self.segments.last_mut()
            && last.start_tick == self.tick
        {
            last.start_moment = self.moment;
            last.rate = rate;
            return Ok(());
        }
        self.segments.push(ClockSegment {
            start_tick: self.tick,
            start_moment: self.moment,
            rate,
        });
        Ok(())
    }

    /// Whether the clock has reached or passed `target` at its current tick.
    pub fn reached(&self, target: Number) -> bool {
        self.moment >= target
    }

    /// The exact first tick on which the clock reached or passed `target`, or `None` if it has
    /// not yet reached `target`.
    pub fn first_tick_reaching(&self, target: Number) -> Option<u64> {
        if self.moment < target {
            return None;
        }
        for (i, seg) in self.segments.iter().enumerate() {
            if seg.start_moment >= target {
                return Some(seg.start_tick);
            }
            let end_tick = self
                .segments
                .get(i + 1)
                .map_or(self.tick, |next| next.start_tick);
            let end_moment = self
                .segments
                .get(i + 1)
                .map_or(self.moment, |next| next.start_moment);
            if end_moment < target {
                continue;
            }
            if seg.rate <= Number::ZERO {
                continue;
            }
            let span = end_tick.saturating_sub(seg.start_tick);
            let approx = ((target - seg.start_moment) / seg.rate).ceil();
            let mut dt = if approx <= Number::ZERO {
                0_u64
            } else {
                u64::try_from(approx.to_i32().max(0))
                    .unwrap_or(span)
                    .min(span)
            };
            while dt > 0 && seg.start_moment + seg.rate * num_u64(dt - 1) >= target {
                dt -= 1;
            }
            while dt < span && seg.start_moment + seg.rate * num_u64(dt) < target {
                dt += 1;
            }
            return Some(seg.start_tick + dt);
        }
        Some(self.tick)
    }
}

impl StateEncode for DayClock {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.tick.encode(digest);
        self.moment.encode(digest);
        self.rate.encode(digest);
        u32::try_from(self.segments.len())
            .unwrap_or(u32::MAX)
            .encode(digest);
        for seg in &self.segments {
            seg.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.moment.is_finite()
            && self.rate.is_finite()
            && self.segments.iter().all(StateEncode::is_finite)
    }
}

impl StateDecode for DayClock {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let tick = u64::decode(reader)?;
        let moment = Number::decode(reader)?;
        let rate = Number::decode(reader)?;
        let count = u32::decode(reader)? as usize;
        let mut segments = Vec::with_capacity(count);
        for _ in 0..count {
            segments.push(ClockSegment::decode(reader)?);
        }
        Ok(Self {
            tick,
            moment,
            rate,
            segments,
        })
    }
}
