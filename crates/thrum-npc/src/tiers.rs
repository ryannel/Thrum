//! Simulation level of detail (mechanism 6): tiers, hysteresis, game limits, day clock,
//! arithmetic itineraries, coarse dormant grid, and per-tier kernel counts.

mod clock;
mod grid;
mod itinerary;

pub use clock::DayClock;
pub use grid::DormantGrid;
pub use itinerary::{
    Itinerary, ItineraryCursor, ItineraryStop, ItineraryWait, evaluate_itinerary,
    step_itinerary_one_tick,
};

use thrum_core::{
    profile::{Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader},
    sim::Executor,
};
use thrum_sim3d::Vector3;

use crate::{Cadence, Choice, Entity, NpcError, n};

/// Simulation level-of-detail tier, ordered from nearest/fullest to farthest/cheapest.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Tier {
    /// Every tick: steering, avoidance, senses, routines and choice at their full cadence.
    #[default]
    Full = 0,
    /// Staggered steering, routines and choice; fewer neighbours; longer sense interval.
    Reduced = 1,
    /// No avoidance; short neighbour list for keep-apart; wanted velocity held between long
    /// intervals; staggered routines and choice.
    Far = 2,
    /// Out of the collider index and neighbour lists; no kernel runs; keeps held spots; place
    /// follows its itinerary by arithmetic.
    Dormant = 3,
}

impl Tier {
    /// All four tiers in order from nearest to farthest.
    pub const ALL: [Self; 4] = [Self::Full, Self::Reduced, Self::Far, Self::Dormant];

    /// Index into a `[T; 4]` per-tier array.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Plain name of the tier.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Reduced => "Reduced",
            Self::Far => "Far",
            Self::Dormant => "Dormant",
        }
    }

    /// Decode from a `u8` tag.
    pub const fn from_u8(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Full),
            1 => Some(Self::Reduced),
            2 => Some(Self::Far),
            3 => Some(Self::Dormant),
            _ => None,
        }
    }
}

impl StateEncode for Tier {
    fn encode(&self, digest: &mut Digest<'_>) {
        (*self as u8).encode(digest);
    }
}

impl StateDecode for Tier {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Self::from_u8(u8::decode(reader)?).ok_or(StateDecodeError::Invalid)
    }
}

/// Game settings for simulation level of detail: radii, hysteresis, enabled tiers, per-tier
/// intervals and neighbour limits, wake hold duration, and dormant grid cell size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TierConfig {
    /// Distance within which a character is in [`Tier::Full`].
    pub full_radius: Number,
    /// Distance within which a character is in [`Tier::Reduced`].
    pub reduced_radius: Number,
    /// Distance within which a character is in [`Tier::Far`]; beyond is [`Tier::Dormant`].
    pub far_radius: Number,
    /// Margin a character must cross past a radius to change tier.
    pub hysteresis: Number,
    /// Which tiers are enabled, indexed by [`Tier::index`].
    pub enabled: [bool; 4],
    /// Steering, scoring and routine step interval in [`Tier::Reduced`].
    pub reduced_interval: u32,
    /// Maximum neighbours gathered in [`Tier::Reduced`].
    pub reduced_neighbours: usize,
    /// Sense interval in [`Tier::Reduced`].
    pub reduced_sense_interval: u32,
    /// Steering, scoring and routine step interval in [`Tier::Far`].
    pub far_interval: u32,
    /// Short neighbour list count in [`Tier::Far`] (used for keep-apart).
    pub far_neighbours: usize,
    /// Sense interval in [`Tier::Far`].
    pub far_sense_interval: u32,
    /// Itinerary evaluation interval in [`Tier::Dormant`].
    pub dormant_interval: u32,
    /// Ticks a Dormant character woken by noise or a rule stays out of Dormant beyond `far_radius`.
    pub wake_hold: u64,
    /// Coarse grid cell size for Dormant characters.
    pub dormant_cell_size: Number,
    /// Event number passed to [`Choice::think_now`] when a character wakes from Dormant.
    pub wake_event: u16,
}

impl TierConfig {
    /// Create a tier configuration with all four tiers enabled and sensible defaults.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] when any radius or hysteresis is negative or not finite, or radii do
    /// not rise (`full_radius <= reduced_radius <= far_radius`).
    pub fn new(
        full_radius: Number,
        reduced_radius: Number,
        far_radius: Number,
        hysteresis: Number,
    ) -> Result<Self, NpcError> {
        let cfg = Self {
            full_radius,
            reduced_radius,
            far_radius,
            hysteresis,
            enabled: [true; 4],
            reduced_interval: 4,
            reduced_neighbours: 4,
            reduced_sense_interval: 8,
            far_interval: 12,
            far_neighbours: 2,
            far_sense_interval: 24,
            dormant_interval: 30,
            wake_hold: 60,
            dormant_cell_size: n(20),
            wake_event: 0,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Set which tiers are enabled, indexed by [`Tier::index`].
    ///
    /// # Errors
    /// [`NpcError::Tiers`] if all four tiers are disabled.
    pub fn with_enabled(mut self, enabled: [bool; 4]) -> Result<Self, NpcError> {
        self.enabled = enabled;
        self.validate()?;
        Ok(self)
    }

    /// Disable a single tier.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] if disabling `tier` leaves no enabled tier.
    pub fn without_tier(mut self, tier: Tier) -> Result<Self, NpcError> {
        self.enabled[tier.index()] = false;
        self.validate()?;
        Ok(self)
    }

    /// Leave out every tier except [`Tier::Full`].
    #[must_use]
    pub const fn only_full(mut self) -> Self {
        self.enabled = [true, false, false, false];
        self
    }

    /// Configure [`Tier::Reduced`] intervals and neighbour cap.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] if `interval` or `sense_interval` is zero.
    pub fn with_reduced(
        mut self,
        interval: u32,
        neighbours: usize,
        sense_interval: u32,
    ) -> Result<Self, NpcError> {
        self.reduced_interval = interval;
        self.reduced_neighbours = neighbours;
        self.reduced_sense_interval = sense_interval;
        self.validate()?;
        Ok(self)
    }

    /// Configure [`Tier::Far`] intervals and short neighbour cap.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] if `interval` or `sense_interval` is zero.
    pub fn with_far(
        mut self,
        interval: u32,
        neighbours: usize,
        sense_interval: u32,
    ) -> Result<Self, NpcError> {
        self.far_interval = interval;
        self.far_neighbours = neighbours;
        self.far_sense_interval = sense_interval;
        self.validate()?;
        Ok(self)
    }

    /// Configure [`Tier::Dormant`] itinerary interval and coarse grid cell size.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] if `interval` is zero or `cell_size <= 0` or not finite.
    pub fn with_dormant(mut self, interval: u32, cell_size: Number) -> Result<Self, NpcError> {
        self.dormant_interval = interval;
        self.dormant_cell_size = cell_size;
        self.validate()?;
        Ok(self)
    }

    /// Set how many ticks a Dormant character woken by noise or a rule stays out of Dormant.
    #[must_use]
    pub const fn with_wake_hold(mut self, ticks: u64) -> Self {
        self.wake_hold = ticks;
        self
    }

    /// Set the event number passed to [`Choice::think_now`] on waking.
    #[must_use]
    pub const fn with_wake_event(mut self, event: u16) -> Self {
        self.wake_event = event;
        self
    }

    pub(crate) fn validate(self) -> Result<(), NpcError> {
        if !self.full_radius.is_finite()
            || !self.reduced_radius.is_finite()
            || !self.far_radius.is_finite()
            || !self.hysteresis.is_finite()
            || !self.dormant_cell_size.is_finite()
            || self.full_radius < Number::ZERO
            || self.reduced_radius < self.full_radius
            || self.far_radius < self.reduced_radius
            || self.hysteresis < Number::ZERO
            || self.dormant_cell_size <= Number::ZERO
            || self.reduced_interval == 0
            || self.reduced_sense_interval == 0
            || self.far_interval == 0
            || self.far_sense_interval == 0
            || self.dormant_interval == 0
            || !self.enabled.iter().any(|&e| e)
        {
            return Err(NpcError::Tiers);
        }
        Ok(())
    }

    /// Outermost enabled tier (used when there is no point of interest or as outward fallback).
    pub fn outermost_enabled(&self) -> Tier {
        for &t in Tier::ALL.iter().rev() {
            if self.enabled[t.index()] {
                return t;
            }
        }
        Tier::Full
    }

    /// Farthest enabled non-Dormant tier (used for wake holds).
    pub fn farthest_awake_enabled(&self) -> Tier {
        for &t in &[Tier::Far, Tier::Reduced, Tier::Full] {
            if self.enabled[t.index()] {
                return t;
            }
        }
        self.outermost_enabled()
    }

    /// Map a raw tier to an enabled tier: if `raw` is left out, pick the next enabled tier outward,
    /// falling back to the outermost enabled tier if none further outward is enabled.
    pub fn resolve_enabled(&self, raw: Tier) -> Tier {
        for &t in &Tier::ALL[raw.index()..] {
            if self.enabled[t.index()] {
                return t;
            }
        }
        self.outermost_enabled()
    }

    /// Neighbour list cap for `tier`, capped by the group's declared `group_count`.
    pub fn neighbour_count(&self, tier: Tier, group_count: usize) -> usize {
        match tier {
            Tier::Full => group_count,
            Tier::Reduced => group_count.min(self.reduced_neighbours),
            Tier::Far => group_count.min(self.far_neighbours),
            Tier::Dormant => 0,
        }
    }

    /// Think cadence for `tier`, or `None` for Dormant.
    pub fn think_cadence(&self, tier: Tier, full_cadence: Cadence) -> Option<Cadence> {
        match tier {
            Tier::Full => Some(full_cadence),
            Tier::Reduced => Cadence::every(self.reduced_interval).ok(),
            Tier::Far => Cadence::every(self.far_interval).ok(),
            Tier::Dormant => None,
        }
    }

    /// Sense cadence for `tier`, or `None` for Dormant.
    pub fn sense_cadence(&self, tier: Tier, full_sense_cadence: Cadence) -> Option<Cadence> {
        match tier {
            Tier::Full => Some(full_sense_cadence),
            Tier::Reduced => Cadence::every(self.reduced_sense_interval).ok(),
            Tier::Far => Cadence::every(self.far_sense_interval).ok(),
            Tier::Dormant => None,
        }
    }

    /// Steering interval for `tier` (`1` for Full), or `None` for Dormant.
    pub const fn steer_interval(&self, tier: Tier) -> Option<u32> {
        match tier {
            Tier::Full => Some(1),
            Tier::Reduced => Some(self.reduced_interval),
            Tier::Far => Some(self.far_interval),
            Tier::Dormant => None,
        }
    }

    /// Routine act interval for `tier` (`1` for Full), or `None` for Dormant.
    pub const fn act_interval(&self, tier: Tier) -> Option<u32> {
        match tier {
            Tier::Full => Some(1),
            Tier::Reduced => Some(self.reduced_interval),
            Tier::Far => Some(self.far_interval),
            Tier::Dormant => None,
        }
    }

    /// Whether local avoidance runs for `tier` (`Full` and `Reduced` only; never `Far` or `Dormant`).
    pub const fn runs_avoidance(tier: Tier) -> bool {
        matches!(tier, Tier::Full | Tier::Reduced)
    }

    /// Whether steering runs on `tick` for a character with stagger `number` in `tier`.
    pub fn steer_due(&self, tier: Tier, number: u32, tick: u64) -> bool {
        match self.steer_interval(tier) {
            None => false,
            Some(1) => true,
            Some(every) => tick % u64::from(every) == u64::from(number % every),
        }
    }

    /// Whether a routine step runs on `tick` for a character with stagger `number` in `tier`.
    pub fn act_due(&self, tier: Tier, number: u32, tick: u64, woke_this_tick: bool) -> bool {
        match self.act_interval(tier) {
            None => false,
            Some(1) => true,
            Some(every) => woke_this_tick || tick % u64::from(every) == u64::from(number % every),
        }
    }

    fn radius(&self, tier: Tier) -> Number {
        match tier {
            Tier::Full => self.full_radius,
            Tier::Reduced => self.reduced_radius,
            Tier::Far | Tier::Dormant => self.far_radius,
        }
    }

    /// Raw distance-based tier without hysteresis (used on first initialization).
    fn raw_tier_initial(&self, dist: Number) -> Tier {
        if dist <= self.full_radius {
            Tier::Full
        } else if dist <= self.reduced_radius {
            Tier::Reduced
        } else if dist <= self.far_radius {
            Tier::Far
        } else {
            Tier::Dormant
        }
    }

    /// Distance-based tier with hysteresis relative to `current`.
    fn raw_tier_with_hysteresis(&self, current: Tier, dist: Number) -> Tier {
        let h = self.hysteresis;
        // Check inward transition (to a nearer tier): must cross below radius - h.
        for &candidate in &Tier::ALL[..current.index()] {
            let threshold = (self.radius(candidate) - h).max(Number::ZERO);
            if dist < threshold {
                return candidate;
            }
        }
        // Check outward transition (to a farther tier): must cross above radius + h.
        for &candidate in Tier::ALL[current.index() + 1..].iter().rev() {
            let prev = Tier::ALL[candidate.index() - 1];
            let threshold = self.radius(prev) + h;
            if dist > threshold {
                return candidate;
            }
        }
        current
    }
}

/// Kept-awake limit on a character: prevents it from falling farther than `farthest`, optionally
/// until a tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeepAwake {
    /// Farthest tier the character may fall to while this limit holds.
    pub farthest: Tier,
    /// Optional tick on which this limit ends (character takes distance's tier from `until`).
    pub until: Option<u64>,
}

fn encode_option<T: StateEncode>(opt: Option<&T>, digest: &mut Digest<'_>) {
    match opt {
        None => false.encode(digest),
        Some(v) => {
            true.encode(digest);
            v.encode(digest);
        }
    }
}

fn decode_option<T: StateDecode>(
    reader: &mut StateReader<'_>,
) -> Result<Option<T>, StateDecodeError> {
    if bool::decode(reader)? {
        Ok(Some(T::decode(reader)?))
    } else {
        Ok(None)
    }
}

impl StateEncode for KeepAwake {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.farthest.encode(digest);
        encode_option(self.until.as_ref(), digest);
    }
}

impl StateDecode for KeepAwake {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let farthest = Tier::decode(reader)?;
        let until = decode_option::<u64>(reader)?;
        Ok(Self { farthest, until })
    }
}

/// Made-dormant limit on a character: forces it to [`Tier::Dormant`] regardless of distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ForceDormant {
    /// Dormant until the simulation reaches this tick.
    Tick(u64),
    /// Dormant until the host's [`DayClock`] reaches this moment.
    Moment(Number),
    /// Dormant until woken by a rule or a waking noise.
    Woken,
}

impl ForceDormant {
    /// Whether this limit names a moment of the day clock.
    pub const fn uses_day_clock(self) -> bool {
        matches!(self, Self::Moment(_))
    }

    fn expired(self, tick: u64, day_clock: Option<&DayClock>) -> bool {
        match self {
            Self::Tick(until) => tick >= until,
            Self::Moment(target) => day_clock.is_some_and(|c| c.reached(target)),
            Self::Woken => false,
        }
    }
}

impl StateEncode for ForceDormant {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Tick(t) => {
                0_u8.encode(digest);
                t.encode(digest);
            }
            Self::Moment(m) => {
                1_u8.encode(digest);
                m.encode(digest);
            }
            Self::Woken => 2_u8.encode(digest),
        }
    }

    fn is_finite(&self) -> bool {
        match *self {
            Self::Moment(m) => m.is_finite(),
            _ => true,
        }
    }
}

impl StateDecode for ForceDormant {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Tick(u64::decode(reader)?)),
            1 => Ok(Self::Moment(Number::decode(reader)?)),
            2 => Ok(Self::Woken),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

/// Why a Dormant character woke up.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum WakeReason {
    /// A point of interest came within the outermost non-Dormant radius.
    PointOfInterest,
    /// A [`ForceDormant`] limit reached its tick or day-clock moment.
    LimitEnded,
    /// A game rule explicitly woke the character.
    Rule,
    /// A noise of a kind named as waking in the character's senses reached it.
    Noise,
}

/// Event emitted when a character enters or leaves [`Tier::Dormant`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TierEvent {
    /// The character fell into [`Tier::Dormant`] on this tick.
    FellDormant {
        /// The character.
        character: Entity,
        /// The tick it fell Dormant.
        tick: u64,
    },
    /// The character woke from [`Tier::Dormant`] on this tick.
    Woke {
        /// The character.
        character: Entity,
        /// The tick it woke.
        tick: u64,
        /// Where its itinerary puts it on this tick (or its last place if it had no itinerary).
        place: Vector3,
        /// Why it woke.
        reason: WakeReason,
    },
}

/// Place output by [`TierPass`] for a Dormant or waking character so the host can write its
/// transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DormantPlace {
    /// The character.
    pub character: Entity,
    /// Its evaluated itinerary position on this tick.
    pub place: Vector3,
}

/// Per-character world state for simulation level of detail.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TierState {
    tier: Tier,
    initialized: bool,
    keep_awake: Option<KeepAwake>,
    force_dormant: Option<ForceDormant>,
    itinerary: Option<Itinerary>,
    /// Whether `itinerary` was adopted from the host's remaining path rather than set by the game.
    itinerary_adopted: bool,
    itinerary_cursor: ItineraryCursor,
    /// Held wanted velocity reused between steering intervals in Reduced and Far tiers.
    pub held_velocity: Vector3,
    /// Held wanted facing reused between steering intervals in Reduced and Far tiers.
    pub held_facing: Vector3,
    /// True on the tick the character woke from Dormant (cleared at the next tier pass).
    pub woke_this_tick: bool,
}

impl TierState {
    /// Fresh tier state (uninitialized until the first [`TierPass::update`]).
    pub fn new() -> Self {
        Self::default()
    }

    /// Current tier.
    pub const fn tier(&self) -> Tier {
        self.tier
    }

    /// Current kept-awake limit, if any.
    pub const fn keep_awake_limit(&self) -> Option<KeepAwake> {
        self.keep_awake
    }

    /// Current made-dormant limit, if any.
    pub const fn force_dormant_limit(&self) -> Option<ForceDormant> {
        self.force_dormant
    }

    /// Keep the character at `farthest` or nearer, indefinitely or until `until`.
    pub fn keep_awake(&mut self, farthest: Tier, until: Option<u64>) {
        self.keep_awake = Some(KeepAwake { farthest, until });
    }

    /// Clear any kept-awake limit.
    pub fn clear_keep_awake(&mut self) {
        self.keep_awake = None;
    }

    /// Force the character into [`Tier::Dormant`] under `limit`.
    pub fn make_dormant(&mut self, limit: ForceDormant) {
        self.force_dormant = Some(limit);
    }

    /// Attach or replace the character's itinerary, starting from `position` on `tick`.
    pub fn set_itinerary(&mut self, itinerary: Itinerary, position: Vector3, tick: u64) {
        self.itinerary = Some(itinerary);
        self.itinerary_adopted = false;
        self.itinerary_cursor = ItineraryCursor::new(position, tick);
    }

    /// Remove the character's itinerary.
    pub fn clear_itinerary(&mut self) {
        self.itinerary = None;
        self.itinerary_adopted = false;
    }

    /// Whether the held itinerary was adopted from the host's remaining path when the character
    /// fell Dormant (it is dropped again when the character wakes).
    pub const fn itinerary_adopted(&self) -> bool {
        self.itinerary_adopted
    }

    /// Start the character's Dormant spell on `tick` from where it is now.
    ///
    /// An adopted route from an earlier spell is replaced by the host's current route, or dropped
    /// when the host gives none. A game itinerary keeps the stop it is heading for, but its cursor is
    /// re-anchored at `position` and `tick`, so the pass never resumes from a place the character
    /// left while it was awake.
    fn begin_dormant_spell(
        &mut self,
        position: Vector3,
        tick: u64,
        host_path: &[Vector3],
        path_speed: Number,
    ) {
        if self.itinerary.is_none() || self.itinerary_adopted {
            let adopted =
                (!host_path.is_empty() && path_speed > Number::ZERO && path_speed.is_finite())
                    .then(|| Itinerary::from_path(host_path, path_speed).ok())
                    .flatten();
            match adopted {
                Some(it) => {
                    self.set_itinerary(it, position, tick);
                    self.itinerary_adopted = true;
                }
                None => {
                    self.clear_itinerary();
                    self.itinerary_cursor = ItineraryCursor::new(position, tick);
                }
            }
            return;
        }
        let cursor = &mut self.itinerary_cursor;
        if cursor.waiting
            && let Some(stop) = self
                .itinerary
                .as_ref()
                .and_then(|it| it.stops.get(cursor.stop as usize))
            && stop.place != position
        {
            // It left the stop it was waiting at while awake: walk back to it and wait again.
            cursor.waiting = false;
            cursor.wait_remaining = 0;
        }
        cursor.position = position;
        cursor.last_tick = tick;
    }

    /// Drop an adopted route when the character wakes: awake, the host's own path owns movement.
    fn end_dormant_spell(&mut self) {
        if self.itinerary_adopted {
            self.clear_itinerary();
        }
    }

    /// Current itinerary, if any.
    pub fn itinerary(&self) -> Option<&Itinerary> {
        self.itinerary.as_ref()
    }

    /// Current itinerary cursor.
    pub const fn itinerary_cursor(&self) -> &ItineraryCursor {
        &self.itinerary_cursor
    }

    /// Whether the character has an itinerary attached.
    pub const fn has_itinerary(&self) -> bool {
        self.itinerary.is_some()
    }

    /// Evaluate the character's itinerary up to `tick`, returning its place (or `fallback` if it
    /// has no itinerary).
    pub fn evaluate_place(
        &mut self,
        tick: u64,
        dt: Number,
        day_clock: Option<&DayClock>,
        fallback: Vector3,
    ) -> Vector3 {
        if let Some(ref itinerary) = self.itinerary {
            evaluate_itinerary(itinerary, &mut self.itinerary_cursor, tick, dt, day_clock)
        } else {
            self.itinerary_cursor.position = fallback;
            self.itinerary_cursor.last_tick = tick;
            fallback
        }
    }

    /// Wake a Dormant character due to a rule or a waking noise: clears `force_dormant`, evaluates
    /// its itinerary to `time.tick`, applies `config.wake_hold`, transitions it out of Dormant,
    /// marks its choice to think now, and returns the [`TierEvent::Woke`] event.
    ///
    /// Returns `None` if the character is not currently Dormant.
    pub fn wake_now(
        &mut self,
        character: Entity,
        reason: WakeReason,
        time: TierTick<'_>,
        config: &TierConfig,
        fallback_position: Vector3,
        choice: Option<&mut Choice>,
    ) -> Option<TierEvent> {
        if self.tier != Tier::Dormant {
            return None;
        }
        self.force_dormant = None;
        let place = self.evaluate_place(time.tick, time.dt, time.day_clock, fallback_position);
        self.end_dormant_spell();
        let awake_tier = config.farthest_awake_enabled();
        self.tier = awake_tier;
        self.initialized = true;
        self.woke_this_tick = true;
        if config.wake_hold > 0 {
            let until = time.tick.saturating_add(config.wake_hold);
            // Preserve a stricter or longer existing keep_awake if present.
            let should_set = match self.keep_awake {
                None => true,
                Some(existing) => {
                    existing.farthest > awake_tier || existing.until.is_some_and(|u| u < until)
                }
            };
            if should_set {
                self.keep_awake = Some(KeepAwake {
                    farthest: awake_tier,
                    until: Some(until),
                });
            }
        }
        if let Some(ch) = choice {
            ch.think_now(config.wake_event);
        }
        Some(TierEvent::Woke {
            character,
            tick: time.tick,
            place,
            reason,
        })
    }

    /// Validate that no day-clock wait or limit is used without a clock.
    ///
    /// # Errors
    /// [`NpcError::MissingDayClock`] when `has_day_clock` is false and a moment wait/limit exists.
    pub fn validate_clock(&self, has_day_clock: bool) -> Result<(), NpcError> {
        if !has_day_clock {
            if self.force_dormant.is_some_and(ForceDormant::uses_day_clock) {
                return Err(NpcError::MissingDayClock);
            }
            if let Some(ref it) = self.itinerary {
                it.validate_clock(false)?;
            }
        }
        Ok(())
    }
}

impl StateEncode for TierState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.tier.encode(digest);
        self.initialized.encode(digest);
        encode_option(self.keep_awake.as_ref(), digest);
        encode_option(self.force_dormant.as_ref(), digest);
        encode_option(self.itinerary.as_ref(), digest);
        self.itinerary_adopted.encode(digest);
        self.itinerary_cursor.encode(digest);
        itinerary::encode_vec3(self.held_velocity, digest);
        itinerary::encode_vec3(self.held_facing, digest);
        self.woke_this_tick.encode(digest);
    }

    fn is_finite(&self) -> bool {
        self.force_dormant
            .is_none_or(|f| StateEncode::is_finite(&f))
            && self.itinerary.as_ref().is_none_or(StateEncode::is_finite)
            && self.itinerary_cursor.is_finite()
            && itinerary::vec3_is_finite(self.held_velocity)
            && itinerary::vec3_is_finite(self.held_facing)
    }
}

impl StateDecode for TierState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let tier = Tier::decode(reader)?;
        let initialized = bool::decode(reader)?;
        let keep_awake = decode_option::<KeepAwake>(reader)?;
        let force_dormant = decode_option::<ForceDormant>(reader)?;
        let itinerary = decode_option::<Itinerary>(reader)?;
        let itinerary_adopted = bool::decode(reader)?;
        let itinerary_cursor = ItineraryCursor::decode(reader)?;
        let held_velocity = itinerary::decode_vec3(reader)?;
        let held_facing = itinerary::decode_vec3(reader)?;
        let woke_this_tick = bool::decode(reader)?;
        Ok(Self {
            tier,
            initialized,
            keep_awake,
            force_dormant,
            itinerary,
            itinerary_adopted,
            itinerary_cursor,
            held_velocity,
            held_facing,
            woke_this_tick,
        })
    }
}

/// Per-tier work counts reported across a tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TierCounts {
    /// Characters in each tier this tick (`[Full, Reduced, Far, Dormant]`).
    pub characters: [u64; 4],
    /// Neighbour queries made in each tier.
    pub neighbours: [u64; 4],
    /// Sense evaluations run in each tier.
    pub senses: [u64; 4],
    /// Scoring evaluations run in each tier.
    pub think: [u64; 4],
    /// Routine step ticks run in each tier.
    pub act: [u64; 4],
    /// Steering evaluations run in each tier.
    pub steering: [u64; 4],
    /// Local avoidance solves run in each tier.
    pub avoidance: [u64; 4],
    /// Dormant itinerary updates evaluated in each tier.
    pub itinerary: [u64; 4],
}

impl TierCounts {
    /// Accumulate another [`TierCounts`] into this one.
    pub fn add_assign(&mut self, other: &Self) {
        for i in 0..4 {
            self.characters[i] += other.characters[i];
            self.neighbours[i] += other.neighbours[i];
            self.senses[i] += other.senses[i];
            self.think[i] += other.think[i];
            self.act[i] += other.act[i];
            self.steering[i] += other.steering[i];
            self.avoidance[i] += other.avoidance[i];
            self.itinerary[i] += other.itinerary[i];
        }
    }
}

/// Timing context for one tick of simulation level of detail.
#[derive(Clone, Copy, Debug)]
pub struct TierTick<'a> {
    /// Current committed tick.
    pub tick: u64,
    /// Tick duration in seconds.
    pub dt: Number,
    /// Optional host day clock.
    pub day_clock: Option<&'a DayClock>,
}

/// Read-only per-character input to [`TierPass::update`].
#[derive(Clone, Copy, Debug)]
pub struct TierInput<'a> {
    /// Character entity.
    pub entity: Entity,
    /// Committed position on this tick.
    pub position: Vector3,
    /// Stagger number (typically `choice.number` or `entity.0`).
    pub number: u32,
    /// Optional remaining path points (current corner + rest of route) given by the host, adopted
    /// as the itinerary when the character falls Dormant without a game itinerary. An adopted
    /// route lasts one Dormant spell: it is dropped on waking and replaced at the next fall.
    pub remaining_path: &'a [Vector3],
    /// Travel speed used if `remaining_path` is adopted as an itinerary.
    pub path_speed: Number,
}

#[derive(Default)]
struct TierRow {
    idx: usize,
    entity: Entity,
    position: Vector3,
    number: u32,
    state: TierState,
    adopted_path: Vec<Vector3>,
    path_speed: Number,
    event: Option<TierEvent>,
    dormant_place: Option<DormantPlace>,
    itinerary_evaluated: bool,
    woke: bool,
    error: Option<NpcError>,
}

/// Reusable pass state for simulation level of detail (pass 1 of [`crate::STANDARD_ORDER`]).
#[derive(Default)]
pub struct TierPass {
    rows: Vec<TierRow>,
    events: Vec<TierEvent>,
    dormant_places: Vec<DormantPlace>,
    dormant_grid: DormantGrid,
    counts: TierCounts,
}

impl TierPass {
    /// Update every character's tier in parallel, evaluate Dormant itineraries on their interval
    /// and on waking, emit Dormant/Wake events, mark waking characters to think now, and rebuild
    /// the coarse [`DormantGrid`].
    ///
    /// # Errors
    /// [`NpcError::Tiers`] if `config` or `dt` is invalid or slice lengths mismatch;
    /// [`NpcError::MissingDayClock`] if any character uses a day-clock wait/limit with
    /// `day_clock == None`.
    pub fn update(
        &mut self,
        config: &TierConfig,
        time: TierTick<'_>,
        pois: &[Vector3],
        inputs: &[TierInput<'_>],
        states: &mut [TierState],
        mut choices: Option<&mut [Choice]>,
        executor: Executor,
    ) -> Result<TierCounts, NpcError> {
        let TierTick {
            tick,
            dt,
            day_clock,
        } = time;
        config.validate()?;
        if !dt.is_finite() || dt <= Number::ZERO || inputs.len() != states.len() {
            return Err(NpcError::Tiers);
        }
        if let Some(ref ch) = choices
            && ch.len() != inputs.len()
        {
            return Err(NpcError::Tiers);
        }
        let has_clock = day_clock.is_some();
        for state in states.iter() {
            state.validate_clock(has_clock)?;
        }

        let n_chars = inputs.len();
        self.rows.truncate(n_chars);
        self.rows.resize_with(n_chars, TierRow::default);
        for (i, (row, (input, state))) in self
            .rows
            .iter_mut()
            .zip(inputs.iter().zip(states.iter_mut()))
            .enumerate()
        {
            row.idx = i;
            row.entity = input.entity;
            row.position = input.position;
            row.number = input.number;
            row.state = std::mem::take(state);
            row.adopted_path.clear();
            row.adopted_path.extend_from_slice(input.remaining_path);
            row.path_speed = input.path_speed;
            row.event = None;
            row.dormant_place = None;
            row.itinerary_evaluated = false;
            row.woke = false;
            row.error = None;
        }

        executor.for_each_query_row(&mut self.rows, |row| {
            eval_tier_row(row, config, tick, dt, day_clock, pois);
        });

        self.events.clear();
        self.dormant_places.clear();
        self.counts = TierCounts::default();

        let mut dormant_entries = Vec::new();
        let mut first_error = None;

        for row in &mut self.rows {
            if let Some(err) = row.error
                && first_error.is_none()
            {
                first_error = Some(err);
            }
            let tier = row.state.tier;
            self.counts.characters[tier.index()] += 1;
            if row.itinerary_evaluated {
                self.counts.itinerary[tier.index()] += 1;
            }
            if let Some(ev) = row.event {
                self.events.push(ev);
            }
            if let Some(dp) = row.dormant_place {
                self.dormant_places.push(dp);
            }
            if row.woke
                && let Some(ref mut ch) = choices
            {
                ch[row.idx].think_now(config.wake_event);
            }
            if tier == Tier::Dormant {
                let grid_pos = row.dormant_place.map_or(row.position, |dp| dp.place);
                dormant_entries.push((row.entity, grid_pos));
            }
            states[row.idx] = std::mem::take(&mut row.state);
        }

        if let Some(err) = first_error {
            return Err(err);
        }

        self.dormant_grid
            .rebuild(config.dormant_cell_size, dormant_entries);

        Ok(self.counts)
    }

    /// Events emitted during the last [`TierPass::update`] (in input / entity order).
    pub fn events(&self) -> &[TierEvent] {
        &self.events
    }

    /// Dormant and waking character places produced by the last [`TierPass::update`].
    pub fn dormant_places(&self) -> &[DormantPlace] {
        &self.dormant_places
    }

    /// Coarse spatial grid of currently Dormant characters.
    pub const fn dormant_grid(&self) -> &DormantGrid {
        &self.dormant_grid
    }

    /// Rebuild the dormant grid directly from current `(entity, position, tier)` slices (for
    /// example after a rule wakes a character outside `TierPass::update`).
    pub fn rebuild_dormant_grid(
        &mut self,
        cell_size: Number,
        dormant: impl IntoIterator<Item = (Entity, Vector3)>,
    ) {
        self.dormant_grid.rebuild(cell_size, dormant);
    }

    /// Per-tier counts from the last [`TierPass::update`].
    pub const fn counts(&self) -> TierCounts {
        self.counts
    }
}

fn nearest_poi_distance(pos: Vector3, pois: &[Vector3]) -> Option<Number> {
    let mut best_sq: Option<Number> = None;
    for &poi in pois {
        let d = pos - poi;
        let sq = d.dot(d);
        if best_sq.is_none_or(|b| sq < b) {
            best_sq = Some(sq);
        }
    }
    best_sq.map(Number::sqrt)
}

fn eval_tier_row(
    row: &mut TierRow,
    config: &TierConfig,
    tick: u64,
    dt: Number,
    day_clock: Option<&DayClock>,
    pois: &[Vector3],
) {
    let state = &mut row.state;
    let prev_tier = state.tier;
    let was_initialized = state.initialized;
    state.woke_this_tick = false;

    // 1. Expire keep_awake if its tick has arrived.
    if let Some(ka) = state.keep_awake
        && let Some(until) = ka.until
        && tick >= until
    {
        state.keep_awake = None;
    }

    // 2. Check force_dormant expiration.
    let mut limit_ended = false;
    if let Some(fd) = state.force_dormant
        && fd.expired(tick, day_clock)
    {
        state.force_dormant = None;
        limit_ended = true;
    }

    // 3. Determine new tier.
    let new_tier = if state.force_dormant.is_some() {
        Tier::Dormant
    } else {
        let dist_tier = match nearest_poi_distance(row.position, pois) {
            None => config.outermost_enabled(),
            Some(dist) => {
                let raw = if was_initialized {
                    config.raw_tier_with_hysteresis(prev_tier, dist)
                } else {
                    config.raw_tier_initial(dist)
                };
                config.resolve_enabled(raw)
            }
        };
        if let Some(ka) = state.keep_awake {
            let cap = config.resolve_enabled(ka.farthest);
            if dist_tier > cap { cap } else { dist_tier }
        } else {
            dist_tier
        }
    };

    state.tier = new_tier;
    state.initialized = true;

    // 4. Handle Dormant transitions and periodic itinerary updates.
    if new_tier == Tier::Dormant {
        if !was_initialized || prev_tier != Tier::Dormant {
            // Fell Dormant (or started Dormant): the spell starts from where it is now.
            state.begin_dormant_spell(row.position, tick, &row.adopted_path, row.path_speed);
            if was_initialized && prev_tier != Tier::Dormant {
                row.event = Some(TierEvent::FellDormant {
                    character: row.entity,
                    tick,
                });
            }
        } else if state.itinerary.is_some()
            && tick % u64::from(config.dormant_interval)
                == u64::from(row.number % config.dormant_interval)
        {
            let place = state.evaluate_place(tick, dt, day_clock, row.position);
            row.dormant_place = Some(DormantPlace {
                character: row.entity,
                place,
            });
            row.itinerary_evaluated = true;
        }
    } else if was_initialized && prev_tier == Tier::Dormant {
        // Woke from Dormant.
        let place = state.evaluate_place(tick, dt, day_clock, row.position);
        state.end_dormant_spell();
        let reason = if limit_ended {
            WakeReason::LimitEnded
        } else {
            WakeReason::PointOfInterest
        };
        state.woke_this_tick = true;
        row.woke = true;
        row.dormant_place = Some(DormantPlace {
            character: row.entity,
            place,
        });
        row.event = Some(TierEvent::Woke {
            character: row.entity,
            tick,
            place,
            reason,
        });
    }
}
