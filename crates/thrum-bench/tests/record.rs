//! CPU tests proving WP1.1's five properties of the benchmark record and grouped report.

use thrum_bench::{
    BenchmarkRecord, BenchmarkReport, DiagnosisProof, EditAttempt, EditKind, EditStages,
    FrameVerification, GroupKey, LoadLimit, LoopAction, LoopAttempt, MachineLoad,
    PresentationProof, ReloadStamps, RowKind, RunWarmth, StageName, StageSpan, partition_stages,
};

fn quiet_load() -> MachineLoad {
    MachineLoad {
        runnable_threads: 4.0,
        processors: 16,
        samples: 5,
        load_avg_1m: Some(2.5),
    }
}

fn busy_load() -> MachineLoad {
    MachineLoad {
        runnable_threads: 24.0,
        processors: 16,
        samples: 5,
        load_avg_1m: Some(18.0),
    }
}

fn cold_frame() -> FrameVerification {
    FrameVerification {
        adapter_backend: "Metal".to_owned(),
        fallback: false,
        session: 1,
        submission: 1,
        tick: 1,
        digest: "abc123".to_owned(),
        extent: [640, 480],
        png_sha256: "png-cold-1".to_owned(),
        pre_edit_session: None,
        host_restarted: None,
        pre_edit_submission: None,
        pre_edit_png_sha256: None,
        pre_edit_digest: None,
        assets_generation: Some(1),
        pre_edit_assets_generation: None,
        assets_manifest: Some("manifest-1".to_owned()),
        pre_edit_assets_manifest: None,
        compiled_units: Some(1),
    }
}

fn warm_frame(edit_kind: EditKind) -> FrameVerification {
    let (pre_digest, post_digest) = match edit_kind {
        EditKind::Rule | EditKind::Parameter => ("digest-before", "digest-after"),
        EditKind::Shader | EditKind::Material | EditKind::Asset | EditKind::None => {
            ("digest-same", "digest-same")
        }
    };
    let (pre_gen, post_gen, pre_manifest, post_manifest) = if edit_kind == EditKind::Asset {
        (
            Some(1),
            Some(2),
            Some("manifest-1".to_owned()),
            Some("manifest-2".to_owned()),
        )
    } else {
        (None, None, None, None)
    };
    FrameVerification {
        adapter_backend: "Metal".to_owned(),
        fallback: false,
        session: 1,
        submission: 5,
        tick: 12,
        digest: post_digest.to_owned(),
        extent: [640, 480],
        png_sha256: "png-after".to_owned(),
        pre_edit_session: Some(1),
        host_restarted: Some(false),
        pre_edit_submission: Some(4),
        pre_edit_png_sha256: Some("png-before".to_owned()),
        pre_edit_digest: Some(pre_digest.to_owned()),
        assets_generation: post_gen,
        pre_edit_assets_generation: pre_gen,
        assets_manifest: post_manifest,
        pre_edit_assets_manifest: pre_manifest,
        compiled_units: Some(u32::from(edit_kind == EditKind::Rule)),
    }
}

fn warm_stages(stamps: ReloadStamps) -> EditStages {
    EditStages::from_reload_stamps(
        stamps,
        "driver times outer start at completed save close; disk write is not separately stamped",
        "explicit MCP reload has no separate filesystem watcher stamp",
        "MCP picture does not stamp internal submission latency separately from outer total_ms",
    )
}

#[test]
fn completed_rows_and_failed_attempt_rejections() {
    let mut record = BenchmarkRecord::new("deadbeef", LoadLimit::default());

    let cold = EditAttempt {
        observation_id: "cold-1".to_owned(),
        warmth: RunWarmth::Cold,
        edit_kind: EditKind::None,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(18_420.5),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(EditStages::cold_unmeasured(
            "thrum new through thrum mcp start emits no inner stage stamps",
        )),
        reload_stamps: None,
        frame: Some(cold_frame()),
        status_flag: None,
        error: None,
    };
    assert!(record.record_edit_attempt(cold).is_ok());

    let stamps = ReloadStamps {
        cook_ms: 4.0,
        check_ms: 120.0,
        compile_ms: 150.0,
        handoff_ms: 12.0,
        step_total_ms: 170.0,
    };
    for edit_kind in [
        EditKind::Parameter,
        EditKind::Material,
        EditKind::Rule,
        EditKind::Shader,
        EditKind::Asset,
    ] {
        let attempt = EditAttempt {
            observation_id: format!("warm-{edit_kind:?}"),
            warmth: RunWarmth::Warm,
            edit_kind,
            device: "mac-metal".to_owned(),
            scene: "2d-starter".to_owned(),
            total_ms: Some(250.0),
            model_time_ms: None,
            person_time_ms: None,
            load: Some(quiet_load()),
            stages: Some(warm_stages(stamps)),
            reload_stamps: Some(stamps),
            frame: Some(warm_frame(edit_kind)),
            status_flag: None,
            error: None,
        };
        assert!(record.record_edit_attempt(attempt).is_ok(), "{edit_kind:?}");
    }
    assert_eq!(record.completed.len(), 6);
    assert_eq!(record.failed_attempts.len(), 0);

    // Rejections that must land in failed_attempts, never in completed:
    let missing_total = EditAttempt {
        observation_id: "fail-missing-total".to_owned(),
        warmth: RunWarmth::Warm,
        edit_kind: EditKind::Rule,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: None,
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(warm_stages(stamps)),
        reload_stamps: Some(stamps),
        frame: Some(warm_frame(EditKind::Rule)),
        status_flag: None,
        error: None,
    };
    assert!(record.record_edit_attempt(missing_total).is_err());

    let missing_frame = EditAttempt {
        observation_id: "fail-missing-frame".to_owned(),
        warmth: RunWarmth::Warm,
        edit_kind: EditKind::Shader,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(120.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(warm_stages(stamps)),
        reload_stamps: Some(stamps),
        frame: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_edit_attempt(missing_frame).is_err());

    let waiting_for_tab = EditAttempt {
        observation_id: "fail-waiting-tab".to_owned(),
        warmth: RunWarmth::Warm,
        edit_kind: EditKind::Parameter,
        device: "chrome-webgpu".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(90.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(warm_stages(stamps)),
        reload_stamps: Some(stamps),
        frame: Some(warm_frame(EditKind::Parameter)),
        status_flag: Some("waiting_for_tab".to_owned()),
        error: None,
    };
    assert!(record.record_edit_attempt(waiting_for_tab).is_err());

    let unconfirmed = EditAttempt {
        observation_id: "fail-unconfirmed".to_owned(),
        warmth: RunWarmth::Warm,
        edit_kind: EditKind::Rule,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(110.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(warm_stages(stamps)),
        reload_stamps: Some(stamps),
        frame: Some(warm_frame(EditKind::Rule)),
        status_flag: Some("unconfirmed".to_owned()),
        error: None,
    };
    assert!(record.record_edit_attempt(unconfirmed).is_err());

    assert_eq!(record.completed.len(), 6);
    assert_eq!(record.failed_attempts.len(), 4);
    let states: Vec<&str> = record
        .failed_attempts
        .iter()
        .map(|f| f.state.as_str())
        .collect();
    assert_eq!(
        states,
        [
            "missing_total_ms",
            "missing_frame_verification",
            "waiting_for_tab",
            "unconfirmed"
        ]
    );
}

#[test]
fn stage_partition_handles_overlap_gaps_and_not_measured_reasons() {
    // Synthetic overlapping spans: [0, 12] and [8, 20] overlap by 4 ms -> union is 20 ms,
    // leaving a 10 ms remainder inside total_ms = 30 ms without double-counting.
    let overlapping = EditStages {
        save: StageSpan::measured_interval(0.0, 12.0),
        seen_by_watcher: StageSpan::not_measured("no watcher stamp in synthetic overlap test"),
        compile: StageSpan::measured_interval(8.0, 20.0),
        cook: StageSpan::not_measured("no cook stamp in synthetic overlap test"),
        publish: StageSpan::not_measured("no publish stamp in synthetic overlap test"),
        first_changed_submission: StageSpan::not_measured("no submission stamp"),
    };
    let part = partition_stages(30.0, &overlapping).expect("overlapping spans partition");
    assert!((part.measured_covered_ms - 20.0).abs() < 1e-6);
    assert!((part.overlap_ms - 4.0).abs() < 1e-6);
    assert!((part.remainder_ms - 10.0).abs() < 1e-6);
    assert!((part.measured_covered_ms + part.remainder_ms - 30.0).abs() < 1e-6);

    // Synthetic spans with gaps: [0, 5] and [12, 18] inside total_ms = 25 ms ->
    // covered = 11 ms, overlap = 0 ms, remainder = 14 ms.
    let gapped = EditStages {
        save: StageSpan::measured_interval(0.0, 5.0),
        seen_by_watcher: StageSpan::not_measured("watcher unstamped"),
        compile: StageSpan::measured_interval(12.0, 18.0),
        cook: StageSpan::not_measured("cook unstamped"),
        publish: StageSpan::not_measured("publish unstamped"),
        first_changed_submission: StageSpan::not_measured("submission unstamped"),
    };
    let gap_part = partition_stages(25.0, &gapped).expect("gapped spans partition");
    assert!((gap_part.measured_covered_ms - 11.0).abs() < 1e-6);
    assert!((gap_part.overlap_ms - 0.0).abs() < 1e-6);
    assert!((gap_part.remainder_ms - 14.0).abs() < 1e-6);
    assert!((gap_part.measured_covered_ms + gap_part.remainder_ms - 25.0).abs() < 1e-6);

    // Unstamped stage is never zero and requires a non-empty reason.
    assert_eq!(gapped.get(StageName::Cook).measured_ms(), None);
    let missing_reason = EditStages {
        cook: StageSpan::not_measured("   "),
        ..gapped
    };
    assert!(partition_stages(25.0, &missing_reason).is_err());

    // Concurrent check_ms + compile_ms in ReloadStamps uses single wall-clock envelope.
    let concurrent = ReloadStamps {
        cook_ms: 10.0,
        check_ms: 90.0,
        compile_ms: 110.0,
        handoff_ms: 20.0,
        step_total_ms: 145.0,
    };
    assert!((concurrent.compile_envelope_ms() - 110.0).abs() < 1e-6);
    let from_stamps = warm_stages(concurrent);
    let stamp_part = partition_stages(200.0, &from_stamps).expect("reload stamp partition");
    assert!((stamp_part.measured_covered_ms - 140.0).abs() < 1e-6);
    assert!((stamp_part.remainder_ms - 60.0).abs() < 1e-6);
}

#[test]
fn engine_model_and_person_times_are_three_separate_columns() {
    let mut record = BenchmarkRecord::new("deadbeef", LoadLimit::default());
    let scripted = EditAttempt {
        observation_id: "scripted-1".to_owned(),
        warmth: RunWarmth::Cold,
        edit_kind: EditKind::None,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(1000.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(EditStages::cold_unmeasured("cold start unstamped")),
        reload_stamps: None,
        frame: Some(cold_frame()),
        status_flag: None,
        error: None,
    };
    record
        .record_edit_attempt(scripted)
        .expect("scripted cold row");
    let row = &record.completed[0];
    assert!((row.times.engine_wait_ms - 1000.0).abs() < 1e-6);
    assert_eq!(row.times.model_time_ms, None);
    assert_eq!(row.times.person_time_ms, None);

    let agent_driven = EditAttempt {
        observation_id: "agent-1".to_owned(),
        warmth: RunWarmth::Cold,
        edit_kind: EditKind::None,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(1200.0),
        model_time_ms: Some(4500.0),
        person_time_ms: Some(300.0),
        load: Some(quiet_load()),
        stages: Some(EditStages::cold_unmeasured("cold start unstamped")),
        reload_stamps: None,
        frame: Some(cold_frame()),
        status_flag: None,
        error: None,
    };
    record
        .record_edit_attempt(agent_driven)
        .expect("agent row with three time columns");
    let row = &record.completed[1];
    assert!((row.times.engine_wait_ms - 1200.0).abs() < 1e-6);
    assert_eq!(row.times.model_time_ms, Some(4500.0));
    assert_eq!(row.times.person_time_ms, Some(300.0));
}

#[test]
fn surrounding_loop_rows_are_distinct_and_validate_diagnosis_and_recovery() {
    let mut record = BenchmarkRecord::new("deadbeef", LoadLimit::default());

    let experiment = LoopAttempt {
        observation_id: "exp-1".to_owned(),
        action: LoopAction::Experiment,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(85.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: None,
        diagnosis: None,
        presentation: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(experiment).is_ok());

    let comparison = LoopAttempt {
        observation_id: "cmp-1".to_owned(),
        action: LoopAction::Comparison,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(92.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: None,
        diagnosis: None,
        presentation: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(comparison).is_ok());

    // Bare diagnosis refusal lacking file/line or cause must be rejected.
    let bare_no_location = LoopAttempt {
        observation_id: "diag-bare-1".to_owned(),
        action: LoopAction::Diagnosis,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(40.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: None,
        diagnosis: Some(DiagnosisProof {
            cause: "compile failed".to_owned(),
            file: String::new(),
            line: 0,
            column: None,
            error_code: None,
            prior_tick: 12,
            post_tick: 12,
            prior_digest: "d1".to_owned(),
            post_digest: "d1".to_owned(),
        }),
        presentation: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(bare_no_location).is_err());

    let bare_no_cause = LoopAttempt {
        observation_id: "diag-bare-2".to_owned(),
        action: LoopAction::Diagnosis,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(40.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: None,
        diagnosis: Some(DiagnosisProof {
            cause: "   ".to_owned(),
            file: "assets/tint.wgsl".to_owned(),
            line: 2,
            column: Some(11),
            error_code: Some("T0617".to_owned()),
            prior_tick: 12,
            post_tick: 12,
            prior_digest: "d1".to_owned(),
            post_digest: "d1".to_owned(),
        }),
        presentation: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(bare_no_cause).is_err());

    // Valid diagnosis with both cause and source location (file and line) and intact world.
    let good_diagnosis = LoopAttempt {
        observation_id: "diag-1".to_owned(),
        action: LoopAction::Diagnosis,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(42.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: None,
        diagnosis: Some(DiagnosisProof {
            cause: "expected identifier".to_owned(),
            file: "assets/tint.wgsl".to_owned(),
            line: 2,
            column: Some(11),
            error_code: Some("T0617".to_owned()),
            prior_tick: 12,
            post_tick: 12,
            prior_digest: "d1".to_owned(),
            post_digest: "d1".to_owned(),
        }),
        presentation: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(good_diagnosis).is_ok());

    // Recovery requires verified changed submitted frame on the kept session.
    let recovery = LoopAttempt {
        observation_id: "rec-1".to_owned(),
        action: LoopAction::Recovery,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(75.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: Some(warm_frame(EditKind::Shader)),
        diagnosis: None,
        presentation: None,
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(recovery).is_ok());

    let presentation = LoopAttempt {
        observation_id: "pres-1".to_owned(),
        action: LoopAction::Presentation,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(3200.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        frame: None,
        diagnosis: None,
        presentation: Some(PresentationProof {
            export_target: "mac".to_owned(),
            record_path: "export/mac/.thrum-export.json".to_owned(),
            bundle_bytes: 1_048_576,
            release: true,
        }),
        status_flag: None,
        error: None,
    };
    assert!(record.record_loop_attempt(presentation).is_ok());

    assert_eq!(record.completed.len(), 5);
    assert_eq!(record.failed_attempts.len(), 2);
    for row in &record.completed {
        assert!(matches!(row.kind, RowKind::Loop { .. }));
    }
}

#[test]
fn report_groups_distributions_separately_and_marks_unjudged_under_load() {
    let mut record = BenchmarkRecord::new("deadbeef", LoadLimit::default());
    let stamps = ReloadStamps {
        cook_ms: 2.0,
        check_ms: 20.0,
        compile_ms: 30.0,
        handoff_ms: 8.0,
        step_total_ms: 45.0,
    };

    // Group 1: warm rule on mac-metal / 2d-starter (3 observations: 2 quiet, 1 busy + 1 failed)
    for (idx, (ms, load)) in [
        (100.0, quiet_load()),
        (200.0, busy_load()),
        (150.0, quiet_load()),
    ]
    .into_iter()
    .enumerate()
    {
        record
            .record_edit_attempt(EditAttempt {
                observation_id: format!("mac-rule-{idx}"),
                warmth: RunWarmth::Warm,
                edit_kind: EditKind::Rule,
                device: "mac-metal".to_owned(),
                scene: "2d-starter".to_owned(),
                total_ms: Some(ms),
                model_time_ms: None,
                person_time_ms: None,
                load: Some(load),
                stages: Some(warm_stages(stamps)),
                reload_stamps: Some(stamps),
                frame: Some(warm_frame(EditKind::Rule)),
                status_flag: None,
                error: None,
            })
            .expect("valid mac rule");
    }
    drop(record.record_edit_attempt(EditAttempt {
        observation_id: "mac-rule-fail".to_owned(),
        warmth: RunWarmth::Warm,
        edit_kind: EditKind::Rule,
        device: "mac-metal".to_owned(),
        scene: "2d-starter".to_owned(),
        total_ms: Some(120.0),
        model_time_ms: None,
        person_time_ms: None,
        load: Some(quiet_load()),
        stages: Some(warm_stages(stamps)),
        reload_stamps: Some(stamps),
        frame: Some(warm_frame(EditKind::Rule)),
        status_flag: Some("unconfirmed".to_owned()),
        error: None,
    }));

    // Group 2: same edit_kind, different device (chrome-webgpu) -> must not pool with mac-metal.
    record
        .record_edit_attempt(EditAttempt {
            observation_id: "chrome-rule-0".to_owned(),
            warmth: RunWarmth::Warm,
            edit_kind: EditKind::Rule,
            device: "chrome-webgpu".to_owned(),
            scene: "2d-starter".to_owned(),
            total_ms: Some(500.0),
            model_time_ms: None,
            person_time_ms: None,
            load: Some(busy_load()),
            stages: Some(warm_stages(stamps)),
            reload_stamps: Some(stamps),
            frame: Some(warm_frame(EditKind::Rule)),
            status_flag: None,
            error: None,
        })
        .expect("valid chrome rule");

    // Group 3: cold start on mac-metal / 2d-starter -> must not pool with warm.
    record
        .record_edit_attempt(EditAttempt {
            observation_id: "mac-cold-0".to_owned(),
            warmth: RunWarmth::Cold,
            edit_kind: EditKind::None,
            device: "mac-metal".to_owned(),
            scene: "2d-starter".to_owned(),
            total_ms: Some(9000.0),
            model_time_ms: None,
            person_time_ms: None,
            load: Some(quiet_load()),
            stages: Some(EditStages::cold_unmeasured("cold unstamped")),
            reload_stamps: None,
            frame: Some(cold_frame()),
            status_flag: None,
            error: None,
        })
        .expect("valid mac cold");

    // Group 4: warm rule on mac-metal / other-scene -> must not pool across scenes.
    record
        .record_edit_attempt(EditAttempt {
            observation_id: "mac-other-scene-0".to_owned(),
            warmth: RunWarmth::Warm,
            edit_kind: EditKind::Rule,
            device: "mac-metal".to_owned(),
            scene: "other-scene".to_owned(),
            total_ms: Some(333.0),
            model_time_ms: None,
            person_time_ms: None,
            load: Some(quiet_load()),
            stages: Some(warm_stages(stamps)),
            reload_stamps: Some(stamps),
            frame: Some(warm_frame(EditKind::Rule)),
            status_flag: None,
            error: None,
        })
        .expect("valid other scene");

    // Group 5: loop action on mac-metal / 2d-starter -> must not pool with edits.
    record
        .record_loop_attempt(LoopAttempt {
            observation_id: "mac-exp-0".to_owned(),
            action: LoopAction::Experiment,
            device: "mac-metal".to_owned(),
            scene: "2d-starter".to_owned(),
            total_ms: Some(77.0),
            model_time_ms: None,
            person_time_ms: None,
            load: Some(quiet_load()),
            frame: None,
            diagnosis: None,
            presentation: None,
            status_flag: None,
            error: None,
        })
        .expect("valid loop experiment");

    let report = BenchmarkReport::from_record(&record);
    assert_eq!(report.groups.len(), 5);
    assert_eq!(report.total_completed, 7);
    assert_eq!(report.total_failed, 1);

    let mac_rule = report
        .group(&GroupKey::Edit {
            warmth: RunWarmth::Warm,
            edit_kind: EditKind::Rule,
            device: "mac-metal".to_owned(),
            scene: "2d-starter".to_owned(),
        })
        .expect("mac rule group");
    assert_eq!(mac_rule.completed_count, 3);
    assert_eq!(mac_rule.failed_count, 1);
    assert_eq!(mac_rule.median_ms, Some(150.0));
    assert_eq!(mac_rule.tail_ms, Some(200.0));
    assert_eq!(mac_rule.unjudged_observations, vec!["mac-rule-1"]);
    assert_eq!(mac_rule.unjudged_count, 1);
    assert!(!mac_rule.group_unjudged);

    let chrome_rule = report
        .group(&GroupKey::Edit {
            warmth: RunWarmth::Warm,
            edit_kind: EditKind::Rule,
            device: "chrome-webgpu".to_owned(),
            scene: "2d-starter".to_owned(),
        })
        .expect("chrome rule group");
    assert_eq!(chrome_rule.completed_count, 1);
    assert_eq!(chrome_rule.failed_count, 0);
    assert_eq!(chrome_rule.median_ms, Some(500.0));
    assert_eq!(chrome_rule.unjudged_observations, vec!["chrome-rule-0"]);
    assert!(chrome_rule.group_unjudged);
}
