use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use helm_course::{
    course::{
        CourseMetrics, CourseScenario, CourseStart, InputPlan, STEERING_PARAM, num_to_f32,
        reference_scenario, run_direct,
    },
    game,
    rules::{
        BASE_THRUST, CourseState, DRAG_RETENTION, Helm, Pilot, REFERENCE_MAX_TICKS,
        SETTLE_CONSECUTIVE_TICKS, SETTLE_TOLERANCE, Ship, TARGET_X,
    },
};
use thrum::prelude::*;
use thrum_playtest::{
    FailureKind, Runner, RunnerConfig, StopCondition, StopReason, TrialOutcome, TrialStatus,
};

fn worker_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_helm-course-worker"))
}

fn runner(worker_count: usize) -> Runner {
    Runner::new(RunnerConfig::new(worker_bin(), worker_count)).expect("valid runner config")
}

/// Find the first seed whose seeded random draw lands in the no-wind class.
fn find_no_wind_seed() -> u64 {
    for seed in 0..256 {
        let mut scenario = reference_scenario(seed);
        scenario.stop = StopCondition::ticks(1);
        let outcome = run_direct(&scenario).expect("direct run");
        if outcome.metrics.gust_accel == 0.0 {
            return seed;
        }
    }
    panic!("expected at least one no-wind seed in 0..256");
}

/// Hand calculation of the no-wind reference trajectory in binary32 arithmetic.
fn hand_calculate_no_wind_reference() -> (f32, f32, Option<u64>, bool) {
    let mut x = 0.0_f32;
    let mut v = 0.0_f32;
    let mut peak_x = 0.0_f32;
    let mut streak = 0_u32;
    let mut settling_tick = None;
    let mut crossed_by_12 = false;

    for tick in 1..=REFERENCE_MAX_TICKS {
        let steer = if tick <= 6 { 1.0_f32 } else { 0.0_f32 };
        v = v * DRAG_RETENTION + steer * BASE_THRUST;
        x += v;
        if x > peak_x {
            peak_x = x;
        }
        if tick <= 12 && x >= TARGET_X {
            crossed_by_12 = true;
        }
        if (x - TARGET_X).abs() <= SETTLE_TOLERANCE {
            streak += 1;
            if settling_tick.is_none() && streak >= SETTLE_CONSECUTIVE_TICKS {
                settling_tick = Some(tick + 1 - u64::from(SETTLE_CONSECUTIVE_TICKS));
            }
        } else {
            streak = 0;
        }
    }

    let overshoot = (peak_x - TARGET_X).max(0.0);
    (x, overshoot, settling_tick, crossed_by_12)
}

/// Step the SDK game directly without `CourseRunner` to cross-check worker results.
fn step_game_directly(
    seed: u64,
    start_x: f32,
    steering: f32,
    hold_right_ticks: u64,
    max_ticks: u64,
) -> (f32, u64, f32, Option<u64>) {
    let mut test_game = game()
        .test_setup()
        .seed(seed)
        .start()
        .expect("start test game");
    test_game
        .set_settings(Helm {
            steering: num(steering),
        })
        .expect("apply steering setting");

    let ship = test_game.character(Player::FIRST).expect("player ship");
    test_game
        .set(ship, Transform2d::at(num(start_x), Num::ZERO))
        .expect("set start x");
    test_game
        .set(
            ship,
            Ship {
                velocity_x: Num::ZERO,
            },
        )
        .expect("set start velocity");
    test_game
        .set_resource(CourseState {
            peak_x: num(start_x),
            ..CourseState::default()
        })
        .expect("set initial course state");

    let mut x_at_6 = 0.0_f32;
    for tick in 1..=max_ticks {
        if tick == 1 && hold_right_ticks > 0 {
            test_game.steer(Pilot::STEER, Num::ONE);
        } else if tick == hold_right_ticks + 1 {
            test_game.steer(Pilot::STEER, Num::ZERO);
        }
        test_game.step().expect("step tick");
        if tick == 6 {
            x_at_6 = num_to_f32(
                test_game
                    .get::<Transform2d>(ship)
                    .expect("ship transform")
                    .position
                    .x,
            );
        }
    }

    let state = test_game.resource::<CourseState>().expect("course state");
    let peak_x = num_to_f32(state.peak_x);
    let overshoot = (peak_x - TARGET_X).max(0.0);
    (x_at_6, test_game.digest(), overshoot, state.settling_tick)
}

#[test]
fn reference_no_wind_matches_hand_calculation_and_direct_steps() {
    let seed = find_no_wind_seed();
    let scenario = reference_scenario(seed);

    let batch = runner(1)
        .run_batch::<_, _, CourseMetrics>(std::slice::from_ref(&scenario))
        .expect("run worker batch");
    let worker_outcome = batch
        .get(&scenario)
        .expect("lookup scenario")
        .expect("scenario present")
        .status
        .outcome()
        .expect("completed outcome");

    let (expected_final_x, expected_overshoot, expected_settling, expected_crossed_12) =
        hand_calculate_no_wind_reference();
    assert!(
        expected_crossed_12,
        "hand calculation must cross x=1 by tick 12"
    );
    assert_eq!(expected_settling, Some(8));

    assert_eq!(worker_outcome.metrics.gust_accel, 0.0);
    assert!(worker_outcome.metrics.crossed_target_by_tick_12);
    assert!(worker_outcome.metrics.settled);
    assert_eq!(worker_outcome.metrics.settling_tick, expected_settling);
    assert!(
        (worker_outcome.metrics.overshoot - expected_overshoot).abs() <= 1e-6,
        "overshoot {} != expected {expected_overshoot}",
        worker_outcome.metrics.overshoot
    );
    assert!(
        (worker_outcome.metrics.final_x - expected_final_x).abs() <= 1e-6,
        "final_x {} != expected {expected_final_x}",
        worker_outcome.metrics.final_x
    );

    let (direct_x6, direct_digest, direct_overshoot, direct_settling) =
        step_game_directly(seed, 0.0, 1.0, 6, REFERENCE_MAX_TICKS);
    assert_eq!(worker_outcome.digest, direct_digest);
    assert_eq!(worker_outcome.metrics.x_at_tick_6, Some(direct_x6));
    assert_eq!(worker_outcome.metrics.overshoot, direct_overshoot);
    assert_eq!(worker_outcome.metrics.settling_tick, direct_settling);
}

#[test]
fn changed_start_and_changed_plan_match_direct_game_steps() {
    let seed = find_no_wind_seed();
    let reference = reference_scenario(seed);

    let mut shifted_start = reference.clone();
    shifted_start.start = CourseStart {
        x: 0.25,
        velocity_x: 0.0,
    };

    let mut short_steer = reference.clone();
    short_steer.input = InputPlan::steer_right_for(3);

    let scenarios = [
        reference.clone(),
        shifted_start.clone(),
        short_steer.clone(),
    ];
    let batch = runner(2)
        .run_batch::<_, _, CourseMetrics>(&scenarios)
        .expect("run batch");

    let ref_outcome = batch
        .get(&reference)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");
    let shifted_outcome = batch
        .get(&shifted_start)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");
    let short_outcome = batch
        .get(&short_steer)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");

    assert_ne!(
        shifted_outcome.metrics.x_at_tick_6,
        ref_outcome.metrics.x_at_tick_6
    );
    assert_ne!(
        short_outcome.metrics.x_at_tick_6,
        ref_outcome.metrics.x_at_tick_6
    );

    let (shifted_x6, shifted_digest, shifted_overshoot, shifted_settling) =
        step_game_directly(seed, 0.25, 1.0, 6, REFERENCE_MAX_TICKS);
    assert_eq!(shifted_outcome.metrics.x_at_tick_6, Some(shifted_x6));
    assert_eq!(shifted_outcome.digest, shifted_digest);
    assert_eq!(shifted_outcome.metrics.overshoot, shifted_overshoot);
    assert_eq!(shifted_outcome.metrics.settling_tick, shifted_settling);

    let (short_x6, short_digest, short_overshoot, short_settling) =
        step_game_directly(seed, 0.0, 1.0, 3, REFERENCE_MAX_TICKS);
    assert_eq!(short_outcome.metrics.x_at_tick_6, Some(short_x6));
    assert_eq!(short_outcome.digest, short_digest);
    assert_eq!(short_outcome.metrics.overshoot, short_overshoot);
    assert_eq!(short_outcome.metrics.settling_tick, short_settling);
}

#[test]
fn sixty_four_seeds_agree_across_orders_and_worker_counts() {
    let forward: Vec<CourseScenario> = (0..64).map(reference_scenario).collect();
    let reverse: Vec<CourseScenario> = forward.iter().rev().cloned().collect();

    let baseline = runner(1)
        .run_batch::<_, _, CourseMetrics>(&forward)
        .expect("1-worker forward");
    assert_eq!(baseline.outcome_count(), 64);
    assert_eq!(baseline.failure_count(), 0);

    for &(workers, reversed) in &[(2, false), (8, false), (1, true), (2, true), (8, true)] {
        let input = if reversed { &reverse } else { &forward };
        let batch = runner(workers)
            .run_batch::<_, _, CourseMetrics>(input)
            .expect("run batch");
        assert_eq!(batch.outcome_count(), 64);
        assert_eq!(batch.failure_count(), 0);

        for scenario in &forward {
            let expected = baseline
                .get(scenario)
                .expect("lookup")
                .expect("present")
                .status
                .outcome()
                .expect("outcome");
            let actual = batch
                .get(scenario)
                .expect("lookup")
                .expect("present")
                .status
                .outcome()
                .expect("outcome");
            assert_eq!(
                actual, expected,
                "seed {} diverged with workers={workers} reversed={reversed}",
                scenario.seed
            );
        }
    }

    let has_no_wind = baseline
        .outcomes()
        .any(|(_, outcome)| outcome.metrics.gust_accel == 0.0);
    let has_wind_settled = baseline
        .outcomes()
        .any(|(_, outcome)| outcome.metrics.gust_accel != 0.0 && outcome.metrics.settled);
    let has_never_settled = baseline
        .outcomes()
        .any(|(_, outcome)| outcome.metrics.gust_accel != 0.0 && !outcome.metrics.settled);
    assert!(has_no_wind, "expected at least one no-wind seed in 0..64");
    assert!(
        has_wind_settled,
        "expected at least one windy seed that settles in 0..64"
    );
    assert!(
        has_never_settled,
        "expected at least one windy seed that never settles in 0..64"
    );
}

#[test]
fn strong_gust_is_a_never_settled_outcome_not_an_infrastructure_failure() {
    let scenarios: Vec<CourseScenario> = (0..64).map(reference_scenario).collect();
    let batch = runner(2)
        .run_batch::<_, _, CourseMetrics>(&scenarios)
        .expect("run batch");

    let (_, never_settled) = batch
        .outcomes()
        .find(|(_, outcome)| !outcome.metrics.settled && outcome.metrics.gust_accel != 0.0)
        .expect("at least one never-settled gust outcome");

    assert_eq!(never_settled.ticks_run, REFERENCE_MAX_TICKS);
    assert_eq!(never_settled.stop_reason, StopReason::TickLimit);
    assert_eq!(never_settled.metrics.settling_tick, None);
    assert!(!never_settled.metrics.settled);
}

#[test]
fn killing_worker_mid_run_reports_infrastructure_failure_and_preserves_others() {
    let mut scenarios: Vec<CourseScenario> = (0..6).map(reference_scenario).collect();
    // Give scenario 2 enough ticks that the worker is actively stepping when killed mid-run.
    let victim_index = 2;
    scenarios[victim_index].stop = StopCondition::ticks(200_000);

    let clean_others: Vec<(usize, TrialOutcome<CourseMetrics>)> = scenarios
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != victim_index)
        .map(|(idx, scenario)| (idx, run_direct(scenario).expect("direct reference")))
        .collect();

    let killed_once = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&killed_once);
    let config = RunnerConfig::new(worker_bin(), 2).with_dispatch_observer(Arc::new(
        move |index, handle| {
            if index == victim_index && !flag.swap(true, Ordering::SeqCst) {
                drop(handle.kill());
            }
        },
    ));
    let batch = Runner::new(config)
        .expect("runner")
        .run_batch::<_, _, CourseMetrics>(&scenarios)
        .expect("run batch with killed worker");

    assert!(killed_once.load(Ordering::SeqCst));
    assert_eq!(batch.failure_count(), 1);
    assert_eq!(batch.outcome_count(), 5);

    let victim_result = &batch.as_slice()[victim_index];
    assert_eq!(victim_result.scenario, scenarios[victim_index]);
    assert!(victim_result.status.outcome().is_none());
    match &victim_result.status {
        TrialStatus::InfrastructureFailure(failure) => {
            assert_eq!(failure.kind, FailureKind::WorkerExited);
        }
        TrialStatus::Outcome(_) => panic!("expected infrastructure failure for killed worker"),
    }

    for (idx, expected) in clean_others {
        let actual = batch.as_slice()[idx]
            .status
            .outcome()
            .expect("surviving scenario should complete");
        assert_eq!(actual, &expected);
    }
}

#[test]
fn earlier_of_game_stop_and_tick_limit_ends_play_in_both_orders() {
    let seed = find_no_wind_seed();

    // No-wind reference finishes its 10-tick settling streak on tick 17 (ticks 8..=17).
    let mut game_stop_first = reference_scenario(seed);
    game_stop_first.stop = StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS);

    let mut tick_limit_first = reference_scenario(seed);
    tick_limit_first.stop = StopCondition::until_game_stop_or(12);

    let batch = runner(2)
        .run_batch::<_, _, CourseMetrics>(&[game_stop_first.clone(), tick_limit_first.clone()])
        .expect("run both stop orders");

    let stopped_by_game = batch
        .get(&game_stop_first)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");
    assert_eq!(stopped_by_game.stop_reason, StopReason::GameStop);
    assert_eq!(stopped_by_game.ticks_run, 17);
    assert!(stopped_by_game.metrics.settled);
    assert_eq!(stopped_by_game.metrics.settling_tick, Some(8));

    let stopped_by_limit = batch
        .get(&tick_limit_first)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");
    assert_eq!(stopped_by_limit.stop_reason, StopReason::TickLimit);
    assert_eq!(stopped_by_limit.ticks_run, 12);
    assert!(!stopped_by_limit.metrics.settled);
    assert_eq!(stopped_by_limit.metrics.settling_tick, None);
}

#[test]
fn changing_steering_without_rebuilding_changes_outcome_and_reproduces_digest() {
    let seed = find_no_wind_seed();
    let baseline = reference_scenario(seed);
    let stronger = reference_scenario(seed).with_parameter(STEERING_PARAM, 1.25_f64);

    let worker = runner(1);
    let first_batch = worker
        .run_batch::<_, _, CourseMetrics>(&[baseline.clone(), stronger.clone()])
        .expect("first batch");
    let repeat_batch = worker
        .run_batch::<_, _, CourseMetrics>(std::slice::from_ref(&stronger))
        .expect("repeat batch");

    let base_outcome = first_batch
        .get(&baseline)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");
    let strong_outcome = first_batch
        .get(&stronger)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");
    let repeat_outcome = repeat_batch
        .get(&stronger)
        .expect("lookup")
        .expect("present")
        .status
        .outcome()
        .expect("outcome");

    assert_ne!(strong_outcome.digest, base_outcome.digest);
    assert!(strong_outcome.metrics.final_x > base_outcome.metrics.final_x);
    assert!(strong_outcome.metrics.overshoot > base_outcome.metrics.overshoot);
    assert_eq!(repeat_outcome, strong_outcome);
}
