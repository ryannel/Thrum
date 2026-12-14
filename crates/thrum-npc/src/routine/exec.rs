//! Execution of routines in the act pass, two-phase spot settlement, rule-started routines,
//! despawn handling, and choice integration.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    About, Choice, ClaimEnded, ClaimRequests, Entity, Find, Mind, Reason, Scoring, SpotRef,
    SpotTag, Spots, SteeringWant, ThinkView, Wake, Want, Why, n, think,
};

use super::{
    cursor::{ActiveRoutine, AfterExit, Cursor, ExitState, FrameState, PendingStart, SideStack},
    record::{ActiveStepRecord, Doing, EndedRecord, ExitRecord, RunningRecord},
    types::{
        ClaimTarget, CustomStepCtx, EndStepCtx, Ending, ExitActivity, FailReason, GoTarget, Repeat,
        RoutineFailure, RoutineId, RoutineSet, StartRefused, Step, StepKind, StepOutcome, StepView,
    },
    wants::{ActivityId, CharacterWants, RouteStatus, RouteWant, WantSet},
};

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
}

/// Per-worker / per-pass outbox collected in Phase 1 and settled in entity order in Phase 2.
#[derive(Clone, Debug)]
pub struct ActOutbox<Evt = ()> {
    /// Spot claims requested this pass, settled in entity order.
    pub claims: ClaimRequests,
    /// Spot releases requested this pass, applied before claims settle.
    pub releases: Vec<(Entity, SpotRef)>,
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
        self.step_events.append(&mut other.step_events);
        self.ended.append(&mut other.ended);
    }

    /// Clear all buffers for reuse on the next tick.
    pub fn clear(&mut self) {
        self.releases.clear();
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
}

impl<'a, Char, State, Val, Evt> ActState<'a, Char, State, Val, Evt> {
    /// Build an [`ActState`] with no choice and no `Doing` record.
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
    let (choice, cursor) = target;
    if cursor.holds_choice() {
        choice.changed = false;
        if !choice.due(mind.cadence, tick) {
            return false;
        }
        let elapsed = tick.saturating_sub(choice.last);
        choice.last = tick;
        choice.wake = None;
        cursor.last_think_tick = tick;
        if let Some(why) = why {
            *why = Why {
                character,
                tick,
                elapsed,
                before: choice.option.map(|o| (o, choice.about)),
                reason: Some(if cursor.step_holding_choice {
                    Reason::HeldByStep
                } else {
                    Reason::Held
                }),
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
    if routines.get(routine).is_none() {
        return Err(StartRefused::UnknownRoutine);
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
            if let Some(d) = state.doing.as_deref_mut() {
                fill_doing(routines, input, state.cursor, d);
            }
            return Ok(());
        }
    }
    if let Some(ch) = state.choice.as_deref_mut() {
        ch.changed = false;
    }
    begin_routine(state.cursor, routine, about, value, input.tick, true);
    step_active(routines, input, state);
    sync_wants_and_hold(routines, state.cursor, state.wants);
    if let Some(d) = state.doing.as_deref_mut() {
        fill_doing(routines, input, state.cursor, d);
    }
    Ok(())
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
    if let Some(d) = state.doing.as_deref_mut() {
        fill_doing(routines, input, state.cursor, d);
    }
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
    if let Some(exit) = &mut state.cursor.exit {
        if exit.remaining_ticks > 0 {
            exit.remaining_ticks -= 1;
            state.wants.step = exit_wants(exit.activity);
            state.cursor.step_holding_choice = false;
            if let Some(d) = state.doing.as_deref_mut() {
                fill_doing(routines, input, state.cursor, d);
            }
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
            !active.rule_started && !state.cursor.step_holding_choice && choice_differs(ch, active)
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
                if let Some(d) = state.doing.as_deref_mut() {
                    fill_doing(routines, input, state.cursor, d);
                }
                return;
            }
        }
        if state.cursor.active.is_none()
            && let Some(ch) = state.choice.as_deref()
            && ch.wake != Some(Wake::Done)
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
    if let Some(d) = state.doing.as_deref_mut() {
        fill_doing(routines, input, state.cursor, d);
    }
}

/// Phase 2 of the act pass: apply releases, settle claim requests in entity order, complete or
/// fail any steps awaiting claim settlement, and sort step/ended events in entity order.
pub fn settle_act_pass<Ctx, Char, State, Val, Evt>(
    _routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    spots: &mut Spots,
    outbox: &mut ActOutbox<Evt>,
    claim_ended: &mut Vec<ClaimEnded>,
    mut finish_awaiting: impl FnMut(&Spots, &mut ActOutbox<Evt>),
) {
    outbox.releases.sort_unstable();
    outbox.releases.dedup();
    for &(who, spot) in &outbox.releases {
        spots.release(spot, who);
    }
    outbox.releases.clear();

    spots.settle(&mut outbox.claims, claim_ended);
    finish_awaiting(spots, outbox);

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
    let awaiting = state
        .cursor
        .active
        .as_ref()
        .and_then(|a| a.frames.last())
        .is_some_and(|f| f.resolved.awaiting_claim);
    if !awaiting {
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
        sync_wants_and_hold(routines, state.cursor, state.wants);
        if let Some(d) = state.doing.as_deref_mut() {
            fill_doing(routines, input, state.cursor, d);
        }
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
        sync_wants_and_hold(routines, state.cursor, state.wants);
        if let Some(d) = state.doing.as_deref_mut() {
            fill_doing(routines, input, state.cursor, d);
        }
    }
}

// --- Internal execution helpers ---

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
        held_spot: None,
        value,
        frames: vec![FrameState::new(0, tick)],
    });
}

fn about_place<Ctx>(about: About, input: &ActInput<'_, Ctx>) -> Option<Vector3> {
    match about {
        About::Nothing => None,
        About::Entity(e) => (input.entity_place)(e),
        About::Spot(s) => input.spots.pose(s).map(|(p, _)| p),
        About::Point { place, .. } => Some(place),
    }
}

fn make_view<'a, Ctx, State, Val>(
    input: &'a ActInput<'a, Ctx>,
    active: &'a ActiveRoutine<State, Val>,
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
        about_place: about_place(active.about, input),
        spot,
        spot_place,
        value: &active.value,
        world: input.world,
        seed: input.seed,
    }
}

fn resolve_step<'a, Ctx, Char, State, Val, Evt>(
    routines: &'a RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    frames: &[FrameState<State>],
) -> &'a Step<Ctx, Char, State, Val, Evt> {
    let routine = routines.get(routine_id).expect("declared routine");
    let mut step = &routine.steps[usize::from(frames[0].step_slot)];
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

fn resolve_step_at<'a, Ctx, Char, State, Val, Evt>(
    routines: &'a RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    frames: &[FrameState<State>],
    depth: usize,
) -> &'a Step<Ctx, Char, State, Val, Evt> {
    resolve_step(routines, routine_id, &frames[..=depth])
}

fn resolve_step_by_slots<'a, Ctx, Char, State, Val, Evt>(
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

fn transfer_spot_with_routines<Ctx, Char, State, Val, Evt>(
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
    let mut holding = false;
    for depth in 0..active.frames.len() {
        let step = resolve_step_at(routines, active.routine, &active.frames, depth);
        if step.hold_choice {
            holding = true;
            break;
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

enum LeafTick {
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
{
    let active = state.cursor.active.as_mut().expect("active");
    let step = resolve_step(routines, active.routine, &active.frames);
    let leaf_idx = active.frames.len() - 1;
    let first_tick = !active.frames[leaf_idx].begun;
    if first_tick {
        active.frames[leaf_idx].begun = true;
        active.frames[leaf_idx].started_tick = input.tick;
    }
    let started_tick = active.frames[leaf_idx].started_tick;

    if let Some(limit) = step.time_limit
        && input.tick.saturating_sub(started_tick) > limit
    {
        return LeafTick::Ended(Ending::TimedOut);
    }

    match &step.kind {
        StepKind::GoTo { .. } | StepKind::ClaimSpot { .. } | StepKind::ClaimAndGo { .. } => {
            run_move_or_claim_leaf(
                routines,
                step,
                active,
                leaf_idx,
                first_tick,
                input,
                state.outbox,
            )
        }
        StepKind::Custom { run, .. } => {
            let spot = active.effective_spot();
            let spot_place = spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p));
            let about_pos = about_place(active.about, input);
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
        _ => run_simple_leaf(step, active, leaf_idx, first_tick, input, state.outbox),
    }
}

fn run_simple_leaf<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_idx: usize,
    first_tick: bool,
    input: &ActInput<'_, Ctx>,
    outbox: &mut ActOutbox<Evt>,
) -> LeafTick {
    let started_tick = active.frames[leaf_idx].started_tick;
    match &step.kind {
        StepKind::Wait { duration } => {
            if first_tick {
                let view = make_view(input, active, started_tick);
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
        StepKind::ActivityFor { activity, duration } => {
            if first_tick {
                let (act, dur) = {
                    let view = make_view(input, active, started_tick);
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
                    let view = make_view(input, active, started_tick);
                    activity.resolve(&view)
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.activity = Some(act);
                leaf.wants.activity = Some(act);
            }
            let view = make_view(input, active, started_tick);
            if until(&view) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::Stance { stance, duration } => {
            if first_tick {
                let (s, dur) = {
                    let view = make_view(input, active, started_tick);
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
                    let view = make_view(input, active, started_tick);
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
                    let view = make_view(input, active, started_tick);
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
                    let view = make_view(input, active, started_tick);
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
                    let view = make_view(input, active, started_tick);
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
        StepKind::SendEvent { make } => {
            let view = make_view(input, active, started_tick);
            if let Some(event) = make(&view) {
                outbox.step_events.push((input.character, event));
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        StepKind::LeaveSpot => {
            let mut released = None;
            for frame in active.frames.iter_mut().rev() {
                if let Some(s) = frame.held_spot.take() {
                    released = Some(s);
                    break;
                }
            }
            if released.is_none() {
                released = active.held_spot.take();
            }
            if let Some(s) = released {
                outbox.releases.push((input.character, s));
            } else {
                for s in input.spots.held_by(input.character) {
                    outbox.releases.push((input.character, s));
                }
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

fn run_move_or_claim_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    step: &Step<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_idx: usize,
    first_tick: bool,
    input: &ActInput<'_, Ctx>,
    outbox: &mut ActOutbox<Evt>,
) -> LeafTick {
    let started_tick = active.frames[leaf_idx].started_tick;
    let spot_place = active
        .effective_spot()
        .and_then(|s| input.spots.pose(s).map(|(p, _)| p));
    let about_pos = about_place(active.about, input);

    match &step.kind {
        StepKind::GoTo {
            target,
            arrival,
            pace,
            filter,
            succeed_when_gone,
        } => {
            if first_tick {
                let (rp, rf, rpos) = {
                    let view = make_view(input, active, started_tick);
                    let rp = pace.map(|p| p.resolve(&view));
                    let rf = filter.map(|f| f.resolve(&view));
                    let rpos = match target {
                        GoTarget::Asked(f) => Some(f(&view)),
                        _ => None,
                    };
                    (rp, rf, rpos)
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.resolved.pace = rp;
                leaf.resolved.filter = rf;
                leaf.resolved.place = rpos;
            }
            let dest = match target {
                GoTarget::Point(p) => Some(*p),
                GoTarget::Asked(_) => active.frames[leaf_idx].resolved.place,
                GoTarget::Entity(e) => (input.entity_place)(*e),
                GoTarget::About => about_pos,
                GoTarget::Spot(s) => input.spots.pose(*s).map(|(p, _)| p),
                GoTarget::HeldSpot => spot_place,
            };
            let Some(dest) = dest else {
                if *succeed_when_gone {
                    return LeafTick::Ended(Ending::Succeeded);
                }
                let reason = match target {
                    GoTarget::HeldSpot | GoTarget::Spot(_) => FailReason::SpotLost,
                    _ => FailReason::Gone,
                };
                return LeafTick::Ended(Ending::Failed(reason));
            };
            if !first_tick && input.route_status == RouteStatus::NoWay {
                return LeafTick::Ended(Ending::Failed(FailReason::NoWay));
            }
            if (input.position - dest).length() <= *arrival
                || (!first_tick && input.route_status == RouteStatus::Arrived)
            {
                return LeafTick::Ended(Ending::Succeeded);
            }
            let walk_to = match input.route_status {
                RouteStatus::Following { corner } if !first_tick => corner,
                _ => dest,
            };
            let leaf = &mut active.frames[leaf_idx];
            leaf.wants.route = Some(RouteWant {
                target: dest,
                filter: leaf.resolved.filter,
            });
            leaf.wants.steering = Some(SteeringWant {
                want: Want::Seek(walk_to),
                pace: leaf.resolved.pace,
            });
            LeafTick::Running
        }
        StepKind::ClaimSpot { target, .. } => {
            if first_tick {
                let (found, resolved_tag) = {
                    let view = make_view(input, active, started_tick);
                    find_claim_target(target, &view, input)
                };
                active.frames[leaf_idx].resolved.tag = resolved_tag;
                let Some(spot) = found else {
                    return LeafTick::Ended(Ending::Failed(FailReason::NoSpot));
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.pending_spot = Some(spot);
                leaf.resolved.awaiting_claim = true;
                outbox.claims.request(input.character, spot);
            }
            LeafTick::Running
        }
        StepKind::ClaimAndGo {
            target,
            arrival,
            pace,
            filter,
            keep,
        } => {
            if first_tick {
                let (rp, rf, found, resolved_tag) = {
                    let view = make_view(input, active, started_tick);
                    let rp = pace.map(|p| p.resolve(&view));
                    let rf = filter.map(|f| f.resolve(&view));
                    let (f, rt) = find_claim_target(target, &view, input);
                    (rp, rf, f, rt)
                };
                active.frames[leaf_idx].resolved.tag = resolved_tag;
                let Some(spot) = found else {
                    return LeafTick::Ended(Ending::Failed(FailReason::NoSpot));
                };
                let Some((dest, _)) = input.spots.pose(spot) else {
                    return LeafTick::Ended(Ending::Failed(FailReason::NoSpot));
                };
                let leaf = &mut active.frames[leaf_idx];
                leaf.pending_spot = Some(spot);
                leaf.resolved.awaiting_claim = true;
                leaf.resolved.pace = rp;
                leaf.resolved.filter = rf;
                leaf.wants.route = Some(RouteWant {
                    target: dest,
                    filter: rf,
                });
                leaf.wants.steering = Some(SteeringWant {
                    want: Want::Seek(dest),
                    pace: rp,
                });
                outbox.claims.request(input.character, spot);
                return LeafTick::Running;
            }
            let Some(spot) = active.frames[leaf_idx].pending_spot else {
                return LeafTick::Ended(Ending::Failed(FailReason::SpotLost));
            };
            if input.spots.holder(spot) != Some(input.character) || !input.spots.is_open(spot) {
                active.frames[leaf_idx].pending_spot = None;
                return LeafTick::Ended(Ending::Failed(FailReason::SpotLost));
            }
            if input.route_status == RouteStatus::NoWay {
                return LeafTick::Ended(Ending::Failed(FailReason::NoWay));
            }
            let Some((dest, _)) = input.spots.pose(spot) else {
                active.frames[leaf_idx].pending_spot = None;
                return LeafTick::Ended(Ending::Failed(FailReason::SpotLost));
            };
            if (input.position - dest).length() <= *arrival
                || input.route_status == RouteStatus::Arrived
            {
                active.frames[leaf_idx].pending_spot = None;
                if !keep {
                    transfer_spot_with_routines(routines, active, input.character, spot, outbox);
                }
                return LeafTick::Ended(Ending::Succeeded);
            }
            let walk_to = match input.route_status {
                RouteStatus::Following { corner } => corner,
                _ => dest,
            };
            let leaf = &mut active.frames[leaf_idx];
            leaf.wants.route = Some(RouteWant {
                target: dest,
                filter: leaf.resolved.filter,
            });
            leaf.wants.steering = Some(SteeringWant {
                want: Want::Seek(walk_to),
                pace: leaf.resolved.pace,
            });
            LeafTick::Running
        }
        _ => unreachable!("handled by caller"),
    }
}

fn find_claim_target<Ctx, Val>(
    target: &ClaimTarget<Ctx, Val>,
    view: &StepView<'_, Ctx, Val>,
    input: &ActInput<'_, Ctx>,
) -> (Option<SpotRef>, Option<SpotTag>) {
    match target {
        ClaimTarget::AboutSpot => {
            let found = match view.about {
                About::Spot(s)
                    if input.spots.is_open(s)
                        && input.spots.holder(s).is_none_or(|h| h == input.character) =>
                {
                    Some(s)
                }
                _ => None,
            };
            (found, None)
        }
        ClaimTarget::Nearest {
            tag,
            radius,
            least,
            owner,
            refuse,
        } => {
            let resolved_tag = tag.resolve(view);
            let mut query = Find::nearest(input.character, resolved_tag, input.position, *radius)
                .at_least(*least);
            if let Some(owner) = owner {
                query = query.of(*owner);
            }
            let found = input
                .spots
                .find(&query, |o| refuse.is_some_and(|f| f(view, o)))
                .map(|found| found.spot);
            (found, Some(resolved_tag))
        }
    }
}

struct EndingContext {
    about: About,
    about_pos: Option<Vector3>,
    spot: Option<SpotRef>,
    spot_place: Option<Vector3>,
}

fn ending_context<Ctx, State, Val>(
    active: &ActiveRoutine<State, Val>,
    input: &ActInput<'_, Ctx>,
) -> EndingContext {
    let spot = active.effective_spot();
    EndingContext {
        about: active.about,
        about_pos: about_place(active.about, input),
        spot,
        spot_place: spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p)),
    }
}

fn call_ending_fn<Ctx, Char, State, Val, Evt>(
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
            world: input.world,
            seed: input.seed,
            character_data: char_data,
            routine_value: value,
            events: &mut outbox.step_events,
        };
        end_fn(&mut ctx, ending, &frame.step_state);
    }
}

fn run_side_steps<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
{
    let Some(active) = state.cursor.active.as_mut() else {
        return;
    };
    let len = active.frames.len();
    for depth in 0..len {
        let has_active_side = active.frames[depth]
            .side
            .as_ref()
            .is_some_and(|s| !s.ended && !s.frames.is_empty());
        if !has_active_side {
            continue;
        }
        let step = resolve_step_at(routines, active.routine, &active.frames, depth);
        let StepKind::Alongside {
            side: side_root, ..
        } = &step.kind
        else {
            continue;
        };
        let ectx = ending_context(active, input);
        let mut side_stack = active.frames[depth].side.take().expect("side");
        let side_frame = &mut side_stack.frames[0];
        let first_tick = !side_frame.begun;
        if first_tick {
            side_frame.begun = true;
            side_frame.started_tick = input.tick;
        }
        let started_tick = side_frame.started_tick;
        let ended = if let Some(limit) = side_root.time_limit
            && input.tick.saturating_sub(started_tick) > limit
        {
            Some(Ending::TimedOut)
        } else {
            run_simple_side_leaf(
                side_root,
                side_frame,
                first_tick,
                input,
                &ectx,
                (&mut active.value, state.char_data, state.outbox),
            )
        };
        if let Some(ending) = ended {
            call_ending_fn(
                side_root,
                side_frame,
                ending,
                input,
                &ectx,
                (&mut active.value, state.char_data, state.outbox),
            );
            side_frame.wants = WantSet::default();
            if let Some(s) = side_frame.pending_spot.take() {
                state.outbox.releases.push((input.character, s));
            }
            if let Some(d) = state.doing.as_deref_mut() {
                d.push_step(EndedRecord {
                    name: side_root.name,
                    at_step: None,
                    ending,
                    tick: input.tick,
                });
            }
            side_stack.ended = true;
            side_stack.frames.clear();
        }
        active.frames[depth].side = Some(side_stack);
    }
}

fn run_simple_side_leaf<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    frame: &mut FrameState<State>,
    first_tick: bool,
    input: &ActInput<'_, Ctx>,
    ectx: &EndingContext,
    target: (&mut Val, &mut Char, &mut ActOutbox<Evt>),
) -> Option<Ending> {
    let (value, char_data, outbox) = target;
    let started_tick = frame.started_tick;
    let view = StepView {
        character: input.character,
        tick: input.tick,
        started_tick,
        elapsed_ticks: input.tick.saturating_sub(started_tick),
        dt: input.dt,
        about: ectx.about,
        about_place: ectx.about_pos,
        spot: ectx.spot,
        spot_place: ectx.spot_place,
        value,
        world: input.world,
        seed: input.seed,
    };
    match &step.kind {
        StepKind::Wait { duration } => {
            if first_tick {
                frame.resolved.duration = Some(duration.resolve(&view));
            }
            (input.tick.saturating_sub(started_tick) >= frame.resolved.duration.unwrap_or(0))
                .then_some(Ending::Succeeded)
        }
        StepKind::Look { target, duration } => {
            if first_tick {
                let t = target.resolve(&view);
                frame.resolved.look = Some(t);
                frame.resolved.duration = duration.map(|d| d.resolve(&view));
                frame.wants.look = Some(t);
            }
            frame
                .resolved
                .duration
                .filter(|&d| input.tick.saturating_sub(started_tick) >= d)
                .map(|_| Ending::Succeeded)
        }
        StepKind::Gesture { gesture, duration } => {
            if first_tick {
                let g = gesture.resolve(&view);
                frame.resolved.gesture = Some(g);
                frame.resolved.duration = duration.map(|d| d.resolve(&view));
                frame.wants.gesture = Some(g);
            }
            frame
                .resolved
                .duration
                .filter(|&d| input.tick.saturating_sub(started_tick) >= d)
                .map(|_| Ending::Succeeded)
        }
        StepKind::Reach { target, duration } => {
            if first_tick {
                let t = target.resolve(&view);
                frame.resolved.reach = Some(t);
                frame.resolved.duration = duration.map(|d| d.resolve(&view));
                frame.wants.reach = Some(t);
            }
            frame
                .resolved
                .duration
                .filter(|&d| input.tick.saturating_sub(started_tick) >= d)
                .map(|_| Ending::Succeeded)
        }
        StepKind::Stance { stance, duration } => {
            if first_tick {
                let s = stance.resolve(&view);
                frame.resolved.stance = Some(s);
                frame.resolved.duration = duration.map(|d| d.resolve(&view));
                frame.wants.stance = Some(s);
            }
            frame
                .resolved
                .duration
                .filter(|&d| input.tick.saturating_sub(started_tick) >= d)
                .map(|_| Ending::Succeeded)
        }
        StepKind::Support { support, duration } => {
            if first_tick {
                let s = support.resolve(&view);
                frame.resolved.support = Some(s);
                frame.resolved.duration = duration.map(|d| d.resolve(&view));
                frame.wants.support = Some(s);
            }
            frame
                .resolved
                .duration
                .filter(|&d| input.tick.saturating_sub(started_tick) >= d)
                .map(|_| Ending::Succeeded)
        }
        StepKind::ActivityFor { activity, duration } => {
            if first_tick {
                let a = activity.resolve(&view);
                frame.resolved.activity = Some(a);
                frame.resolved.duration = Some(duration.resolve(&view));
                frame.wants.activity = Some(a);
            }
            (input.tick.saturating_sub(started_tick) >= frame.resolved.duration.unwrap_or(0))
                .then_some(Ending::Succeeded)
        }
        StepKind::ActivityUntil { activity, until } => {
            if first_tick {
                let a = activity.resolve(&view);
                frame.resolved.activity = Some(a);
                frame.wants.activity = Some(a);
            }
            until(&view).then_some(Ending::Succeeded)
        }
        StepKind::SendEvent { make } => {
            if let Some(ev) = make(&view) {
                outbox.step_events.push((input.character, ev));
            }
            Some(Ending::Succeeded)
        }
        StepKind::Custom { run, .. } => {
            let ticks_since = frame
                .last_run_tick
                .map_or(0, |last| input.tick.saturating_sub(last));
            frame.last_run_tick = Some(input.tick);
            let mut ctx = CustomStepCtx {
                character: input.character,
                tick: input.tick,
                started_tick,
                dt: input.dt,
                about: ectx.about,
                about_place: ectx.about_pos,
                spot: ectx.spot,
                spot_place: ectx.spot_place,
                world: input.world,
                seed: input.seed,
                character_data: char_data,
                routine_value: value,
                wants: &mut frame.wants,
                events: &mut outbox.step_events,
            };
            match run(&mut ctx, &mut frame.step_state, ticks_since) {
                StepOutcome::Running => None,
                StepOutcome::Succeeded => Some(Ending::Succeeded),
                StepOutcome::Failed(reason) => Some(Ending::Failed(reason)),
            }
        }
        _ => None,
    }
}

fn close_side_if_active<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    frame: &FrameState<State>,
    input: &ActInput<'_, Ctx>,
    ectx: &EndingContext,
    value: &mut Val,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) {
    if let Some(side) = &frame.side
        && !side.ended
        && let StepKind::Alongside {
            side: side_root, ..
        } = &step.kind
        && let Some(sf) = side.frames.first()
    {
        call_ending_fn(
            side_root,
            sf,
            Ending::Interrupted,
            input,
            ectx,
            (value, state.char_data, state.outbox),
        );
        if let Some(s) = sf.pending_spot {
            state.outbox.releases.push((input.character, s));
        }
        if let Some(d) = state.doing.as_deref_mut() {
            d.push_step(EndedRecord {
                name: side_root.name,
                at_step: None,
                ending: Ending::Interrupted,
                tick: input.tick,
            });
        }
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
        let Some(frame) = active.frames.pop() else {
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

        if ending != Ending::Succeeded
            && let Some(spot) = frame.pending_spot
        {
            state.outbox.releases.push((input.character, spot));
        }
        if let Some(spot) = frame.held_spot {
            state.outbox.releases.push((input.character, spot));
        }

        let ectx = ending_context(active, input);
        let mut value = std::mem::take(&mut active.value);
        close_side_if_active(step, &frame, input, &ectx, &mut value, state);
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
            let routine = routines.get(active.routine).expect("declared routine");
            if ending == Ending::Succeeded {
                let next_slot = frame.step_slot + 1;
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
            let finished = state.cursor.active.take().expect("active");
            emit_routine_ended(
                routines,
                input,
                &finished,
                (ending, failing_step_index, failing_step_name, held_spot),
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
        let frame = active.frames.pop().expect("frame");
        let mut path: Vec<u16> = active.frames.iter().map(|f| f.step_slot).collect();
        path.push(frame.step_slot);
        let step = resolve_step_by_slots(routines, active.routine, &path);
        if let Some(s) = frame.pending_spot {
            state.outbox.releases.push((input.character, s));
        }
        if let Some(s) = frame.held_spot {
            state.outbox.releases.push((input.character, s));
        }
        let ectx = ending_context(active, input);
        let mut value = std::mem::take(&mut active.value);
        close_side_if_active(step, &frame, input, &ectx, &mut value, state);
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

    while let Some(frame) = finished.frames.pop() {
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
        if let Some(s) = frame.pending_spot {
            state.outbox.releases.push((input.character, s));
        }
        if let Some(s) = frame.held_spot {
            state.outbox.releases.push((input.character, s));
        }
        let ectx = ending_context(&finished, input);
        close_side_if_active(step, &frame, input, &ectx, &mut finished.value, state);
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

    emit_routine_ended(
        routines,
        input,
        &finished,
        (ending, leaf_step_index, leaf_step_name, held_spot),
        state,
        notify_choice,
    );
    leaf_exit
}

fn emit_routine_ended<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    finished: &ActiveRoutine<State, Val>,
    info: (Ending, u16, &'static str, Option<SpotRef>),
    state: &mut ActState<'_, Char, State, Val, Evt>,
    notify_choice: bool,
) {
    let (ending, step_index, step_name, held_spot) = info;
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
        about_place: about_place(finished.about, input),
        held_spot,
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
    cursor: &Cursor<State, Val>,
    doing: &mut Doing,
) {
    doing.character = input.character;
    doing.tick = input.tick;
    let to_secs = |ticks: u64| {
        let t = i32::try_from(ticks).unwrap_or(i32::MAX);
        n(t) * input.dt
    };
    doing.exit = cursor.exit.map(|e| ExitRecord {
        activity: e.activity,
        elapsed_ticks: e.total_ticks.saturating_sub(e.remaining_ticks),
        total_ticks: e.total_ticks,
    });
    doing.running = cursor.active.as_ref().map(|active| {
        let routine = routines.get(active.routine).expect("declared routine");
        let mut steps = Vec::with_capacity(active.frames.len());
        let mut side = None;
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
            held_spot,
            routine_elapsed_seconds: to_secs(routine_elapsed),
            routine_limit_seconds: routine.time_limit.map(to_secs),
        }
    });
}
