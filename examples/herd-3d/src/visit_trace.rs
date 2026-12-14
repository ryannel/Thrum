//! Recorded trace for the reference visit (WP10.7), with an eight-tick rewind across a step's
//! ending and replay with corrected input.

use std::num::NonZeroUsize;

use thrum_core::sim::{ExecutionMode, GameRuntime, RuntimeHistory};
use thrum_npc::{Doing, Why};

use crate::visit::{VisitCommand, VisitObservations, VisitScene, setup_visit};

/// Ticks in the recorded visit trace: 40 seconds at 10 ticks per second.
pub const VISIT_TICKS: usize = 400;

/// Tick when the alarm sounds in the corrected timeline (while deer 0 is drinking and deer 1 & 2
/// are walking to drinking spots).
const ALARM_TICK: usize = 45;

/// Tick when the guard is ordered to search.
const SEARCH_TICK: usize = 20;

/// Speculative wrong input: an erroneous extra alarm right before a step ending, corrected 4 ticks
/// later by an 8-tick rewind across that step's ending.
const CORRECTION_TICK: usize = 192;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn command(tick: usize, corrected: bool) -> VisitCommand {
    VisitCommand {
        tick: tick as u64,
        alarm: tick == ALARM_TICK || (!corrected && tick == CORRECTION_TICK),
        order_search: tick == SEARCH_TICK,
    }
}

/// The visit's corrected timeline and witnesses.
#[derive(Debug, Default)]
pub struct VisitResult {
    /// World digest for each tick.
    pub timeline: Vec<u64>,
    /// Ticks where any spot had two holders.
    pub crowded_ticks: usize,
    /// Ticks where a drinking or head-up animal held no spot.
    pub unheld_drink_ticks: usize,
    /// Ticks where an animal not on a drink routine held a spot.
    pub leaked_spot_ticks: usize,
    /// Animals interrupted while walking to a drinking spot.
    pub interrupted_walking: Vec<u32>,
    /// Animals interrupted while drinking at a spot.
    pub interrupted_drinking: Vec<u32>,
    /// Drinks completed through the full drink -> lift head -> leave spot routine.
    pub completed_drinks: u32,
    /// Times the guard's search routine timed out before the fourth sweep.
    pub guard_timed_out: u32,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Total ticks stepped, replays included.
    pub stepped: usize,
    /// Forced-parallel jobs counted on the corrected timeline.
    pub parallel_jobs: usize,
    /// Every `Why` record of the requested character (when `record` is `Some`).
    pub whys: Vec<Why>,
    /// Per-tick `Doing` snapshot of the requested character (when `record` is `Some`).
    pub doings: Vec<Doing>,
}

/// Run the recorded visit trace (straight or with rewind, serial or forced parallel).
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_visit(straight: bool, parallel: bool, record: Option<u32>) -> VisitResult {
    let (mut runtime, mut scene, mut candidate) = setup_visit(record.is_some());
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &scene, WINDOW);
    let digest = |runtime: &GameRuntime<VisitScene>, scene: &VisitScene| {
        runtime
            .world_digest(scene.shared(), |_, _| {})
            .expect("visit schema")
    };
    let mut observations = vec![VisitObservations::default(); VISIT_TICKS];
    let mut timeline = vec![0_u64; VISIT_TICKS];
    let mut stepped = 0;
    let keep = |seen: &VisitObservations| {
        let mut seen = seen.clone();
        seen.whys
            .retain(|w| record.is_some_and(|slot| w.character.0 == slot));
        seen.doings
            .retain(|d| record.is_some_and(|slot| d.character.0 == slot));
        seen
    };
    let mut result = VisitResult::default();
    let rewind_after = CORRECTION_TICK + 4;

    for tick in 1..=VISIT_TICKS {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("visit tick");
        timeline[tick - 1] = digest(&runtime, &scene);
        stepped += 1;
        observations[tick - 1] = keep(&candidate.observations);

        if straight || tick != rewind_after {
            continue;
        }
        history
            .rewind(&mut runtime, &mut scene, WINDOW.get())
            .expect("eight-tick rewind");
        history
            .amend_future(
                &runtime,
                &scene,
                CORRECTION_TICK as u64,
                |_| Ok(command(CORRECTION_TICK, true)),
                |rec, corrected| *rec = corrected,
            )
            .expect("correct visit input");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay visit")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let d = digest(&runtime, &scene);
            changed |= timeline[i] != d;
            timeline[i] = d;
            stepped += 1;
            observations[i] = keep(&candidate.observations);
        }
        result.changed_rewinds += usize::from(changed);
    }

    result.timeline = timeline;
    result.stepped = stepped;
    for seen in &observations {
        result.crowded_ticks += seen.crowded_ticks;
        result.unheld_drink_ticks += seen.unheld_drink_ticks;
        result.leaked_spot_ticks += seen.leaked_spot_ticks;
        result
            .interrupted_walking
            .extend_from_slice(&seen.interrupted_walking);
        result
            .interrupted_drinking
            .extend_from_slice(&seen.interrupted_drinking);
        result.completed_drinks += seen.completed_drinks;
        result.guard_timed_out += seen.guard_timed_out;
        result.parallel_jobs += seen.parallel_jobs;
        result.whys.extend(seen.whys.iter().cloned());
        result.doings.extend(seen.doings.iter().cloned());
    }
    result
}
