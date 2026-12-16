//! The public game host replaces its GPU while keeping one resident world.

use std::time::Duration;
use thrum_test_support::clock::ResidentClock;

use thrum_core::sim::WorldLifecycle;
use thrum_render::{
    capabilities::DeviceCapabilities, present::SurfaceProfile, synthetic::DisplayOverlay,
};

use super::{
    super::{FrameConfig, GameHost, GameSetup, Runtime as ThreadedFrameHost},
    gpu_support::{TICK, draw, resident, retain, transition},
};

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    capabilities: DeviceCapabilities,
    target: wgpu::Texture,
}

impl Gpu {
    async fn new(gpu: &thrum_test_support::Gpu, generation: u64) -> Self {
        // A replacement requests a fresh Adapter, as required by wgpu's API.
        use thrum_render::capabilities::{DeviceProfile, DeviceRecipe, OpenedDevice};
        let OpenedDevice {
            adapter,
            device,
            queue,
            capabilities,
            ..
        } = DeviceRecipe {
            generation,
            profile: DeviceProfile::Portable,
            ..Default::default()
        }
        .open_admitted(&gpu.instance, &gpu.adapter)
        .await
        .expect("real GPU required for recovery");
        if cfg!(target_os = "macos") {
            assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
        }
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("recovered presentation proxy, not a drawable"),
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
        Self {
            device,
            queue,
            capabilities,
            target,
        }
    }
}

fn surface() -> SurfaceProfile {
    SurfaceProfile {
        format: wgpu::TextureFormat::Bgra8Unorm,
        extent: [640, 360],
    }
}

fn config() -> FrameConfig {
    FrameConfig {
        surface: Some(surface()),
        render_extent: [640, 360],
    }
}

fn controlled_x(host: &mut ThreadedFrameHost) -> f64 {
    // Observe the retained published authority; do not add a production probe.
    let page = host
        .world_mut()
        .0
        .published_page()
        .expect("world publication");
    let slot = u32::try_from(crate::scene::ENTITY_COUNT - 1).expect("controlled slot");
    let handle = page.handle(slot).expect("controlled actor handle");
    page.position(handle).expect("controlled actor position").0[0]
}

#[test]
fn destroyed_gpu_replacement_keeps_paused_world_camera_sky_and_held_input() {
    prove_paused_recovery(0.76, false, DisplayOverlay::Off);
    prove_paused_recovery(0.0, true, DisplayOverlay::Off);
}

#[test]
fn destroyed_gpu_replacement_keeps_the_exposure_zones_overlay() {
    prove_paused_recovery(0.76, false, DisplayOverlay::ExposureZones);
}

#[expect(
    clippy::too_many_lines,
    reason = "single end-to-end paused recovery proof across display overlays"
)]
fn prove_paused_recovery(phase: f32, midnight: bool, overlay: DisplayOverlay) {
    let Some(test_gpu) = thrum_test_support::gpu("prove_paused_recovery", None) else {
        return;
    };
    pollster::block_on(async {
        let old = Gpu::new(&test_gpu, 1).await;
        let mut host = GameSetup::default()
            .prepare(&old.device, &old.queue, &old.capabilities, config())
            .await
            .expect("10k game scene");
        let camera = crate::SceneCamera::perspective(
            [0.0, 0.2, 2.0],
            [0.0, 0.1, 0.0],
            46.0_f32.to_radians(),
            0.1,
            30_000.0,
        )
        .expect("authored camera");
        host.set_scene_camera(camera).expect("no route installed");
        let orientation = host.camera_orientation();
        assert!((orientation[0] - (-0.1_f32).atan2(2.0)).abs() < 1e-6);
        assert_eq!(orientation[1], 0.0);
        let clock = ResidentClock::new(Duration::ZERO);
        let (mut host, controls) = resident(host, &clock);
        let paused = transition(&mut host, &controls, WorldLifecycle::Pause);
        let (before, _) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &old.device,
            &old.queue,
            &old.target,
        );
        let inputs = host.device_prepare_inputs().expect("retained CPU inputs");
        let replacement = Gpu::new(&test_gpu.fresh_adapter(), 2).await;
        let mut candidate = inputs
            .prepare(
                &replacement.capabilities,
                &replacement.queue,
                Some(surface()),
            )
            .await
            .expect("detached replacement");
        // Detached preparation must not freeze the old presentation policy.
        host.set_camera_yaw(0.13)
            .expect("camera during preparation");
        host.set_time_of_day(phase)
            .expect("solar edit during preparation");
        crate::host::set_display_overlay(&mut host, overlay);
        let (expected, prior) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &old.device,
            &old.queue,
            &old.target,
        );
        assert_ne!(before, expected);
        if overlay == DisplayOverlay::ExposureZones {
            // Zones are 13 undithered palette codes, so a zoned frame has few colours.
            let colours = expected
                .as_chunks::<4>()
                .0
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            assert!(
                (2..=13).contains(&colours),
                "a zoned frame must use only palette codes, found {colours} colours"
            );
        }
        if midnight {
            // The fixture's local lights and grid can fill the left of the
            // image. The upper right looks above the geometry into the sky.
            let mut sky = expected
                .as_chunks::<{ 640 * 4 }>()
                .0
                .iter()
                .take(32)
                .flat_map(|row| row[560 * 4..].as_chunks::<4>().0)
                .flat_map(|pixel| &pixel[..3]);
            assert!(
                sky.all(|channel| (40..90).contains(channel)),
                "the upper-right patch must be dim, nonblack midnight sky"
            );
        }
        let before_x = controlled_x(&mut host);
        let view = old
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        assert!(
            host.drive(
                clock.now(),
                Some(&thrum_render::runtime::SurfaceOutput {
                    view: &view,
                    extent: [640, 360],
                }),
            )
            .expect("submit before device loss")
            .submitted
        );
        let pending = host.pending_frames();
        let dropped = host.dropped_reports();
        assert!(pending > 0, "replace a host with unretired GPU work");
        old.device.destroy();
        controls
            .set_controls([1.0, 0.0, 0.0])
            .expect("controls remain usable without rendering");
        // No call into the destroyed device is required to install its successor.
        host.publish_device(&mut candidate)
            .expect("replace only GPU resources");
        assert_eq!(host.camera_orientation(), [orientation[0], 0.13]);
        assert_eq!(host.pending_frames(), 0);
        assert!(host.dropped_reports() >= dropped + u64::try_from(pending).expect("bounded slots"));
        assert_eq!(
            controls.check_health().expect("same paused owner"),
            paused.id.tick
        );
        let (restored, sample) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &replacement.device,
            &replacement.queue,
            &replacement.target,
        );
        assert_eq!(sample.tick, paused.id.tick);
        assert_eq!(sample.presentation_alpha, 1.0);
        assert!(sample.submission_order > prior.submission_order);
        assert_eq!(sample.visual_revision, prior.visual_revision);
        assert_eq!(
            sample.uploaded_rows, 0,
            "installation already uploaded the unchanged paused scene"
        );
        let (consecutive, stable_sample) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &replacement.device,
            &replacement.queue,
            &replacement.target,
        );
        assert_eq!(stable_sample.tick, paused.id.tick);
        assert_eq!(
            consecutive, restored,
            "consecutive replacement frames are identical"
        );
        let peak = expected
            .iter()
            .zip(&restored)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .expect("pixels");
        assert!(
            peak <= 1,
            "replacement changed fixed-view pixels by {peak} SDR codes"
        );
        if overlay == DisplayOverlay::ExposureZones {
            assert_eq!(
                peak, 0,
                "the replacement device must redraw the same zone codes"
            );
        }
        eprintln!(
            "recovery paused: peak_sdr_codes={peak}, tick={}, uploaded_rows={}, abandoned_reports={}",
            sample.tick,
            sample.uploaded_rows,
            host.dropped_reports() - dropped
        );
        let resumed = transition(&mut host, &controls, WorldLifecycle::Resume);
        assert_eq!(resumed.id, paused.id);
        assert_eq!(resumed.timeline, paused.timeline);
        let committed = clock
            .step(TICK, resumed.id.tick, || controls.check_health())
            .expect("resumed commit");
        let next = transition(&mut host, &controls, WorldLifecycle::Pause);
        assert_eq!(next.id.epoch, paused.id.epoch);
        assert_eq!(next.timeline, paused.timeline);
        assert!(next.id.tick > paused.id.tick);
        assert_eq!(next.id.tick, committed);
        let (moved, resumed_sample) = draw(
            &mut host,
            clock.now(),
            committed,
            &replacement.device,
            &replacement.queue,
            &replacement.target,
        );
        assert_eq!(resumed_sample.tick, committed);
        assert_ne!(moved, restored, "moving entities resume in the same world");
        assert!(
            controlled_x(&mut host) > before_x,
            "held input reached the controlled actor after GPU replacement"
        );
        let label = match (midnight, overlay) {
            (_, DisplayOverlay::TemporalInputs) => "recovery-temporal",
            (_, DisplayOverlay::TracedGeometry) => "recovery-traced",
            (_, DisplayOverlay::TracedReflection) => "recovery-reflection",
            (_, DisplayOverlay::ExposureZones) => "recovery-zones",
            (_, DisplayOverlay::Motion) => "recovery-motion",
            (true, DisplayOverlay::Off | DisplayOverlay::Undithered) => "recovery-midnight",
            (false, DisplayOverlay::Off | DisplayOverlay::Undithered) => "recovery",
        };
        retain(&format!("{label}-before"), &expected);
        retain(&format!("{label}-after"), &restored);
        retain(&format!("{label}-resumed"), &moved);
    });
}

#[test]
fn running_world_advances_while_its_destroyed_gpu_is_replaced() {
    let Some(test_gpu) = thrum_test_support::gpu(
        "running_world_advances_while_its_destroyed_gpu_is_replaced",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let old = Gpu::new(&test_gpu, 11).await;
        let host = GameSetup::default()
            .prepare(&old.device, &old.queue, &old.capabilities, config())
            .await
            .expect("platform generation is not fixed at one");
        let clock = ResidentClock::new(Duration::ZERO);
        let (mut host, controls) = resident(host, &clock);
        assert_eq!(host.device_capabilities().generation(), 11);
        let baseline = transition(&mut host, &controls, WorldLifecycle::Pause);
        let resumed = transition(&mut host, &controls, WorldLifecycle::Resume);
        assert_eq!(resumed.id, baseline.id);
        assert_eq!(resumed.timeline, baseline.timeline);
        old.device.destroy();
        controls
            .set_controls([0.5, 0.0, 0.0])
            .expect("input while GPU unavailable");
        let unavailable = controls.check_health().expect("world healthy after loss");
        assert_eq!(unavailable, resumed.id.tick);
        // Only the resident owner can commit this tick. Neither device
        // preparation nor rendering runs until the owner reports it.
        let committed = clock
            .step(TICK, unavailable, || controls.check_health())
            .expect("resident commit while GPU unavailable");
        let inputs = host.device_prepare_inputs().expect("CPU recovery inputs");
        let replacement = Gpu::new(&test_gpu.fresh_adapter(), 12).await;
        let mut candidate = inputs
            .prepare(
                &replacement.capabilities,
                &replacement.queue,
                Some(surface()),
            )
            .await
            .expect("prepare successor after destruction");
        host.publish_device(&mut candidate)
            .expect("retain running owner");
        assert_eq!(host.device_capabilities().generation(), 12);
        assert_eq!(
            controls.check_health().expect("same running owner"),
            committed
        );
        // Draw the committed endpoint, not a blend at the tick's due time.
        let paused = transition(&mut host, &controls, WorldLifecycle::Pause);
        assert_eq!(paused.id.epoch, resumed.id.epoch);
        assert_eq!(paused.timeline, resumed.timeline);
        assert_eq!(paused.id.tick, committed);
        let (pixels, sample) = draw(
            &mut host,
            clock.now(),
            committed,
            &replacement.device,
            &replacement.queue,
            &replacement.target,
        );
        assert_eq!(sample.observation, TICK);
        assert_eq!(sample.presentation_alpha, 1.0);
        eprintln!(
            "recovery running: device=11->12, resumed_tick={}, destroyed_device_tick={unavailable}, committed_before_replacement={committed}, epoch={:?}, timeline={}, frame_tick={}, observation_ns={}, submission={}, opaque_nonblank=true",
            resumed.id.tick,
            paused.id.epoch,
            paused.timeline,
            sample.tick,
            sample.observation.as_nanos(),
            sample.submission_order
        );
        retain("recovery-running", &pixels);
    });
}

/// The mixed field keeps its authored meshes through device loss: the
/// replacement prepares the same per-slot selection from the retained scene
/// and redraws the paused frame unchanged, then the world resumes on it.
#[cfg(feature = "proving")]
#[test]
fn mixed_mesh_field_keeps_its_meshes_through_gpu_replacement() {
    let Some(test_gpu) = thrum_test_support::gpu(
        "mixed_mesh_field_keeps_its_meshes_through_gpu_replacement",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let old = Gpu::new(&test_gpu, 21).await;
        let mut host = GameSetup {
            sprite_scale: None,
            sprite_probe: None,
            sprite_rows: None,
            cooked_mesh_rows: crate::MeshRowSource::Code,
            clouds: crate::CloudSelection::Off,
            cloud_weather: crate::clouds::initial_state().parameters(),
            #[cfg(feature = "proving")]
            cloud_initial_time: 0.0,
            display_overlay: DisplayOverlay::Off,
            reconstruction: thrum_render::synthetic::Reconstruction::Off,
            diagnostic_clouds: false,
            content: crate::GameContent::Field,
            exit_entities: crate::ExitEntities::Draw,
            camera_culling: thrum_render::synthetic::CullMode::Frustum,
            valley_stars: false,
            route_overlay: crate::RouteOverlay::Off,
            field_meshes: true,
            ..GameSetup::default()
        }
        .prepare(&old.device, &old.queue, &old.capabilities, config())
        .await
        .expect("mixed-mesh field");
        // Prepare a moving flythrough sample before handing it to the resident world.
        // Test runner scheduling must not determine which ticks enter the clock.
        let tick_hz = u64::from(thrum_core::ClockConfig::default().tick_hz.get());
        let tick_time = |tick: u64| Duration::from_nanos((1_000_000_000 * tick).div_ceil(tick_hz));
        for tick in 1..=30 {
            let report = host
                .advance_without_rendering(tick_time(tick))
                .expect("advance the fixture");
            assert_eq!(report.tick, tick);
            assert_eq!(report.overload, None);
        }
        host.world_mut()
            .pause()
            .expect("pause at the prepared tick");
        let clock = ResidentClock::new(tick_time(30));
        let (mut host, controls) = resident(host, &clock);
        let paused = transition(&mut host, &controls, WorldLifecycle::Pause);
        assert_eq!(paused.id.tick, 30);
        let (before, _) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &old.device,
            &old.queue,
            &old.target,
        );
        let inputs = host.device_prepare_inputs().expect("retained CPU inputs");
        old.device.destroy();
        let replacement = Gpu::new(&test_gpu.fresh_adapter(), 22).await;
        let mut candidate = inputs
            .prepare(
                &replacement.capabilities,
                &replacement.queue,
                Some(surface()),
            )
            .await
            .expect("replacement after destruction");
        host.publish_device(&mut candidate)
            .expect("replace only GPU resources");
        let (restored, sample) = draw(
            &mut host,
            clock.now(),
            paused.id.tick,
            &replacement.device,
            &replacement.queue,
            &replacement.target,
        );
        assert_eq!(sample.tick, paused.id.tick);
        let peak = before
            .iter()
            .zip(&restored)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .expect("pixels");
        let differing = before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(restored.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        eprintln!(
            "mixed field recovery: tick={}, peak_sdr_codes={peak}, differing_px={differing}",
            sample.tick
        );
        assert!(
            peak <= 1,
            "the replacement redraws the same meshes: {peak} codes over {differing} px"
        );
        let resumed = transition(&mut host, &controls, WorldLifecycle::Resume);
        assert_eq!(resumed.id, paused.id);
        assert_eq!(resumed.timeline, paused.timeline);
        let committed = clock
            .step(TICK, resumed.id.tick, || controls.check_health())
            .expect("resumed commit");
        // A tick's due instant shows the previous mover endpoint. Sample between
        // due ticks so the submitted pixels also witness the resumed motion.
        clock.advance(TICK / 2);
        let (moved, resumed_sample) = draw(
            &mut host,
            clock.now(),
            committed,
            &replacement.device,
            &replacement.queue,
            &replacement.target,
        );
        assert_eq!(resumed_sample.tick, committed);
        assert!(
            moved != restored,
            "the flythrough resumes on the replacement"
        );
        eprintln!(
            "mixed field resumed: authority_tick={committed}, frame_tick={}, replacement_generation=22",
            resumed_sample.tick
        );
        retain("mixed-field-recovery-before", &before);
        retain("mixed-field-recovery-after", &restored);
        retain("mixed-field-recovery-resumed", &moved);
    });
}
