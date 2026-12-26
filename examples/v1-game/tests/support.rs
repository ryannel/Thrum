//! Shared native devices and state-script runner for the effect diagnostics.
use std::path::Path;

/// The cooked game the cooked tests build.
pub(crate) mod cooked;
pub(crate) mod cooked_endpoint;

/// The valley's clouds in finer maps that are made again every few ticks, so a short test sees every
/// kind of refresh.
pub(crate) fn quick_maps() -> thrum_clouds::ShadeConfig {
    let mut config = v1_game::clouds::shade_config();
    config.volume = thrum_clouds::WeatherVolumeProfile::default();
    config.weather = thrum_clouds::WeatherProfile {
        size: 256,
        texels: vec![20.0, 80.0, 320.0, 1600.0],
        maximum_age: 0.5,
    };
    config.sun.size = 256;
    config.sun.levels = [(80.0, 96, 8.0), (320.0, 128, 32.0), (1600.0, 128, 128.0)].map(
        |(texel, slices, ticks)| thrum_clouds::SunLevel {
            texel,
            slices,
            maximum_age: ticks / 120.0,
        },
    );
    config
}

/// Engine-owned presentation texture for submitted display-frame tests.
pub(crate) fn presentation(
    device: &wgpu::Device,
    extent: [u32; 2],
) -> (wgpu::TextureView, thrum_render::present::SurfaceProfile) {
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test engine presentation"),
        size: wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    (
        texture.create_view(&wgpu::TextureViewDescriptor::default()),
        thrum_render::present::SurfaceProfile { format, extent },
    )
}

/// Prepare a real diagnostic device using the existing state-test request policy.
/// # Panics
/// Panics when the target adapter, device or selected recipe is unavailable.
pub(crate) fn device(
    gpu: &thrum_test_support::Gpu,
    recipe: &str,
    timing: bool,
) -> (
    wgpu::Instance,
    wgpu::Device,
    wgpu::Queue,
    thrum_render::capabilities::DeviceCapabilities,
) {
    let (device, queue, caps) = gpu
        .device_with_hardware(
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: (!timing).then_some(wgpu::Features::empty()),
                ..Default::default()
            },
            1,
            &[],
        )
        .expect("admitted effect test device");
    let caps = caps.with_recipe_override(recipe).expect("target recipe");
    (gpu.instance.clone(), device, queue, caps)
}

/// Run the state, cadence and recovery script on every native recipe.
/// # Panics
/// Panics if target setup, a submitted result or evidence storage fails.
pub(crate) fn run(record_name: &str) {
    let Some(gpu) = thrum_test_support::gpu(record_name, None) else {
        return;
    };
    pollster::block_on(async {
        let recipes: &[&str] = if cfg!(target_os = "macos") {
            &["portable", "apple-tile"]
        } else {
            &["portable"]
        };
        let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/effect-graph-m2");
        std::fs::create_dir_all(&output).expect("evidence directory");
        let mut records = Vec::new();
        for recipe in recipes {
            let (instance, device, queue, caps) = device(&gpu.fresh_adapter(), recipe, true);
            let record = Box::pin(v1_game::effect::qualification::run(
                &device, &queue, &caps, &instance,
            ))
            .await
            .expect("every-texel state, cadence and recovery script");
            assert!(
                record.contains("cadence-run:14:exact"),
                "runtime cadence boundary was exercised"
            );
            std::fs::write(output.join(format!("{record_name}-{recipe}.txt")), &record)
                .expect("recipe record");
            records.push(format!("{recipe}: {record}"));
        }
        std::fs::write(
            output.join(format!("{record_name}-record.txt")),
            records.join("\n"),
        )
        .expect("target record");
    });
}
