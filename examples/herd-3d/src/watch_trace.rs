//! Recorded trace for the reference watch scene (NPC WP5).

use std::num::NonZeroUsize;

use thrum_core::{
    profile::Number as N,
    sim::{ExecutionMode, GameRuntime, RuntimeHistory},
};
use thrum_sim3d::Vector3 as V;

use crate::{
    level::{n, v},
    watch::{Command, Observations, RAY_ALLOWANCE, Scene, WALKER_ENTITY, WATCH_HERD, setup},
};

/// Ticks in the recorded watch trace (36 seconds at 10 ticks/sec).
pub const WATCH_TICKS: usize = 360;
/// Tick where the uncorrected trace emits a mistaken noise that the rewind removes.
const CORRECTION: usize = 300;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn lerp(a: N, b: N, step: usize, total: usize) -> N {
    let t = n(i32::try_from(step).expect("step")) / n(i32::try_from(total).expect("total"));
    a + (b - a) * t
}

fn command(tick: usize, corrected: bool) -> Command {
    // 1..=60: walker comes over the ridge at (8, 16) down to (6, 4) — in open view of the herd!
    // 61..=120: walker crosses behind the wall from (6, 4) to (0, 4) — rays hit the wall!
    // At tick 100: walker makes a noise behind the wall (radius 35, maker = Some(WALKER_ENTITY)).
    // 121..=200: walker leaves back over the ridge from (0, 4) to (0, 42) — well out of range!
    // 201..=360: walker stays away at (0, 42); herd forgets and returns to home (0, -10).
    let walker_xz = if tick <= 60 {
        (lerp(n(8), n(6), tick, 60), lerp(n(16), n(4), tick, 60))
    } else if tick <= 120 {
        (lerp(n(6), n(0), tick - 60, 60), n(4))
    } else if tick <= 200 {
        (n(0), lerp(n(4), n(42), tick - 120, 80))
    } else {
        (n(0), n(42))
    };

    let noise = if tick == 100 {
        Some((v(0, 1, 4), n(35), Some(WALKER_ENTITY)))
    } else if !corrected && tick == CORRECTION {
        // Mistaken noise in the abandoned run: forms a percept that the corrected replay does not.
        Some((v(0, 1, -10), n(25), None))
    } else {
        None
    };

    Command {
        tick: tick as u64,
        walker_xz,
        noise,
    }
}

/// The watch's corrected timeline and every witness WP5.4 requires.
#[derive(Debug, Default)]
pub struct WatchResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: Vec<u64>,
    /// Herd size.
    pub herd: u32,
    /// Configured ray allowance per tick.
    pub ray_allowance: usize,
    /// Maximum rays cast in any single tick.
    pub max_rays_cast: u64,
    /// Sight percepts formed across the corrected timeline.
    pub sight_formed: u64,
    /// Hearing percepts formed across the corrected timeline.
    pub hearing_formed: u64,
    /// Proximity percepts formed across the corrected timeline.
    pub proximity_formed: u64,
    /// Line-of-sight rays stopped by the level.
    pub rays_blocked: u64,
    /// Ticks in which at least one sight check waited for the ray allowance.
    pub ticks_with_deferred_rays: u64,
    /// Percepts renewed across the corrected timeline.
    pub renewed: u64,
    /// Percepts forgotten by ageing out across the corrected timeline.
    pub forgotten: u64,
    /// Ticks on which the group alarm was raised.
    pub alarm_ticks: u64,
    /// Whether the herd returned near home after the alarm cleared.
    pub returned_after_alarm: bool,
    /// Ticks the rewind crossed in which the abandoned run formed a percept that the corrected run did not.
    pub dropped_percepts: usize,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Ticks stepped, replays included.
    pub stepped: usize,
    /// Native forced-parallel jobs on the corrected timeline.
    pub parallel_jobs: usize,
}

/// Replay the recorded watch trace, or start with corrected inputs in a straight run.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_watch(straight: bool, parallel: bool) -> WatchResult {
    let (mut runtime, mut scene, mut candidate) = setup(command(0, true));
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &scene, WINDOW);
    let digest = |runtime: &GameRuntime<Scene>, scene: &Scene| {
        runtime
            .world_digest(&scene.shared, |_, _| {})
            .expect("watch schema")
    };

    let mut observations = vec![Observations::default(); WATCH_TICKS];
    let mut timeline = vec![0; WATCH_TICKS];
    let mut stepped = 0;
    let mut changed_rewinds = 0;
    let mut dropped_percepts = 0;
    let rewind_after = CORRECTION + 4;

    for tick in 1..=WATCH_TICKS {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("watch tick");
        timeline[tick - 1] = digest(&runtime, &scene);
        stepped += 1;
        observations[tick - 1] = candidate.observations.clone();

        if straight || tick != rewind_after {
            continue;
        }
        let first = tick - WINDOW.get();
        let abandoned_formed: Vec<u64> = observations[first..tick]
            .iter()
            .map(|o| o.total_percepts_formed)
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
            .expect("correct the recorded noise");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay watch")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let d = digest(&runtime, &scene);
            changed |= timeline[i] != d;
            timeline[i] = d;
            stepped += 1;
            observations[i] = candidate.observations.clone();
        }
        changed_rewinds += usize::from(changed);
        dropped_percepts = abandoned_formed
            .iter()
            .zip(&observations[first..tick])
            .filter(|&(&before, after)| before > after.total_percepts_formed)
            .count();
    }

    let mut result = WatchResult {
        timeline,
        herd: WATCH_HERD,
        ray_allowance: RAY_ALLOWANCE,
        changed_rewinds,
        dropped_percepts,
        stepped,
        ..WatchResult::default()
    };

    let mut had_alarm = false;
    let mut alarm_cleared = false;
    let home_pos = v(0, 0, -10);

    for obs in &observations {
        result.max_rays_cast = result.max_rays_cast.max(obs.rays_cast);
        result.sight_formed += obs.sight_formed;
        result.hearing_formed += obs.hearing_formed;
        result.proximity_formed += obs.proximity_formed;
        result.rays_blocked += obs.rays_blocked;
        if obs.rays_deferred > 0 {
            result.ticks_with_deferred_rays += 1;
        }
        result.renewed += obs.renewed;
        result.forgotten += obs.forgotten;
        if obs.alarm_active {
            result.alarm_ticks += 1;
            had_alarm = true;
        } else if had_alarm {
            alarm_cleared = true;
        }
        result.parallel_jobs += obs.parallel_jobs;
    }

    if alarm_cleared {
        let final_centre = observations[WATCH_TICKS - 1].herd_centre;
        let flat = V::new(
            final_centre.x - home_pos.x,
            N::ZERO,
            final_centre.z - home_pos.z,
        );
        result.returned_after_alarm = flat.length() <= n(6);
    }

    result
}
