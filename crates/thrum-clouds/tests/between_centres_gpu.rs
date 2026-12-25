//! Submit the weather products and integrate the shader's far column form.
use std::time::Duration;
use thrum_cloud_model::{Density, Field, Parameters, Profile, State, Type};
use thrum_clouds::{
    ShadeConfig, SunLevel, SunProfile, WeatherMap, WeatherProfile, WeatherVolumeProfile,
};
use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
use thrum_test_support::readback::Readback;

#[test]
fn between_centres_draws_clear_and_cloudy_columns_by_the_filter_weights() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "weather map between centres",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let model = Profile {
        pitch: 1300.0,
        period: 1600.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 100.0,
        puff_erosion: 0.0,
    };
    let kind = Type {
        base: 700.0,
        depth: [260.0, 950.0],
        liquid_water: 0.0003,
        droplet_radius: 9e-6,
        deck: 0.0,
        profile: [0.2, 0.3],
    };
    let field = Field::new(7, model, vec![kind; 2]).expect("field");
    let site = DeviceSite::untracked(device.clone());
    let size = 12;
    let spacing = 1600.0;
    let mut map = WeatherMap::new_with_volume(
        &site,
        7,
        model,
        vec![kind; 2],
        WeatherProfile {
            size,
            texels: vec![20.0, 80.0, 320.0, spacing],
            maximum_age: 0.5,
        },
        WeatherVolumeProfile {
            size: 2,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("weather");
    assert!(spacing > 4.0 * model.puff_fade);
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
    .expect("weather");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cloud");
    let time = EffectTime {
        epoch: 1,
        timeline: 1,
        tick: state.tick(),
        tick_duration: Duration::from_secs_f64(1.0 / 60.0),
        alpha: 0.0,
        display_phase: 0.0,
        capture: false,
    };
    map.upload(&queue, time, &state, [0.0; 2])
        .expect("weather upload");
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        map.encode(&mut pass);
    }
    queue.submit([encoder.finish()]);
    map.submitted();
    let windows = map.origins();
    let tau = |[x, z]: [f64; 2]| field.query([x, 0.0, z], &state).optical_depth;
    let mut beside = None;
    let mut all_clear = None;
    for z in 2..size - 2 {
        for x in 2..size - 3 {
            let p = [
                windows[3][0] + (f64::from(x) + 0.5) * spacing,
                windows[3][1] + (f64::from(z) + 0.5) * spacing,
            ];
            let q = [p[0] + spacing, p[1]];
            // Outside the reach of every finer window, beyond the volume.
            let only_far = (0..3).all(|level| {
                (0..2).any(|axis| {
                    let width = f64::from(size) * map.profile().texels[level];
                    p[axis].max(q[axis]) < windows[level][axis]
                        || p[axis].min(q[axis]) > windows[level][axis] + width
                })
            });
            if !only_far {
                continue;
            }
            let a = tau(p);
            let b = tau(q);
            let sample = [p[0] + 0.25 * spacing, p[1]];
            if a > 0.02 && b == 0.0 && tau(sample) == 0.0 {
                beside = Some((sample, 0.75 * a));
            }
            if a == 0.0 && b == 0.0 && tau(sample) == 0.0 {
                all_clear = Some(sample);
            }
        }
    }
    let (point, expected) = beside.expect("clear probe next to a cloudy centre");
    let clear = all_clear.expect("clear on both sides");
    let probes = [point, clear].map(|[x, z]| Probe {
        origin: [x, 700.5, z],
        step: 1.0,
        count: 950,
    });
    let [drawn, absent] = draw(&site, &queue, &map, [0.0; 2], probes);
    let tolerance = 0.002;
    assert!(
        (drawn - expected).abs() < tolerance && drawn > tolerance,
        "{drawn} vs {expected}"
    );
    assert_eq!(absent, 0.0);
}

#[derive(Clone, Copy)]
struct Probe {
    origin: [f64; 3],
    step: f64,
    count: u32,
}

fn draw<const N: usize>(
    device: &DeviceSite,
    queue: &wgpu::Queue,
    map: &WeatherMap,
    camera: [f64; 2],
    probes: [Probe; N],
) -> [f64; N] {
    use std::fmt::Write as _;
    let mut shader = [
        include_str!("../src/erosion.wgsl"),
        include_str!("../src/weather_volume/threshold.wgsl"),
        thrum_clouds::WeatherVolume::read_shader(),
        include_str!("../src/weather_volume/density.wgsl"),
    ]
    .join("\n");
    shader.push_str(
        r"
@group(0) @binding(0) var columns: texture_2d_array<f32>;
@group(0) @binding(1) var optical: texture_2d_array<f32>;
@group(0) @binding(2) var<storage, read> weather_profiles: array<u32>;
@group(0) @binding(3) var<storage, read> weather_volume: WeatherVolumeView;
@group(0) @binding(4) var<storage, read_write> results: array<f32>;
@group(0) @binding(5) var shape: texture_3d<f32>;
@group(0) @binding(6) var noise: sampler;
",
    );
    shader.push_str("const WINDOWS = array(");
    for (origin, spacing) in map.origins().iter().zip(&map.profile().texels) {
        write!(
            shader,
            "vec4({:.4}, {:.4}, {:.4}, {:.1}),",
            origin[0],
            origin[1],
            spacing,
            f64::from(map.profile().size)
        )
        .expect("windows");
    }
    shader.push_str(");\nconst PROBES = array(");
    for Probe {
        origin: [x, y, z],
        step,
        count: _,
    } in probes
    {
        write!(shader, "vec4({x:.5}, {y:.5}, {z:.5}, {step:.5}),").expect("probe");
    }
    shader.push_str(");\nconst COUNTS = array(");
    for probe in probes {
        write!(shader, "{}u,", probe.count).expect("probe count");
    }
    let [dx, dz] = camera.map(|axis| -(axis / 200.0).floor() * 200.0);
    write!(
        shader,
        ");\nconst VOLUME_OFFSET = vec2({dx:.2}, {dz:.2});\n"
    )
    .expect("volume offset");
    shader.push_str(
        r"
@compute @workgroup_size(1)
fn integrate(@builtin(global_invocation_id) id: vec3<u32>) {
    let probe = PROBES[id.x];
    var tau = 0.0;
    for(var i = 0u; i < COUNTS[id.x]; i++) {
        let p = probe.xyz + vec3(0.0, probe.w * f32(i), 0.0);
        tau += procedural_density(p, 0.0, WINDOWS, shape, noise, p, vec4(0.0),
            0.0, 0.0, VOLUME_OFFSET, vec2(0.0)).x;
    }
    results[id.x] = tau * probe.w;
}
",
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("map column integration"),
        source: wgpu::ShaderSource::Wgsl(shader.into()),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("map column integration"),
        layout: None,
        module: &module,
        entry_point: Some("integrate"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let view = |t: &wgpu::Texture| {
        t.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    };
    let fields = [view(&map.textures()[0]), view(&map.textures()[1])];
    let results = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("column integrals"),
        size: 4 * N as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let shape = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("unused shape at zero erosion"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default());
    let noise = device.create_sampler(&wgpu::SamplerDescriptor::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("weather inputs and column integrals"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&fields[0]),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&fields[1]),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: map.volume().profiles().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: map.volume().view_data().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: results.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&shape),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&noise),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(N).expect("probe count"), 1, 1);
    }
    let readback = Readback::buffer(device, &mut encoder, &results, ..);
    let bytes = readback.wait(device, queue.submit([encoder.finish()]));
    std::array::from_fn(|i| {
        f64::from(f32::from_le_bytes(
            bytes[4 * i..4 * i + 4].try_into().expect("f32"),
        ))
    })
}

#[test]
fn heaped_column_preserves_the_overhang_inside_and_the_optical_depth_past_the_volume() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "heaped column overhang",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let model = Profile {
        pitch: 1300.0,
        period: 1600.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 100.0,
        puff_erosion: 0.0,
    };
    let heaped = Type {
        base: 700.0,
        depth: [260.0, 950.0],
        liquid_water: 0.0003,
        droplet_radius: 9e-6,
        deck: 0.0,
        profile: [0.2, 0.3],
    };
    let field = Field::new(7, model, vec![heaped; 2]).expect("model field");
    let mut map = WeatherMap::new_with_volume(
        &site,
        7,
        model,
        vec![heaped; 2],
        WeatherProfile {
            size: 96,
            texels: vec![10.0, 50.0, 400.0, 1600.0],
            maximum_age: 0.5,
        },
        WeatherVolumeProfile {
            size: 24,
            voxels: vec![10.0, 20.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("weather");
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
    .expect("state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature heaped cell");
    let sample = |p| field.density(p, &state, Density::Uneroded, |_| None, 0.0);
    let mut witness = None;
    for row in 60..128 {
        for col in 70..135 {
            let x = (f64::from(col) + 0.5) * 10.0;
            let z = (f64::from(row) + 0.5) * 10.0;
            let c = field.query([x, 0.0, z], &state);
            let vertical_mean = 1.0 - c.profile[0].midpoint(c.profile[1]);
            let wrong = c.coverage * heaped.extinction() * (c.top - c.base) * vertical_mean;
            if c.optical_depth <= 0.015 || wrong <= 2.0 * c.optical_depth {
                continue;
            }
            let mut gap = None;
            for iy in 0..95 {
                let p = [x, 705.0 + f64::from(iy) * 10.0, z];
                let value = sample(p);
                if value == 0.0 {
                    gap = Some(p);
                } else if value > 0.001
                    && let Some(gap) = gap
                {
                    witness = Some((gap, p, value, c.optical_depth));
                    break;
                }
            }
        }
    }
    let (gap, puff, puff_density, expected_tau) = witness.expect("an overhang above a clear voxel");
    let [x, _, z] = puff;
    let near = [x, z];
    fill_map(&device, &queue, &mut map, &state, near, 1);
    let at = |origin| Probe {
        origin,
        step: 1.0,
        count: 1,
    };
    let [clear, cloudy] = draw(&site, &queue, &map, near, [at(gap), at(puff)]);
    assert_eq!(clear, 0.0);
    assert!(
        (cloudy - puff_density).abs() < 0.0003,
        "{cloudy} vs {puff_density}"
    );
    let column = Probe {
        origin: [x, 700.5, z],
        step: 1.0,
        count: 950,
    };
    let far = [x + 310.0, z];
    fill_map(&device, &queue, &mut map, &state, far, 2);
    let [drawn] = draw(&site, &queue, &map, far, [column]);
    let allowance = 0.01;
    assert!(
        (drawn - expected_tau).abs() < allowance,
        "{drawn} vs {expected_tau}"
    );
    let band = [x + 215.0, z];
    fill_map(&device, &queue, &mut map, &state, band, 3);
    let [drawn] = draw(&site, &queue, &map, band, [column]);
    assert!(
        drawn <= expected_tau + 0.12,
        "{drawn} exceeds {expected_tau}"
    );
}

fn fill_map(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    map: &mut WeatherMap,
    state: &State,
    camera: [f64; 2],
    generation: u64,
) {
    map.rebuild(generation, 1);
    let time = EffectTime {
        epoch: 1,
        timeline: 1,
        tick: state.tick(),
        tick_duration: Duration::from_secs_f64(1.0 / 60.0),
        alpha: 0.0,
        display_phase: 0.0,
        capture: false,
    };
    map.upload(queue, time, state, camera)
        .expect("weather upload");
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        map.encode(&mut pass);
    }
    queue.submit([encoder.finish()]);
    map.submitted();
}

#[test]
fn heaped_column_reaches_the_submitted_trace_and_sun_when_map_taps_are_clear() {
    let Some(gpu) = thrum_test_support::open(
        "submitted puff missed by the map",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let model = Profile {
        pitch: 1300.0,
        period: 1600.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 100.0,
        puff_erosion: 0.0,
    };
    let kind = Type {
        base: 700.0,
        depth: [260.0, 950.0],
        liquid_water: 0.0003,
        droplet_radius: 9e-6,
        deck: 0.0,
        profile: [0.2, 0.3],
    };
    let mut config = ShadeConfig {
        seed: 7,
        model,
        types: vec![kind; 2],
        weather: WeatherProfile {
            size: 4,
            texels: vec![1600.0, 3200.0, 6400.0, 12800.0],
            maximum_age: 0.5,
        },
        volume: WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
        sun: SunProfile {
            size: 4,
            levels: [50.0, 100.0, 200.0].map(|texel| SunLevel {
                texel,
                slices: 24,
                maximum_age: 0.5,
            }),
            ground_size: 8,
            lowest_elevation: 2_f64.to_radians(),
            border_fraction: 0.15,
        },
    };
    let field = Field::new(7, model, config.types.clone()).expect("model");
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
    .expect("state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cloud");
    let tau = |[x, z]: [f64; 2]| field.query([x, 0.0, z], &state).optical_depth;
    let clear_taps = |camera: [f64; 2], texels: &[f64]| {
        texels.iter().all(|&spacing| {
            let origin = camera.map(|axis| (axis / spacing).floor() * spacing - 2.0 * spacing);
            let at = std::array::from_fn::<_, 2, _>(|axis| {
                let coordinate = (camera[axis] - origin[axis]) / spacing;
                (coordinate - 0.5).floor()
            });
            [0.0, 1.0].into_iter().all(|dx| {
                [0.0, 1.0].into_iter().all(|dz| {
                    tau([
                        origin[0] + (at[0] + dx + 0.5) * spacing,
                        origin[1] + (at[1] + dz + 0.5) * spacing,
                    ]) == 0.0
                })
            })
        })
    };
    let mut witness = None;
    'levels: for spacing in (1500..4000).step_by(100) {
        config.weather.texels = (0..4).map(|scale| f64::from(spacing << scale)).collect();
        for row in 12..24 {
            for col in 16..26 {
                let p = [col, row].map(|i| (f64::from(i) + 0.5) * 50.0);
                if tau(p) > 0.2 && clear_taps(p, &config.weather.texels) {
                    for distance in [100.0, 150.0, 200.0, 250.0] {
                        let q = [p[0] - distance, p[1]];
                        if tau(q) == 0.0 && clear_taps(q, &config.weather.texels) {
                            witness = Some((p, q));
                            break 'levels;
                        }
                    }
                }
            }
        }
    }
    let (cloudy, clear) = witness.expect("cloudy volume column whose map taps are clear");
    let state = std::sync::Arc::new(state);
    let (transmission, sun) = pollster::block_on(submitted_depths(
        &gpu,
        &config,
        &state,
        cloudy,
        thrum_cloud_model::HeapedForm::Puffs,
    ));
    let (clear_transmission, _) = pollster::block_on(submitted_depths(
        &gpu,
        &config,
        &state,
        clear,
        thrum_cloud_model::HeapedForm::Puffs,
    ));
    let tolerance = 0.002;
    assert!(
        transmission < 1.0 - tolerance,
        "{cloudy:?}: T={transmission}"
    );
    assert!(sun > tolerance, "{cloudy:?}: Sun depth {sun}");
    assert_eq!(clear_transmission, 1.0, "{clear:?}");
}

#[test]
fn anchored_bank_reaches_the_submitted_view_and_sun_on_the_same_key() {
    use thrum_cloud_model::HeapedForm;

    let Some(gpu) = thrum_test_support::open(
        "anchored bank life, shared view and Sun",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let seed = 39;
    let model = Profile {
        pitch: 4600.0,
        period: 1800.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 300.0,
        puff_erosion: 0.85,
    };
    let kind = Type {
        base: 1600.0,
        depth: [1450.0, 3800.0],
        liquid_water: 0.00032,
        droplet_radius: 12e-6,
        deck: 0.0,
        profile: [0.25, 0.47],
    };
    let config = ShadeConfig {
        seed,
        model,
        types: vec![kind; 2],
        weather: WeatherProfile {
            size: 4,
            texels: vec![160.0, 480.0, 1200.0, 3200.0],
            maximum_age: 0.5,
        },
        volume: WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 4,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
        sun: SunProfile {
            size: 4,
            levels: [50.0, 100.0, 200.0].map(|texel| SunLevel {
                texel,
                slices: 24,
                maximum_age: 0.5,
            }),
            ground_size: 8,
            lowest_elevation: 2_f64.to_radians(),
            border_fraction: 0.15,
        },
    };
    let field = Field::new(seed, model, config.types.clone()).expect("model");
    let tagged = field.cell(0, 2, -1);
    let point = [425.0, 10_325.0];
    let state = State::new(
        Parameters {
            coverage: 0.5,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        5.0,
        0,
    )
    .expect("state")
    .with_initial_time(tagged.birth + 0.53 * tagged.life)
    .expect("seeded age");
    let (transmission, sun) = pollster::block_on(submitted_depths(
        &gpu,
        &config,
        &std::sync::Arc::new(state),
        point,
        HeapedForm::Plumes,
    ));
    eprintln!("site (0,2), generation -1, age 0.53: view T={transmission}, Sun tau={sun}");
    assert!(transmission < 0.9 && sun > 0.1);
}

#[expect(clippy::cast_possible_truncation, reason = "small fixture positions")]
async fn submitted_depths(
    gpu: &thrum_test_support::Opened,
    config: &ShadeConfig,
    state: &std::sync::Arc<State>,
    point: [f64; 2],
    form: thrum_cloud_model::HeapedForm,
) -> (f64, f64) {
    use thrum_clouds::{Shade, SkyProfile};
    use thrum_render::{
        present::SurfaceProfile,
        runtime::{FrameConfig, SurfaceOutput},
        synthetic::SyntheticView,
    };
    let [x, z] = point.map(|axis| axis as f32);
    let aimed_view = |x, altitude| {
        SyntheticView::perspective(
            [x, altitude, z],
            [x, altitude + 120.0, z],
            [0.0, 0.0, -1.0],
            0.65,
            1.0,
            0.1,
            200_000.0,
        )
        .expect("vertical trace")
    };
    let view = aimed_view(x, 40.0);
    let extent = [66, 66];
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let mut host = crate::scene_fixture::prepare_view(
        &gpu.capabilities,
        &gpu.queue,
        Some(config.sun.ground_size),
        FrameConfig {
            render_extent: extent,
            surface: Some(SurfaceProfile { extent, format }),
        },
        [0.0, 1.0, 0.0],
        state.tick(),
        &view,
        false,
    )
    .await;
    let shade = Shade::new(config.clone())
        .expect("Shade")
        .with_heaped_form(form)
        .with_sky(SkyProfile {
            extent,
            step: 5.0,
            light_samples: 0,
            refresh_stride: 1,
        })
        .expect("Sky");
    let input = shade.input();
    input
        .publish(std::sync::Arc::clone(state))
        .expect("committed state");
    host.set_scene_contribution(Box::new(shade))
        .expect("fixed scene");
    let target = gpu
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("heaped cloud trace target"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default());
    assert!(
        host.drive(
            Duration::ZERO,
            Some(&SurfaceOutput {
                view: &target,
                extent
            })
        )
        .expect("submit cloud passes")
        .submitted
    );
    let sky = input.sky_products().expect("submitted trace");
    let dimension = sky.fresh_transport.width() as usize;
    let index = 8 * (dimension / 2 * dimension + dimension / 2) + 6;
    let values = thrum_test_support::readback::texture(
        &gpu.device,
        &gpu.queue,
        &sky.fresh_transport,
        thrum_test_support::readback::Mip::level(0),
        ..,
    );
    let read_half = |bytes: &[u8], i| {
        let word = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let exponent = i32::from((word >> 10) & 31);
        let fraction = f64::from(word & 1023) / 1024.0;
        if exponent == 0 {
            fraction * 2.0_f64.powi(-14)
        } else {
            (1.0 + fraction) * 2.0_f64.powi(exponent - 15)
        }
    };
    let transmission = read_half(&values, index);
    let (_, mapping) = input.ground_product().expect("ground mapping");
    let raw = thrum_test_support::readback::buffer(&gpu.device, &gpu.queue, &mapping, ..);
    let map: thrum_render::atmosphere::GpuSunMapping = bytemuck::pod_read_unaligned(&raw);
    let side = config.sun.ground_size;
    let spacing = f64::from(map.near[2]) / f64::from(side / 2);
    let [col, row] = std::array::from_fn(|axis| {
        (0..side / 2)
            .find(|&i| {
                (point[axis] - (f64::from(map.near[axis]) + (f64::from(i) + 0.5) * spacing)).abs()
                    < 1e-6
            })
            .expect("ground texel on the Sun ray")
    });
    let ground = crate::shadow_scene::ground(&gpu.device, &gpu.queue, &input);
    let sun = read_half(&ground, ((row * side + col) * 8) as usize);
    if form == thrum_cloud_model::HeapedForm::Plumes {
        let field = Field::new(config.seed, config.model, config.types.clone())
            .expect("headless field")
            .with_heaped_form(form);
        let witness = [point[0], 1820.0, point[1]];
        let sample = || {
            (
                field.query(witness, state),
                field
                    .density(witness, state, Density::Full, |_| None, 0.0)
                    .to_bits(),
            )
        };
        let committed = sample();
        let stamps = || {
            let (shown, keys) = input
                .weather_volume()
                .expect("shared volume")
                .keys
                .expect("shared keys");
            assert_eq!(shown, state.tick());
            assert!(keys.stamps.iter().all(|stamp| stamp.tick == state.tick()
                && stamp.time.to_bits() == state.time().to_bits()));
            keys.stamps.map(|stamp| {
                (
                    stamp.tick,
                    stamp.time.to_bits(),
                    stamp.parameters,
                    stamp.procedural_share.to_bits(),
                )
            })
        };
        let initial_keys = stamps();
        for (millis, reset) in [(17, true), (34, false)] {
            // This witness needs an admitted view, not a demonstration of
            // optional-frame backpressure on a busy GPU.
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("drain the preceding witness submission");
            if reset {
                host.invalidate_history();
            } else {
                // Move across a 200 m air-frame anchor boundary without a
                // weather publication or an explicit history reset.
                host.continuous_source_mut().view = aimed_view(x + 200.0, 40.0);
            }
            assert!(
                host.drive(
                    Duration::from_millis(millis),
                    Some(&SurfaceOutput {
                        view: &target,
                        extent
                    })
                )
                .expect("submit a new view on the same weather publication")
                .submitted
            );
            if reset {
                assert!(!input.sky_products().expect("reset trace").history_valid);
            }
            assert_eq!(stamps(), initial_keys);
            assert_eq!(sample(), committed);
        }
    }
    (transmission, sun)
}

#[test]
fn heaped_column_blends_densities_across_a_ramp_to_a_shallower_deck() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "weather volume preset ramp",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let model = Profile {
        pitch: 1300.0,
        period: 1600.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 100.0,
        puff_erosion: 0.0,
    };
    let heaped = Type {
        base: 700.0,
        depth: [260.0, 950.0],
        liquid_water: 0.0003,
        droplet_radius: 9e-6,
        deck: 0.0,
        profile: [0.2, 0.3],
    };
    let deck = Type {
        deck: 1.0,
        depth: [60.0, 75.0],
        ..heaped
    };
    let types = vec![deck, heaped];
    let field = Field::new(7, model, types.clone()).expect("model");
    let mut map = WeatherMap::new_with_volume(
        &site,
        7,
        model,
        types,
        WeatherProfile {
            size: 24,
            texels: vec![25.0, 100.0, 400.0, 1600.0],
            maximum_age: 0.5,
        },
        WeatherVolumeProfile {
            size: 24,
            voxels: vec![25.0, 50.0],
            parts: [2, 1],
            key_interval: 8,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("weather profiles");
    let mut state = State::new(
        Parameters {
            coverage: 1.0,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        0.06,
        0,
    )
    .expect("weather state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cloud");
    let camera = [1075.0, 1075.0];
    fill_map(&device, &queue, &mut map, &state, camera, 1);
    advance_map(&device, &queue, &mut map, &mut state, camera, 21);
    state
        .set_target(Parameters {
            kind: 0.0,
            ..state.parameters()
        })
        .expect("layered preset");
    advance_map(&device, &queue, &mut map, &mut state, camera, 31);
    let (_, parts) = map.volume().keys().expect("two keys of each part");
    let keeper = 1;
    let part = parts[keeper];
    assert_eq!(part.stamps.map(|stamp| stamp.tick), [21, 29]);
    assert!((0.25..=0.5).contains(&part.weight));
    let weight = f64::from(part.weight);
    let older = part.stamps[0];
    let newer = part.stamps[1];
    let [nx, ny, nz] = map.volume().part_extent(0, keeper).expect("fine part");
    let mut witness = None;
    for z in 1..nz - 1 {
        for x in 1..nx - 1 {
            for y in 0..ny {
                let p = map
                    .volume()
                    .voxel(0, keeper, 0, [x, y, z])
                    .expect("voxel")
                    .centre;
                if p[1] <= deck.base + deck.depth[0]
                    || (p[0] - camera[0]).abs() > 100.0
                    || (p[2] - camera[1]).abs() > 100.0
                {
                    continue;
                }
                let old =
                    field.heaped_profile(p, older.time, older.parameters, older.procedural_share);
                let new =
                    field.heaped_profile(p, newer.time, newer.parameters, newer.procedural_share);
                if old >= 0.5 && new == 0.0 {
                    witness = Some((p, old));
                }
            }
        }
    }
    let (crown, old) = witness.expect("an older crown voxel above the newer deck");
    let extinction = heaped.extinction();
    let expected = (1.0 - weight) * extinction * old.powf(0.6);
    let wrong = extinction * ((1.0 - weight) * old).powf(0.6);
    let tolerance = 0.00025;
    let lower = [crown[0], 722.0, crown[2]];
    let map_row = (0..map.profile().size)
        .position(|row| {
            (lower[2] - (map.origins()[0][1] + (f64::from(row) + 0.5) * 25.0)).abs() < 1e-9
        })
        .expect("deck point lies at a map texel centre");
    let map_stamp = map.row_stamps()[0][map_row];
    let expected_deck = field.procedural_parts(
        [lower[0], lower[2]],
        map_stamp.time,
        map_stamp.parameters,
        map_stamp.procedural_share,
    );
    assert!(expected_deck.deck_thickness > 22.0);
    let fraction = (lower[1] - deck.base) / expected_deck.deck_thickness;
    let smooth = |value: f64| {
        let value = value.clamp(0.0, 1.0);
        value * value * (3.0 - 2.0 * value)
    };
    let deck_density = |y: f64| {
        let h = (y - deck.base) / expected_deck.deck_thickness;
        extinction
            * expected_deck.deck_coverage
            * smooth(h / deck.profile[0])
            * smooth((1.0 - h) / deck.profile[1])
    };
    let at = |origin| Probe {
        origin,
        step: 1.0,
        count: 1,
    };
    let column = Probe {
        origin: [crown[0], 700.5, crown[2]],
        step: 1.0,
        count: 950,
    };
    let [actual, deck_actual, tau] =
        draw(&site, &queue, &map, camera, [at(crown), at(lower), column]);
    assert!((actual - expected).abs() < tolerance && actual > tolerance);
    assert!((actual - wrong).abs() > tolerance);
    assert!(fraction > 0.0 && (deck_actual - deck_density(lower[1])).abs() < tolerance);
    let sum: f64 = (0..950)
        .map(|i| {
            let y = 700.5 + f64::from(i);
            let p = [crown[0], y, crown[2]];
            let key = |stamp: thrum_clouds::RowStamp| {
                extinction
                    * field
                        .heaped_profile(p, stamp.time, stamp.parameters, stamp.procedural_share)
                        .powf(0.6)
            };
            (1.0 - weight) * deck_density(y).max(key(older))
                + weight * deck_density(y).max(key(newer))
        })
        .sum();
    assert!(tau <= sum + 0.12, "{tau} exceeds {sum} + 0.12");
    advance_map(&device, &queue, &mut map, &mut state, camera, 37);
    let (_, keys) = map.volume().keys().expect("advanced keys");
    assert_eq!(keys[keeper].stamps.map(|stamp| stamp.tick), [29, 37]);
    assert_eq!(draw(&site, &queue, &map, camera, [at(crown)]), [0.0]);
}

fn advance_map(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    map: &mut WeatherMap,
    state: &mut State,
    camera: [f64; 2],
    through: u64,
) {
    for tick in state.tick() + 1..=through {
        state.step(tick, 1.0 / 60.0).expect("next weather tick");
        fill_map(device, queue, map, state, camera, 1);
    }
}

#[test]
fn heaped_column_keeps_the_gap_between_a_shallow_deck_and_a_puff() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "a settled deck beneath a puff",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let model = Profile {
        pitch: 1300.0,
        period: 1600.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 100.0,
        puff_erosion: 0.0,
    };
    let heaped = Type {
        base: 700.0,
        depth: [260.0, 950.0],
        liquid_water: 0.0003,
        droplet_radius: 9e-6,
        deck: 0.0,
        profile: [0.2, 0.3],
    };
    let types = vec![
        Type {
            deck: 0.08,
            depth: [90.0, 140.0],
            ..heaped
        },
        heaped,
    ];
    let field = Field::new(7, model, types.clone()).expect("model");
    let mut map = WeatherMap::new_with_volume(
        &site,
        7,
        model,
        types,
        WeatherProfile {
            size: 32,
            texels: vec![10.0, 60.0, 400.0, 1600.0],
            maximum_age: 0.5,
        },
        WeatherVolumeProfile {
            size: 12,
            voxels: vec![10.0, 20.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("weather map and weather volume");
    let mut state = State::new(
        Parameters {
            coverage: 1.0,
            kind: 0.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        1.0,
        0,
    )
    .expect("mixed weather state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature weather");
    let evaluate = |point| field.density(point, &state, Density::Uneroded, |_| None, 0.0);
    let mut witness = None;
    'clouds: for row in 65..120 {
        for col in 85..130 {
            let x = (f64::from(col) + 0.5) * 10.0;
            let z = (f64::from(row) + 0.5) * 10.0;
            let lower = [x, 705.0, z];
            let parts = field.procedural_parts([x, z], state.time(), state.parameters(), 1.0);
            if evaluate(lower) <= 0.001
                || field.heaped_profile(lower, state.time(), state.parameters(), 1.0) != 0.0
            {
                continue;
            }
            let mut gap = None;
            for y in 2..50 {
                let p = [x, 705.0 + 10.0 * f64::from(y), z];
                let q = evaluate(p);
                if q == 0.0 && p[1] > parts.column.base + parts.deck_thickness + 10.0 {
                    gap = Some(p);
                } else if q > 0.001
                    && let Some(gap) = gap
                {
                    witness = Some(([x, z], [lower, gap, p]));
                    break 'clouds;
                }
            }
        }
    }
    let (camera, positions) =
        witness.expect("a shallow deck, clear gap and heaped crown in one column");
    fill_map(&device, &queue, &mut map, &state, camera, 1);
    let probes = positions.map(|origin| Probe {
        origin,
        step: 1.0,
        count: 1,
    });
    let expected = positions.map(evaluate);
    let drawn = draw(&site, &queue, &map, camera, probes);
    assert_eq!(drawn[1], 0.0, "the deck must stop at its own top");
    for i in [0, 2] {
        assert!(
            (drawn[i] - expected[i]).abs() <= 0.0003,
            "{drawn:?} vs {expected:?}"
        );
    }
}
