//! Tier-aware routine execution, day-clock wait steps, and `AsleepUntil` sleep requests.

use thrum_core::profile::Number;
use thrum_sim3d::Vector3;

use crate::{
    Choice, DayClock, Entity, ForceDormant, Holds, Memory, Mind, Scoring, ThinkView, Tier,
    TierConfig, TierCounts, Why,
};

use super::{
    cursor::{ActiveRoutine, Cursor},
    exec::{
        ActInput, ActOutbox, ActState, LeafTick, act_character, make_view,
        think_with_routine_and_memory,
    },
    types::{Arg, Ending, RoutineSet, SleepUntil},
};

/// Sleep request emitted by `StepKind::AsleepUntil` so the host marks the character Dormant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SleepRequest {
    /// Character requesting dormancy.
    pub character: Entity,
    /// Until-tick or until-moment dormant limit.
    pub until: ForceDormant,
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

pub(super) fn run_wait_until_moment<Ctx, State, Val>(
    moment: &Arg<Number, Ctx, Val>,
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

pub(super) fn run_asleep_until<Ctx, State, Val, Evt>(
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
