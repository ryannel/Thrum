//! Crossing and gate execution inside route-following steps (`GoTo`, `ClaimAndGo`, `Pursue`).

use thrum_sim3d::Vector3;

use crate::{Entity, SteeringWant, Want};

use super::{
    cursor::{ActiveCrossing, ActiveRoutine, CrossingKind, FrameState},
    exec::{
        ActInput, ActOutbox, ActState, EndingContext, LeafTick, call_ending_fn, ending_context,
        resolve_step_at, resolve_step_by_slots,
    },
    types::{CustomStepCtx, Ending, FailReason, RoutineSet, StepKind, StepOutcome, StepView},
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
                if let Some(gr) = routines.gate_for(gate.kind) {
                    let routine_id = gr.id;
                    let active = state.cursor.active.as_mut().expect("active");
                    active.frames[leaf_idx].extra_mut().crossing = Some(Box::new(ActiveCrossing {
                        kind: CrossingKind::Gate(gate),
                        routine_id: Some(routine_id),
                        started_tick: input.tick,
                        frames: vec![FrameState::new(0, input.tick)],
                        gate_open_asked: false,
                    }));
                } else if gate.at_stop {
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
                } else {
                    return CrossingTick::CarryOn;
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
    if timed_out {
        close_crossing_frames(
            routines,
            &mut crossing,
            active,
            input,
            (state.char_data, state.outbox, state.holds),
            Ending::TimedOut,
        );
        active.frames[leaf_idx].prune_extra();
        if is_link {
            active.frames[leaf_idx].wants.steering = None;
        }
        return CrossingTick::Failed(FailReason::TimedOut);
    }

    let mut result = CrossingTick::Running;
    for _ in 0..16 {
        if crossing.frames.is_empty() {
            result = CrossingTick::CarryOn;
            break;
        }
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
            close_crossing_frames(
                routines,
                &mut crossing,
                active,
                input,
                (state.char_data, state.outbox, state.holds),
                Ending::TimedOut,
            );
            result = CrossingTick::Failed(FailReason::TimedOut);
            break;
        }
        if step.moves_body || is_link {
            frame.wants.steering = Some(SteeringWant::new(Want::MovedByGame));
        }

        let tick_out = run_crossing_leaf_step(
            step,
            &mut crossing.frames[depth],
            (first_tick, started_tick, link, gate),
            (active, input),
            (state.char_data, state.outbox, state.holds),
        );

        match tick_out {
            LeafTick::Running => {
                result = CrossingTick::Running;
                break;
            }
            LeafTick::Ended(ending) => {
                let popped = crossing.frames.pop().expect("crossing frame");
                let mut path: Vec<u16> = crossing.frames.iter().map(|f| f.step_slot).collect();
                path.push(popped.step_slot);
                let popped_step = resolve_step_by_slots(routines, routine_id, &path);
                let mut ectx = ending_context(active, input, state.holds);
                ectx.link = link;
                ectx.gate = gate;
                call_ending_fn(
                    popped_step,
                    &popped,
                    ending,
                    input,
                    &ectx,
                    (&mut active.value, state.char_data, state.outbox),
                );
                match ending {
                    Ending::Succeeded => {
                        let routine = routines.get(routine_id).expect("declared crossing");
                        let next_slot = popped.step_slot + 1;
                        if usize::from(next_slot) < routine.steps.len() {
                            crossing.frames.push(FrameState::new(next_slot, input.tick));
                            continue;
                        }
                        result = CrossingTick::CarryOn;
                        break;
                    }
                    Ending::Failed(reason) => {
                        close_crossing_frames(
                            routines,
                            &mut crossing,
                            active,
                            input,
                            (state.char_data, state.outbox, state.holds),
                            Ending::Interrupted,
                        );
                        result = CrossingTick::Failed(reason);
                        break;
                    }
                    Ending::TimedOut => {
                        close_crossing_frames(
                            routines,
                            &mut crossing,
                            active,
                            input,
                            (state.char_data, state.outbox, state.holds),
                            Ending::Interrupted,
                        );
                        result = CrossingTick::Failed(FailReason::TimedOut);
                        break;
                    }
                    Ending::Interrupted => {
                        close_crossing_frames(
                            routines,
                            &mut crossing,
                            active,
                            input,
                            (state.char_data, state.outbox, state.holds),
                            Ending::Interrupted,
                        );
                        result = CrossingTick::Failed(FailReason::NoWay);
                        break;
                    }
                }
            }
        }
    }

    match result {
        CrossingTick::Running => {
            if is_link {
                active.frames[leaf_idx].wants.steering = Some(SteeringWant::new(Want::MovedByGame));
            }
            active.frames[leaf_idx].extra_mut().crossing = Some(crossing);
        }
        CrossingTick::CarryOn | CrossingTick::Failed(_) => {
            if is_link {
                active.frames[leaf_idx].wants.steering = None;
            }
            active.frames[leaf_idx].prune_extra();
        }
    }
    result
}

/// Interrupt and call ending functions for any begun frames inside a crossing when its enclosing
/// step aborts (e.g. despawn or time-out).
pub(super) fn close_crossing_if_active<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    frame: &FrameState<State>,
    base_ectx: &EndingContext,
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
    let ectx = EndingContext {
        link,
        gate,
        ..*base_ectx
    };
    for depth in (0..crossing.frames.len()).rev() {
        let cf = &crossing.frames[depth];
        if !cf.begun {
            continue;
        }
        let cstep = resolve_step_at(routines, routine_id, &crossing.frames, depth);
        call_ending_fn(
            cstep,
            cf,
            Ending::Interrupted,
            input,
            &ectx,
            (value, state.char_data, state.outbox),
        );
    }
}

fn run_crossing_leaf_step<Ctx, Char, State, Val, Evt>(
    step: &super::types::Step<Ctx, Char, State, Val, Evt>,
    cframe: &mut FrameState<State>,
    info: (bool, u64, Option<NavLink>, Option<NavGate>),
    owner: (&mut ActiveRoutine<State, Val>, &ActInput<'_, Ctx>),
    ctx_io: (&mut Char, &mut ActOutbox<Evt>, Option<&crate::Holds>),
) -> LeafTick {
    let (first_tick, started_tick, link, gate) = info;
    let (active, input) = owner;
    let (char_data, outbox, holds) = ctx_io;
    match &step.kind {
        StepKind::Wait { duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, started_tick, link, gate);
                cframe.resolved.duration = Some(duration.resolve(&view));
            }
            if input.tick.saturating_sub(started_tick) >= cframe.resolved.duration.unwrap_or(0) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::ActivityFor { activity, duration } => {
            if first_tick {
                let view = crossing_view(input, active, holds, started_tick, link, gate);
                let act = activity.resolve(&view);
                let dur = duration.resolve(&view);
                cframe.resolved.activity = Some(act);
                cframe.resolved.duration = Some(dur);
                cframe.wants.activity = Some(act);
            }
            if input.tick.saturating_sub(started_tick) >= cframe.resolved.duration.unwrap_or(0) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::ActivityUntil { activity, until } => {
            if first_tick {
                let view = crossing_view(input, active, holds, started_tick, link, gate);
                let act = activity.resolve(&view);
                cframe.resolved.activity = Some(act);
                cframe.wants.activity = Some(act);
            }
            let view = crossing_view(input, active, holds, started_tick, link, gate);
            if until(&view) {
                LeafTick::Ended(Ending::Succeeded)
            } else {
                LeafTick::Running
            }
        }
        StepKind::SendEvent { make } => {
            let view = crossing_view(input, active, holds, started_tick, link, gate);
            if let Some(ev) = make(&view) {
                outbox.step_events.push((input.character, ev));
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        StepKind::Custom { run, .. } => {
            let spot = active.effective_spot();
            let spot_place = spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p));
            let about_pos = about_place_for(active.about, input);
            let carried = holds.and_then(|h| h.carried_by(input.character));
            let held_body = holds
                .and_then(|h| h.held_body_by(input.character))
                .map(|e| e.target);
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
    target: (&mut Char, &mut ActOutbox<Evt>, Option<&crate::Holds>),
    ending: Ending,
) {
    let (char_data, outbox, holds) = target;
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
    let mut ectx = ending_context(active, input, holds);
    ectx.link = link;
    ectx.gate = gate;
    while let Some(cf) = crossing.frames.pop() {
        if !cf.begun {
            continue;
        }
        let mut path: Vec<u16> = crossing.frames.iter().map(|f| f.step_slot).collect();
        path.push(cf.step_slot);
        let cstep = resolve_step_by_slots(routines, routine_id, &path);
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

fn crossing_view<'a, Ctx, State, Val>(
    input: &'a ActInput<'a, Ctx>,
    active: &'a ActiveRoutine<State, Val>,
    holds: Option<&'a crate::Holds>,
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
        about_place: about_place_for(active.about, input),
        spot,
        spot_place,
        carried: holds.and_then(|h| h.carried_by(input.character)),
        held_body: holds
            .and_then(|h| h.held_body_by(input.character))
            .map(|e| e.target),
        link,
        gate,
        value: &active.value,
        world: input.world,
        seed: input.seed,
    }
}

fn about_place_for<Ctx>(about: crate::About, input: &ActInput<'_, Ctx>) -> Option<Vector3> {
    match about {
        crate::About::Nothing => None,
        crate::About::Entity(e) => (input.entity_place)(e),
        crate::About::Spot(s) => input.spots.pose(s).map(|(p, _)| p),
        crate::About::Point { place, .. } => Some(place),
    }
}
