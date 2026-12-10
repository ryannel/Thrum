use std::num::NonZeroUsize;

use thrum_core::{
    profile::{Number as N, Vector, rotate_vector},
    sim::{ExecutionMode, GameRuntime, RuntimeHistory},
};
use thrum_sim3d::Vector3 as V;

use crate::{
    level::{n, v},
    rules::{Command, FLOCK_TERMS, HERD_TERMS, Observations, Scene, setup},
};

/// Scene and flock sizes.
pub const HERD: u32 = crate::rules::HERD;
/// Flock size.
pub const FLOCK: u32 = crate::rules::FLOCK;
/// Ticks in the recorded trace.
pub const TICKS: usize = 180;
/// Farthest a herd member may end from the herd's centre, across the ground.
pub const SPREAD: i32 = 9;
/// The herd's route: its goal walks these corners at three units a second, then waits.
const ROUTE: [[i32; 2]; 3] = [[-24, -20], [0, -20], [24, -14]];
/// The flock's goal circles this centre at this radius once in this many ticks.
const CIRCLE: [i32; 2] = [0, 20];
const CIRCLE_RADIUS: i32 = 16;
const LAP: i32 = 150;
/// The recorded herd goal at this tick was wrong and is corrected after an eight-tick rewind.
const CORRECTION: usize = TICKS - 4;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn herd_goal(tick: usize) -> V {
    let mut left = n(i32::try_from(tick).expect("short trace")) * (n(3) / n(10));
    for corners in ROUTE.windows(2) {
        let [from, to] = [corners[0], corners[1]].map(|[x, z]| v(x, 0, z));
        let length = (to - from).length();
        if left <= length {
            return from + (to - from) * (left / length);
        }
        left = left - length;
    }
    let [x, z] = ROUTE[ROUTE.len() - 1];
    v(x, 0, z)
}

fn flock_goal(tick: usize) -> V {
    let turn = n(i32::try_from(tick).expect("short trace") % LAP) / n(LAP);
    let around = rotate_vector(
        turn,
        Vector {
            x: n(CIRCLE_RADIUS),
            y: N::ZERO,
        },
    );
    V::new(n(CIRCLE[0]) + around.x, N::ZERO, n(CIRCLE[1]) + around.y)
}

fn command(tick: usize, corrected: bool) -> Command {
    let mut herd = herd_goal(tick);
    if !corrected && tick == CORRECTION {
        herd = herd + v(0, 0, 4);
    }
    Command {
        tick: tick as u64,
        herd_goal: herd,
        flock_goal: flock_goal(tick),
    }
}

/// Corrected timeline and the independently counted witnesses on that timeline.
#[derive(Debug)]
pub struct TraceResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: [u64; TICKS],
    /// Route corners the herd's centre came within four units of, in order.
    pub route_corners: usize,
    /// Corners on the route.
    pub route_length: usize,
    /// Farthest a herd member ends from the herd's centre, across the ground.
    pub spread: N,
    /// Flyer-ticks below the ground.
    pub below_ground: u32,
    /// Flyer-ticks over the ridge below the band's floor.
    pub below_floor_over_ridge: u32,
    /// Flyer-ticks over the ridge.
    pub over_ridge: u32,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Ticks stepped, replays included.
    pub stepped: usize,
    /// Ticks stepped in which each group's neighbour pass made exactly one query for each member.
    pub one_query_each: usize,
    /// Terms each herd member and each flyer combines from its one list.
    pub terms: [usize; 2],
    /// Neighbours returned and, from SIM-3D's index, boxes examined and pair tests, over the
    /// corrected timeline for the herd and the flock.
    pub work: [[u64; 3]; 2],
    /// Native forced-parallel jobs on the corrected timeline.
    pub parallel_jobs: usize,
    /// Each tick's lowest flyer height above the ground below it, and where.
    pub lowest: [(N, V); TICKS],
}

fn one_query_each(observations: &Observations) -> bool {
    observations.herd_counts.queries == u64::from(HERD)
        && observations.flock_counts.queries == u64::from(FLOCK)
}

/// Replay the recorded trace, or start with every goal corrected in a straight run.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run(straight: bool, parallel: bool) -> TraceResult {
    let (mut runtime, mut game, mut candidate) = setup(command(0, true));
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &game, WINDOW);
    let digest = |runtime: &GameRuntime<Scene>, game: &Scene| {
        runtime
            .world_digest(&game.goals, |_, _| {})
            .expect("herd schema")
    };
    let mut observations = vec![Observations::default(); TICKS];
    let mut result = TraceResult {
        timeline: [0; TICKS],
        route_corners: 0,
        route_length: ROUTE.len(),
        spread: N::ZERO,
        below_ground: 0,
        below_floor_over_ridge: 0,
        over_ridge: 0,
        changed_rewinds: 0,
        stepped: 0,
        one_query_each: 0,
        terms: [HERD_TERMS, FLOCK_TERMS],
        work: [[0; 3]; 2],
        parallel_jobs: 0,
        lowest: [(N::ZERO, V::ZERO); TICKS],
    };
    for tick in 1..=TICKS {
        history
            .step(
                &mut runtime,
                &mut game,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("herd tick");
        result.timeline[tick - 1] = digest(&runtime, &game);
        observations[tick - 1] = candidate.observations;
        result.stepped += 1;
        result.one_query_each += usize::from(one_query_each(&candidate.observations));
    }
    if !straight {
        history
            .rewind(&mut runtime, &mut game, WINDOW.get())
            .expect("eight-tick rewind");
        history
            .amend_future(
                &runtime,
                &game,
                CORRECTION as u64,
                |_| Ok(command(CORRECTION, true)),
                |record, corrected| *record = corrected,
            )
            .expect("correct the recorded goal");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut game, &mut candidate)
            .expect("replay herd")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let digest = digest(&runtime, &game);
            changed |= result.timeline[i] != digest;
            result.timeline[i] = digest;
            observations[i] = candidate.observations;
            result.stepped += 1;
            result.one_query_each += usize::from(one_query_each(&candidate.observations));
        }
        result.changed_rewinds += usize::from(changed);
    }
    let mut corner = 0;
    for (lowest, tick) in result.lowest.iter_mut().zip(&observations) {
        *lowest = tick.lowest;
        if let Some(&[x, z]) = ROUTE.get(corner)
            && (tick.herd_centre - v(x, 0, z)).length() <= n(4)
        {
            corner += 1;
        }
        result.below_ground += tick.below_ground;
        result.below_floor_over_ridge += tick.below_floor_over_ridge;
        result.over_ridge += tick.over_ridge;
        for (work, counts) in result
            .work
            .iter_mut()
            .zip([tick.herd_counts, tick.flock_counts])
        {
            work[0] += counts.neighbours;
            work[1] += counts.boxes_examined.unwrap_or(0);
            work[2] += counts.pair_tests.unwrap_or(0);
        }
        result.parallel_jobs += tick.parallel_jobs;
    }
    result.route_corners = corner;
    result.spread = observations[TICKS - 1].herd_spread;
    result
}
