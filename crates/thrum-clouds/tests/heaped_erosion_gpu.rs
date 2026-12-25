//! Profile erosion occurs before the firm edge in both shader fidelities.
use std::time::Duration;
use thrum_cloud_model::{Density, Field, HeapedPuff, Parameters, Profile, State, Type};
use thrum_clouds::{WeatherVolume, WeatherVolumeProfile};
use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
use thrum_test_support::readback::Readback;

mod billow;

#[test]
fn heaped_column_erodes_the_weather_volume_profile_at_the_core_overlap_and_fade() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "heaped erosion",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let profile = Profile {
        pitch: 1300.0,
        period: 1600.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 100.0,
        puff_erosion: 0.85,
    };
    let kind = Type {
        base: 700.0,
        depth: [260.0, 950.0],
        liquid_water: 0.0003,
        droplet_radius: 9e-6,
        deck: 0.0,
        profile: [0.2, 0.3],
    };
    let field = Field::new(7, profile, vec![kind; 2]).expect("model");
    let mut state = State::new(
        Parameters {
            coverage: 1.0,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        1.0,
        0,
    )
    .expect("weather state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cloud");
    let positions = witnesses(&field, &state);
    let mut volume = WeatherVolume::new(
        &site,
        7,
        profile,
        vec![kind; 2],
        WeatherVolumeProfile {
            size: 8,
            voxels: vec![5.0, 10.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("volume");
    let (texture, noise) = shape_volume(&site, &queue);
    billow::check(&site, &queue, &texture, &noise);
    let modes = [Density::Full, Density::Coarse];
    let tolerance = 0.0005;
    let mut wrong_fails = false;
    let mut removed = false;
    let mut survives = false;
    for point in positions {
        volume.invalidate();
        volume
            .upload(
                &queue,
                EffectTime {
                    epoch: 1,
                    timeline: 1,
                    tick: 1,
                    tick_duration: Duration::from_secs_f64(1.0 / 60.0),
                    alpha: 0.0,
                    display_phase: 0.0,
                    capture: false,
                },
                &state,
                [point[0], point[2]],
            )
            .expect("seed both keys");
        volume.upload_view(&queue, [0.0; 2]);
        let samples = eroded(&site, &queue, &volume, point, (&texture, &noise));
        volume.submitted();
        let raw = thrum_test_support::readback::buffer(&device, &queue, volume.profiles(), ..);
        crate::weather_volume_gpu::compare(&field, &volume, &raw);
        let profile = field.heaped_profile(point, state.time(), state.parameters(), 1.0);
        for (observed, fidelity) in samples.into_iter().zip(modes) {
            let expected = field.density(point, &state, fidelity, |_| None, 0.0);
            assert!(
                (observed - expected).abs() <= tolerance,
                "{point:?} {fidelity:?}: {observed} vs {expected}"
            );
            let threshold = field.heaped_threshold(point, fidelity);
            let wrong = kind.extinction()
                * ((profile.powf(0.6) - threshold) / (1.0 - threshold))
                    .clamp(0.0, 1.0)
                    .powf(0.6);
            wrong_fails |= (wrong - observed).abs() > tolerance;
            removed |= expected == 0.0 && profile > 0.0;
            survives |= expected > tolerance;
        }
    }
    assert!(wrong_fails && removed && survives);
}

fn witnesses(field: &Field, state: &State) -> [[f64; 3]; 3] {
    let mut spheres = Vec::new();
    for z in -1..=3 {
        for x in -1..=2 {
            field.visit_heaped_puffs([x, z], state.time(), state.parameters(), 1.0, |sphere| {
                spheres.push(sphere);
            });
        }
    }
    let snap = |value: f64| (value / 5.0).floor() * 5.0 + 2.5;
    let local_profile = |point: [f64; 3], sphere: &HeapedPuff| {
        let distance = (0..3)
            .map(|axis| (point[axis] - sphere.centre[axis]).powi(2))
            .sum::<f64>()
            .sqrt();
        ((sphere.radius - distance).min(point[1] - 700.0) / 100.0).clamp(0.0, 1.0)
    };
    let mut result = [None; 3];
    for candidate in spheres.iter().filter(|puff| puff.radius >= 35.0) {
        for offset in [0.0, 0.35, 0.6, 0.8] {
            for axis in 0..3 {
                let mut point = candidate.centre;
                point[axis] += candidate.radius * offset;
                let point = point.map(snap);
                let candidate_profile = local_profile(point, candidate);
                if candidate_profile <= 0.0 {
                    continue;
                }
                let weight = candidate.strength;
                let overlap = spheres.iter().any(|sphere| {
                    (weight - sphere.strength).abs() > 0.001 && local_profile(point, sphere) > 0.15
                });
                let density = field.density(point, state, Density::Full, |_| None, 0.0);
                if candidate_profile >= 0.96 && (0.3..0.96).contains(&weight) && density > 0.002 {
                    result[0] = Some(point);
                }
                if overlap && candidate_profile > 0.25 && density > 0.002 {
                    result[1] = Some(point);
                }
                if weight >= 0.98 && (0.15..0.8).contains(&candidate_profile) && density == 0.0 {
                    result[2] = Some(point);
                }
                if result.iter().all(Option::is_some) {
                    return result.map(|witness| witness.expect("witness"));
                }
            }
        }
    }
    panic!("part-strength core, overlapping cells and a full-strength fade: {result:?}");
}

fn shape_volume(device: &DeviceSite, queue: &wgpu::Queue) -> (wgpu::TextureView, wgpu::Sampler) {
    let side = thrum_cloud_model::SHAPE_SIZE;
    let texture = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("production shape noise for erosion witnesses"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: side,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shape noise compute"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../src/noise.wgsl").into()),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("shape noise compute"),
        layout: None,
        module: &module,
        entry_point: Some("shape"),
        compilation_options: wgpu::PipelineCompilationOptions {
            constants: &[("seed", 7.0)],
            ..Default::default()
        },
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shape noise output"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&texture),
        }],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(side.div_ceil(4), side.div_ceil(4), side.div_ceil(4));
    }
    queue.submit([encoder.finish()]);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    (texture, sampler)
}

fn eroded(
    device: &DeviceSite,
    queue: &wgpu::Queue,
    volume: &WeatherVolume,
    [x, y, z]: [f64; 3],
    (texture, noise): (&wgpu::TextureView, &wgpu::Sampler),
) -> [f64; 2] {
    let source = format!(
        "{read}\n{threshold}\n{erosion}\n{probe}",
        erosion = include_str!("../src/erosion.wgsl"),
        read = WeatherVolume::read_shader(),
        threshold = include_str!("../src/weather_volume/threshold.wgsl"),
        probe = format_args!(
            r"
@group(0) @binding(0) var<storage, read> weather_profiles: array<u32>;
@group(0) @binding(1) var<storage, read> weather_volume: WeatherVolumeView;
@group(0) @binding(2) var<storage, read_write> result: vec2<f32>;
@group(0) @binding(3) var shape: texture_3d<f32>;
@group(0) @binding(4) var noise: sampler;
@compute @workgroup_size(1)
fn probe() {{
    let point = vec3({x:.2}, {y:.2}, {z:.2});
    let full = weather_threshold(point, shape, noise, vec4(0.0), 0.85, 0.5, true);
    let coarse = weather_threshold(point, shape, noise, vec4(0.0), 0.85, 0.5, false);
    result = vec2(weather_heaped(point, vec2(full, 0.0)).x, weather_heaped(point, vec2(coarse, 0.0)).x);
}}
"
        )
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("read eroded keyed profile"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("read eroded keyed profile"),
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let result = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("full and coarse densities"),
        size: 8,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("weather profiles and erosion"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: volume.profiles().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: volume.view_data().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: result.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(texture),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(noise),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut fill = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        volume.encode(&mut fill);
    }
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    let readback = Readback::buffer(device, &mut encoder, &result, ..);
    let bytes = readback.wait(device, queue.submit([encoder.finish()]));
    std::array::from_fn(|i| {
        f64::from(f32::from_le_bytes(
            bytes[4 * i..4 * i + 4].try_into().expect("density"),
        ))
    })
}
