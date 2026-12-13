use std::num::NonZeroUsize;

use thrum_core::sim::{ExecutionMode, GameRuntime, RuntimeHistory};
use thrum_npc::{SpotRef, Why};

use crate::bank::{BIRDS, Command, DEER, Observations, Scene, setup};

/// Ticks in the recorded bank trace: three minutes at ten ticks a second.
pub const BANK_TICKS: usize = 1800;
/// The recorded trace calls a deer to the water at this tick, which was wrong: the corrected
/// input calls none, and four ticks later an eight-tick rewind replays from before the call
/// with it.
const CORRECTION: usize = 1200;
/// The deer the wrong call sends to the water, which then claims a spot it never claims in the
/// corrected run.
const CALLED: u32 = 6;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn command(tick: usize, corrected: bool) -> Command {
    Command {
        tick: tick as u64,
        call: (!corrected && tick == CORRECTION).then_some(CALLED),
    }
}

/// The bank's corrected timeline and the witnesses counted on it.
#[derive(Debug, Default)]
pub struct BankResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: Vec<u64>,
    /// Ticks in which a spot had two animals at it.
    pub crowded_ticks: usize,
    /// Claims refused because an earlier animal took the spot.
    pub refused: u32,
    /// Times each deer finished drinking.
    pub drank: Vec<u32>,
    /// Times each bird finished perching.
    pub perched: Vec<u32>,
    /// Holders told their spot closed.
    pub told_closed: usize,
    /// Of them, those that then chose again for that event.
    pub chose_after_closed: usize,
    /// Claims granted on the spot of the claimer's winning candidate.
    pub claimed_target: u32,
    /// Scorings after done inside what was the minimum stay.
    pub done_inside_stay: u32,
    /// Current options kept by the bonus.
    pub kept_by_bonus: u32,
    /// Current options held by the minimum stay.
    pub held_by_stay: u32,
    /// Current options changed on an event.
    pub changed_on_event: u32,
    /// Moves of an animal standing at its spot.
    pub pushed: u32,
    /// Ticks the rewind crossed in which the abandoned run granted a claim the corrected run
    /// did not.
    pub dropped_claims: usize,
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Ticks stepped, replays included.
    pub stepped: usize,
    /// Native forced-parallel jobs on the corrected timeline.
    pub parallel_jobs: usize,
    /// Every scoring of the character asked for, on the corrected timeline.
    pub whys: Vec<Why>,
}

/// Replay the recorded bank trace, or start with the corrected input in a straight run. With
/// `record`, keep every scoring of that animal.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run_bank(straight: bool, parallel: bool, record: Option<u32>) -> BankResult {
    let (mut runtime, mut scene, mut candidate) = setup(record.is_some());
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &scene, WINDOW);
    let digest = |runtime: &GameRuntime<Scene>, scene: &Scene| {
        runtime
            .world_digest(&scene.shared, |_, _| {})
            .expect("bank schema")
    };
    let mut observations = vec![Observations::default(); BANK_TICKS];
    let mut timeline = vec![0; BANK_TICKS];
    let mut stepped = 0;
    let keep = |seen: &Observations| {
        let mut seen = seen.clone();
        seen.whys
            .retain(|why| record.is_some_and(|slot| why.character.0 == slot));
        seen
    };
    let mut result = BankResult::default();
    let rewind_after = CORRECTION + 4;
    for tick in 1..=BANK_TICKS {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("bank tick");
        timeline[tick - 1] = digest(&runtime, &scene);
        stepped += 1;
        observations[tick - 1] = keep(&candidate.observations);
        if straight || tick != rewind_after {
            continue;
        }
        // The call at the correction was wrong: rewind eight ticks and replay with none.
        let first = tick - WINDOW.get();
        let abandoned: Vec<Vec<(u32, SpotRef)>> = observations[first..tick]
            .iter()
            .map(|seen| seen.granted.clone())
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
            .expect("correct the recorded call");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay bank")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let digest = digest(&runtime, &scene);
            changed |= timeline[i] != digest;
            timeline[i] = digest;
            stepped += 1;
            observations[i] = keep(&candidate.observations);
        }
        result.changed_rewinds += usize::from(changed);
        result.dropped_claims = abandoned
            .iter()
            .zip(&observations[first..tick])
            .filter(|(before, after)| before.iter().any(|claim| !after.granted.contains(claim)))
            .count();
    }
    result.timeline = timeline;
    result.stepped = stepped;
    result.drank = vec![0; DEER as usize];
    result.perched = vec![0; BIRDS as usize];
    let mut told: Vec<u32> = Vec::new();
    for seen in &observations {
        result.crowded_ticks += usize::from(seen.crowded > 0);
        result.refused += seen.refused;
        for &slot in &seen.finished {
            if slot < DEER {
                result.drank[slot as usize] += 1;
            } else {
                result.perched[(slot - DEER) as usize] += 1;
            }
        }
        // The closing rule runs before the think pass: an animal told in a tick may choose again
        // in it.
        result.told_closed += seen.told_closed.len();
        told.extend_from_slice(&seen.told_closed);
        for &slot in &seen.chose_after_closed {
            if let Some(i) = told.iter().position(|&s| s == slot) {
                told.swap_remove(i);
                result.chose_after_closed += 1;
            }
        }
        result.claimed_target += seen.claimed_target;
        result.done_inside_stay += seen.done_inside_stay;
        result.kept_by_bonus += seen.kept_by_bonus;
        result.held_by_stay += seen.held_by_stay;
        result.changed_on_event += seen.changed_on_event;
        result.pushed += seen.pushed;
        result.parallel_jobs += seen.parallel_jobs;
        result.whys.extend(seen.whys.iter().cloned());
    }
    result
}
