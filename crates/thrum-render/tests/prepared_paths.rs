//! Mac Metal preparation, with platform facts forced at their renderer boundary.
use crate::support;

use std::{io::Write, sync::atomic::AtomicBool, time::Duration};
use thrum_render::{
    governor::{DisplayRecord, ThermalState},
    present::SurfaceProfile,
    runtime::{CreationPhase, CreationReport, FrameConfig, FrameSample, SurfaceOutput},
    synthetic::{FrameLighting, Reconstruction, SyntheticLight, SyntheticScene},
};
use thrum_test_support::{Opened, Profile, Restriction};

const EXTENT: [u32; 2] = [64, 64];
const RESIZED: [u32; 2] = [96, 48];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

fn profile(extent: [u32; 2]) -> SurfaceProfile {
    SurfaceProfile {
        format: FORMAT,
        extent,
    }
}

fn lighting() -> FrameLighting {
    FrameLighting::Diagnostic(SyntheticLight::default())
}

fn open(name: &str) -> Option<Opened> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let mut gpu = thrum_test_support::open(
        name,
        Some(wgpu::Backend::Metal),
        Profile::Native,
        &Restriction::default(),
    )
    .expect("prepared paths require actual Metal");
    gpu.capabilities = gpu
        .capabilities
        .with_recipe_override("apple-tile")
        .expect("Apple tile");
    Some(gpu)
}

fn ready(gpu: &Opened) -> support::Host {
    let mut scene = SyntheticScene::grid(1).expect("fixture");
    scene.sun_shadows = false;
    scene.view = scene.view.with_metalfx();
    let host = pollster::block_on(support::host_with_config_exact(
        &gpu.capabilities,
        &gpu.queue,
        scene,
        lighting(),
        FrameConfig {
            render_extent: EXTENT,
            surface: Some(profile(EXTENT)),
        },
    ));
    assert_eq!(host.reconstruction(), Reconstruction::MetalFx);
    let report = host.creation_report();
    assert!(report.ready && report.frames == 0);
    assert!(report.pipeline_events(CreationPhase::Build) > 0, "{report}");
    assert_eq!(report.native_events(CreationPhase::Build), 1, "{report}");
    host
}

fn draw(host: &mut support::Host, view: &wgpu::TextureView, extent: [u32; 2]) -> FrameSample {
    let frame = host
        .drive(Duration::ZERO, Some(&SurfaceOutput { view, extent }))
        .expect("draw");
    assert!(frame.submitted && frame.surface_presented, "{frame:?}");
    completed_draw(host)
}

fn completed_draw(host: &mut support::Host) -> FrameSample {
    thrum_test_support::wait::until("Metal draw", Duration::from_secs(10), || {
        host.poll_completed().expect("Metal completion")
    })
}

fn receipt(name: &str, before: &CreationReport, after: &CreationReport) {
    writeln!(
        std::io::stdout().lock(),
        "{name}\n  before {before}\n  after  {after}"
    )
    .expect("receipt");
}

fn unchanged_creations(before: &CreationReport, after: &CreationReport) {
    assert_eq!(before.pipelines, after.pipelines, "{after}");
    assert_eq!(before.rows, after.rows, "{after}");
    assert_eq!(before.native_creations, after.native_creations, "{after}");
    assert_eq!(after.violations, 0, "{after}");
}

#[cfg(target_os = "macos")]
#[test]
fn replaced_surface_lease_reuses_ready_scene_and_history() {
    use objc2::rc::Retained;
    use objc2_quartz_core::CAMetalLayer;
    use thrum_render::{capabilities::configure_surface_once, runtime::SurfaceLease};

    let gpu = open("surface replacement").expect("Mac Metal");
    let layer = CAMetalLayer::new();
    #[expect(
        unsafe_code,
        reason = "the retained CAMetalLayer outlives the wgpu surface"
    )]
    // SAFETY: The pointer names a live CAMetalLayer retained until after the surface drops.
    let surface = unsafe {
        let layer = Retained::as_ptr(&layer).cast_mut().cast();
        gpu.gpu
            .instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
    }
    .expect("Metal surface");
    let config = wgpu::SurfaceConfiguration {
        format: FORMAT,
        color_space: wgpu::SurfaceColorSpace::Auto,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        width: EXTENT[0],
        height: EXTENT[1],
        desired_maximum_frame_latency: 2,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: wgpu::CompositeAlphaMode::Opaque,
        view_formats: vec![],
    };
    let configure = || configure_surface_once(&surface, &gpu.device, &config);
    configure().expect("initial surface configuration");
    let mut host = ready(&gpu);
    let submit = |host: &mut support::Host| {
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            other => panic!("expected a Metal drawable, got {other:?}"),
        };
        let extent = [frame.texture.width(), frame.texture.height()];
        assert_eq!(extent, EXTENT);
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let report = host
            .drive(
                Duration::ZERO,
                Some(&SurfaceOutput {
                    view: &view,
                    extent,
                }),
            )
            .expect("surface draw");
        assert!(report.submitted && report.surface_presented, "{report:?}");
        drop(view);
        gpu.queue.present(frame);
    };
    let mut lease = SurfaceLease::new(1, false);
    submit(&mut host);
    lease.observe(2);
    assert!(lease.pending());
    assert_eq!(host.pending_frames(), 1);
    assert!(
        lease
            .recover(false, host.pending_frames(), || panic!(
                "configure while a frame is pending"
            ))
            .is_none()
    );
    let first = completed_draw(&mut host);
    let before = host.creation_checkpoint();
    let mut configure_calls = 0;
    lease
        .recover(false, host.pending_frames(), || {
            configure_calls += 1;
            configure()
        })
        .expect("lease replacement enters configure")
        .expect("replacement configured at the committed extent");
    assert_eq!(configure_calls, 1);
    assert!(!lease.pending() && !lease.refused(2));
    submit(&mut host);
    let next = completed_draw(&mut host);
    let after = host.creation_checkpoint();
    receipt(
        "Metal surface lease 1 -> 2, same-extent configure and first present",
        &before,
        &after,
    );
    assert_eq!(next.render_extent, first.render_extent);
    assert_eq!(next.history_identity[1], first.history_identity[0]);
    assert_eq!(after.generation, before.generation);
    unchanged_creations(&before, &after);
}

/// A shell encodes, waits for the display to hand over a drawable and then submits. That wait is as
/// long as the display likes, and says nothing of how much the processor has to do.
#[test]
fn the_wait_for_a_drawable_is_not_the_processors_work() {
    let Some(gpu) = open("drawable wait") else {
        return;
    };
    let output = support::drawable(&gpu.device, FORMAT, EXTENT);
    let mut host = ready(&gpu);
    let waited = Duration::from_millis(40);
    let advanced = host.advance(Duration::ZERO).expect("advance");
    let encoded = advanced.encode_scene().expect("encode");
    std::thread::sleep(waited);
    let surface = SurfaceOutput {
        view: &output,
        extent: EXTENT,
    };
    assert!(encoded.submit(Some(&surface)).expect("submit").submitted);
    let sample = completed_draw(&mut host);
    assert!(sample.surface_wait >= waited, "{:?}", sample.surface_wait);
    assert!(sample.wall >= sample.surface_wait + sample.render_cpu);
}

#[test]
fn forced_refresh_changes_the_budget_and_keeps_render_quality() {
    let Some(gpu) = open("refresh change") else {
        return;
    };
    let output = support::drawable(&gpu.device, FORMAT, EXTENT);
    let mut host = ready(&gpu);
    let display = DisplayRecord {
        interval: Duration::from_millis(500),
        thermal: ThermalState::Nominal,
    };
    assert!(host.enable_governor(display));
    let previous = draw(&mut host, &output, EXTENT);
    let before = host.creation_checkpoint();
    let changed = DisplayRecord {
        interval: Duration::from_millis(250),
        ..display
    };
    host.governor_display(changed, false);
    let next = draw(&mut host, &output, EXTENT);
    let old = previous.governor.unwrap();
    let new = next.governor.unwrap();
    assert!(new.budget < old.budget);
    assert_eq!(new.display.interval, changed.interval);
    assert_eq!(new.state.scale, old.state.scale);
    assert_eq!(new.state.tier, old.state.tier);
    assert_eq!(new.knobs, old.knobs);
    assert_eq!(host.display_headroom().to_bits(), 1.0_f32.to_bits());
    assert_eq!(next.render_extent, previous.render_extent);
    assert_eq!(next.history_identity[1], previous.history_identity[0]);
    let after = host.creation_checkpoint();
    receipt("forced refresh", &before, &after);
    unchanged_creations(&before, &after);
}

#[test]
fn forced_display_move_updates_only_headroom() {
    let Some(gpu) = open("display move") else {
        return;
    };
    let output = support::drawable(&gpu.device, FORMAT, EXTENT);
    let mut host = ready(&gpu);
    assert!(host.is_edr());
    let display = DisplayRecord {
        interval: Duration::from_millis(500),
        thermal: ThermalState::Nominal,
    };
    assert!(host.enable_governor(display));
    let previous = draw(&mut host, &output, EXTENT);
    let before = host.creation_checkpoint();
    host.set_display_headroom(2.0);
    let next = draw(&mut host, &output, EXTENT);
    assert_eq!(host.display_headroom().to_bits(), 2.0_f32.to_bits());
    assert_eq!(next.render_extent, previous.render_extent);
    assert_eq!(next.history_identity[1], previous.history_identity[0]);
    let old = previous.governor.unwrap();
    let new = next.governor.unwrap();
    assert_eq!(new.budget, old.budget);
    assert_eq!(new.state.scale, old.state.scale);
    assert_eq!(new.state.tier, old.state.tier);
    assert_eq!(new.knobs, old.knobs);
    let after = host.creation_checkpoint();
    receipt("forced display move", &before, &after);
    unchanged_creations(&before, &after);
}

#[test]
fn metalfx_resize_builds_only_on_the_extent_worker() {
    let Some(gpu) = open("MetalFX resize") else {
        return;
    };
    let old = support::drawable(&gpu.device, FORMAT, EXTENT);
    let output = support::drawable(&gpu.device, FORMAT, RESIZED);
    let mut host = ready(&gpu);
    draw(&mut host, &old, EXTENT);
    let before = host.creation_checkpoint();
    let inputs = host.extent_prepare_inputs(RESIZED).expect("extent inputs");
    let worker = std::thread::Builder::new()
        .name("extent worker".into())
        .spawn(move || {
            inputs
                .build(&AtomicBool::new(false))
                .expect("extent build")
                .expect("extent candidate")
        })
        .expect("worker");
    let candidate = worker.join().expect("worker result");
    let built = host.creation_checkpoint();
    assert_eq!(built.pipelines, before.pipelines, "{built}");
    assert_eq!(
        built.native_events(CreationPhase::GenerationBuild),
        1,
        "{built}"
    );
    assert!(host.publish_extent(candidate));
    let next = draw(&mut host, &output, RESIZED);
    let after = host.creation_checkpoint();
    receipt("MetalFX resize", &before, &after);
    assert_eq!(host.reconstruction(), Reconstruction::MetalFx);
    assert_eq!(next.render_extent, RESIZED);
    assert_eq!(next.history_identity[1], 0);
    assert_eq!(before.pipelines, after.pipelines, "{after}");
    assert_eq!(
        after.native_events(CreationPhase::GenerationBuild),
        1,
        "{after}"
    );
    let native = after.native_creations.last().unwrap();
    assert_eq!(
        (native.thread.as_str(), native.phase),
        ("extent worker", CreationPhase::GenerationBuild)
    );
    assert!(
        after.phase(CreationPhase::GenerationBuild).textures > 0,
        "{after}"
    );
    assert_eq!(built.native_creations, after.native_creations, "{after}");
    for row in after
        .rows
        .iter()
        .filter(|row| row.phase == CreationPhase::Play)
    {
        let counts = row.counts;
        assert_eq!(row.thread, std::thread::current().name().unwrap());
        assert_eq!(row.unattributed, 0);
        assert_eq!(counts.shader_modules, 0);
        assert!(
            [
                counts.textures,
                counts.texture_views,
                counts.bind_groups,
                counts.samplers,
                counts.query_sets
            ]
            .into_iter()
            .all(|delta| delta <= 0),
            "{after}"
        );
    }
    assert_eq!(after.violations, 0);
}

#[test]
fn lost_device_rebuilds_a_separate_generation_before_play() {
    let Some(gpu) = open("device recovery") else {
        return;
    };
    let mut host = ready(&gpu);
    let output = support::drawable(&gpu.device, FORMAT, EXTENT);
    draw(&mut host, &output, EXTENT);
    let before = host.creation_checkpoint();
    let inputs = host
        .device_prepare_inputs()
        .expect("retain device preparation inputs");
    gpu.device.destroy();
    let (device, queue, capabilities) = gpu
        .gpu
        .fresh_adapter()
        .device_with_hardware(Profile::Native, &Restriction::default(), 2, &[])
        .expect("replacement device");
    let capabilities = capabilities
        .with_recipe_override("apple-tile")
        .expect("replacement Apple tile");
    let output = support::drawable(&device, FORMAT, EXTENT);
    let mut candidate =
        pollster::block_on(inputs.prepare(&capabilities, &queue, Some(profile(EXTENT))))
            .expect("recovery preparation");
    assert_eq!(
        host.creation_report().generation,
        1,
        "preparing is not publishing"
    );
    host.publish_device(&mut candidate)
        .expect("publish the prepared device");
    let retired = host.retired_creation_report().unwrap();
    assert_eq!(
        (retired.generation, retired.ready, retired.frames),
        (1, true, 1)
    );
    assert_eq!(retired.pipelines, before.pipelines);
    let ready = host.creation_checkpoint();
    assert_eq!((ready.generation, ready.ready, ready.frames), (2, true, 0));
    assert!(
        ready.pipeline_events(CreationPhase::Recovery) > 0,
        "{ready}"
    );
    assert!(
        ready
            .pipelines
            .iter()
            .all(|row| row.phase == CreationPhase::Recovery
                && row.thread == std::thread::current().name().unwrap()
                && row.label != "unscoped"),
        "{ready}"
    );
    assert_eq!(ready.native_events(CreationPhase::Recovery), 1);
    assert_eq!(draw(&mut host, &output, EXTENT).history_identity[1], 0);
    let after = host.creation_checkpoint();
    receipt("device recovery readiness", &ready, &after);
    unchanged_creations(&ready, &after);
}
