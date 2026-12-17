//! Reynolds' steering terms over a member, its neighbour list and the level.
//!
//! A term is a function that returns a wanted velocity, so a term added later changes no other. A
//! game weighs the terms it wants with [`combine`] and passes the sum through its [`Limits`].

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader, Vector, random,
    rotate_horizontal, rotate_vector,
};
use thrum_sim3d::Vector3;

use crate::{NpcError, clamp_length, n, unit};

/// A body's committed place and velocity, as a term reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mover {
    /// Centre.
    pub position: Vector3,
    /// Velocity in units per second.
    pub velocity: Vector3,
}

/// What a kernel writes for the member it works on: a wanted velocity and facing.
///
/// The movement rule moves the body by it. No kernel writes a transform.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    /// Wanted velocity in units per second, within the member's limits.
    pub velocity: Vector3,
    /// Unit direction the member wants to face.
    pub facing: Vector3,
}

impl Intent {
    /// The intent for a limited velocity, facing along it, or keeping the earlier facing when
    /// the velocity is zero.
    pub fn new(velocity: Vector3, previous_facing: Vector3) -> Self {
        Self {
            velocity,
            facing: unit(velocity).unwrap_or(previous_facing),
        }
    }
}

fn words(vector: Vector3) -> [Number; 3] {
    [vector.x, vector.y, vector.z]
}

impl StateEncode for Intent {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.velocity).encode(digest);
        words(self.facing).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.velocity).is_finite() && words(self.facing).is_finite()
    }
}

impl StateDecode for Intent {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [x, y, z] = <[Number; 3]>::decode(reader)?;
        let [u, v, w] = <[Number; 3]>::decode(reader)?;
        Ok(Self {
            velocity: Vector3::new(x, y, z),
            facing: Vector3::new(u, v, w),
        })
    }
}

/// A term's wanted velocity and the weight the game gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weighted {
    /// The game's weight for this term.
    pub weight: Number,
    /// The term's wanted velocity.
    pub velocity: Vector3,
}

/// Sum weighted terms in the order given.
pub fn combine(terms: &[Weighted]) -> Vector3 {
    terms
        .iter()
        .fold(Vector3::ZERO, |sum, term| sum + term.velocity * term.weight)
}

/// How fast a want is meant to go, ordered from slowest to fastest.
///
/// Walk and run are the engine's. A game names its own between, before or after them, such as a
/// deer's amble or trot, by a rank that places it among them.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Pace(u16);

impl Pace {
    /// The engine's walk: the pace of a want that says none.
    pub const WALK: Self = Self(1_000);
    /// The engine's run: the pace of flee, evade and pursue when they say none.
    pub const RUN: Self = Self(3_000);

    /// A game's own pace, placed among the others by its rank: the walk is 1,000 and the run
    /// 3,000, so a trot might be 2,000.
    pub const fn new(rank: u16) -> Self {
        Self(rank)
    }

    /// Where the pace stands among the others.
    pub const fn rank(self) -> u16 {
        self.0
    }
}

/// Most paces one body's limits hold.
pub const PACES: usize = 8;

/// A member's speed for each pace, acceleration, turn-rate limits over one tick, and avoidance
/// priority.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    speed: Number,
    change: Number,
    turn: Option<(Number, Number)>,
    /// Paces held, ascending by rank, and their speeds, ascending too.
    paces: [(Pace, Number); PACES],
    held: usize,
    priority: u8,
}

impl Limits {
    /// Limits for one tick of `dt` seconds: the top speed, the most the velocity may change in a
    /// second, and the most it may turn in a second as a fraction of a full turn. A turn of half
    /// a turn or more in one tick sets no turn limit.
    ///
    /// # Errors
    /// Refuses a negative or non-finite limit, or a tick that is not positive.
    pub fn new(
        speed: Number,
        acceleration: Number,
        turn: Number,
        dt: Number,
    ) -> Result<Self, NpcError> {
        let valid = |value: Number| value.is_finite() && value >= Number::ZERO;
        if !(valid(speed) && valid(acceleration) && valid(turn) && valid(dt)) || dt == Number::ZERO
        {
            return Err(NpcError::Limits);
        }
        let per_tick = turn * dt;
        let turn = (per_tick < Number::ONE / n(2)).then(|| {
            let Vector { x, y } = rotate_vector(
                per_tick,
                Vector {
                    x: Number::ONE,
                    y: Number::ZERO,
                },
            );
            (x, y)
        });
        let mut paces = [(Pace::WALK, Number::ZERO); PACES];
        paces[0] = (Pace::WALK, speed);
        Ok(Self {
            speed,
            change: acceleration * dt,
            turn,
            paces,
            held: 1,
            priority: 0,
        })
    }

    /// These limits with a speed for one more pace, or a new speed for one they hold. The speed
    /// given to [`Limits::new`] is the walk's.
    ///
    /// # Errors
    /// Refuses a negative or non-finite speed, a faster pace with a lower speed than a slower
    /// one or the reverse, or more than [`PACES`] paces.
    pub fn with_pace(mut self, pace: Pace, speed: Number) -> Result<Self, NpcError> {
        if !speed.is_finite() || speed < Number::ZERO {
            return Err(NpcError::Limits);
        }
        let held = &self.paces[..self.held];
        match held.binary_search_by_key(&pace, |&(held, _)| held) {
            Ok(at) => self.paces[at].1 = speed,
            Err(at) => {
                if self.held == PACES {
                    return Err(NpcError::Limits);
                }
                self.paces.copy_within(at..self.held, at + 1);
                self.paces[at] = (pace, speed);
                self.held += 1;
            }
        }
        let held = &self.paces[..self.held];
        if held.windows(2).any(|pair| pair[1].1 < pair[0].1) {
            return Err(NpcError::Limits);
        }
        self.speed = held[self.held - 1].1;
        Ok(self)
    }

    /// These limits with an avoidance priority, zero unless the game says.
    #[must_use]
    pub fn with_priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }

    /// Avoidance priority: of two neighbours that both avoid, the lower takes the whole
    /// responsibility.
    pub fn priority(self) -> u8 {
        self.priority
    }

    /// The pace these limits move a want at: the one asked for when held, else the nearest
    /// slower one held, else the slowest held.
    pub fn held_pace(self, pace: Pace) -> Pace {
        let held = &self.paces[..self.held];
        match held.binary_search_by_key(&pace, |&(held, _)| held) {
            Ok(at) => held[at].0,
            Err(0) => held[0].0,
            Err(at) => held[at - 1].0,
        }
    }

    /// The speed of the pace these limits move a want at, by [`Limits::held_pace`].
    pub fn pace_speed(self, pace: Pace) -> Number {
        let pace = self.held_pace(pace);
        self.paces[..self.held]
            .iter()
            .find(|&&(held, _)| held == pace)
            .map_or(self.speed, |&(_, speed)| speed)
    }

    /// These limits for a want at this pace: the top speed is that pace's.
    #[must_use]
    pub fn at(mut self, pace: Pace) -> Self {
        self.speed = self.pace_speed(pace);
        self
    }

    /// Top speed: the fastest pace's, or the pace's after [`Limits::at`].
    pub fn speed(self) -> Number {
        self.speed
    }

    /// Most the velocity may change in one tick.
    pub fn change(self) -> Number {
        self.change
    }

    /// Cosine of the most the velocity may turn in one tick, or none with no turn limit.
    pub fn turn_cosine(self) -> Option<Number> {
        self.turn.map(|(cosine, _)| cosine)
    }

    /// The velocity closest to `wanted` that this tick may reach from `previous`: no faster than
    /// the speed, turned from `previous` by no more than the turn limit, and changed from it by
    /// no more than the acceleration allows. A wanted velocity beyond the turn limit gives the
    /// turned heading with the part of `wanted` along it, so a body slows to turn and brakes to
    /// reverse.
    pub fn apply(self, previous: Vector3, wanted: Vector3) -> Vector3 {
        let target = self.turned(previous, clamp_length(wanted, self.speed));
        let change = target - previous;
        if change.length() <= self.change {
            // Reachable this tick: the target itself, not `previous` plus the difference, whose
            // rounding would leave a stray remainder pointing anywhere near rest.
            return clamp_length(target, self.speed);
        }
        // A point between two velocities within the speed and turn limits is within both.
        clamp_length(
            previous + clamp_length(target - previous, self.change),
            self.speed,
        )
    }

    fn turned(self, previous: Vector3, target: Vector3) -> Vector3 {
        let (Some((cosine, sine)), Some(from), Some(to)) =
            (self.turn, unit(previous), unit(target))
        else {
            return target;
        };
        let along = from.dot(to);
        if along >= cosine {
            return target;
        }
        let side = unit(to - from * along)
            .or_else(|| unit(from.cross(Vector3::AXES[1])))
            .or_else(|| unit(from.cross(Vector3::AXES[0])))
            .unwrap_or(Vector3::ZERO);
        // Turn as far as allowed, and keep only the part of the wanted velocity along the turned
        // heading: a body asked to turn further than it may slows while it turns, and one asked
        // to reverse brakes toward rest, from where it may set off in any direction.
        let heading = from * cosine + side * sine;
        heading * heading.dot(target).max(Number::ZERO)
    }
}

/// What a character is told to do: one term with its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    /// Stand still: zero wanted velocity.
    Stop,
    /// Close on a place.
    Seek(Vector3),
    /// Open the distance from a place.
    Flee(Vector3),
    /// Seek where a moving body will be, looking no more than `horizon` seconds ahead.
    Pursue {
        /// The body pursued.
        quarry: Mover,
        /// Seconds looked ahead at most.
        horizon: Number,
    },
    /// Flee from where a moving body will be, looking no more than `horizon` seconds ahead.
    Evade {
        /// The body evaded.
        threat: Mover,
        /// Seconds looked ahead at most.
        horizon: Number,
    },
    /// Close on a place and stop on it, braking by `deceleration`.
    Arrive {
        /// The place.
        target: Vector3,
        /// Braking in units per second per second.
        deceleration: Number,
    },
    /// Moved by the game: no steering term and no avoidance runs for this body, no intent is
    /// written for it, and passing neighbours take the whole avoidance responsibility.
    MovedByGame,
}

impl Want {
    /// The pace of this want when it says none: the run for flee, evade and pursue, else the walk.
    pub fn default_pace(self) -> Pace {
        match self {
            Self::Flee(_) | Self::Pursue { .. } | Self::Evade { .. } => Pace::RUN,
            Self::Stop | Self::Seek(_) | Self::Arrive { .. } | Self::MovedByGame => Pace::WALK,
        }
    }
}

/// A character's steering want: one term and its target at one pace. Whatever sets the want sets
/// the pace, and whatever gives it back gives the pace back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeringWant {
    /// The term and its target.
    pub want: Want,
    /// The pace said, or none for the want's own default.
    pub pace: Option<Pace>,
}

impl SteeringWant {
    /// A want at its default pace.
    pub fn new(want: Want) -> Self {
        Self { want, pace: None }
    }

    /// A want at a pace.
    pub fn at(want: Want, pace: Pace) -> Self {
        Self {
            want,
            pace: Some(pace),
        }
    }

    /// The pace the want asks for.
    pub fn pace(self) -> Pace {
        self.pace.unwrap_or(self.want.default_pace())
    }

    /// The wanted velocity at the pace the limits hold for this want, and the limits at that pace,
    /// which the velocity is then limited by.
    pub fn wanted(self, me: Mover, limits: Limits, dt: Number) -> (Vector3, Limits) {
        let limits = limits.at(self.pace());
        let speed = limits.speed();
        let velocity = match self.want {
            Want::Stop | Want::MovedByGame => Vector3::ZERO,
            Want::Seek(target) => seek(me.position, target, speed),
            Want::Flee(threat) => flee(me.position, threat, speed),
            Want::Pursue { quarry, horizon } => pursue(me, quarry, speed, horizon),
            Want::Evade { threat, horizon } => evade(me, threat, speed, horizon),
            Want::Arrive {
                target,
                deceleration,
            } => arrive(me.position, target, speed, deceleration, dt),
        };
        (velocity, limits)
    }
}

impl StateEncode for Pace {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for Pace {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u16::decode(reader)?))
    }
}

impl StateEncode for Mover {
    fn encode(&self, digest: &mut Digest<'_>) {
        words(self.position).encode(digest);
        words(self.velocity).encode(digest);
    }
    fn is_finite(&self) -> bool {
        words(self.position).is_finite() && words(self.velocity).is_finite()
    }
}

impl StateDecode for Mover {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let [px, py, pz] = <[Number; 3]>::decode(reader)?;
        let [vx, vy, vz] = <[Number; 3]>::decode(reader)?;
        Ok(Self {
            position: Vector3::new(px, py, pz),
            velocity: Vector3::new(vx, vy, vz),
        })
    }
}

impl StateEncode for Want {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Stop => 0_u8.encode(digest),
            Self::Seek(target) => {
                1_u8.encode(digest);
                words(target).encode(digest);
            }
            Self::Flee(target) => {
                2_u8.encode(digest);
                words(target).encode(digest);
            }
            Self::Pursue { quarry, horizon } => {
                3_u8.encode(digest);
                quarry.encode(digest);
                horizon.encode(digest);
            }
            Self::Evade { threat, horizon } => {
                4_u8.encode(digest);
                threat.encode(digest);
                horizon.encode(digest);
            }
            Self::Arrive {
                target,
                deceleration,
            } => {
                5_u8.encode(digest);
                words(target).encode(digest);
                deceleration.encode(digest);
            }
            Self::MovedByGame => 6_u8.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        match *self {
            Self::Stop | Self::MovedByGame => true,
            Self::Seek(v) | Self::Flee(v) => words(v).is_finite(),
            Self::Pursue { quarry, horizon } => quarry.is_finite() && horizon.is_finite(),
            Self::Evade { threat, horizon } => threat.is_finite() && horizon.is_finite(),
            Self::Arrive {
                target,
                deceleration,
            } => words(target).is_finite() && deceleration.is_finite(),
        }
    }
}

impl StateDecode for Want {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Stop,
            1 => {
                let [x, y, z] = <[Number; 3]>::decode(reader)?;
                Self::Seek(Vector3::new(x, y, z))
            }
            2 => {
                let [x, y, z] = <[Number; 3]>::decode(reader)?;
                Self::Flee(Vector3::new(x, y, z))
            }
            3 => Self::Pursue {
                quarry: Mover::decode(reader)?,
                horizon: Number::decode(reader)?,
            },
            4 => Self::Evade {
                threat: Mover::decode(reader)?,
                horizon: Number::decode(reader)?,
            },
            5 => {
                let [x, y, z] = <[Number; 3]>::decode(reader)?;
                Self::Arrive {
                    target: Vector3::new(x, y, z),
                    deceleration: Number::decode(reader)?,
                }
            }
            6 => Self::MovedByGame,
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for SteeringWant {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.want.encode(digest);
        match self.pace {
            Some(pace) => {
                true.encode(digest);
                pace.encode(digest);
            }
            None => false.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        self.want.is_finite()
    }
}

impl StateDecode for SteeringWant {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let want = Want::decode(reader)?;
        let pace = if bool::decode(reader)? {
            Some(Pace::decode(reader)?)
        } else {
            None
        };
        Ok(Self { want, pace })
    }
}

/// Close on a place at full speed.
pub fn seek(position: Vector3, target: Vector3, speed: Number) -> Vector3 {
    unit(target - position).map_or(Vector3::ZERO, |direction| direction * speed)
}

/// Open the distance from a place at full speed.
pub fn flee(position: Vector3, threat: Vector3, speed: Number) -> Vector3 {
    -seek(position, threat, speed)
}

fn predicted(me: Mover, quarry: Mover, speed: Number, horizon: Number) -> Vector3 {
    let distance = (quarry.position - me.position).length();
    let lead = if speed > Number::ZERO {
        (distance / speed).min(horizon)
    } else {
        Number::ZERO
    };
    quarry.position + quarry.velocity * lead
}

/// Seek where a moving body will be, looking no more than `horizon` seconds ahead.
pub fn pursue(me: Mover, quarry: Mover, speed: Number, horizon: Number) -> Vector3 {
    seek(me.position, predicted(me, quarry, speed, horizon), speed)
}

/// Flee from where a moving body will be, looking no more than `horizon` seconds ahead.
pub fn evade(me: Mover, threat: Mover, speed: Number, horizon: Number) -> Vector3 {
    flee(me.position, predicted(me, threat, speed, horizon), speed)
}

/// Close on a place and stop at it without passing it.
///
/// The wanted speed is the fastest from which braking by `deceleration` in each later tick of
/// `dt` seconds stops the body on the place, so a body whose limits allow at least that
/// deceleration follows it exactly and never overshoots.
pub fn arrive(
    position: Vector3,
    target: Vector3,
    speed: Number,
    deceleration: Number,
    dt: Number,
) -> Vector3 {
    let offset = target - position;
    let Some(direction) = unit(offset) else {
        return Vector3::ZERO;
    };
    let distance = offset.length();
    let step = deceleration * dt;
    if step <= Number::ZERO {
        return direction * speed.min(distance / dt);
    }
    // From speed (m + f) * step, braking by step each tick covers step * dt * ((m + 1) f + m (m + 1) / 2).
    let travel = distance / (step * dt);
    let mut whole = (((n(8) * travel + Number::ONE).sqrt() - Number::ONE) / n(2)).floor();
    let covered = |m: Number| m * (m + Number::ONE) / n(2);
    while whole > Number::ZERO && covered(whole) > travel {
        whole = whole - Number::ONE;
    }
    while covered(whole + Number::ONE) <= travel {
        whole = whole + Number::ONE;
    }
    let part = ((travel - covered(whole)) / (whole + Number::ONE)).min(Number::ONE);
    direction * speed.min((whole + part) * step)
}

/// Wander: turn the heading by a keyed random amount of up to half `jitter` turns either way.
///
/// The draw is SIM-2D's keyed random function of the seed, the tick, the entity and this term's
/// stream, so a replay wanders the same way and two entities differ. Horizontal only.
pub fn wander(
    seed: u64,
    tick: u64,
    entity: u128,
    heading: Vector3,
    speed: Number,
    jitter: Number,
) -> Vector3 {
    const STREAM: u32 = 0x5741_4e44;
    let draw = random(seed, tick, entity, STREAM);
    let flat = Vector {
        x: heading.x,
        y: heading.z,
    };
    let (start, turn) = if flat.x == Number::ZERO && flat.y == Number::ZERO {
        (
            Vector {
                x: Number::ONE,
                y: Number::ZERO,
            },
            draw,
        )
    } else {
        let turn = (draw - Number::ONE / n(2)) * jitter;
        let turn = if turn < Number::ZERO {
            turn + Number::ONE
        } else {
            turn
        };
        (flat, turn)
    };
    let turned = rotate_horizontal(turn, start);
    seek(
        Vector3::ZERO,
        Vector3::new(turned.x, Number::ZERO, turned.y),
        speed,
    )
}

/// Keep apart: move away from each neighbour closer than `radius`, more strongly the closer it is.
///
/// `neighbours` gives each neighbour's centre. A neighbour on the member's own centre gives no
/// direction and is passed over.
pub fn keep_apart(
    position: Vector3,
    neighbours: impl IntoIterator<Item = Vector3>,
    radius: Number,
    speed: Number,
) -> Vector3 {
    if radius <= Number::ZERO {
        return Vector3::ZERO;
    }
    let push = neighbours.into_iter().fold(Vector3::ZERO, |sum, other| {
        let offset = position - other;
        let distance = offset.length();
        match unit(offset) {
            Some(away) if distance < radius => sum + away * ((radius - distance) / radius),
            _ => sum,
        }
    });
    clamp_length(push * speed, speed)
}

/// Match heading: the mean of the neighbours' velocities.
pub fn match_heading(neighbours: impl IntoIterator<Item = Vector3>) -> Vector3 {
    let (sum, count) = neighbours
        .into_iter()
        .fold((Vector3::ZERO, 0), |(sum, count), velocity| {
            (sum + velocity, count + 1)
        });
    if count == 0 {
        return Vector3::ZERO;
    }
    sum / n(count)
}

/// Keep together: close on the neighbours' centre, at full speed from `radius` away and slower
/// nearer.
pub fn keep_together(
    position: Vector3,
    neighbours: impl IntoIterator<Item = Vector3>,
    radius: Number,
    speed: Number,
) -> Vector3 {
    let (sum, count) = neighbours
        .into_iter()
        .fold((Vector3::ZERO, 0), |(sum, count), centre| {
            (sum + centre, count + 1)
        });
    if count == 0 || radius <= Number::ZERO {
        return Vector3::ZERO;
    }
    let centre = sum / n(count);
    let distance = (centre - position).length();
    seek(
        position,
        centre,
        speed * (distance / radius).min(Number::ONE),
    )
}

/// Follow a leader: keep its velocity and arrive at the place `behind` units behind it along its
/// velocity, or on the near side of it when it stands still, so a follower trails it without lag.
pub fn follow_leader(
    me: Mover,
    leader: Mover,
    behind: Number,
    speed: Number,
    deceleration: Number,
    dt: Number,
) -> Vector3 {
    let back = unit(-leader.velocity)
        .or_else(|| unit(me.position - leader.position))
        .unwrap_or(Vector3::ZERO);
    let closing = arrive(
        me.position,
        leader.position + back * behind,
        speed,
        deceleration,
        dt,
    );
    clamp_length(leader.velocity + closing, speed)
}

/// A box a member stays inside. An axis whose low and high bounds are equal is not limited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    /// Lowest corner.
    pub low: Vector3,
    /// Highest corner.
    pub high: Vector3,
}

/// Stay inside a region: turn back from a face within `margin` of it, more strongly the nearer
/// it is, and at full speed from half the margin in.
pub fn stay_inside(position: Vector3, region: Region, margin: Number, speed: Number) -> Vector3 {
    let axis = |p: Number, low: Number, high: Number| {
        if high <= low || margin <= Number::ZERO {
            return Number::ZERO;
        }
        if p < low + margin {
            (n(2) * (low + margin - p) / margin).min(Number::ONE)
        } else if p > high - margin {
            -(n(2) * (p - (high - margin)) / margin).min(Number::ONE)
        } else {
            Number::ZERO
        }
    };
    let push = Vector3::new(
        axis(position.x, region.low.x, region.high.x),
        axis(position.y, region.low.y, region.high.y),
        axis(position.z, region.low.z, region.high.z),
    );
    clamp_length(push * speed, speed)
}

/// Evaluate steering under simulation level of detail.
///
/// - [`crate::Tier::Dormant`]: never runs, returns a zero [`Intent`].
/// - [`crate::Tier::Full`]: runs `compute` every tick and stores its result.
/// - [`crate::Tier::Reduced`] and [`crate::Tier::Far`]: runs `compute` on its tier's staggered
///   interval (or on the tick the character woke), stores its result on `tier_state`, and returns
///   the exact held [`Intent`] on every tick between.
///
/// Increments `tier_counts.steering` when `compute` runs.
pub fn steer_tiered(
    tier_state: &mut crate::TierState,
    config: &crate::TierConfig,
    number: u32,
    tick: u64,
    tier_counts: &mut crate::TierCounts,
    compute: impl FnOnce() -> Intent,
) -> Intent {
    let tier = tier_state.tier();
    if tier == crate::Tier::Dormant {
        return Intent::default();
    }
    let due = tier_state.woke_this_tick || config.steer_due(tier, number, tick);
    if due {
        let intent = compute();
        tier_state.held_velocity = intent.velocity;
        tier_state.held_facing = intent.facing;
        tier_counts.steering[tier.index()] += 1;
        intent
    } else {
        Intent {
            velocity: tier_state.held_velocity,
            facing: tier_state.held_facing,
        }
    }
}

/// Heights above the ground a flyer keeps between.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    /// Lowest height above the ground.
    pub floor: Number,
    /// Highest height above the ground.
    pub ceiling: Number,
}

/// Stay inside an altitude band above the ground: climb at full speed below its floor, descend at
/// full speed above its ceiling, and close on its middle between.
///
/// `ground` is the ground height the member answers to, which a flock takes as the highest of the
/// height below it and the height a look-ahead finds, so it lifts before a ridge.
pub fn altitude_band(position: Vector3, ground: Number, band: Band, speed: Number) -> Vector3 {
    let height = position.y - ground;
    let half = (band.ceiling - band.floor) / n(2);
    let climb = if height <= band.floor {
        Number::ONE
    } else if height >= band.ceiling {
        -Number::ONE
    } else {
        ((band.floor + half - height) / half).clamp(-Number::ONE, Number::ONE)
    };
    Vector3::AXES[1] * (climb * speed)
}
