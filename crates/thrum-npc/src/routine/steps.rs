//! Movement, spot-claim, carry, and held-body leaf step execution.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::holds::{HoldKind, HoldPhase, HoldRequest, Holds};
use crate::senses::Memory;
use crate::steering::{SteeringWant, Want};
use crate::{About, Entity, Find, SpotRef, SpotTag};

use super::cursor::ActiveRoutine;
use super::exec::{
    ActInput, ActOutbox, LeafTick, about_place, make_view, resolve_step_at,
    transfer_spot_with_routines,
};
use super::types::{
    Arg, ClaimTarget, Ending, EntityTarget, FailReason, GoTarget, RoutineSet, Step, StepKind,
    StepView,
};
use super::wants::{QueryFilter, RouteStatus, RouteWant};
use crate::steering::Pace;

pub(super) fn resolve_entity_target<Ctx, Val>(
    target: &EntityTarget<Ctx, Val>,
    view: &StepView<'_, Ctx, Val>,
) -> Option<Entity> {
    match target {
        EntityTarget::Entity(e) => Some(*e),
        EntityTarget::About => match view.about {
            About::Entity(e) => Some(e),
            _ => None,
        },
        EntityTarget::Asked(f) => f(view),
    }
}

pub(super) fn enclosing_subroutine_depth<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    active: &ActiveRoutine<State, Val>,
) -> Option<usize> {
    let len = active.frames.len();
    for depth in (0..len.saturating_sub(1)).rev() {
        let s = resolve_step_at(routines, active.routine, &active.frames, depth);
        if matches!(s.kind, StepKind::SubRoutine { .. }) {
            return Some(depth);
        }
    }
    None
}

pub(super) fn enclosing_routine_depth<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    active: &ActiveRoutine<State, Val>,
) -> u8 {
    enclosing_subroutine_depth(routines, active)
        .map_or(0, |depth| u8::try_from(depth + 1).unwrap_or(u8::MAX))
}

pub(super) fn run_move_or_claim_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    step: &Step<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool),
    ctx_in: (&ActInput<'_, Ctx>, Option<&Holds>, Option<&Memory>),
    outbox: &mut ActOutbox<Evt>,
) -> LeafTick {
    let (leaf_idx, first_tick) = leaf_info;
    let (input, holds, memory) = ctx_in;
    let started_tick = active.frames[leaf_idx].started_tick;
    let spot_place = active
        .effective_spot()
        .and_then(|s| input.spots.pose(s).map(|(p, _)| p));
    let about_pos = about_place(active.about, input, memory);

    match &step.kind {
        StepKind::GoTo {
            target,
            arrival,
            pace,
            filter,
            succeed_when_gone,
        } => run_go_or_pursue_leaf(
            active,
            (leaf_idx, first_tick, started_tick),
            &GoCtx {
                input,
                holds,
                memory,
                spot_place,
                about_pos,
            },
            &GoOrPursueParams {
                target,
                arrival: *arrival,
                horizon: None,
                pace: *pace,
                filter: *filter,
                succeed_when_gone: *succeed_when_gone,
            },
        ),
        StepKind::Pursue {
            target,
            arrival,
            horizon,
            pace,
            filter,
            succeed_when_gone,
        } => run_go_or_pursue_leaf(
            active,
            (leaf_idx, first_tick, started_tick),
            &GoCtx {
                input,
                holds,
                memory,
                spot_place,
                about_pos,
            },
            &GoOrPursueParams {
                target,
                arrival: *arrival,
                horizon: Some(*horizon),
                pace: *pace,
                filter: *filter,
                succeed_when_gone: *succeed_when_gone,
            },
        ),
        StepKind::ClaimSpot { target, .. } => {
            if first_tick {
                let (found, resolved_tag) = {
                    let view = make_view(input, active, holds, memory, started_tick);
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
        } => run_claim_and_go_leaf(
            routines,
            active,
            (leaf_idx, first_tick, started_tick),
            (input, holds, memory, outbox),
            &ClaimAndGoParams {
                target,
                arrival: *arrival,
                pace: *pace,
                filter: *filter,
                keep: *keep,
            },
        ),
        StepKind::PickUp {
            target,
            arrival,
            pace,
            filter,
        } => run_pick_up_leaf(
            routines,
            active,
            (leaf_idx, first_tick, started_tick),
            (input, holds, memory, outbox),
            &PickUpParams {
                target,
                arrival: *arrival,
                pace: *pace,
                filter: *filter,
            },
        ),
        StepKind::PutDown { at_held_spot } => {
            let thing = active
                .take_effective_carried()
                .or_else(|| holds.and_then(|h| h.rule_carried_by(input.character)));
            if let Some(thing) = thing {
                let place = if *at_held_spot {
                    spot_place.unwrap_or(input.position)
                } else {
                    input.position
                };
                outbox.hold_releases.push((input.character, thing, place));
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        StepKind::HoldBody { target, mode } => {
            if first_tick {
                let body = {
                    let view = make_view(input, active, holds, memory, started_tick);
                    resolve_entity_target(target, &view)
                };
                let Some(body) = body else {
                    return LeafTick::Ended(Ending::Failed(FailReason::Gone));
                };
                if holds.is_some_and(|h| {
                    h.holder_of(body)
                        .is_some_and(|holder| holder != input.character)
                }) {
                    return LeafTick::Ended(Ending::Failed(FailReason::Taken));
                }
                let rdepth = enclosing_routine_depth(routines, active);
                let leaf = &mut active.frames[leaf_idx];
                let ex = leaf.extra_mut();
                ex.target_entity = Some(body);
                ex.awaiting_hold = true;
                outbox.hold_requests.request(HoldRequest {
                    holder: input.character,
                    target: body,
                    kind: HoldKind::HeldBody(*mode),
                    phase: HoldPhase::Attached,
                    routine_depth: Some(rdepth),
                });
            }
            LeafTick::Running
        }
        StepKind::LetGo => {
            let body = active.take_effective_held_body().or_else(|| {
                holds
                    .and_then(|h| h.rule_held_body_by(input.character))
                    .map(|e| e.target)
            });
            if let Some(body) = body {
                outbox
                    .hold_releases
                    .push((input.character, body, input.position));
            }
            LeafTick::Ended(Ending::Succeeded)
        }
        _ => unreachable!("handled by caller"),
    }
}

struct GoOrPursueParams<'a, Ctx, Val> {
    target: &'a GoTarget<Ctx, Val>,
    arrival: Number,
    horizon: Option<Number>,
    pace: Option<Arg<Pace, Ctx, Val>>,
    filter: Option<Arg<QueryFilter, Ctx, Val>>,
    succeed_when_gone: bool,
}

struct GoCtx<'a, Ctx> {
    input: &'a ActInput<'a, Ctx>,
    holds: Option<&'a Holds>,
    memory: Option<&'a Memory>,
    spot_place: Option<Vector3>,
    about_pos: Option<Vector3>,
}

fn run_go_or_pursue_leaf<Ctx, State, Val>(
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool, u64),
    ctx_in: &GoCtx<'_, Ctx>,
    params: &GoOrPursueParams<'_, Ctx, Val>,
) -> LeafTick {
    let (leaf_idx, first_tick, started_tick) = leaf_info;
    let &GoCtx {
        input,
        holds,
        memory,
        spot_place,
        about_pos,
    } = ctx_in;
    let &GoOrPursueParams {
        target,
        arrival,
        horizon,
        pace,
        filter,
        succeed_when_gone,
    } = params;

    if first_tick {
        let (rp, rf, rpos) = {
            let view = make_view(input, active, holds, memory, started_tick);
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
        if succeed_when_gone {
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
    if (input.position - dest).length() <= arrival
        || (!first_tick && input.route_status == RouteStatus::Arrived)
    {
        if matches!(target, GoTarget::About)
            && !active.target_forgotten
            && let About::Percept { id, .. } = active.about
            && let Some(percept) = memory.and_then(|m| m.by_id(id))
            && percept.subject.is_some()
            && !percept.sensed
        {
            return LeafTick::Ended(Ending::Failed(FailReason::Lost));
        }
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
    let want = match horizon {
        Some(h) => Want::Pursue {
            quarry: crate::Mover {
                position: walk_to,
                velocity: Vector3::ZERO,
            },
            horizon: h,
        },
        None => Want::Seek(walk_to),
    };
    leaf.wants.steering = Some(SteeringWant {
        want,
        pace: leaf.resolved.pace,
    });
    LeafTick::Running
}

struct ClaimAndGoParams<'a, Ctx, Val> {
    target: &'a ClaimTarget<Ctx, Val>,
    arrival: Number,
    pace: Option<Arg<Pace, Ctx, Val>>,
    filter: Option<Arg<QueryFilter, Ctx, Val>>,
    keep: bool,
}

fn run_claim_and_go_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool, u64),
    ctx_io: (
        &ActInput<'_, Ctx>,
        Option<&Holds>,
        Option<&Memory>,
        &mut ActOutbox<Evt>,
    ),
    params: &ClaimAndGoParams<'_, Ctx, Val>,
) -> LeafTick {
    let (leaf_idx, first_tick, started_tick) = leaf_info;
    let (input, holds, memory, outbox) = ctx_io;
    let &ClaimAndGoParams {
        target,
        arrival,
        pace,
        filter,
        keep,
    } = params;

    if first_tick {
        let (rp, rf, found, resolved_tag) = {
            let view = make_view(input, active, holds, memory, started_tick);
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
    if (input.position - dest).length() <= arrival || input.route_status == RouteStatus::Arrived {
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

struct PickUpParams<'a, Ctx, Val> {
    target: &'a EntityTarget<Ctx, Val>,
    arrival: Number,
    pace: Option<Arg<Pace, Ctx, Val>>,
    filter: Option<Arg<QueryFilter, Ctx, Val>>,
}

fn run_pick_up_leaf<Ctx, Char, State, Val, Evt>(
    routines: &RoutineSet<Ctx, Char, State, Val, Evt>,
    active: &mut ActiveRoutine<State, Val>,
    leaf_info: (usize, bool, u64),
    ctx_io: (
        &ActInput<'_, Ctx>,
        Option<&Holds>,
        Option<&Memory>,
        &mut ActOutbox<Evt>,
    ),
    params: &PickUpParams<'_, Ctx, Val>,
) -> LeafTick {
    let (leaf_idx, first_tick, started_tick) = leaf_info;
    let (input, holds, memory, outbox) = ctx_io;
    let &PickUpParams {
        target,
        arrival,
        pace,
        filter,
    } = params;

    if first_tick {
        let (rp, rf, thing) = {
            let view = make_view(input, active, holds, memory, started_tick);
            let rp = pace.map(|p| p.resolve(&view));
            let rf = filter.map(|f| f.resolve(&view));
            let thing = resolve_entity_target(target, &view);
            (rp, rf, thing)
        };
        let Some(thing) = thing else {
            return LeafTick::Ended(Ending::Failed(FailReason::Gone));
        };
        if holds.is_some_and(|h| {
            h.holder_of(thing)
                .is_some_and(|holder| holder != input.character)
        }) {
            return LeafTick::Ended(Ending::Failed(FailReason::Taken));
        }
        let Some(dest) = (input.entity_place)(thing) else {
            return LeafTick::Ended(Ending::Failed(FailReason::Gone));
        };
        let rdepth = enclosing_routine_depth(routines, active);
        let leaf = &mut active.frames[leaf_idx];
        leaf.resolved.pace = rp;
        leaf.resolved.filter = rf;
        let ex = leaf.extra_mut();
        ex.target_entity = Some(thing);
        ex.awaiting_hold = true;
        leaf.wants.route = Some(RouteWant {
            target: dest,
            filter: rf,
        });
        leaf.wants.steering = Some(SteeringWant {
            want: Want::Seek(dest),
            pace: rp,
        });
        outbox.hold_requests.request(HoldRequest {
            holder: input.character,
            target: thing,
            kind: HoldKind::CarriedThing,
            phase: HoldPhase::Claimed,
            routine_depth: Some(rdepth),
        });
        return LeafTick::Running;
    }
    let Some(thing) = active.frames[leaf_idx]
        .extra
        .as_deref()
        .and_then(|e| e.target_entity)
    else {
        return LeafTick::Ended(Ending::Failed(FailReason::Gone));
    };
    if holds.is_some_and(|h| h.holder_of(thing) != Some(input.character)) {
        if let Some(ex) = active.frames[leaf_idx].extra.as_deref_mut() {
            ex.target_entity = None;
        }
        active.frames[leaf_idx].prune_extra();
        return LeafTick::Ended(Ending::Failed(FailReason::Taken));
    }
    let Some(dest) = (input.entity_place)(thing) else {
        return LeafTick::Ended(Ending::Failed(FailReason::Gone));
    };
    if input.route_status == RouteStatus::NoWay {
        return LeafTick::Ended(Ending::Failed(FailReason::NoWay));
    }
    if (input.position - dest).length() <= arrival || input.route_status == RouteStatus::Arrived {
        if let Some(ex) = active.frames[leaf_idx].extra.as_deref_mut() {
            ex.target_entity = None;
        }
        active.frames[leaf_idx].prune_extra();
        let sub_depth = enclosing_subroutine_depth(routines, active);
        if let Some(prev) = active.set_carried(sub_depth, thing)
            && prev != thing
        {
            outbox
                .hold_releases
                .push((input.character, prev, input.position));
        }
        outbox.hold_attaches.push((input.character, thing));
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

pub(super) fn find_claim_target<Ctx, Val>(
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
