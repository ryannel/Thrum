use super::{FrameError, RenderOutcome, drain_wait, ensure_running, frame_failure};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn only_gpu_failures_with_a_device_loss_signal_become_recovery() {
    assert!(matches!(
        frame_failure(FrameError::NativeCommandBuffer { generation: 7 }, false),
        RenderOutcome::DeviceLost
    ));
    for error in [
        FrameError::World("authority failure".into()),
        FrameError::Scene("scene failure".into()),
        FrameError::InvalidState("stale source"),
    ] {
        assert!(matches!(
            frame_failure(error, true),
            RenderOutcome::Frame(Err(_))
        ));
    }
    assert!(matches!(
        frame_failure(
            FrameError::gpu(
                "validation",
                thrum_render::error::RenderError::InvalidLighting
            ),
            false
        ),
        RenderOutcome::Frame(Err(_))
    ));
    assert!(matches!(
        frame_failure(FrameError::DeviceLost("lost".into()), false),
        RenderOutcome::DeviceLost
    ));
}

#[test]
fn shutdown_gate_refuses_work_without_a_gpu_or_world_operation() {
    let stopped = AtomicBool::new(false);
    ensure_running(&stopped).unwrap();
    stopped.store(true, Ordering::Release);
    assert!(matches!(
        ensure_running(&stopped),
        Err(FrameError::InvalidState(_))
    ));
}

#[test]
fn final_wait_reports_observed_loss_but_preserves_genuine_wait_failures() {
    assert!(!drain_wait(Ok(wgpu::PollStatus::QueueEmpty), false).unwrap());
    assert!(drain_wait(Ok(wgpu::PollStatus::QueueEmpty), true).unwrap());
    assert!(drain_wait(Err(wgpu::PollError::Timeout), true).unwrap());
    assert!(drain_wait(Err(wgpu::PollError::Timeout), false).is_err());
    assert!(drain_wait(Err(wgpu::PollError::WrongSubmissionIndex(2, 1)), true).is_err());
}

#[test]
fn tick_work_before_slot_wait_with_and_without_a_free_slot_before_deadline() {
    use super::{FrameSample, SlotWaitHost, wait_for_frame_slot};
    use std::{cell::RefCell, time::Duration};

    struct Host<'a> {
        calls: &'a RefCell<Vec<&'static str>>,
        free_on_poll: bool,
        free: bool,
    }

    impl SlotWaitHost for Host<'_> {
        fn ask_tick_stage(&mut self) -> Result<(), FrameError> {
            self.calls.borrow_mut().push("ask");
            Ok(())
        }

        fn has_free_slot(&self) -> bool {
            self.free
        }

        fn poll_completed(&mut self) -> Result<Option<FrameSample>, FrameError> {
            self.calls.borrow_mut().push("poll");
            self.free = self.free_on_poll;
            Ok(None)
        }
    }

    for (free_on_poll, expected) in [
        (true, &["ask", "poll"][..]),
        (false, &["ask", "poll", "sleep"][..]),
    ] {
        let calls = RefCell::new(Vec::new());
        let mut host = Host {
            calls: &calls,
            free_on_poll,
            free: false,
        };
        let mut remaining = Duration::from_micros(250);
        let stopped = AtomicBool::new(false);
        wait_for_frame_slot(
            &mut host,
            &mut [None],
            &stopped,
            || std::mem::take(&mut remaining),
            |_| calls.borrow_mut().push("sleep"),
        )
        .unwrap();
        assert_eq!(calls.borrow().as_slice(), expected);
        assert_eq!(host.free, free_on_poll);
    }
}

#[test]
fn frame_admission_refuses_expired_and_served_fixed_rate_targets() {
    use super::{SurfaceStatus, TargetLeadStatus, frame_admission};
    use crate::app::refresh_account::{Account, Place};

    let mut account = Account::default();
    account.set_fixed_rate(true);
    account.callback(0.125, 0.125);
    assert!(matches!(
        frame_admission(true, account.begin(0.125, 0.125), TargetLeadStatus::Late),
        Some(SurfaceStatus::DisplayTargetExpired)
    ));
    account.complete(Place::EncodeSubmit, None);

    account.callback(0.25, 0.125);
    assert!(frame_admission(true, account.begin(0.25, 0.20), TargetLeadStatus::Future).is_none());
    // A timely admission can still serve the next interval after encoding.
    account.present(0.26, 4);
    account.complete(Place::EncodeSubmit, Some((0.26, 4)));
    account.callback(0.375, 0.125);
    assert!(matches!(
        frame_admission(true, account.begin(0.375, 0.27), TargetLeadStatus::Future),
        Some(SurfaceStatus::DisplayIntervalServed)
    ));
    assert!(frame_admission(false, true, TargetLeadStatus::Late).is_none());
}

#[test]
fn frame_admission_recovers_during_sustained_late_callbacks() {
    use super::{SurfaceStatus, TargetLeadStatus, display_target_lead, frame_admission};
    use crate::app::{
        refresh_account::{Account, Place},
        retire_display_target,
    };

    let period = 1.0 / 120.0;
    // Dispatch delays in seconds from exit flythrough callbacks 1911–1916.
    let delays = [115e-6, 118e-6, 191e-6, 529e-6, 132e-6, 121e-6];
    let mut account = Account::default();
    account.set_fixed_rate(true);
    let mut target = 1.0;
    for (index, delay) in (1..=2_546_u32).zip(delays.into_iter().cycle()) {
        account.callback(target, period);
        let arrived = if index % 2 == 1 {
            target + delay
        } else {
            // Dispatch happened during the previous render. Its reply lets
            // this request enter the worker after that render's present.
            target + 0.0012
        };
        let admission = account.admit(target, arrived, Some(period));
        assert_eq!(admission.target.to_bits(), (target + period).to_bits());
        assert_eq!(
            display_target_lead(target, arrived).status,
            TargetLeadStatus::Late
        );
        let checked = arrived + 0.0004;
        let refusal = frame_admission(
            true,
            admission.interval_served,
            display_target_lead(admission.target, checked).status,
        );
        let call = if index % 2 == 1 {
            assert!(refusal.is_none());
            // This render finishes late into the interval the next callback
            // would project. That callback must retire without a second call.
            let call = (admission.target + 0.001, u64::from(index));
            account.present(call.0, call.1);
            Some(call)
        } else {
            assert!(matches!(
                refusal,
                Some(SurfaceStatus::DisplayIntervalServed)
            ));
            None
        };
        account.complete(Place::EncodeSubmit, call);
        let mut pending = true;
        retire_display_target(&mut pending, u64::from(index) + 1, u64::from(index));
        assert!(pending);
        retire_display_target(&mut pending, u64::from(index), u64::from(index));
        assert!(!pending);
        target += period;
    }
    account.callback(target, period);
    account.finish();
    assert_eq!(
        account.counts(),
        "refresh opportunities=2547; served=1273; excess_present_records=0; display_link=0; late_request=1; frame_slot=0; drawable=0; encode_submit=1273"
    );
}

#[test]
fn frame_admission_projects_only_the_latest_late_fixed_rate_callback() {
    use crate::app::refresh_account::{Account, Place};

    let mut account = Account::default();
    account.set_fixed_rate(true);
    account.callback(1.0, 0.125);
    account.callback(1.125, 0.125);
    for (target, arrived, period) in [
        (1.0_f64, 1.025, Some(0.125)),
        (1.125, 1.1, Some(0.125)),
        (1.125, 1.25, Some(0.125)),
        (1.125, 1.126, None),
    ] {
        assert_eq!(
            account.admit(target, arrived, period).target.to_bits(),
            target.to_bits()
        );
        account.complete(Place::EncodeSubmit, None);
    }
}

#[test]
fn numbered_window_admission_retired_target_submits_work_posted_by_its_tick_on_metal() {
    use super::{FrameHost, FrameWorld, SceneSource, SurfaceProfile, advance_retired_target};
    use crate::sky::StillWorld;
    use std::{sync::Arc, time::Duration};
    use thrum_core::sim::{WorldAdvance, WorldPublication};
    use thrum_render::{
        contribution::{
            ContributionFrame, ContributionPasses, EffectGraph, SceneContribution, SceneDrawStage,
            SceneSurface, TickPass,
        },
        extract::{ExtractReport, RenderExtractor, SourceTick},
        runtime::{FrameConfig, SceneFrame},
        synthetic::{FrameLighting, SyntheticLight, SyntheticScene, SyntheticView},
    };

    struct TickWorld {
        world: StillWorld,
        pending: Arc<AtomicBool>,
    }

    impl FrameWorld for TickWorld {
        type Page = SourceTick;

        fn source(&self) -> SourceTick {
            self.world.source()
        }

        fn tick_duration(&self) -> Duration {
            self.world.tick_duration()
        }

        fn has_current_page(&self) -> bool {
            true
        }

        fn is_threaded(&self) -> bool {
            false
        }

        fn advance(&mut self, now: Duration) -> Result<WorldAdvance, FrameError> {
            let update = self.world.advance(now)?;
            if update.completed_ticks != 0 {
                self.pending.store(true, Ordering::Relaxed);
            }
            Ok(update)
        }

        fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
            self.world.publication()
        }

        fn presentation_alpha_at(&self, _: Duration) -> f32 {
            1.0
        }

        fn display_phase_at(&self, _: Duration) -> f32 {
            1.0
        }

        fn is_interpolating(&self) -> bool {
            false
        }

        fn tick_due_time(&self) -> Option<Duration> {
            None
        }
    }

    struct NoView;

    impl SceneSource<SourceTick> for NoView {
        fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
            assert_eq!(page.tick, 0, "retired target extracted a view");
            into.extract(*page, [0.0; 3], |_| {})
        }

        fn frame(
            &self,
            source: SourceTick,
            _: f32,
            _: [u32; 2],
            _: Option<FrameLighting>,
        ) -> Result<SceneFrame, FrameError> {
            assert_eq!(source.tick, 0, "retired target sampled a view");
            Ok(SceneFrame {
                view: SyntheticView::default(),
                lighting: FrameLighting::Diagnostic(SyntheticLight::default()),
            })
        }
    }

    struct TickQuery(Arc<AtomicBool>);

    impl SceneContribution for TickQuery {
        fn draw_stages(&self) -> Vec<SceneDrawStage> {
            Vec::new()
        }

        fn passes(&self) -> ContributionPasses {
            ContributionPasses::default()
        }

        fn rebuild(&mut self, _: &SceneSurface<'_>) -> Result<(), FrameError> {
            Ok(())
        }

        fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

        fn effect_graph(&self) -> EffectGraph {
            EffectGraph {
                tick_passes: vec![TickPass {
                    name: "test retired target query".into(),
                    reads: Vec::new(),
                }],
                ..EffectGraph::default()
            }
        }

        fn tick_has_work(&self, _: usize) -> bool {
            self.0.load(Ordering::Relaxed)
        }

        fn tick_submitted(&mut self, passes: &[usize]) {
            assert_eq!(passes, [0]);
            assert!(self.0.swap(false, Ordering::Relaxed));
        }
    }

    let Some(opened) = thrum_test_support::open(
        "Mac retired target tick query",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    assert_eq!(opened.gpu.adapter.get_info().backend, wgpu::Backend::Metal);
    pollster::block_on(async {
        let step = Duration::from_millis(20);
        let pending = Arc::new(AtomicBool::new(false));
        let mut scene = SyntheticScene::grid(1).unwrap();
        scene.sun_shadows = false;
        let mut host = FrameHost::new(
            &opened.capabilities,
            &opened.queue,
            FrameConfig {
                render_extent: [32, 32],
                surface: Some(SurfaceProfile {
                    extent: [32, 32],
                    format: wgpu::TextureFormat::Rgba8Unorm,
                }),
            },
            TickWorld {
                world: StillWorld::with_tick_duration(step).unwrap(),
                pending: Arc::clone(&pending),
            },
            NoView,
            scene,
            1.0,
        )
        .await
        .unwrap();
        host.attach_scene_contribution(Box::new(TickQuery(Arc::clone(&pending))))
            .unwrap();
        assert!(!pending.load(Ordering::Relaxed));
        let report = advance_retired_target(&mut host, step).unwrap();
        assert_eq!((report.tick, report.completed_ticks), (1, 1));
        assert!(report.dropped_view && !report.submitted && !report.surface_presented);
        assert!(!pending.load(Ordering::Relaxed));
        assert_eq!(host.tick_submission_stats().submitted, 1);
        assert_eq!(host.last_submission(), None);
    });
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "record the controlled admission rows in the item proof"
)]
fn numbered_window_admission_distinguishes_held_reports_from_busy_render_slots() {
    use super::{NumberedFrameAdmission, SurfaceStatus, TargetLeadStatus, numbered_window_refusal};

    // Controlled host observations, in order: the first two renders finish
    // while their maps are held, the third fills report capacity, then a map
    // drains. Rendering both slots is a separate refusal from report pressure.
    let rows = [
        (0, 0, true, TargetLeadStatus::Future, false, None),
        (1, 1, true, TargetLeadStatus::Future, false, None),
        (2, 0, true, TargetLeadStatus::Future, false, None),
        (
            3,
            0,
            true,
            TargetLeadStatus::Future,
            false,
            Some(SurfaceStatus::TimingReportsFull),
        ),
        (
            2,
            2,
            false,
            TargetLeadStatus::Future,
            false,
            Some(SurfaceStatus::FrameSlotsOccupied),
        ),
        (
            3,
            0,
            true,
            TargetLeadStatus::Late,
            false,
            Some(SurfaceStatus::DisplayTargetExpired),
        ),
        (
            3,
            0,
            true,
            TargetLeadStatus::Future,
            true,
            Some(SurfaceStatus::DisplayIntervalServed),
        ),
        (2, 0, true, TargetLeadStatus::Future, false, None),
    ];
    for (index, (pending_reports, rendering, render_slot_available, lead, served, expected)) in
        rows.into_iter().enumerate()
    {
        let capacity = NumberedFrameAdmission {
            pending_reports,
            rendering,
            render_slot_available,
        };
        let disposition = numbered_window_refusal(true, served, lead, capacity);
        assert_eq!(disposition, expected);
        assert_eq!(
            disposition.is_none(),
            capacity.can_submit() && !served && lead == TargetLeadStatus::Future
        );
        if matches!(disposition, Some(SurfaceStatus::TimingReportsFull)) {
            assert!(render_slot_available);
        }
        eprintln!(
            "request={} lead={lead:?} interval_served={served} capacity={capacity:?} disposition={disposition:?}",
            index + 1
        );
    }
}

#[test]
fn numbered_window_admission_keeps_the_encode_reserve() {
    use super::slot_wait_budget;
    use std::time::Duration;

    assert_eq!(slot_wait_budget(Duration::from_micros(500)), Duration::ZERO);
    assert_eq!(slot_wait_budget(Duration::from_millis(3)), Duration::ZERO);
    assert_eq!(
        slot_wait_budget(Duration::from_micros(3250)),
        Duration::from_micros(250)
    );
}

#[test]
fn frame_admission_reply_keeps_the_sample_already_taken_during_a_slot_wait() {
    use super::drain_frame_reports;

    let mut published = [8, 9].into_iter();
    let mut reply = [Some(7), None];
    drain_frame_reports(&mut reply, || published.next());
    assert_eq!(reply, [Some(7), Some(8)]);
    assert_eq!(published.next(), Some(9));
}

#[test]
fn frame_admission_policy_rejects_old_extent_edits_and_leases() {
    use super::{ExtentPolicy, ExtentRequest};

    let initial = ExtentPolicy {
        extent: ExtentRequest {
            extent: [640, 480],
            output_scale: thrum_render::synthetic::RenderScale::Native,
            output_scale_forced: false,
            backing_scale: 2.0_f64.to_bits(),
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            device: 3,
        },
        surface: 5,
        edits: 9,
    };
    assert!(initial.reuses(Some(initial), false, false));
    assert!(!initial.reuses(Some(initial), true, false));
    assert!(!initial.reuses(Some(initial), false, true));
    for changed in [
        ExtentPolicy {
            edits: 10,
            ..initial
        },
        ExtentPolicy {
            surface: 6,
            ..initial
        },
        ExtentPolicy {
            extent: ExtentRequest {
                device: 4,
                ..initial.extent
            },
            ..initial
        },
        ExtentPolicy {
            extent: ExtentRequest {
                extent: [800, 480],
                ..initial.extent
            },
            ..initial
        },
        ExtentPolicy {
            extent: ExtentRequest {
                format: wgpu::TextureFormat::Rgba16Float,
                ..initial.extent
            },
            ..initial
        },
    ] {
        assert!(!changed.reuses(Some(initial), false, false));
    }
}
