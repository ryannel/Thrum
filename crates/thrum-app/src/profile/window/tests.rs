use super::*;
use crate::profile::declare;

/// A completed frame with no GPU timing, for tests across the crate.
pub(crate) fn sample(order: u64) -> FrameSample {
    use thrum_render::synthetic::{CullMode, CullingReason, CullingSelection};
    FrameSample {
        output: thrum_render::runtime::FrameOutput::native([64, 64]),
        native_segment: None,
        command_recording: None,
        display_phase: 1.0,
        observation: Duration::ZERO,
        presentation_lead: Duration::ZERO,
        clock_interpolating: false,
        tick_due_time: None,
        platform_target: None,
        lead_status: None,
        tick: order,
        submission_order: order,
        history_identity: [0; 2],
        jitter_phase: None,
        render_extent: [64; 2],
        governor: None,
        completed_ticks: 1,
        queued_ticks: 0,
        tick_cpu: Duration::from_micros(order),
        extract_cpu: Duration::ZERO,
        visual_age_ticks: 0,
        presentation_alpha: 1.0,
        upload_cpu: Duration::ZERO,
        view_update_ns: 0,
        encode_cpu: Duration::ZERO,
        wall: Duration::ZERO,
        render_cpu: Duration::ZERO,
        surface_wait: Duration::ZERO,
        world_threaded: false,
        gpu_pass_ns: None,
        gpu_present_ns: None,
        gpu_contribution_ns: None,
        surface_presented: true,
        surface_fault: None,
        timing_fault: false,
        timing_requested: true,
        culling_mode: CullMode::Direct,
        shadow_selection: thrum_render::synthetic::ShadowSelection::default(),
        ambient_occlusion: AmbientOcclusionSelection::default(),
        culling_selection: CullingSelection {
            requested: CullMode::Direct,
            resolved: CullMode::Direct,
            reason: CullingReason::RequestedDirect,
        },
        camera_culling: None,
        sprites: None,
        interface: None,
        uploaded_rows: 0,
        uploaded_bytes: 0,
        moving: 0,
        dropped_presentation: 0,
        dropped_light_references: 0,
        clamped_light_channels: 0,
        clamped_shadow_casters: 0,
        visual_revision: None,
    }
}

#[test]
fn coarse_active_ticks_are_not_reported_as_an_idle_world() {
    let mut window = ProfileWindow::new();
    window.configure(true, 1, 1);
    let mut frame = sample(1);
    frame.tick_cpu = Duration::ZERO;
    window.push(&frame, Duration::ZERO);
    assert_eq!(
        window.rows(Duration::ZERO, 1, 1, true)[3].1,
        "below timer resolution"
    );

    frame.completed_ticks = 0;
    for order in 2..=121 {
        frame.submission_order = order;
        window.push(&frame, Duration::ZERO);
    }
    assert_eq!(
        window.rows(Duration::ZERO, 121, 121, true)[3].1,
        "no world tick in window"
    );

    window.configure(true, 2, 122);
    frame.submission_order = 122;
    frame.tick_cpu = Duration::from_micros(100);
    window.push(&frame, Duration::ZERO);
    assert_eq!(window.rows(Duration::ZERO, 1, 1, true)[3].1, "0.100 ms");
}

#[test]
fn late_completions_roll_the_bounded_window_and_every_unavailable_reason_replaces_numbers() {
    let mut window = ProfileWindow::new();
    window.configure(true, 1, 5);
    window.push(&sample(4), Duration::ZERO);
    assert!(window.samples.is_empty());
    for order in 5..=900 {
        window.push(&sample(order), Duration::from_secs(1));
    }
    assert_eq!(window.samples.len(), CAPACITY);
    assert_eq!(window.samples.front().unwrap().submission_order, 781);
    let rows = window.rows(Duration::from_secs(1), 950, 900, true);
    assert_eq!(
        rows.iter()
            .find(|(name, _)| name == "World tick")
            .unwrap()
            .1,
        "0.841 ms"
    );
    assert!(
        rows.iter()
            .any(|(_, text)| text == "device has no timestamp queries")
    );
    let mut fault = sample(901);
    fault.timing_fault = true;
    window.push(&fault, Duration::from_secs(1));
    assert!(
        window
            .rows(Duration::from_secs(1), 950, 900, true)
            .iter()
            .any(|(_, text)| text == "timing batch faulted")
    );
    fault.timing_requested = false;
    window.push(&fault, Duration::from_secs(1));
    assert!(
        window
            .rows(Duration::from_secs(1), 950, 900, true)
            .iter()
            .any(|(_, text)| text == "GPU time not requested")
    );
    assert!(
        window
            .rows(Duration::from_secs(4), 950, 900, true)
            .iter()
            .any(|(_, text)| text == "no recent completed frame")
    );
    window.configure(false, 1, 902);
    assert!(window.samples.is_empty());
    window.configure(true, 2, 902);
    assert!(
        window
            .rows(Duration::from_secs(4), 950, 900, true)
            .iter()
            .any(|(_, text)| text == "waiting for completed frames")
    );
    window.push(&sample(901), Duration::from_secs(4));
    assert!(window.samples.is_empty());
}

#[test]
fn median_uses_both_centre_values_and_ignores_nonfinite_values() {
    assert_eq!(
        median([3.0, 1.0, 2.0, 4.0, f64::NAN].into_iter()),
        Some(2.5)
    );
    assert_eq!(median(std::iter::empty()), None);
}

#[test]
fn browser_zero_means_below_the_observed_step() {
    assert_eq!(browser_step(&[0.0, 0.1, 0.3]), 0.1);
    assert!(format_ms(Some(0.0), Some(0.1)).starts_with("< 0.1 ms"));
    assert_eq!(format_ms(Some(0.0), None), "below timer resolution");
}

#[test]
fn transitions_clear_samples_and_refresh_immediately_then_at_four_hz() {
    let mut controls = Controls::new();
    declare(&mut controls).unwrap();
    let mut window = ProfileWindow::new();
    window.configure(true, 1, 5);
    window.callback(Duration::ZERO);
    window.callback(Duration::from_millis(10));
    window.publish(&mut controls, Duration::ZERO, 2, 1, false);
    let revision = controls.revision();
    window.publish(&mut controls, Duration::from_millis(249), 3, 2, false);
    assert_eq!(controls.revision(), revision);
    window.publish(&mut controls, Duration::from_millis(250), 3, 2, false);
    assert!(controls.revision() > revision);
    window.configure(false, 1, 5);
    assert!(window.intervals.is_empty());
    assert_eq!(
        window.rows(Duration::ZERO, 2, 1, false)[2].1,
        "profiler off"
    );
    assert!(
        window
            .rows(Duration::ZERO, 2, 1, false)
            .iter()
            .any(|(_, value)| value == "profiler off")
    );
    window.names.push("retired device pass".into());
    window.configure(true, 2, 10);
    assert_eq!(window.names, Vec::<String>::new());
    assert!(window.samples.is_empty());
    assert!(window.newest.is_none());
}

#[test]
fn ambient_occlusion_row_follows_encode_and_names_method_radius_and_fallback() {
    let row = |window: &ProfileWindow, now| {
        let rows = window.rows(now, 2, 1, true);
        let encode = rows
            .iter()
            .position(|(n, _)| n == "Encode + submit")
            .unwrap();
        assert_eq!(rows[encode + 1].0, "Ambient occlusion");
        assert!(rows[encode + 2].0.starts_with("GPU "));
        assert_eq!(encode, 6, "existing row indices are preserved");
        rows[encode + 1].1.clone()
    };
    let mut window = ProfileWindow::new();
    assert_eq!(row(&window, Duration::ZERO), "profiler off");
    window.configure(true, 1, 1);
    assert_eq!(row(&window, Duration::ZERO), "waiting for completed frames");
    window.push(&sample(1), Duration::ZERO);
    assert_eq!(row(&window, Duration::ZERO), "off");

    let traced = AmbientOcclusionRequest::Radius {
        metres: 0.75,
        preferred: AmbientOcclusionMethod::Traced,
    };
    let mut frame = sample(2);
    frame.ambient_occlusion = AmbientOcclusionSelection {
        requested: traced,
        radius: Some(0.75),
        method: Some(AmbientOcclusionMethod::ScreenSpace),
        fallback: Some(RayStructureSelection::MissingRayQuery),
    };
    window.push(&frame, Duration::ZERO);
    assert_eq!(
        row(&window, Duration::ZERO),
        "ray-traced -> screen-space, 0.75 m (no ray queries on this device)"
    );
    frame.submission_order = 3;
    frame.ambient_occlusion.method = Some(AmbientOcclusionMethod::Traced);
    frame.ambient_occlusion.fallback = None;
    window.push(&frame, Duration::ZERO);
    assert_eq!(row(&window, Duration::ZERO), "ray-traced, 0.75 m");
    assert_eq!(
        row(&window, Duration::from_secs(4)),
        "ray-traced, 0.75 m (no recent completed frame)"
    );
    window.configure(false, 1, 4);
    frame.submission_order = 4;
    frame.ambient_occlusion.method = Some(AmbientOcclusionMethod::ScreenSpace);
    frame.ambient_occlusion.requested = AmbientOcclusionRequest::Radius {
        metres: 0.5,
        preferred: AmbientOcclusionMethod::ScreenSpace,
    };
    frame.ambient_occlusion.radius = Some(0.5);
    assert!(!window.push(&frame, Duration::ZERO));
    assert_eq!(
        row(&window, Duration::ZERO),
        "screen-space, 0.50 m (profiler off)"
    );

    // With the profiler off from the start, the rows publish once before any frame completes
    // and once more when the first completed frame names the method.
    let mut controls = Controls::new();
    declare(&mut controls).unwrap();
    let mut window = ProfileWindow::new();
    window.publish(&mut controls, Duration::ZERO, 0, 0, false);
    let revision = controls.revision();
    window.publish(&mut controls, Duration::from_secs(1), 0, 0, false);
    assert_eq!(
        controls.revision(),
        revision,
        "an unchanged off table is not republished"
    );
    assert!(!window.push(&frame, Duration::from_secs(1)));
    window.publish(&mut controls, Duration::from_secs(1), 0, 0, false);
    assert!(controls.revision() > revision);
    assert_eq!(
        row(&window, Duration::ZERO),
        "screen-space, 0.50 m (profiler off)"
    );
    let revision = controls.revision();
    window.publish(&mut controls, Duration::from_secs(2), 0, 0, false);
    assert_eq!(controls.revision(), revision);
}

fn recorded_pass(
    name: &str,
    category: thrum_render::timing::TimingCategory,
    begin_ms: f64,
    end_ms: f64,
    owners: thrum_render::timing::PassOwners,
) -> (
    thrum_render::timing::PassTiming,
    thrum_render::timing::PassEndpoints,
    thrum_render::timing::PassOwners,
) {
    let begin = begin_ms * 1e6;
    let end = end_ms * 1e6;
    (
        thrum_render::timing::PassTiming {
            name: std::sync::Arc::from(name),
            category,
            nanoseconds: end - begin,
        },
        thrum_render::timing::PassEndpoints { begin, end },
        owners,
    )
}

fn build_timings(
    submission: u64,
    span_ms: Option<f64>,
    entries: Vec<(
        thrum_render::timing::PassTiming,
        thrum_render::timing::PassEndpoints,
        thrum_render::timing::PassOwners,
    )>,
) -> thrum_render::timing::SceneGpuTimings {
    let mut passes = Vec::with_capacity(entries.len());
    let mut endpoints = Vec::with_capacity(entries.len());
    let mut owners = Vec::with_capacity(entries.len());
    for (pass, ep, owner) in entries {
        passes.push(pass);
        endpoints.push(ep);
        owners.push(owner);
    }
    thrum_render::timing::SceneGpuTimings::from_recorded(
        thrum_render::timing::RecordedSceneTimings {
            frame: Some(thrum_render::timing::TimingFrame {
                device_generation: 1,
                submission_order: submission,
            }),
            passes,
            endpoints,
            owners,
            timed_pass_span: span_ms.map(|ms| ms * 1e6),
            ..Default::default()
        },
    )
}

#[test]
fn system_cost_rows_nested_example_and_fused_draw_reconcile_on_mac_and_chrome() {
    use crate::profile::attribute_submission;
    use thrum_render::timing::{PassOwners, TimingCategory};

    let base_entries = vec![
        recorded_pass(
            "atmosphere sky",
            TimingCategory::AtmosphereSky,
            0.0,
            6.0,
            PassOwners::system("sky"),
        ),
        recorded_pass(
            "atmosphere nested",
            TimingCategory::AtmosphereAerial,
            1.0,
            3.0,
            PassOwners::system("sky"),
        ),
        recorded_pass(
            "water surface",
            TimingCategory::Effects,
            4.0,
            9.0,
            PassOwners::system("water"),
        ),
    ];
    let timings_gap = build_timings(1, Some(10.0), base_entries.clone());
    let breakdown_gap = attribute_submission(&timings_gap).expect("valid attribution");
    assert_eq!(breakdown_gap.span_ns, 10.0e6);
    assert_eq!(breakdown_gap.exclusive_ns("sky"), 4.0e6);
    assert_eq!(breakdown_gap.exclusive_ns("water"), 3.0e6);
    assert_eq!(breakdown_gap.shared_ns(&["sky", "water"]), 2.0e6);
    assert_eq!(breakdown_gap.uncovered_ns, 1.0e6);
    assert_eq!(breakdown_gap.unassigned_ns, 0.0);
    assert_eq!(breakdown_gap.total_ns(), 10.0e6);

    let mut frame_gap = sample(1);
    frame_gap.tick_cpu = Duration::from_millis(2);
    frame_gap.encode_cpu = Duration::from_millis(3);
    frame_gap.gpu_pass_ns = Some(timings_gap);

    for web in [false, true] {
        let mut window = ProfileWindow::new();
        window.configure(true, 1, 1);
        assert!(window.push(&frame_gap, Duration::ZERO));
        let rows = window.rows(Duration::ZERO, 1, 1, web);
        let row = |label: &str| {
            rows.iter()
                .find(|(name, _)| name == label)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(row("World tick"), Some("2.000 ms"));
        assert_eq!(row("Encode + submit"), Some("3.000 ms"));
        assert!(row("GPU span").unwrap().starts_with("10.000 ms"));
        assert!(row("GPU system sky").unwrap().starts_with("4.000 ms"));
        assert!(row("GPU system water").unwrap().starts_with("3.000 ms"));
        assert!(
            row("GPU shared sky + water")
                .unwrap()
                .starts_with("2.000 ms")
        );
        assert!(row("GPU uncovered").unwrap().starts_with("1.000 ms"));
        assert_eq!(row("GPU unassigned"), None);
        // Inclusive pass durations stay intact for drill-down.
        assert!(row("GPU atmosphere sky").unwrap().starts_with("6.000 ms"));
        assert!(
            row("GPU atmosphere nested")
                .unwrap()
                .starts_with("2.000 ms")
        );
        assert!(row("GPU water surface").unwrap().starts_with("5.000 ms"));
    }

    // Add fused ground + plants draw in [9, 10) to the same submission.
    let mut fused_entries = base_entries;
    fused_entries.push(recorded_pass(
        "synthetic forward opaque",
        TimingCategory::Forward,
        9.0,
        10.0,
        PassOwners::of(["ground", "plants"]),
    ));
    let timings_fused = build_timings(2, Some(10.0), fused_entries);
    let breakdown_fused = attribute_submission(&timings_fused).expect("valid attribution");
    assert_eq!(breakdown_fused.exclusive_ns("sky"), 4.0e6);
    assert_eq!(breakdown_fused.exclusive_ns("water"), 3.0e6);
    assert_eq!(breakdown_fused.shared_ns(&["sky", "water"]), 2.0e6);
    assert_eq!(breakdown_fused.shared_ns(&["ground", "plants"]), 1.0e6);
    assert_eq!(breakdown_fused.uncovered_ns, 0.0);
    assert_eq!(breakdown_fused.unassigned_ns, 0.0);
    assert_eq!(breakdown_fused.total_ns(), 10.0e6);

    let mut frame_fused = sample(2);
    frame_fused.gpu_pass_ns = Some(timings_fused);
    for web in [false, true] {
        let mut window = ProfileWindow::new();
        window.configure(true, 1, 1);
        assert!(window.push(&frame_fused, Duration::ZERO));
        let rows = window.rows(Duration::ZERO, 1, 1, web);
        let row = |label: &str| {
            rows.iter()
                .find(|(name, _)| name == label)
                .map(|(_, value)| value.as_str())
        };
        assert!(row("GPU system sky").unwrap().starts_with("4.000 ms"));
        assert!(row("GPU system water").unwrap().starts_with("3.000 ms"));
        assert!(
            row("GPU shared sky + water")
                .unwrap()
                .starts_with("2.000 ms")
        );
        assert!(
            row("GPU shared ground + plants")
                .unwrap()
                .starts_with("1.000 ms")
        );
        assert_eq!(row("GPU uncovered"), None, "gap replaced by fused draw");
        assert!(
            row("GPU synthetic forward opaque")
                .unwrap()
                .starts_with("1.000 ms")
        );
    }
}

struct SeamMember {
    system: &'static str,
    draws_fused: bool,
    secondary: bool,
}

impl thrum_render::contribution::SceneContribution for SeamMember {
    fn passes(&self) -> thrum_render::contribution::ContributionPasses {
        thrum_render::contribution::ContributionPasses::default()
    }
    fn secondary_views_enabled(&self) -> bool {
        self.secondary
    }
    fn rebuild(
        &mut self,
        _surface: &thrum_render::contribution::SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        Ok(())
    }
    fn encode_upload(
        &mut self,
        _encoder: &mut wgpu::CommandEncoder,
        _frame: &thrum_render::contribution::ContributionFrame,
    ) {
    }
    fn pass_owners(
        &self,
        pass: thrum_render::timing::ContributedPass,
    ) -> thrum_render::timing::PassOwners {
        match pass {
            thrum_render::timing::ContributedPass::Effect(_) if !self.draws_fused => {
                thrum_render::timing::PassOwners::system(self.system)
            }
            _ if self.draws_fused => thrum_render::timing::PassOwners::system(self.system),
            _ => thrum_render::timing::PassOwners::none(),
        }
    }
}

fn assert_scene_contributions_seam() {
    use crate::profile::attribute_submission;
    use thrum_render::contribution::{SceneContribution as _, SceneContributions};
    use thrum_render::timing::{ContributedPass, PassOwners, TimingCategory};

    let list = SceneContributions::new(vec![
        Box::new(SeamMember {
            system: "ground",
            draws_fused: true,
            secondary: true,
        }),
        Box::new(SeamMember {
            system: "plants",
            draws_fused: true,
            secondary: false,
        }),
        Box::new(SeamMember {
            system: "water",
            draws_fused: false,
            secondary: false,
        }),
    ]);
    let opaque_owners = list.pass_owners(ContributedPass::Opaque);
    let secondary_owners = list.pass_owners(ContributedPass::SecondaryOpaque);
    let seam_timings = build_timings(
        10,
        Some(6.0),
        vec![
            recorded_pass(
                "synthetic forward opaque",
                TimingCategory::Forward,
                0.0,
                2.0,
                opaque_owners,
            ),
            recorded_pass(
                "secondary 0 opaque",
                TimingCategory::SecondaryViews,
                2.0,
                5.0,
                secondary_owners,
            ),
            recorded_pass(
                "effect 0: water spectrum",
                TimingCategory::Effects,
                5.0,
                6.0,
                PassOwners::system("water"),
            ),
        ],
    );
    let seam_breakdown = attribute_submission(&seam_timings).expect("valid seam attribution");
    assert_eq!(seam_breakdown.shared_ns(&["ground", "plants"]), 2.0e6);
    assert_eq!(seam_breakdown.exclusive_ns("ground"), 3.0e6);
    assert_eq!(seam_breakdown.exclusive_ns("water"), 1.0e6);
    assert_eq!(seam_breakdown.unassigned_ns, 0.0);
    assert_eq!(seam_breakdown.uncovered_ns, 0.0);
}

#[test]
fn system_cost_rows_lone_fused_draw_adjacent_passes_and_missing_states() {
    use crate::profile::{SystemCostUnavailable, attribute_frame_sample, attribute_submission};
    use std::sync::Arc;
    use thrum_render::timing::{
        PassEndpoints, PassOwners, PassTiming, RecordedSceneTimings, SceneGpuTimings,
        TimingCategory, TimingFrame,
    };

    // Lone fused draw counts once in full as shared time for its participants.
    let lone_fused = build_timings(
        1,
        Some(5.0),
        vec![recorded_pass(
            "synthetic forward opaque",
            TimingCategory::Forward,
            0.0,
            5.0,
            PassOwners::of(["ground", "plants"]),
        )],
    );
    let breakdown = attribute_submission(&lone_fused).expect("valid lone fused");
    assert_eq!(breakdown.exclusive.len(), 0);
    assert_eq!(breakdown.shared.len(), 1);
    assert_eq!(breakdown.shared_ns(&["ground", "plants"]), 5.0e6);
    assert_eq!(breakdown.uncovered_ns, 0.0);

    // Adjacent passes share no time.
    let adjacent = build_timings(
        2,
        Some(10.0),
        vec![
            recorded_pass(
                "atmosphere sky",
                TimingCategory::AtmosphereSky,
                0.0,
                4.0,
                PassOwners::system("sky"),
            ),
            recorded_pass(
                "water surface",
                TimingCategory::Effects,
                4.0,
                10.0,
                PassOwners::system("water"),
            ),
        ],
    );
    let breakdown = attribute_submission(&adjacent).expect("valid adjacent");
    assert_eq!(breakdown.shared.len(), 0);
    assert_eq!(breakdown.exclusive_ns("sky"), 4.0e6);
    assert_eq!(breakdown.exclusive_ns("water"), 6.0e6);
    assert_eq!(breakdown.uncovered_ns, 0.0);

    // Unknown ownership, not run, cleared and unmeasured passes stay distinct without zero durations.
    let mixed_states = SceneGpuTimings::from_recorded(RecordedSceneTimings {
        frame: Some(TimingFrame {
            device_generation: 1,
            submission_order: 3,
        }),
        passes: vec![PassTiming {
            name: Arc::from("custom opaque"),
            category: TimingCategory::Forward,
            nanoseconds: 3.0e6,
        }],
        endpoints: vec![PassEndpoints {
            begin: 0.0,
            end: 3.0e6,
        }],
        owners: vec![PassOwners::unknown()],
        timed_pass_span: Some(4.0e6),
        not_run: vec![Arc::from("effect 0: skipped")],
        cleared: vec![Arc::from("synthetic Sun shadow near")],
        unmeasured: vec![Arc::from("contribution upload")],
    });
    let breakdown = attribute_submission(&mixed_states).expect("valid with unknown");
    assert_eq!(breakdown.exclusive.len(), 0);
    assert_eq!(breakdown.shared.len(), 0);
    assert_eq!(breakdown.unassigned_ns, 3.0e6);
    assert_eq!(breakdown.uncovered_ns, 1.0e6);

    let mut frame_mixed = sample(3);
    frame_mixed.gpu_pass_ns = Some(mixed_states.clone());
    let mut window = ProfileWindow::new();
    window.configure(true, 1, 1);
    window.push(&frame_mixed, Duration::ZERO);
    let rows = window.rows(Duration::ZERO, 1, 1, false);
    let row = |label: &str| {
        rows.iter()
            .find(|(name, _)| name == label)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(row("GPU unassigned"), Some("3.000 ms"));
    assert_eq!(row("GPU uncovered"), Some("1.000 ms"));
    assert_eq!(row("GPU custom opaque"), Some("3.000 ms"));
    assert_eq!(row("GPU effect 0: skipped"), Some("not run"));
    assert_eq!(
        row("GPU synthetic Sun shadow near"),
        Some("cleared (no draws)")
    );
    assert_eq!(
        row("GPU contribution upload"),
        Some("unmeasured (not timestamped)")
    );

    // Missing endpoints, missing span and invalid endpoints are marked unavailable, never reconstructed.
    let no_endpoints = SceneGpuTimings::from_recorded(RecordedSceneTimings {
        passes: vec![PassTiming {
            name: Arc::from("atmosphere sky"),
            category: TimingCategory::AtmosphereSky,
            nanoseconds: 4.0e6,
        }],
        timed_pass_span: Some(4.0e6),
        ..Default::default()
    });
    assert_eq!(
        attribute_submission(&no_endpoints),
        Err(SystemCostUnavailable::MissingEndpointsOrOwners)
    );

    let no_span = build_timings(
        4,
        None,
        vec![recorded_pass(
            "atmosphere sky",
            TimingCategory::AtmosphereSky,
            0.0,
            4.0,
            PassOwners::system("sky"),
        )],
    );
    assert_eq!(
        attribute_submission(&no_span),
        Err(SystemCostUnavailable::MissingSpan)
    );

    let inverted = SceneGpuTimings::from_recorded(RecordedSceneTimings {
        passes: vec![PassTiming {
            name: Arc::from("atmosphere sky"),
            category: TimingCategory::AtmosphereSky,
            nanoseconds: 4.0e6,
        }],
        endpoints: vec![PassEndpoints {
            begin: 5.0e6,
            end: 2.0e6,
        }],
        owners: vec![PassOwners::system("sky")],
        timed_pass_span: Some(6.0e6),
        ..Default::default()
    });
    assert_eq!(
        attribute_submission(&inverted),
        Err(SystemCostUnavailable::InvalidEndpoints)
    );

    // Absent, faulted and not-requested batches report distinct unavailable reasons and implement Error.
    let absent = sample(5);
    let err = attribute_frame_sample(&absent).expect_err("absent timing");
    assert_eq!(err, SystemCostUnavailable::Unsupported);
    let dyn_err: &dyn std::error::Error = &err;
    assert_eq!(dyn_err.to_string(), err.reason());

    // An optional bucket (uncovered) present in only 1 of 3 frames has median 0 and is omitted
    // rather than rendered as "below timer resolution".
    let mut majority_window = ProfileWindow::new();
    majority_window.configure(true, 1, 1);
    let mut gap_frame = sample(1);
    gap_frame.gpu_pass_ns = Some(mixed_states);
    let mut full_frame_2 = sample(2);
    full_frame_2.gpu_pass_ns = Some(adjacent.clone());
    let mut full_frame_3 = sample(3);
    full_frame_3.gpu_pass_ns = Some(adjacent);
    majority_window.push(&gap_frame, Duration::ZERO);
    majority_window.push(&full_frame_2, Duration::ZERO);
    majority_window.push(&full_frame_3, Duration::ZERO);
    let majority_rows = majority_window.rows(Duration::ZERO, 3, 3, false);
    assert!(
        !majority_rows
            .iter()
            .any(|(name, _)| name == "GPU uncovered" || name == "GPU unassigned"),
        "zero-median optional buckets are omitted rather than shown as below timer resolution"
    );

    // End-to-end seam from thrum-render's SceneContributions pass_owners into attribute_submission
    // (fused ground + plants, opt-out secondary, and effect-only water returning PassOwners::none).
    assert_scene_contributions_seam();

    let mut faulted = sample(6);
    faulted.timing_fault = true;
    assert_eq!(
        attribute_frame_sample(&faulted),
        Err(SystemCostUnavailable::MissingTiming)
    );
    let mut unrequested = sample(7);
    unrequested.timing_requested = false;
    assert_eq!(
        attribute_frame_sample(&unrequested),
        Err(SystemCostUnavailable::NotRequested)
    );

    // Disabled profiler performs no attribution collection.
    let mut off_window = ProfileWindow::new();
    assert!(!off_window.push(&frame_mixed, Duration::ZERO));
    assert_eq!(off_window.breakdowns.len(), 0);
    assert_eq!(off_window.cost_scratch.retained_bytes(), 0);
    assert_eq!(
        off_window
            .rows(Duration::ZERO, 1, 1, false)
            .iter()
            .find(|(name, _)| name == "GPU system costs")
            .map(|(_, value)| value.as_str()),
        Some("profiler off")
    );
}

#[test]
fn system_cost_rows_measures_processing_time_and_retained_bytes_on_and_off() {
    use std::time::Instant;
    use thrum_render::timing::{PassOwners, TimingCategory};

    let systems = ["sky", "water", "ground", "plants", "renderer"];
    let mut entries = Vec::with_capacity(32);
    for i in 0..32u32 {
        let begin = f64::from(i) * 0.25;
        let end = begin + 0.4;
        let owners = if i % 4 == 0 {
            PassOwners::of([
                systems[(i as usize) % systems.len()],
                systems[(i as usize + 1) % systems.len()],
            ])
        } else {
            PassOwners::system(systems[(i as usize) % systems.len()])
        };
        entries.push(recorded_pass(
            &format!("pass_{i:02}"),
            TimingCategory::Forward,
            begin,
            end,
            owners,
        ));
    }
    let timings = build_timings(1, Some(8.5), entries);
    let mut batches = Vec::with_capacity(200);
    for order in 1..=200u64 {
        let mut frame = sample(order);
        frame.gpu_pass_ns = Some(timings.clone());
        batches.push(frame);
    }

    let mut off = ProfileWindow::new();
    let off_start = Instant::now();
    for frame in &batches {
        assert!(!off.push(frame, Duration::from_millis(16)));
    }
    let off_elapsed = off_start.elapsed();
    let off_retained = off.cost_scratch.retained_bytes();
    assert_eq!(
        off_retained, 0,
        "disabled profiler retains zero attribution scratch"
    );
    assert_eq!(off.breakdowns.len(), 0);

    let mut on = ProfileWindow::new();
    on.configure(true, 1, 1);
    let on_start = Instant::now();
    let mut retained_after_10 = 0;
    for (idx, frame) in batches.iter().enumerate() {
        assert!(on.push(frame, Duration::from_millis(16)));
        if idx == 9 {
            retained_after_10 = on.cost_scratch.retained_bytes();
        }
    }
    let on_elapsed = on_start.elapsed();
    let on_retained = on.cost_scratch.retained_bytes();
    assert!(on_retained > 0);
    assert_eq!(
        retained_after_10, on_retained,
        "O(p) scratch storage is reused without growth across identical batches"
    );
    assert_eq!(on.breakdowns.len(), CAPACITY);
    println!(
        "WP9_MEASUREMENT batches=200 passes=32 off_us={} on_us={} off_scratch_bytes={} on_scratch_bytes={} window_breakdowns={}",
        off_elapsed.as_micros(),
        on_elapsed.as_micros(),
        off_retained,
        on_retained,
        on.breakdowns.len(),
    );
}
