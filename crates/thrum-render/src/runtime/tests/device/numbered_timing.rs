#[cfg(target_os = "macos")]
use super::{Policy, StaticWorld, gpu, surface};
#[cfg(target_os = "macos")]
use crate::{
    apple_tile::NativeOutcome,
    capabilities::{DeviceCapabilities, DeviceProfile, DeviceRestriction},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    frame::TargetLeadStatus,
    governor::{DisplayRecord, ThermalState, TimingSource},
    runtime::{
        AdvancedFrame, FrameConfig, FrameError, FrameHost, FrameSample, NumberedFrameAdmission,
        SceneFrame, SceneSource, SurfaceOutput,
    },
    synthetic::{FrameLighting, Reconstruction, SyntheticScene},
    timing::{SceneGpuTimings, TimingFrame, TimingRefusal, tests as timing_test},
};
#[cfg(target_os = "macos")]
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
use thrum_test_support::target;

#[cfg(target_os = "macos")]
struct NumberedScene {
    portable: Policy,
    metalfx: bool,
}

#[cfg(target_os = "macos")]
impl SceneSource<SourceTick> for NumberedScene {
    fn extract(&self, into: &mut RenderExtractor, source: &SourceTick) -> ExtractReport {
        self.portable.extract(into, source)
    }

    fn frame(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        let mut frame = self.portable.frame(source, alpha, extent, lighting)?;
        if self.metalfx {
            frame.view = frame.view.with_metalfx();
        }
        Ok(frame)
    }
}

#[cfg(target_os = "macos")]
type Host = FrameHost<StaticWorld, NumberedScene>;

#[cfg(target_os = "macos")]
async fn governed(caps: &DeviceCapabilities, queue: &wgpu::Queue, metalfx: bool) -> Host {
    let source = SourceTick {
        epoch: 5,
        tick: 0,
        timeline: 3,
    };
    let mut scene = SyntheticScene::grid(1).unwrap();
    scene.sun_shadows = false;
    scene.view = if metalfx {
        scene.view.with_metalfx()
    } else {
        scene.view.with_reconstruction(true)
    };
    let mut host = Host::new(
        caps,
        queue,
        FrameConfig {
            render_extent: [target::SIZE; 2],
            surface: Some(crate::present::SurfaceProfile {
                format: target::FORMAT,
                extent: [target::SIZE; 2],
            }),
        },
        StaticWorld {
            authority: source,
            publication: source,
        },
        NumberedScene {
            portable: Policy {
                reconstruction: true,
                ..Policy::default()
            },
            metalfx,
        },
        scene,
        0.125,
    )
    .await
    .unwrap();
    assert!(host.numbered_frame_admission().is_none());
    assert!(
        !host.enable_numbered_frame_timing(),
        "only a governed window selects this policy"
    );
    assert!(host.enable_governor(DisplayRecord {
        interval: Duration::from_secs(1),
        thermal: ThermalState::Nominal,
    }));
    assert!(host.enable_numbered_frame_timing());
    host
}

// The resized target intentionally differs from the common test target.
#[cfg(target_os = "macos")]
fn resized_drawable(device: &wgpu::Device, extent: [u32; 2]) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("numbered timing drawable"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: surface().format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(target_os = "macos")]
fn capacity(host: &Host, reports: usize, rendering: usize, slot_available: bool) {
    let recorded = host
        .numbered_frame_admission()
        .expect("numbered timing selected");
    assert_eq!(
        recorded,
        NumberedFrameAdmission {
            pending_reports: reports,
            rendering,
            render_slot_available: slot_available,
        }
    );
    eprintln!("capacity: {recorded:?}, admit={}", recorded.can_submit());
}

// Keep completion ordering under test control by doing the normal numbered,
// late-acquire submission with the post-poll token, but no implicit device poll.
#[cfg(target_os = "macos")]
fn submit(host: &mut Host, request: u64, view: &wgpu::TextureView, extent: [u32; 2]) -> u64 {
    let now = Duration::from_millis(request);
    let target_time = now + Duration::from_millis(8);
    host.governor_display_tick(now, request);
    host.set_presentation_target(target_time, TargetLeadStatus::Future);
    host.observation = now;
    let (report, advanced) = host.admit_world(now).unwrap();
    let frame = AdvancedFrame {
        host: Some(host),
        report: Some(report),
        tick_cpu: advanced.tick_cpu,
        wall_start: Instant::now(),
        recovered_publication: advanced.recovered_publication,
    };
    assert!(frame.can_acquire_serial());
    let encoded = frame.encode_scene().unwrap();
    let report = encoded
        .submit(Some(&SurfaceOutput { view, extent }))
        .unwrap();
    assert!(report.submitted && report.surface_presented);
    host.governor_present_called();
    let order = host.last_submission().unwrap();
    eprintln!(
        "request={request} target={target_time:?} submission={order} slots={:?}",
        host.frame_slot_observations()
    );
    order
}

#[cfg(target_os = "macos")]
fn hold_deferred(host: &mut Host, slot: usize) -> timing_test::HeldMapping {
    let deferred = host.slots[slot].deferred_timing.as_mut().unwrap();
    timing_test::hold_mapping(&mut deferred.batch.queries)
}

#[cfg(target_os = "macos")]
fn wait_queue(host: &Host) {
    host.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(5)),
        })
        .expect("Metal queue completion");
}

#[cfg(target_os = "macos")]
fn resolve_completed_renders(host: &mut Host) {
    wait_queue(host);
    host.poll_gpu().unwrap();
}

#[cfg(target_os = "macos")]
fn report(host: &mut Host, expected: u64, generation: u64, timed: bool) -> FrameSample {
    let sample = host.poll_completed().unwrap().expect("ordered report");
    assert_eq!(sample.submission_order, expected);
    assert!(sample.surface_presented && sample.timing_requested);
    assert_eq!(sample.timing_fault, !timed);
    assert_eq!(
        sample.gpu_pass_ns.as_ref().and_then(SceneGpuTimings::frame),
        timed.then_some(TimingFrame {
            device_generation: generation,
            submission_order: expected
        }),
    );
    eprintln!(
        "report={expected} target={:?} device={generation} timed={timed} extent={:?}",
        sample.platform_target.expect("numbered target"),
        sample.render_extent,
    );
    sample
}

thrum_test_support::macos_gpu_test! {
    fn numbered_timing_reports_reuse_a_real_target_and_drain_in_order() {
        let Some(gpu) = crate::test_device::open(
            "numbered timing reports",
            Some(wgpu::Backend::Metal),
            DeviceProfile::Native,
            &DeviceRestriction::default(),
        ) else {
            return;
        };
        pollster::block_on(async {
            let caps = gpu.capabilities.with_recipe_override("apple-tile").unwrap();
            let generation = caps.generation();
            let mut host = governed(&caps, &gpu.queue, true).await;
            assert_eq!(host.reconstruction(), Reconstruction::MetalFx);
            let extent = [target::SIZE; 2];
            let drawable = target::new(&host.device, target::Depth::Without);
            let view = &drawable.colour.view;
            let target = host.slots[0].target.output_view().clone();
            assert_eq!(submit(&mut host, 1, view, extent), 0);
            assert_eq!(submit(&mut host, 2, view, extent), 1);
            capacity(&host, 2, 2, false);

            resolve_completed_renders(&mut host);
            let native = host
                .native_provider_report()
                .expect("native provider completion");
            assert_eq!(native.completed, 2);
            assert!(native.twin.is_none());
            assert!(matches!(
                host.slots[0]
                    .deferred_sample()
                    .unwrap()
                    .native_segment
                    .as_ref()
                    .unwrap()
                    .outcome(),
                NativeOutcome::Timed(_) | NativeOutcome::Unmeasured,
            ));
            let oldest = hold_deferred(&mut host, 0);
            capacity(&host, 2, 0, true);
            wait_queue(&host);
            assert!(timing_test::mapping_ready(
                &host.slots[1]
                    .deferred_timing
                    .as_ref()
                    .unwrap()
                    .batch
                    .queries
            ));
            assert!(
                host.poll_completed().unwrap().is_none(),
                "later real map cannot pass the held map"
            );
            assert_eq!(host.timing_stats().published, 0);
            assert_eq!(host.governor_frame().unwrap().source, None);
            assert!(host.last_governor_order().is_none());

            assert_eq!(submit(&mut host, 3, view, extent), 2);
            assert_eq!(host.slots[0].target.output_view(), &target);
            assert_eq!(host.frame_slot_observations()[0].unwrap().submission, 2);
            assert_eq!(host.slots[0].deferred_sample().unwrap().submission_order, 0);
            capacity(&host, 3, 1, true);
            let now = Duration::from_millis(4);
            host.governor_display_tick(now, 4);
            let rejected = host.advance(now).unwrap();
            assert!(
                !rejected.can_acquire_serial(),
                "no fourth drawable acquisition"
            );
            let rejected = rejected
                .submit(Some(&SurfaceOutput { view, extent }))
                .unwrap();
            assert!(!rejected.submitted && rejected.dropped_view);
            assert_eq!(host.last_submission(), Some(2));

            resolve_completed_renders(&mut host);
            let third = timing_test::hold_mapping(&mut host.slots[0].timing.queries);
            wait_queue(&host);
            third.deliver(false);
            capacity(&host, 3, 0, true);
            assert!(host.poll_completed().unwrap().is_none());
            assert_eq!(host.timing_stats().refused(TimingRefusal::Readback), 0);

            oldest.deliver(true);
            assert_eq!(
                report(&mut host, 0, generation, true).platform_target,
                Some(Duration::from_millis(9))
            );
            report(&mut host, 1, generation, true);
            report(&mut host, 2, generation, false);
            assert!(host.take_completed().is_none());
            assert_eq!(host.timing_stats().published, 2);
            assert_eq!(host.timing_stats().refused(TimingRefusal::Readback), 1);
            assert_eq!(host.last_governor_order(), Some(2));
            assert_eq!(
                host.governor_frame().unwrap().source,
                Some(TimingSource::RenderCpu)
            );
            capacity(&host, 0, 0, true);

            assert_eq!(submit(&mut host, 5, view, extent), 3);
            resolve_completed_renders(&mut host);
            wait_queue(&host);
            report(&mut host, 3, generation, true);
            assert_eq!(host.last_governor_order(), Some(3));
            assert_eq!(
                host.governor_frame().unwrap().source,
                Some(TimingSource::Gpu)
            );
            assert_eq!(host.dropped_reports(), 0);
        });
    }
}

thrum_test_support::macos_gpu_test! {
    fn numbered_timing_reports_reuse_a_target_after_a_partial_drain() {
        let Some(gpu) = crate::test_device::open(
            "staggered numbered timing reports",
            Some(wgpu::Backend::Metal),
            DeviceProfile::Native,
            &DeviceRestriction::default(),
        ) else {
            return;
        };
        pollster::block_on(async {
            let caps = gpu.capabilities.with_recipe_override("apple-tile").unwrap();
            let generation = caps.generation();
            let mut host = governed(&caps, &gpu.queue, true).await;
            assert_eq!(host.reconstruction(), Reconstruction::MetalFx);
            let extent = [target::SIZE; 2];
            let drawable = target::new(&host.device, target::Depth::Without);
            let view = &drawable.colour.view;

            assert_eq!(submit(&mut host, 1, view, extent), 0);
            assert_eq!(submit(&mut host, 2, view, extent), 1);
            resolve_completed_renders(&mut host);
            let first = hold_deferred(&mut host, 0);
            let second = hold_deferred(&mut host, 1);
            wait_queue(&host);

            assert_eq!(submit(&mut host, 3, view, extent), 2);
            resolve_completed_renders(&mut host);
            let third = timing_test::hold_mapping(&mut host.slots[0].timing.queries);
            wait_queue(&host);
            first.deliver(true);
            report(&mut host, 0, generation, true);

            assert_eq!(submit(&mut host, 4, view, extent), 3);
            resolve_completed_renders(&mut host);
            wait_queue(&host);
            second.deliver(true);
            report(&mut host, 1, generation, true);
            assert!(host.poll_completed().unwrap().is_none());
            assert_eq!(host.last_governor_order(), Some(1));
            capacity(&host, 2, 0, true);

            assert_eq!(submit(&mut host, 5, view, extent), 4);
            assert_eq!(host.slots[0].deferred_sample().unwrap().submission_order, 2);
            let now = Duration::from_millis(6);
            host.governor_display_tick(now, 6);
            let rejected = host.advance(now).unwrap();
            assert!(!rejected.can_acquire_serial());
            let rejected = rejected
                .submit(Some(&SurfaceOutput { view, extent }))
                .unwrap();
            assert!(!rejected.submitted && rejected.dropped_view);
            assert_eq!(host.last_submission(), Some(4));

            resolve_completed_renders(&mut host);
            wait_queue(&host);
            assert!(host.poll_completed().unwrap().is_none());
            assert_eq!(host.last_governor_order(), Some(1));
            third.deliver(true);
            for expected in 2..=4 {
                report(&mut host, expected, generation, true);
            }
            assert!(host.poll_completed().unwrap().is_none());
            assert_eq!(host.timing_stats().published, 5);
            assert_eq!(host.last_governor_order(), Some(4));
            assert_eq!(host.dropped_reports(), 0);
            capacity(&host, 0, 0, true);
        });
    }
}

thrum_test_support::macos_gpu_test! {
    fn numbered_timing_reports_release_targets_without_timestamp_queries() {
        let Some(gpu) = crate::test_device::open(
            "numbered timing reports without timestamp queries",
            Some(wgpu::Backend::Metal),
            DeviceProfile::Native,
            &DeviceRestriction {
                remove_features: wgpu::Features::TIMESTAMP_QUERY,
                ..DeviceRestriction::default()
            },
        ) else {
            return;
        };
        pollster::block_on(async {
            let mut host = governed(&gpu.capabilities, &gpu.queue, false).await;
            let extent = [target::SIZE; 2];
            let drawable = target::new(&host.device, target::Depth::Without);
            let view = &drawable.colour.view;
            assert!(!host.slots[0].timing.queries.is_enabled());
            assert_eq!(submit(&mut host, 1, view, extent), 0);
            assert_eq!(submit(&mut host, 2, view, extent), 1);
            wait_queue(&host);

            // Hold the host's observation of submission 0, not its GPU work.
            let oldest = Arc::clone(&host.slots[0].render_done);
            assert!(oldest.swap(false, Ordering::AcqRel));
            assert!(host.poll_completed().unwrap().is_none());
            capacity(&host, 2, 1, true);
            assert_eq!(submit(&mut host, 3, view, extent), 2);
            resolve_completed_renders(&mut host);
            capacity(&host, 3, 1, false);
            assert!(host.take_completed().is_none());
            oldest.store(true, Ordering::Release);

            for expected in 0..=2 {
                let sample = host.poll_completed().unwrap().expect("ordered untimed report");
                assert_eq!(sample.submission_order, expected);
                assert!(sample.timing_requested);
                assert!(sample.gpu_pass_ns.is_none() && !sample.timing_fault);
                eprintln!("report={expected} timestamp_queries=unavailable");
            }
            assert!(host.poll_completed().unwrap().is_none());
            assert_eq!(host.last_governor_order(), Some(2));
            assert_eq!(host.dropped_reports(), 0);
            capacity(&host, 0, 0, true);
        });
    }
}

thrum_test_support::macos_gpu_test! {
    fn numbered_timing_reports_span_resize_and_isolate_replaced_device() {
        let Some(test_gpu) =
            thrum_test_support::gpu("numbered timing replacements", Some(wgpu::Backend::Metal))
        else {
            return;
        };
        pollster::block_on(async {
            let (caps, queue) = gpu(&test_gpu, 7).await;
            let mut host = governed(&caps, &queue, false).await;
            let old_extent = [target::SIZE; 2];
            let new_extent = [32, 32];
            let replacement = host
                .extent_prepare_inputs(new_extent)
                .unwrap()
                .build(&AtomicBool::new(false))
                .unwrap()
                .unwrap();
            let drawable = target::new(&host.device, target::Depth::Without);
            let view = &drawable.colour.view;
            let resized_view = resized_drawable(&host.device, new_extent);
            let old_target = host.slots[0].target.output_view().clone();
            assert_eq!(submit(&mut host, 1, view, old_extent), 0);
            resolve_completed_renders(&mut host);
            let retired = hold_deferred(&mut host, 0);
            assert_eq!(submit(&mut host, 2, view, old_extent), 1);
            assert!(host.publish_extent(replacement));
            assert_ne!(host.slots[0].target.output_view(), &old_target);
            assert_eq!(host.retired_slots.len(), 2);
            capacity(&host, 2, 1, true);
            assert_eq!(submit(&mut host, 3, &resized_view, new_extent), 2);
            capacity(&host, 3, 2, false);
            resolve_completed_renders(&mut host);
            wait_queue(&host);
            assert!(host.poll_completed().unwrap().is_none());
            capacity(&host, 3, 0, true);
            assert!(!host.numbered_frame_admission().unwrap().can_submit());

            retired.deliver(true);
            assert_eq!(report(&mut host, 0, 7, true).render_extent, old_extent);
            assert_eq!(report(&mut host, 1, 7, true).render_extent, old_extent);
            assert_eq!(report(&mut host, 2, 7, true).render_extent, new_extent);
            assert_eq!(
                host.last_governor_order(),
                None,
                "old marks are excluded from the successor window"
            );
            assert!(host.retired_slots.is_empty());
            assert!(host.take_completed().is_none());
            assert_eq!(host.dropped_reports(), 0);

            Box::pin(replace_device_with_reports_pending(
                &mut host,
                &caps,
                &test_gpu,
                &resized_view,
                new_extent,
            ))
            .await;
        });
    }
}

#[cfg(target_os = "macos")]
async fn replace_device_with_reports_pending(
    host: &mut Host,
    caps: &DeviceCapabilities,
    test_gpu: &thrum_test_support::Gpu,
    resized_view: &wgpu::TextureView,
    new_extent: [u32; 2],
) {
    let old_extent = [target::SIZE; 2];
    let device_inputs = host.device_prepare_inputs().unwrap();
    assert_eq!(submit(host, 4, resized_view, new_extent), 3);
    resolve_completed_renders(host);
    let abandoned = hold_deferred(host, 0);
    wait_queue(host);
    assert_eq!(submit(host, 5, resized_view, new_extent), 4);
    let before_loss = host.timing_stats();
    assert_eq!(before_loss.pending, 2);
    caps.device().destroy();
    let (next_caps, next_queue) = gpu(&test_gpu.fresh_adapter(), 8).await;
    let mut next = device_inputs
        .prepare(&next_caps, &next_queue, Some(surface()))
        .await
        .unwrap();
    host.publish_device(&mut next).unwrap();
    capacity(host, 0, 0, true);
    assert_eq!(host.dropped_reports(), 2);
    assert_eq!(host.timing_stats().refused(TimingRefusal::RetiredDevice), 2);
    assert_eq!(host.timing_stats().published, before_loss.published);
    assert!(host.last_submitted_clock().is_none());
    assert!(host.take_completed().is_none());
    assert!(host.history_reset_pending.resets_history());

    let drawable = target::new(&host.device, target::Depth::Without);
    let view = &drawable.colour.view;
    assert_eq!(submit(host, 6, view, old_extent), 5);
    let successor = host.last_submitted_clock().unwrap().submission_order;
    let history = host.prepared.history_identity();
    let before_late = host.timing_stats();
    let governor = host.governor_frame().unwrap().source;
    abandoned.deliver(true);
    assert!(host.take_completed().is_none());
    assert_eq!(
        host.last_submitted_clock().unwrap().submission_order,
        successor
    );
    assert_eq!(host.timing_stats(), before_late);
    assert_eq!(host.prepared.history_identity(), history);
    assert_eq!(host.governor_frame().unwrap().source, governor);
    assert!(host.last_governor_order().is_none());
    resolve_completed_renders(host);
    wait_queue(host);
    assert_eq!(report(host, 5, 8, true).render_extent, new_extent);
    // The first successor is held at the transition. The next one must feed
    // fresh GPU timing into the governor's new observation window.
    assert_eq!(submit(host, 7, view, old_extent), 6);
    resolve_completed_renders(host);
    wait_queue(host);
    report(host, 6, 8, true);
    assert_eq!(host.last_governor_order(), Some(6));
    assert_eq!(
        host.governor_frame().unwrap().source,
        Some(TimingSource::Gpu)
    );
    assert_eq!(host.timing_stats().published, before_loss.published + 2);
    assert_eq!(host.dropped_reports(), 2);
    assert!(host.take_completed().is_none());
}
