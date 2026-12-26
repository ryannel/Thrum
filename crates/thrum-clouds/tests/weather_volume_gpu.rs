//! Read the submitted volume bytes beside the model at each key's own state.
use std::time::Duration;
use thrum_cloud_model::{Field, Parameters, Profile, State, Type};
use thrum_clouds::{WeatherVolume, WeatherVolumeProfile};
use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
use thrum_test_support::readback::Readback;

const CAMERA_AIR: [f64; 2] = [950.0, 750.0];
const PROFILE_TOLERANCE: f64 = 0.5 / 255.0 + 0.000_02;

fn model() -> (Profile, Vec<Type>) {
    let profile = Profile {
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
    (profile, vec![kind; 2])
}

fn submit(
    volume: &mut WeatherVolume,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    state: &State,
    camera: [f64; 2],
) -> (bool, Vec<u8>) {
    let time = EffectTime {
        epoch: 1,
        timeline: 1,
        tick: state.tick(),
        tick_duration: Duration::from_secs_f64(1.0 / 60.0),
        alpha: 0.0,
        display_phase: 0.0,
        capture: false,
    };
    volume
        .upload(queue, time, state, camera)
        .expect("volume fill upload");
    volume.upload_view(queue, [0.0; 2]);
    let runs = volume.runs();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    if runs {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        volume.encode(&mut pass);
    }
    let readback = Readback::buffer(device, &mut encoder, volume.profiles(), ..);
    let submission = queue.submit([encoder.finish()]);
    volume.submitted();
    (runs, readback.wait(device, submission))
}

pub(super) fn compare(field: &Field, volume: &WeatherVolume, bytes: &[u8]) -> [usize; 4] {
    let (_, parts) = volume.keys().expect("submitted volume");
    let width = volume.packed_extent()[0] as usize;
    let height = volume.packed_extent()[1] as usize;
    let mut counts = [0; 4];
    for level in 0..2 {
        for (keeper, part) in parts.iter().enumerate() {
            let [nx, ny, nz] = volume.part_extent(level, keeper).expect("part");
            for key in 0..2 {
                let stamp = part.stamps[usize::from(key as usize == part.newer_key)];
                for z in 0..nz {
                    for x in 0..nx {
                        let mut clear_below = false;
                        for y in 0..ny {
                            let voxel = volume.voxel(level, keeper, key, [x, y, z]).expect("voxel");
                            let [u, v, layer] = voxel.texel.map(|axis| axis as usize);
                            let offset = 4 * (u + width * (v + height * layer));
                            let actual = f64::from(bytes[offset + voxel.lane as usize]) / 255.0;
                            let expected = field.heaped_profile(
                                voxel.centre,
                                stamp.time,
                                stamp.parameters,
                                stamp.procedural_share,
                            );
                            assert!(
                                (actual - expected).abs() <= PROFILE_TOLERANCE,
                                "level {level}, part {keeper}, tick {}, centre {:?}: {actual} vs {expected}",
                                stamp.tick,
                                voxel.centre
                            );
                            if expected == 0.0 {
                                clear_below = true;
                                counts[0] += 1;
                            } else {
                                counts[if expected >= 0.95 { 1 } else { 2 }] += 1;
                                counts[3] += usize::from(clear_below);
                            }
                        }
                    }
                }
            }
        }
    }
    counts
}

#[test]
fn weather_volume_keeps_each_part_and_apron_at_its_key_ticks() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "weather_volume",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let (profile, types) = model();
    let field = Field::new(7, profile, types.clone()).expect("model");
    let site = DeviceSite::untracked(device.clone());
    let mut volume = WeatherVolume::new(
        &site,
        7,
        profile,
        types,
        WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 4,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("volume");
    for speed in [1.0, 60.0] {
        volume.invalidate();
        let weather = Parameters {
            kind: 1.0,
            coverage: 1.0,
            wind: [40.0, 0.0],
            time_scale: speed,
            tower: None,
        };
        let mut state = State::new(weather, 10.0, 0).expect("state");
        let cell = field.cell(0, 0, 0);
        state
            .step(1, (cell.birth + cell.life * 0.5) / speed)
            .expect("mature cell");
        let camera = |state: &State| state.to_world(CAMERA_AIR);
        let (_, bytes) = submit(&mut volume, &device, &queue, &state, camera(&state));
        let witnesses = compare(&field, &volume, &bytes);
        assert!(
            witnesses.into_iter().all(|count| count > 0),
            "{witnesses:?}"
        );
        assert_eq!(volume.keys().expect("keys").0, 1);
        let check_reader = |volume: &WeatherVolume, shown: u64, camera: [f64; 2]| {
            let (_, keys) = volume.keys().expect("submitted keys");
            for (keeper, part) in keys.iter().enumerate() {
                let [nx, _, nz] = volume.part_extent(0, keeper).expect("fine keeper");
                let origin = camera.map(|axis| (axis / 50.0).floor() * 50.0 - 300.0);
                let probe = (1..nx - 1)
                    .map(|x| {
                        volume
                            .voxel(0, keeper, 0, [x, 3, nz / 2])
                            .expect("fine voxel centre")
                            .centre
                    })
                    .max_by(|a, b| {
                        let edge = |point: &[f64; 3]| {
                            let local = point[0] - origin[0];
                            local.min(600.0 - local)
                        };
                        edge(a).total_cmp(&edge(b))
                    })
                    .expect("interior voxel in the keeper");
                let [a, b] = part.stamps.map(|stamp| {
                    let raw = field.heaped_profile(
                        probe,
                        stamp.time,
                        stamp.parameters,
                        stamp.procedural_share,
                    );
                    ((255.0 * raw).round() / 255.0).powf(0.6) * 0.05
                });
                let [older, newer] = part.stamps.map(|stamp| stamp.tick);
                let weight = shown_weight(shown, older, newer);
                let expected = a + (b - a) * weight;
                let actual = read_density(volume, &site, &queue, probe);
                assert!(
                    (actual - expected).abs() < 0.0005,
                    "{speed}x, shown {shown}, keeper {keeper}, keys {older}/{newer}: GPU {actual}, model {expected}"
                );
            }
        };
        for tick in 2..=9 {
            state.step(tick, 1.0 / 60.0).expect("weather tick");
            let (_, bytes) = submit(&mut volume, &device, &queue, &state, camera(&state));
            compare(&field, &volume, &bytes);
            let (shown, parts) = volume.keys().expect("keys");
            assert_eq!(shown, tick.saturating_sub(4).max(1));
            check_reader(&volume, shown, CAMERA_AIR);
            for (turn, part) in parts.iter().enumerate() {
                let newer = part.stamps[1].tick;
                if tick % 4 == (turn as u64 * 2 + 1) % 4 {
                    assert_eq!(newer, tick);
                } else {
                    assert!(newer < tick);
                }
                let older = part.stamps[0].tick;
                let weight = if newer == older {
                    0.0
                } else {
                    f64::from(u32::try_from(shown.saturating_sub(older)).expect("bounded ticks"))
                        / f64::from(u32::try_from(newer - older).expect("bounded ticks"))
                };
                assert!((f64::from(part.weight) - weight).abs() <= 1e-6);
            }
        }
        let before = volume.keys().expect("before short hitch").1;
        for tick in 10..=11 {
            state.step(tick, 1.0 / 60.0).expect("unsubmitted tick");
        }
        let (_, bytes) = submit(&mut volume, &device, &queue, &state, camera(&state));
        compare(&field, &volume, &bytes);
        let (shown, after) = volume.keys().expect("two-tick hitch");
        assert_eq!(shown, 7);
        check_reader(&volume, shown, CAMERA_AIR);
        assert_eq!(
            after[0].stamps.map(|stamp| stamp.tick),
            before[0].stamps.map(|stamp| stamp.tick)
        );
        assert_eq!(
            after[1].stamps.map(|stamp| stamp.tick),
            [before[1].stamps[1].tick, 11]
        );
        let dropped = volume.dropped_ticks();
        for tick in 12..=17 {
            state
                .step(
                    tick,
                    if tick == 12 {
                        86400.0 / speed
                    } else {
                        1.0 / 60.0
                    },
                )
                .expect("hitch with a day of air-frame travel");
        }
        let (runs, bytes) = submit(&mut volume, &device, &queue, &state, CAMERA_AIR);
        assert!(runs);
        compare(&field, &volume, &bytes);
        let (shown, parts) = volume.keys().expect("keys");
        assert_eq!(volume.dropped_ticks(), dropped + 2);
        assert_eq!(shown, 13);
        check_reader(&volume, shown, state.to_air(CAMERA_AIR));
        assert!(
            parts
                .iter()
                .all(|part| part.stamps[0].tick < 17 && part.stamps[1].tick == 17)
        );
        let (runs, repeated) = submit(&mut volume, &device, &queue, &state, CAMERA_AIR);
        assert!(!runs);
        assert_eq!(repeated, bytes);
    }
}

#[test]
fn weather_volume_reader_uses_the_keepers_apron_before_blending_keys() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "weather_volume reader",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let (profile, types) = model();
    let field = Field::new(7, profile, types.clone()).expect("model");
    let site = DeviceSite::untracked(device.clone());
    let mut volume = WeatherVolume::new(
        &site,
        7,
        profile,
        types.clone(),
        WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("volume");
    let mut state = State::new(
        Parameters {
            kind: 1.0,
            coverage: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        60.0,
        0,
    )
    .expect("state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cell");
    submit(&mut volume, &device, &queue, &state, CAMERA_AIR);
    state
        .set_target(Parameters {
            coverage: 0.0,
            ..state.parameters()
        })
        .expect("clear");
    for tick in 2..=4 {
        state.step(tick, 20.0).expect("weather ramp");
        submit(&mut volume, &device, &queue, &state, CAMERA_AIR);
    }
    let (_, keys) = volume.keys().expect("keys");
    let keeper = 0;
    let part = keys[keeper];
    assert!(part.weight > 0.0 && part.weight < 1.0);
    let solver = |p: [f64; 3], key: usize| {
        let stamp = part.stamps[key];
        field.heaped_profile(p, stamp.time, stamp.parameters, stamp.procedural_share)
    };
    // The first part's last interior voxel and its right apron straddle
    // x = 900. Stay on the line through their centres on both other axes.
    let [width, _, _] = volume.part_extent(0, keeper).expect("dimensions");
    let mut best = ([0.0; 3], 0.0, 0.0);
    for z in 0..12 {
        for y in 0..19 {
            let a = volume
                .voxel(0, keeper, 0, [width - 2, y, z + 1])
                .expect("interior")
                .centre;
            let b = volume
                .voxel(0, keeper, 0, [width - 1, y, z + 1])
                .expect("apron")
                .centre;
            if (a[2] - CAMERA_AIR[1]).abs() > 125.0 || (b[0] - a[0] - 50.0).abs() > f64::EPSILON {
                continue;
            }
            let fraction = 0.49;
            let extinction = types[0].extinction();
            let filtered =
                |key| (solver(a, key) * (1.0 - fraction) + solver(b, key) * fraction).powf(0.6);
            let weight = f64::from(part.weight);
            let expected = (filtered(0) * (1.0 - weight) + filtered(1) * weight) * extinction;
            let stopped = (solver(a, 0).powf(0.6) * (1.0 - weight)
                + solver(a, 1).powf(0.6) * weight)
                * extinction;
            let error = (expected - stopped).abs();
            if error > best.2 {
                best = (
                    [a[0] + fraction * (b[0] - a[0]), a[1], a[2]],
                    expected,
                    error,
                );
            }
        }
    }
    let (probe, expected, stopped) = best;
    let tolerance = 0.000_3;
    assert!(
        stopped > tolerance,
        "filter stopped at face differs by {stopped}"
    );
    let actual = read_density(&volume, &site, &queue, probe);
    assert!(
        (actual - expected).abs() < tolerance,
        "{probe:?}: {actual} vs {expected}"
    );
}

fn read_density(
    volume: &WeatherVolume,
    device: &DeviceSite,
    queue: &wgpu::Queue,
    point: [f64; 3],
) -> f64 {
    read_volume_sample(volume.profiles(), volume.view_data(), device, queue, point)[0]
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "test probe is camera relative"
)]
pub(super) fn read_volume_sample(
    profiles: &wgpu::Buffer,
    view: &wgpu::Buffer,
    device: &DeviceSite,
    queue: &wgpu::Queue,
    point: [f64; 3],
) -> [f64; 2] {
    use std::fmt::Write as _;
    let mut source = [
        include_str!("../src/erosion.wgsl"),
        include_str!("../src/weather_volume/threshold.wgsl"),
        WeatherVolume::read_shader(),
    ]
    .join("\n");
    write!(
        source,
        r"
@group(0) @binding(0) var<storage, read> weather_profiles: array<u32>;
@group(0) @binding(1) var<storage, read> weather_volume: WeatherVolumeView;
@group(0) @binding(2) var<storage, read_write> output: vec2<f32>;
@compute @workgroup_size(1)
fn probe() {{
    output = weather_heaped(vec3({:.8}, {:.8}, {:.8}), vec2(0.0));
}}
",
        point[0] as f32, point[1] as f32, point[2] as f32,
    )
    .expect("reader source");
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("weather volume reader probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("weather volume reader probe"),
        layout: None,
        module: &shader,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("weather volume reader probe"),
        size: 8,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("weather volume reader probe"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: profiles.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: view.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    let readback = Readback::buffer(device, &mut encoder, &output, ..);
    let bytes = readback.wait(device, queue.submit([encoder.finish()]));
    let (values, remainder) = bytes.as_chunks::<4>();
    assert_eq!(remainder, [0u8; 0]);
    std::array::from_fn(|i| f64::from(f32::from_le_bytes(values[i])))
}

#[test]
fn heaped_column_keeps_the_other_parts_new_key_out_of_the_face_filter() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "heaped part face",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let (profile, types) = model();
    let field = Field::new(7, profile, types.clone()).expect("model");
    let mut volume = WeatherVolume::new(
        &site,
        7,
        profile,
        types.clone(),
        WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 8,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
    )
    .expect("two parts");
    let mut state = State::new(
        Parameters {
            kind: 1.0,
            coverage: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        0.06,
        0,
    )
    .expect("state");
    let cell = field.cell(0, 0, 0);
    state
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cell");
    for tick in 1..=27 {
        if tick > 1 {
            state.step(tick, 1.0 / 60.0).expect("established weather");
        }
        submit(&mut volume, &device, &queue, &state, CAMERA_AIR);
        if tick == 25 {
            state
                .set_target(Parameters {
                    coverage: 0.0,
                    ..state.parameters()
                })
                .expect("ramp to clear");
        }
    }
    let solve = |p, stamp: thrum_clouds::RowStamp| {
        field.heaped_profile(p, stamp.time, stamp.parameters, stamp.procedural_share)
    };
    let [nx, ny, nz] = volume.part_extent(0, 0).expect("first part");
    let stamps = volume.keys().expect("submitted keys").1[0].stamps;
    let mut edge = None;
    let fraction = 0.49;
    for z in 1..nz - 1 {
        for y in 0..ny {
            let a = volume
                .voxel(0, 0, 0, [nx - 2, y, z])
                .expect("interior")
                .centre;
            let b = volume.voxel(0, 0, 0, [nx - 1, y, z]).expect("apron").centre;
            if (b[0] - a[0] - 50.0).abs() > f64::EPSILON || (a[2] - CAMERA_AIR[1]).abs() > 125.0 {
                continue;
            }
            let profiles = stamps.map(|stamp| [solve(a, stamp), solve(b, stamp)]);
            if profiles
                .iter()
                .all(|[a, b]| *a >= 0.25 && *b >= 0.25 && (a - b).abs() >= 0.1)
            {
                edge = Some((a, b));
            }
        }
    }
    let (a, b) = edge.expect("puff centred on both sides of a staggered part face");
    let sample = [a[0] + fraction * (b[0] - a[0]), a[1], a[2]];
    let extinction = types[0].extinction();
    let tolerance = 0.00025;
    for tick in 28..=30 {
        state.step(tick, 1.0 / 60.0).expect("ramp tick");
        submit(&mut volume, &device, &queue, &state, CAMERA_AIR);
        let (_, parts) = volume.keys().expect("submitted keys");
        let keeper = parts[0];
        let neighbour = parts[1];
        assert_ne!(
            keeper.stamps.map(|stamp| stamp.tick),
            neighbour.stamps.map(|stamp| stamp.tick)
        );
        let w = f64::from(keeper.weight);
        let blend = |[a, b]: [f64; 2]| extinction * ((1.0 - w) * a.powf(0.6) + w * b.powf(0.6));
        let values = keeper
            .stamps
            .map(|stamp| [solve(a, stamp), solve(b, stamp)]);
        let expected = blend(values.map(|[a, b]| a * (1.0 - fraction) + b * fraction));
        let actual = read_density(&volume, &site, &queue, sample);
        assert!(
            (actual - expected).abs() < tolerance,
            "tick {tick}: {actual} vs {expected}"
        );
        if tick == 29 {
            assert_eq!(neighbour.stamps[1].tick, tick);
            assert_eq!(solve(b, neighbour.stamps[1]), 0.0);
            assert!(w >= 0.5);
            let wrong_clamp = blend(values.map(|[a, _]| a));
            let wrong_neighbour = blend(std::array::from_fn(|i| {
                values[i][0] * (1.0 - fraction) + solve(b, neighbour.stamps[i]) * fraction
            }));
            assert!((actual - wrong_clamp).abs() > tolerance);
            assert!((actual - wrong_neighbour).abs() > tolerance);
        }
    }
}

#[test]
fn weather_volume_reseeds_after_a_cut_a_backward_tick_and_a_replaced_device() {
    let Some(thrum_test_support::Opened {
        gpu, device, queue, ..
    }) = thrum_test_support::open(
        "weather volume resets",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let (profile, types) = model();
    let field = Field::new(7, profile, types.clone()).expect("weather field");
    let new_volume = |device: &wgpu::Device| {
        WeatherVolume::new(
            &DeviceSite::untracked(device.clone()),
            7,
            profile,
            types.clone(),
            WeatherVolumeProfile {
                size: 12,
                voxels: vec![50.0, 100.0],
                parts: [2, 1],
                key_interval: 4,
                coarse: Vec::new(),
                coarse_slots: 0,
            },
        )
        .expect("two-part weather volume")
    };
    let mut volume = new_volume(&device);
    let mut start = State::new(
        Parameters {
            kind: 1.0,
            coverage: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        0.048,
        0,
    )
    .expect("state");
    let cell = field.cell(0, 0, 0);
    start
        .step(1, cell.birth + 0.5 * cell.life)
        .expect("mature cloud");
    let future = verify_reset_interval(&field, &mut volume, &device, &queue, start.clone());
    // A backward tick resets even though generation, epoch and timeline did not change.
    let mut future = future;
    future
        .step(future.tick() + 1, 1.0 / 60.0)
        .expect("forward endpoint");
    drop(verify_reset_interval(
        &field,
        &mut volume,
        &device,
        &queue,
        start.clone(),
    ));
    // A cut at a forward endpoint invalidates both previously retained keys.
    volume.invalidate();
    drop(verify_reset_interval(
        &field,
        &mut volume,
        &device,
        &queue,
        future,
    ));
    // A replacement adapter creates its own buffers before the first draw.
    let (device, queue) = gpu.fresh_adapter().device(
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    );
    drop(verify_reset_interval(
        &field,
        &mut new_volume(&device),
        &device,
        &queue,
        start,
    ));
}

fn verify_reset_interval(
    field: &Field,
    volume: &mut WeatherVolume,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut state: State,
) -> State {
    let site = DeviceSite::untracked(device.clone());
    let reset = state.tick();
    let (runs, bytes) = submit(volume, device, queue, &state, CAMERA_AIR);
    assert!(runs);
    compare(field, volume, &bytes);
    let (shown, parts) = volume.keys().expect("seeded parts");
    assert_eq!(shown, reset);
    assert!(
        parts
            .iter()
            .all(|part| part.stamps.map(|stamp| stamp.tick) == [reset; 2])
    );
    let first = state.parameters();
    state
        .set_target(Parameters {
            coverage: if first.coverage > 0.5 { 0.0 } else { 1.0 },
            ..first
        })
        .expect("changing weather");
    let density = |p, stamp: thrum_clouds::RowStamp| {
        field
            .heaped_profile(p, stamp.time, stamp.parameters, stamp.procedural_share)
            .powf(0.6)
            * 0.05
    };
    let reset_stamp = parts[0].stamps[0];
    let probes: [[f64; 3]; 2] = std::array::from_fn(|keeper| {
        let turn = 2 * u64::try_from(keeper).expect("two parts") + 1;
        let mut first_turn = state.clone();
        for tick in reset + 1..=reset + 4 {
            first_turn.step(tick, 1.0 / 60.0).expect("first key state");
            if tick % 4 == turn {
                break;
            }
        }
        let new_stamp = thrum_clouds::RowStamp {
            tick: first_turn.tick(),
            time: first_turn.time(),
            parameters: first_turn.parameters(),
            procedural_share: first_turn.procedural_share(),
        };
        let [nx, ny, nz] = volume.part_extent(0, keeper).expect("fine dimensions");
        let mut best = ([0.0; 3], 0.0_f64);
        for z in 2..nz - 2 {
            for x in 2..nx - 2 {
                for y in 0..ny {
                    let point = volume
                        .voxel(0, keeper, 0, [x, y, z])
                        .expect("interior voxel")
                        .centre;
                    let fine_origin = CAMERA_AIR.map(|axis| (axis / 50.0).floor() * 50.0 - 300.0);
                    if [point[0] - fine_origin[0], point[2] - fine_origin[1]]
                        .iter()
                        .any(|&local| local.min(600.0 - local) < 2.3 * 50.0)
                    {
                        continue;
                    }
                    let difference =
                        (density(point, reset_stamp) - density(point, new_stamp)).abs();
                    if difference > best.1 {
                        best = (point, difference);
                    }
                }
            }
        }
        assert!(
            best.1 > 0.005,
            "part {keeper} has no changing-density witness: {best:?}"
        );
        best.0
    });
    let mut rejects_early = false;
    let mut rejects_newer_only = [false; 2];
    for tick in reset + 1..=reset + 5 {
        state.step(tick, 1.0 / 60.0).expect("tick after reset");
        submit(volume, device, queue, &state, CAMERA_AIR);
        let (shown, parts) = volume.keys().expect("retained reset keys");
        assert_eq!(shown, reset.max(tick.saturating_sub(4)));
        for (keeper, part) in parts.iter().enumerate() {
            let [older, newer] = part.stamps.map(|stamp| stamp.tick);
            let weight = shown_weight(shown, older, newer);
            if tick <= reset + 4 {
                assert_eq!(weight, 0.0);
            } else {
                assert!(weight > 0.0);
            }
            let p = probes[keeper];
            let [a, b] = part.stamps.map(|stamp| density(p, stamp));
            let actual = read_density(volume, &site, queue, p);
            let expected = a + (b - a) * weight;
            let tolerance = 0.0005;
            assert!(
                (actual - expected).abs() < tolerance,
                "reset {reset}, tick {tick}, part {keeper}, keys {older}/{newer}: GPU {actual}, model {expected}"
            );
            if tick <= reset + 4 && newer != older {
                let early = a + (b - a) * shown_weight(tick, newer, newer + 4);
                rejects_early |= (actual - early).abs() > tolerance;
                rejects_newer_only[keeper] |= (actual - b).abs() > tolerance;
            }
        }
    }
    assert!(
        rejects_early,
        "elapsed since the write shows a new key too early"
    );
    assert!(
        rejects_newer_only.into_iter().all(|rejected| rejected),
        "newer-only must fail the GPU comparison for both keepers: {rejects_newer_only:?}"
    );
    state
}

fn shown_weight(shown: u64, older: u64, newer: u64) -> f64 {
    if newer == older {
        0.0
    } else {
        let span = u32::try_from(newer - older).expect("fixture key interval");
        let elapsed = u32::try_from(shown.saturating_sub(older).min(u64::from(span)))
            .expect("elapsed within the fixture key interval");
        f64::from(elapsed) / f64::from(span)
    }
}
