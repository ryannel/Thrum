#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture brick coordinates stay small and in the window"
)]
use super::*;
use thrum_cloud_model::{HeapedForm, Parameters, Profile};

// The valley's heaped field, so residency is checked on the banks it serves.
fn valley() -> Field {
    let (model, types) = valley_model();
    Field::new(39, model, types)
        .expect("valley field")
        .with_heaped_form(HeapedForm::Plumes)
}

fn valley_model() -> (Profile, Vec<Type>) {
    let kind = |depth, deck| Type {
        base: 1600.0,
        depth,
        liquid_water: 0.000_33,
        droplet_radius: 0.000_011,
        deck,
        profile: [0.45, 0.33],
    };
    (
        Profile {
            pitch: 4600.0,
            puff_fade: 300.0,
            puff_erosion: 0.85,
            period: 1800.0,
            detail_mean: 0.5,
            erosion: 0.61,
        },
        vec![
            kind([465.0, 680.0], 1.0),
            kind([1550.0, 2900.0], 0.5),
            kind([1450.0, 3800.0], 0.0),
        ],
    )
}

fn plumes(field: &Field, coverage: f64, kind: f64, time: f64, reach: f64) -> Vec<HeapedPlume> {
    let parameters = Parameters {
        coverage,
        kind,
        wind: [10.0, 0.0],
        time_scale: 1.0,
        tower: None,
    };
    let sites = (reach / 4600.0).ceil() as i64 + 2;
    let mut plumes = Vec::new();
    for x in -sites..=sites {
        for z in -sites..=sites {
            field.visit_heaped_plumes([x, z], time, parameters, 1.0, |plume| {
                if plume.strength > 0.0 {
                    plumes.push(plume);
                }
            });
        }
    }
    plumes
}

const BOTTOM: f64 = 1600.0;
const DEPTH: f64 = 3800.0;

fn layers(level: CoarseLevel) -> u32 {
    (DEPTH / (f64::from(BRICK) * level.voxel[1])).ceil() as u32
}

fn layers_of(levels: &[CoarseLevel]) -> Vec<u32> {
    levels.iter().copied().map(layers).collect()
}

fn window(level: CoarseLevel) -> [i32; 2] {
    [-(level.side.cast_signed() / 2); 2]
}

#[test]
fn every_nonzero_profile_texel_lies_in_a_resident_brick() {
    let field = valley();
    let all = plumes(&field, 0.726, 0.42, 300.0, 30_000.0);
    assert!(!all.is_empty(), "the broken valley sky has banks");
    let side = HEAPED_PLUME_SIDE;
    let intervals = (side - 1) as f64;
    for level in [
        CoarseLevel {
            voxel: [100.0, 50.0],
            side: 60,
        },
        CoarseLevel {
            voxel: [400.0, 200.0],
            side: 20,
        },
    ] {
        let size = [
            f64::from(BRICK) * level.voxel[0],
            f64::from(BRICK) * level.voxel[1],
        ];
        let bricks = reached(level, layers(level), BOTTOM, window(level), all.iter());
        let extent = f64::from(level.side / 2) * size[0];
        let mut checked = 0;
        for plume in &all {
            let profile = &HEAPED_PLUME_PROFILES[plume.profile * side.pow(3)..][..side.pow(3)];
            for (index, &value) in profile.iter().enumerate() {
                if value == 0 {
                    continue;
                }
                let [x, z, y] = [index % side, index / side % side, index / side / side]
                    .map(|i| i as f64 / intervals);
                let [u, v] = [x * 2.0 - 1.0, z * 2.0 - 1.0].map(|t| t * 0.999);
                let [cos, sin] = plume.heading;
                let (a, b) = (u * plume.half_width[0], v * plume.half_width[1]);
                let world = [
                    plume.origin[0] + cos * a - sin * b,
                    plume.origin[2] + sin * a + cos * b,
                ];
                let risen = plume.risen()[index % 2];
                let height = plume.origin[1] + y * plume.height * risen - BOTTOM;
                if world.iter().any(|axis| axis.abs() >= extent) || !(0.0..DEPTH).contains(&height)
                {
                    continue;
                }
                let brick = [
                    (world[0] / size[0]).floor() as i32,
                    (height / size[1]).floor() as i32,
                    (world[1] / size[0]).floor() as i32,
                ];
                let n = level.side.cast_signed();
                let local = [brick[0] - window(level)[0], brick[2] - window(level)[1]];
                assert!(
                    bricks[(local[0] + n * (local[1] + n * brick[1])) as usize],
                    "texel {index} of a bank at {:?} lies in brick {brick:?}, which is not resident",
                    plume.origin
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "the window holds banks");
        let dense = level.side.pow(2) * layers(level);
        let resident = bricks.iter().filter(|&&on| on).count();
        assert!(
            resident < dense as usize,
            "residency keeps clear air out: {resident} of {dense}"
        );
    }
}

#[test]
fn occupancy_cells_cover_the_profile_at_every_grid() {
    for count in [1, 2, 4, 8] {
        let grids = occupancy(count);
        assert_eq!(
            grids.len(),
            HEAPED_PLUME_PROFILES.len() / HEAPED_PLUME_SIDE.pow(3)
        );
        for cells in grids {
            assert!(cells.iter().any(|&on| on));
        }
    }
    assert!(occupancy(1).iter().all(|cells| cells == &[true]));
}

/// Resident bricks and pool bytes of the valley's fair and broken skies.
/// `cargo test -p thrum-clouds --release valley_residency -- --ignored --nocapture`
#[test]
#[ignore = "prints the pool sizing record"]
fn valley_residency() {
    let field = valley();
    let levels = [
        ([100.0, 50.0], 60),
        ([200.0, 100.0], 60),
        ([400.0, 200.0], 60),
        ([800.0, 400.0], 60),
        ([1600.0, 800.0], 38),
    ]
    .map(|(voxel, side)| CoarseLevel { voxel, side });
    for (name, coverage, kind) in [("fair", 0.5, 1.0), ("broken", 0.726, 0.42)] {
        for time in [0.0, 600.0, 1200.0] {
            // Three held keys a quarter second apart.
            let held: Vec<_> = [0.0, 0.25, 0.5]
                .iter()
                .flat_map(|dt| plumes(&field, coverage, kind, time + dt, 250_000.0))
                .collect();
            let started = std::time::Instant::now();
            let mut seen = HashSet::new();
            let unique = held
                .iter()
                .filter(|plume| {
                    seen.insert((
                        plume.origin.map(f64::to_bits),
                        plume.height.to_bits(),
                        plume.profile,
                    ))
                })
                .copied()
                .collect::<Vec<_>>();
            let thick = layers_of(&levels);
            let origins = levels.map(window);
            let counts = std::array::from_fn::<_, 5, _>(|index| {
                let level = levels[index];
                let wanted = reached(level, layers(level), BOTTOM, origins[index], unique.iter());
                let hole = covered(&levels, &thick, [100.0, 192.0], index, &origins, [0.0; 2]);
                wanted
                    .iter()
                    .zip(&hole)
                    .filter(|(w, h)| **w && !**h)
                    .count()
            });
            let total: usize = counts.iter().sum();
            println!(
                "{name} t={time}: bricks {counts:?} total {total} pool {:.1} MiB residency {:.1} ms",
                total as f64 * f64::from(NODE_COUNT) * 4.0 / 1_048_576.0,
                started.elapsed().as_secs_f64() * 1e3
            );
        }
    }
}

thrum_test_support::macos_gpu_test! {
    fn sparse_levels_hold_what_the_formation_walk_draws_on_both_recipes() {
        compare_with_walk();
    }
}

// Fill sparse levels over the valley's broken sky and read them, on the
// portable buffers and on the texture recipe, beside the formation walk at
// the same points and key.
#[cfg(target_os = "macos")]
#[expect(clippy::too_many_lines, reason = "one fixture and its probe")]
fn compare_with_walk() {
    use crate::weather_volume::{
        READ_BUFFERS, READ_SHADER, READ_TEXTURES, WeatherVolume, key_shader,
    };
    use std::time::Duration;
    use thrum_cloud_model::State;
    use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
    use thrum_test_support::readback::Readback;

    let Some(gpu) = thrum_test_support::open(
        "sparse coarse levels",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let (model, types) = valley_model();
    let levels = [([200.0, 100.0], 16), ([400.0, 200.0], 16)]
        .map(|(voxel, side)| CoarseLevel { voxel, side })
        .to_vec();
    let mut volume = WeatherVolume::new_with_heaped_form(
        &DeviceSite::untracked(gpu.device.clone()),
        39,
        model,
        types,
        crate::WeatherVolumeProfile {
            size: 64,
            voxels: vec![150.0],
            parts: [2, 2],
            key_interval: 4,
            coarse: levels.clone(),
            coarse_slots: 6000,
        },
        HeapedForm::Plumes,
    )
    .expect("sparse volume");
    volume.rebuild(1, 1);
    let mut state = State::new(
        Parameters {
            coverage: 0.726,
            kind: 0.42,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        5.0,
        0,
    )
    .expect("broken weather")
    .with_initial_time(400.0)
    .expect("weather time");
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    for tick in 0..=12 {
        if tick > 0 {
            state.step(tick, frame.as_secs_f64()).expect("weather step");
        }
        let time = EffectTime {
            epoch: 1,
            timeline: 1,
            tick,
            tick_duration: frame,
            alpha: 0.0,
            display_phase: 0.0,
            capture: false,
        };
        volume
            .upload(&gpu.queue, time, &state, [0.0; 2])
            .expect("volume upload");
        volume.upload_view(&gpu.queue, [0.0; 2]);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            volume.encode(&mut pass);
        }
        gpu.queue.submit([encoder.finish()]);
        volume.submitted();
    }
    let record = volume.coarse_record().expect("sparse levels");
    assert!(record.resident > 0 && record.missing == 0, "{record:?}");
    // Points outside the fine level, inside the first coarse level's full
    // share, across the layer.
    let mut points = Vec::new();
    for x in -40..40 {
        for z in -40..40 {
            for y in 0..12 {
                let p = [
                    x as f32 * 293.0 + 17.0,
                    1650.0 + y as f32 * 290.0,
                    z as f32 * 307.0 - 23.0,
                ];
                if p[0].abs().max(p[2].abs()) > 4000.0 && p[0].abs().max(p[2].abs()) < 9_500.0 {
                    points.push([p[0], p[1], p[2], 0.0]);
                }
            }
        }
    }
    for textures in [false, true] {
        let read = if textures {
            READ_TEXTURES
        } else {
            READ_BUFFERS
        };
        let bindings = if textures {
            "@group(0) @binding(0) var weather_profiles_tex: texture_3d<f32>;\n\
             @group(0) @binding(3) var far_profiles_tex: texture_3d<f32>;\n\
             @group(0) @binding(4) var noise_sampler: sampler;\n"
        } else {
            "@group(0) @binding(0) var<storage, read> weather_profiles: array<u32>;\n"
        };
        let source = [
            include_str!("../../erosion.wgsl").to_string(),
            include_str!("../threshold.wgsl").to_string(),
            bindings.to_string(),
            key_shader(format!("{READ_SHADER}\n{read}"), true, true),
            r"
@group(0) @binding(1) var<storage, read> weather_volume: WeatherVolumeView;
@group(0) @binding(2) var<storage, read_write> probes: array<vec4<f32>>;
@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&probes) { return; }
    let point = probes[id.x].xyz;
    let level = weather_volume.levels[1];
    let coarse = weather_coarse(level, point);
    let slots = u32(weather_volume.keys.w);
    let local = point - vec3(weather_volume.far_grid.x, 0.0, weather_volume.far_grid.y);
    let walk = far_cloud_profile(far_cloud_range(far_cloud_bin(local.xz), 0u), local, level.metres.z);
    let p = (point.xz - level.metres.xy) / level.metres.z;
    let y = (point.y - level.metres.w) / level.shape.x;
    let brick = vec3<u32>(vec3(p.x, y, p.y) / 8.0);
    let side = level.atlas.y;
    let entry = weather_page(level.atlas.x + brick.x + side * (brick.z + side * brick.y));
    // The occupancy mask bit of the 2-voxel block the point filters within.
    var marked = 0.0;
    if entry != 0u && entry != WEATHER_MISSING {
        let block = clamp(floor((vec3(p.x, y, p.y) - vec3<f32>(brick) * 8.0) * 0.5), vec3(0.0), vec3(3.0));
        let bit = u32(block.x) + 4u * (u32(block.z) + 4u * u32(block.y));
        let word = weather_page(weather_mask_base() + 2u * (entry - 1u) + bit / 32u);
        marked = f32((word >> (bit % 32u)) & 1u);
    }
    probes[id.x] = vec4(coarse.keys[slots % 3u], walk, coarse.weight, f32(entry != 0u) + marked);
}
"
            .to_string(),
        ]
        .join("\n");
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("sparse probe"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let pipeline = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("sparse probe"),
                layout: None,
                module: &module,
                entry_point: Some("probe"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
        let probes = wgpu::util::DeviceExt::create_buffer_init(
            &gpu.device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("sparse probes"),
                contents: bytemuck::cast_slice(&points),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            },
        );
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let profiles_view = volume
            .profiles_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let far_view = volume
            .far_profiles_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 1,
                resource: volume.view_data().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: probes.as_entire_binding(),
            },
        ];
        if textures {
            entries.extend([
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&profiles_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&far_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ]);
        } else {
            entries.push(wgpu::BindGroupEntry {
                binding: 0,
                resource: volume.profiles().as_entire_binding(),
            });
        }
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sparse probe"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(
                u32::try_from(points.len().div_ceil(64)).expect("probes"),
                1,
                1,
            );
        }
        let readback = Readback::buffer(&gpu.device, &mut encoder, &probes, ..);
        let bytes = readback.wait(&gpu.device, gpu.queue.submit([encoder.finish()]));
        let values: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
        let (mut cloudy, mut lost, mut marked, mut total, mut largest) = (0, 0, 0, 0.0, 0.0_f32);
        for value in values {
            assert!(
                value[2] > 0.99,
                "probe inside the level's full share: {value:?}"
            );
            // Brick occupancy masks (WP47) are conservative: wherever the
            // level holds cloud, its block is marked occupied.
            assert!(
                value[0] <= 0.0 || value[3] > 1.5,
                "cloud in a block its occupancy mask calls empty: {value:?}"
            );
            if value[3] > 1.5 {
                marked += 1;
            }
            let difference = (value[0] - value[1]).abs();
            total += f64::from(difference);
            largest = largest.max(difference);
            // The walk filters at a slightly coarser mip than the fill, so
            // their faint margins differ; a bank's body must be present.
            if value[1] > 0.4 {
                cloudy += 1;
                if value[0] < 0.25 * value[1] {
                    lost += 1;
                    eprintln!("lost: coarse, walk, weight, resident = {value:?}");
                }
            }
        }
        let mean = total / values.len() as f64;
        eprintln!(
            "textures={textures}: {} probes, {cloudy} cloudy, {lost} lost, mean |coarse-walk| {mean:.4}, largest {largest:.3}; {record:?}",
            values.len()
        );
        assert!(cloudy > 100, "the broken sky reaches the probes");
        assert!(
            marked < values.len(),
            "masks mark some resident blocks clear: {marked} of {}",
            values.len()
        );
        assert_eq!(lost, 0, "every bank the walk draws is resident and filled");
        assert!(mean < 0.03, "coarse levels follow the walk: mean {mean}");
    }
}
