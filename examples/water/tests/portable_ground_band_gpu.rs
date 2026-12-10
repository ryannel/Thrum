//! Under Ground weather on WebGPU's portable limits, the water chooses whether it reads the
//! Ground band: the mapped surface with its mirror, caustics, foam and standing film omits it
//! to fit, and says so; a water whose bindings fit with the band reads it.

#[cfg(target_os = "macos")]
use crate::support::{Fixture, island::with_cooked_island};

#[cfg(target_os = "macos")]
fn portable_draw(
    gpu: &thrum_test_support::Gpu,
    scene: water_scene::clouds::Scene,
) -> (thrum_water::WaterReport, Vec<String>) {
    let adapter = gpu.fresh_adapter();
    let (device, queue) = adapter.device(
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    );
    let limits = device.limits();
    assert_eq!(
        (
            limits.max_sampled_textures_per_shader_stage,
            limits.max_uniform_buffers_per_shader_stage
        ),
        (16, 12),
        "WebGPU's portable per-stage limits"
    );
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let caps =
        thrum_render::capabilities::DeviceCapabilities::capture(&adapter.adapter, &device, 1);
    let mut f = Fixture::prepare((device, queue, caps), [192, 108], scene.game, scene.report);
    f.warm_cooked();
    f.frame_without_timings(2.0);
    f.frame_without_timings(2.0 + 1.0 / 60.0);
    f.finish_tick_queries();
    let passes = f
        .host
        .scene_graph()
        .expect("water scene graph")
        .pass_names()
        .map(str::to_owned)
        .collect();
    if let Some(error) = pollster::block_on(validation.pop()) {
        panic!("portable water under Ground weather: {error}");
    }
    let report = f.report.lock().expect("water report").clone();
    (report, passes)
}

thrum_test_support::macos_gpu_test! {
fn water_fits_the_portable_binding_budget_under_ground_weather() {
    use water_scene::clouds::Selection;

    let name = "portable_ground_band_gpu::water_fits_the_portable_binding_budget_under_ground_weather";
    let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    with_cooked_island(name, || {
        let mist = Selection::from_query("?clouds=dawn-mist").expect("dawn mist");
        let river = mist.build_ground_river().expect("forest river water under Ground weather");
        let (report, passes) = portable_draw(&gpu, river);
        eprintln!("river passes: {passes:?}");
        eprintln!("river resources: {:?}", report.resources.iter().map(|(n, _)| n).collect::<Vec<_>>());
        assert_eq!(report.surface_reads_ground_band, Some(false), "the full water omits the band to fit");

        let lake = mist.build(false, true).expect("island lake under Ground weather");
        let (report, passes) = portable_draw(&gpu, lake);
        eprintln!("lake passes: {passes:?}");
        assert_eq!(report.surface_reads_ground_band, Some(true), "a water that fits reads the band");
    });
}
}
