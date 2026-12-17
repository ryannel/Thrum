//! Dormant itineraries: authored points with waits, evaluated by arithmetic rather than stepping.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{NpcError, unit};

use super::clock::{DayClock, num_u64};

/// How long a character waits at one stop of an [`Itinerary`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ItineraryWait {
    /// Continue immediately to the next stop.
    #[default]
    None,
    /// Wait for a fixed count of ticks.
    Ticks(u64),
    /// Wait until the simulation reaches at least this tick.
    UntilTick(u64),
    /// Wait until the host's [`DayClock`] reaches at least this moment.
    UntilMoment(Number),
}

impl ItineraryWait {
    /// Whether this wait names a moment of the day clock.
    pub const fn uses_day_clock(self) -> bool {
        matches!(self, Self::UntilMoment(_))
    }

    fn validate(self) -> Result<(), NpcError> {
        if let Self::UntilMoment(m) = self
            && !m.is_finite()
        {
            return Err(NpcError::Tiers);
        }
        Ok(())
    }
}

impl StateEncode for ItineraryWait {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::None => 0_u8.encode(digest),
            Self::Ticks(ticks) => {
                1_u8.encode(digest);
                ticks.encode(digest);
            }
            Self::UntilTick(tick) => {
                2_u8.encode(digest);
                tick.encode(digest);
            }
            Self::UntilMoment(moment) => {
                3_u8.encode(digest);
                moment.encode(digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        match *self {
            Self::UntilMoment(m) => m.is_finite(),
            _ => true,
        }
    }
}

impl StateDecode for ItineraryWait {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::None),
            1 => Ok(Self::Ticks(u64::decode(reader)?)),
            2 => Ok(Self::UntilTick(u64::decode(reader)?)),
            3 => Ok(Self::UntilMoment(Number::decode(reader)?)),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

/// One stop along an [`Itinerary`]: a place and an optional wait.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItineraryStop {
    /// Target position of this stop.
    pub place: Vector3,
    /// Wait upon arriving at `place`.
    pub wait: ItineraryWait,
}

impl ItineraryStop {
    /// A stop with no wait.
    pub const fn new(place: Vector3) -> Self {
        Self {
            place,
            wait: ItineraryWait::None,
        }
    }

    /// A stop with a wait.
    pub const fn with_wait(place: Vector3, wait: ItineraryWait) -> Self {
        Self { place, wait }
    }
}

pub(crate) fn vec3_is_finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

pub(crate) fn encode_vec3(v: Vector3, digest: &mut Digest<'_>) {
    v.x.encode(digest);
    v.y.encode(digest);
    v.z.encode(digest);
}

pub(crate) fn decode_vec3(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    let x = Number::decode(reader)?;
    let y = Number::decode(reader)?;
    let z = Number::decode(reader)?;
    Ok(Vector3::new(x, y, z))
}

impl StateEncode for ItineraryStop {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vec3(self.place, digest);
        self.wait.encode(digest);
    }

    fn is_finite(&self) -> bool {
        vec3_is_finite(self.place) && self.wait.is_finite()
    }
}

impl StateDecode for ItineraryStop {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let place = decode_vec3(reader)?;
        let wait = ItineraryWait::decode(reader)?;
        Ok(Self { place, wait })
    }
}

/// Authored points in order, travel speed, per-stop waits, and whether the route loops.
#[derive(Clone, Debug, PartialEq)]
pub struct Itinerary {
    /// Stops in order.
    pub stops: Vec<ItineraryStop>,
    /// Travel speed in units per second.
    pub speed: Number,
    /// Whether the character loops back to stop 0 after finishing the last stop.
    pub looping: bool,
}

impl Itinerary {
    /// Build and validate an itinerary.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] when `speed` is not finite or `<= 0`, or any stop has a non-finite
    /// position or moment.
    pub fn new(stops: Vec<ItineraryStop>, speed: Number, looping: bool) -> Result<Self, NpcError> {
        if !speed.is_finite() || speed <= Number::ZERO {
            return Err(NpcError::Tiers);
        }
        for stop in &stops {
            if !vec3_is_finite(stop.place) {
                return Err(NpcError::Tiers);
            }
            stop.wait.validate()?;
        }
        Ok(Self {
            stops,
            speed,
            looping,
        })
    }

    /// Build a non-looping itinerary from a sequence of path points with no waits.
    ///
    /// # Errors
    /// [`NpcError::Tiers`] when `speed` or any point is invalid.
    pub fn from_path(points: &[Vector3], speed: Number) -> Result<Self, NpcError> {
        let stops = points.iter().copied().map(ItineraryStop::new).collect();
        Self::new(stops, speed, false)
    }

    /// Whether any stop waits until a moment of the day clock.
    pub fn uses_day_clock(&self) -> bool {
        self.stops.iter().any(|s| s.wait.uses_day_clock())
    }

    /// Refuse an itinerary that names a day-clock moment when no day clock is provided.
    ///
    /// # Errors
    /// [`NpcError::MissingDayClock`] when `has_day_clock` is false and any stop uses a moment wait.
    pub fn validate_clock(&self, has_day_clock: bool) -> Result<(), NpcError> {
        if !has_day_clock && self.uses_day_clock() {
            return Err(NpcError::MissingDayClock);
        }
        Ok(())
    }
}

impl StateEncode for Itinerary {
    fn encode(&self, digest: &mut Digest<'_>) {
        u32::try_from(self.stops.len())
            .unwrap_or(u32::MAX)
            .encode(digest);
        for stop in &self.stops {
            stop.encode(digest);
        }
        self.speed.encode(digest);
        self.looping.encode(digest);
    }

    fn is_finite(&self) -> bool {
        self.speed.is_finite() && self.stops.iter().all(StateEncode::is_finite)
    }
}

impl StateDecode for Itinerary {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = u32::decode(reader)? as usize;
        let mut stops = Vec::with_capacity(count);
        for _ in 0..count {
            stops.push(ItineraryStop::decode(reader)?);
        }
        let speed = Number::decode(reader)?;
        let looping = bool::decode(reader)?;
        Ok(Self {
            stops,
            speed,
            looping,
        })
    }
}

/// World-state progress of a character along its [`Itinerary`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ItineraryCursor {
    /// Current target stop index (approaching or waiting at).
    pub stop: u32,
    /// Whether the character is currently waiting at `stops[stop]`.
    pub waiting: bool,
    /// Remaining wait ticks for `ItineraryWait::Ticks`.
    pub wait_remaining: u64,
    /// Exact position at `last_tick`.
    pub position: Vector3,
    /// Tick at which `position` was last evaluated.
    pub last_tick: u64,
    /// Whether a non-looping itinerary has finished all stops and waits.
    pub finished: bool,
}

impl ItineraryCursor {
    /// Fresh cursor starting at `position` on `tick`, heading for stop 0.
    pub const fn new(position: Vector3, tick: u64) -> Self {
        Self {
            stop: 0,
            waiting: false,
            wait_remaining: 0,
            position,
            last_tick: tick,
            finished: false,
        }
    }
}

impl StateEncode for ItineraryCursor {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.stop.encode(digest);
        self.waiting.encode(digest);
        self.wait_remaining.encode(digest);
        encode_vec3(self.position, digest);
        self.last_tick.encode(digest);
        self.finished.encode(digest);
    }

    fn is_finite(&self) -> bool {
        vec3_is_finite(self.position)
    }
}

impl StateDecode for ItineraryCursor {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let stop = u32::decode(reader)?;
        let waiting = bool::decode(reader)?;
        let wait_remaining = u64::decode(reader)?;
        let position = decode_vec3(reader)?;
        let last_tick = u64::decode(reader)?;
        let finished = bool::decode(reader)?;
        Ok(Self {
            stop,
            waiting,
            wait_remaining,
            position,
            last_tick,
            finished,
        })
    }
}

fn advance_stop(cursor: &mut ItineraryCursor, count: usize, looping: bool) {
    cursor.waiting = false;
    cursor.wait_remaining = 0;
    let next = (cursor.stop as usize) + 1;
    if next < count {
        cursor.stop = u32::try_from(next).unwrap_or(u32::MAX);
    } else if looping && count > 0 {
        cursor.stop = 0;
    } else {
        cursor.finished = true;
    }
}

fn enter_wait(
    cursor: &mut ItineraryCursor,
    wait: ItineraryWait,
    count: usize,
    looping: bool,
    current_tick: u64,
    day_clock: Option<&DayClock>,
) {
    match wait {
        ItineraryWait::None | ItineraryWait::Ticks(0) => {
            advance_stop(cursor, count, looping);
        }
        ItineraryWait::Ticks(w) => {
            cursor.waiting = true;
            cursor.wait_remaining = w;
        }
        ItineraryWait::UntilTick(until) => {
            if current_tick >= until {
                advance_stop(cursor, count, looping);
            } else {
                cursor.waiting = true;
                cursor.wait_remaining = 0;
            }
        }
        ItineraryWait::UntilMoment(target) => {
            let already = day_clock
                .and_then(|c| c.first_tick_reaching(target))
                .is_some_and(|reached| current_tick >= reached);
            if already {
                advance_stop(cursor, count, looping);
            } else {
                cursor.waiting = true;
                cursor.wait_remaining = 0;
            }
        }
    }
}

fn ticks_to_travel(dist: Number, step_dist: Number) -> u64 {
    if dist <= Number::ZERO || step_dist <= Number::ZERO {
        return 0;
    }
    if dist <= step_dist {
        return 1;
    }
    let ratio = dist / step_dist;
    let floor_i = ratio.floor().to_i32().max(0);
    let floor_u = u64::try_from(floor_i).unwrap_or(0);
    let covered = step_dist * num_u64(floor_u);
    // Treat distances within a tiny relative epsilon of an exact tick multiple as arriving on that tick.
    let eps = step_dist * (Number::ONE / Number::from_i32(10_000));
    if dist - covered <= eps {
        floor_u
    } else {
        floor_u + 1
    }
}

/// Compute the total tick length of one full loop when all stops have `None` or `Ticks` waits.
fn fixed_loop_ticks(itinerary: &Itinerary, step_dist: Number) -> Option<u64> {
    if !itinerary.looping || itinerary.stops.is_empty() || step_dist <= Number::ZERO {
        return None;
    }
    let mut total: u64 = 0;
    let count = itinerary.stops.len();
    for i in 0..count {
        let from = itinerary.stops[(i + count - 1) % count].place;
        let to = itinerary.stops[i].place;
        let dist = (to - from).length();
        total = total.checked_add(ticks_to_travel(dist, step_dist))?;
        match itinerary.stops[i].wait {
            ItineraryWait::None => {}
            ItineraryWait::Ticks(w) => total = total.checked_add(w)?,
            ItineraryWait::UntilTick(_) | ItineraryWait::UntilMoment(_) => return None,
        }
    }
    (total > 0).then_some(total)
}

/// Evaluate where `itinerary` puts a character at `target_tick` by arithmetic (never stepping tick
/// by tick). Updates `cursor` in place and returns the resulting position.
pub fn evaluate_itinerary(
    itinerary: &Itinerary,
    cursor: &mut ItineraryCursor,
    target_tick: u64,
    dt: Number,
    day_clock: Option<&DayClock>,
) -> Vector3 {
    if target_tick <= cursor.last_tick || itinerary.stops.is_empty() || cursor.finished {
        cursor.last_tick = cursor.last_tick.max(target_tick);
        return cursor.position;
    }

    let step_dist = itinerary.speed * dt;
    if step_dist <= Number::ZERO || !step_dist.is_finite() {
        cursor.last_tick = target_tick;
        return cursor.position;
    }

    let mut current_tick = cursor.last_tick;
    let mut remaining = target_tick - cursor.last_tick;
    let count = itinerary.stops.len();
    let loop_ticks = fixed_loop_ticks(itinerary, step_dist);

    // Guard against zero-length degenerate loops (all stops at the same place with zero waits).
    let mut zero_tick_transitions = 0_usize;

    while remaining > 0 && !cursor.finished {
        let idx = (cursor.stop as usize).min(count - 1);
        let stop = itinerary.stops[idx];

        if cursor.waiting {
            match stop.wait {
                ItineraryWait::None => {
                    advance_stop(cursor, count, itinerary.looping);
                    zero_tick_transitions += 1;
                    if zero_tick_transitions > count {
                        break;
                    }
                }
                ItineraryWait::Ticks(_) => {
                    if remaining < cursor.wait_remaining {
                        cursor.wait_remaining -= remaining;
                        current_tick += remaining;
                        remaining = 0;
                    } else {
                        let used = cursor.wait_remaining;
                        current_tick += used;
                        remaining -= used;
                        advance_stop(cursor, count, itinerary.looping);
                        zero_tick_transitions = 0;
                    }
                }
                ItineraryWait::UntilTick(until) => {
                    if current_tick >= until {
                        advance_stop(cursor, count, itinerary.looping);
                        zero_tick_transitions += 1;
                        if zero_tick_transitions > count {
                            break;
                        }
                    } else {
                        let need = until - current_tick;
                        if remaining < need {
                            current_tick += remaining;
                            remaining = 0;
                        } else {
                            current_tick = until;
                            remaining -= need;
                            advance_stop(cursor, count, itinerary.looping);
                            zero_tick_transitions = 0;
                        }
                    }
                }
                ItineraryWait::UntilMoment(target) => {
                    let Some(reached_tick) = day_clock.and_then(|c| c.first_tick_reaching(target))
                    else {
                        break;
                    };
                    if current_tick >= reached_tick {
                        advance_stop(cursor, count, itinerary.looping);
                        zero_tick_transitions += 1;
                        if zero_tick_transitions > count {
                            break;
                        }
                    } else {
                        let need = reached_tick - current_tick;
                        if remaining < need {
                            current_tick += remaining;
                            remaining = 0;
                        } else {
                            current_tick = reached_tick;
                            remaining -= need;
                            advance_stop(cursor, count, itinerary.looping);
                            zero_tick_transitions = 0;
                        }
                    }
                }
            }
            continue;
        }

        // Skip full loops in O(1) when standing at stop 0 after completing a cycle.
        if let Some(cycle) = loop_ticks
            && idx == 0
            && remaining >= cycle
            && (cursor.position - itinerary.stops[count - 1].place).length() <= Number::ZERO
        {
            let full = remaining / cycle;
            current_tick += full * cycle;
            remaining %= cycle;
            if remaining == 0 {
                break;
            }
        }

        let delta = stop.place - cursor.position;
        let dist = delta.length();
        let need = ticks_to_travel(dist, step_dist);
        if need == 0 {
            cursor.position = stop.place;
            enter_wait(
                cursor,
                stop.wait,
                count,
                itinerary.looping,
                current_tick,
                day_clock,
            );
            zero_tick_transitions += 1;
            if zero_tick_transitions > count {
                break;
            }
        } else if remaining < need {
            if let Some(dir) = unit(delta) {
                cursor.position = cursor.position + dir * (step_dist * num_u64(remaining));
            }
            current_tick += remaining;
            remaining = 0;
        } else {
            cursor.position = stop.place;
            current_tick += need;
            remaining -= need;
            enter_wait(
                cursor,
                stop.wait,
                count,
                itinerary.looping,
                current_tick,
                day_clock,
            );
            zero_tick_transitions = 0;
        }
    }

    cursor.last_tick = target_tick;
    cursor.position
}

/// Reference single-tick stepper for an [`Itinerary`], advancing by one tick to `tick`.
///
/// Used by tests to verify that [`evaluate_itinerary`]'s arithmetic jump matches tick-by-tick
/// stepping.
pub fn step_itinerary_one_tick(
    itinerary: &Itinerary,
    cursor: &mut ItineraryCursor,
    tick: u64,
    dt: Number,
    day_clock: Option<&DayClock>,
) -> Vector3 {
    if tick <= cursor.last_tick || itinerary.stops.is_empty() || cursor.finished {
        cursor.last_tick = cursor.last_tick.max(tick);
        return cursor.position;
    }
    let step_dist = itinerary.speed * dt;
    let count = itinerary.stops.len();
    let idx = (cursor.stop as usize).min(count - 1);
    let stop = itinerary.stops[idx];

    if cursor.waiting {
        let done = match stop.wait {
            ItineraryWait::None => true,
            ItineraryWait::Ticks(_) => {
                cursor.wait_remaining = cursor.wait_remaining.saturating_sub(1);
                cursor.wait_remaining == 0
            }
            ItineraryWait::UntilTick(until) => tick >= until,
            ItineraryWait::UntilMoment(target) => day_clock.is_some_and(|c| c.reached(target)),
        };
        if done {
            advance_stop(cursor, count, itinerary.looping);
        }
        cursor.last_tick = tick;
        return cursor.position;
    }

    let delta = stop.place - cursor.position;
    let dist = delta.length();
    let eps = step_dist * (Number::ONE / Number::from_i32(10_000));
    if dist <= step_dist + eps {
        cursor.position = stop.place;
        enter_wait(cursor, stop.wait, count, itinerary.looping, tick, day_clock);
    } else if let Some(dir) = unit(delta) {
        cursor.position = cursor.position + dir * step_dist;
    }
    cursor.last_tick = tick;
    cursor.position
}
