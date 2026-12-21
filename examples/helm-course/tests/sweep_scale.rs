use std::{collections::BTreeSet, path::PathBuf};

use helm_course::{
    course::{
        CourseMetrics, CourseStart, InputPlan, STEERING_PARAM, course_metric_specs, goal_missed,
    },
    rule_set_id,
    rules::REFERENCE_MAX_TICKS,
};
use thrum_playtest::{Runner, RunnerConfig, SettingValue, StopCondition, StopReason, SweepSpec};

fn worker_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_helm-course-worker"))
}

fn runner(worker_count: usize) -> Runner {
    Runner::new(RunnerConfig::new(worker_bin(), worker_count)).expect("valid runner config")
}

#[test]
#[ignore = "long: 2,100-trial sweep across three steering settings and 700 seeds to catch truncation beyond 1,000 trials"]
fn two_thousand_one_hundred_trial_sweep_accounts_for_every_request_and_tick() {
    let seeds: Vec<u64> = (0..700).collect();
    let settings = [
        SettingValue::new(STEERING_PARAM, 1.0_f64),
        SettingValue::new(STEERING_PARAM, 0.95_f64),
        SettingValue::new(STEERING_PARAM, 1.05_f64),
    ];
    let spec = SweepSpec::new(
        rule_set_id(),
        seeds.clone(),
        CourseStart::default(),
        InputPlan::reference(),
        StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS),
        settings[0].clone(),
        vec![settings[1].clone(), settings[2].clone()],
    );

    let batch = spec
        .run::<CourseMetrics>(&runner(8))
        .expect("run 2,100-trial sweep");
    let metrics = course_metric_specs();
    let report = batch.report(&metrics, goal_missed).expect("build report");

    assert_eq!(batch.arms.len(), 3);
    let mut sum_stop_ticks = 0_u64;
    let mut early_stops = 0_usize;
    let mut misses = 0_usize;

    for (arm, expected_setting) in batch.arms.iter().zip(&settings) {
        assert_eq!(&arm.setting, expected_setting);
        assert_eq!(arm.results.len(), 700);
        let mut seen_seeds = BTreeSet::new();
        for result in &arm.results {
            assert!(
                seen_seeds.insert(result.scenario.seed),
                "duplicate seed {} in arm {}",
                result.scenario.seed,
                arm.setting
            );
            let outcome = result
                .status
                .outcome()
                .expect("zero worker failures expected");
            sum_stop_ticks += outcome.ticks_run;
            if outcome.stop_reason == StopReason::GameStop
                && outcome.ticks_run < REFERENCE_MAX_TICKS
            {
                early_stops += 1;
            }
            if !outcome.metrics.settled {
                misses += 1;
            }
        }
        assert_eq!(seen_seeds.len(), 700);
    }

    assert!(early_stops > 0, "sweep must include early stops");
    assert!(misses > 0, "sweep must include missed goals");

    assert_eq!(report.accounting.requested, 2_100);
    assert_eq!(report.accounting.outcomes, 2_100);
    assert_eq!(report.accounting.infrastructure_failures, 0);
    assert_eq!(report.accounting.misses, misses);
    assert_eq!(report.accounting.completed_ticks, sum_stop_ticks);
    assert!(
        report.accounting.completed_ticks < 252_000,
        "expected completed ticks {} < 252,000 due to early stops",
        report.accounting.completed_ticks
    );
}
