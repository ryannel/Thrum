use std::{collections::BTreeSet, path::PathBuf};

use helm_course::{
    course::{
        CompactCourseMetrics, CourseMetrics, CourseStart, InputPlan, STEERING_PARAM, goal_missed,
        miss_severity, run_direct, run_direct_with_trace,
    },
    rule_set_id,
    rules::REFERENCE_MAX_TICKS,
};
use thrum_playtest::{
    CompactTrialStatus, Runner, RunnerConfig, SettingValue, StopCondition, SweepSpec, TraceRole,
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

#[test]
fn compact_results_stay_within_256_bytes_and_only_selected_runs_keep_full_traces() {
    let settings = [
        steering_setting(1.0),
        steering_setting(0.95),
        steering_setting(1.05),
    ];
    let spec = SweepSpec::new(
        rule_set_id(),
        (0..64).collect(),
        CourseStart::default(),
        InputPlan::reference(),
        StopCondition::until_game_stop_or(REFERENCE_MAX_TICKS),
        settings[0].clone(),
        vec![settings[1].clone(), settings[2].clone()],
    );

    let batch = spec.run::<CourseMetrics>(&runner(4)).expect("run sweep");
    let selected = batch.select_traces(
        |m: &CourseMetrics| Some(f64::from(m.overshoot)),
        goal_missed,
        miss_severity,
    );

    let storage = batch
        .to_storage(
            &selected,
            |m| CompactCourseMetrics::from(m),
            |scenario| run_direct_with_trace(scenario).map(|(_, frames)| frames),
        )
        .expect("build sweep storage");

    // One compact result per trial, at most 256 bytes each, identifying seed and steering setting.
    assert_eq!(storage.compact_results.len(), 3 * 64);
    for compact in &storage.compact_results {
        assert_eq!(compact.setting.name, STEERING_PARAM);
        assert!(settings.contains(&compact.setting));
        let encoded_bytes = compact.serialized_bytes().expect("serialize compact");
        assert!(
            encoded_bytes <= 256,
            "compact result for seed {} ({}) was {encoded_bytes} bytes (> 256)",
            compact.seed,
            compact.setting
        );
        assert!(
            size_of_val(compact) <= 256,
            "in-memory CompactTrialResult exceeded 256 bytes"
        );
    }

    // Only the median run, worst missed goal, and farthest outlier per setting have full traces.
    assert_ne!(storage.traces.len(), 0);
    assert!(storage.traces.len() <= 3 * settings.len());

    let mut traced_keys: BTreeSet<(usize, u64)> = BTreeSet::new();
    for (setting_index, setting) in settings.iter().enumerate() {
        let setting_traces: Vec<_> = storage.traces_for_setting(setting).collect();
        assert!(
            !setting_traces.is_empty() && setting_traces.len() <= 3,
            "setting {setting} had {} traces",
            setting_traces.len()
        );

        let mut roles_seen = BTreeSet::new();
        for trace in setting_traces {
            assert_ne!(trace.roles.len(), 0);
            for &role in &trace.roles {
                roles_seen.insert(role);
            }
            traced_keys.insert((setting_index, trace.scenario.seed));

            // Every full trace replays to the original digest.
            let replayed = run_direct(&trace.scenario).expect("replay traced scenario");
            assert_eq!(replayed.digest, trace.digest);
            assert_eq!(replayed.ticks_run, trace.ticks_run);
            assert_eq!(replayed.stop_reason, trace.stop_reason);
            assert_eq!(trace.frames.len() as u64, trace.ticks_run);
            assert_eq!(
                trace.frames.last().expect("at least one frame").digest,
                trace.digest
            );
        }

        assert!(roles_seen.contains(&TraceRole::Median));
        assert!(roles_seen.contains(&TraceRole::FarthestOutlier));
        assert!(
            roles_seen.contains(&TraceRole::WorstMissedGoal),
            "expected a missed goal in 64 seeds for {setting}"
        );
    }

    // Verify non-traced compact results are genuinely absent from `storage.traces` and still reconstructible.
    let mut checked_compact_only = 0_usize;
    for (setting_index, setting) in settings.iter().enumerate() {
        for compact in storage
            .compact_results
            .iter()
            .filter(|c| &c.setting == setting)
        {
            if !traced_keys.contains(&(setting_index, compact.seed)) {
                assert!(
                    storage
                        .traces_for_setting(setting)
                        .all(|t| t.scenario.seed != compact.seed)
                );
                if checked_compact_only < 3 {
                    let scenario = storage.reconstruct_scenario(compact);
                    let replayed = run_direct(&scenario).expect("replay compact scenario");
                    match compact.status {
                        CompactTrialStatus::Outcome { digest, .. } => {
                            assert_eq!(replayed.digest, digest);
                        }
                        CompactTrialStatus::Failed { .. } => panic!("unexpected failure"),
                    }
                    checked_compact_only += 1;
                }
            }
        }
    }
    assert_eq!(checked_compact_only, 3);
}
