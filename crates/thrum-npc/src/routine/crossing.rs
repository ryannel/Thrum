//! Crossing and gate execution inside route-following steps (`GoTo`, `ClaimAndGo`, `Pursue`).

use crate::{BaseMover, Entity, Holds, Memory, SteeringWant, Want};

use super::{
    cursor::{ActiveCrossing, ActiveRoutine, CrossingKind, FrameState, SideStack},
    exec::{
        ActInput, ActOutbox, ActState, EndingContext, LeafTick, NoiseRequest, about_place,
        call_ending_fn, effective_carried, effective_held_body, ending_context, resolve_step_at,
        resolve_step_by_slots, resolve_step_from, resolve_told_target,
    },
    side::close_side_if_active,
    types::{
        CustomStepCtx, Ending, FailReason, Repeat, RoutineId, RoutineSet, Step, StepKind,
        StepOutcome, StepView,
    },
    wants::{NavGate, NavGateId, NavLink, RouteStatus},
};

/// Request emitted every tick a step is crossing a nav link by the default straight-line crossing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DefaultCrossingRequest {
    /// Character crossing the link.
    pub character: Entity,
    /// Link with its near and far ends.
    pub link: NavLink,
}

/// One-shot request emitted when a character stands at a shut nav gate with no declared gate
/// routine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpenGateRequest {
    /// Character asking for the gate to be opened.
    pub character: Entity,
    /// Gate to open.
    pub gate: NavGateId,
}

/// Result of checking / stepping an active crossing or gate inside a route-following leaf step.
pub(super) enum CrossingTick {
    /// No crossing or gate is active (or it just succeeded): caller carries on with normal walking.
    CarryOn,
    /// Crossing or gate handling is in progress this tick; caller returns `LeafTick::Running`.
    Running,
    /// Crossing or gate routine failed or timed out; caller fails with this reason.
    Failed(FailReason),
}

/// Check for a nav link or shut nav gate on `input.route_status` and step any active crossing
/// inside `active.frames[leaf_idx]`.
pub(super) fn step_crossing_or_gate<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    leaf_idx: usize,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) -> CrossingTick
where
    State: Default,
    Val: Default,
{
    let has_crossing = state
        .cursor
        .active
        .as_ref()
        .is_some_and(|a| a.frames[leaf_idx].crossing().is_some());

    if !has_crossing {
        match input.route_status {
            RouteStatus::LinkAhead(link) => {
                // Control-function characters refuse both default crossings and body-moving
                // link crossings (a link crossing always hands movement to the game).
                if state.base_mover == BaseMover::ControlFunction {
                    return CrossingTick::Failed(FailReason::NoWay);
                }
                if let Some(cr) = routines.crossing_for(link.kind) {
                    let routine_id = cr.id;
                    let active = state.cursor.active.as_mut().expect("active");
                    active.frames[leaf_idx].extra_mut().crossing = Some(Box::new(ActiveCrossing {
                        kind: CrossingKind::Link(link),
                        routine_id: Some(routine_id),
                        started_tick: input.tick,
                        frames: vec![FrameState::new(0, input.tick)],
                        gate_open_asked: false,
                    }));
                } else {
                    let active = state.cursor.active.as_mut().expect("active");
                    active.frames[leaf_idx].extra_mut().crossing = Some(Box::new(ActiveCrossing {
                        kind: CrossingKind::DefaultLink(link),
                        routine_id: None,
                        started_tick: input.tick,
                        frames: Vec::new(),
                        gate_open_asked: false,
                    }));
                    active.frames[leaf_idx].wants.steering =
                        Some(SteeringWant::new(Want::MovedByGame));
                    state.outbox.default_crossings.push(DefaultCrossingRequest {
                        character: input.character,
                        link,
                    });
                    return CrossingTick::Running;
                }
            }
            RouteStatus::GateAhead(gate) if !gate.open => {
                if !gate.at_stop {
                    return CrossingTick::CarryOn;
                }
                if let Some(gr) = routines.gate_for(gate.kind) {
                    if state.base_mover == BaseMover::ControlFunction
                        && gr.contains_moving_body_step()
                    {
                        return CrossingTick::Failed(FailReason::NoWay);
                    }
                    let routine_id = gr.id;
                    let active = state.cursor.active.as_mut().expect("active");
                    active.frames[leaf_idx].extra_mut().crossing = Some(Box::new(ActiveCrossing {
                        kind: CrossingKind::Gate(gate),
                        routine_id: Some(routine_id),
                        started_tick: input.tick,
                        frames: vec![FrameState::new(0, input.tick)],
                        gate_open_asked: false,
                    }));
                } else {
                    let active = state.cursor.active.as_mut().expect("active");
                    active.frames[leaf_idx].extra_mut().crossing = Some(Box::new(ActiveCrossing {
                        kind: CrossingKind::DefaultGate(gate.id),
                        routine_id: None,
                        started_tick: input.tick,
                        frames: Vec::new(),
                        gate_open_asked: true,
                    }));
                    active.frames[leaf_idx].wants.steering = Some(SteeringWant::new(Want::Stop));
                    state.outbox.open_gates.push(OpenGateRequest {
                        character: input.character,
                        gate: gate.id,
                    });
                    return CrossingTick::Running;
                }
            }
            _ => return CrossingTick::CarryOn,
        }
    }

    // Active crossing exists; step it.
    let kind = state.cursor.active.as_ref().expect("active").frames[leaf_idx]
        .crossing()
        .expect("crossing")
        .kind;

    match kind {
        CrossingKind::DefaultLink(orig_link) => {
            if let RouteStatus::LinkAhead(link) = input.route_status {
                let active = state.cursor.active.as_mut().expect("active");
                if let Some(c) = active.frames[leaf_idx]
                    .extra
                    .as_deref_mut()
                    .and_then(|e| e.crossing.as_deref_mut())
                {
                    c.kind = CrossingKind::DefaultLink(link);
                }
                active.frames[leaf_idx].wants.steering = Some(SteeringWant::new(Want::MovedByGame));
                state.outbox.default_crossings.push(DefaultCrossingRequest {
                    character: input.character,
                    link,
                });
                CrossingTick::Running
            } else {
                let active = state.cursor.active.as_mut().expect("active");
                let _ = orig_link;
                if let Some(e) = active.frames[leaf_idx].extra.as_deref_mut() {
                    e.crossing = None;
                }
                active.frames[leaf_idx].prune_extra();
                active.frames[leaf_idx].wants.steering = None;
                CrossingTick::CarryOn
            }
        }
        CrossingKind::DefaultGate(gate_id) => {
            if let RouteStatus::GateAhead(gate) = input.route_status
                && !gate.open
            {
                let active = state.cursor.active.as_mut().expect("active");
                if gate.at_stop
                    && let Some(c) = active.frames[leaf_idx]
                        .extra
                        .as_deref_mut()
                        .and_then(|e| e.crossing.as_deref_mut())
                    && !c.gate_open_asked
                {
                    c.gate_open_asked = true;
                    state.outbox.open_gates.push(OpenGateRequest {
                        character: input.character,
                        gate: gate.id,
                    });
                }
                let _ = gate_id;
                active.frames[leaf_idx].wants.steering = Some(SteeringWant::new(Want::Stop));
                CrossingTick::Running
            } else {
                let active = state.cursor.active.as_mut().expect("active");
                if let Some(e) = active.frames[leaf_idx].extra.as_deref_mut() {
                    e.crossing = None;
                }
                active.frames[leaf_idx].prune_extra();
                active.frames[leaf_idx].wants.steering = None;
                CrossingTick::CarryOn
            }
        }
        CrossingKind::Link(_) | CrossingKind::Gate(_) => {
            // Update gate open/at_stop status from latest route_status if still a gate.
            if let RouteStatus::GateAhead(latest_gate) = input.route_status {
                let active = state.cursor.active.as_mut().expect("active");
                if let Some(c) = active.frames[leaf_idx]
                    .extra
                    .as_deref_mut()
                    .and_then(|e| e.crossing.as_deref_mut())
                    && matches!(c.kind, CrossingKind::Gate(_))
                {
                    c.kind = CrossingKind::Gate(latest_gate);
                }
            }
            step_declared_crossing(routines, leaf_idx, input, state)
        }
    }
}

fn step_declared_crossing<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    leaf_idx: usize,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) -> CrossingTick
where
    State: Default,
    Val: Default,
{
    let active = state.cursor.active.as_mut().expect("active");
    let mut crossing = active.frames[leaf_idx]
        .extra
        .as_deref_mut()
        .and_then(|e| e.crossing.take())
        .expect("crossing");
    let routine_id = crossing.routine_id.expect("declared crossing routine");
    let is_link = matches!(crossing.kind, CrossingKind::Link(_));
    let link = match crossing.kind {
        CrossingKind::Link(l) => Some(l),
        _ => None,
    };
    let gate = match crossing.kind {
        CrossingKind::Gate(g) => Some(g),
        _ => None,
    };

    // Check routine-wide time limit on the crossing routine.
    let timed_out = routines
        .get(routine_id)
        .and_then(|r| r.time_limit)
        .is_some_and(|limit| input.tick.saturating_sub(crossing.started_tick) > limit);
    let memory = state.memory.as_deref();
    if timed_out {
        close_crossing_frames(
            routines,
            &mut crossing,
            active,
            input,
            (state.char_data, state.outbox, state.holds, memory),
            Ending::TimedOut,
        );
        active.frames[leaf_idx].prune_extra();
        active.frames[leaf_idx].wants.steering = None;
        return CrossingTick::Failed(FailReason::TimedOut);
    }

    let mut result = CrossingTick::Running;
    for _ in 0..32 {
        if crossing.frames.is_empty() {
            result = CrossingTick::CarryOn;
            break;
        }
        if let Some(timeout_res) = descend_crossing_containers(
            routines,
            routine_id,
            &mut crossing,
            active,
            input,
            (state.char_data, state.outbox, state.holds, memory),
        ) {
            result = timeout_res;
            break;
        }
        if crossing.frames.is_empty() {
            result = CrossingTick::CarryOn;
            break;
        }
        step_crossing_alongside_sides(
            routines,
            routine_id,
            &mut crossing,
            (link, gate),
            (active, input),
            (state.char_data, state.outbox, state.holds, memory),
        );

        let depth = crossing.frames.len() - 1;
        let step = resolve_step_at(routines, routine_id, &crossing.frames, depth);
        let frame = &mut crossing.frames[depth];
        let first_tick = !frame.begun;
        if first_tick {
            frame.begun = true;
            frame.started_tick = input.tick;
        }
        let started_tick = frame.started_tick;
        if let Some(limit) = step.time_limit
            && input.tick.saturating_sub(started_tick) > limit
        {
            if let Some(done) = finish_crossing_leaf(
                routines,
                routine_id,
                &mut crossing,
                Ending::TimedOut,
                (link, gate),
                (active, input),
                (state.char_data, state.outbox, state.holds, memory),
            ) {
                result = done;
                break;
            }
            continue;
        }
        if step.moves_body || is_link {
            frame.wants.steering = Some(SteeringWant::new(Want::MovedByGame));
        }

        let tick_out = run_crossing_leaf_step(
            step,
            &mut crossing.frames[depth],
            (first_tick, started_tick, link, gate),
            (active, input),
            (state.char_data, state.outbox, state.holds, memory),
        );

        match tick_out {
            LeafTick::Running => {
                result = CrossingTick::Running;
                break;
            }
            LeafTick::Ended(ending) => {
                if let Some(done) = finish_crossing_leaf(
                    routines,
                    routine_id,
                    &mut crossing,
                    ending,
                    (link, gate),
                    (active, input),
                    (state.char_data, state.outbox, state.holds, memory),
                ) {
                    result = done;
                    break;
                }
            }
        }
    }

    match result {
        CrossingTick::Running => {
            // Link crossings hand movement to the game; gate routines stop forward parent
            // steering at the gate stop (unless a step inside the gate routine sets its own).
            active.frames[leaf_idx].wants.steering = if is_link {
                Some(SteeringWant::new(Want::MovedByGame))
            } else {
                Some(SteeringWant::new(Want::Stop))
            };
            active.frames[leaf_idx].extra_mut().crossing = Some(crossing);
        }
        CrossingTick::CarryOn | CrossingTick::Failed(_) => {
            active.frames[leaf_idx].wants.steering = None;
            active.frames[leaf_idx].prune_extra();
        }
    }
    result
}

fn descend_crossing_containers<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    crossing: &mut ActiveCrossing<State>,
    active: &mut ActiveRoutine<State, Val>,
    input: &ActInput<'_, Ctx>,
    ctx_io: (
        &mut Char,
        &mut ActOutbox<Evt>,
        Option<&Holds>,
        Option<&Memory>,
    ),
) -> Option<CrossingTick>
where
    State: Default,
{
    let (char_data, outbox, holds, memory) = ctx_io;
    let link = match crossing.kind {
        CrossingKind::Link(l) => Some(l),
        _ => None,
    };
    let gate = match crossing.kind {
        CrossingKind::Gate(g) => Some(g),
        _ => None,
    };
    loop {
        let depth = crossing.frames.len().checked_sub(1)?;
        let step = resolve_step_at(routines, routine_id, &crossing.frames, depth);
        let frame = &mut crossing.frames[depth];
        if frame.begun
            && let Some(limit) = step.time_limit
            && input.tick.saturating_sub(frame.started_tick) > limit
        {
            if let Some(done) = finish_crossing_leaf(
                routines,
                routine_id,
                crossing,
                Ending::TimedOut,
                (link, gate),
                (active, input),
                (char_data, outbox, holds, memory),
            ) {
                return Some(done);
            }
            continue;
        }
        match &step.kind {
            StepKind::SubRoutine { steps, .. } => {
                if !frame.begun {
                    frame.begun = true;
                    frame.started_tick = input.tick;
                }
                if steps.is_empty() {
                    if let Some(done) = finish_crossing_leaf(
                        routines,
                        routine_id,
                        crossing,
                        Ending::Succeeded,
                        (link, gate),
                        (active, input),
                        (char_data, outbox, holds, memory),
                    ) {
                        return Some(done);
                    }
                    continue;
                }
                crossing.frames.push(FrameState::new(0, input.tick));
            }
            StepKind::FirstThatCan { alternatives } => {
                if !frame.begun {
                    frame.begun = true;
                    frame.started_tick = input.tick;
                }
                if alternatives.is_empty() {
                    if let Some(done) = finish_crossing_leaf(
                        routines,
                        routine_id,
                        crossing,
                        Ending::Failed(FailReason::NoWay),
                        (link, gate),
                        (active, input),
                        (char_data, outbox, holds, memory),
                    ) {
                        return Some(done);
                    }
                    continue;
                }
                crossing.frames.push(FrameState::new(0, input.tick));
            }
            StepKind::Alongside { .. } => {
                if !frame.begun {
                    frame.begun = true;
                    frame.started_tick = input.tick;
                }
                if frame.side.is_none() {
                    frame.side = Some(Box::new(SideStack {
                        frames: vec![FrameState::new(0, input.tick)],
                        ended: false,
                    }));
                }
                crossing.frames.push(FrameState::new(0, input.tick));
            }
            _ => return None,
        }
    }
}

fn step_crossing_alongside_sides<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    crossing: &mut ActiveCrossing<State>,
    lg: (Option<NavLink>, Option<NavGate>),
    owner: (&mut ActiveRoutine<State, Val>, &ActInput<'_, Ctx>),
    ctx_io: (
        &mut Char,
        &mut ActOutbox<Evt>,
        Option<&Holds>,
        Option<&Memory>,
    ),
) where
    State: Default,
{
    let (link, gate) = lg;
    let (active, input) = owner;
    let (char_data, outbox, holds, memory) = ctx_io;
    let len = crossing.frames.len();
    for depth in 0..len {
        let Some(mut side) = crossing.frames[depth].side.take() else {
            continue;
        };
        if !side.ended && !side.frames.is_empty() {
            let parent = resolve_step_at(routines, routine_id, &crossing.frames, depth);
            if let StepKind::Alongside {
                side: side_root, ..
            } = &parent.kind
            {
                let sstep = resolve_step_from(side_root, &side.frames);
                let sframe = side.frames.last_mut().expect("side frame");
                let first_tick = !sframe.begun;
                if first_tick {
                    sframe.begun = true;
                    sframe.started_tick = input.tick;
                }
                let started_tick = sframe.started_tick;
                let timed_out = sstep
                    .time_limit
                    .is_some_and(|l| input.tick.saturating_sub(started_tick) > l);
                let tick_out = if timed_out {
                    LeafTick::Ended(Ending::TimedOut)
                } else {
                    run_crossing_leaf_step(
                        sstep,
                        sframe,
                        (first_tick, started_tick, link, gate),
                        (active, input),
                        (char_data, outbox, holds, memory),
                    )
                };
                if let LeafTick::Ended(ending) = tick_out {
                    let popped = side.frames.pop().expect("side frame");
                    let mut ectx = ending_context(active, input, holds, memory);
                    ectx.link = link;
                    ectx.gate = gate;
                    call_ending_fn(
                        sstep,
                        &popped,
                        ending,
                        input,
                        &ectx,
                        (&mut active.value, char_data, outbox),
                    );
                    side.ended = true;
                }
            }
        }
        crossing.frames[depth].side = Some(side);
    }
}

fn finish_crossing_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    routine_id: RoutineId,
    crossing: &mut ActiveCrossing<State>,
    mut ending: Ending,
    lg: (Option<NavLink>, Option<NavGate>),
    owner: (&mut ActiveRoutine<State, Val>, &ActInput<'_, Ctx>),
    ctx_io: (
        &mut Char,
        &mut ActOutbox<Evt>,
        Option<&Holds>,
        Option<&Memory>,
    ),
) -> Option<CrossingTick>
where
    State: Default,
{
    let (link, gate) = lg;
    let (active, input) = owner;
    let (char_data, outbox, holds, memory) = ctx_io;
    let mut ectx = ending_context(active, input, holds, memory);
    ectx.link = link;
    ectx.gate = gate;

    loop {
        let popped = crossing.frames.pop()?;
        let mut path: Vec<u16> = crossing.frames.iter().map(|f| f.step_slot).collect();
        path.push(popped.step_slot);
        let popped_step = resolve_step_by_slots(routines, routine_id, &path);
        close_crossing_side_if_active(
            popped_step,
            &popped,
            input,
            &ectx,
            (&mut active.value, char_data, outbox),
        );
        if popped.begun {
            call_ending_fn(
                popped_step,
                &popped,
                ending,
                input,
                &ectx,
                (&mut active.value, char_data, outbox),
            );
        }

        if crossing.frames.is_empty() {
            match ending {
                Ending::Succeeded => {
                    let routine = routines.get(routine_id).expect("declared crossing");
                    let next_slot = popped.step_slot + 1;
                    if usize::from(next_slot) < routine.steps.len() {
                        crossing.frames.push(FrameState::new(next_slot, input.tick));
                        return None;
                    }
                    return Some(CrossingTick::CarryOn);
                }
                Ending::Failed(reason) => return Some(CrossingTick::Failed(reason)),
                Ending::TimedOut => return Some(CrossingTick::Failed(FailReason::TimedOut)),
                Ending::Interrupted => return Some(CrossingTick::Failed(FailReason::NoWay)),
            }
        }

        let parent_depth = crossing.frames.len() - 1;
        let parent_step = resolve_step_at(routines, routine_id, &crossing.frames, parent_depth);
        match &parent_step.kind {
            StepKind::SubRoutine { steps, repeat } => {
                if ending == Ending::Succeeded {
                    let next_slot = popped.step_slot + 1;
                    if usize::from(next_slot) < steps.len() {
                        crossing.frames.push(FrameState::new(next_slot, input.tick));
                        return None;
                    }
                    crossing.frames[parent_depth].repeats_done += 1;
                    let repeats_done = crossing.frames[parent_depth].repeats_done;
                    let keep_repeating = match *repeat {
                        Repeat::Times(total) => repeats_done < total,
                        Repeat::UntilFails | Repeat::Forever => true,
                    };
                    if keep_repeating {
                        crossing.frames.push(FrameState::new(0, input.tick));
                        return None;
                    }
                } else if matches!(*repeat, Repeat::UntilFails) {
                    ending = Ending::Succeeded;
                }
            }
            StepKind::FirstThatCan { alternatives } => {
                if ending != Ending::Succeeded {
                    let next_alt = popped.step_slot + 1;
                    if usize::from(next_alt) < alternatives.len() {
                        crossing.frames.push(FrameState::new(next_alt, input.tick));
                        return None;
                    }
                }
            }
            StepKind::Alongside { .. } => {}
            _ => unreachable!("parent must be a container"),
        }
    }
}

fn close_crossing_side_if_active<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    frame: &FrameState<State>,
    input: &ActInput<'_, Ctx>,
    ectx: &EndingContext,
    target: (&mut Val, &mut Char, &mut ActOutbox<Evt>),
) {
    let StepKind::Alongside {
        side: side_root, ..
    } = &step.kind
    else {
        return;
    };
    let Some(side) = &frame.side else {
        return;
    };
    if side.ended {
        return;
    }
    let (value, char_data, outbox) = target;
    for depth in (0..side.frames.len()).rev() {
        let sf = &side.frames[depth];
        if !sf.begun {
            continue;
        }
        let sstep = resolve_step_from(side_root, &side.frames[..=depth]);
        call_ending_fn(
            sstep,
            sf,
            Ending::Interrupted,
            input,
            ectx,
            (value, char_data, outbox),
        );
    }
}

fn run_crossing_leaf_step<Ctx, Char, State, Val, Evt>(
    step: &Step<Ctx, Char, State, Val, Evt>,
    cframe: &mut FrameState<State>,
    info: (bool, u64, Option<NavLink>, Option<NavGate>),
    owner: (&mut ActiveRoutine<State, Val>, &ActInput<'_, Ctx>),
    ctx_io: (
        &mut Char,
        &mut ActOutbox<Evt>,
        Option<&Holds>,
        Option<&Memory>,
    ),
) -> LeafTick {
    let (first_tick, started_tick, link, gate) = info;
    let (active, input) = owner;
    let (char_data, outbox, holds, memory) = ctx_io;
    let duration_done = |dur: Option<u64>| match dur {
        Some(d) if input.tick.saturating_sub(started_tick) >= d => {
            LeafTick::Ended(Ending::Succeeded)
        }
        _ => LeafTick::Running,
    };
    match &step.kind {
        StepKind::Wait { duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                cframe.resolved.duration = Some(duration.resolve(&view));
            }
            duration_done(cframe.resolved.duration)
        }
        StepKind::WaitUntilMoment { .. } | StepKind::AsleepUntil { .. } => {
            LeafTick::Ended(Ending::Failed(FailReason::NoWay))
        }
        StepKind::ActivityFor { activity, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                let act = activity.resolve(&view);
                let dur = duration.resolve(&view);
                cframe.resolved.activity = Some(act);
                cframe.resolved.duration = Some(dur);
                cframe.wants.activity = Some(act);
            }
            duration_done(cframe.resolved.duration)
        }
        StepKind::ActivityUntil { activity, until } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                let act = activity.resolve(&view);
                cframe.resolved.activity = Some(act);
                cframe.wants.activity = Some(act);
            }
            let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
            if until(&view) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::Stance { stance, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                cframe.wants.stance = Some(stance.resolve(&view));
                cframe.resolved.duration = duration.map(|d| d.resolve(&view));
            }
            duration_done(cframe.resolved.duration)
        }
        StepKind::Look { target, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                cframe.wants.look = Some(target.resolve(&view));
                cframe.resolved.duration = duration.map(|d| d.resolve(&view));
            }
            duration_done(cframe.resolved.duration)
        }
        StepKind::Gesture { gesture, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                cframe.wants.gesture = Some(gesture.resolve(&view));
                cframe.resolved.duration = duration.map(|d| d.resolve(&view));
            }
            duration_done(cframe.resolved.duration)
        }
        StepKind::Reach { target, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                cframe.wants.reach = Some(target.resolve(&view));
                cframe.resolved.duration = duration.map(|d| d.resolve(&view));
            }
            duration_done(cframe.resolved.duration)
        }
        StepKind::Support { support, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                cframe.wants.support = Some(support.resolve(&view));
                cframe.resolved.duration = duration.map(|d| d.resolve(&view));
            }
            duration_done(cframe.resolved.duration)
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
        StepKind::SendEvent { make } => {
            let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
            if let Some(ev) = make(&view) {
                outbox.step_events.push((input.character, ev));
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        StepKind::Steer { want, pace, until } => {
            if first_tick {
                let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
                let rp = pace.map(|p| p.resolve(&view));
                cframe.resolved.pace = rp;
                cframe.wants.steering = Some(SteeringWant {
                    want: *want,
                    pace: rp,
                });
            }
            let view = crossing_view(input, active, holds, memory, started_tick, link, gate);
            if until(&view) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::Custom { run, .. } => {
            let spot = active.effective_spot();
            let spot_place = spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p));
            let about_pos = about_place(active.about, input, memory);
            let carried = effective_carried(Some(active), holds, input.character);
            let held_body = effective_held_body(Some(active), holds, input.character);
            let ticks_since = cframe
                .last_run_tick
                .map_or(0, |last| input.tick.saturating_sub(last));
            cframe.last_run_tick = Some(input.tick);
            let mut ctx = CustomStepCtx {
                character: input.character,
                tick: input.tick,
                started_tick,
                dt: input.dt,
                about: active.about,
                about_place: about_pos,
                spot,
                spot_place,
                carried,
                held_body,
                link,
                gate,
                world: input.world,
                seed: input.seed,
                character_data: char_data,
                routine_value: &mut active.value,
                wants: &mut cframe.wants,
                events: &mut outbox.step_events,
            };
            match run(&mut ctx, &mut cframe.step_state, ticks_since) {
                StepOutcome::Running => LeafTick::Running,
                StepOutcome::Succeeded => LeafTick::Ended(Ending::Succeeded),
                StepOutcome::Failed(reason) => LeafTick::Ended(Ending::Failed(reason)),
            }
        }
        _ => LeafTick::Ended(Ending::Succeeded),
    }
}

fn close_crossing_frames<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    crossing: &mut ActiveCrossing<State>,
    active: &mut ActiveRoutine<State, Val>,
    input: &ActInput<'_, Ctx>,
    target: (
        &mut Char,
        &mut ActOutbox<Evt>,
        Option<&Holds>,
        Option<&Memory>,
    ),
    ending: Ending,
) {
    let (char_data, outbox, holds, memory) = target;
    let Some(routine_id) = crossing.routine_id else {
        crossing.frames.clear();
        return;
    };
    let link = match crossing.kind {
        CrossingKind::Link(l) => Some(l),
        _ => None,
    };
    let gate = match crossing.kind {
        CrossingKind::Gate(g) => Some(g),
        _ => None,
    };
    let mut ectx = ending_context(active, input, holds, memory);
    ectx.link = link;
    ectx.gate = gate;
    while let Some(cf) = crossing.frames.pop() {
        let mut path: Vec<u16> = crossing.frames.iter().map(|f| f.step_slot).collect();
        path.push(cf.step_slot);
        let cstep = resolve_step_by_slots(routines, routine_id, &path);
        close_crossing_side_if_active(
            cstep,
            &cf,
            input,
            &ectx,
            (&mut active.value, char_data, outbox),
        );
        if !cf.begun {
            continue;
        }
        call_ending_fn(
            cstep,
            &cf,
            ending,
            input,
            &ectx,
            (&mut active.value, char_data, outbox),
        );
    }
}

/// Close an active crossing on `frame` when the parent step or routine ends/interrupts.
pub(super) fn close_crossing_if_active<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    frame: &FrameState<State>,
    ectx: &EndingContext,
    input: &ActInput<'_, Ctx>,
    value: &mut Val,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) {
    let Some(crossing) = frame.crossing() else {
        return;
    };
    let Some(routine_id) = crossing.routine_id else {
        return;
    };
    let link = match crossing.kind {
        CrossingKind::Link(l) => Some(l),
        _ => None,
    };
    let gate = match crossing.kind {
        CrossingKind::Gate(g) => Some(g),
        _ => None,
    };
    let mut cectx = *ectx;
    cectx.link = link;
    cectx.gate = gate;
    for depth in (0..crossing.frames.len()).rev() {
        let cf = &crossing.frames[depth];
        let cstep = resolve_step_at(routines, routine_id, &crossing.frames, depth);
        close_side_if_active(cstep, cf, input, &cectx, value, state);
        if !cf.begun {
            continue;
        }
        call_ending_fn(
            cstep,
            cf,
            Ending::Interrupted,
            input,
            &cectx,
            (value, state.char_data, state.outbox),
        );
    }
}

fn crossing_view<'a, Ctx, State, Val>(
    input: &'a ActInput<'a, Ctx>,
    active: &'a ActiveRoutine<State, Val>,
    holds: Option<&'a Holds>,
    memory: Option<&'a Memory>,
    started_tick: u64,
    link: Option<NavLink>,
    gate: Option<NavGate>,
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
        link,
        gate,
        value: &active.value,
        world: input.world,
        seed: input.seed,
    }
}
