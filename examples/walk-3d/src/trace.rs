use std::num::NonZeroUsize;

use thrum_core::{
    ActorId, Origin, PeerId,
    sim::{ExecutionMode, InputFrame, RuntimeHistory},
};

use crate::{
    rules::{Frames, setup},
    witness::Observations,
};

// One recorded course, with the same steering on all three lanes. Gates are
// separate between-tick commands. The replay corrects tick 9's forward axis.
const STEERING: [[f32; 3]; 16] = [
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.75, 0.0, 0.0],
    [0.5, 0.0, 0.0],
    [0.75, 0.0, 0.0],
    [0.0, 0.0, 0.75],
    [0.75, 0.0, 0.75],
    [0.0, 0.0, -0.25],
    [1.0, 0.0, 0.0],
    [0.5, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
];
const GATE_EDITS: [(usize, bool); 2] = [(2, true), (4, false)];
const CORRECTION: usize = 9;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn frames(tick: usize, corrected: bool) -> Frames {
    let mut axes = if tick == 0 {
        [0.0; 3]
    } else {
        STEERING[tick - 1]
    };
    if corrected && tick == CORRECTION {
        axes[0] = 0.5;
    }
    std::array::from_fn(|i| {
        InputFrame::new(
            Origin {
                peer: PeerId(i as u64),
                connection_epoch: 1,
                sequence: tick as u64,
            },
            ActorId(i as u64),
            tick as u64,
            axes,
        )
    })
}

/// Corrected timeline and the independently counted behaviours on that timeline.
#[derive(Debug)]
pub struct TraceResult {
    /// World digest for each tick, with replay replacing speculative digests.
    pub timeline: [u64; STEERING.len()],
    /// Climb, wall stop, wall slide, steep slope refusal and snap, for each shape kind.
    pub movement: [[usize; 5]; 3],
    /// Counts of terrain and mesh rays striking triangle interiors.
    pub ray_hits: [usize; 2],
    /// Counts of gate additions and removals observed by a level ray.
    pub gate_edits: [usize; 2],
    /// Rewinds whose corrected replay changed a digest.
    pub changed_rewinds: usize,
    /// Native forced-parallel candidate jobs on the corrected timeline.
    pub parallel_jobs: usize,
}

/// Replay the recorded trace, or start with every input corrected in a straight run.
///
/// # Panics
/// If the registered runtime refuses the trace or its history.
pub fn run(straight: bool, parallel: bool) -> TraceResult {
    let (mut runtime, mut game, mut candidate) = setup(frames(0, true));
    if parallel {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &game, WINDOW);
    let world_digest = |runtime: &thrum_core::sim::GameRuntime<_>, game: &crate::rules::Walk| {
        runtime
            .world_digest(&game.digest, |_, _| {})
            .expect("walk schema")
    };
    let mut observations = [Observations::default(); STEERING.len()];
    let mut result = TraceResult {
        timeline: [0; STEERING.len()],
        movement: [[0; 5]; 3],
        ray_hits: [0; 2],
        gate_edits: [0; 2],
        changed_rewinds: 0,
        parallel_jobs: 0,
    };
    for tick in 1..=STEERING.len() {
        let gate = GATE_EDITS.iter().find(|(boundary, _)| *boundary == tick);
        if let Some(&(_, add)) = gate {
            game.gate_edit = Some(add);
            runtime
                .edit_current(&mut game, &mut candidate)
                .expect("between-tick gate edit");
            game.gate_edit = None;
            // A structural edit starts a new endpoint. The correction is wholly
            // inside the subsequent eight-tick history window.
            history = RuntimeHistory::new(&runtime, &game, WINDOW);
        }
        history
            .step(
                &mut runtime,
                &mut game,
                &mut candidate,
                &frames(tick, straight),
            )
            .expect("walk tick");
        result.timeline[tick - 1] = world_digest(&runtime, &game);
        observations[tick - 1] = candidate.observations;
        if let Some(&(_, add)) = gate {
            let before = observations[tick - 2].gate_ray;
            let after = observations[tick - 1].gate_ray;
            // A removal must reveal the terrain or empty space, rather than just
            // producing a gate hit rejected by the edge-margin check.
            let missed_gate = candidate.observations.ray_words[2][0]
                != u32::try_from(crate::level::GATE + 1).expect("small piece ID");
            result.gate_edits[usize::from(!add)] += usize::from(if add {
                !before && after
            } else {
                before && !after && missed_gate
            });
        }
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
                |_| Ok(frames(CORRECTION, true)),
                |record, corrected| *record = corrected,
            )
            .expect("correct recorded input");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut game, &mut candidate)
            .expect("replay walk")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let digest = world_digest(&runtime, &game);
            changed |= result.timeline[i] != digest;
            result.timeline[i] = digest;
            observations[i] = candidate.observations;
        }
        result.changed_rewinds += usize::from(changed);
    }
    for tick in observations {
        for (counts, witnesses) in result.movement.iter_mut().zip(tick.movement) {
            for (count, observed) in counts.iter_mut().zip(witnesses) {
                *count += usize::from(observed);
            }
        }
        result.ray_hits[0] += usize::from(tick.terrain_ray);
        result.ray_hits[1] += usize::from(tick.mesh_ray);
        result.parallel_jobs += tick.parallel_jobs;
    }
    result
}
