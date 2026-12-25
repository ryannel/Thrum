//! Haze scales only the solar part of the lent aerial decode.
mod low_sun;
mod overcast;
use crate::support;
use crate::world_light_fixture;

use std::time::Duration;
use thrum_render::{
    atmosphere::AtmosphereFrame, present::SurfaceProfile, runtime::SurfaceOutput,
    synthetic::FrameLighting,
};
use world_light_fixture::{BINDINGS, prepare, prepare_host, probe};

fn clear(_: u32, _: u32, _: u32, _: u32) -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}
fn overlay(_: u32, _: u32, _: u32, _: u32) -> [f32; 4] {
    [0.0, 0.0, 0.0, 0.375]
}

async fn clear_exposure_follows_falling_sun(gpu: &thrum_test_support::Opened) {
    let frame = |solar_irradiance| {
        AtmosphereFrame::new([0.0, 1.0, 0.0], solar_irradiance, [1.0; 3], 40.0, 1)
            .expect("clear day")
    };
    let extent = [8, 8];
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let surface = Some(SurfaceProfile { format, extent });
    let output = support::drawable(&gpu.device, format, extent);
    let (base, _) = prepare_host(gpu, frame(4_000.0), None, surface).await;
    let (identity, _) = prepare_host(gpu, frame(4_000.0), Some(clear), surface).await;
    let mut hosts = [base, identity];
    for host in &mut hosts {
        let source = host.source_mut();
        source.view = source
            .view
            .with_incident_exposure(0.0, -12.0, 18.0)
            .expect("incident meter");
        host.enable_submitted_capture(1).expect("open capture");
    }
    let mut previous_ev = None;
    for (step, irradiance) in [(0, 4_000.0), (1, 2_000.0), (2, 1_000.0)] {
        let [base, identity] = hosts.each_mut().map(|host| {
            host.continuous_source_mut().lighting = FrameLighting::Atmosphere(frame(irradiance));
            assert!(
                host.drive(
                    Duration::from_millis(step * 16),
                    Some(&SurfaceOutput {
                        view: &output,
                        extent
                    }),
                )
                .expect("submit frame")
                .submitted
            );
            thrum_test_support::wait::until("clear-sky submission", Duration::from_secs(5), || {
                gpu.device.poll(wgpu::PollType::Poll).expect("poll Metal");
                host.try_submitted_image().expect("read submitted pixels")
            })
        });
        let base_exposure = base.exposure_gpu_words.expect("ordinary exposure");
        let overlay_exposure = identity.exposure_gpu_words.expect("overlay exposure");
        assert_eq!(base_exposure, overlay_exposure, "step {step}");
        assert_eq!(base.rgba, identity.rgba, "step {step}");
        let ev = f32::from_bits(base_exposure[2]);
        if let Some(previous_ev) = previous_ev {
            assert!(ev < previous_ev - 0.5, "fixture must change exposure");
        }
        previous_ev = Some(ev);
    }
}

// A uniform layer of known transmission has an analytic projected
// open fraction. A local Sun shadow does not enter that fraction.
async fn broad_cover_changes_only_display_gain(gpu: &thrum_test_support::Opened) {
    let frame =
        AtmosphereFrame::new([0.0, 1.0, 0.0], 70_000.0, [1.0; 3], 40.0, 1).expect("overcast noon");
    let extent = [8, 8];
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let surface = Some(SurfaceProfile { format, extent });
    let output = support::drawable(&gpu.device, format, extent);
    let mut samples = Vec::new();
    for adapt in [false, true] {
        let (mut host, _) = prepare_host(gpu, frame, Some(overlay), surface).await;
        let source = host.source_mut();
        let meter = source
            .view
            .with_incident_exposure(0.0, -12.0, 18.0)
            .expect("overcast meter");
        source.view = if adapt {
            meter.with_overcast_adaptation().expect("overcast policy")
        } else {
            meter
        };
        host.enable_submitted_capture(1)
            .expect("open overcast capture");
        assert!(
            host.drive(
                Duration::ZERO,
                Some(&SurfaceOutput {
                    view: &output,
                    extent
                })
            )
            .expect("submit overcast sky")
            .submitted
        );
        let sample =
            thrum_test_support::wait::until("overcast submission", Duration::from_secs(5), || {
                gpu.device.poll(wgpu::PollType::Poll).expect("poll Metal");
                host.try_submitted_image().expect("overcast readback")
            });
        samples.push(sample.exposure_gpu_words.expect("incident meter"));
    }
    let plain = samples[0];
    let adapted = samples[1];
    assert_eq!(plain[0], adapted[0], "HDR storage");
    assert_eq!(plain[3], adapted[3], "metered lux");
    assert_eq!(plain[4..], adapted[4..], "exposure metadata");
    let gain = f32::from_bits(plain[2]) - f32::from_bits(adapted[2]);
    assert!(
        (gain + 0.5 * 0.375_f32.log2()).abs() < 0.001,
        "gain = {gain} stops"
    );
}

// The light under clouds is eased from picture to picture. A flash or a blink is not.
async fn stops_asked_for_under_cloud_show_at_once(gpu: &thrum_test_support::Opened) {
    let frame =
        AtmosphereFrame::new([0.0, 1.0, 0.0], 70_000.0, [1.0; 3], 40.0, 1).expect("overcast noon");
    let extent = [8, 8];
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let surface = Some(SurfaceProfile { format, extent });
    let output = support::drawable(&gpu.device, format, extent);
    let (mut host, _) = prepare_host(gpu, frame, Some(overlay), surface).await;
    host.enable_submitted_capture(1).expect("open capture");
    let mut first = None;
    for (step, asked) in [(0, 0.0), (1, 2.0), (2, 0.5), (3, -4.0), (4, -4.0), (5, 0.0)] {
        let source = host.source_mut();
        source.view = source
            .view
            .with_incident_exposure(asked, -12.0 - asked, 18.0 - asked)
            .and_then(thrum_render::synthetic::SyntheticView::with_overcast_adaptation)
            .expect("overcast meter");
        let time = Duration::from_millis(step * 16);
        let view = SurfaceOutput {
            view: &output,
            extent,
        };
        assert!(host.drive(time, Some(&view)).expect("a frame").submitted);
        let sample = thrum_test_support::wait::until("a picture", Duration::from_secs(5), || {
            gpu.device.poll(wgpu::PollType::Poll).expect("poll Metal");
            host.try_submitted_image().expect("overcast readback")
        });
        let words = sample.exposure_gpu_words.expect("incident meter");
        let ev = f32::from_bits(words[2]);
        let first = *first.get_or_insert(ev);
        assert!(
            (first - ev - asked).abs() < 0.001,
            "{asked} stops: {first} to {ev}"
        );
    }
}

#[test]
fn sky_overlay_with_sun_path() {
    if let Some(gpu) = metal() {
        pollster::block_on(combined_lighting(&gpu));
        pollster::block_on(bed_light(&gpu));
        pollster::block_on(overcast::check(&gpu));
    }
}

#[test]
fn clouds_keep_a_low_sun_exposed_as_an_open_sky_is() {
    if let Some(gpu) = metal() {
        pollster::block_on(low_sun::check(&gpu));
    }
}

fn metal() -> Option<thrum_test_support::Opened> {
    let gpu = thrum_test_support::open(
        "overlay lighting",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )?;
    assert_eq!(gpu.gpu.adapter.get_info().backend, wgpu::Backend::Metal);
    Some(gpu)
}

#[test]
fn metal_clear_is_identity_and_clouds_scale_only_solar_scatter() {
    let Some(gpu) = metal() else {
        return;
    };
    let query = format!(
        "{BINDINGS}
@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id:vec3<u32>) {{
    let input = queries[id.x];
    let point = atmosphere.camera_altitude.xyz + vec3(0.0,0.0,input.x);
    let a = environment_aerial(point,vec2(0.5));
    let raw = aerial_sample(input.x,vec2(0.5));
    let start = 2u*id.x;
    output[start] = vec4(a.transmission,environment_light.sky_diffuse[1].w);
    output[start+1u] = vec4(a.scatter,raw.night);
}}"
    );
    let inputs = [
        [100.0, 0.0, 0.0, 0.0],
        [1000.0, 0.0, 0.0, 0.0],
        [25_000.0, 0.0, 0.0, 0.0],
    ];
    pollster::block_on(async {
        clear_exposure_follows_falling_sun(&gpu).await;
        broad_cover_changes_only_display_gain(&gpu).await;
        stops_asked_for_under_cloud_show_at_once(&gpu).await;
        for night in [false, true] {
            let frame = AtmosphereFrame::new([0.0, -0.2, 0.979_795_9], 70_000.0, [1.0; 3], 40.0, 1)
                .expect("twilight");
            let frame = if night { frame.with_nightglow() } else { frame };
            let (base, baseline_pixels) = prepare(&gpu, frame, None).await;
            let (identity, identity_pixels) = prepare(&gpu, frame, Some(clear)).await;
            assert_eq!(
                baseline_pixels, identity_pixels,
                "transparent sky with identity haze"
            );
            let (haze, _) = prepare(&gpu, frame, Some(overlay)).await;
            let sample = |env| probe(&gpu.device, &gpu.queue, env, &inputs, &query, 2);
            let clear = sample(&base);
            let one = sample(&identity);
            let hazy = sample(&haze);
            for ((expected, identity), adjusted) in clear
                .as_chunks::<2>()
                .0
                .iter()
                .zip(one.as_chunks::<2>().0)
                .zip(hazy.as_chunks::<2>().0)
            {
                assert_eq!(expected[0][..3], adjusted[0][..3], "transmittance");
                assert_eq!(identity[0][3].to_bits(), 1.0_f32.to_bits());
                // The two programs are compiled apart and may round the last bit apart.
                for (clear, same) in expected[1].iter().zip(identity[1]) {
                    assert!(
                        (clear - same).abs() <= clear.abs() * 2.0 * f32::EPSILON,
                        "identity aerial decode: {:?} and {:?}",
                        expected[1],
                        identity[1]
                    );
                }
                assert_eq!(
                    expected[1][3].to_bits(),
                    adjusted[1][3].to_bits(),
                    "night term"
                );
                let scale = adjusted[0][3];
                assert!((scale - 0.375).abs() < 0.001);
                for c in 0..3 {
                    let night_radiance = expected[1][3];
                    let reference =
                        (expected[1][c] - night_radiance).mul_add(scale, night_radiance);
                    assert!((reference - adjusted[1][c]).abs() <= reference.abs() * 2e-6 + 1e-8);
                }
            }
            println!(
                "Metal: night={night} haze scale {} in three finite aerial samples",
                hazy[0][3]
            );
        }
        let volume = AtmosphereFrame::new([0.0, 1.0, 0.0], 70_000.0, [1.0; 3], 40.0, 1)
            .expect("noon")
            .with_view_volume();
        let (unscaled, _) = prepare(&gpu, volume, None).await;
        let (registered, _) = prepare(&gpu, volume, Some(overlay)).await;
        assert_eq!(
            probe(&gpu.device, &gpu.queue, &unscaled, &inputs, &query, 2),
            probe(&gpu.device, &gpu.queue, &registered, &inputs, &query, 2),
            "view-volume scenes keep their own solar in-scatter"
        );
    });
}

async fn combined_lighting(gpu: &thrum_test_support::Opened) {
    use thrum_render::{
        atmosphere::{GroundBand, GroundBandMapping, SunOpticalDepth},
        sun_path::SunPathProvider,
        synthetic::SyntheticScene,
    };
    // Small receiver using all four provider bindings, including the mapped window.
    const RECEIVER: &str = "
fn sun_path(point: vec3<f32>, toward_sun: vec3<f32>) -> SunPathSample {
    let uv = point.xz * sun_path_mapping.window.w + vec2<f32>(0.5);
    let column = textureLoad(sun_path_columns, vec2<i32>(0), 0);
    let field = textureSampleLevel(sun_path_field, sun_path_sampler, uv, 0, 0.0);
    return SunPathSample(point, 0.75 + field.x, point.y <= column.x);
}";
    let mut scene = SyntheticScene::grid(1).expect("receiver");
    // Centre the receiver in the fixture camera at 40 m.
    scene.instances[0].current[3] = [0., 40., 1., 1.];
    scene.instances[0].previous = scene.instances[0].current;
    let region = [-100., -100., 100., 100.];
    let band = GroundBand::new(
        [2; 3],
        GroundBandMapping {
            region,
            top_m: 80.,
            border_m: 5.,
            padding: [0.; 2],
        },
        &[[0.4, 0., 1.]; 8],
    )
    .expect("ground fog");
    scene.sun_optical_depth = Some(
        SunOpticalDepth::new([2; 2], &[0.4; 4], 1500., region, 0.1, 1)
            .expect("overhead clouds")
            .with_ground_band(band),
    );
    let frame = AtmosphereFrame::new([0., 1., 0.], 4000., [1.; 3], 40., 1).expect("daylight");
    // The volume supplies near medium instead of the legacy haze multiplier.
    for air in [frame, frame.with_view_volume_medium(1)] {
        for mapped in [false, true] {
            scene.sun_path = mapped.then(|| SunPathProvider::new(RECEIVER, 4, 2));
            let (mut host, _) =
                world_light_fixture::prepare_scene(gpu, air, Some(overlay), None, scene.clone())
                    .await;
            assert_eq!(
                host.capture_pixels()
                    .expect("submit combined lighting")
                    .len(),
                8 * 8 * 4
            );
        }
    }
    // The standard look beside clouds and water asks the light step for one image too many.
    let look = thrum_render::look::Look::standard();
    scene.ambient_occlusion = look.ambient_occlusion;
    scene.global_illumination = look.global_illumination;
    scene.reflections = look.reflections;
    scene.sun_shadows = true;
    let (mut host, _) =
        world_light_fixture::prepare_scene(gpu, frame, Some(overlay), None, scene).await;
    host.capture_pixels().expect("submit the standard look");
    let drawn = host.resolved_look().to_string();
    let bounce = "bounced light probes traced in a shader";
    assert!(drawn.contains(bounce), "{drawn}");
    let reflections = "reflections off (the sky, the ground and the water fill every image";
    assert!(drawn.contains(reflections), "{drawn}");
}

fn fill_fog(surface: &thrum_render::contribution::SceneSurface<'_>) {
    use thrum_render::atmosphere::ViewVolumeMediumTarget;
    let device = surface.device;
    let medium = surface.view_volume_medium_target().expect("fog volume");
    let source = format!(
        "{}
        @compute @workgroup_size(8, 8)
        fn fill(@builtin(global_invocation_id) cell: vec3<u32>) {{
            if any(cell.xy >= textureDimensions(medium_out)) {{ return; }}
            // The first eight layers end at 20 m. Beyond that point the
            // four paths are separated in the band. Leave a diffuse-only
            // control in the outer quarter on the blocked side (right).
            let u = (f32(cell.x) + 0.5) / f32(textureDimensions(medium_out).x);
            let direct = cell.z >= 8u && u < 0.75;
            textureStore(medium_out, vec2<i32>(cell.xy), i32(cell.z),
                vec4(0.01, select(0.0, 0.005, direct), 0.25, 0.0));
        }}",
        medium.shader_source()
    );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("uniform ground fog"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("medium probe"),
        entries: &ViewVolumeMediumTarget::layout_entries(),
    });
    let group = medium.bind(device, &layout);
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("medium probe"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("uniform ground fog"),
        layout: Some(&pipeline_layout),
        module: &shader,
        entry_point: Some("fill"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let size = medium.coefficients.size();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(
            size.width.div_ceil(8),
            size.height.div_ceil(8),
            size.depth_or_array_layers,
        );
    }
    surface.queue.submit([encoder.finish()]);
}

#[test]
fn ground_fog_sun_visibility() {
    let Some(gpu) = metal() else { return };
    let frame = AtmosphereFrame::new([0., 1., 0.], 4000., [1.; 3], 40., 1).expect("daylight");
    // Run the same 80 m sight lines through both provider layouts.
    for air in [
        frame.with_view_volume_medium(1),
        frame.with_logarithmic_view_volume_medium(1),
    ] {
        let [front, open, blocked, diffuse] = pollster::block_on(fog_samples(&gpu, air));
        println!("T, diffuse, red scatter: {blocked:?} {diffuse:?} {front:?} {open:?}");
        assert_eq!(blocked, diffuse);
        for sample in [blocked, front, open] {
            assert!((0.42..0.47).contains(&sample[0]));
            assert!((13.0..14.5).contains(&sample[1]));
            assert_eq!(sample[..2], blocked[..2]);
        }
        assert!(front[2] > blocked[2] && open[2] > front[2]);
    }
    pollster::block_on(thin_blocker_crossing_probe(&gpu));
    pollster::block_on(side_light(&gpu));
}

fn fill_uniform_fog(surface: &thrum_render::contribution::SceneSurface<'_>, direct_coeff: f32) {
    use thrum_render::atmosphere::ViewVolumeMediumTarget;
    let device = surface.device;
    let medium = surface.view_volume_medium_target().expect("fog volume");
    let source = format!(
        "{}
        @compute @workgroup_size(8, 8)
        fn fill(@builtin(global_invocation_id) cell: vec3<u32>) {{
            if any(cell.xy >= textureDimensions(medium_out)) {{ return; }}
            textureStore(medium_out, vec2<i32>(cell.xy), i32(cell.z),
                vec4(0.02, {direct_coeff:?}, 0.20, 0.0));
        }}",
        medium.shader_source()
    );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("uniform crossing fog"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("crossing medium"),
        entries: &ViewVolumeMediumTarget::layout_entries(),
    });
    let group = medium.bind(device, &layout);
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("crossing medium"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("uniform crossing fog"),
        layout: Some(&pipeline_layout),
        module: &shader,
        entry_point: Some("fill"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let size = medium.coefficients.size();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(
            size.width.div_ceil(8),
            size.height.div_ceil(8),
            size.depth_or_array_layers,
        );
    }
    surface.queue.submit([encoder.finish()]);
}

fn fill_crossing_direct(surface: &thrum_render::contribution::SceneSurface<'_>) {
    fill_uniform_fog(surface, 0.06);
}

fn fill_crossing_diffuse_only(surface: &thrum_render::contribution::SceneSurface<'_>) {
    fill_uniform_fog(surface, 0.0);
}

async fn render_crossing_linear(
    gpu: &thrum_test_support::Opened,
    scene: thrum_render::synthetic::SyntheticScene,
    fill: fn(&thrum_render::contribution::SceneSurface<'_>),
    band_tau: f32,
) -> Vec<[f32; 4]> {
    crossing_with_sun(gpu, scene, fill, band_tau, [0.0, 0.087_155_74, 0.996_194_7]).await
}

async fn crossing_with_sun(
    gpu: &thrum_test_support::Opened,
    scene: thrum_render::synthetic::SyntheticScene,
    fill: fn(&thrum_render::contribution::SceneSurface<'_>),
    band_tau: f32,
    sun: [f32; 3],
) -> Vec<[f32; 4]> {
    crossing_with_air(gpu, scene, fill, band_tau, sun)
        .await
        .pixels
}

struct AirFrame {
    pixels: Vec<[f32; 4]>,
    env: thrum_render::atmosphere::EnvironmentProducts,
    gain: f32,
}

async fn crossing_with_air(
    gpu: &thrum_test_support::Opened,
    mut scene: thrum_render::synthetic::SyntheticScene,
    fill: fn(&thrum_render::contribution::SceneSurface<'_>),
    band_tau: f32,
    sun: [f32; 3],
) -> AirFrame {
    use thrum_render::{
        atmosphere::{GroundBand, GroundBandMapping, SunOpticalDepth},
        capabilities::DeviceCapabilities,
        runtime::{CaptureLimits, FrameConfig},
        synthetic::{CaptureSource, SyntheticView},
    };
    let extent = [64, 64];
    let region = [-100., -20., 100., 180.];
    let band = GroundBand::new(
        [2; 3],
        GroundBandMapping {
            region,
            top_m: 100.,
            border_m: 5.,
            padding: [0.; 2],
        },
        &[[band_tau, 0., 1.]; 8],
    )
    .expect("open ground band");
    scene.sun_optical_depth = Some(
        SunOpticalDepth::new([2; 2], &[0.; 4], 1500., region, 0.01, 1)
            .expect("sky")
            .with_ground_band(band),
    );
    scene.view = SyntheticView::perspective(
        [0.0, 40.0, 0.0],
        [0.0, 40.0, 1.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        200_000.0,
    )
    .expect("crossing camera")
    .with_exposure(1.0 / 1024.0)
    .expect("fixed exposure");
    let frame = AtmosphereFrame::new(sun, 40_000.0, [1.0; 3], 40.0, 1)
        .expect("low Sun")
        .with_view_volume_medium(1);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let surface = Some(SurfaceProfile { format, extent });
    let output = support::drawable(&gpu.device, format, extent);
    let caps = DeviceCapabilities::capture(&gpu.gpu.adapter, &gpu.device, 2);
    let mut host = support::host_with_config(
        &caps,
        &gpu.queue,
        scene,
        FrameLighting::Atmosphere(frame),
        FrameConfig {
            render_extent: extent,
            surface,
        },
    )
    .await;
    let (observer, products) = world_light_fixture::observe(fill, None);
    host.set_scene_contribution(observer)
        .expect("attach fog fill");
    host.enable_submitted_capture_from(1, CaptureLimits::default(), CaptureSource::SceneLinear)
        .expect("scene-linear capture");
    assert!(
        host.drive(
            Duration::ZERO,
            Some(&SurfaceOutput {
                view: &output,
                extent
            }),
        )
        .expect("submit crossing frame")
        .submitted
    );
    let image = thrum_test_support::wait::until(
        "crossing linear readback",
        Duration::from_secs(10),
        || {
            gpu.device.poll(wgpu::PollType::Poll).expect("poll Metal");
            host.try_submitted_image().expect("read submitted pixels")
        },
    );
    let pixels = image
        .rgba
        .as_chunks::<8>()
        .0
        .iter()
        .map(|px| {
            std::array::from_fn(|c| half::f16::from_le_bytes([px[c * 2], px[c * 2 + 1]]).to_f32())
        })
        .collect();
    let env = products
        .lock()
        .expect("observer")
        .take()
        .expect("environment");
    let gain = f32::from_bits(image.exposure_gpu_words.expect("frame exposure")[0]);
    AirFrame { pixels, env, gain }
}

fn box_instance(slot: u32, center: [f32; 3], scale: [f32; 3]) -> thrum_render::abi::InstanceRecord {
    let mut item = thrum_render::abi::InstanceRecord::identity(slot, 0);
    for (axis, value) in scale.into_iter().enumerate() {
        item.current[axis][axis] = value;
        item.normal[axis][axis] = value.recip();
        item.current[3][axis] = center[axis];
    }
    item.previous = item.current;
    item
}

async fn thin_blocker_crossing_probe(gpu: &thrum_test_support::Opened) {
    use thrum_render::{abi::MaterialRecord, synthetic::SyntheticScene};
    let px = |img: &[[f32; 4]], x: usize, y: usize| img[y * 64 + x];
    let black = MaterialRecord {
        base_rgba: [0.0, 0.0, 0.0, 1.0],
        surface: [1.0, 1.0, 1.0, 1.0],
        ..MaterialRecord::default()
    };

    // Thin opaque blocker inside two near depth slices: [2.81, 5.00] and [5.00, 7.81].
    // The unit cube in SyntheticScene spans [-1, +1] per axis, so scale_x = 0.7 gives
    // a 1.4 m wide trunk and scale_z = 0.2 gives a 0.4 m thick chord.
    for (depth, flank_x, gap_x) in [(3.2_f32, 21usize, 6usize), (5.4_f32, 26usize, 8usize)] {
        let mut scene = SyntheticScene::grid(1).expect("thin blocker");
        scene.sun_shadows = true;
        scene.materials[0] = black;
        scene.instances[0] = box_instance(0, [0.0, 40.0, depth + 0.2], [0.7, 6.0, 0.2]);
        let direct = render_crossing_linear(gpu, scene.clone(), fill_crossing_direct, 0.0).await;
        let control = render_crossing_linear(gpu, scene, fill_crossing_diffuse_only, 0.0).await;
        let centre = px(&direct, 32, 32);
        let flank = px(&direct, flank_x, 32);
        let gap = px(&direct, gap_x, 32);
        let ctrl_centre = px(&control, 32, 32);
        let ctrl_flank = px(&control, flank_x, 32);
        assert!(
            ctrl_centre[0] > 1e-4,
            "diffuse fog must be visible at d={depth}"
        );
        for (label, sample, ctrl) in [
            ("centre", centre, ctrl_centre),
            ("flank", flank, ctrl_flank),
        ] {
            assert!(
                sample[0] >= ctrl[0] * 0.8 && sample[0] <= ctrl[0] * 1.2 + 2e-4,
                "d={depth} {label} leaked direct Sun peak: {sample:?} vs diffuse-only {ctrl:?}"
            );
            assert!(
                gap[0] > sample[0] * 5.0,
                "d={depth} open gap {gap:?} must stay bright beside {label} {sample:?}"
            );
        }
    }

    // Lit foreground interval [0, 25 m) in front of a shaded receiver at 60 m.
    // Keep the receiver's top at y = 41 m so [0, 48 m) clears it toward the 5-degree Sun,
    // while the caster at z = 65 m (top y = 43.5 m) shades [25, 60 m] and leaves [0, 25 m) lit.
    let mut shaded_fg = SyntheticScene::grid(2).expect("foreground receiver");
    shaded_fg.sun_shadows = true;
    shaded_fg.materials[0] = black;
    shaded_fg.instances[0] = box_instance(0, [0.0, 39.5, 60.5], [40.0, 1.5, 0.5]);
    shaded_fg.instances[1] = box_instance(1, [0.0, 40.75, 65.0], [20.0, 2.75, 0.5]);
    let fg_lit = render_crossing_linear(gpu, shaded_fg.clone(), fill_crossing_direct, 0.0).await;
    let fg_ctrl = render_crossing_linear(gpu, shaded_fg, fill_crossing_diffuse_only, 0.0).await;

    let mut fully_open = SyntheticScene::grid(1).expect("open receiver");
    fully_open.sun_shadows = true;
    fully_open.materials[0] = black;
    fully_open.instances[0] = box_instance(0, [0.0, 39.5, 60.5], [40.0, 1.5, 0.5]);
    let open_px = px(
        &render_crossing_linear(gpu, fully_open.clone(), fill_crossing_direct, 0.0).await,
        32,
        32,
    );
    // Nonzero GroundBand tau (LN_2 -> band.x = 0.5) must not attenuate medium.y a second time
    // in forward_air_sun_visibility, because Shade's ground_medium already applies tau once.
    let open_nonzero_tau_px = px(
        &render_crossing_linear(
            gpu,
            fully_open,
            fill_crossing_direct,
            std::f32::consts::LN_2,
        )
        .await,
        32,
        32,
    );
    assert!(
        (open_nonzero_tau_px[0] - open_px[0]).abs() <= open_px[0] * 0.02 + 1e-4,
        "forward resolve double-counted GroundBand tau on medium: {open_nonzero_tau_px:?} vs {open_px:?}"
    );
    let fg_px = px(&fg_lit, 32, 32);
    let ctrl_px = px(&fg_ctrl, 32, 32);
    assert!(
        fg_px[0] > ctrl_px[0] * 1.5,
        "lit foreground interval must contribute: {fg_px:?} vs diffuse-only {ctrl_px:?}"
    );
    assert!(
        fg_px[0] < open_px[0] * 0.85,
        "shaded rear interval must stay suppressed: {fg_px:?} vs open {open_px:?}"
    );
}

// Sweep a vertical post sideways through a slab of uniform mist. From
// the centre of the image the post is off to one side with a shadow
// exactly seven metres long along the view ray. Its first position lies
// between two forward samples. Its second straddles a sample.
async fn side_light(gpu: &thrum_test_support::Opened) {
    let sun = [0.979_795_9, 0.2, 0.0];
    let red = |im: &[[f32; 4]]| im[32 * 64 + 32][0];
    // At 7.5 m the volume's cell spans the blocker. The last two
    // midpoints of a quadratic 16-step ray are at 6.17 and 7.05 m.
    // The thin post lies entirely in the gap between them.
    for (d, half, positions) in [(64., 3.5, &[36., 42.5][..]), (7.5, 7.5 / 32., &[6.64][..])] {
        let open = slab(d, None);
        let sky =
            red(&crossing_with_sun(gpu, open.clone(), fill_crossing_diffuse_only, 0., sun).await);
        let lit = red(&crossing_with_sun(gpu, open, fill_crossing_direct, 0., sun).await);
        assert!(lit > sky, "the open slab must receive sunlight");
        for &z in positions {
            let post = slab(d, Some((z, half)));
            let measured = red(&crossing_with_sun(gpu, post, fill_crossing_direct, 0., sun).await);
            let loss = (lit - measured) / (lit - sky);
            let t = |metres: f32| (-0.02 * metres).exp();
            let expected = (t(z - half) - t(z + half)) / (1. - t(d));
            // Allow for filtered edges, angular pixel width and depth sampling.
            assert!(
                (loss - expected).abs() < 0.025,
                "post {z} open {lit} sky {sky} measured {measured} lost {loss}, expected {expected}"
            );
        }
    }
}

fn slab(distance: f32, post: Option<(f32, f32)>) -> thrum_render::synthetic::SyntheticScene {
    use thrum_render::{abi::MaterialRecord, synthetic::SyntheticScene};
    let mut scene = SyntheticScene::grid(if post.is_some() { 2 } else { 1 }).expect("slab");
    scene.sun_shadows = true;
    scene.materials[0] = MaterialRecord {
        base_rgba: [0., 0., 0., 1.],
        surface: [1.; 4],
        ..MaterialRecord::default()
    };
    scene.instances[0] = box_instance(0, [0., 40., distance + 0.5], [42., 15., 0.5]);
    if let Some((z, half_length)) = post {
        scene.instances[1] = box_instance(1, [12., 40., z], [0.5, 14., half_length]);
    }
    scene
}

// An absorbing submerged slab can only return the camera-path scatter.
// Query the exact inverse used by the water gather. Put a narrow shadow
// between the grid samples so the dry forward resolve is a real control.
async fn bed_light(gpu: &thrum_test_support::Opened) {
    use thrum_render::sun_path::SunPathProvider;
    let sun = [0.979_795_9, 0.2, 0.0];
    let slab = slab(7.5, Some((6.64, 7.5 / 32.)));
    for submerged in [false, true] {
        let mut scene = slab.clone();
        let receiver = if submerged {
            "fn sun_path(p: vec3<f32>, sun: vec3<f32>) -> SunPathSample { return SunPathSample(p, 1., true); }"
        } else {
            "fn sun_path(p: vec3<f32>, sun: vec3<f32>) -> SunPathSample { return SunPathSample(p, 1., false); }"
        };
        scene.sun_path = Some(SunPathProvider::new(receiver, 4, 2));
        let frame = crossing_with_air(gpu, scene, fill_crossing_direct, 0., sun).await;
        let query = format!(
            "{BINDINGS}
            @compute @workgroup_size(1) fn main() {{
                let uv = queries[0].xy;
                let ray = vec3((1.-2.*uv)*tan(0.5), 1.);
                let air = environment_aerial_volume(atmosphere.camera_altitude.xyz+7.5*ray,uv);
                output[0] = vec4(air.scatter*queries[0].z,air.transmission.r);
            }}"
        );
        let u = 32.5 / 64.;
        let expected = probe(
            &gpu.device,
            &gpu.queue,
            &frame.env,
            &[[u, u, frame.gain, 0.]],
            &query,
            1,
        )[0];
        let stored = frame.pixels[32 * 64 + 32];
        assert!(
            expected[0] > 0. && (0.7..0.95).contains(&expected[3]),
            "invalid air {expected:?}"
        );
        let delta = (stored[0] - expected[0]).abs() / expected[0];
        if submerged {
            assert!(
                delta < 0.002,
                "water would gather residual light {stored:?} vs {expected:?}"
            );
        } else {
            assert!(
                delta > 0.01,
                "dry shadow must exercise a different resolve {stored:?} vs {expected:?}"
            );
        }
    }
}

async fn fog_samples(gpu: &thrum_test_support::Opened, frame: AtmosphereFrame) -> [[f32; 4]; 4] {
    use thrum_render::{
        atmosphere::{GroundBand, GroundBandMapping, SunOpticalDepth},
        synthetic::SyntheticScene,
    };
    let mut scene = SyntheticScene::grid(1).expect("receiver");
    scene.instances[0].current[3] = [0., 40., 80., 1.];
    scene.instances[0].previous = scene.instances[0].current;
    // Looking along +Z, screen left is +X. Only the strip 1..18 m
    // sees the Sun. At 80 m the inner left ray still lies in the strip,
    // the outer left ray has passed through it, and both right rays were
    // sheltered throughout. All four have the same elevation and fog.
    let region = [-50., -40., 50., 140.];
    let samples: Vec<_> = (0..404)
        .map(|i| {
            let lit = (51..=68).contains(&(i % 101));
            [0., 0., if lit { 1. } else { 0. }]
        })
        .collect();
    let band = GroundBand::new(
        [101, 2, 2],
        GroundBandMapping {
            region,
            top_m: 100.,
            border_m: 5.,
            padding: [0.; 2],
        },
        &samples,
    )
    .expect("ground band");
    scene.sun_optical_depth = Some(
        SunOpticalDepth::new([2; 2], &[0.; 4], 1500., region, 0.1, 1)
            .expect("sky")
            .with_ground_band(band),
    );
    let (mut host, products) =
        world_light_fixture::prepare_with_fill(gpu, frame, None, None, scene, fill_fog).await;
    host.capture_pixels().expect("opaque receiver");
    let env = products
        .lock()
        .expect("observer")
        .take()
        .expect("environment");
    let query = format!(
        "{BINDINGS}
    @compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
        let a = aerial_sample(80.0,vec2(queries[id.x].x,0.5));
        output[id.x] = vec4(a.transmission.x,a.scatter.a,a.scatter.r,0.0);
    }}"
    );
    probe(
        &gpu.device,
        &gpu.queue,
        &env,
        &[0.125, 0.375, 0.625, 0.875].map(|u| [u, 0., 0., 0.]),
        &query,
        1,
    )
    .try_into()
    .expect("four paths")
}
