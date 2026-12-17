//! Recorded trace for the reference chase scene (NPC WP12).

use std::num::NonZeroUsize;

use thrum_core::{
    profile::Number as N,
    sim::{ExecutionMode, GameRuntime, RuntimeHistory},
};
use thrum_sim3d::Vector3 as V;

use crate::{
    chase::{CHASE_GUARDS, Command, Observations, Scene, setup},
    level::{n, v},
};

/// Ticks in the recorded chase trace (20 seconds at 10 ticks/sec).
pub const CHASE_TICKS: usize = 200;
/// Tick where the uncorrected trace emits a mistaken noise that the rewind removes.
const CORRECTION: usize = 140;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

const NOISE_PEBBLE: u16 = 2;

fn lerp(a: N, b: N, step: usize, total: usize) -> N {
    let t = n(i32::try_from(step).expect("step")) / n(i32::try_from(total).expect("total"));
    a + (b - a) * t
}

fn command(tick: usize, corrected: bool) -> Command {
    // 1..=5: walker crosses the south corridor from (6, 1, 0) to (10, 1, 0) — seen by Guard 0 & 3.
    // 6..=12: walker turns north up the corridor from (10, 1, 0) to (10, 1, 10) — hidden from
    //         Guard 0 behind Corner Wall 1, still seen by Guard 3 at (8, 0, -1)!
    // 13..=20: walker turns west into Room B from (10, 1, 10) to (0, 1, 16) — hidden behind
    //          Corner Wall 1 from both Guard 0 (at the corner) and Guard 3!
    // 21..=200: walker stops out of sight at (0, 1, 16).
    let walker_pos = if tick <= 5 {
        V::new(lerp(n(6), n(10), tick, 5), N::ONE, N::ZERO)
    } else if tick <= 12 {
        V::new(n(10), N::ONE, lerp(n(5), n(12), tick - 5, 7))
    } else if tick <= 20 {
        V::new(
            lerp(n(10), n(0), tick - 12, 8),
            N::ONE,
            lerp(n(12), n(16), tick - 12, 8),
        )
    } else {
        v(0, 1, 16)
    };

    let noise = if tick == 40 {
        // Makerless pebble noise near Guard 2 at (-4, 0, -8).
        Some((v(-8, 1, -8), n(10), NOISE_PEBBLE, None))
    } else if !corrected && tick == CORRECTION {
        // Mistaken makerless noise in the abandoned run; removed on rewind.
        Some((v(-8, 1, -4), n(12), NOISE_PEBBLE, None))
    } else {
        None
    };

    Command {
        tick: tick as u64,
        walker_pos,
        noise,
    }
}

/// The chase's corrected timeline and every witness WP12.3 requires.
#[derive(Debug, Default)]
pub struct ChaseResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: Vec<u64>,
    /// Number of guards.
    pub guards: u32,
    /// Steps that failed with `FailReason::Lost`.
    pub lost_steps: u64,
    /// Guard 0 steps that failed with `FailReason::Lost`.
    pub guard0_lost_steps: u64,
    /// Searches begun within arrival distance of a lost target's last known place.
    pub search_from_last_known: u64,
    /// Guard 0 searches begun within arrival distance of its lost target's last known place.
    pub guard0_search_from_last_known: u64,
    /// Guards that set out for a told place.
    pub set_out_for_told: u64,
    /// Guards that set out for a percept of a place.
    pub set_out_for_place: u64,
    /// Told percepts refused because the hearer's own was newer.
    pub told_refused: u64,
    /// Investigate routines that completed as `Ending::Succeeded` (post-`ForgetTarget`).
    pub investigate_succeeded: u64,
    /// Investigate routines that were interrupted (must be zero).
    pub investigate_interrupted: u64,
    /// Ticks where a guard on go-to or pursue about a percept had a steering target other than
    /// that percept's place (must be zero).
    pub wrong_steering_target_ticks: u64,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Ticks stepped, replays included.
    pub stepped: usize,
    /// Native forced-parallel jobs on the corrected timeline.
    pub parallel_jobs: usize,
}

/// Replay the recorded chase trace, or start with corrected inputs in a straight run.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_chase(straight: bool, parallel: bool) -> ChaseResult {
    let (mut runtime, mut scene, mut candidate) = setup(command(0, true));
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &scene, WINDOW);
    let digest = |runtime: &GameRuntime<Scene>, scene: &Scene| {
        runtime
            .world_digest(&scene.shared, |_, _| {})
            .expect("chase schema")
    };

    let mut observations = vec![Observations::default(); CHASE_TICKS];
    let mut timeline = vec![0; CHASE_TICKS];
    let mut stepped = 0;
    let mut changed_rewinds = 0;
    let rewind_after = CORRECTION + 4;

    for tick in 1..=CHASE_TICKS {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("chase tick");
        timeline[tick - 1] = digest(&runtime, &scene);
        stepped += 1;
        observations[tick - 1] = candidate.observations;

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
                CORRECTION as u64,
                |_| Ok(command(CORRECTION, true)),
                |record, corrected| *record = corrected,
            )
            .expect("correct the recorded noise");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay chase")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let d = digest(&runtime, &scene);
            changed |= timeline[i] != d;
            timeline[i] = d;
            stepped += 1;
            observations[i] = candidate.observations;
        }
        changed_rewinds += usize::from(changed);
    }

    let mut result = ChaseResult {
        timeline,
        guards: CHASE_GUARDS,
        changed_rewinds,
        stepped,
        ..ChaseResult::default()
    };
    for obs in &observations {
        result.lost_steps += obs.lost_steps;
        result.guard0_lost_steps += obs.guard0_lost_steps;
        result.search_from_last_known += obs.search_from_last_known;
        result.guard0_search_from_last_known += obs.guard0_search_from_last_known;
        result.set_out_for_told += obs.set_out_for_told;
        result.set_out_for_place += obs.set_out_for_place;
        result.told_refused += obs.told_refused;
        result.investigate_succeeded += obs.investigate_succeeded;
        result.investigate_interrupted += obs.investigate_interrupted;
        result.wrong_steering_target_ticks += obs.wrong_steering_target_ticks;
        result.parallel_jobs += obs.parallel_jobs;
    }
    result
}
