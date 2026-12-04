use super::super::{
    DriveReport, FrameError, FrameHost, FrameWorld, RenderReply, SceneSource, SurfaceOutput,
    SurfaceProfile, SurfaceStatus, TargetLeadStatus, WindowTarget, WindowView, admit_window_view,
    drain_frame_reports, new_reply,
};
use crate::{app::retire_display_target, sky::StillWorld};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use thrum_core::sim::{WorldAdvance, WorldPublication};
use thrum_render::{
    contribution::{
        ContributionFrame, ContributionPasses, EffectGraph, SceneContribution, SceneDrawStage,
        SceneSurface, TickPass,
    },
    extract::{ExtractReport, RenderExtractor, SourceTick},
    governor::{DisplayRecord, ThermalState},
    runtime::{FrameConfig, SceneFrame},
    synthetic::{FrameLighting, SyntheticLight, SyntheticScene, SyntheticView},
};
use thrum_test_support::target;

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

struct TestView(Arc<AtomicBool>);

impl SceneSource<SourceTick> for TestView {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        assert!(
            page.tick == 0 || self.0.load(Ordering::Relaxed),
            "refused target extracted a view"
        );
        into.extract(*page, [0.0; 3], |_| {})
    }

    fn frame(
        &self,
        source: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        assert!(
            source.tick == 0 || self.0.load(Ordering::Relaxed),
            "refused target sampled a view"
        );
        Ok(SceneFrame {
            view: SyntheticView::default().with_reconstruction(true),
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

const STEP: Duration = Duration::from_millis(20);
type Host = FrameHost<TickWorld, TestView>;

struct Window {
    host: Host,
    device: wgpu::Device,
    output: wgpu::TextureView,
    tick_work: Arc<AtomicBool>,
    view_allowed: Arc<AtomicBool>,
    sequence: u32,
}

impl Window {
    fn request(
        &mut self,
        observed: TargetLeadStatus,
        interval_served: bool,
        media_offset: f64,
        expected_refusal: Option<&SurfaceStatus>,
    ) -> (RenderReply<()>, DriveReport) {
        // Drain real tick GPU work from the preceding request. The map
        // delivery gates, not a timing race or tick-stage saturation, set pressure.
        self.wait_queue();
        self.sequence += 1;
        let sequence = u64::from(self.sequence);
        let target = 100.0 + f64::from(self.sequence) * 0.125;
        let now = STEP * self.sequence;
        let mut reply = new_reply(
            sequence,
            self.host.device_capabilities().generation(),
            [target::SIZE; 2],
            target::FORMAT,
            (),
        );
        let submissions_before = self.host.last_submission();
        let tick_submissions_before = self.host.tick_submission_stats().submitted;
        self.host.governor_display_tick(now, sequence);
        self.host
            .set_presentation_target(now + Duration::from_millis(8), observed);
        let report = match admit_window_view(
            &mut self.host,
            &mut reply,
            WindowTarget {
                callback: target,
                target,
                fixed_rate: true,
                interval_served,
                status: observed,
            },
            now,
            || target + media_offset,
            None,
        )
        .unwrap()
        {
            WindowView::Ready(frame) => {
                assert!(
                    expected_refusal.is_none(),
                    "request {sequence} reached drawable acquisition"
                );
                self.view_allowed.store(true, Ordering::Relaxed);
                let frame = frame.encode_scene().unwrap();
                assert!(frame.can_acquire_surface());
                // Supply the tiny Metal attachment at the point where the window
                // would acquire a CAMetalDrawable. No desktop or event loop is needed.
                reply.acquire_wall = Some(Duration::ZERO);
                let report = frame
                    .submit(Some(&SurfaceOutput {
                        view: &self.output,
                        extent: [target::SIZE; 2],
                    }))
                    .unwrap();
                self.view_allowed.store(false, Ordering::Relaxed);
                report
            }
            WindowView::Skipped(report) => {
                assert_eq!(
                    Some(&reply.platform.surface_status),
                    expected_refusal,
                    "request {sequence} returned the wrong disposition"
                );
                assert!(reply.acquire_wall.is_none());
                report
            }
        };
        if expected_refusal.is_some() {
            assert_eq!(self.host.last_submission(), submissions_before);
            assert_eq!(
                self.host.tick_submission_stats().submitted,
                tick_submissions_before + 1,
                "request {sequence} did not submit its tick-only work"
            );
        }
        assert_eq!((report.tick, report.completed_ticks), (sequence, 1));
        assert!(
            !self.tick_work.load(Ordering::Relaxed),
            "posted tick work was not submitted"
        );
        assert_eq!(reply.sequence, sequence);
        assert_eq!(reply.platform.retire_target, expected_refusal.is_some());
        assert_eq!(report.submitted, expected_refusal.is_none());
        assert_eq!(report.surface_presented, expected_refusal.is_none());
        if reply.platform.retire_target {
            let mut pending = true;
            retire_display_target(&mut pending, sequence + 1, reply.sequence);
            assert!(pending, "stale reply retired a newer target");
            retire_display_target(&mut pending, sequence, reply.sequence);
            assert!(!pending, "matching reply did not retire its target");
        }
        drain_frame_reports(&mut reply.samples, || self.host.take_completed());
        (reply, report)
    }

    fn wait_queue(&self) {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(5)),
            })
            .expect("Metal queue completion");
    }

    fn finish_render(&mut self) {
        self.wait_queue();
        assert!(self.host.poll_completed().unwrap().is_none());
    }

    fn capacity(&self, reports: usize) {
        let c = self.host.numbered_frame_admission().unwrap();
        assert_eq!(
            (c.pending_reports, c.rendering, c.render_slot_available),
            (reports, 0, true)
        );
    }
}

#[test]
fn numbered_window_admission_processes_requests_with_real_held_metal_reports() {
    let Some(opened) = thrum_test_support::open(
        "Mac numbered window held reports",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    assert_eq!(opened.gpu.adapter.get_info().backend, wgpu::Backend::Metal);
    assert!(
        opened
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
    );
    let tick_work = Arc::new(AtomicBool::new(false));
    let view_allowed = Arc::new(AtomicBool::new(false));
    let mut scene = SyntheticScene::grid(1).unwrap();
    scene.sun_shadows = false;
    scene.view = scene.view.with_reconstruction(true);
    let extent = [target::SIZE; 2];
    let mut host = pollster::block_on(FrameHost::new(
        &opened.capabilities,
        &opened.queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(SurfaceProfile {
                extent,
                format: target::FORMAT,
            }),
        },
        TickWorld {
            world: StillWorld::with_tick_duration(STEP).unwrap(),
            pending: Arc::clone(&tick_work),
        },
        TestView(Arc::clone(&view_allowed)),
        scene,
        1.0,
    ))
    .unwrap();
    host.attach_scene_contribution(Box::new(TickQuery(Arc::clone(&tick_work))))
        .unwrap();
    assert!(host.enable_governor(DisplayRecord {
        interval: Duration::from_millis(8),
        thermal: ThermalState::Nominal,
    }));
    assert!(host.enable_numbered_frame_timing());
    let device = opened.device;
    let mut window = Window {
        host,
        output: target::new(&device, target::Depth::Without).colour.view,
        device,
        sequence: 0,
        tick_work,
        view_allowed,
    };
    exercise_requests(&mut window);
}

fn exercise_requests(window: &mut Window) {
    use SurfaceStatus::{DisplayIntervalServed, DisplayTargetExpired, TimingReportsFull};
    use TargetLeadStatus::Future;

    window.capacity(0);
    window.request(Future, false, -0.004, None);
    window.finish_render();
    let first = window
        .host
        .hold_numbered_report_for_test(0)
        .expect("first map is pending");
    window.capacity(1);

    window.request(Future, false, -0.004, None);
    window.finish_render();
    let second = window
        .host
        .hold_numbered_report_for_test(1)
        .expect("second map is pending");
    window.capacity(2);

    window.request(Future, false, -0.004, None);
    window.finish_render();
    window.capacity(3);
    assert_eq!(window.host.last_submission(), Some(2));

    let (full, _) = window.request(Future, false, -0.004, Some(&TimingReportsFull));
    assert!(full.samples.iter().all(Option::is_none));
    window.capacity(3);
    // Expiration during world/tick service and an already-served interval
    // both take precedence over a free slot with three outstanding reports.
    let (expired, _) = window.request(Future, false, 0.001, Some(&DisplayTargetExpired));
    assert_eq!(expired.target_status, Some(TargetLeadStatus::Late));
    window.request(Future, true, -0.004, Some(&DisplayIntervalServed));
    window.capacity(3);

    window.wait_queue();
    first.deliver(true);
    let (recovered, _) = window.request(Future, false, -0.004, None);
    assert_eq!(window.host.last_submission(), Some(3));
    let sample = recovered.samples[0]
        .as_ref()
        .expect("drain enabled the next request");
    assert_eq!(sample.submission_order, 0);
    assert!(sample.timing_requested);
    assert!(
        recovered.samples[1].is_none(),
        "held second report delivered early"
    );

    window.wait_queue();
    second.deliver(true);
    for order in 1..=3 {
        window.wait_queue();
        let sample = window
            .host
            .poll_completed()
            .unwrap()
            .expect("ordered timing report");
        assert_eq!(sample.submission_order, order);
        assert!(sample.timing_requested);
    }
    assert!(window.host.poll_completed().unwrap().is_none());
    // The tiny portable scene can legitimately refuse a zero counter. The
    // real maps, ordered delivery, and actor admission are the guard here.
    assert_eq!(window.host.timing_stats().gathered, 4);
    assert_eq!(window.host.timing_stats().pending, 0);
    assert_eq!(window.host.dropped_reports(), 0);
    window.capacity(0);
}
