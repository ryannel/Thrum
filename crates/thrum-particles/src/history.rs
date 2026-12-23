use crate::{
    Birth, Kind,
    ring::{Record, Ring},
};
use glam::{Vec2, Vec3};
use std::fmt;
use thrum_render::{
    contribution::{EffectState, EffectStep, EffectTime},
    extract::SourceTick,
};

/// An immutable view of the committed records, independent of the view or
/// cadence. A discarded draw can request the same tick again.
pub trait Source: Send {
    /// Post this tick's records, in stable order, from the publication window.
    fn births(&self, tick: SourceTick, out: &mut Emitter<'_>);

    /// Scene wind at birth. Horizontal metres per second in X,Z order.
    fn wind(&self, _tick: SourceTick, _position: Vec3) -> Vec2 {
        Vec2::ZERO
    }
}

/// A declaration that cannot be prepared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Invalid capacity, motion range or optical properties, by kind index.
    InvalidKind(usize),
    /// The fixed slots for this kind cannot be addressed or allocated.
    Capacity(usize),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKind(id) => write!(f, "invalid particle kind {id}"),
            Self::Capacity(id) => write!(f, "particle kind {id} exceeds birth ring capacity"),
        }
    }
}

impl std::error::Error for Error {}

/// Cumulative record counts since the last submitted reset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Whole births accepted into their kinds' rings.
    pub accepted: u64,
    /// Births refused for lack of particle slots.
    pub full: u64,
    /// Births refused because the record, kind index or wind is invalid.
    pub invalid: u64,
}

/// Writes only to the current tick's tentative tail.
pub struct Emitter<'a> {
    source: &'a dyn Source,
    tick: SourceTick,
    rings: &'a mut [Ring],
    status: &'a mut Status,
}

impl Emitter<'_> {
    /// Post one complete record. An invalid or over-capacity birth has no
    /// effect on the existing particles, or on its cause in the world.
    pub fn post(&mut self, birth: Birth) -> bool {
        let Some(ring) = self.rings.get_mut(birth.kind).filter(|_| birth.valid()) else {
            self.status.invalid = self.status.invalid.saturating_add(1);
            return false;
        };
        if !ring.fits(birth.count) {
            self.status.full = self.status.full.saturating_add(1);
            return false;
        }
        let wind = self.source.wind(self.tick, birth.position);
        if !(wind * ring.kind.wind.max()).is_finite() {
            self.status.invalid = self.status.invalid.saturating_add(1);
            return false;
        }
        ring.push(Record {
            tick: self.tick.tick,
            birth,
            wind,
        });
        self.status.accepted = self.status.accepted.saturating_add(1);
        true
    }
}

/// Per-kind records owned by submission. The effect clock selects the tick
/// range and handles epoch, timeline and backward time discontinuities.
pub struct History {
    pub(crate) rings: Vec<Ring>,
    clock: EffectState,
    generation: Option<u64>,
    pending: Option<(u64, Status)>,
    status: Status,
    maximum_lifetime: f32,
}

impl History {
    /// Reserve bounded storage for all kinds. An empty list draws nothing.
    ///
    /// # Errors
    /// Names the first invalid kind or capacity that does not fit.
    pub fn new(kinds: &[Kind]) -> Result<Self, Error> {
        let mut rings = Vec::with_capacity(kinds.len());
        let mut capacity = 0u32;
        let mut maximum_lifetime = 0.0_f32;
        for (i, &kind) in kinds.iter().enumerate() {
            if !kind.valid() {
                return Err(Error::InvalidKind(i));
            }
            // Bound two endpoints, their sum and the circular write offset.
            capacity = capacity
                .checked_add(kind.capacity)
                .filter(|&n| n <= u32::MAX / 4)
                .ok_or(Error::Capacity(i))?;
            rings.push(Ring::new(kind).map_err(|_| Error::Capacity(i))?);
            maximum_lifetime = maximum_lifetime.max(kind.lifetime.max());
        }
        Ok(Self {
            rings,
            clock: EffectState::new(0),
            generation: None,
            pending: None,
            status: Status::default(),
            maximum_lifetime,
        })
    }

    /// The status of the last submitted frame.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Submitted records of one kind in birth order. Includes the preceding
    /// endpoint for a draw between ticks.
    pub fn held(&self, kind: usize) -> impl Iterator<Item = &Record> {
        self.rings.get(kind).into_iter().flat_map(Ring::held)
    }

    /// The tentative draw, also in birth order. This never publishes a birth.
    pub fn staged(&self, kind: usize) -> impl Iterator<Item = &Record> {
        self.rings.get(kind).into_iter().flat_map(Ring::records)
    }

    /// Prepare a draw from the last submission, replacing any abandoned one.
    /// The oldest useful input is a full lifetime before the earlier endpoint.
    pub fn begin(&mut self, generation: u64, time: EffectTime, source: &dyn Source) {
        let dt = time.tick_duration.as_secs_f32();
        let limit = publication_ticks(self.maximum_lifetime, dt);
        let step = self.clock.begin(time, limit, [0; 2]);
        let reset =
            !time.capture && (self.generation != Some(generation) || step == EffectStep::Reset);
        for ring in &mut self.rings {
            ring.begin(reset);
        }
        self.pending = None;
        if time.capture {
            return;
        }
        let mut status = if reset {
            Status::default()
        } else {
            self.status
        };
        if !reset && let EffectStep::Advance { ticks, .. } = step {
            for number in time.tick - ticks + 1..=time.tick {
                for ring in &mut self.rings {
                    ring.advance(number, dt, number == time.tick);
                }
                let tick = SourceTick {
                    epoch: time.epoch,
                    timeline: time.timeline,
                    tick: number,
                };
                source.births(
                    tick,
                    &mut Emitter {
                        source,
                        tick,
                        rings: &mut self.rings,
                        status: &mut status,
                    },
                );
            }
        }
        self.pending = Some((generation, status));
    }

    /// Publish once, only when the encoder holding this draw was submitted.
    pub fn submitted(&mut self) {
        self.clock.submitted();
        if let Some((generation, status)) = self.pending.take() {
            for ring in &mut self.rings {
                ring.submitted();
            }
            self.status = status;
            self.generation = Some(generation);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "positive fixed timestep and validated lifetimes, rounded out to full ticks"
)]
fn publication_ticks(lifetime: f32, dt: f32) -> u64 {
    ((lifetime / dt).ceil() as u64).saturating_add(1)
}
