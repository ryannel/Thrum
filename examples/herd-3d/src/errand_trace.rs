//! Recorded trace for the reference errand (WP11.6), with an eight-tick rewind across porter 0's
//! ladder crossing and replay with corrected input.

use std::num::NonZeroUsize;

use thrum_core::sim::{ExecutionMode, GameRuntime, RuntimeHistory};
use thrum_npc::{Doing, Why};

use crate::errand::{
    ErrandCommand, ErrandObservations, ErrandScene, PorterWitnessFlags, setup_errand,
};

/// Length of the reference errand trace in ticks (16 seconds at 10 Hz).
pub const ERRAND_TICKS: usize = 160;

const DESPAWN_TICK: usize = 30;
const ALARM_TICK: usize = 48;
const CORRECTION_TICK: usize = 52;
const WINDOW: NonZeroUsize = NonZeroUsize::new(8).expect("nonzero history");

fn command(tick: usize, corrected: bool) -> ErrandCommand {
    ErrandCommand {
        tick: tick as u64,
        alarm: tick == ALARM_TICK,
        despawn_porter_2: tick == DESPAWN_TICK,
        walker_nudge: !corrected && tick == CORRECTION_TICK,
    }
}

/// Digests and witness counts from one run of the reference errand.
#[derive(Debug, Default)]
pub struct ErrandResult {
    /// Committed world digest of every tick (1..=ERRAND_TICKS).
    pub timeline: Vec<u64>,
    /// Ticks on which any load had more than one carrier (must be 0).
    pub two_carrier_ticks: u64,
    /// Ticks on which any load was neither carried nor standing in the world (must be 0).
    pub missing_load_ticks: u64,
    /// Ticks on which an intent was written for a body moved by the game (must be 0).
    pub intent_for_game_moved_ticks: u64,
    /// Porter interruption & crossing completion witnesses.
    pub porter_flags: PorterWitnessFlags,
    /// Ticks on which porter 1 held a load after being interrupted (must be 0).
    pub porter1_held_after_interrupt_ticks: u64,
    /// Whether despawned porter 2's load still exists in the world.
    pub despawned_porter_load_exists: bool,
    /// Whether the watchman held its kept spot across two routines.
    pub watchman_held_across_two_routines: bool,
    /// Ticks on which the watchman did not hold its spot after first reaching it (must be 0).
    pub watchman_lost_spot_ticks: u64,
    /// Ticks the bedded animal spent in its "getting up" exit activity.
    pub animal_exit_ticks: u64,
    /// Ticks on which the bedded animal moved during its exit activity (must be 0).
    pub animal_moved_during_exit_ticks: u64,
    /// Porter-ticks where the overlay looked at the walker while its main step ran on (> 0).
    pub overlay_glanced_while_main_ran: u64,
    /// Main steps ended by an overlay (must be 0).
    pub main_ended_by_overlay: u64,
    /// Ticks spent on the default crossing (porter 5 on bridge, > 0).
    pub default_crossing_ticks: u64,
    /// Gate open events answered by the scene rule (> 0).
    pub gate_opened_events: u64,
    /// Rewind replays that changed a digest (1 on recorded/parallel, 0 on straight).
    pub changed_rewinds: u64,
    /// Total ticks stepped.
    pub stepped: u64,
    /// Parallel jobs run when `parallel` is true.
    pub parallel_jobs: u64,
    /// Recorded `Why` snapshots for the watched character.
    pub whys: Vec<Why>,
    /// Recorded `Doing` snapshots for the watched character.
    pub doings: Vec<Doing>,
    /// Recorded overlay `Why` snapshots for the watched character.
    pub ov_whys: Vec<Why>,
    /// Recorded overlay `Doing` snapshots for the watched character.
    pub ov_doings: Vec<Doing>,
}

/// Run the reference errand trace (`straight` skips the rewind, `parallel` forces Rayon).
///
/// # Panics
/// If the runtime refuses the trace or its rewind history.
pub fn run_errand(straight: bool, parallel: bool, record: Option<u32>) -> ErrandResult {
    let (mut runtime, mut scene, mut candidate) = setup_errand(record.is_some());
    if parallel && !cfg!(target_arch = "wasm32") {
        runtime.set_execution_mode(ExecutionMode::RayonForced);
    }
    let mut history = RuntimeHistory::new(&runtime, &scene, WINDOW);
    let digest = |runtime: &GameRuntime<ErrandScene>, scene: &ErrandScene| {
        runtime
            .world_digest(scene.shared(), |_, _| {})
            .expect("errand schema")
    };
    let mut observations = vec![ErrandObservations::default(); ERRAND_TICKS];
    let mut timeline = vec![0_u64; ERRAND_TICKS];
    let mut stepped = 0_u64;
    let keep = |seen: &ErrandObservations| {
        let mut seen = seen.clone();
        seen.whys
            .retain(|w| record.is_some_and(|slot| w.character.0 == slot));
        seen.doings
            .retain(|d| record.is_some_and(|slot| d.character.0 == slot));
        seen.ov_whys
            .retain(|w| record.is_some_and(|slot| w.character.0 == slot));
        seen.ov_doings
            .retain(|d| record.is_some_and(|slot| d.character.0 == slot));
        seen
    };
    let mut result = ErrandResult {
        despawned_porter_load_exists: true,
        ..ErrandResult::default()
    };
    let rewind_after = CORRECTION_TICK + 4;

    for tick in 1..=ERRAND_TICKS {
        history
            .step(
                &mut runtime,
                &mut scene,
                &mut candidate,
                &command(tick, straight),
            )
            .expect("errand tick");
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
            .expect("correct errand input");
        let mut changed = false;
        while history
            .replay_next(&mut runtime, &mut scene, &mut candidate)
            .expect("replay errand")
        {
            let i = usize::try_from(runtime.tick() - 1).expect("timeline index");
            let d = digest(&runtime, &scene);
            changed |= timeline[i] != d;
            timeline[i] = d;
            stepped += 1;
            observations[i] = keep(&candidate.observations);
        }
        result.changed_rewinds += u64::from(changed);
    }

    result.timeline = timeline;
    result.stepped = stepped;

    let mut watchman_reached = false;
    let mut animal_pos_at_alarm = None;
    for seen in &observations {
        result.two_carrier_ticks += seen.two_carrier_ticks;
        result.missing_load_ticks += seen.missing_load_ticks;
        result.intent_for_game_moved_ticks += seen.intent_for_game_moved_ticks;
        result.porter_flags.porter1_interrupted_carrying |=
            seen.porter_flags.porter1_interrupted_carrying;
        result.porter1_held_after_interrupt_ticks += seen.porter1_held_after_interrupt_ticks;
        result.porter_flags.porter0_interrupted_on_crossing |=
            seen.porter_flags.porter0_interrupted_on_crossing;
        result.porter_flags.porter0_finished_crossing_before_flee |=
            seen.porter_flags.porter0_finished_crossing_before_flee;
        if seen.watch_flags.despawned_load_missing {
            result.despawned_porter_load_exists = false;
        }
        if seen.watch_flags.watchman_holds_spot {
            watchman_reached = true;
            if seen.watch_flags.watchman_in_observe {
                result.watchman_held_across_two_routines = true;
            }
        } else if watchman_reached {
            result.watchman_lost_spot_ticks += 1;
        }
        if seen.alarm_tick {
            animal_pos_at_alarm = seen.animal_pos;
        }
        if seen.animal_in_exit {
            result.animal_exit_ticks += 1;
            if let (Some(at_alarm), Some(now)) = (animal_pos_at_alarm, seen.animal_pos)
                && now != at_alarm
            {
                result.animal_moved_during_exit_ticks += 1;
            }
        }
        result.overlay_glanced_while_main_ran += seen.overlay_glanced_while_main_ran;
        result.main_ended_by_overlay += seen.main_ended_by_overlay;
        result.default_crossing_ticks += seen.default_crossing_ticks;
        result.gate_opened_events += seen.gate_opened_events;
        result.parallel_jobs += seen.parallel_jobs;
        result.whys.extend(seen.whys.iter().cloned());
        result.doings.extend(seen.doings.iter().cloned());
        result.ov_whys.extend(seen.ov_whys.iter().cloned());
        result.ov_doings.extend(seen.ov_doings.iter().cloned());
    }
    result
}
