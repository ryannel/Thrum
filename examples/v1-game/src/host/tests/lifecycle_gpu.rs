//! The real game keeps rendering/camera control while its resident world pauses.

use std::time::Duration;
use thrum_test_support::clock::ResidentClock;

use thrum_core::sim::WorldLifecycle;

use super::super::{FrameConfig, GameHost, GameSetup};
use super::gpu_support::{TICK, draw, resident, retain, transition};
use thrum_render::present::SurfaceProfile;

#[test]
fn threaded_pause_keeps_pixels_still_camera_live_and_resume_advances_the_same_world() {
    let Some(gpu) = thrum_test_support::gpu(
        "threaded_pause_keeps_pixels_still_camera_live_and_resume_advances_the_same_world",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let thrum_render::capabilities::OpenedDevice {
            adapter,
            device,
            queue,
            ..
        } = super::gpu_support::device(&gpu, false).await;
        if cfg!(target_os = "macos") {
            assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
        }
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen presentation proxy, not a drawable"),
            size: wgpu::Extent3d {
                width: 640,
                height: 360,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let host = GameSetup::default()
            .prepare_on(
                &device,
                &queue,
                FrameConfig {
                    surface: Some(SurfaceProfile {
                        format: wgpu::TextureFormat::Bgra8Unorm,
                        extent: [640, 360],
                    }),
                    render_extent: [640, 360],
                },
            )
            .await
            .expect("10k game scene");
        let clock = ResidentClock::new(Duration::ZERO);
        let (mut host, controls) = resident(host, &clock);
        let paused = transition(&mut host, &controls, WorldLifecycle::Pause);
        let (before, sample) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &device,
            &queue,
            &target,
        );
        assert_eq!(sample.tick, paused.id.tick);
        assert_eq!(sample.presentation_alpha, 1.0);
        clock.advance(Duration::from_millis(40));
        assert_eq!(
            controls.check_health().expect("paused world"),
            paused.id.tick
        );
        let (still, sample) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &device,
            &queue,
            &target,
        );
        assert_eq!(sample.tick, paused.id.tick);
        assert_eq!(sample.completed_ticks, 0);
        assert_eq!(sample.presentation_alpha, 1.0);
        assert_eq!(
            still, before,
            "paused world is stable across submitted frames"
        );
        for _ in 0..31 {
            let (consecutive, sample) = draw(
                &mut host,
                clock.now(),
                paused.id.tick,
                &device,
                &queue,
                &target,
            );
            assert_eq!(sample.tick, paused.id.tick);
            assert_eq!(sample.completed_ticks, 0);
            assert_eq!(
                consecutive, before,
                "every consecutive paused frame is identical"
            );
        }
        host.set_camera_yaw(0.1).expect("camera while paused");
        let (camera, sample) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &device,
            &queue,
            &target,
        );
        assert_eq!(sample.tick, paused.id.tick);
        assert_eq!(sample.presentation_alpha, 1.0);
        assert_ne!(camera, still, "presentation remains interactive");
        host.set_camera_yaw(0.0).expect("restore fixed camera");
        controls
            .set_controls([1.0, 0.0, 0.0])
            .expect("held input while paused");
        let resumed = transition(&mut host, &controls, WorldLifecycle::Resume);
        assert_eq!(resumed.id, paused.id, "resume excludes the hidden interval");
        assert_eq!(resumed.timeline, paused.timeline);
        let committed = clock
            .step(TICK, resumed.id.tick, || controls.check_health())
            .expect("resumed commit");
        let next = transition(&mut host, &controls, WorldLifecycle::Pause);
        assert_eq!(next.id.epoch, paused.id.epoch);
        assert_eq!(next.timeline, paused.timeline);
        assert!(next.id.tick > paused.id.tick);
        assert_eq!(next.id.tick, committed);
        let (after, sample) = draw(&mut host, clock.now(), committed, &device, &queue, &target);
        assert_eq!(sample.tick, next.id.tick);
        assert_ne!(after, before, "the same game resumes its moving entities");
        retain("paused", &before);
        retain("camera-paused", &camera);
        retain("resumed", &after);
    });
}
