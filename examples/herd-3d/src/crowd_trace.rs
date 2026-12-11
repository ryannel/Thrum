use std::num::NonZeroUsize;

use thrum_core::{
    profile::Number as N,
    sim::{ExecutionMode, GameRuntime, RuntimeHistory},
};
use thrum_sim3d::Vector3 as V;

use crate::{
    crowd::{Command, MEMBERS, Observations, Scene, setup},
    level::v,
};

/// Ticks in the recorded crowd trace.
pub const CROWD_TICKS: usize = 660;
/// Ticks the walker crosses for, from this tick, at two units a second.
const WALKER_FROM: usize = 150;
const WALKER_TICKS: usize = 300;
/// The recorded goal of herd A at this tick was wrong and is corrected after an eight-tick rewind.
const CORRECTION: usize = CROWD_TICKS - 4;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn command(tick: usize, corrected: bool) -> Command {
    let mut goals = [v(16, 0, 18), v(-16, 0, 18)];
    if !corrected && tick == CORRECTION {
        goals[0] = goals[0] + v(0, 0, 4);
    }
    let walking = (WALKER_FROM..WALKER_FROM + WALKER_TICKS).contains(&tick);
    Command {
        tick: tick as u64,
        goals,
        walker: if walking { v(2, 0, 0) } else { V::ZERO },
    }
}

/// The crowd's corrected timeline and the witnesses counted on it.
#[derive(Debug)]
pub struct CrowdResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: Vec<u64>,
    /// Pairs of bodies, the walker among them, nearer than the sum of radii beyond the
    /// tolerance, summed over the ticks.
    pub overlaps: u32,
    /// Least gap between two discs over the timeline.
    pub closest: N,
    /// Bodies nearer a wall edge than their radius beyond the tolerance, summed over the ticks.
    pub wall_breaches: u32,
    /// Least distance from a member's centre to a wall edge less its radius.
    pub wall_closest: N,
    /// Members of each herd beyond the wall on its goal's side at the end.
    pub beyond: [u32; 2],
    /// Members in each herd.
    pub members: u32,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Ticks stepped, replays included.
    pub stepped: usize,
    /// Ticks in which each herd's pass made exactly one query for each member to each layer.
    pub one_query_each: usize,
    /// Neighbours, edges and solver steps, summed over the timeline and both herds.
    pub work: [u64; 3],
    /// Most a member's horizontal move differed from its avoidance velocity times the tick.
    pub slip: N,
    /// Native forced-parallel jobs on the corrected timeline.
    pub parallel_jobs: usize,
    /// The tick by which every member of both herds was beyond the wall, if any.
    pub all_beyond_at: Option<usize>,
    /// The first tick with an overlap, its pair of slots and gap.
    pub first_overlap: Option<(usize, [u32; 2], N)>,
}

fn one_query_each(observations: &Observations) -> bool {
    observations
        .queries
        .iter()
        .all(|layers| layers.iter().all(|&queries| queries == u64::from(MEMBERS)))
}

/// Replay the recorded crowd trace, or start with every goal corrected in a straight run.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_crowd(straight: bool, parallel: bool) -> CrowdResult {
    let (mut runtime, mut game, mut candidate) = setup(command(0, true));
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &game, WINDOW);
    let digest = |runtime: &GameRuntime<Scene>, game: &Scene| {
        runtime
            .world_digest(&game.orders, |_, _| {})
            .expect("crowd schema")
    };
    let mut observations = vec![Observations::default(); CROWD_TICKS];
    let mut timeline = vec![0; CROWD_TICKS];
    let mut stepped = 0;
    let mut one_each = 0;
    for tick in 1..=CROWD_TICKS {
        history
            .step(
                &mut runtime,
                &mut game,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("crowd tick");
        timeline[tick - 1] = digest(&runtime, &game);
        stepped += 1;
        one_each += usize::from(one_query_each(&candidate.observations));
        observations[tick - 1] = candidate.observations.clone();
    }
    let mut changed_rewinds = 0;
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
            .expect("replay crowd")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let digest = digest(&runtime, &game);
            changed |= timeline[i] != digest;
            timeline[i] = digest;
            stepped += 1;
            one_each += usize::from(one_query_each(&candidate.observations));
            observations[i] = candidate.observations.clone();
        }
        changed_rewinds += usize::from(changed);
    }
    let mut result = CrowdResult {
        timeline,
        overlaps: 0,
        closest: N::from_i32(1000),
        wall_breaches: 0,
        wall_closest: N::from_i32(1000),
        beyond: observations[CROWD_TICKS - 1].beyond,
        members: MEMBERS,
        changed_rewinds,
        stepped,
        one_query_each: one_each,
        work: [0; 3],
        slip: N::ZERO,
        parallel_jobs: 0,
        all_beyond_at: None,
        first_overlap: None,
    };
    for (tick, seen) in observations.iter().enumerate() {
        result.overlaps += seen.overlaps;
        if seen.overlaps > 0 && result.first_overlap.is_none() {
            result.first_overlap = Some((tick + 1, seen.closest_pair, seen.closest));
        }
        result.closest = result.closest.min(seen.closest);
        result.wall_breaches += seen.wall_breaches;
        result.wall_closest = result.wall_closest.min(seen.wall_closest);
        result.slip = result.slip.max(seen.slip);
        result.parallel_jobs += seen.parallel_jobs;
        for herd in seen.work {
            for (sum, count) in result.work.iter_mut().zip(herd) {
                *sum += count;
            }
        }
        if result.all_beyond_at.is_none() && seen.beyond == [MEMBERS; 2] {
            result.all_beyond_at = Some(tick + 1);
        }
    }
    result
}
