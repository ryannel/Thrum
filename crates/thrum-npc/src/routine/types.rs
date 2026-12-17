//! Routine declarations, steps, arguments, step view, and endings.

use std::fmt;

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader, random,
};
use thrum_sim3d::Vector3;

use crate::{About, Entity, HoldMode, OptionId, Owner, Pace, SpotRef, SpotTag, SteeringWant, Want};

use super::wants::{
    ActivityId, GestureId, LookTarget, NavGate, NavGateKind, NavLink, NavLinkKind, QueryFilter,
    ReachTarget, RouteWant, StanceId, SupportId, WantSet,
};

/// Maximum allowed nesting depth for a routine.
pub const MAX_ROUTINE_DEPTH: usize = 4;

/// Empty state or value placeholder that implements [`StateEncode`] and [`StateDecode`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Empty;

impl StateEncode for Empty {
    fn encode(&self, _digest: &mut Digest<'_>) {}
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for Empty {
    fn decode(_reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self)
    }
}

/// Identifies a declared routine: either attached to a scored choice option, declared under
/// a name of its own, or declared as a crossing for a kind of nav link or nav gate.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum RoutineId {
    /// Attached to an option of the scored choice.
    Option(OptionId),
    /// Declared under a standalone name, started by a rule.
    Named(u16),
    /// Crossing routine for a kind of navigation link.
    Crossing(NavLinkKind),
    /// Crossing routine for a kind of navigation gate.
    Gate(NavGateKind),
}

/// Why a step or routine failed.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum FailReason {
    /// The host reported there is no way to the destination.
    NoWay,
    /// No free matching spot was available within reach, or another character took it first.
    NoSpot,
    /// The spot the step or routine held was closed, evicted, or its owner despawned/disabled.
    SpotLost,
    /// The target entity despawned.
    Gone,
    /// The known target was not found at its last sensed place or its percept was forgotten.
    Lost,
    /// A game-defined failure reason, by its game-assigned number.
    Game(u16),
    /// Another character already claimed or holds the thing or body.
    Taken,
    /// A crossing or gate routine inside the step timed out.
    TimedOut,
}

impl FailReason {
    /// Human-readable default label for built-in reasons.
    pub fn label(self, game_reasons: &[&'static str]) -> &'static str {
        match self {
            Self::NoWay => "no way",
            Self::NoSpot => "no free spot",
            Self::SpotLost => "spot lost",
            Self::Gone => "target gone",
            Self::Lost => "target lost",
            Self::Game(id) => game_reasons
                .get(usize::from(id))
                .copied()
                .unwrap_or("failed"),
            Self::Taken => "taken",
            Self::TimedOut => "timed out",
        }
    }
}

/// How a step or routine ended. A begun step ends exactly once, with one of these four values.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Ending {
    /// The step did what it was for.
    Succeeded,
    /// The step could not complete, with the reason.
    Failed(FailReason),
    /// The step's or routine's time limit passed.
    TimedOut,
    /// Something outside ended it: choice changed, a rule started another routine, or despawn.
    Interrupted,
}

/// Information about the last routine failure or time-out, passed to the next scoring.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoutineFailure {
    /// The option whose routine failed or timed out.
    pub option: OptionId,
    /// The flat step index in the routine set (used to look up its name).
    pub step_index: u16,
    /// The failure reason, or `None` when the routine timed out.
    pub reason: Option<FailReason>,
    /// Whether it ended by time-out rather than failure.
    pub timed_out: bool,
    /// The tick it ended on.
    pub tick: u64,
}

/// Why a routine declaration was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoutineError {
    /// Nesting exceeded [`MAX_ROUTINE_DEPTH`].
    TooDeep {
        /// The routine's name.
        name: &'static str,
        /// The nesting depth found.
        depth: usize,
    },
    /// A routine with this ID was already declared.
    Duplicate {
        /// The duplicated routine ID.
        id: RoutineId,
    },
    /// A routine had no steps.
    Empty {
        /// The routine's name.
        name: &'static str,
    },
    /// A crossing or gate routine contained a step naming an exit activity.
    ExitInCrossing {
        /// The crossing or gate routine's name.
        routine: &'static str,
        /// The offending step's name.
        step: &'static str,
    },
    /// An overlay routine contained a step kind or modifier not allowed in an overlay.
    DisallowedInOverlay {
        /// The overlay routine's name.
        routine: &'static str,
        /// The offending step's name.
        step: &'static str,
    },
    /// A character already has an overlay attached; at most one is permitted.
    SecondOverlay,
    /// A routine step waits until a moment of the day clock, but the scene has no day clock.
    MissingDayClock {
        /// The routine's name.
        routine: &'static str,
        /// The offending step's name.
        step: &'static str,
    },
}

impl fmt::Display for RoutineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooDeep { name, depth } => write!(
                f,
                "routine \"{name}\" is nested {depth} deep (maximum is {MAX_ROUTINE_DEPTH})"
            ),
            Self::Duplicate { id } => write!(f, "routine {id:?} was declared more than once"),
            Self::Empty { name } => write!(f, "routine \"{name}\" has no steps"),
            Self::ExitInCrossing { routine, step } => write!(
                f,
                "crossing routine \"{routine}\" step \"{step}\" cannot name an exit activity"
            ),
            Self::DisallowedInOverlay { routine, step } => write!(
                f,
                "overlay routine \"{routine}\" step \"{step}\" is not allowed in an overlay"
            ),
            Self::SecondOverlay => f.write_str("a character may have at most one overlay"),
            Self::MissingDayClock { routine, step } => write!(
                f,
                "routine \"{routine}\" step \"{step}\" waits on the day clock, but no day clock \
                 was provided"
            ),
        }
    }
}

impl std::error::Error for RoutineError {}

/// Why a rule's request to start a routine on a character was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartRefused {
    /// The character's currently running step holds the choice until it ends.
    StepHoldsChoice,
    /// No routine with that ID exists in the routine set.
    UnknownRoutine,
    /// Another character currently holds this character's body.
    Held,
    /// A control function moves this character, so a routine with a step that moves the body
    /// cannot run on it.
    ControlFunctionCannotMoveBody,
}

impl fmt::Display for StartRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StepHoldsChoice => {
                f.write_str("cannot start routine: the running step holds the choice")
            }
            Self::UnknownRoutine => f.write_str("cannot start routine: unknown routine"),
            Self::Held => f.write_str("cannot start routine: the character's body is held"),
            Self::ControlFunctionCannotMoveBody => f.write_str(
                "cannot start routine: a character moved by a control function cannot run a step \
                 that moves the body",
            ),
        }
    }
}

impl std::error::Error for StartRefused {}

/// An activity played for a fixed number of ticks when a step ends, with steering at stop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExitActivity {
    /// The activity to play.
    pub activity: ActivityId,
    /// Exact number of ticks to hold the exit activity.
    pub ticks: u32,
}

/// How a routine used as a step repeats.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Repeat {
    /// Run the inner routine a fixed number of times.
    Times(u32),
    /// Repeat until the inner routine fails or times out, then end as succeeded.
    UntilFails,
    /// Repeat without end; after a failure or time-out, wait until the character's next think.
    Forever,
}

/// What a game's own step returns each tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepOutcome {
    /// Keep running.
    Running,
    /// Finished successfully.
    Succeeded,
    /// Cannot finish, with a reason.
    Failed(FailReason),
}

/// Read-only view passed to every function a step calls.
pub struct StepView<'a, Ctx, Val> {
    /// The character running the routine.
    pub character: Entity,
    /// Current simulation tick.
    pub tick: u64,
    /// Tick on which this step began.
    pub started_tick: u64,
    /// Ticks this step has run (`tick - started_tick`).
    pub elapsed_ticks: u64,
    /// Duration of one tick in seconds.
    pub dt: Number,
    /// What the routine is about.
    pub about: About,
    /// The place what the routine is about has on this tick, if any.
    pub about_place: Option<Vector3>,
    /// The spot the routine holds (or the enclosing outer routine's spot), if any.
    pub spot: Option<SpotRef>,
    /// The place of the held spot on this tick, if any.
    pub spot_place: Option<Vector3>,
    /// The carried thing the routine currently holds, if any.
    pub carried: Option<Entity>,
    /// The body the routine currently holds, if any.
    pub held_body: Option<Entity>,
    /// Inside a link crossing, the nav link with its two ends.
    pub link: Option<NavLink>,
    /// Inside a gate routine, the nav gate with whether it is open.
    pub gate: Option<NavGate>,
    /// The routine's shared value.
    pub value: &'a Val,
    /// Read-only world/fixture context provided by the host.
    pub world: &'a Ctx,
    /// Deterministic seed for keyed random draws.
    pub seed: u64,
}

impl<Ctx, Val> StepView<'_, Ctx, Val> {
    /// Elapsed time this step has run, in seconds.
    pub fn elapsed_seconds(&self) -> Number {
        let ticks = i32::try_from(self.elapsed_ticks).unwrap_or(i32::MAX);
        Number::from_i32(ticks) * self.dt
    }

    /// Keyed random draw in `[0, 1)`, keyed by this character, tick and stream so it never
    /// depends on which character was asked first.
    pub fn random(&self, stream: u32) -> Number {
        random(self.seed, self.tick, u128::from(self.character.0), stream)
    }
}

/// Context passed to a game's own step when it runs.
pub struct CustomStepCtx<'a, Ctx, Char, Val, Evt> {
    pub(crate) character: Entity,
    pub(crate) tick: u64,
    pub(crate) started_tick: u64,
    pub(crate) dt: Number,
    pub(crate) about: About,
    pub(crate) about_place: Option<Vector3>,
    pub(crate) spot: Option<SpotRef>,
    pub(crate) spot_place: Option<Vector3>,
    pub(crate) carried: Option<Entity>,
    pub(crate) held_body: Option<Entity>,
    pub(crate) link: Option<NavLink>,
    pub(crate) gate: Option<NavGate>,
    pub(crate) world: &'a Ctx,
    pub(crate) seed: u64,
    /// Mutable access to the character's own component(s).
    pub character_data: &'a mut Char,
    /// Mutable access to the routine's shared value.
    pub routine_value: &'a mut Val,
    pub(crate) wants: &'a mut WantSet,
    pub(crate) events: &'a mut Vec<(Entity, Evt)>,
}

impl<Ctx, Char, Val, Evt> CustomStepCtx<'_, Ctx, Char, Val, Evt> {
    /// Read-only step view on this tick.
    pub fn view(&self) -> StepView<'_, Ctx, Val> {
        StepView {
            character: self.character,
            tick: self.tick,
            started_tick: self.started_tick,
            elapsed_ticks: self.tick.saturating_sub(self.started_tick),
            dt: self.dt,
            about: self.about,
            about_place: self.about_place,
            spot: self.spot,
            spot_place: self.spot_place,
            carried: self.carried,
            held_body: self.held_body,
            link: self.link,
            gate: self.gate,
            value: self.routine_value,
            world: self.world,
            seed: self.seed,
        }
    }

    /// Ask the step to hold a route want until it ends.
    pub fn set_route(&mut self, route: RouteWant) {
        self.wants.route = Some(route);
    }

    /// Ask the step to hold a steering want until it ends.
    pub fn set_steering(&mut self, steering: SteeringWant) {
        self.wants.steering = Some(steering);
    }

    /// Ask the step to hold an activity until it ends.
    pub fn set_activity(&mut self, activity: ActivityId) {
        self.wants.activity = Some(activity);
    }

    /// Ask the step to hold a stance until it ends.
    pub fn set_stance(&mut self, stance: StanceId) {
        self.wants.stance = Some(stance);
    }

    /// Ask the step to hold a look target until it ends.
    pub fn set_look(&mut self, look: LookTarget) {
        self.wants.look = Some(look);
    }

    /// Ask the step to hold a gesture until it ends.
    pub fn set_gesture(&mut self, gesture: GestureId) {
        self.wants.gesture = Some(gesture);
    }

    /// Ask the step to hold a reach target until it ends.
    pub fn set_reach(&mut self, reach: ReachTarget) {
        self.wants.reach = Some(reach);
    }

    /// Ask the step to hold a support until it ends.
    pub fn set_support(&mut self, support: SupportId) {
        self.wants.support = Some(support);
    }

    /// Send a game event from this step (joined in entity order at the end of the act pass).
    pub fn send_event(&mut self, event: Evt) {
        self.events.push((self.character, event));
    }
}

/// Context passed to a game's own step ending function (called once, with the ending).
pub struct EndStepCtx<'a, Ctx, Char, Val, Evt> {
    pub(crate) character: Entity,
    pub(crate) tick: u64,
    pub(crate) started_tick: u64,
    pub(crate) dt: Number,
    pub(crate) about: About,
    pub(crate) about_place: Option<Vector3>,
    pub(crate) spot: Option<SpotRef>,
    pub(crate) spot_place: Option<Vector3>,
    pub(crate) carried: Option<Entity>,
    pub(crate) held_body: Option<Entity>,
    pub(crate) link: Option<NavLink>,
    pub(crate) gate: Option<NavGate>,
    pub(crate) world: &'a Ctx,
    pub(crate) seed: u64,
    /// Mutable access to the character's own component(s).
    pub character_data: &'a mut Char,
    /// Mutable access to the routine's shared value.
    pub routine_value: &'a mut Val,
    pub(crate) events: &'a mut Vec<(Entity, Evt)>,
}

impl<Ctx, Char, Val, Evt> EndStepCtx<'_, Ctx, Char, Val, Evt> {
    /// Read-only step view as the step left it.
    pub fn view(&self) -> StepView<'_, Ctx, Val> {
        StepView {
            character: self.character,
            tick: self.tick,
            started_tick: self.started_tick,
            elapsed_ticks: self.tick.saturating_sub(self.started_tick),
            dt: self.dt,
            about: self.about,
            about_place: self.about_place,
            spot: self.spot,
            spot_place: self.spot_place,
            carried: self.carried,
            held_body: self.held_body,
            link: self.link,
            gate: self.gate,
            value: self.routine_value,
            world: self.world,
            seed: self.seed,
        }
    }

    /// Send a game event from the ending function.
    pub fn send_event(&mut self, event: Evt) {
        self.events.push((self.character, event));
    }
}

/// An argument to an engine step: either a fixed value or a read-only function asked once when
/// the step begins.
pub enum Arg<T, Ctx, Val> {
    /// A fixed value.
    Value(T),
    /// A read-only function asked once on the tick the step begins.
    Ask(fn(&StepView<'_, Ctx, Val>) -> T),
}

impl<T: Copy, Ctx, Val> Clone for Arg<T, Ctx, Val> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Copy, Ctx, Val> Copy for Arg<T, Ctx, Val> {}

impl<T: fmt::Debug, Ctx, Val> fmt::Debug for Arg<T, Ctx, Val> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(v) => f.debug_tuple("Value").field(v).finish(),
            Self::Ask(_) => f.write_str("Ask(fn)"),
        }
    }
}

impl<T: Copy, Ctx, Val> Arg<T, Ctx, Val> {
    /// Evaluate the argument on the tick the step begins.
    pub fn resolve(&self, view: &StepView<'_, Ctx, Val>) -> T {
        match *self {
            Self::Value(v) => v,
            Self::Ask(f) => f(view),
        }
    }
}

/// Where a go-to step goes.
pub enum GoTarget<Ctx, Val> {
    /// A fixed point.
    Point(Vector3),
    /// A point asked once from a read-only function when the step begins.
    Asked(fn(&StepView<'_, Ctx, Val>) -> Vector3),
    /// An entity, read on every tick so moving entities are followed.
    Entity(Entity),
    /// Whatever the routine is about (follows moving entities and spots).
    About,
    /// A specific spot, read on every tick so spots on moving owners are followed.
    Spot(SpotRef),
    /// The spot the routine (or enclosing outer routine) holds, read on every tick.
    HeldSpot,
}

/// Predicate refusing specific smart-object owners during a spot search.
pub type OwnerRefuseFn<Ctx, Val> = fn(&StepView<'_, Ctx, Val>, Owner) -> bool;

/// Tick callback for a game-defined custom step.
pub type CustomRunFn<Ctx, Char, State, Val, Evt> =
    fn(&mut CustomStepCtx<'_, Ctx, Char, Val, Evt>, &mut State, u64) -> StepOutcome;

/// Ending callback for a game-defined custom step.
pub type CustomEndFn<Ctx, Char, State, Val, Evt> =
    fn(&mut EndStepCtx<'_, Ctx, Char, Val, Evt>, Ending, &State);

/// Which entity a pick-up or hold-body step targets.
pub enum EntityTarget<Ctx, Val> {
    /// A fixed entity.
    Entity(Entity),
    /// The entity the routine is about (`About::Entity`).
    About,
    /// An entity asked once from a read-only function when the step begins.
    Asked(fn(&StepView<'_, Ctx, Val>) -> Option<Entity>),
}

/// Which spot a claiming step claims.
pub enum ClaimTarget<Ctx, Val> {
    /// Nearest free spot matching the tag and optional filters.
    Nearest {
        /// Required spot tag (fixed or asked once at step start).
        tag: Arg<SpotTag, Ctx, Val>,
        /// Maximum search radius.
        radius: Number,
        /// Minimum search distance (zero for no minimum).
        least: Number,
        /// Optional single owner restriction.
        owner: Option<Owner>,
        /// Optional owner refusal predicate.
        refuse: Option<OwnerRefuseFn<Ctx, Val>>,
    },
    /// The exact spot the choice / routine is about (`About::Spot`).
    AboutSpot,
}

/// Target for [`StepKind::AsleepUntil`]: sleep until a simulation tick or a day-clock moment.
pub enum SleepUntil<Ctx, Val> {
    /// Sleep until this simulation tick.
    Tick(Arg<u64, Ctx, Val>),
    /// Sleep until the host's [`crate::DayClock`] reaches this moment.
    Moment(Arg<Number, Ctx, Val>),
}

/// The kind of one step in a routine.
pub enum StepKind<Ctx = (), Char = (), State = (), Val = (), Evt = ()> {
    /// Walk to a target within `arrival` distance.
    GoTo {
        /// Destination.
        target: GoTarget<Ctx, Val>,
        /// Arrival distance threshold.
        arrival: Number,
        /// Optional pace (defaults to walk).
        pace: Option<Arg<Pace, Ctx, Val>>,
        /// Optional navigation query filter.
        filter: Option<Arg<QueryFilter, Ctx, Val>>,
        /// If true, a despawned target entity ends the step as `Succeeded` instead of `Failed(Gone)`.
        succeed_when_gone: bool,
    },
    /// Claim a spot, walk to it, and stand on it.
    ClaimAndGo {
        /// Which spot to claim.
        target: ClaimTarget<Ctx, Val>,
        /// Arrival distance threshold.
        arrival: Number,
        /// Optional pace.
        pace: Option<Arg<Pace, Ctx, Val>>,
        /// Optional query filter.
        filter: Option<Arg<QueryFilter, Ctx, Val>>,
        /// If true, the character keeps the claim after the routine ends.
        keep: bool,
    },
    /// Claim a spot without walking to it (sets no steering want).
    ClaimSpot {
        /// Which spot to claim.
        target: ClaimTarget<Ctx, Val>,
        /// If true, the character keeps the claim after the routine ends.
        keep: bool,
    },
    /// Release the spot held by the routine (or a kept spot). Succeeds if none is held.
    LeaveSpot,
    /// Wait for a number of ticks.
    Wait {
        /// Length in ticks.
        duration: Arg<u64, Ctx, Val>,
    },
    /// Wait until the host's [`crate::DayClock`] reaches at least `moment`.
    WaitUntilMoment {
        /// Target day-clock moment.
        moment: Arg<Number, Ctx, Val>,
    },
    /// Make the character Dormant until a tick or day-clock moment; succeeds on the tick it wakes.
    AsleepUntil {
        /// Tick or day-clock moment until which the character sleeps.
        until: SleepUntil<Ctx, Val>,
    },
    /// Perform an activity for a number of ticks.
    ActivityFor {
        /// Activity to hold.
        activity: Arg<ActivityId, Ctx, Val>,
        /// Length in ticks.
        duration: Arg<u64, Ctx, Val>,
    },
    /// Perform an activity until a condition holds.
    ActivityUntil {
        /// Activity to hold.
        activity: Arg<ActivityId, Ctx, Val>,
        /// Condition checked every tick; succeeds on the first tick it returns true.
        until: fn(&StepView<'_, Ctx, Val>) -> bool,
    },
    /// Hold a stance for a number of ticks (or indefinitely if `duration` is `None`).
    Stance {
        /// Stance to hold.
        stance: Arg<StanceId, Ctx, Val>,
        /// Optional length in ticks.
        duration: Option<Arg<u64, Ctx, Val>>,
    },
    /// Hold a look target for a number of ticks (or indefinitely if `duration` is `None`).
    Look {
        /// Look target to hold.
        target: Arg<LookTarget, Ctx, Val>,
        /// Optional length in ticks.
        duration: Option<Arg<u64, Ctx, Val>>,
    },
    /// Hold a gesture for a number of ticks (or indefinitely if `duration` is `None`).
    Gesture {
        /// Gesture to hold.
        gesture: Arg<GestureId, Ctx, Val>,
        /// Optional length in ticks.
        duration: Option<Arg<u64, Ctx, Val>>,
    },
    /// Hold a reach target for a number of ticks (or indefinitely if `duration` is `None`).
    Reach {
        /// Reach target to hold.
        target: Arg<ReachTarget, Ctx, Val>,
        /// Optional length in ticks.
        duration: Option<Arg<u64, Ctx, Val>>,
    },
    /// Hold a support for a number of ticks (or indefinitely if `duration` is `None`).
    Support {
        /// Support to hold.
        support: Arg<SupportId, Ctx, Val>,
        /// Optional length in ticks.
        duration: Option<Arg<u64, Ctx, Val>>,
    },
    /// Pursue a moving target within `arrival` distance, crossing nav links and gates on the way.
    Pursue {
        /// Destination target (typically an entity or `About`).
        target: GoTarget<Ctx, Val>,
        /// Arrival distance threshold.
        arrival: Number,
        /// Look-ahead horizon in seconds.
        horizon: Number,
        /// Optional pace (defaults to run).
        pace: Option<Arg<Pace, Ctx, Val>>,
        /// Optional navigation query filter.
        filter: Option<Arg<QueryFilter, Ctx, Val>>,
        /// If true, a despawned target entity ends the step as `Succeeded` instead of `Failed(Gone)`.
        succeed_when_gone: bool,
    },
    /// Claim a thing on the tick the step begins, walk to it, and ask the host to attach it on
    /// arriving within `arrival` distance.
    PickUp {
        /// Thing entity to pick up.
        target: EntityTarget<Ctx, Val>,
        /// Arrival distance threshold.
        arrival: Number,
        /// Optional pace (defaults to walk).
        pace: Option<Arg<Pace, Ctx, Val>>,
        /// Optional navigation query filter.
        filter: Option<Arg<QueryFilter, Ctx, Val>>,
    },
    /// Put down the carried thing the routine holds, at the carrier's place or the held spot's
    /// place when `at_held_spot` is true.
    PutDown {
        /// If true and the routine holds a spot, put the thing down at the held spot's place.
        at_held_spot: bool,
    },
    /// Claim another character's body on the tick the step begins and hold it until `LetGo` or the
    /// routine ends.
    HoldBody {
        /// Target character entity to hold.
        target: EntityTarget<Ctx, Val>,
        /// How the holder moves the held body while held.
        mode: HoldMode,
    },
    /// Release the body the routine holds. Succeeds if none is held.
    LetGo,
    /// Forget the percept the routine is about (taking it out of memory on this tick while the
    /// routine carries on about its last place without ending as lost). Succeeds and changes
    /// nothing when the routine is about an entity, spot, point, or nothing.
    ForgetTarget,
    /// Emit a noise request (allowed in overlays as well as main routines).
    Noise {
        /// Game-assigned noise kind.
        kind: u16,
        /// Hearing radius.
        radius: Number,
        /// If true, tell hearers the percept this character's choice is about (or of the entity
        /// the choice is about, if held in memory).
        tell_target: bool,
    },
    /// Steer by a steering want until a condition holds.
    Steer {
        /// Steering want to apply.
        want: Want,
        /// Optional pace.
        pace: Option<Arg<Pace, Ctx, Val>>,
        /// Condition checked each tick; succeeds on the first tick it returns true.
        until: fn(&StepView<'_, Ctx, Val>) -> bool,
    },
    /// Send a game event made by a read-only function (sends nothing if it returns `None`).
    SendEvent {
        /// Event constructor asked once when the step runs.
        make: fn(&StepView<'_, Ctx, Val>) -> Option<Evt>,
    },
    /// A game's own step with small state and optional ending function.
    Custom {
        /// Called when the step begins and on each tick it runs, told ticks since it last ran.
        run: CustomRunFn<Ctx, Char, State, Val, Evt>,
        /// Called exactly once when the step ends, with whichever of the four endings occurred.
        end: Option<CustomEndFn<Ctx, Char, State, Val, Evt>>,
    },
    /// Nesting form 2: a routine as a step, with a repeat mode.
    SubRoutine {
        /// Steps of the inner routine.
        steps: Vec<Step<Ctx, Char, State, Val, Evt>>,
        /// How many times or under what condition to repeat.
        repeat: Repeat,
    },
    /// Nesting form 3: try alternatives in order until one succeeds.
    FirstThatCan {
        /// Alternatives tried in order.
        alternatives: Vec<Step<Ctx, Char, State, Val, Evt>>,
    },
    /// Nesting form 4: run a side step beside a main step; side is interrupted when main ends.
    Alongside {
        /// The main step.
        main: Box<Step<Ctx, Char, State, Val, Evt>>,
        /// The side step.
        side: Box<Step<Ctx, Char, State, Val, Evt>>,
    },
}

/// One step in a routine, with its name, kind, optional time limit, choice hold, and exit
/// activities.
pub struct Step<Ctx = (), Char = (), State = (), Val = (), Evt = ()> {
    /// Human-readable name shown in records and failure reports.
    pub name: &'static str,
    /// Stable flat index assigned when the routine is declared in a [`RoutineSet`].
    pub(crate) index: u16,
    /// What the step does.
    pub kind: StepKind<Ctx, Char, State, Val, Evt>,
    /// Optional time limit in ticks; times out on the first tick strictly past this limit.
    pub time_limit: Option<u64>,
    /// Whether this step holds the character's scored choice until it ends.
    pub hold_choice: bool,
    /// Whether this step moves the character's body directly (sets `Want::MovedByGame` while it
    /// runs and gives the body back when it ends).
    pub moves_body: bool,
    /// Optional exit activity played on any ending (or non-interrupt endings when `interrupt_exit`
    /// is also set).
    pub exit: Option<ExitActivity>,
    /// Optional second exit activity played specifically when ended as `Interrupted`.
    pub interrupt_exit: Option<ExitActivity>,
}

impl<Ctx, Char, State, Val, Evt> Step<Ctx, Char, State, Val, Evt> {
    /// Construct a step with a name and kind.
    pub fn new(name: &'static str, kind: StepKind<Ctx, Char, State, Val, Evt>) -> Self {
        Self {
            name,
            index: 0,
            kind,
            time_limit: None,
            hold_choice: false,
            moves_body: false,
            exit: None,
            interrupt_exit: None,
        }
    }

    /// Set a time limit in ticks.
    #[must_use]
    pub fn with_time_limit(mut self, ticks: u64) -> Self {
        self.time_limit = Some(ticks);
        self
    }

    /// Mark this step as holding the choice until it ends.
    #[must_use]
    pub fn holding_choice(mut self) -> Self {
        self.hold_choice = true;
        self
    }

    /// Mark this step as moving the character's body directly (`Want::MovedByGame` while running).
    #[must_use]
    pub fn moving_body(mut self) -> Self {
        self.moves_body = true;
        self
    }

    /// Set an exit activity played when this step ends.
    #[must_use]
    pub fn with_exit(mut self, activity: ActivityId, ticks: u32) -> Self {
        self.exit = Some(ExitActivity { activity, ticks });
        self
    }

    /// Set a second exit activity played when this step ends as interrupted.
    #[must_use]
    pub fn with_interrupt_exit(mut self, activity: ActivityId, ticks: u32) -> Self {
        self.interrupt_exit = Some(ExitActivity { activity, ticks });
        self
    }

    pub(crate) fn depth(&self) -> usize {
        match &self.kind {
            StepKind::SubRoutine { steps, .. } => {
                1 + steps.iter().map(Self::depth).max().unwrap_or(0)
            }
            StepKind::FirstThatCan { alternatives } => {
                1 + alternatives.iter().map(Self::depth).max().unwrap_or(0)
            }
            StepKind::Alongside { main, side } => 1 + main.depth().max(side.depth()),
            _ => 1,
        }
    }

    /// Maximum depth of any route-following step (`GoTo`, `ClaimAndGo`, `Pursue`) inside this
    /// step, or `0` if none is present.
    pub(crate) fn max_route_step_depth(&self, at_depth: usize) -> usize {
        match &self.kind {
            StepKind::GoTo { .. } | StepKind::ClaimAndGo { .. } | StepKind::Pursue { .. } => {
                at_depth
            }
            StepKind::SubRoutine { steps, .. } => steps
                .iter()
                .map(|s| s.max_route_step_depth(at_depth + 1))
                .max()
                .unwrap_or(0),
            StepKind::FirstThatCan { alternatives } => alternatives
                .iter()
                .map(|s| s.max_route_step_depth(at_depth + 1))
                .max()
                .unwrap_or(0),
            StepKind::Alongside { main, side } => main
                .max_route_step_depth(at_depth + 1)
                .max(side.max_route_step_depth(at_depth + 1)),
            _ => 0,
        }
    }

    /// First step naming an exit activity, if any.
    pub(crate) fn first_exit_step(&self) -> Option<&'static str> {
        if self.exit.is_some() || self.interrupt_exit.is_some() {
            return Some(self.name);
        }
        match &self.kind {
            StepKind::SubRoutine { steps, .. } => steps.iter().find_map(Self::first_exit_step),
            StepKind::FirstThatCan { alternatives } => {
                alternatives.iter().find_map(Self::first_exit_step)
            }
            StepKind::Alongside { main, side } => {
                main.first_exit_step().or_else(|| side.first_exit_step())
            }
            _ => None,
        }
    }

    /// First step disallowed in an overlay routine, if any.
    pub(crate) fn first_disallowed_overlay_step(&self) -> Option<&'static str> {
        if self.hold_choice
            || self.moves_body
            || self.exit.is_some()
            || self.interrupt_exit.is_some()
        {
            return Some(self.name);
        }
        match &self.kind {
            StepKind::Look { .. }
            | StepKind::Gesture { .. }
            | StepKind::Reach { .. }
            | StepKind::Noise { .. }
            | StepKind::SendEvent { .. }
            | StepKind::Wait { .. }
            | StepKind::Custom { .. } => None,
            StepKind::SubRoutine { steps, .. } => {
                steps.iter().find_map(Self::first_disallowed_overlay_step)
            }
            StepKind::FirstThatCan { alternatives } => alternatives
                .iter()
                .find_map(Self::first_disallowed_overlay_step),
            StepKind::Alongside { main, side } => main
                .first_disallowed_overlay_step()
                .or_else(|| side.first_disallowed_overlay_step()),
            StepKind::GoTo { .. }
            | StepKind::ClaimAndGo { .. }
            | StepKind::ClaimSpot { .. }
            | StepKind::LeaveSpot
            | StepKind::Pursue { .. }
            | StepKind::PickUp { .. }
            | StepKind::PutDown { .. }
            | StepKind::HoldBody { .. }
            | StepKind::LetGo
            | StepKind::ForgetTarget
            | StepKind::WaitUntilMoment { .. }
            | StepKind::AsleepUntil { .. }
            | StepKind::ActivityFor { .. }
            | StepKind::ActivityUntil { .. }
            | StepKind::Stance { .. }
            | StepKind::Support { .. }
            | StepKind::Steer { .. } => Some(self.name),
        }
    }

    /// First step that waits on the day clock, if any.
    pub(crate) fn first_day_clock_step(&self) -> Option<&'static str> {
        match &self.kind {
            StepKind::WaitUntilMoment { .. }
            | StepKind::AsleepUntil {
                until: SleepUntil::Moment(_),
            } => Some(self.name),
            StepKind::SubRoutine { steps, .. } => steps.iter().find_map(Self::first_day_clock_step),
            StepKind::FirstThatCan { alternatives } => {
                alternatives.iter().find_map(Self::first_day_clock_step)
            }
            StepKind::Alongside { main, side } => main
                .first_day_clock_step()
                .or_else(|| side.first_day_clock_step()),
            _ => None,
        }
    }

    /// Whether this step (or any nested step inside it) is declared as moving the body.
    pub(crate) fn contains_moving_body_step(&self) -> bool {
        if self.moves_body {
            return true;
        }
        match &self.kind {
            StepKind::SubRoutine { steps, .. } => steps.iter().any(Self::contains_moving_body_step),
            StepKind::FirstThatCan { alternatives } => {
                alternatives.iter().any(Self::contains_moving_body_step)
            }
            StepKind::Alongside { main, side } => {
                main.contains_moving_body_step() || side.contains_moving_body_step()
            }
            _ => false,
        }
    }

    pub(crate) fn assign_indices(&mut self, names: &mut Vec<&'static str>) {
        self.index = u16::try_from(names.len()).unwrap_or(u16::MAX);
        names.push(self.name);
        match &mut self.kind {
            StepKind::SubRoutine { steps, .. } => {
                for child in steps {
                    child.assign_indices(names);
                }
            }
            StepKind::FirstThatCan { alternatives } => {
                for alt in alternatives {
                    alt.assign_indices(names);
                }
            }
            StepKind::Alongside { main, side } => {
                main.assign_indices(names);
                side.assign_indices(names);
            }
            _ => {}
        }
    }
}

/// A declared routine: an ordered list of steps, with an optional overall time limit.
pub struct Routine<Ctx = (), Char = (), State = (), Val = (), Evt = ()> {
    /// Routine identifier (an option or a standalone name).
    pub id: RoutineId,
    /// Human-readable name shown in records.
    pub name: &'static str,
    /// Ordered list of steps (nesting form 1: one after another).
    pub steps: Vec<Step<Ctx, Char, State, Val, Evt>>,
    /// Optional routine-wide time limit in ticks.
    pub time_limit: Option<u64>,
}

impl<Ctx, Char, State, Val, Evt> Routine<Ctx, Char, State, Val, Evt> {
    /// Create a routine for a scored choice option.
    pub fn for_option(
        option: OptionId,
        name: &'static str,
        steps: Vec<Step<Ctx, Char, State, Val, Evt>>,
    ) -> Self {
        Self {
            id: RoutineId::Option(option),
            name,
            steps,
            time_limit: None,
        }
    }

    /// Create a standalone named routine, started by a rule.
    pub fn named(
        id: u16,
        name: &'static str,
        steps: Vec<Step<Ctx, Char, State, Val, Evt>>,
    ) -> Self {
        Self {
            id: RoutineId::Named(id),
            name,
            steps,
            time_limit: None,
        }
    }

    /// Create a crossing routine for a kind of navigation link.
    pub fn for_crossing(
        kind: NavLinkKind,
        name: &'static str,
        steps: Vec<Step<Ctx, Char, State, Val, Evt>>,
    ) -> Self {
        Self {
            id: RoutineId::Crossing(kind),
            name,
            steps,
            time_limit: None,
        }
    }

    /// Create a gate routine for a kind of navigation gate.
    pub fn for_gate(
        kind: NavGateKind,
        name: &'static str,
        steps: Vec<Step<Ctx, Char, State, Val, Evt>>,
    ) -> Self {
        Self {
            id: RoutineId::Gate(kind),
            name,
            steps,
            time_limit: None,
        }
    }

    /// Set a routine-wide time limit in ticks.
    #[must_use]
    pub fn with_time_limit(mut self, ticks: u64) -> Self {
        self.time_limit = Some(ticks);
        self
    }

    /// Compute the maximum nesting depth of this routine.
    pub fn depth(&self) -> usize {
        self.steps.iter().map(Step::depth).max().unwrap_or(0)
    }

    /// Maximum depth of any route-following step (`GoTo`, `ClaimAndGo`, `Pursue`) in this routine.
    pub fn max_route_step_depth(&self) -> usize {
        self.steps
            .iter()
            .map(|s| s.max_route_step_depth(1))
            .max()
            .unwrap_or(0)
    }

    /// Whether any step in this routine is declared as moving the body.
    pub fn contains_moving_body_step(&self) -> bool {
        self.steps.iter().any(Step::contains_moving_body_step)
    }
}

/// All routines declared for a scene. Immutable description, identical on every machine, not
/// world state.
pub struct RoutineSet<Ctx = (), Char = (), State = (), Val = (), Evt = ()> {
    routines: Vec<Routine<Ctx, Char, State, Val, Evt>>,
    step_names: Vec<&'static str>,
}

impl<Ctx, Char, State, Val, Evt> Default for RoutineSet<Ctx, Char, State, Val, Evt> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Ctx, Char, State, Val, Evt> RoutineSet<Ctx, Char, State, Val, Evt> {
    /// An empty routine set.
    pub fn new() -> Self {
        Self {
            routines: Vec::new(),
            step_names: Vec::new(),
        }
    }

    /// Validate that no declared routine uses a day-clock wait when `has_day_clock` is false.
    ///
    /// # Errors
    /// [`RoutineError::MissingDayClock`] naming the first offending routine and step.
    pub fn validate_clock(&self, has_day_clock: bool) -> Result<(), RoutineError> {
        if has_day_clock {
            return Ok(());
        }
        for routine in &self.routines {
            if let Some(step) = routine.steps.iter().find_map(Step::first_day_clock_step) {
                return Err(RoutineError::MissingDayClock {
                    routine: routine.name,
                    step,
                });
            }
        }
        Ok(())
    }

    /// Declare a routine in the set.
    ///
    /// # Errors
    /// Refuses an empty routine, a duplicate ID, nesting deeper than [`MAX_ROUTINE_DEPTH`]
    /// (counting declared crossings toward the depth of route-following steps), or a crossing/gate
    /// routine containing a step that names an exit activity.
    pub fn declare(
        &mut self,
        mut routine: Routine<Ctx, Char, State, Val, Evt>,
    ) -> Result<(), RoutineError> {
        if routine.steps.is_empty() {
            return Err(RoutineError::Empty { name: routine.name });
        }
        if self.routines.iter().any(|r| r.id == routine.id) {
            return Err(RoutineError::Duplicate { id: routine.id });
        }
        let depth = routine.depth();
        if depth > MAX_ROUTINE_DEPTH {
            return Err(RoutineError::TooDeep {
                name: routine.name,
                depth,
            });
        }
        let is_crossing = matches!(routine.id, RoutineId::Crossing(_) | RoutineId::Gate(_));
        if is_crossing {
            if let Some(step) = routine.steps.iter().find_map(Step::first_exit_step) {
                return Err(RoutineError::ExitInCrossing {
                    routine: routine.name,
                    step,
                });
            }
            for existing in &self.routines {
                if !matches!(existing.id, RoutineId::Crossing(_) | RoutineId::Gate(_)) {
                    let route_depth = existing.max_route_step_depth();
                    if route_depth > 0 && route_depth + depth > MAX_ROUTINE_DEPTH {
                        return Err(RoutineError::TooDeep {
                            name: existing.name,
                            depth: route_depth + depth,
                        });
                    }
                }
            }
        } else {
            let max_crossing_depth = self
                .routines
                .iter()
                .filter(|r| matches!(r.id, RoutineId::Crossing(_) | RoutineId::Gate(_)))
                .map(Routine::depth)
                .max()
                .unwrap_or(0);
            if max_crossing_depth > 0 {
                let route_depth = routine.max_route_step_depth();
                if route_depth > 0 && route_depth + max_crossing_depth > MAX_ROUTINE_DEPTH {
                    return Err(RoutineError::TooDeep {
                        name: routine.name,
                        depth: route_depth + max_crossing_depth,
                    });
                }
            }
        }
        for step in &mut routine.steps {
            step.assign_indices(&mut self.step_names);
        }
        self.routines.push(routine);
        Ok(())
    }

    /// Declare an overlay routine, refusing any step that moves, claims, carries, sets an activity
    /// or stance, steers, or holds the choice.
    ///
    /// # Errors
    /// [`RoutineError::DisallowedInOverlay`] or any error from [`Self::declare`].
    pub fn declare_overlay(
        &mut self,
        routine: Routine<Ctx, Char, State, Val, Evt>,
    ) -> Result<(), RoutineError> {
        if let Some(step) = routine
            .steps
            .iter()
            .find_map(Step::first_disallowed_overlay_step)
        {
            return Err(RoutineError::DisallowedInOverlay {
                routine: routine.name,
                step,
            });
        }
        self.declare(routine)
    }

    /// Look up a declared crossing routine for `kind`.
    pub fn crossing_for(&self, kind: NavLinkKind) -> Option<&Routine<Ctx, Char, State, Val, Evt>> {
        self.get(RoutineId::Crossing(kind))
    }

    /// Look up a declared gate routine for `kind`.
    pub fn gate_for(&self, kind: NavGateKind) -> Option<&Routine<Ctx, Char, State, Val, Evt>> {
        self.get(RoutineId::Gate(kind))
    }

    /// Look up a declared routine by ID.
    pub fn get(&self, id: RoutineId) -> Option<&Routine<Ctx, Char, State, Val, Evt>> {
        self.routines.iter().find(|r| r.id == id)
    }

    /// Whether an option has a declared routine.
    pub fn has_option(&self, option: OptionId) -> bool {
        self.get(RoutineId::Option(option)).is_some()
    }

    /// Look up a step's name by its assigned flat index.
    pub fn step_name(&self, index: u16) -> &'static str {
        self.step_names
            .get(usize::from(index))
            .copied()
            .unwrap_or("?")
    }

    /// Look up a routine's name by ID.
    pub fn routine_name(&self, id: RoutineId) -> &'static str {
        self.get(id).map_or("?", |r| r.name)
    }
}

impl StateEncode for RoutineId {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Option(OptionId(id)) => {
                0_u8.encode(digest);
                id.encode(digest);
            }
            Self::Named(id) => {
                1_u8.encode(digest);
                id.encode(digest);
            }
            Self::Crossing(kind) => {
                2_u8.encode(digest);
                kind.encode(digest);
            }
            Self::Gate(kind) => {
                3_u8.encode(digest);
                kind.encode(digest);
            }
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for RoutineId {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Option(OptionId(u16::decode(reader)?)),
            1 => Self::Named(u16::decode(reader)?),
            2 => Self::Crossing(NavLinkKind::decode(reader)?),
            3 => Self::Gate(NavGateKind::decode(reader)?),
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for FailReason {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::NoWay => 0_u8.encode(digest),
            Self::NoSpot => 1_u8.encode(digest),
            Self::SpotLost => 2_u8.encode(digest),
            Self::Gone => 3_u8.encode(digest),
            Self::Lost => 4_u8.encode(digest),
            Self::Game(id) => {
                5_u8.encode(digest);
                id.encode(digest);
            }
            Self::Taken => 6_u8.encode(digest),
            Self::TimedOut => 7_u8.encode(digest),
        }
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for FailReason {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::NoWay,
            1 => Self::NoSpot,
            2 => Self::SpotLost,
            3 => Self::Gone,
            4 => Self::Lost,
            5 => Self::Game(u16::decode(reader)?),
            6 => Self::Taken,
            7 => Self::TimedOut,
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for RoutineFailure {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.option.0.encode(digest);
        self.step_index.encode(digest);
        match self.reason {
            Some(r) => {
                true.encode(digest);
                r.encode(digest);
            }
            None => false.encode(digest),
        }
        self.timed_out.encode(digest);
        self.tick.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for RoutineFailure {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let option = OptionId(u16::decode(reader)?);
        let step_index = u16::decode(reader)?;
        let reason = if bool::decode(reader)? {
            Some(FailReason::decode(reader)?)
        } else {
            None
        };
        let timed_out = bool::decode(reader)?;
        let tick = u64::decode(reader)?;
        Ok(Self {
            option,
            step_index,
            reason,
            timed_out,
            tick,
        })
    }
}
