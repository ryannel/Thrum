//! Recursive side-stack execution for [`StepKind::Alongside`].

use crate::{Entity, SpotRef, SteeringWant, Want};

use super::{
    cursor::{FrameState, SideStack},
    exec::{
        ActInput, ActOutbox, ActState, EndingContext, LeafTick, call_ending_fn,
        collect_active_tracked_spots, collect_side_tracked_spots, ending_context,
        find_claim_target, is_spot_tracked_in_side, release_pending_spot, resolve_step_at,
        resolve_step_from,
    },
    record::{Doing, EndedRecord},
    types::{
        CustomStepCtx, Ending, FailReason, GoTarget, Repeat, RoutineSet, Step, StepKind,
        StepOutcome, StepView,
    },
    wants::{RouteStatus, RouteWant},
};

struct SideRun<'a, Ctx, Char, Val, Evt> {
    input: &'a ActInput<'a, Ctx>,
    ectx: &'a EndingContext,
    enclosing_spot: &'a mut Option<SpotRef>,
    outer_spot: Option<SpotRef>,
    tracked_spots: &'a [SpotRef],
    last_think_tick: u64,
    value: &'a mut Val,
    char_data: &'a mut Char,
    outbox: &'a mut ActOutbox<Evt>,
    doing: Option<&'a mut Doing>,
}

fn side_effective_spot<State>(
    frames: &[FrameState<State>],
    outer: Option<SpotRef>,
) -> Option<SpotRef> {
    for frame in frames.iter().rev() {
        if frame.held_spot.is_some() {
            return frame.held_spot;
        }
    }
    outer
}

fn side_ending_context<Ctx, State>(
    frames: &[FrameState<State>],
    enclosing_spot: Option<SpotRef>,
    outer_spot: Option<SpotRef>,
    ectx: &EndingContext,
    input: &ActInput<'_, Ctx>,
) -> EndingContext {
    let spot = side_effective_spot(frames, enclosing_spot.or(outer_spot));
    EndingContext {
        about: ectx.about,
        about_pos: ectx.about_pos,
        spot,
        spot_place: spot.and_then(|s| input.spots.pose(s).map(|(p, _)| p)),
        carried: ectx.carried,
        held_body: ectx.held_body,
        link: ectx.link,
        gate: ectx.gate,
    }
}

fn transfer_side_spot<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    frames: &mut [FrameState<State>],
    enclosing_spot: &mut Option<SpotRef>,
    character: Entity,
    spot: SpotRef,
    outbox: &mut ActOutbox<Evt>,
) {
    let len = frames.len();
    for depth in (0..len.saturating_sub(1)).rev() {
        let step = resolve_step_from(side_root, &frames[..=depth]);
        if matches!(step.kind, StepKind::SubRoutine { .. }) {
            if let Some(old) = frames[depth].held_spot.replace(spot)
                && old != spot
            {
                outbox.releases.push((character, old));
            }
            return;
        }
    }
    if let Some(old) = enclosing_spot.replace(spot)
        && old != spot
    {
        outbox.releases.push((character, old));
    }
}

pub(super) fn run_side_steps<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) where
    State: Default,
{
    let last_think_tick = state.cursor.last_think_tick;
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
        let enclosing_sub = (0..depth).rev().find(|&d| {
            let s = resolve_step_at(routines, active.routine, &active.frames, d);
            matches!(s.kind, StepKind::SubRoutine { .. })
        });
        let outer_spot = match enclosing_sub {
            Some(d) => side_effective_spot(&active.frames[..d], active.held_spot),
            None => None,
        };
        let ectx = ending_context(active, input, state.holds, state.memory.as_deref());
        let mut side_stack = active.frames[depth].side.take().expect("side");
        let mut tracked_spots = Vec::new();
        collect_active_tracked_spots(active, &mut tracked_spots);
        let enclosing_spot = match enclosing_sub {
            Some(d) => &mut active.frames[d].held_spot,
            None => &mut active.held_spot,
        };
        let mut ctx = SideRun {
            input,
            ectx: &ectx,
            enclosing_spot,
            outer_spot,
            tracked_spots: &tracked_spots,
            last_think_tick,
            value: &mut active.value,
            char_data: state.char_data,
            outbox: state.outbox,
            doing: state.doing.as_deref_mut(),
        };
        step_side_stack(side_root, &mut side_stack, &mut ctx);
        active.frames[depth].side = Some(side_stack);
    }
}

fn step_side_stack<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) where
    State: Default,
{
    let lost_depth = side.frames.iter().enumerate().find_map(|(depth, frame)| {
        let spot = frame.held_spot?;
        let lost = ctx.input.spots.holder(spot) != Some(ctx.input.character)
            || !ctx.input.spots.is_open(spot);
        lost.then_some(depth)
    });
    if let Some(depth) = lost_depth {
        interrupt_side_below(side_root, side, depth, ctx);
        if let Some(frame) = side.frames.get_mut(depth) {
            frame.held_spot = None;
        }
        finish_side_leaf(side_root, side, Ending::Failed(FailReason::SpotLost), ctx);
        return;
    }

    for _ in 0..32 {
        if side.ended || side.frames.is_empty() {
            break;
        }
        if !descend_side_to_leaf(side_root, side, ctx) {
            break;
        }
        run_nested_sides(side_root, side, ctx);
        match run_side_leaf(side_root, side, ctx) {
            LeafTick::Running => break,
            LeafTick::Ended(ending) => finish_side_leaf(side_root, side, ending, ctx),
        }
    }
}

fn descend_side_to_leaf<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) -> bool
where
    State: Default,
{
    loop {
        if side.ended || side.frames.is_empty() {
            return false;
        }
        let mut timed_out_depth = None;
        for depth in 0..side.frames.len() {
            let step = resolve_step_from(side_root, &side.frames[..=depth]);
            let frame = &side.frames[depth];
            if frame.begun
                && let Some(limit) = step.time_limit
                && ctx.input.tick.saturating_sub(frame.started_tick) > limit
            {
                timed_out_depth = Some(depth);
                break;
            }
        }
        if let Some(depth) = timed_out_depth {
            interrupt_side_below(side_root, side, depth, ctx);
            finish_side_leaf(side_root, side, Ending::TimedOut, ctx);
            if side.ended || side.frames.is_empty() {
                return false;
            }
            continue;
        }

        let step = resolve_step_from(side_root, &side.frames);
        let last = side.frames.last_mut().expect("non-empty side stack");
        match &step.kind {
            StepKind::SubRoutine { steps, repeat } => {
                if !last.begun {
                    last.begun = true;
                    last.started_tick = ctx.input.tick;
                }
                if let Some(fail_tick) = last.waiting_think_after_fail {
                    if ctx.last_think_tick <= fail_tick {
                        return false;
                    }
                    last.waiting_think_after_fail = None;
                }
                if steps.is_empty() || *repeat == Repeat::Times(0) {
                    finish_side_leaf(side_root, side, Ending::Succeeded, ctx);
                    continue;
                }
                side.frames.push(FrameState::new(0, ctx.input.tick));
            }
            StepKind::FirstThatCan { alternatives } => {
                if !last.begun {
                    last.begun = true;
                    last.started_tick = ctx.input.tick;
                }
                if alternatives.is_empty() {
                    finish_side_leaf(side_root, side, Ending::Failed(FailReason::NoWay), ctx);
                    continue;
                }
                side.frames.push(FrameState::new(0, ctx.input.tick));
            }
            StepKind::Alongside { .. } => {
                if !last.begun {
                    last.begun = true;
                    last.started_tick = ctx.input.tick;
                }
                if last.side.is_none() {
                    last.side = Some(Box::new(SideStack {
                        frames: vec![FrameState::new(0, ctx.input.tick)],
                        ended: false,
                    }));
                }
                side.frames.push(FrameState::new(0, ctx.input.tick));
            }
            _ => return true,
        }
    }
}

fn run_nested_sides<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) where
    State: Default,
{
    let len = side.frames.len();
    for depth in 0..len {
        let has_nested = side.frames[depth]
            .side
            .as_ref()
            .is_some_and(|s| !s.ended && !s.frames.is_empty());
        if !has_nested {
            continue;
        }
        let step = resolve_step_from(side_root, &side.frames[..=depth]);
        let StepKind::Alongside {
            side: nested_root, ..
        } = &step.kind
        else {
            continue;
        };
        let nested_sub = (0..depth).rev().find(|&d| {
            let s = resolve_step_from(side_root, &side.frames[..=d]);
            matches!(s.kind, StepKind::SubRoutine { .. })
        });
        let outer_spot = match nested_sub {
            Some(d) => {
                side_effective_spot(&side.frames[..d], (*ctx.enclosing_spot).or(ctx.outer_spot))
            }
            None => ctx.outer_spot,
        };
        let nested_ectx = side_ending_context(
            &side.frames[..=depth],
            *ctx.enclosing_spot,
            ctx.outer_spot,
            ctx.ectx,
            ctx.input,
        );
        let mut nested = side.frames[depth].side.take().expect("nested side");
        let mut nested_tracked = ctx.tracked_spots.to_vec();
        if let Some(s) = *ctx.enclosing_spot {
            nested_tracked.push(s);
        }
        collect_side_tracked_spots(side, &mut nested_tracked);
        let nested_enclosing = match nested_sub {
            Some(d) => &mut side.frames[d].held_spot,
            None => ctx.enclosing_spot,
        };
        let mut nested_ctx = SideRun {
            input: ctx.input,
            ectx: &nested_ectx,
            enclosing_spot: nested_enclosing,
            outer_spot,
            tracked_spots: &nested_tracked,
            last_think_tick: ctx.last_think_tick,
            value: ctx.value,
            char_data: ctx.char_data,
            outbox: ctx.outbox,
            doing: ctx.doing.as_deref_mut(),
        };
        step_side_stack(nested_root, &mut nested, &mut nested_ctx);
        side.frames[depth].side = Some(nested);
    }
}

fn run_side_leaf<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) -> LeafTick {
    let step = resolve_step_from(side_root, &side.frames);
    let leaf_ectx = side_ending_context(
        &side.frames,
        *ctx.enclosing_spot,
        ctx.outer_spot,
        ctx.ectx,
        ctx.input,
    );
    let leaf = side.frames.last_mut().expect("side leaf");
    let first_tick = !leaf.begun;
    if first_tick {
        leaf.begun = true;
        leaf.started_tick = ctx.input.tick;
    }
    let started_tick = leaf.started_tick;
    if let Some(limit) = step.time_limit
        && ctx.input.tick.saturating_sub(started_tick) > limit
    {
        return LeafTick::Ended(Ending::TimedOut);
    }
    if step.moves_body {
        leaf.wants.steering = Some(SteeringWant::new(Want::MovedByGame));
    }
    match &step.kind {
        StepKind::GoTo { .. } | StepKind::ClaimSpot { .. } | StepKind::ClaimAndGo { .. } => {
            run_side_move_or_claim_leaf(side_root, side, first_tick, started_tick, &leaf_ectx, ctx)
        }
        StepKind::LeaveSpot => {
            let enclosing_sub = (0..side.frames.len().saturating_sub(1)).rev().find(|&d| {
                let s = resolve_step_from(side_root, &side.frames[..=d]);
                matches!(s.kind, StepKind::SubRoutine { .. })
            });
            let released = match enclosing_sub {
                Some(d) => side.frames[d].held_spot.take(),
                None => ctx.enclosing_spot.take(),
            };
            if let Some(spot) = released {
                ctx.outbox.releases.push((ctx.input.character, spot));
            } else {
                for spot in ctx.input.spots.held_by(ctx.input.character) {
                    if *ctx.enclosing_spot != Some(spot)
                        && !ctx.tracked_spots.contains(&spot)
                        && !is_spot_tracked_in_side(side, spot)
                    {
                        ctx.outbox.releases.push((ctx.input.character, spot));
                    }
                }
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        _ => match run_simple_side_leaf(
            step,
            leaf,
            first_tick,
            ctx.input,
            &leaf_ectx,
            (ctx.value, ctx.char_data, ctx.outbox),
        ) {
            Some(ending) => LeafTick::Ended(ending),
            None => LeafTick::Running,
        },
    }
}

fn run_side_move_or_claim_leaf<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    first_tick: bool,
    started_tick: u64,
    ectx: &EndingContext,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) -> LeafTick {
    let step = resolve_step_from(side_root, &side.frames);
    let leaf_idx = side.frames.len() - 1;
    let view = StepView {
        character: ctx.input.character,
        tick: ctx.input.tick,
        started_tick,
        elapsed_ticks: ctx.input.tick.saturating_sub(started_tick),
        dt: ctx.input.dt,
        about: ectx.about,
        about_place: ectx.about_pos,
        spot: ectx.spot,
        spot_place: ectx.spot_place,
        carried: ectx.carried,
        held_body: ectx.held_body,
        link: ectx.link,
        gate: ectx.gate,
        value: ctx.value,
        world: ctx.input.world,
        seed: ctx.input.seed,
    };
    match &step.kind {
        StepKind::GoTo {
            target,
            arrival,
            pace,
            filter,
            succeed_when_gone,
        } => {
            if first_tick {
                let rp = pace.map(|p| p.resolve(&view));
                let rf = filter.map(|f| f.resolve(&view));
                let asked = match target {
                    GoTarget::Asked(f) => Some(f(&view)),
                    _ => None,
                };
                let leaf = &mut side.frames[leaf_idx];
                leaf.resolved.pace = rp;
                leaf.resolved.filter = rf;
                leaf.resolved.place = asked;
            }
            let dest = match target {
                GoTarget::Point(p) => Some(*p),
                GoTarget::Asked(_) => side.frames[leaf_idx].resolved.place,
                GoTarget::About => ectx.about_pos,
                GoTarget::Entity(e) => (ctx.input.entity_place)(*e),
                GoTarget::Spot(s) => ctx.input.spots.pose(*s).map(|(p, _)| p),
                GoTarget::HeldSpot => ectx.spot_place,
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
            if !first_tick && ctx.input.route_status == RouteStatus::NoWay {
                return LeafTick::Ended(Ending::Failed(FailReason::NoWay));
            }
            if (ctx.input.position - dest).length() <= *arrival
                || (!first_tick && ctx.input.route_status == RouteStatus::Arrived)
            {
                return LeafTick::Ended(Ending::Succeeded);
            }
            let walk_to = match ctx.input.route_status {
                RouteStatus::Following { corner } if !first_tick => corner,
                _ => dest,
            };
            let leaf = &mut side.frames[leaf_idx];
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
                let (found, resolved_tag) = find_claim_target(target, &view, ctx.input);
                side.frames[leaf_idx].resolved.tag = resolved_tag;
                let Some(spot) = found else {
                    return LeafTick::Ended(Ending::Failed(FailReason::NoSpot));
                };
                let leaf = &mut side.frames[leaf_idx];
                leaf.pending_spot = Some(spot);
                leaf.resolved.awaiting_claim = true;
                ctx.outbox.claims.request(ctx.input.character, spot);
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
                let rp = pace.map(|p| p.resolve(&view));
                let rf = filter.map(|f| f.resolve(&view));
                let (found, resolved_tag) = find_claim_target(target, &view, ctx.input);
                side.frames[leaf_idx].resolved.tag = resolved_tag;
                let Some(spot) = found else {
                    return LeafTick::Ended(Ending::Failed(FailReason::NoSpot));
                };
                let Some((dest, _)) = ctx.input.spots.pose(spot) else {
                    return LeafTick::Ended(Ending::Failed(FailReason::NoSpot));
                };
                let leaf = &mut side.frames[leaf_idx];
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
                ctx.outbox.claims.request(ctx.input.character, spot);
                return LeafTick::Running;
            }
            let Some(spot) = side.frames[leaf_idx].pending_spot else {
                return LeafTick::Ended(Ending::Failed(FailReason::SpotLost));
            };
            if ctx.input.spots.holder(spot) != Some(ctx.input.character)
                || !ctx.input.spots.is_open(spot)
            {
                side.frames[leaf_idx].pending_spot = None;
                return LeafTick::Ended(Ending::Failed(FailReason::SpotLost));
            }
            if ctx.input.route_status == RouteStatus::NoWay {
                return LeafTick::Ended(Ending::Failed(FailReason::NoWay));
            }
            let Some((dest, _)) = ctx.input.spots.pose(spot) else {
                side.frames[leaf_idx].pending_spot = None;
                return LeafTick::Ended(Ending::Failed(FailReason::SpotLost));
            };
            if (ctx.input.position - dest).length() <= *arrival
                || ctx.input.route_status == RouteStatus::Arrived
            {
                side.frames[leaf_idx].pending_spot = None;
                if !keep {
                    transfer_side_spot(
                        side_root,
                        &mut side.frames,
                        ctx.enclosing_spot,
                        ctx.input.character,
                        spot,
                        ctx.outbox,
                    );
                }
                return LeafTick::Ended(Ending::Succeeded);
            }
            let walk_to = match ctx.input.route_status {
                RouteStatus::Following { corner } => corner,
                _ => dest,
            };
            let leaf = &mut side.frames[leaf_idx];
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
        _ => unreachable!("handled by run_side_leaf"),
    }
}

fn interrupt_side_below<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    keep_depth: usize,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) {
    while side.frames.len() > keep_depth + 1 {
        let leaf_ectx = side_ending_context(
            &side.frames,
            *ctx.enclosing_spot,
            ctx.outer_spot,
            ctx.ectx,
            ctx.input,
        );
        let step = resolve_step_from(side_root, &side.frames);
        let frame = side.frames.pop().expect("frame");
        if let StepKind::Alongside {
            side: nested_root, ..
        } = &step.kind
            && let Some(nested) = &frame.side
            && !nested.ended
        {
            close_side_stack(nested_root, nested, &leaf_ectx, ctx);
        }
        if frame.begun {
            call_ending_fn(
                step,
                &frame,
                Ending::Interrupted,
                ctx.input,
                &leaf_ectx,
                (ctx.value, ctx.char_data, ctx.outbox),
            );
            if let Some(d) = ctx.doing.as_deref_mut() {
                d.push_step(EndedRecord {
                    name: step.name,
                    at_step: None,
                    ending: Ending::Interrupted,
                    tick: ctx.input.tick,
                });
            }
        }
        release_pending_spot(&frame, ctx.input.character, ctx.outbox);
        if let Some(s) = frame.held_spot {
            ctx.outbox.releases.push((ctx.input.character, s));
        }
    }
}

fn finish_side_leaf<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    mut ending: Ending,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) where
    State: Default,
{
    let mut failing_step_name: Option<&'static str> = None;
    loop {
        if side.frames.is_empty() {
            side.ended = true;
            return;
        }
        let leaf_ectx = side_ending_context(
            &side.frames,
            *ctx.enclosing_spot,
            ctx.outer_spot,
            ctx.ectx,
            ctx.input,
        );
        let step = resolve_step_from(side_root, &side.frames);
        if failing_step_name.is_none() {
            failing_step_name = Some(step.name);
        }
        let frame = side.frames.pop().expect("frame");
        if let StepKind::Alongside {
            side: nested_root, ..
        } = &step.kind
            && let Some(nested) = &frame.side
            && !nested.ended
        {
            close_side_stack(nested_root, nested, &leaf_ectx, ctx);
        }
        if frame.begun {
            call_ending_fn(
                step,
                &frame,
                ending,
                ctx.input,
                &leaf_ectx,
                (ctx.value, ctx.char_data, ctx.outbox),
            );
            if let Some(d) = ctx.doing.as_deref_mut() {
                d.push_step(EndedRecord {
                    name: step.name,
                    at_step: None,
                    ending,
                    tick: ctx.input.tick,
                });
            }
        }
        if ending != Ending::Succeeded {
            release_pending_spot(&frame, ctx.input.character, ctx.outbox);
        }
        if let Some(s) = frame.held_spot {
            ctx.outbox.releases.push((ctx.input.character, s));
        }

        if side.frames.is_empty() {
            side.ended = true;
            return;
        }
        let parent_step = resolve_step_from(side_root, &side.frames);
        let next_slot = frame.step_slot + 1;
        match &parent_step.kind {
            StepKind::SubRoutine { steps, repeat } => {
                if ending == Ending::Succeeded {
                    if usize::from(next_slot) < steps.len() {
                        side.frames.push(FrameState::new(next_slot, ctx.input.tick));
                        return;
                    }
                    let parent = side.frames.last_mut().expect("parent");
                    if let Some(s) = parent.held_spot.take() {
                        ctx.outbox.releases.push((ctx.input.character, s));
                    }
                    parent.repeats_done += 1;
                    let more = match *repeat {
                        Repeat::Times(n) => parent.repeats_done < n,
                        Repeat::UntilFails | Repeat::Forever => true,
                    };
                    if more {
                        side.frames.push(FrameState::new(0, ctx.input.tick));
                        return;
                    }
                    ending = Ending::Succeeded;
                } else {
                    let parent = side.frames.last_mut().expect("parent");
                    if let Some(s) = parent.held_spot.take() {
                        ctx.outbox.releases.push((ctx.input.character, s));
                    }
                    match *repeat {
                        Repeat::Times(_) => {}
                        Repeat::UntilFails => {
                            if matches!(ending, Ending::Failed(_) | Ending::TimedOut) {
                                ending = Ending::Succeeded;
                            }
                        }
                        Repeat::Forever => {
                            if let Some(d) = ctx.doing.as_deref_mut() {
                                d.push_routine(EndedRecord {
                                    name: parent_step.name,
                                    at_step: failing_step_name,
                                    ending,
                                    tick: ctx.input.tick,
                                });
                            }
                            parent.waiting_think_after_fail = Some(ctx.input.tick);
                            return;
                        }
                    }
                }
            }
            StepKind::FirstThatCan { alternatives } => {
                if matches!(ending, Ending::Failed(_) | Ending::TimedOut)
                    && usize::from(next_slot) < alternatives.len()
                {
                    side.frames.push(FrameState::new(next_slot, ctx.input.tick));
                    return;
                }
            }
            StepKind::Alongside { .. } => {}
            _ => unreachable!("non-container parent in side stack"),
        }
    }
}

pub(super) fn finish_side_claims<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    input: &ActInput<'_, Ctx>,
    state: &mut ActState<'_, Char, State, Val, Evt>,
) -> bool
where
    State: Default,
{
    let last_think_tick = state.cursor.last_think_tick;
    let Some(active) = state.cursor.active.as_mut() else {
        return false;
    };
    let mut any_changed = false;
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
        let enclosing_sub = (0..depth).rev().find(|&d| {
            let s = resolve_step_at(routines, active.routine, &active.frames, d);
            matches!(s.kind, StepKind::SubRoutine { .. })
        });
        let outer_spot = match enclosing_sub {
            Some(d) => side_effective_spot(&active.frames[..d], active.held_spot),
            None => None,
        };
        let ectx = ending_context(active, input, state.holds, state.memory.as_deref());
        let mut side_stack = active.frames[depth].side.take().expect("side");
        let mut tracked_spots = Vec::new();
        collect_active_tracked_spots(active, &mut tracked_spots);
        let enclosing_spot = match enclosing_sub {
            Some(d) => &mut active.frames[d].held_spot,
            None => &mut active.held_spot,
        };
        let mut ctx = SideRun {
            input,
            ectx: &ectx,
            enclosing_spot,
            outer_spot,
            tracked_spots: &tracked_spots,
            last_think_tick,
            value: &mut active.value,
            char_data: state.char_data,
            outbox: state.outbox,
            doing: state.doing.as_deref_mut(),
        };
        if finish_side_stack_claims(side_root, &mut side_stack, &mut ctx) {
            any_changed = true;
        }
        active.frames[depth].side = Some(side_stack);
    }
    any_changed
}

fn finish_side_stack_claims<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &mut SideStack<State>,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) -> bool
where
    State: Default,
{
    let mut changed = false;
    let len = side.frames.len();
    for depth in 0..len {
        let has_nested = side.frames[depth]
            .side
            .as_ref()
            .is_some_and(|s| !s.ended && !s.frames.is_empty());
        if !has_nested {
            continue;
        }
        let step = resolve_step_from(side_root, &side.frames[..=depth]);
        let StepKind::Alongside {
            side: nested_root, ..
        } = &step.kind
        else {
            continue;
        };
        let nested_sub = (0..depth).rev().find(|&d| {
            let s = resolve_step_from(side_root, &side.frames[..=d]);
            matches!(s.kind, StepKind::SubRoutine { .. })
        });
        let outer_spot = match nested_sub {
            Some(d) => {
                side_effective_spot(&side.frames[..d], (*ctx.enclosing_spot).or(ctx.outer_spot))
            }
            None => ctx.outer_spot,
        };
        let nested_ectx = side_ending_context(
            &side.frames[..=depth],
            *ctx.enclosing_spot,
            ctx.outer_spot,
            ctx.ectx,
            ctx.input,
        );
        let mut nested = side.frames[depth].side.take().expect("nested");
        let mut nested_tracked = ctx.tracked_spots.to_vec();
        if let Some(s) = *ctx.enclosing_spot {
            nested_tracked.push(s);
        }
        collect_side_tracked_spots(side, &mut nested_tracked);
        let nested_enclosing = match nested_sub {
            Some(d) => &mut side.frames[d].held_spot,
            None => ctx.enclosing_spot,
        };
        let mut nested_ctx = SideRun {
            input: ctx.input,
            ectx: &nested_ectx,
            enclosing_spot: nested_enclosing,
            outer_spot,
            tracked_spots: &nested_tracked,
            last_think_tick: ctx.last_think_tick,
            value: ctx.value,
            char_data: ctx.char_data,
            outbox: ctx.outbox,
            doing: ctx.doing.as_deref_mut(),
        };
        if finish_side_stack_claims(nested_root, &mut nested, &mut nested_ctx) {
            changed = true;
        }
        side.frames[depth].side = Some(nested);
    }

    let awaiting = side
        .frames
        .last()
        .is_some_and(|f| f.resolved.awaiting_claim);
    if !awaiting {
        return changed;
    }
    let Some(leaf) = side.frames.last_mut() else {
        return changed;
    };
    leaf.resolved.awaiting_claim = false;
    let Some(spot) = leaf.pending_spot else {
        return changed;
    };
    let granted =
        ctx.input.spots.holder(spot) == Some(ctx.input.character) && ctx.input.spots.is_open(spot);
    if !granted {
        leaf.pending_spot = None;
        finish_side_leaf(side_root, side, Ending::Failed(FailReason::NoSpot), ctx);
        if !side.ended && !side.frames.is_empty() {
            step_side_stack(side_root, side, ctx);
        }
        return true;
    }

    let step = resolve_step_from(side_root, &side.frames);
    let complete_now = match &step.kind {
        StepKind::ClaimSpot { keep, .. } => Some(*keep),
        StepKind::ClaimAndGo { arrival, keep, .. } => {
            let arrived = ctx
                .input
                .spots
                .pose(spot)
                .is_some_and(|(place, _)| (ctx.input.position - place).length() <= *arrival);
            arrived.then_some(*keep)
        }
        _ => None,
    };
    if let Some(keep) = complete_now {
        if let Some(leaf) = side.frames.last_mut() {
            leaf.pending_spot = None;
        }
        if !keep {
            transfer_side_spot(
                side_root,
                &mut side.frames,
                ctx.enclosing_spot,
                ctx.input.character,
                spot,
                ctx.outbox,
            );
        }
        finish_side_leaf(side_root, side, Ending::Succeeded, ctx);
        if !side.ended && !side.frames.is_empty() {
            step_side_stack(side_root, side, ctx);
        }
        changed = true;
    }
    changed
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
        carried: ectx.carried,
        held_body: ectx.held_body,
        link: ectx.link,
        gate: ectx.gate,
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
        StepKind::WaitUntilMoment { .. } | StepKind::AsleepUntil { .. } => {
            Some(Ending::Failed(FailReason::NoWay))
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
                carried: ectx.carried,
                held_body: ectx.held_body,
                link: ectx.link,
                gate: ectx.gate,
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

fn close_side_stack<Ctx, Char, State, Val, Evt>(
    side_root: &Step<Ctx, Char, State, Val, Evt>,
    side: &SideStack<State>,
    outer_ectx: &EndingContext,
    ctx: &mut SideRun<'_, Ctx, Char, Val, Evt>,
) {
    for depth in (0..side.frames.len()).rev() {
        let s_step = resolve_step_from(side_root, &side.frames[..=depth]);
        let sf = &side.frames[depth];
        let leaf_ectx = side_ending_context(
            &side.frames[..=depth],
            *ctx.enclosing_spot,
            ctx.outer_spot,
            outer_ectx,
            ctx.input,
        );
        if let StepKind::Alongside {
            side: nested_root, ..
        } = &s_step.kind
            && let Some(nested) = &sf.side
            && !nested.ended
        {
            close_side_stack(nested_root, nested, &leaf_ectx, ctx);
        }
        if sf.begun {
            call_ending_fn(
                s_step,
                sf,
                Ending::Interrupted,
                ctx.input,
                &leaf_ectx,
                (ctx.value, ctx.char_data, ctx.outbox),
            );
            if let Some(d) = ctx.doing.as_deref_mut() {
                d.push_step(EndedRecord {
                    name: s_step.name,
                    at_step: None,
                    ending: Ending::Interrupted,
                    tick: ctx.input.tick,
                });
            }
        }
        release_pending_spot(sf, ctx.input.character, ctx.outbox);
        if let Some(s) = sf.held_spot {
            ctx.outbox.releases.push((ctx.input.character, s));
        }
    }
}

pub(super) fn close_side_if_active<Ctx, Char, State, Val, Evt>(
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
    {
        let mut closing_spot = ectx.spot;
        let mut ctx = SideRun {
            input,
            ectx,
            enclosing_spot: &mut closing_spot,
            outer_spot: None,
            tracked_spots: &[],
            last_think_tick: 0,
            value,
            char_data: state.char_data,
            outbox: state.outbox,
            doing: state.doing.as_deref_mut(),
        };
        close_side_stack(side_root, side, ectx, &mut ctx);
    }
}
