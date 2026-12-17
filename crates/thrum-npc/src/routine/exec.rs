//! Execution of routines in the act pass, two-phase spot settlement, rule-started routines,
//! despawn handling, and choice integration.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    About, BaseMover, BodyReleased, CarryCommand, Choice, ClaimEnded, ClaimRequests, DayClock,
    Entity, ForceDormant, HoldRefused, HoldRequests, Holds, Memory, Mind, Noise, NpcError, Reason,
    Scoring, SpotRef, Spots, SteeringWant, ThinkView, Tier, TierConfig, TierCounts, ToldPercept,
    Wake, Want, Why, decide_mover, n, think,
};

pub(super) use super::steps::find_claim_target;

use super::{
    crossing::{
        CrossingTick, DefaultCrossingRequest, OpenGateRequest, close_crossing_if_active,
        step_crossing_or_gate,
    },
    cursor::{ActiveRoutine, AfterExit, Cursor, ExitState, FrameState, PendingStart, SideStack},
    record::{ActiveStepRecord, Doing, EndedRecord, ExitRecord, RunningRecord},
    side::{close_side_if_active, finish_side_claims, run_side_steps},
    steps::{enclosing_subroutine_depth, run_move_or_claim_leaf},
    types::{
        CustomStepCtx, EndStepCtx, Ending, ExitActivity, FailReason, Repeat, RoutineFailure,
        RoutineId, RoutineSet, SleepUntil, StartRefused, Step, StepKind, StepOutcome, StepView,
    },
    wants::{ActivityId, CharacterWants, NavGate, NavLink, RouteStatus, WantSet},
};

/// Noise request emitted by `StepKind::Noise` during an act pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseRequest {
    /// Character that made the noise.
    pub character: Entity,
    /// Game-defined noise kind.
    pub kind: u16,
    /// Hearing radius.
    pub radius: Number,
    /// Position where the noise was made.
    pub place: Vector3,
    /// Optional percept carried by this noise when `tell_target` was requested.
    pub telling: Option<ToldPercept>,
}

impl NoiseRequest {
    /// Convert this act-pass noise request into a [`Noise`] for the sense pass.
    ///
    /// # Errors
    /// [`NpcError::Senses`] when `radius`, `place`, or `telling` is invalid.
    pub fn to_noise(self) -> Result<Noise, NpcError> {
        let mut noise = Noise::new(self.place, self.radius, self.kind, Some(self.character))?;
        if let Some(told) = self.telling {
            noise = noise.with_told(told);
            noise.validate()?;
        }
        Ok(noise)
    }
}

/// Sleep request emitted by `StepKind::AsleepUntil` so the host marks the character Dormant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SleepRequest {
    /// Character requesting dormancy.
    pub character: Entity,
    /// Until-tick or until-moment dormant limit.
    pub until: ForceDormant,
}

/// Event emitted by the act pass when a routine ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoutineEnded {
    /// Character whose routine ended.
    pub character: Entity,
    /// The routine's option or standalone name ID.
    pub routine: RoutineId,
    /// How the routine ended.
    pub ending: Ending,
    /// For a failure, time-out, or interruption, the name of the step where it ended.
    pub step: Option<&'static str>,
    /// What the routine was about.
    pub about: About,
    /// The place what the routine was about had on the tick it ended.
    pub about_place: Option<Vector3>,
    /// The spot the routine held as it ended (before release).
    pub held_spot: Option<SpotRef>,
    /// The carried thing the routine held as it ended (before put-down).
    pub carried: Option<Entity>,
    /// The body the routine held as it ended (before let-go).
    pub held_body: Option<Entity>,
}

/// Per-worker / per-pass outbox collected in Phase 1 and settled in entity order in Phase 2.
#[derive(Clone, Debug)]
pub struct ActOutbox<Evt = ()> {
    /// Spot claims requested this pass, settled in entity order.
    pub claims: ClaimRequests,
    /// Spot releases requested this pass, applied before claims settle.
    pub releases: Vec<(Entity, SpotRef)>,
    /// Carried-thing and held-body claims requested this pass, settled in entity order.
    pub hold_requests: HoldRequests,
    /// Carried-thing and held-body releases `(holder, target, put_down_place)`.
    pub hold_releases: Vec<(Entity, Entity, Vector3)>,
    /// Carried-thing attach transitions `(carrier, thing)` on arrival.
    pub hold_attaches: Vec<(Entity, Entity)>,
    /// Host commands for attaching or putting down carried things.
    pub carry_commands: Vec<CarryCommand>,
    /// Events emitted when held bodies are released.
    pub body_released: Vec<BodyReleased>,
    /// Default crossing requests for links with no declared crossing routine.
    pub default_crossings: Vec<DefaultCrossingRequest>,
    /// One-shot open-gate requests for shut gates with no declared gate routine.
    pub open_gates: Vec<OpenGateRequest>,
    /// Noise requests emitted by `StepKind::Noise`.
    pub noises: Vec<NoiseRequest>,
    /// Sleep requests emitted by `StepKind::AsleepUntil`.
    pub sleep_requests: Vec<SleepRequest>,
    /// Game events sent by `SendEvent` or `Custom` steps and their ending functions.
    pub step_events: Vec<(Entity, Evt)>,
    /// One event for each routine that ended this pass.
    pub ended: Vec<RoutineEnded>,
}

impl<Evt> Default for ActOutbox<Evt> {
    fn default() -> Self {
        Self {
            claims: ClaimRequests::default(),
            releases: Vec::new(),
            hold_requests: HoldRequests::default(),
            hold_releases: Vec::new(),
            hold_attaches: Vec::new(),
            carry_commands: Vec::new(),
            body_released: Vec::new(),
            default_crossings: Vec::new(),
            open_gates: Vec::new(),
            noises: Vec::new(),
            sleep_requests: Vec::new(),
            step_events: Vec::new(),
            ended: Vec::new(),
        }
    }
}

impl<Evt> ActOutbox<Evt> {
    /// Merge another worker's outbox into this one.
    pub fn append(&mut self, other: &mut Self) {
        self.claims.append(&mut other.claims);
        self.releases.append(&mut other.releases);
        self.hold_requests.append(&mut other.hold_requests);
        self.hold_releases.append(&mut other.hold_releases);
        self.hold_attaches.append(&mut other.hold_attaches);
        self.carry_commands.append(&mut other.carry_commands);
        self.body_released.append(&mut other.body_released);
        self.default_crossings.append(&mut other.default_crossings);
        self.open_gates.append(&mut other.open_gates);
        self.noises.append(&mut other.noises);
        self.sleep_requests.append(&mut other.sleep_requests);
        self.step_events.append(&mut other.step_events);
        self.ended.append(&mut other.ended);
    }

    /// Clear all buffers for reuse on the next tick.
    pub fn clear(&mut self) {
        self.releases.clear();
        self.hold_requests.clear();
        self.hold_releases.clear();
        self.hold_attaches.clear();
        self.carry_commands.clear();
        self.body_released.clear();
        self.default_crossings.clear();
        self.open_gates.clear();
        self.noises.clear();
        self.sleep_requests.clear();
        self.step_events.clear();
        self.ended.clear();
    }
}

/// Read-only per-character inputs to the act pass.
pub struct ActInput<'a, Ctx> {
    /// The character.
    pub character: Entity,
    /// Committed position on this tick.
    pub position: Vector3,
    /// Current tick.
    pub tick: u64,
    /// Tick duration in seconds.
    pub dt: Number,
    /// Deterministic seed for keyed random draws.
    pub seed: u64,
    /// Route status written by the host's routes pass.
    pub route_status: RouteStatus,
    /// Committed smart object spots table.
    pub spots: &'a Spots,
    /// Read-only world/fixture context.
    pub world: &'a Ctx,
    /// Lookup for any entity's committed position (`None` if despawned).
    pub entity_place: &'a dyn Fn(Entity) -> Option<Vector3>,
}

/// Mutable per-character state updated by the act pass.
pub struct ActState<'a, Char = (), State = (), Val = (), Evt = ()> {
    /// Routine cursor (world state).
    pub cursor: &'a mut Cursor<State, Val>,
    /// Layered wants (world state).
    pub wants: &'a mut CharacterWants,
    /// Optional scored choice (world state).
    pub choice: Option<&'a mut Choice>,
    /// Character's own component(s) mutable by custom steps and ending functions.
    pub char_data: &'a mut Char,
    /// Outbox for claims, releases, step events and routine-ended events.
    pub outbox: &'a mut ActOutbox<Evt>,
    /// Optional diagnostic record (not world state).
    pub doing: Option<&'a mut Doing>,
    /// Optional committed holds table (carried things and held bodies).
    pub holds: Option<&'a Holds>,
    /// Optional character percept memory (world state), used for known targets, telling noises,
    /// and `StepKind::ForgetTarget`.
    pub memory: Option<&'a mut Memory>,
    /// Base mover for this character (engine walk or control function).
    pub base_mover: BaseMover,
    /// Optional host day clock for day-clock waits (`WaitUntilMoment`, `AsleepUntil`).
    pub day_clock: Option<&'a DayClock>,
}

impl<'a, Char, State, Val, Evt> ActState<'a, Char, State, Val, Evt> {
    /// Build an [`ActState`] with no choice, no `Doing` record, no `Holds` table, no `Memory`,
    /// and [`BaseMover::EngineWalk`].
    pub fn new(
        cursor: &'a mut Cursor<State, Val>,
        wants: &'a mut CharacterWants,
        char_data: &'a mut Char,
        outbox: &'a mut ActOutbox<Evt>,
    ) -> Self {
        Self {
            cursor,
            wants,
            choice: None,
            char_data,
            outbox,
            doing: None,
            holds: None,
            memory: None,
            base_mover: BaseMover::EngineWalk,
            day_clock: None,
        }
    }

    /// Attach the character's scored choice.
    #[must_use]
    pub fn with_choice(mut self, choice: &'a mut Choice) -> Self {
        self.choice = Some(choice);
        self
    }

    /// Attach an optional diagnostic `Doing` record.
    #[must_use]
    pub fn with_doing(mut self, doing: Option<&'a mut Doing>) -> Self {
        self.doing = doing;
        self
    }

    /// Attach the committed [`Holds`] table for carried things and held bodies.
    #[must_use]
    pub fn with_holds(mut self, holds: &'a Holds) -> Self {
        self.holds = Some(holds);
        self
    }

    /// Attach the character's percept [`Memory`].
    #[must_use]
    pub fn with_memory(mut self, memory: &'a mut Memory) -> Self {
        self.memory = Some(memory);
        self
    }

    /// Set the character's base mover (engine walk or control function).
    #[must_use]
    pub fn with_base_mover(mut self, base_mover: BaseMover) -> Self {
        self.base_mover = base_mover;
        self
    }

    /// Attach the host's [`DayClock`] for day-clock wait steps.
    #[must_use]
    pub fn with_day_clock(mut self, day_clock: Option<&'a DayClock>) -> Self {
        self.day_clock = day_clock;
        self
    }
}

/// Run the think pass for a character with a routine under simulation level of detail.
///
/// Dormant characters are never scored. Full, Reduced and Far characters are scored at their
/// tier's cadence (or immediately when marked to think now), recording the run in
/// `tier_counts.think`.
pub fn think_with_routine_tiered<Ctx, Char, State, Val, Evt>(
    character: Entity,
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    target: (&mut Choice, &mut Cursor<State, Val>),
    context: (Option<&Holds>, Option<&Memory>),
    tiered: (Tier, &TierConfig, &mut TierCounts),
    tick_mind: (u64, &Mind<'_>),
    scoring: (
        &mut Scoring,
        Option<&mut Why>,
        impl FnOnce(&ThinkView, &mut Scoring),
    ),
) -> bool {
    let (tier, config, tier_counts) = tiered;
    let (tick, mind) = tick_mind;
    let (scoring, why, score) = scoring;
    let Some(cadence) = config.think_cadence(tier, mind.cadence) else {
        target.0.changed = false;
        return false;
    };
    let tiered_mind = Mind { cadence, ..*mind };
    let ran = think_with_routine_and_memory(
        character,
        routines,
        target,
        context,
        tick,
        &tiered_mind,
        scoring,
        score,
        why,
    );
    if ran {
        tier_counts.think[tier.index()] += 1;
    }
    ran
}

/// Run the act pass for one character under simulation level of detail.
///
/// - [`Tier::Dormant`]: no step runs.
/// - [`Tier::Full`]: runs every tick.
/// - [`Tier::Reduced`] and [`Tier::Far`]: runs on the tier's interval (or on the tick the
///   character woke from Dormant), with custom steps told the exact ticks since they last ran.
///
/// Records the run in `tier_counts.act`. Returns whether the act pass ran this tick.
pub fn act_character_tiered<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
    tiered: (Tier, &TierConfig, &mut TierCounts),
    number: u32,
    woke_this_tick: bool,
) -> bool
where
    State: Default,
    Val: Default,
{
    let (tier, config, tier_counts) = tiered;
    if !config.act_due(tier, number, input.tick, woke_this_tick) {
        return false;
    }
    act_character(routines, input, state);
    tier_counts.act[tier.index()] += 1;
    true
}

/// Run the think pass for a character that may have a running routine or be held by another
/// character.
pub fn think_with_routine_and_holds<State, Val>(
    character: Entity,
    target: (&mut Choice, &mut Cursor<State, Val>),
    holds: Option<&Holds>,
    tick: u64,
    mind: &Mind<'_>,
    scoring: &mut Scoring,
    score: impl FnOnce(&ThinkView, &mut Scoring),
    why: Option<&mut Why>,
) -> bool {
    let (choice, cursor) = target;
    let body_holder = holds
        .and_then(|h| h.body_held_by(character))
        .map(|(h, _)| h);
    if body_holder.is_some() || cursor.holds_choice() {
        choice.changed = false;
        if body_holder.is_some() {
            // Keep Wake::LetGo armed so the character scores on its first think pass after
            // release regardless of cadence, with no commitment bonus or minimum stay.
            choice.wake = Some(Wake::LetGo);
        }
        if !choice.due(mind.cadence, tick) {
            return false;
        }
        let elapsed = tick.saturating_sub(choice.last);
        choice.last = tick;
        if body_holder.is_none() {
            choice.wake = None;
        }
        cursor.last_think_tick = tick;
        if let Some(why) = why {
            let reason = if let Some(holder) = body_holder {
                Reason::HeldByHolder(holder)
            } else if cursor
                .active
                .as_ref()
                .is_some_and(ActiveRoutine::crossing_holds_choice)
            {
                Reason::HeldByCrossing
            } else if cursor.step_holding_choice {
                Reason::HeldByStep
            } else {
                Reason::Held
            };
            *why = Why {
                character,
                tick,
                elapsed,
                before: choice.option.map(|o| (o, choice.about)),
                reason: Some(reason),
                bonus: mind.commitment.bonus,
                ..Why::default()
            };
        }
        return true;
    }
    let last_failure = cursor.last_failure;
    let ran = think(
        character,
        choice,
        tick,
        mind,
        scoring,
        |view, s| {
            let view = ThinkView {
                last_failure,
                ..*view
            };
            score(&view, s);
        },
        why,
    );
    if ran {
        cursor.last_think_tick = tick;
        cursor.last_failure = None;
    }
    ran
}

/// Run the think pass for a character that may have a running routine, holds, and percept memory.
///
/// If the active routine is about a percept that has left `memory` (and was not explicitly
/// forgotten by `StepKind::ForgetTarget`), marks the option done and records [`FailReason::Lost`]
/// before scoring so the scoring sees the failure and applies no bonus or minimum stay.
pub fn think_with_routine_and_memory<Ctx, Char, State, Val, Evt>(
    character: Entity,
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    target: (&mut Choice, &mut Cursor<State, Val>),
    context: (Option<&Holds>, Option<&Memory>),
    tick: u64,
    mind: &Mind<'_>,
    scoring: &mut Scoring,
    score: impl FnOnce(&ThinkView, &mut Scoring),
    why: Option<&mut Why>,
) -> bool {
    let (choice, cursor) = target;
    let (holds, memory) = context;
    let body_holder = holds
        .and_then(|h| h.body_held_by(character))
        .map(|(h, _)| h);
    let percept_lost = body_holder.is_none()
        && memory.is_some_and(|mem| {
            cursor.active.as_ref().is_some_and(|active| {
                !active.target_forgotten
                    && matches!(active.about, About::Percept { id, .. } if mem.by_id(id).is_none())
            })
        });
    if percept_lost {
        if let Some(active) = cursor.active.as_ref() {
            let step_index = if active.frames.is_empty() {
                0
            } else {
                resolve_step(routines, active.routine, &active.frames).index
            };
            if let RoutineId::Option(option) = active.routine {
                cursor.last_failure = Some(RoutineFailure {
                    option,
                    step_index,
                    reason: Some(FailReason::Lost),
                    timed_out: false,
                    tick,
                });
            }
            if active.rule_started {
                choice.wake = Some(Wake::LetGo);
            } else {
                choice.done();
            }
        }
        let last_failure = cursor.last_failure;
        let ran = think(
            character,
            choice,
            tick,
            mind,
            scoring,
            |view, s| {
                let view = ThinkView {
                    last_failure,
                    ..*view
                };
                score(&view, s);
            },
            why,
        );
        if ran {
            cursor.last_think_tick = tick;
            cursor.last_failure = None;
        }
        return ran;
    }
    think_with_routine_and_holds(
        character,
        (choice, cursor),
        holds,
        tick,
        mind,
        scoring,
        score,
        why,
    )
}

/// Run the think pass for a character that may have a running routine.
///
/// Respects choice holds from a running step or rule-started routine, passes `last_failure` to the
/// think function via [`ThinkView::last_failure`], and records `cursor.last_think_tick` so
/// `Repeat::Forever` knows when the character thought again.
pub fn think_with_routine<State, Val>(
    character: Entity,
    target: (&mut Choice, &mut Cursor<State, Val>),
    tick: u64,
    mind: &Mind<'_>,
    scoring: &mut Scoring,
    score: impl FnOnce(&ThinkView, &mut Scoring),
    why: Option<&mut Why>,
) -> bool {
    think_with_routine_and_holds(character, target, None, tick, mind, scoring, score, why)
}

/// Start a routine directly from a rule (an option's routine or a standalone named routine).
///
/// Interrupts any currently running routine (unless its running step holds the choice, in which
/// case this returns `Err(StartRefused::StepHoldsChoice)` and leaves the running routine
/// untouched). Holds the choice until the started routine ends.
///
/// # Errors
/// [`StartRefused::UnknownRoutine`] or [`StartRefused::StepHoldsChoice`].
pub fn start_routine<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
    routine: RoutineId,
    about: About,
    value: Val,
) -> Result<(), StartRefused>
where
    State: Default,
    Val: Default,
{
    let Some(decl) = routines.get(routine) else {
        return Err(StartRefused::UnknownRoutine);
    };
    if state
        .holds
        .is_some_and(|h| h.body_held_by(input.character).is_some())
    {
        return Err(StartRefused::Held);
    }
    if state.base_mover == BaseMover::ControlFunction && decl.contains_moving_body_step() {
        return Err(StartRefused::ControlFunctionCannotMoveBody);
    }
    if state.cursor.step_holding_choice {
        return Err(StartRefused::StepHoldsChoice);
    }
    if state.cursor.exit.is_some() {
        state.cursor.pending_start = Some(PendingStart {
            routine,
            about,
            value,
        });
        return Ok(());
    }
    if state.cursor.active.is_some() {
        let exit = end_whole_routine(routines, input, state, Ending::Interrupted, false);
        if let Some(exit) = exit {
            state.cursor.pending_start = Some(PendingStart {
                routine,
                about,
                value,
            });
            begin_exit(
                state.cursor,
                state.wants,
                exit,
                input.tick,
                AfterExit::StartNext,
            );
            fill_doing(routines, input, state);
            return Ok(());
        }
    }
    if let Some(ch) = state.choice.as_deref_mut() {
        ch.changed = false;
    }
    begin_routine(state.cursor, routine, about, value, input.tick, true);
    step_active(routines, input, state);
    sync_wants_and_hold(routines, state.cursor, state.wants);
    fill_doing(routines, input, state);
    Ok(())
}

/// Handle a character despawning, releasing its spots, putting down any carried thing at its last
/// place (without despawning the thing), and letting go of any held body.
pub fn despawn_character_with_holds<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    spots: &mut Spots,
    holds: &mut Holds,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    if state.cursor.active.is_some() {
        let _ = end_whole_routine(routines, input, state, Ending::Interrupted, false);
    }
    state.cursor.exit = None;
    state.cursor.pending_start = None;
    state.cursor.step_holding_choice = false;
    state.wants.step = WantSet::default();
    spots.holder_despawned(input.character);
    holds.holder_despawned(
        input.character,
        input.position,
        &mut state.outbox.carry_commands,
        &mut state.outbox.body_released,
    );
    holds.target_despawned(input.character);
    fill_doing(routines, input, state);
}

/// Interrupt a character's running routine when another character takes hold of its body.
pub fn interrupt_held_body<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    if state.cursor.active.is_some() {
        let _ = end_whole_routine(routines, input, state, Ending::Interrupted, false);
    }
    if let Some(ch) = state.choice.as_deref_mut() {
        ch.wake = Some(Wake::LetGo);
    }
    state.cursor.exit = None;
    state.cursor.pending_start = None;
    state.cursor.step_holding_choice = false;
    state.wants.step = WantSet::default();
    fill_doing(routines, input, state);
}

/// Handle a character despawning: if a routine is running, ends it as `Interrupted`, calls every
/// running step's ending function once with `Interrupted`, frees held/kept spots, and emits one
/// [`RoutineEnded`] event. Sends no event if no routine was running.
pub fn despawn_character<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    spots: &mut Spots,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    if state.cursor.active.is_some() {
        let _ = end_whole_routine(routines, input, state, Ending::Interrupted, false);
    }
    state.cursor.exit = None;
    state.cursor.pending_start = None;
    state.cursor.step_holding_choice = false;
    state.wants.step = WantSet::default();
    spots.holder_despawned(input.character);
    fill_doing(routines, input, state);
}

/// Phase 1 of the act pass for one character. Reads committed state and writes only this
/// character's cursor, wants, data, outbox and optional `Doing` record.
pub fn act_character<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    // If another character holds this character's body, its own routine cannot run.
    if state
        .holds
        .is_some_and(|h| h.body_held_by(input.character).is_some())
    {
        if state.cursor.active.is_some() {
            let _ = end_whole_routine(routines, input, state, Ending::Interrupted, false);
        }
        if let Some(ch) = state.choice.as_deref_mut() {
            ch.wake = Some(Wake::LetGo);
        }
        state.cursor.exit = None;
        state.cursor.pending_start = None;
        state.cursor.step_holding_choice = false;
        state.wants.step = WantSet::default();
        fill_doing(routines, input, state);
        return;
    }

    if let Some(exit) = &mut state.cursor.exit {
        if exit.started_tick == input.tick {
            state.wants.step = exit_wants(exit.activity);
            state.cursor.step_holding_choice = false;
            fill_doing(routines, input, state);
            return;
        }
        if exit.remaining_ticks > 0 {
            exit.remaining_ticks -= 1;
            state.wants.step = exit_wants(exit.activity);
            state.cursor.step_holding_choice = false;
            fill_doing(routines, input, state);
            return;
        }
        let after = exit.after;
        state.cursor.exit = None;
        if after == AfterExit::ContinueRoutine
            && let Some(ch) = state.choice.as_deref()
            && let Some(active) = &state.cursor.active
            && !active.rule_started
            && choice_differs(ch, active)
        {
            let _ = end_whole_routine(routines, input, state, Ending::Interrupted, false);
        }
    }

    if state
        .cursor
        .active
        .as_ref()
        .is_some_and(|a| a.rule_started && a.started_tick == input.tick)
    {
        sync_wants_and_hold(routines, state.cursor, state.wants);
        fill_doing(routines, input, state);
        return;
    }

    // Sync cached place for any About::Percept while the percept is still in memory.
    if let Some(mem) = state.memory.as_deref() {
        if let Some(active) = state.cursor.active.as_mut()
            && !active.target_forgotten
            && let About::Percept { id, place } = &mut active.about
            && let Some(percept) = mem.by_id(*id)
        {
            *place = percept.place;
        }
        if let Some(ch) = state.choice.as_deref_mut()
            && let About::Percept { id, place } = &mut ch.about
            && let Some(percept) = mem.by_id(*id)
        {
            *place = percept.place;
        }
    }

    // If the active routine is about a percept that left memory (aged out, evicted, or forgotten
    // by a rule, not by `ForgetTarget`), end the routine as Failed(Lost) before checking
    // `choice_differs` so it ends as failed rather than interrupted even if think already ran.
    let percept_lost = state.memory.as_deref().is_some_and(|mem| {
        state.cursor.active.as_ref().is_some_and(|active| {
            !active.target_forgotten
                && matches!(active.about, About::Percept { id, .. } if mem.by_id(id).is_none())
        })
    });
    if percept_lost {
        let already_thought_this_tick = state.cursor.last_think_tick == input.tick
            && state.choice.as_deref().is_some_and(|ch| {
                !matches!(ch.wake, Some(Wake::Done | Wake::LetGo))
                    && state
                        .cursor
                        .active
                        .as_ref()
                        .is_some_and(|active| choice_differs(ch, active))
            });
        let exit = end_whole_routine(
            routines,
            input,
            state,
            Ending::Failed(FailReason::Lost),
            !already_thought_this_tick,
        );
        if let Some(exit) = exit {
            begin_exit(
                state.cursor,
                state.wants,
                exit,
                input.tick,
                AfterExit::StartNext,
            );
            fill_doing(routines, input, state);
            return;
        }
    }

    if let Some(pending) = state.cursor.pending_start.take() {
        if state.cursor.active.is_some() {
            let _ = end_whole_routine(routines, input, state, Ending::Interrupted, false);
        }
        begin_routine(
            state.cursor,
            pending.routine,
            pending.about,
            pending.value,
            input.tick,
            true,
        );
    } else if let Some(ch) = state.choice.as_deref() {
        let should_interrupt = state.cursor.active.as_ref().is_some_and(|active| {
            !active.rule_started
                && !active.target_forgotten
                && !state.cursor.step_holding_choice
                && choice_differs(ch, active)
        });
        if should_interrupt {
            let exit = end_whole_routine(routines, input, state, Ending::Interrupted, false);
            if let Some(exit) = exit {
                begin_exit(
                    state.cursor,
                    state.wants,
                    exit,
                    input.tick,
                    AfterExit::StartNext,
                );
                fill_doing(routines, input, state);
                return;
            }
        } else if let Some(active) = state.cursor.active.as_mut()
            && !active.rule_started
            && !choice_differs(ch, active)
            && matches!(ch.about, About::Point { .. })
        {
            // A point that moved between two scorings is the same candidate: update the target
            // place without restarting the routine.
            active.about = ch.about;
        }
        if state.cursor.active.is_none()
            && let Some(ch) = state.choice.as_deref()
            && !matches!(ch.wake, Some(Wake::Done | Wake::LetGo))
            && let Some(opt) = ch.option
            && routines.has_option(opt)
        {
            begin_routine(
                state.cursor,
                RoutineId::Option(opt),
                ch.about,
                Val::default(),
                input.tick,
                false,
            );
        }
    }

    if state.cursor.active.is_some() {
        step_active(routines, input, state);
    }

    sync_wants_and_hold(routines, state.cursor, state.wants);
    fill_doing(routines, input, state);
}

/// Phase 2 of the act pass with [`Holds`] (carried things and held bodies) in addition to
/// [`Spots`].
///
/// Applies spot and hold releases/attaches, settles spot claims and hold requests in entity order,
/// invokes `on_body_held` for each newly held body `(body, holder)`, completes awaiting steps, and
/// sorts all emitted events in entity order.
pub fn settle_act_pass_with_holds<Ctx, Char, State, Val, Evt>(
    _routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    spots: &mut Spots,
    holds: &mut Holds,
    outbox: &mut ActOutbox<Evt>,
    claim_ended: &mut Vec<ClaimEnded>,
    hold_refused: &mut Vec<HoldRefused>,
    mut on_body_held: impl FnMut(Entity, Entity, &Spots, &Holds, &mut ActOutbox<Evt>),
    mut finish_awaiting: impl FnMut(&Spots, &Holds, &mut ActOutbox<Evt>),
) {
    for _ in 0..16 {
        apply_releases_and_attaches(spots, holds, outbox);
        let has_spots = !outbox.claims.is_empty();
        let has_holds = !outbox.hold_requests.is_empty();
        if !has_spots && !has_holds {
            break;
        }
        if has_spots {
            spots.settle(&mut outbox.claims, claim_ended);
        }
        let newly_held = if has_holds {
            holds.settle(&mut outbox.hold_requests, hold_refused)
        } else {
            Vec::new()
        };
        for (body, holder) in newly_held {
            on_body_held(body, holder, spots, holds, outbox);
        }
        finish_awaiting(spots, holds, outbox);
    }

    apply_releases_and_attaches(spots, holds, outbox);

    outbox.step_events.sort_by_key(|(entity, _)| *entity);
    outbox.ended.sort_by_key(|event| event.character);
    outbox.default_crossings.sort_by_key(|r| r.character);
    outbox.open_gates.sort_by_key(|r| r.character);
    outbox.noises.sort_by_key(|r| r.character);
}

fn apply_releases_and_attaches<Evt>(
    spots: &mut Spots,
    holds: &mut Holds,
    outbox: &mut ActOutbox<Evt>,
) {
    if !outbox.releases.is_empty() {
        outbox.releases.sort_unstable();
        outbox.releases.dedup();
        for &(who, spot) in &outbox.releases {
            spots.release(spot, who);
        }
        outbox.releases.clear();
    }
    if !outbox.hold_attaches.is_empty() {
        outbox.hold_attaches.sort_unstable();
        outbox.hold_attaches.dedup();
        for &(carrier, thing) in &outbox.hold_attaches {
            holds.attach_claimed(thing, carrier, &mut outbox.carry_commands);
        }
        outbox.hold_attaches.clear();
    }
    if !outbox.hold_releases.is_empty() {
        outbox
            .hold_releases
            .sort_by_key(|&(holder, target, _)| (holder, target));
        for &(holder, target, place) in &outbox.hold_releases {
            holds.release(
                target,
                holder,
                place,
                &mut outbox.carry_commands,
                &mut outbox.body_released,
            );
        }
        outbox.hold_releases.clear();
    }
}

/// Finish a single character's awaiting spot claim or hold (`PickUp`/`HoldBody`) step during
/// Phase 2 (`settle_act_pass_with_holds`).
pub fn finish_character_hold<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    let was_awaiting_hold = state
        .cursor
        .active
        .as_ref()
        .and_then(|a| a.frames.last())
        .and_then(|f| f.extra.as_deref())
        .is_some_and(|e| e.awaiting_hold);

    finish_character_claim(routines, input, state);

    if !was_awaiting_hold {
        return;
    }

    let Some(target) = state
        .cursor
        .active
        .as_mut()
        .and_then(|a| a.frames.last_mut())
        .and_then(|f| f.extra.as_deref_mut())
        .and_then(|e| {
            e.awaiting_hold = false;
            e.target_entity
        })
    else {
        return;
    };

    let granted = state
        .holds
        .is_some_and(|h| h.holder_of(target) == Some(input.character));
    if !granted {
        if let Some(leaf) = state
            .cursor
            .active
            .as_mut()
            .and_then(|a| a.frames.last_mut())
        {
            if let Some(ex) = leaf.extra.as_deref_mut() {
                ex.target_entity = None;
            }
            leaf.prune_extra();
            leaf.wants.route = None;
            leaf.wants.steering = None;
        }
        finish_leaf(routines, input, state, Ending::Failed(FailReason::Taken));
        if state.cursor.active.is_some() && state.cursor.exit.is_none() {
            step_active(routines, input, state);
        }
        sync_wants_and_hold(routines, state.cursor, state.wants);
        fill_doing(routines, input, state);
        return;
    }

    let Some(active_ref) = state.cursor.active.as_ref() else {
        return;
    };
    let step = resolve_step(routines, active_ref.routine, &active_ref.frames);
    let sub_depth = enclosing_subroutine_depth(routines, active_ref);
    let (complete_now, is_hold_body) = match &step.kind {
        StepKind::HoldBody { .. } => (true, true),
        StepKind::PickUp { arrival, .. } => {
            let arrived = (input.entity_place)(target)
                .is_some_and(|place| (input.position - place).length() <= *arrival);
            if arrived {
                state.outbox.hold_attaches.push((input.character, target));
                (true, false)
            } else {
                (false, false)
            }
        }
        _ => (false, false),
    };
    if complete_now {
        if let Some(active) = state.cursor.active.as_mut() {
            if let Some(leaf) = active.frames.last_mut() {
                if let Some(ex) = leaf.extra.as_deref_mut() {
                    ex.target_entity = None;
                }
                leaf.prune_extra();
            }
            let prev = if is_hold_body {
                active.set_held_body(sub_depth, target)
            } else {
                active.set_carried(sub_depth, target)
            };
            if let Some(prev) = prev
                && prev != target
            {
                state
                    .outbox
                    .hold_releases
                    .push((input.character, prev, input.position));
            }
        }
        finish_leaf(routines, input, state, Ending::Succeeded);
        if state.cursor.active.is_some() && state.cursor.exit.is_none() {
            step_active(routines, input, state);
        }
        sync_wants_and_hold(routines, state.cursor, state.wants);
        fill_doing(routines, input, state);
    }
}

/// Phase 2 of the act pass: apply releases, settle claim requests in entity order, complete or
/// fail any steps awaiting claim settlement (re-settling if Phase-2 completion immediately begins
/// another claiming step), and sort step/ended events in entity order.
pub fn settle_act_pass<Ctx, Char, State, Val, Evt>(
    _routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    spots: &mut Spots,
    outbox: &mut ActOutbox<Evt>,
    claim_ended: &mut Vec<ClaimEnded>,
    mut finish_awaiting: impl FnMut(&Spots, &mut ActOutbox<Evt>),
) {
    for _ in 0..16 {
        if !outbox.releases.is_empty() {
            outbox.releases.sort_unstable();
            outbox.releases.dedup();
            for &(who, spot) in &outbox.releases {
                spots.release(spot, who);
            }
            outbox.releases.clear();
        }
        if outbox.claims.is_empty() {
            break;
        }
        spots.settle(&mut outbox.claims, claim_ended);
        finish_awaiting(spots, outbox);
    }

    if !outbox.releases.is_empty() {
        outbox.releases.sort_unstable();
        outbox.releases.dedup();
        for &(who, spot) in &outbox.releases {
            spots.release(spot, who);
        }
        outbox.releases.clear();
    }

    outbox.step_events.sort_by_key(|(entity, _)| *entity);
    outbox.ended.sort_by_key(|event| event.character);
}

/// Finish a single character's awaiting claim step during Phase 2 (`settle_act_pass`).
pub fn finish_character_claim<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    let mut changed = finish_side_claims(routines, input, state);
    let awaiting = state
        .cursor
        .active
        .as_ref()
        .and_then(|a| a.frames.last())
        .is_some_and(|f| f.resolved.awaiting_claim);
    if !awaiting {
        if changed {
            sync_wants_and_hold(routines, state.cursor, state.wants);
            fill_doing(routines, input, state);
        }
        return;
    }
    let Some(active) = state.cursor.active.as_mut() else {
        return;
    };
    let Some(leaf) = active.frames.last_mut() else {
        return;
    };
    leaf.resolved.awaiting_claim = false;
    let Some(spot) = leaf.pending_spot else {
        return;
    };
    let granted = input.spots.holder(spot) == Some(input.character) && input.spots.is_open(spot);
    if !granted {
        leaf.pending_spot = None;
        finish_leaf(routines, input, state, Ending::Failed(FailReason::NoSpot));
        if state.cursor.active.is_some() && state.cursor.exit.is_none() {
            step_active(routines, input, state);
        }
        sync_wants_and_hold(routines, state.cursor, state.wants);
        fill_doing(routines, input, state);
        return;
    }

    let Some(active_ref) = state.cursor.active.as_ref() else {
        return;
    };
    let step = resolve_step(routines, active_ref.routine, &active_ref.frames);
    let complete_now = match &step.kind {
        StepKind::ClaimSpot { keep, .. } => Some(*keep),
        StepKind::ClaimAndGo { arrival, keep, .. } => {
            let arrived = input
                .spots
                .pose(spot)
                .is_some_and(|(place, _)| (input.position - place).length() <= *arrival);
            arrived.then_some(*keep)
        }
        _ => None,
    };
    if let Some(keep) = complete_now {
        if let Some(active) = state.cursor.active.as_mut() {
            if let Some(leaf) = active.frames.last_mut() {
                leaf.pending_spot = None;
            }
            if !keep {
                transfer_spot_with_routines(routines, active, input.character, spot, state.outbox);
            }
        }
        finish_leaf(routines, input, state, Ending::Succeeded);
        if state.cursor.active.is_some() && state.cursor.exit.is_none() {
            step_active(routines, input, state);
        }
        changed = true;
    }
    if changed {
        sync_wants_and_hold(routines, state.cursor, state.wants);
        fill_doing(routines, input, state);
    }
}

// --- Internal execution helpers ---

/// Release or cancel a frame's pending spot claim when the frame aborts before transferring it.
///
/// If the claim has not settled yet (`awaiting_claim`), cancel the unsettled request in
/// `outbox.claims` so `settle_act_pass` does not grant and leak it. Otherwise queue a release.
pub(super) fn release_pending_spot<State, Evt>(
    frame: &FrameState<State>,
    character: Entity,
    outbox: &mut ActOutbox<Evt>,
) {
    if let Some(spot) = frame.pending_spot {
        if frame.resolved.awaiting_claim {
            outbox.claims.cancel(character, spot);
        } else {
            outbox.releases.push((character, spot));
        }
    }
}

fn release_frame_owned_holds<State, Evt>(
    frame: &mut FrameState<State>,
    character: Entity,
    position: Vector3,
    outbox: &mut ActOutbox<Evt>,
) {
    if let Some(ex) = frame.extra.as_deref_mut() {
        if let Some(thing) = ex.carried.take() {
            outbox.hold_releases.push((character, thing, position));
        }
        if let Some(body) = ex.held_body.take() {
            outbox.hold_releases.push((character, body, position));
        }
    }
    frame.prune_extra();
}

pub(super) fn effective_carried<State, Val>(
    active: Option<&ActiveRoutine<State, Val>>,
    holds: Option<&Holds>,
    character: Entity,
) -> Option<Entity> {
    active
        .and_then(ActiveRoutine::effective_carried)
        .or_else(|| holds.and_then(|h| h.rule_carried_by(character)))
}

pub(super) fn effective_held_body<State, Val>(
    active: Option<&ActiveRoutine<State, Val>>,
    holds: Option<&Holds>,
    character: Entity,
) -> Option<Entity> {
    active
        .and_then(ActiveRoutine::effective_held_body)
        .or_else(|| {
            holds
                .and_then(|h| h.rule_held_body_by(character))
                .map(|e| e.target)
        })
}

fn release_pending_hold<State, Evt>(
    frame: &FrameState<State>,
    character: Entity,
    position: Vector3,
    outbox: &mut ActOutbox<Evt>,
) {
    if let Some(ex) = frame.extra.as_deref()
        && let Some(target) = ex.target_entity
    {
        if ex.awaiting_hold {
            outbox.hold_requests.cancel(character, target);
        } else {
            outbox.hold_releases.push((character, target, position));
        }
    }
}

pub(super) fn is_spot_tracked_in_side<State>(side: &SideStack<State>, spot: SpotRef) -> bool {
    side.frames.iter().any(|f| {
        f.held_spot == Some(spot)
            || f.pending_spot == Some(spot)
            || f.side
                .as_ref()
                .is_some_and(|nested| !nested.ended && is_spot_tracked_in_side(nested, spot))
    })
}

fn is_spot_tracked_in_active<State, Val>(
    active: &ActiveRoutine<State, Val>,
    spot: SpotRef,
) -> bool {
    active.held_spot == Some(spot)
        || active.frames.iter().any(|f| {
            f.held_spot == Some(spot)
                || f.pending_spot == Some(spot)
                || f.side
                    .as_ref()
                    .is_some_and(|side| !side.ended && is_spot_tracked_in_side(side, spot))
        })
}

pub(super) fn collect_side_tracked_spots<State>(side: &SideStack<State>, out: &mut Vec<SpotRef>) {
    for frame in &side.frames {
        if let Some(s) = frame.held_spot {
            out.push(s);
        }
        if let Some(s) = frame.pending_spot {
            out.push(s);
        }
        if let Some(nested) = &frame.side
            && !nested.ended
        {
            collect_side_tracked_spots(nested, out);
        }
    }
}

pub(super) fn collect_active_tracked_spots<State, Val>(
    active: &ActiveRoutine<State, Val>,
    out: &mut Vec<SpotRef>,
) {
    if let Some(s) = active.held_spot {
        out.push(s);
    }
    for frame in &active.frames {
        if let Some(s) = frame.held_spot {
            out.push(s);
        }
        if let Some(s) = frame.pending_spot {
            out.push(s);
        }
        if let Some(side) = &frame.side
            && !side.ended
        {
            collect_side_tracked_spots(side, out);
        }
    }
}

fn choice_differs<State, Val>(choice: &Choice, active: &ActiveRoutine<State, Val>) -> bool {
    choice.option.map(RoutineId::Option) != Some(active.routine)
        || !choice.about.same(&active.about)
}

fn exit_wants(activity: ActivityId) -> WantSet {
    WantSet {
        activity: Some(activity),
        steering: Some(SteeringWant::new(Want::Stop)),
        ..WantSet::default()
    }
}

fn begin_exit<State, Val>(
    cursor: &mut Cursor<State, Val>,
    wants: &mut CharacterWants,
    exit: ExitActivity,
    tick: u64,
    after: AfterExit,
) {
    if exit.ticks == 0 {
        return;
    }
    cursor.exit = Some(ExitState {
        activity: exit.activity,
        remaining_ticks: exit.ticks - 1,
        total_ticks: exit.ticks,
        started_tick: tick,
        after,
    });
    wants.step = exit_wants(exit.activity);
    cursor.step_holding_choice = false;
}

fn begin_routine<State: Default, Val>(
    cursor: &mut Cursor<State, Val>,
    routine: RoutineId,
    about: About,
    value: Val,
    tick: u64,
    rule_started: bool,
) {
    cursor.active = Some(ActiveRoutine {
        routine,
        about,
        started_tick: tick,
        rule_started,
        target_forgotten: false,
        held_spot: None,
        carried: None,
        held_body: None,
        value,
        frames: vec![FrameState::new(0, tick)],
    });
}

pub(super) fn about_place<Ctx>(
    about: About,
    input: &ActInput<'_, Ctx>,
    memory: Option<&Memory>,
) -> Option<Vector3> {
    match about {
        About::Nothing => None,
        About::Entity(e) => (input.entity_place)(e),
        About::Spot(s) => input.spots.pose(s).map(|(p, _)| p),
        About::Point { place, .. } => Some(place),
        About::Percept { id, place } => {
            Some(memory.and_then(|m| m.by_id(id)).map_or(place, |p| p.place))
        }
    }
}

pub(super) fn resolve_told_target(about: About, memory: Option<&Memory>) -> Option<ToldPercept> {
    let mem = memory?;
    match about {
        About::Percept { id, .. } => mem.by_id(id).map(ToldPercept::from_percept),
        About::Entity(entity) => mem.of(entity).map(ToldPercept::from_percept),
        About::Nothing | About::Spot(_) | About::Point { .. } => None,
    }
}

pub(super) fn make_view<'a, Ctx, State, Val>(
    input: &'a ActInput<'a, Ctx>,
    active: &'a ActiveRoutine<State, Val>,
    holds: Option<&'a Holds>,
    memory: Option<&'a Memory>,
    started_tick: u64,
) -> StepView<'a, Ctx, Val> {
    let spot = active.effective_spot();
    let spot_place = spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p));
    StepView {
        character: input.character,
        tick: input.tick,
        started_tick,
        elapsed_ticks: input.tick.saturating_sub(started_tick),
        dt: input.dt,
        about: active.about,
        about_place: about_place(active.about, input, memory),
        spot,
        spot_place,
        carried: effective_carried(Some(active), holds, input.character),
        held_body: effective_held_body(Some(active), holds, input.character),
        link: None,
        gate: None,
        value: &active.value,
        world: input.world,
        seed: input.seed,
    }
}

pub(super) fn resolve_step_from<'a, Ctx, Char, State, Val, Evt>(
    root: &'a Step<Ctx, Char, State, Val, Evt>,
    frames: &[FrameState<State>],
) -> &'a Step<Ctx, Char, State, Val, Evt> {
    let mut step = root;
    for frame in &frames[1..] {
        step = match &step.kind {
            StepKind::SubRoutine { steps, .. } => &steps[usize::from(frame.step_slot)],
            StepKind::FirstThatCan { alternatives } => &alternatives[usize::from(frame.step_slot)],
            StepKind::Alongside { main, .. } => main.as_ref(),
            _ => unreachable!("non-container frame has child"),
        };
    }
    step
}

fn resolve_step<'a, Ctx, Char, State, Val, Evt>(
    routines: &'a RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    frames: &[FrameState<State>],
) -> &'a Step<Ctx, Char, State, Val, Evt> {
    let routine = routines.get(routine_id).expect("declared routine");
    let root = &routine.steps[usize::from(frames[0].step_slot)];
    resolve_step_from(root, frames)
}

pub(super) fn resolve_step_at<'a, Ctx, Char, State, Val, Evt>(
    routines: &'a RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    frames: &[FrameState<State>],
    depth: usize,
) -> &'a Step<Ctx, Char, State, Val, Evt> {
    resolve_step(routines, routine_id, &frames[..=depth])
}

pub(super) fn resolve_step_by_slots<'a, Ctx, Char, State, Val, Evt>(
    routines: &'a RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    slots: &[u16],
) -> &'a Step<Ctx, Char, State, Val, Evt> {
    let routine = routines.get(routine_id).expect("declared routine");
    let mut step = &routine.steps[usize::from(slots[0])];
    for &slot in &slots[1..] {
        step = match &step.kind {
            StepKind::SubRoutine { steps, .. } => &steps[usize::from(slot)],
            StepKind::FirstThatCan { alternatives } => &alternatives[usize::from(slot)],
            StepKind::Alongside { main, .. } => main.as_ref(),
            _ => unreachable!("non-container frame has child"),
        };
    }
    step
}

pub(super) fn transfer_spot_with_routines<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    character: Entity,
    spot: SpotRef,
    outbox: &mut ActOutbox<Evt>,
) {
    let len = active.frames.len();
    for depth in (0..len.saturating_sub(1)).rev() {
        let step = resolve_step_at(routines, active.routine, &active.frames, depth);
        if matches!(step.kind, StepKind::SubRoutine { .. }) {
            if let Some(old) = active.frames[depth].held_spot.replace(spot)
                && old != spot
            {
                outbox.releases.push((character, old));
            }
            return;
        }
    }
    if let Some(old) = active.held_spot.replace(spot)
        && old != spot
    {
        outbox.releases.push((character, old));
    }
}

fn side_holds_choice<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &SideStack<State>,
) -> bool {
    if side.ended {
        return false;
    }
    for depth in 0..side.frames.len() {
        let step = resolve_step_from(side_root, &side.frames[..=depth]);
        if step.hold_choice {
            return true;
        }
        if let StepKind::Alongside { side: nested, .. } = &step.kind
            && let Some(nested_stack) = &side.frames[depth].side
            && side_holds_choice(nested, nested_stack)
        {
            return true;
        }
    }
    false
}

fn sync_wants_and_hold<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    cursor: &mut Cursor<State, Val>,
    wants: &mut CharacterWants,
) {
    if let Some(exit) = &cursor.exit {
        wants.step = exit_wants(exit.activity);
        cursor.step_holding_choice = false;
        return;
    }
    let Some(active) = &cursor.active else {
        wants.step = WantSet::default();
        cursor.step_holding_choice = false;
        return;
    };
    wants.step = active.merged_wants();
    let mut holding = active.crossing_holds_choice();
    if !holding {
        for depth in 0..active.frames.len() {
            let step = resolve_step_at(routines, active.routine, &active.frames, depth);
            if step.hold_choice {
                holding = true;
                break;
            }
            if let StepKind::Alongside { side: nested, .. } = &step.kind
                && let Some(nested_stack) = &active.frames[depth].side
                && side_holds_choice(nested, nested_stack)
            {
                holding = true;
                break;
            }
        }
    }
    cursor.step_holding_choice = holding;
}

fn step_active<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
    Val: Default,
{
    let routine_timed_out = state.cursor.active.as_ref().is_some_and(|active| {
        routines
            .get(active.routine)
            .and_then(|r| r.time_limit)
            .is_some_and(|limit| input.tick.saturating_sub(active.started_tick) > limit)
    });
    if routine_timed_out {
        let exit = end_whole_routine(routines, input, state, Ending::TimedOut, true);
        if let Some(exit) = exit {
            begin_exit(
                state.cursor,
                state.wants,
                exit,
                input.tick,
                AfterExit::StartNext,
            );
        }
        return;
    }

    let lost_depth = state.cursor.active.as_ref().and_then(|active| {
        if let Some(spot) = active.held_spot
            && (input.spots.holder(spot) != Some(input.character) || !input.spots.is_open(spot))
        {
            return Some(None);
        }
        for (depth, frame) in active.frames.iter().enumerate() {
            if let Some(spot) = frame.held_spot
                && (input.spots.holder(spot) != Some(input.character) || !input.spots.is_open(spot))
            {
                return Some(Some(depth));
            }
        }
        None
    });
    if let Some(lost) = lost_depth {
        match lost {
            None => {
                let exit = end_whole_routine(
                    routines,
                    input,
                    state,
                    Ending::Failed(FailReason::SpotLost),
                    true,
                );
                if let Some(exit) = exit {
                    begin_exit(
                        state.cursor,
                        state.wants,
                        exit,
                        input.tick,
                        AfterExit::StartNext,
                    );
                }
                return;
            }
            Some(depth) => {
                interrupt_below(routines, input, state, depth);
                if let Some(active) = state.cursor.active.as_mut() {
                    active.frames[depth].held_spot = None;
                }
                finish_leaf(routines, input, state, Ending::Failed(FailReason::SpotLost));
                return;
            }
        }
    }

    for _ in 0..32 {
        if state.cursor.active.is_none() || state.cursor.exit.is_some() {
            break;
        }
        if !descend_to_leaf(routines, input, state) {
            break;
        }
        run_side_steps(routines, input, state);
        match run_leaf_step(routines, input, state) {
            LeafTick::Running => break,
            LeafTick::Ended(ending) => finish_leaf(routines, input, state, ending),
        }
    }
}

fn descend_to_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) -> bool
where
    State: Default,
    Val: Default,
{
    loop {
        let Some(active) = state.cursor.active.as_ref() else {
            return false;
        };
        if active.frames.is_empty() {
            return false;
        }
        let mut timed_out_depth = None;
        for depth in 0..active.frames.len() {
            let step = resolve_step_at(routines, active.routine, &active.frames, depth);
            let frame = &active.frames[depth];
            if frame.begun
                && let Some(limit) = step.time_limit
                && input.tick.saturating_sub(frame.started_tick) > limit
            {
                timed_out_depth = Some(depth);
                break;
            }
        }
        if let Some(depth) = timed_out_depth {
            interrupt_below(routines, input, state, depth);
            finish_leaf(routines, input, state, Ending::TimedOut);
            if state.cursor.active.is_none() || state.cursor.exit.is_some() {
                return false;
            }
            continue;
        }

        let active = state.cursor.active.as_mut().expect("active");
        let depth = active.frames.len() - 1;
        let step = resolve_step_at(routines, active.routine, &active.frames, depth);
        match &step.kind {
            StepKind::SubRoutine { steps, repeat } => {
                let frame = &mut active.frames[depth];
                if !frame.begun {
                    frame.begun = true;
                    frame.started_tick = input.tick;
                }
                if let Some(fail_tick) = frame.waiting_think_after_fail {
                    if state.cursor.last_think_tick <= fail_tick {
                        return false;
                    }
                    frame.waiting_think_after_fail = None;
                }
                if matches!(repeat, Repeat::Times(0)) || steps.is_empty() {
                    finish_leaf(routines, input, state, Ending::Succeeded);
                    continue;
                }
                active.frames.push(FrameState::new(0, input.tick));
            }
            StepKind::FirstThatCan { alternatives } => {
                let frame = &mut active.frames[depth];
                if !frame.begun {
                    frame.begun = true;
                    frame.started_tick = input.tick;
                }
                if alternatives.is_empty() {
                    finish_leaf(routines, input, state, Ending::Failed(FailReason::NoWay));
                    continue;
                }
                active.frames.push(FrameState::new(0, input.tick));
            }
            StepKind::Alongside { .. } => {
                let frame = &mut active.frames[depth];
                if !frame.begun {
                    frame.begun = true;
                    frame.started_tick = input.tick;
                    frame.side = Some(Box::new(SideStack {
                        frames: vec![FrameState::new(0, input.tick)],
                        ended: false,
                    }));
                }
                active.frames.push(FrameState::new(0, input.tick));
            }
            _ => return true,
        }
    }
}

pub(super) enum LeafTick {
    Running,
    Ended(Ending),
}

fn run_leaf_step<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) -> LeafTick
where
    State: Default,
    Val: Default,
{
    let (leaf_idx, first_tick, started_tick, timed_out, moves_body, is_route_step) = {
        let active = state.cursor.active.as_mut().expect("active");
        let step = resolve_step(routines, active.routine, &active.frames);
        let leaf_idx = active.frames.len() - 1;
        let first_tick = !active.frames[leaf_idx].begun;
        if first_tick {
            active.frames[leaf_idx].begun = true;
            active.frames[leaf_idx].started_tick = input.tick;
        }
        let started_tick = active.frames[leaf_idx].started_tick;
        let timed_out = step
            .time_limit
            .is_some_and(|limit| input.tick.saturating_sub(started_tick) > limit);
        let is_route_step = matches!(
            step.kind,
            StepKind::GoTo { .. } | StepKind::ClaimAndGo { .. } | StepKind::Pursue { .. }
        );
        (
            leaf_idx,
            first_tick,
            started_tick,
            timed_out,
            step.moves_body,
            is_route_step,
        )
    };

    if timed_out {
        return LeafTick::Ended(Ending::TimedOut);
    }

    if moves_body {
        let active = state.cursor.active.as_mut().expect("active");
        active.frames[leaf_idx].wants.steering = Some(SteeringWant::new(Want::MovedByGame));
    }

    // For route-following steps, check and step any active crossing or gate before normal walking.
    // On `ClaimAndGo`'s first tick, let claim happen first unless a crossing is already active.
    if is_route_step {
        let is_claim_first = first_tick && {
            let active = state.cursor.active.as_ref().expect("active");
            let step = resolve_step(routines, active.routine, &active.frames);
            matches!(step.kind, StepKind::ClaimAndGo { .. })
        };
        if !is_claim_first {
            match step_crossing_or_gate(routines, leaf_idx, input, state) {
                CrossingTick::CarryOn => {}
                CrossingTick::Running => return LeafTick::Running,
                CrossingTick::Failed(reason) => return LeafTick::Ended(Ending::Failed(reason)),
            }
        }
    }

    let holds = state.holds;
    let active = state.cursor.active.as_mut().expect("active");
    let step = resolve_step(routines, active.routine, &active.frames);

    match &step.kind {
        StepKind::GoTo { .. }
        | StepKind::ClaimSpot { .. }
        | StepKind::ClaimAndGo { .. }
        | StepKind::Pursue { .. }
        | StepKind::PickUp { .. }
        | StepKind::PutDown { .. }
        | StepKind::HoldBody { .. }
        | StepKind::LetGo => run_move_or_claim_leaf(
            routines,
            step,
            active,
            (leaf_idx, first_tick),
            (input, holds, state.memory.as_deref()),
            state.outbox,
        ),
        StepKind::ForgetTarget => {
            if let About::Percept { id, place } = active.about {
                if let Some(mem) = state.memory.as_deref_mut() {
                    let last_place = mem.by_id(id).map_or(place, |p| p.place);
                    active.about = About::Percept {
                        id,
                        place: last_place,
                    };
                    if let Some(ch) = state.choice.as_deref_mut()
                        && ch.about.same(&active.about)
                    {
                        ch.about = active.about;
                    }
                    mem.forget_id(id);
                }
                active.target_forgotten = true;
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        StepKind::Custom { run, .. } => {
            let spot = active.effective_spot();
            let spot_place = spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p));
            let about_pos = about_place(active.about, input, state.memory.as_deref());
            let carried = effective_carried(Some(active), holds, input.character);
            let held_body = effective_held_body(Some(active), holds, input.character);
            let ticks_since = active.frames[leaf_idx]
                .last_run_tick
                .map_or(0, |last| input.tick.saturating_sub(last));
            active.frames[leaf_idx].last_run_tick = Some(input.tick);
            let about = active.about;
            let leaf = &mut active.frames[leaf_idx];
            let mut ctx = CustomStepCtx {
                character: input.character,
                tick: input.tick,
                started_tick,
                dt: input.dt,
                about,
                about_place: about_pos,
                spot,
                spot_place,
                carried,
                held_body,
                link: None,
                gate: None,
                world: input.world,
                seed: input.seed,
                character_data: state.char_data,
                routine_value: &mut active.value,
                wants: &mut leaf.wants,
                events: &mut state.outbox.step_events,
            };
            match run(&mut ctx, &mut leaf.step_state, ticks_since) {
                StepOutcome::Running => LeafTick::Running,
                StepOutcome::Succeeded => LeafTick::Ended(Ending::Succeeded),
                StepOutcome::Failed(reason) => LeafTick::Ended(Ending::Failed(reason)),
            }
        }
        StepKind::LeaveSpot => {
            let enclosing_sub = (0..active.frames.len().saturating_sub(1)).rev().find(|&d| {
                let s = resolve_step_at(routines, active.routine, &active.frames, d);
                matches!(s.kind, StepKind::SubRoutine { .. })
            });
            let released = match enclosing_sub {
                Some(d) => active.frames[d].held_spot.take(),
                None => active.held_spot.take(),
            };
            if let Some(s) = released {
                state.outbox.releases.push((input.character, s));
            } else {
                for s in input.spots.held_by(input.character) {
                    if !is_spot_tracked_in_active(active, s) {
                        state.outbox.releases.push((input.character, s));
                    }
                }
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        _ => run_simple_leaf(
            step,
            active,
            (leaf_idx, first_tick),
            input,
            (holds, state.memory.as_deref(), state.day_clock),
            state.outbox,
        ),
    }
}

fn run_wait_until_moment<Ctx, State, Val>(
    moment: &super::types::Arg<Number, Ctx, Val>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool),
    input: &ActInput<'_, Ctx>,
    ctx: (Option<&Holds>, Option<&Memory>, Option<&DayClock>),
) -> LeafTick {
    let (leaf_idx, first_tick) = leaf_info;
    let (holds, memory, day_clock) = ctx;
    let started_tick = active.frames[leaf_idx].started_tick;
    if first_tick {
        let view = make_view(input, active, holds, memory, started_tick);
        let target = moment.resolve(&view);
        active.frames[leaf_idx].resolved.place =
            Some(Vector3::new(target, Number::ZERO, Number::ZERO));
    }
    let target = active.frames[leaf_idx]
        .resolved
        .place
        .map_or(Number::ZERO, |p| p.x);
    if day_clock.is_some_and(|c| c.reached(target)) {
        LeafTick::Ended(Ending::Succeeded)
    } else {
        LeafTick::Running
    }
}

fn run_asleep_until<Ctx, State, Val, Evt>(
    until: &SleepUntil<Ctx, Val>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool),
    input: &ActInput<'_, Ctx>,
    ctx: (Option<&Holds>, Option<&Memory>, Option<&DayClock>),
    outbox: &mut ActOutbox<Evt>,
) -> LeafTick {
    let (leaf_idx, first_tick) = leaf_info;
    let (holds, memory, day_clock) = ctx;
    let started_tick = active.frames[leaf_idx].started_tick;
    if !first_tick {
        return LeafTick::Ended(Ending::Succeeded);
    }
    let view = make_view(input, active, holds, memory, started_tick);
    match until {
        SleepUntil::Tick(arg) => {
            let target_tick = arg.resolve(&view);
            active.frames[leaf_idx].resolved.duration = Some(target_tick);
            if input.tick >= target_tick {
                return LeafTick::Ended(Ending::Succeeded);
            }
            outbox.sleep_requests.push(SleepRequest {
                character: input.character,
                until: ForceDormant::Tick(target_tick),
            });
        }
        SleepUntil::Moment(arg) => {
            let target_moment = arg.resolve(&view);
            active.frames[leaf_idx].resolved.place =
                Some(Vector3::new(target_moment, Number::ZERO, Number::ZERO));
            if day_clock.is_some_and(|c| c.reached(target_moment)) {
                return LeafTick::Ended(Ending::Succeeded);
            }
            outbox.sleep_requests.push(SleepRequest {
                character: input.character,
                until: ForceDormant::Moment(target_moment),
            });
        }
    }
    LeafTick::Running
}

fn run_simple_leaf<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool),
    input: &ActInput<'_, Ctx>,
    ctx: (Option<&Holds>, Option<&Memory>, Option<&DayClock>),
    outbox: &mut ActOutbox<Evt>,
) -> LeafTick {
    let (leaf_idx, first_tick) = leaf_info;
    let (holds, memory, _day_clock) = ctx;
    let started_tick = active.frames[leaf_idx].started_tick;
    match &step.kind {
        StepKind::Wait { duration } => {
            if first_tick {
                let view = make_view(input, active, holds, memory, started_tick);
                active.frames[leaf_idx].resolved.duration = Some(duration.resolve(&view));
            }
            if input.tick.saturating_sub(started_tick)
                >= active.frames[leaf_idx].resolved.duration.unwrap_or(0)
            {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::WaitUntilMoment { moment } => {
            run_wait_until_moment(moment, active, leaf_info, input, ctx)
        }
        StepKind::AsleepUntil { until } => {
            run_asleep_until(until, active, leaf_info, input, ctx, outbox)
        }
        StepKind::ActivityFor { activity, duration } => {
            if first_tick {
                let (act, dur) = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    (activity.resolve(&view), duration.resolve(&view))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.activity = Some(act);
                leaf.resolved.duration = Some(dur);
                leaf.wants.activity = Some(act);
            }
            if input.tick.saturating_sub(started_tick)
                >= active.frames[leaf_idx].resolved.duration.unwrap_or(0)
            {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::ActivityUntil { activity, until } => {
            if first_tick {
                let act = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    activity.resolve(&view)
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.activity = Some(act);
                leaf.wants.activity = Some(act);
            }
            let view = make_view(input, active, holds, memory, started_tick);
            if until(&view) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::Stance { stance, duration } => {
            if first_tick {
                let (s, dur) = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    (stance.resolve(&view), duration.map(|d| d.resolve(&view)))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.stance = Some(s);
                leaf.resolved.duration = dur;
                leaf.wants.stance = Some(s);
            }
            duration_done(
                active.frames[leaf_idx].resolved.duration,
                input.tick,
                started_tick,
            )
        }
        StepKind::Look { target, duration } => {
            if first_tick {
                let (t, dur) = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    (target.resolve(&view), duration.map(|d| d.resolve(&view)))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.look = Some(t);
                leaf.resolved.duration = dur;
                leaf.wants.look = Some(t);
            }
            duration_done(
                active.frames[leaf_idx].resolved.duration,
                input.tick,
                started_tick,
            )
        }
        StepKind::Gesture { gesture, duration } => {
            if first_tick {
                let (g, dur) = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    (gesture.resolve(&view), duration.map(|d| d.resolve(&view)))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.gesture = Some(g);
                leaf.resolved.duration = dur;
                leaf.wants.gesture = Some(g);
            }
            duration_done(
                active.frames[leaf_idx].resolved.duration,
                input.tick,
                started_tick,
            )
        }
        StepKind::Reach { target, duration } => {
            if first_tick {
                let (t, dur) = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    (target.resolve(&view), duration.map(|d| d.resolve(&view)))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.reach = Some(t);
                leaf.resolved.duration = dur;
                leaf.wants.reach = Some(t);
            }
            duration_done(
                active.frames[leaf_idx].resolved.duration,
                input.tick,
                started_tick,
            )
        }
        StepKind::Support { support, duration } => {
            if first_tick {
                let (s, dur) = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    (support.resolve(&view), duration.map(|d| d.resolve(&view)))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.support = Some(s);
                leaf.resolved.duration = dur;
                leaf.wants.support = Some(s);
            }
            duration_done(
                active.frames[leaf_idx].resolved.duration,
                input.tick,
                started_tick,
            )
        }
        StepKind::Noise {
            kind,
            radius,
            tell_target,
        } => {
            let telling = if *tell_target {
                resolve_told_target(active.about, memory)
            } else {
                None
            };
            outbox.noises.push(NoiseRequest {
                character: input.character,
                kind: *kind,
                radius: *radius,
                place: input.position,
                telling,
            });
            LeafTick::Ended(Ending::Succeeded)
        }
        StepKind::Steer { want, pace, until } => {
            if first_tick {
                let rp = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    pace.map(|p| p.resolve(&view))
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.pace = rp;
                leaf.wants.steering = Some(SteeringWant {
                    want: *want,
                    pace: rp,
                });
            }
            let view = make_view(input, active, holds, memory, started_tick);
            if until(&view) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::SendEvent { make } => {
            let view = make_view(input, active, holds, memory, started_tick);
            if let Some(event) = make(&view) {
                outbox.step_events.push((input.character, event));
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        _ => unreachable!("handled by caller"),
    }
}

fn duration_done(duration: Option<u64>, tick: u64, started_tick: u64) -> LeafTick {
    match duration {
        Some(dur) if tick.saturating_sub(started_tick) >= dur => LeafTick::Ended(Ending::Succeeded),
        _ => LeafTick::Running,
    }
}

#[derive(Clone, Copy)]
pub(super) struct EndingContext {
    pub(super) about: About,
    pub(super) about_pos: Option<Vector3>,
    pub(super) spot: Option<SpotRef>,
    pub(super) spot_place: Option<Vector3>,
    pub(super) carried: Option<Entity>,
    pub(super) held_body: Option<Entity>,
    pub(super) link: Option<NavLink>,
    pub(super) gate: Option<NavGate>,
}

pub(super) fn ending_context<Ctx, State, Val>(
    active: &ActiveRoutine<State, Val>,
    input: &ActInput<'_, Ctx>,
    holds: Option<&Holds>,
    memory: Option<&Memory>,
) -> EndingContext {
    let spot = active.effective_spot();
    EndingContext {
        about: active.about,
        about_pos: about_place(active.about, input, memory),
        spot,
        spot_place: spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p)),
        carried: effective_carried(Some(active), holds, input.character),
        held_body: effective_held_body(Some(active), holds, input.character),
        link: None,
        gate: None,
    }
}

pub(super) fn call_ending_fn<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    frame: &FrameState<State>,
    ending: Ending,
    input: &ActInput<'_, Ctx>,
    ectx: &EndingContext,
    target: (&mut Val, &mut Char, &mut ActOutbox<Evt>),
) {
    let (value, char_data, outbox) = target;
    if let StepKind::Custom {
        end: Some(end_fn), ..
    } = &step.kind
    {
        let mut ctx = EndStepCtx {
            character: input.character,
            tick: input.tick,
            started_tick: frame.started_tick,
            dt: input.dt,
            about: ectx.about,
            about_place: ectx.about_pos,
            spot: ectx.spot,
            spot_place: ectx.spot_place,
            carried: ectx.carried,
            held_body: ectx.held_body,
            link: ectx.link,
            gate: ectx.gate,
            world: input.world,
            seed: input.seed,
            character_data: char_data,
            routine_value: value,
            events: &mut outbox.step_events,
        };
        end_fn(&mut ctx, ending, &frame.step_state);
    }
}

fn finish_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
    mut ending: Ending,
) where
    State: Default,
    Val: Default,
{
    let mut leaf_exit = None;
    let mut failing_step_index = 0_u16;
    let mut failing_step_name = "";

    loop {
        let Some(active) = state.cursor.active.as_mut() else {
            return;
        };
        let Some(mut frame) = active.frames.pop() else {
            return;
        };
        let mut path: Vec<u16> = active.frames.iter().map(|f| f.step_slot).collect();
        path.push(frame.step_slot);
        let step = resolve_step_by_slots(routines, active.routine, &path);
        if failing_step_name.is_empty() {
            failing_step_index = step.index;
            failing_step_name = step.name;
            leaf_exit = match ending {
                Ending::Interrupted => step.interrupt_exit.or(step.exit),
                _ => step.exit,
            };
        }

        if ending != Ending::Succeeded {
            release_pending_spot(&frame, input.character, state.outbox);
            release_pending_hold(&frame, input.character, input.position, state.outbox);
        }
        if let Some(spot) = frame.held_spot {
            state.outbox.releases.push((input.character, spot));
        }
        release_frame_owned_holds(&mut frame, input.character, input.position, state.outbox);

        let ectx = ending_context(active, input, state.holds, state.memory.as_deref());
        let mut value = std::mem::take(&mut active.value);
        close_side_if_active(step, &frame, input, &ectx, &mut value, state);
        if frame.crossing().is_some() {
            close_crossing_if_active(routines, &frame, &ectx, input, &mut value, state);
        }
        call_ending_fn(
            step,
            &frame,
            ending,
            input,
            &ectx,
            (&mut value, state.char_data, state.outbox),
        );
        let active = state.cursor.active.as_mut().expect("active");
        active.value = value;

        if let Some(d) = state.doing.as_deref_mut() {
            d.push_step(EndedRecord {
                name: step.name,
                at_step: None,
                ending,
                tick: input.tick,
            });
        }

        if active.frames.is_empty() {
            finish_root_routine(
                routines,
                input,
                state,
                (
                    frame.step_slot,
                    ending,
                    failing_step_index,
                    failing_step_name,
                    leaf_exit,
                ),
            );
            return;
        }

        let parent_depth = active.frames.len() - 1;
        let parent_step = resolve_step_at(routines, active.routine, &active.frames, parent_depth);
        match &parent_step.kind {
            StepKind::SubRoutine { steps, repeat } => {
                if ending == Ending::Succeeded {
                    let next_slot = frame.step_slot + 1;
                    if usize::from(next_slot) < steps.len() {
                        active.frames.push(FrameState::new(next_slot, input.tick));
                        if let Some(exit) = leaf_exit {
                            begin_exit(
                                state.cursor,
                                state.wants,
                                exit,
                                input.tick,
                                AfterExit::ContinueRoutine,
                            );
                        }
                        return;
                    }
                    if let Some(s) = active.frames[parent_depth].held_spot.take() {
                        state.outbox.releases.push((input.character, s));
                    }
                    release_frame_owned_holds(
                        &mut active.frames[parent_depth],
                        input.character,
                        input.position,
                        state.outbox,
                    );
                    active.frames[parent_depth].repeats_done += 1;
                    let repeats_done = active.frames[parent_depth].repeats_done;
                    let keep_repeating = match *repeat {
                        Repeat::Times(total) => repeats_done < total,
                        Repeat::UntilFails | Repeat::Forever => true,
                    };
                    if keep_repeating {
                        active.frames.push(FrameState::new(0, input.tick));
                        if let Some(exit) = leaf_exit {
                            begin_exit(
                                state.cursor,
                                state.wants,
                                exit,
                                input.tick,
                                AfterExit::ContinueRoutine,
                            );
                        }
                        return;
                    }
                } else {
                    if let Some(s) = active.frames[parent_depth].held_spot.take() {
                        state.outbox.releases.push((input.character, s));
                    }
                    release_frame_owned_holds(
                        &mut active.frames[parent_depth],
                        input.character,
                        input.position,
                        state.outbox,
                    );
                    match *repeat {
                        Repeat::Times(_) => {}
                        Repeat::UntilFails => ending = Ending::Succeeded,
                        Repeat::Forever => {
                            if let Some(d) = state.doing.as_deref_mut() {
                                d.push_routine(EndedRecord {
                                    name: parent_step.name,
                                    at_step: Some(failing_step_name),
                                    ending,
                                    tick: input.tick,
                                });
                            }
                            active.frames[parent_depth].waiting_think_after_fail = Some(input.tick);
                            if let Some(exit) = leaf_exit {
                                begin_exit(
                                    state.cursor,
                                    state.wants,
                                    exit,
                                    input.tick,
                                    AfterExit::ContinueRoutine,
                                );
                            }
                            return;
                        }
                    }
                }
            }
            StepKind::FirstThatCan { alternatives } => {
                if ending != Ending::Succeeded {
                    let next_alt = frame.step_slot + 1;
                    if usize::from(next_alt) < alternatives.len() {
                        active.frames.push(FrameState::new(next_alt, input.tick));
                        if let Some(exit) = leaf_exit {
                            begin_exit(
                                state.cursor,
                                state.wants,
                                exit,
                                input.tick,
                                AfterExit::ContinueRoutine,
                            );
                        }
                        return;
                    }
                }
            }
            StepKind::Alongside { .. } => {}
            _ => unreachable!("parent must be a container"),
        }
    }
}

fn finish_root_routine<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
    info: (u16, Ending, u16, &'static str, Option<ExitActivity>),
) where
    State: Default,
{
    let (step_slot, ending, failing_step_index, failing_step_name, leaf_exit) = info;
    let active = state.cursor.active.as_mut().expect("active");
    let routine = routines.get(active.routine).expect("declared routine");
    if ending == Ending::Succeeded {
        let next_slot = step_slot + 1;
        if usize::from(next_slot) < routine.steps.len() {
            active.frames.push(FrameState::new(next_slot, input.tick));
            if let Some(exit) = leaf_exit {
                begin_exit(
                    state.cursor,
                    state.wants,
                    exit,
                    input.tick,
                    AfterExit::ContinueRoutine,
                );
            }
            return;
        }
    }
    let held_spot = active.held_spot.take();
    if let Some(s) = held_spot {
        state.outbox.releases.push((input.character, s));
    }
    let carried = active.carried.take();
    if let Some(c) = carried {
        state
            .outbox
            .hold_releases
            .push((input.character, c, input.position));
    }
    let held_body = active.held_body.take();
    if let Some(b) = held_body {
        state
            .outbox
            .hold_releases
            .push((input.character, b, input.position));
    }
    let finished = state.cursor.active.take().expect("active");
    emit_routine_ended(
        routines,
        input,
        &finished,
        (
            ending,
            failing_step_index,
            failing_step_name,
            held_spot,
            carried,
            held_body,
        ),
        state,
        true,
    );
    if let Some(exit) = leaf_exit {
        begin_exit(
            state.cursor,
            state.wants,
            exit,
            input.tick,
            AfterExit::StartNext,
        );
    }
}

fn interrupt_below<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
    keep_depth: usize,
) where
    Val: Default,
{
    loop {
        let len = state.cursor.active.as_ref().map_or(0, |a| a.frames.len());
        if len <= keep_depth + 1 {
            return;
        }
        let active = state.cursor.active.as_mut().expect("active");
        let mut frame = active.frames.pop().expect("frame");
        let mut path: Vec<u16> = active.frames.iter().map(|f| f.step_slot).collect();
        path.push(frame.step_slot);
        let step = resolve_step_by_slots(routines, active.routine, &path);
        release_pending_spot(&frame, input.character, state.outbox);
        release_pending_hold(&frame, input.character, input.position, state.outbox);
        if let Some(s) = frame.held_spot {
            state.outbox.releases.push((input.character, s));
        }
        release_frame_owned_holds(&mut frame, input.character, input.position, state.outbox);
        let ectx = ending_context(active, input, state.holds, state.memory.as_deref());
        let mut value = std::mem::take(&mut active.value);
        close_side_if_active(step, &frame, input, &ectx, &mut value, state);
        if frame.crossing().is_some() {
            close_crossing_if_active(routines, &frame, &ectx, input, &mut value, state);
        }
        if frame.begun {
            call_ending_fn(
                step,
                &frame,
                Ending::Interrupted,
                input,
                &ectx,
                (&mut value, state.char_data, state.outbox),
            );
            if let Some(d) = state.doing.as_deref_mut() {
                d.push_step(EndedRecord {
                    name: step.name,
                    at_step: None,
                    ending: Ending::Interrupted,
                    tick: input.tick,
                });
            }
        }
        state.cursor.active.as_mut().expect("active").value = value;
    }
}

fn end_whole_routine<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
    ending: Ending,
    notify_choice: bool,
) -> Option<ExitActivity>
where
    Val: Default,
{
    let mut finished = state.cursor.active.take()?;
    let mut leaf_exit = None;
    let mut leaf_step_index = 0_u16;
    let mut leaf_step_name = "";
    let held_spot = finished.effective_spot();
    let carried = finished.effective_carried();
    let held_body = finished.effective_held_body();

    while let Some(mut frame) = finished.frames.pop() {
        let mut path: Vec<u16> = finished.frames.iter().map(|f| f.step_slot).collect();
        path.push(frame.step_slot);
        let step = resolve_step_by_slots(routines, finished.routine, &path);
        if leaf_step_name.is_empty() {
            leaf_step_index = step.index;
            leaf_step_name = step.name;
            leaf_exit = match ending {
                Ending::Interrupted => step.interrupt_exit.or(step.exit),
                _ => step.exit,
            };
        }
        release_pending_spot(&frame, input.character, state.outbox);
        release_pending_hold(&frame, input.character, input.position, state.outbox);
        if let Some(s) = frame.held_spot {
            state.outbox.releases.push((input.character, s));
        }
        release_frame_owned_holds(&mut frame, input.character, input.position, state.outbox);
        let ectx = ending_context(&finished, input, state.holds, state.memory.as_deref());
        close_side_if_active(step, &frame, input, &ectx, &mut finished.value, state);
        if frame.crossing().is_some() {
            close_crossing_if_active(routines, &frame, &ectx, input, &mut finished.value, state);
        }
        if frame.begun {
            call_ending_fn(
                step,
                &frame,
                ending,
                input,
                &ectx,
                (&mut finished.value, state.char_data, state.outbox),
            );
            if let Some(d) = state.doing.as_deref_mut() {
                d.push_step(EndedRecord {
                    name: step.name,
                    at_step: None,
                    ending,
                    tick: input.tick,
                });
            }
        }
    }
    if let Some(s) = finished.held_spot.take() {
        state.outbox.releases.push((input.character, s));
    }
    if let Some(c) = finished.carried.take() {
        state
            .outbox
            .hold_releases
            .push((input.character, c, input.position));
    }
    if let Some(b) = finished.held_body.take() {
        state
            .outbox
            .hold_releases
            .push((input.character, b, input.position));
    }

    emit_routine_ended(
        routines,
        input,
        &finished,
        (
            ending,
            leaf_step_index,
            leaf_step_name,
            held_spot,
            carried,
            held_body,
        ),
        state,
        notify_choice,
    );
    leaf_exit
}

fn emit_routine_ended<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    finished: &ActiveRoutine<State, Val>,
    info: (
        Ending,
        u16,
        &'static str,
        Option<SpotRef>,
        Option<Entity>,
        Option<Entity>,
    ),
    state: &mut ActState<'_, Char, State, Val, Evt>,
    notify_choice: bool,
) {
    let (ending, step_index, step_name, held_spot, carried, held_body) = info;
    let at_step = match ending {
        Ending::Succeeded => None,
        Ending::Failed(_) | Ending::TimedOut | Ending::Interrupted => Some(step_name),
    };
    state.outbox.ended.push(RoutineEnded {
        character: input.character,
        routine: finished.routine,
        ending,
        step: at_step,
        about: finished.about,
        about_place: about_place(finished.about, input, state.memory.as_deref()),
        held_spot,
        carried,
        held_body,
    });
    if let Some(d) = state.doing.as_deref_mut() {
        d.push_routine(EndedRecord {
            name: routines.routine_name(finished.routine),
            at_step,
            ending,
            tick: input.tick,
        });
    }
    if notify_choice && ending != Ending::Interrupted {
        if let Some(ch) = state.choice.as_deref_mut() {
            if finished.rule_started {
                ch.wake = Some(Wake::LetGo);
            } else {
                ch.done();
            }
        }
        match ending {
            Ending::Succeeded => state.cursor.last_failure = None,
            Ending::Failed(reason) => {
                if let RoutineId::Option(option) = finished.routine {
                    state.cursor.last_failure = Some(RoutineFailure {
                        option,
                        step_index,
                        reason: Some(reason),
                        timed_out: false,
                        tick: input.tick,
                    });
                }
            }
            Ending::TimedOut => {
                if let RoutineId::Option(option) = finished.routine {
                    state.cursor.last_failure = Some(RoutineFailure {
                        option,
                        step_index,
                        reason: None,
                        timed_out: true,
                        tick: input.tick,
                    });
                }
            }
            Ending::Interrupted => {}
        }
    }
}

fn fill_doing<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) {
    let Some(doing) = state.doing.as_deref_mut() else {
        return;
    };
    let cursor = &*state.cursor;
    doing.character = input.character;
    doing.tick = input.tick;
    let held_by = state.holds.and_then(|h| h.body_held_by(input.character));
    let mover = decide_mover(state.base_mover, state.wants.steering(), held_by);
    doing.mover = Some(mover.host_report());
    let to_secs = |ticks: u64| {
        let t = i32::try_from(ticks).unwrap_or(i32::MAX);
        n(t) * input.dt
    };
    let next_routine = cursor
        .pending_start
        .as_ref()
        .map(|p| routines.routine_name(p.routine))
        .or_else(|| {
            state
                .choice
                .as_deref()
                .and_then(|ch| ch.option)
                .map(|opt| routines.routine_name(RoutineId::Option(opt)))
                .filter(|&name| name != "?")
        });
    doing.exit = cursor.exit.map(|e| ExitRecord {
        activity: e.activity,
        elapsed_ticks: e.total_ticks.saturating_sub(e.remaining_ticks),
        total_ticks: e.total_ticks,
        next_routine: if e.after == AfterExit::StartNext {
            next_routine
        } else {
            None
        },
    });
    let carried = effective_carried(cursor.active.as_ref(), state.holds, input.character);
    let held_body = effective_held_body(cursor.active.as_ref(), state.holds, input.character);
    doing.running = cursor.active.as_ref().map(|active| {
        let routine = routines.get(active.routine).expect("declared routine");
        let mut steps = Vec::with_capacity(active.frames.len());
        let mut side = None;
        let mut crossing_name = None;
        let mut crossing_holds_choice = false;
        for (depth, frame) in active.frames.iter().enumerate() {
            let step = resolve_step_at(routines, active.routine, &active.frames, depth);
            let elapsed_ticks = input.tick.saturating_sub(frame.started_tick);
            let limit_ticks = step.time_limit.or(frame.resolved.duration);
            let repeat = match &step.kind {
                StepKind::SubRoutine { repeat, .. } => match *repeat {
                    Repeat::Times(total) if total > 1 => {
                        Some((frame.repeats_done + 1, Some(total)))
                    }
                    Repeat::UntilFails | Repeat::Forever => Some((frame.repeats_done + 1, None)),
                    Repeat::Times(_) => None,
                },
                _ => None,
            };
            steps.push(ActiveStepRecord {
                name: step.name,
                elapsed_ticks,
                elapsed_seconds: to_secs(elapsed_ticks),
                limit_ticks,
                limit_seconds: limit_ticks.map(to_secs),
                holding_choice: step.hold_choice,
                repeat,
            });
            if let Some(cr) = frame.crossing() {
                crossing_name = Some(match cr.routine_id {
                    Some(id) => routines.routine_name(id),
                    None => match cr.kind {
                        super::cursor::CrossingKind::DefaultLink(_) => "default crossing",
                        super::cursor::CrossingKind::DefaultGate(_) => "waiting for gate",
                        _ => "crossing",
                    },
                });
                crossing_holds_choice = cr.holds_choice();
            }
            if let Some(s) = &frame.side
                && !s.ended
                && let StepKind::Alongside {
                    side: side_root, ..
                } = &step.kind
                && let Some(sf) = s.frames.first()
            {
                let se = input.tick.saturating_sub(sf.started_tick);
                let sl = side_root.time_limit.or(sf.resolved.duration);
                side = Some(ActiveStepRecord {
                    name: side_root.name,
                    elapsed_ticks: se,
                    elapsed_seconds: to_secs(se),
                    limit_ticks: sl,
                    limit_seconds: sl.map(to_secs),
                    holding_choice: side_root.hold_choice,
                    repeat: None,
                });
            }
        }
        let held_spot = active.effective_spot().or_else(|| {
            active
                .frames
                .last()
                .and_then(|f| f.pending_spot)
                .filter(|&s| input.spots.holder(s) == Some(input.character))
        });
        let routine_elapsed = input.tick.saturating_sub(active.started_tick);
        RunningRecord {
            routine: active.routine,
            routine_name: routine.name,
            steps,
            side,
            crossing_name,
            crossing_holds_choice,
            held_spot,
            carried,
            held_body,
            routine_elapsed_seconds: to_secs(routine_elapsed),
            routine_limit_seconds: routine.time_limit.map(to_secs),
        }
    });
}
