//! Recorded trace for the reference range scene (NPC WP6).

use std::num::NonZeroUsize;

use thrum_core::{
    profile::Number as N,
    sim::{ExecutionMode, GameRuntime, RuntimeHistory},
};
use thrum_sim3d::Vector3 as V;

use crate::{
    level::{n, v},
    range::{Command, Observations, RANGE_CHARACTERS, Scene, setup},
};

/// Ticks in the recorded range trace (16 seconds at 10 ticks/sec).
pub const RANGE_TICKS: usize = 160;
/// Tick where the uncorrected trace jumps POI 0 next to a far-corner character, changing its tier.
const CORRECTION: usize = 100;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn lerp(a: N, b: N, step: usize, total: usize) -> N {
    let t = n(i32::try_from(step).expect("step")) / n(i32::try_from(total).expect("total"));
    a + (b - a) * t
}

fn command(tick: usize, corrected: bool) -> Command {
    // POI 0 sweeps west -> east along z = -40; POI 1 sweeps east -> west along z = +40.
    let poi0 = if !corrected && tick == CORRECTION {
        // Mistaken jump next to the Dormant characters at (170, 0, -110) -> changes their tiers!
        v(170, 0, -110)
    } else {
        V::new(lerp(n(-160), n(160), tick, RANGE_TICKS), N::ZERO, n(-40))
    };
    let poi1 = V::new(lerp(n(160), n(-160), tick, RANGE_TICKS), N::ZERO, n(40));
    Command {
        tick: tick as u64,
        pois: [poi0, poi1],
        wake_sleeper: tick == 30,
    }
}

/// The range's corrected timeline and every witness WP6.3 requires.
#[derive(Debug, Default)]
pub struct RangeResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: Vec<u64>,
    /// Total characters in the scene.
    pub characters: u32,
    /// Summed character-ticks in each tier `[Full, Reduced, Far, Dormant]`.
    pub tier_character_ticks: [u64; 4],
    /// Count of transitions to a nearer tier.
    pub moved_nearer: u64,
    /// Count of transitions to a farther tier.
    pub moved_farther: u64,
    /// Dormant characters woken by a point of interest.
    pub woken_by_poi: u64,
    /// Woken characters whose place did not match their itinerary stepped tick by tick from the
    /// start of their spell.
    pub woken_at_itinerary_mismatch: u64,
    /// Wakes (by a point of interest, a limit or a rule) whose place was checked.
    pub woken_checked: u64,
    /// Characters woken by a point of interest on their second or later Dormant spell.
    pub woken_after_refall: u64,
    /// Dormant places the tier pass gave that were checked against tick-by-tick stepping.
    pub dormant_places_checked: u64,
    /// Checked Dormant places that did not match.
    pub dormant_place_mismatch: u64,
    /// Whether the sleeper was Dormant beside POI 0 and then woken by a rule.
    pub made_dormant_beside_poi_and_woken: bool,
    /// Scorings of the kept-awake chief beyond the outermost radius.
    pub kept_awake_scored_beyond_far: u64,
    /// Total steering runs across the tiered trace.
    pub steering_runs: u64,
    /// Total steering runs across the same trace with every tier except Full left out.
    pub full_only_steering_runs: u64,
    /// Rewind ticks where the abandoned run had more tier changes than the corrected run.
    pub rewind_abandoned_tier_change_prevented: usize,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Ticks stepped, replays included.
    pub stepped: usize,
    /// Native forced-parallel jobs on the corrected timeline.
    pub parallel_jobs: usize,
}

fn run_trace(straight: bool, parallel: bool, full_only: bool) -> RangeResult {
    let (mut runtime, mut scene, mut candidate) = setup(command(0, true), full_only);
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &scene, WINDOW);
    let digest = |runtime: &GameRuntime<Scene>, scene: &Scene| {
        runtime
            .world_digest(&scene.shared, |_, _| {})
            .expect("range schema")
    };

    let mut observations = vec![Observations::default(); RANGE_TICKS];
    let mut timeline = vec![0; RANGE_TICKS];
    let mut stepped = 0;
    let mut changed_rewinds = 0;
    let mut rewind_abandoned_tier_change_prevented = 0;
    let rewind_after = CORRECTION + 4;

    for tick in 1..=RANGE_TICKS {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("range tick");
        timeline[tick - 1] = digest(&runtime, &scene);
        stepped += 1;
        observations[tick - 1] = candidate.observations.clone();

        if straight || tick != rewind_after {
            continue;
        }
        let first = tick - WINDOW.get();
        let abandoned_changes: Vec<u64> = observations[first..tick]
            .iter()
            .map(|o| o.tier_changes_total)
            .collect();
        history
            .rewind(&mut runtime, &mut scene, WINDOW.get())
            .expect("eight-tick rewind");
        history
            .amend_future(
                &runtime,
                &scene,
                CORRECTION as u64,
                |_| Ok(command(CORRECTION, true)),
                |record, corrected| *record = corrected,
            )
            .expect("correct the recorded POI");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay range")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let d = digest(&runtime, &scene);
            changed |= timeline[i] != d;
            timeline[i] = d;
            stepped += 1;
            observations[i] = candidate.observations.clone();
        }
        changed_rewinds += usize::from(changed);
        rewind_abandoned_tier_change_prevented = abandoned_changes
            .iter()
            .zip(&observations[first..tick])
            .filter(|&(&before, after)| before > after.tier_changes_total)
            .count();
    }

    let mut result = RangeResult {
        timeline,
        characters: RANGE_CHARACTERS,
        changed_rewinds,
        rewind_abandoned_tier_change_prevented,
        stepped,
        ..RangeResult::default()
    };

    let mut sleeper_dormant_beside_poi = false;
    let mut sleeper_woken_by_rule = false;
    for obs in &observations {
        for t in 0..4 {
            result.tier_character_ticks[t] += obs.tier_counts.characters[t];
            result.steering_runs += obs.tier_counts.steering[t];
        }
        result.moved_nearer += obs.moved_nearer;
        result.moved_farther += obs.moved_farther;
        result.woken_by_poi += obs.woken_by_poi;
        result.woken_at_itinerary_mismatch += obs.woken_at_itinerary_mismatch;
        result.woken_checked += obs.woken_checked;
        result.woken_after_refall += obs.woken_after_refall;
        result.dormant_places_checked += obs.dormant_places_checked;
        result.dormant_place_mismatch += obs.dormant_place_mismatch;
        sleeper_dormant_beside_poi |= obs.sleeper_dormant_beside_poi;
        sleeper_woken_by_rule |= obs.sleeper_woken_by_rule;
        result.kept_awake_scored_beyond_far += obs.chief_scored_beyond_far;
        result.parallel_jobs += obs.parallel_jobs;
    }
    result.made_dormant_beside_poi_and_woken = sleeper_dormant_beside_poi && sleeper_woken_by_rule;
    result
}

/// Replay the recorded range trace, or start with corrected inputs in a straight run.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_range(straight: bool, parallel: bool) -> RangeResult {
    let mut result = run_trace(straight, parallel, false);
    // Count steering runs on the same trace with every tier but Full left out.
    let full = run_trace(true, false, true);
    result.full_only_steering_runs = full.steering_runs;
    result
}
