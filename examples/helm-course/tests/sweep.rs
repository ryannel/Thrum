use std::path::PathBuf;

use helm_course::{
    course::{
        CourseMetrics, CourseStart, InputPlan, OVERSHOOT_METRIC, SETTLING_TICK_METRIC,
        STEERING_PARAM, course_metric_specs, goal_missed, reference_scenario,
        run_direct_with_trace,
    },
    rule_set_id,
    rules::REFERENCE_MAX_TICKS,
};
use thrum_playtest::{
    ComparisonRanking, FailureKind, InfrastructureFailure, PAIRED_T_METHOD, ParameterValue, Runner,
    RunnerConfig, SettingValue, StopCondition, StopReason, SweepSpec, TrialOutcome, TrialResult,
    TrialStatus, Uncertainty, UnrankedReason, build_sweep_report,
};

fn worker_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_helm-course-worker"))
}

fn runner(worker_count: usize) -> Runner {
    Runner::new(RunnerConfig::new(worker_bin(), worker_count)).expect("valid runner config")
}

fn steering_setting(value: f64) -> SettingValue {
    SettingValue::new(STEERING_PARAM, value)
}

fn synthetic_outcome(
    seed: u64,
    steering: f64,
    overshoot: f32,
    settling_tick: Option<u64>,
) -> TrialResult<CourseStart, InputPlan, CourseMetrics> {
    let scenario = reference_scenario(seed).with_parameter(STEERING_PARAM, steering);
    let settled = settling_tick.is_some();
    let ticks_run = settling_tick.map_or(REFERENCE_MAX_TICKS, |t| t + 9);
    TrialResult {
        scenario,
        status: TrialStatus::Outcome(TrialOutcome {
            digest: seed + 1,
            ticks_run,
            stop_reason: if settled {
                StopReason::GameStop
            } else {
                StopReason::TickLimit
            },
            metrics: CourseMetrics {
                final_x: 1.0 + overshoot,
                peak_x: 1.0 + overshoot,
                overshoot,
                settling_tick,
                settled,
                gust_accel: 0.0,
                x_at_tick_6: Some(0.5),
                crossed_target_by_tick_12: true,
            },
        }),
    }
}

fn synthetic_failure(
    seed: u64,
    steering: f64,
) -> TrialResult<CourseStart, InputPlan, CourseMetrics> {
    TrialResult {
        scenario: reference_scenario(seed).with_parameter(STEERING_PARAM, steering),
        status: TrialStatus::InfrastructureFailure(InfrastructureFailure {
            kind: FailureKind::WorkerExited,
            detail: "worker killed".to_owned(),
        }),
    }
}

#[test]
fn three_steering_values_over_200_seeds_report_distributions_and_comparisons() {
    let seeds: Vec<u64> = (0..200).collect();
    let spec = SweepSpec::new(
        rule_set_id(),
        seeds,
        CourseStart::default(),
        InputPlan::reference(),
        StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS),
        steering_setting(1.0),
        vec![steering_setting(0.95), steering_setting(1.05)],
    );

    let batch = spec.run::<CourseMetrics>(&runner(4)).expect("run sweep");
    let metrics = course_metric_specs();
    let report = batch.report(&metrics, goal_missed).expect("build report");

    assert_eq!(report.accounting.requested, 600);
    assert_eq!(report.accounting.outcomes, 600);
    assert_eq!(report.accounting.infrastructure_failures, 0);

    let expected_ticks: u64 = batch
        .arms
        .iter()
        .flat_map(|arm| arm.results.iter())
        .filter_map(|r| r.status.outcome().map(|o| o.ticks_run))
        .sum();
    assert_eq!(report.accounting.completed_ticks, expected_ticks);

    assert_eq!(report.settings.len(), 3);
    let expected_values = [1.0_f64, 0.95_f64, 1.05_f64];
    for (setting_report, expected_val) in report.settings.iter().zip(expected_values) {
        assert_eq!(setting_report.setting.name, STEERING_PARAM);
        assert_eq!(
            setting_report.setting.value,
            ParameterValue::Number(expected_val)
        );
        assert_eq!(setting_report.requested, 200);
        assert_eq!(setting_report.outcomes, 200);
        assert_eq!(setting_report.infrastructure_failures, 0);

        let overshoot = setting_report
            .metric(OVERSHOOT_METRIC)
            .expect("overshoot distribution");
        assert_eq!(overshoot.count, 200);
        let (min, med, p90, max) = (
            overshoot.min.expect("min"),
            overshoot.median.expect("median"),
            overshoot.p90.expect("p90"),
            overshoot.max.expect("max"),
        );
        assert!(min <= med && med <= p90 && p90 <= max);

        let settling = setting_report
            .metric(SETTLING_TICK_METRIC)
            .expect("settling distribution");
        assert_eq!(settling.count + setting_report.misses, 200);
        assert!(settling.count > 0, "expected settled runs in 200 seeds");
        assert!(
            setting_report.misses > 0,
            "expected missed-goal runs in 200 seeds"
        );
        let (smin, smed, sp90, smax) = (
            settling.min.expect("settling min"),
            settling.median.expect("settling median"),
            settling.p90.expect("settling p90"),
            settling.max.expect("settling max"),
        );
        assert!(smin <= smed && smed <= sp90 && sp90 <= smax);
    }

    assert_eq!(report.comparisons.len(), 2);
    for comparison in &report.comparisons {
        assert_eq!(comparison.baseline, steering_setting(1.0));
        let overshoot_cmp = comparison
            .metric(OVERSHOOT_METRIC)
            .expect("overshoot comparison");
        assert_eq!(overshoot_cmp.pair_count, 200);
        let mean = overshoot_cmp.mean_difference.expect("overshoot mean");
        match &overshoot_cmp.uncertainty {
            Uncertainty::Interval {
                method,
                lower,
                upper,
            } => {
                assert_eq!(method, PAIRED_T_METHOD);
                assert!(*lower <= mean && mean <= *upper);
            }
            Uncertainty::Insufficient { .. } => {
                panic!("expected interval for 200 overshoot pairs")
            }
        }

        let settling_cmp = comparison
            .metric(SETTLING_TICK_METRIC)
            .expect("settling comparison");
        assert!(settling_cmp.pair_count >= 2);
        let mean = settling_cmp.mean_difference.expect("settling mean");
        match &settling_cmp.uncertainty {
            Uncertainty::Interval {
                method,
                lower,
                upper,
            } => {
                assert_eq!(method, PAIRED_T_METHOD);
                assert!(*lower <= mean && mean <= *upper);
            }
            Uncertainty::Insufficient { .. } => {
                panic!("expected interval for settling pairs")
            }
        }
    }
}

#[test]
fn controls_read_by_game_match_supplied_plan_across_all_three_settings() {
    let settings = [1.0_f64, 0.95_f64, 1.05_f64];
    let plans = [InputPlan::reference(), InputPlan::steer_right_for(3)];
    let seeds = [0_u64, 1, 2, 3, 4, 5];

    for plan in &plans {
        for &seed in &seeds {
            let mut per_setting_reads: Vec<Vec<f32>> = Vec::with_capacity(settings.len());
            for &steering in &settings {
                let mut scenario =
                    reference_scenario(seed).with_parameter(STEERING_PARAM, steering);
                scenario.input = plan.clone();
                scenario.stop = StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS);

                let (outcome, frames) =
                    run_direct_with_trace(&scenario).expect("direct run with trace");
                assert_eq!(frames.len() as u64, outcome.ticks_run);

                let mut reads = Vec::with_capacity(frames.len());
                for frame in &frames {
                    let expected = plan.steer_at_tick(frame.tick);
                    assert_eq!(
                        frame.steer_read, expected,
                        "seed={seed} steering={steering} tick={} read {} != planned {expected}",
                        frame.tick, frame.steer_read
                    );
                    reads.push(frame.steer_read);
                }
                per_setting_reads.push(reads);
            }

            // Every setting receives the exact same planned controls over every shared tick,
            // even when one setting stops early.
            for other in &per_setting_reads[1..] {
                let shared = per_setting_reads[0].len().min(other.len());
                assert_eq!(&per_setting_reads[0][..shared], &other[..shared]);
            }
        }
    }

    // Explicitly check the 3-tick release plan reads +1.0 on ticks 1..=3 and 0.0 from tick 4 onward.
    let mut short_scenario = reference_scenario(0).with_parameter(STEERING_PARAM, 1.05_f64);
    short_scenario.input = InputPlan::steer_right_for(3);
    short_scenario.stop = StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS);
    let (_, frames) = run_direct_with_trace(&short_scenario).expect("3-tick trace");
    assert!(frames.len() >= 6);
    assert_eq!(frames[0].steer_read, 1.0);
    assert_eq!(frames[1].steer_read, 1.0);
    assert_eq!(frames[2].steer_read, 1.0);
    assert_eq!(frames[3].steer_read, 0.0);
    assert_eq!(frames[4].steer_read, 0.0);
}

#[test]
fn mixed_outcomes_table_matches_design_counts_pairs_and_unranked_settling() {
    let baseline_results = vec![
        synthetic_outcome(0, 1.0, 0.1, Some(10)), // Seed A
        synthetic_outcome(1, 1.0, 0.2, Some(20)), // Seed B
        synthetic_outcome(2, 1.0, 0.3, None),     // Seed C (miss)
        synthetic_outcome(3, 1.0, 0.8, Some(90)), // Seed D
    ];
    let candidate_results = vec![
        synthetic_outcome(0, 1.15, 0.2, None),     // Seed A (miss)
        synthetic_outcome(1, 1.15, 0.3, Some(21)), // Seed B
        synthetic_outcome(2, 1.15, 0.4, Some(50)), // Seed C
        synthetic_failure(3, 1.15),                // Seed D (worker killed)
    ];

    let metrics = course_metric_specs();
    let report = build_sweep_report(
        rule_set_id(),
        &[
            (steering_setting(1.0), baseline_results.as_slice()),
            (steering_setting(1.15), candidate_results.as_slice()),
        ],
        &metrics,
        goal_missed,
    )
    .expect("mixed sweep report");

    let base = &report.settings[0];
    let cand = &report.settings[1];
    assert_eq!(base.metric(OVERSHOOT_METRIC).expect("base ov").count, 4);
    assert_eq!(cand.metric(OVERSHOOT_METRIC).expect("cand ov").count, 3);
    assert_eq!(base.metric(SETTLING_TICK_METRIC).expect("base st").count, 3);
    assert_eq!(cand.metric(SETTLING_TICK_METRIC).expect("cand st").count, 2);
    assert_eq!(base.misses, 1);
    assert_eq!(cand.misses, 1);
    assert_eq!(base.infrastructure_failures, 0);
    assert_eq!(cand.infrastructure_failures, 1);

    let comparison = &report.comparisons[0];
    assert_eq!(comparison.baseline_misses, 1);
    assert_eq!(comparison.candidate_misses, 1);
    assert_eq!(comparison.baseline_infrastructure_failures, 0);
    assert_eq!(comparison.candidate_infrastructure_failures, 1);

    // Overshoot pairs A, B and C -> +0.1 with zero-width interval [+0.1, +0.1].
    let overshoot = comparison
        .metric(OVERSHOOT_METRIC)
        .expect("overshoot comparison");
    assert_eq!(overshoot.baseline_count, 4);
    assert_eq!(overshoot.candidate_count, 3);
    assert_eq!(overshoot.pair_count, 3);
    let ov_mean = overshoot.mean_difference.expect("overshoot mean");
    assert!((ov_mean - 0.1).abs() <= 1e-6, "overshoot mean {ov_mean}");
    match &overshoot.uncertainty {
        Uncertainty::Interval {
            method,
            lower,
            upper,
        } => {
            assert_eq!(method, PAIRED_T_METHOD);
            assert!((*lower - 0.1).abs() <= 1e-6, "lower {lower}");
            assert!((*upper - 0.1).abs() <= 1e-6, "upper {upper}");
            assert!(
                (upper - lower).abs() <= 1e-6,
                "expected zero-width interval"
            );
        }
        Uncertainty::Insufficient { .. } => panic!("expected interval for 3 overshoot pairs"),
    }

    // Settling pairs only B -> +1 tick, uncertainty marked insufficient, unranked.
    let settling = comparison
        .metric(SETTLING_TICK_METRIC)
        .expect("settling comparison");
    assert_eq!(settling.baseline_count, 3);
    assert_eq!(settling.candidate_count, 2);
    assert_eq!(settling.pair_count, 1);
    assert_eq!(settling.mean_difference, Some(1.0));
    assert_eq!(
        settling.uncertainty,
        Uncertainty::Insufficient {
            method: PAIRED_T_METHOD.to_owned(),
            required_pairs: 2,
            available_pairs: 1,
        }
    );
    assert_eq!(
        settling.ranking,
        ComparisonRanking::Unranked {
            reason: UnrankedReason::InsufficientPairs,
        }
    );

    let text = report.render_text();
    println!("{text}");
    assert!(text.contains("baseline_n=4, candidate_n=3, paired_n=3"));
    assert!(text.contains("baseline_n=3, candidate_n=2, paired_n=1"));
    assert!(text.contains("misses=1, worker_failures=1"));
    assert!(text.contains("unranked (insufficient pairs)"));
}

#[test]
fn impossible_course_counts_every_run_as_miss_with_zero_settling_pairs() {
    // Starting at x = -100 with 6 ticks of steering makes x = 1.0 unreachable for every seed.
    let spec = SweepSpec::new(
        rule_set_id(),
        (0..24).collect(),
        CourseStart {
            x: -100.0,
            velocity_x: 0.0,
        },
        InputPlan::reference(),
        StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS),
        steering_setting(1.0),
        vec![steering_setting(1.25)],
    );

    let batch = spec
        .run::<CourseMetrics>(&runner(2))
        .expect("run impossible");
    let metrics = course_metric_specs();
    let report = batch.report(&metrics, goal_missed).expect("report");

    assert_eq!(report.accounting.requested, 48);
    assert_eq!(report.accounting.outcomes, 48);
    assert_eq!(report.accounting.misses, 48);
    assert_eq!(report.accounting.infrastructure_failures, 0);

    for setting in &report.settings {
        assert_eq!(setting.misses, 24);
        let settling = setting.metric(SETTLING_TICK_METRIC).expect("settling");
        assert_eq!(settling.count, 0);
        assert_eq!(settling.min, None);
        assert_eq!(settling.median, None);
        assert_eq!(settling.p90, None);
        assert_eq!(settling.max, None);
    }

    let settling_cmp = report.comparisons[0]
        .metric(SETTLING_TICK_METRIC)
        .expect("settling comparison");
    assert_eq!(settling_cmp.pair_count, 0);
    assert_eq!(settling_cmp.mean_difference, None);
    assert_eq!(
        settling_cmp.uncertainty,
        Uncertainty::Insufficient {
            method: PAIRED_T_METHOD.to_owned(),
            required_pairs: 2,
            available_pairs: 0,
        }
    );
    assert_eq!(
        settling_cmp.ranking,
        ComparisonRanking::Unranked {
            reason: UnrankedReason::InsufficientPairs,
        }
    );
}

#[test]
fn identical_settings_and_zero_crossing_intervals_report_no_ranking() {
    // Identical settings on the real worker give zero difference and no ranking.
    let spec = SweepSpec::new(
        rule_set_id(),
        (0..32).collect(),
        CourseStart::default(),
        InputPlan::reference(),
        StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS),
        steering_setting(1.0),
        vec![steering_setting(1.0)],
    );
    let batch = spec
        .run::<CourseMetrics>(&runner(2))
        .expect("identical sweep");
    let metrics = course_metric_specs();
    let report = batch.report(&metrics, goal_missed).expect("report");

    let comparison = &report.comparisons[0];
    for metric_name in [OVERSHOOT_METRIC, SETTLING_TICK_METRIC] {
        let cmp = comparison.metric(metric_name).expect("metric");
        assert_eq!(cmp.mean_difference, Some(0.0));
        match &cmp.uncertainty {
            Uncertainty::Interval { lower, upper, .. } => {
                assert_eq!(*lower, 0.0);
                assert_eq!(*upper, 0.0);
            }
            Uncertainty::Insufficient { .. } => panic!("expected zero-width interval"),
        }
        assert_eq!(
            cmp.ranking,
            ComparisonRanking::Unranked {
                reason: UnrankedReason::IntervalIncludesZero,
            }
        );
    }

    // Zero-crossing interval with non-zero variance also reports no ranking.
    let base = vec![
        synthetic_outcome(0, 1.0, 0.2, Some(10)),
        synthetic_outcome(1, 1.0, 0.2, Some(10)),
        synthetic_outcome(2, 1.0, 0.2, Some(10)),
        synthetic_outcome(3, 1.0, 0.2, Some(10)),
    ];
    let cand = vec![
        synthetic_outcome(0, 1.05, 0.4, Some(14)),
        synthetic_outcome(1, 1.05, 0.0, Some(6)),
        synthetic_outcome(2, 1.05, 0.4, Some(14)),
        synthetic_outcome(3, 1.05, 0.0, Some(6)),
    ];
    let zero_cross_report = build_sweep_report(
        rule_set_id(),
        &[
            (steering_setting(1.0), base.as_slice()),
            (steering_setting(1.05), cand.as_slice()),
        ],
        &metrics,
        goal_missed,
    )
    .expect("zero crossing report");
    for metric_name in [OVERSHOOT_METRIC, SETTLING_TICK_METRIC] {
        let cmp = zero_cross_report.comparisons[0]
            .metric(metric_name)
            .expect("metric");
        match &cmp.uncertainty {
            Uncertainty::Interval { lower, upper, .. } => {
                assert!(
                    *lower < 0.0 && *upper > 0.0,
                    "expected zero-crossing interval"
                );
            }
            Uncertainty::Insufficient { .. } => panic!("expected interval"),
        }
        assert_eq!(
            cmp.ranking,
            ComparisonRanking::Unranked {
                reason: UnrankedReason::IntervalIncludesZero,
            }
        );
    }
}
