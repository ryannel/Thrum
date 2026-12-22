//! Compare the production WGSL wetness function to the f64 model on Metal.
use thrum_rain_model::{
    Canopy, Ground, GroundClass, GroundStores, Profile, Rain, RainState, Shelter, TickReport, Tree,
    WetPoint, band_fill, wetness_at,
};
use thrum_render::{binding, runtime::DeviceSite, wetness::PreparedWetness};
use thrum_water::wet_ground::{
    self as gpu_ground, GroundCell, HollowWetness, HollowsGround, ShoreWetness, WetGround,
};
use thrum_water_model::Exposure;
use wgpu::util::DeviceExt;

const DIM: usize = 16;
const CELL: f64 = 0.1;
const POINTS: usize = 4096;
const FILL_TOLERANCE: f64 = 0.0005;
const WATER_TOLERANCE: f64 = 0.000_001;
type Answer = [[f32; 4]; 3];

fn shelter(name: &str, low: [f64; 3], high: [f64; 3], share: f64) -> Shelter {
    let [x, y, z] = low;
    let [xx, _, zz] = high;
    let a = [x, y, z];
    let b = [xx, y, z];
    let c = [xx, y, zz];
    let d = [x, y, zz];
    Shelter {
        name: name.into(),
        triangles: vec![[a, b, c], [a, c, d]],
        share,
    }
}

fn wet_and_recede(tree: &Tree, stores: &mut GroundStores) -> RainState {
    let mut rain = RainState::new(tree);
    let mut report = TickReport::default();
    for (weather, steps) in [
        (
            Rain {
                flux: 60.0 / 3600.0,
                drying: 0.0,
            },
            120,
        ),
        (
            Rain {
                flux: 0.0,
                drying: 55.0 / 3600.0,
            },
            8,
        ),
        (
            Rain {
                flux: 8.0 / 3600.0,
                drying: 0.0,
            },
            8,
        ),
    ] {
        for _ in 0..steps {
            rain.step_with(tree, weather, stores, 0, 11.0, 1, &mut report)
                .expect("rain step");
            stores.step(weather, 11.0).expect("stores");
        }
    }
    rain
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture projects f64 state to GPU metres"
)]
fn run(opened: &thrum_test_support::Opened) {
    let profile = Profile::default();
    let canopy = Canopy::prepare(
        [0.0; 2],
        [DIM; 2],
        &[
            shelter("roof", [0.3, 1.4, 0.2], [1.1, 1.4, 1.3], 0.0),
            shelter("crown", [0.55, 0.75, 0.44], [1.46, 0.75, 1.45], 0.5),
        ],
        &profile,
    )
    .expect("two shelter layers");
    let bed: Vec<_> = (0..DIM * DIM)
        .map(|i| {
            let x = (i % DIM) as f64;
            let z = (i / DIM) as f64;
            0.002 * ((x - 11.0).powi(2) + (z - 9.0).powi(2))
        })
        .collect();
    let ground = Ground::new([0.0; 2], CELL, [DIM; 2], bed.clone()).expect("prepared ground");
    let class = GroundClass {
        soak: 2.0 / 3600.0,
        percolation: 0.5 / 3600.0,
        pores: 0.0012,
        relief: 0.0009,
        steepest: 0.53,
        share: 0.55,
        porosity: 0.7,
        film_roughness: 0.10,
    };
    let mut stores = GroundStores::new(&[class]).expect("class");
    let tree = Tree::prepare(&ground, &canopy, &profile).expect("tree");
    let rain = wet_and_recede(&tree, &mut stores);
    let levels = rain.levels(&tree);
    let hollows: Vec<_> = levels
        .iter()
        .enumerate()
        .map(|(i, &level)| HollowWetness {
            level: level as f32,
            mark: rain.marks()[i] as f32,
            margin: rain.bands()[i] as f32,
            held_fill: rain.held_fill(&tree, &class, i) as f32,
        })
        .collect();
    let cells = bed
        .iter()
        .zip(tree.labels())
        .map(|(&bed, &hollow)| GroundCell {
            bed: bed as f32,
            hollow,
            pit: if hollow == thrum_water_model::NO_HOLLOW {
                bed as f32
            } else {
                tree.node(hollow).lower as f32
            },
            class: 0,
        })
        .collect();
    let render_class = gpu_ground::GroundClass {
        relief: class.relief as f32,
        steepest: class.steepest as f32,
        share: class.share as f32,
        porosity: class.porosity as f32,
        film_roughness: class.film_roughness as f32,
        pattern: gpu_ground::ReliefPattern::default(),
    };
    let shore = ShoreWetness {
        bounds: [[2.0, 0.0], [3.0, 1.0]],
        level: 0.08,
        swash: 0.14,
        margin: 0.1,
    };
    let classes = [render_class];
    let mut field = WetGround::new(
        canopy.canopy_grid(),
        Some(HollowsGround {
            origin: [0.0; 2],
            spacing: CELL as f32,
            size: [DIM as u32; 2],
            cells,
        }),
        &classes,
        hollows.len(),
    )
    .expect("projection");
    field.set_shore(Some(shore));
    let reaches = std::array::from_fn(|i| {
        let s = stores.store(0, i);
        [s.surface as f32, s.fill as f32]
    });
    assert!(field.publish(&classes, &[reaches], &hollows));

    let mut state = 0xe5c9_8712_u32;
    let mut next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state >> 8) / f64::from(1u32 << 24)
    };
    let mut points = Vec::with_capacity(POINTS);
    let mut expected = Vec::with_capacity(POINTS);
    let mut slope_wrong = 0;
    let mut exposure_wrong = 0;
    let mut margin_samples = 0;
    let mut submerged_samples = 0;
    for i in 0..POINTS {
        let (x, z) = (next() * 1.59, next() * 1.59);
        let index = (z / CELL) as usize * DIM + (x / CELL) as usize;
        let label = tree.labels()[index] as usize;
        let margin_height = levels.get(label).and_then(|level| {
            let y = level + 0.5 * rain.bands()[label];
            (rain.bands()[label] > 0.0 && (y - bed[index]).abs() < 0.02).then_some(y)
        });
        let (point, normal, on_bed) = match i % 8 {
            0 => ([x, bed[index], z], [0.0, 1.0, 0.0], true),
            1 => (
                [x, margin_height.unwrap_or(bed[index]), z],
                [0.0, 1.0, 0.0],
                true,
            ),
            2 => ([x, bed[index], z], [0.6, 0.8, 0.0], true),
            3 => ([x, 1.05, z], [0.0, 1.0, 0.0], false),
            4 => ([x, 0.63, z], [0.0, 1.0, 0.0], false),
            5 => ([x, 1.65, z], [1.0, 0.0, 0.0], false),
            6 => ([x, 1.77, z], [0.48, 0.877_268_487_978_452_4, 0.0], false),
            _ => (
                [2.2 + next() * 0.5, 0.15 + next() * 0.3, next() * 0.99],
                [0.0, 1.0, 0.0],
                false,
            ),
        };
        let point = point.map(|v| f64::from(v as f32));
        let normal = normal.map(|v| f64::from(v as f32));
        if on_bed && let Some(&level) = levels.get(label) {
            margin_samples +=
                usize::from(point[1] > level && point[1] < level + rain.bands()[label]);
            submerged_samples += usize::from(point[1] < level);
        }
        let sample = |normal| {
            if on_bed {
                rain.wetness(&tree, &stores, 0, &canopy, point, normal, None)
                    .expect("inside bed")
            } else {
                wetness_at(&stores, 0, &canopy, point, normal, None)
            }
        };
        let mut correct = sample(normal);
        if i % 8 == 7 {
            correct = correct.with_band(band_fill(
                point[1] - f64::from(shore.level + shore.swash),
                f64::from(shore.margin),
            ));
        }
        let flat = sample([0.0, 1.0, 0.0]);
        if (flat.surface - correct.surface).abs() > WATER_TOLERANCE {
            slope_wrong += 1;
        }
        let open = thrum_rain_model::wetness(
            &stores,
            0,
            WetPoint {
                exposure: 1.0,
                normal,
                pattern: None,
            },
        );
        if (open.pores - correct.pores).abs() > FILL_TOLERANCE {
            exposure_wrong += 1;
        }
        points.push([
            [point[0] as f32, point[1] as f32, point[2] as f32, 0.0],
            [normal[0] as f32, normal[1] as f32, normal[2] as f32, 0.0],
        ]);
        expected.push(correct);
    }

    let prepared =
        PreparedWetness::new(&opened.device, &opened.queue, &field.provider()).expect("field");
    let output = probe(opened, &prepared, &points);
    assert!(
        margin_samples > 0 && submerged_samples > 0,
        "active falling margin and submerged points: {margin_samples}, {submerged_samples}"
    );
    compare(
        &points,
        &output,
        &expected,
        None,
        &format!("Flat wrong {slope_wrong}, open wrong {exposure_wrong}"),
    );
    assert!(
        slope_wrong >= 64,
        "wrong slope missed at {slope_wrong} points"
    );
    assert!(
        exposure_wrong >= 128,
        "open-only stores missed at {exposure_wrong} points"
    );
    check_puddle_contact(opened, &mut field, &classes, hollows);
}

// Probe the same wet slope on either side of the waterline in the dish.
// The optical underlay can show through the sheet's feathered edge without
// putting any ground water back into the submerged point's account.
fn check_puddle_contact(
    opened: &thrum_test_support::Opened,
    field: &mut WetGround,
    classes: &[gpu_ground::GroundClass; 1],
    mut hollows: Vec<HollowWetness>,
) {
    hollows.fill(HollowWetness {
        level: 0.015,
        mark: 0.015,
        ..HollowWetness::default()
    });
    let points =
        [0.016, 0.0149, 0.008, 0.002].map(|y| [[1.15, y, 0.95, 0.0], [0.0, 1.0, 0.0, 0.0]]);
    for share in [0.6, 0.0] {
        let stores = [[[share * classes[0].relief, 1.0]; 3]];
        assert!(field.publish(classes, &stores, &hollows));
        let wet = PreparedWetness::new(&opened.device, &opened.queue, &field.provider())
            .expect("puddle contact");
        let answers = probe(opened, &wet, &points);
        for (i, [material, film, _]) in answers.iter().enumerate() {
            let expected = if i == 3 { 0.0 } else { share };
            assert!(
                (film[2] - expected).abs() < 1e-5,
                "contact {i}, film {film:?}, expected {expected}"
            );
            if i > 0 {
                assert!(material[1] == 0.0 && material[2] == 0.0 && film[1] == 0.0);
            }
        }
    }
}

#[expect(
    clippy::print_stderr,
    reason = "retain the Metal error and negative controls"
)]
fn compare(
    points: &[[[f32; 4]; 2]],
    output: &[Answer],
    expected: &[thrum_rain_model::Wetness],
    appearance: Option<&[thrum_rain_model::Wetness]>,
    alternatives: &str,
) {
    assert_eq!(output.len(), POINTS);
    assert_eq!(expected.len(), POINTS);
    let mut largest_fill = 0_f64;
    let mut largest_surface = 0_f64;
    for (i, ([material, film, shaded], cpu)) in output.iter().zip(expected).enumerate() {
        for gpu in [material, film] {
            let fill = (f64::from(gpu[0]) - cpu.pores).abs();
            let surface = (f64::from(gpu[1]) - cpu.surface).abs();
            largest_fill = largest_fill.max(fill);
            largest_surface = largest_surface.max(surface);
            assert!(
                fill <= FILL_TOLERANCE && surface <= WATER_TOLERANCE,
                "point {i}, {:?}: GPU {gpu:?}, model {cpu:?}",
                points[i]
            );
        }
        let finish = appearance.map_or(cpu, |samples| &samples[i]);
        if appearance.is_some() {
            assert!(
                (f64::from(film[2]) - finish.cover).abs() < FILL_TOLERANCE,
                "film cover at {i}: {film:?}, expected {finish:?}"
            );
        }
        let dark = 0.98 * (1.0 - 0.55) * 0.4 / (1.0 - 0.55 * 0.4);
        let expected_base = 0.4 + (dark - 0.4) * finish.pores * 0.7;
        assert!(
            (f64::from(shaded[0]) - expected_base).abs() < FILL_TOLERANCE,
            "forward material at point {i} was {shaded:?}, expected {expected_base}"
        );
    }
    eprintln!(
        "Metal {POINTS} points, max fill error {largest_fill:e}, max surface error {largest_surface:e} m, {alternatives}"
    );
}

fn probe(
    opened: &thrum_test_support::Opened,
    field: &PreparedWetness,
    points: &[[[f32; 4]; 2]],
) -> Vec<Answer> {
    let device = &opened.device;
    let queue = &opened.queue;
    let stage = wgpu::ShaderStages::COMPUTE;
    let size = (points.len() * size_of::<Answer>()) as u64;
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("wetness point samples"),
        contents: bytemuck::cast_slice(points),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("wetness answers"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("wetness model probe"),
        entries: &[
            binding::storage(0, stage, true, 32),
            binding::storage(1, stage, false, size_of::<Answer>() as u64),
            binding::texture(
                2,
                stage,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ),
        ],
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("wetness model probe"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
            field.entry(2),
        ],
    });
    let source = field.shader(0, 2)
        + r"
        struct Point { position: vec4<f32>, normal: vec4<f32> }
        @group(0) @binding(0) var<storage, read> points: array<Point>;
        @group(0) @binding(1) var<storage, read_write> answers: array<array<vec4<f32>, 3>>;
        @compute @workgroup_size(64) fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
            if id.x >= arrayLength(&points) { return; }
            let p = points[id.x];
            let w = ground_wetness(p.position.xyz, p.normal.xyz);
            let film = ground_wetness_footprint(p.position.xyz, p.normal.xyz, 0.02);
            answers[id.x][0] = vec4(w.pores, w.surface, w.cover, 0.0);
            answers[id.x][1] = vec4(film.pores, film.surface, film.cover, 0.0);
            answers[id.x][2] = wet_material(p.position.xyz, p.normal.xyz, vec3(0.4), 0.88, 0.0);
        }
    ";
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("wetness evaluator"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let device_site = DeviceSite::untracked(device.clone());
    let pipeline_layout = device_site.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("wetness probe"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device_site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("wetness probe"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(
            u32::try_from(points.len().div_ceil(64)).expect("point count"),
            1,
            1,
        );
    }
    let read =
        thrum_test_support::readback::Readback::buffer(device, &mut encoder, &output, 0..size);
    bytemuck::cast_slice(&read.wait(device, queue.submit([encoder.finish()]))).to_vec()
}

#[test]
fn wetness_tracks_model_at_scattered_points() {
    let Some(opened) = thrum_test_support::open(
        "wetness_tracks_model_at_scattered_points",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    run(&opened);
    slanted_shelter_wetness(&opened);
}

// Independent tent weights over nearby tile centres. Both physical
// readings still have to match the one owning store at every sample.
fn finish_at(
    tiles: &thrum_rain_model::RainTiles,
    at: usize,
    [x, _, z]: [f64; 3],
) -> thrum_rain_model::Wetness {
    let terrain = tiles.terrain();
    let region = terrain.region;
    let mut total = 0.0;
    let mut pores = 0.0;
    let mut surface = 0.0;
    let mut cover = 0.0;
    let centre = region.centre(at);
    for dz in [-region.spacing, 0.0, region.spacing] {
        for dx in [-region.spacing, 0.0, region.spacing] {
            let p = [centre[0] + dx, centre[1] + dz];
            let Some(i) = region.index(p) else { continue };
            if terrain.ground[i].class != terrain.ground[at].class {
                continue;
            }
            let wx = (1.0 - (x - p[0]).abs() / region.spacing).max(0.0);
            let wz = (1.0 - (z - p[1]).abs() / region.spacing).max(0.0);
            let wet = tiles.wetness(i).expect("neighbour");
            let w = wx * wz;
            total += w;
            pores += w * wet.pores;
            surface += w * wet.surface;
            cover += w * wet.cover;
        }
    }
    thrum_rain_model::Wetness {
        pores: pores / total,
        surface: surface / total,
        cover: cover / total,
    }
}

fn shelter_field(dt: f64) -> thrum_rain_model::RainTiles {
    use std::sync::Arc;
    use thrum_rain_model::{Drain, RainPatch, RainRegion, RainTerrain, RainTiles, ShelterGrid};
    let wall = Shelter {
        name: "wall".into(),
        share: 0.0,
        triangles: vec![
            [[2.675, 0.0, 0.45], [2.675, 1.5, 0.45], [2.675, 1.5, 3.55]],
            [[2.675, 0.0, 0.45], [2.675, 1.5, 3.55], [2.675, 0.0, 3.55]],
        ],
    };
    let roof = shelter("roof", [0.30, 1.4, 0.4], [1.50, 1.4, 3.60], 0.0);
    let grid = Arc::new(
        ShelterGrid::prepare([0.0; 2], [40; 2], &[roof, wall], &Profile::default())
            .expect("roof and wall"),
    );
    let region = RainRegion {
        origin: [0.0; 2],
        spacing: 0.125,
        size: [32; 2],
    };
    let class = GroundClass {
        soak: 0.005,
        percolation: 0.001,
        pores: 0.000_04,
        relief: 0.0009,
        steepest: 3.0,
        share: 0.55,
        porosity: 0.7,
        film_roughness: 0.1,
    };
    let ground = (0..region.count().expect("probe terrain"))
        .map(|i| {
            let [x, z] = region.centre(i);
            let normal = if z < 0.36 || z > 3.64 {
                if x < 2.0 {
                    [-0.6, 0.8, 0.0]
                } else {
                    [0.96, 0.28, 0.0]
                }
            } else {
                [0.0, 1.0, 0.0]
            };
            RainPatch {
                normal,
                // Equal physical parameters isolate a material boundary in
                // the middle of the advancing front.
                class: usize::from(z > 2.0),
                bed: 0.0,
                drain: Drain::Edge,
            }
        })
        .collect();
    let weather = RainRegion {
        spacing: 0.5,
        size: [8; 2],
        ..region
    };
    RainTiles::new(
        RainTerrain {
            weather,
            region,
            ground,
            classes: vec![class; 2],
            shelters: grid,
            tree: None,
        },
        None,
        dt,
    )
    .expect("spatial terrain")
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded GPU probes use world metres"
)]
fn slanted_shelter_wetness(opened: &thrum_test_support::Opened) {
    use thrum_rain_model::{Precipitation, RainField, RainInterval, RainTiles, Wetness};
    let dt = 1.0 / 20.0;
    let initial = shelter_field(dt);
    let terrain = initial.terrain();
    let region = terrain.region;
    let weather = terrain.weather;
    let grid = &terrain.shelters;
    let class = terrain.classes[0];
    let mut field = WetGround::new_spatial(
        &initial,
        &[gpu_ground::GroundClass {
            relief: class.relief as f32,
            steepest: class.steepest as f32,
            share: 0.55,
            porosity: 0.7,
            film_roughness: 0.1,
            pattern: gpu_ground::ReliefPattern::default(),
        }; 2],
    )
    .expect("wetness projection");
    let mut prepared = PreparedWetness::new(&opened.device, &opened.queue, &field.provider())
        .expect("spatial wetness provider");
    let step = |vx, uniform| {
        let mut tiles = initial.clone();
        for tick in 0..20 {
            let cells = (0..weather.count().expect("weather region"))
                .map(|i| {
                    let [_, z] = weather.centre(i);
                    let flux = if uniform || z < 1.0 + tick as f64 * 0.13 {
                        0.028
                    } else {
                        0.001
                    };
                    Precipitation {
                        flux,
                        velocity: [vx, -8.0, 0.0],
                    }
                })
                .collect();
            let rain = RainField::from_cells(weather, tick, cells).expect("passing front");
            let interval = RainInterval {
                from_tick: tick,
                to_tick: tick + 1,
                source_revision: 23,
                control_epoch: 0,
                product_revisions: [13, 1],
                flux: rain.peak(),
                drying: 0.0,
                world_dt: dt,
            };
            tiles.apply(interval, rain).expect("wind-driven rain tick");
        }
        tiles
    };
    let tiles = step(6.0, false);
    let vertical = step(0.0, false);
    let uniform = step(6.0, true);
    assert!(tiles.receipt().walls > 0.0 && tiles.receipt().roofs > 0.0);
    assert!(field.publish_spatial(&tiles));
    prepared.upload(&opened.queue);
    let mut points = Vec::new();
    let mut expected = Vec::new();
    let mut appearance = Vec::new();
    let mut wrong = [0; 2];
    let mut state = 0xffc7_a181_u32;
    let mut unit = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state >> 8) / f64::from(1u32 << 24)
    };
    for i in 0..POINTS {
        let (point, normal, at, side) = if i % 8 == 0 {
            let side = (i / 8) % grid.sides();
            let [a, b, c] = grid.triangle(side / 2).expect("shelter face");
            let u = 0.05 + 0.85 * unit();
            let v = (0.05 + 0.9 * unit()) * (1.0 - u);
            let p = std::array::from_fn(|j| a[j] + u * (b[j] - a[j]) + v * (c[j] - a[j]));
            (p, grid.side(side).expect("shelter side").0, side, true)
        } else {
            let id = (i * 193 + i / 8) % tiles.stores().len();
            let [x, z] = region.centre(id);
            let n = tiles.terrain().ground[id].normal;
            let dx = 0.025 * (unit() - 0.5);
            (
                [x + dx, -dx * n[0] / n[1], z + 0.1 * (unit() - 0.5)],
                n,
                id,
                false,
            )
        };
        let sample = |model: &RainTiles| {
            if side {
                let store = model.side(at).expect("face store");
                Wetness {
                    pores: store.fill,
                    surface: store.surface,
                    cover: store.surface / class.relief,
                }
            } else {
                model.wetness(at).expect("ground store")
            }
        };
        let cpu = sample(&tiles);
        appearance.push(if side {
            cpu
        } else {
            finish_at(&tiles, at, point)
        });
        for (miss, other) in wrong.iter_mut().zip([&vertical, &uniform]) {
            let bad = sample(other);
            *miss += usize::from(
                (bad.pores - cpu.pores).abs() > FILL_TOLERANCE
                    || (bad.surface - cpu.surface).abs() > WATER_TOLERANCE,
            );
        }
        let gpu = |p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32, 0.0];
        points.push([gpu(point), gpu(normal)]);
        expected.push(cpu);
    }
    let output = probe(opened, &prepared, &points);
    let changed = expected
        .iter()
        .zip(&appearance)
        .filter(|(a, b)| (a.pores - b.pores).abs() > FILL_TOLERANCE)
        .count();
    assert!(changed > 100, "nearest-tile shading would also pass");
    compare(
        &points,
        &output,
        &expected,
        Some(&appearance),
        &format!(
            "Slanted shelter on Metal. Vertical and uniform misses {wrong:?}, nearest shading misses {changed}"
        ),
    );
    assert!(
        expected
            .iter()
            .any(|w| w.pores >= 0.1 && w.surface > 0.000_01)
    );
    assert!(expected.iter().any(|w| w.pores == 0.0 && w.surface == 0.0));
    assert!(wrong.iter().all(|n| *n > 512), "{wrong:?}");
}

#[test]
fn mapped_shores_use_the_water_maps_ownership_on_metal() {
    let Some(opened) = thrum_test_support::open(
        "mapped shore wetness",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    run_mapped_shores(&opened);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::print_stderr,
    reason = "Metal shore sample positions use GPU metres and the proof reports body coverage"
)]
fn run_mapped_shores(opened: &thrum_test_support::Opened) {
    use thrum_sea_model::{Cascade, Component, LongWaves, Spectrum};
    use thrum_water_model::{Bed, Body, BodyKind, Field, Map, Profile, Stage};

    // The last depression is low enough to appear wet if level alone is
    // used, but separated from the other water by high, continuous ridges.
    let section = [
        -1.0, -0.5, 0.5, 4.0, 4.0, 2.0, 2.0, 4.0, 6.0, 4.5, 4.5, 6.0, 2.0, 2.0, 7.0,
    ];
    let rim = section.map(|height| if height < -0.9 { height } else { 8.0 });
    let bed = Bed::new(
        [0.0; 2],
        1.0,
        [section.len(), 5],
        [rim, section, section, section, rim].concat(),
    )
    .expect("lake and pond ridges");
    let bodies = [
        ("sea", BodyKind::Sea, 0.0, 1.0),
        ("lake", BodyKind::Basin { seed: [5.0, 2.0] }, 2.5, 0.6),
        ("pond", BodyKind::Basin { seed: [9.0, 2.0] }, 5.0, 0.25),
    ]
    .map(|(name, kind, level, gain)| Body {
        name: name.into(),
        kind,
        level,
        fetch: 1.0,
        gains: [gain, 0.0, 0.0, 0.0],
        stage: Stage {
            min: -0.1,
            max: 0.1,
            value: 0.0,
        },
    });
    let mut map = Map::prepare(
        bed,
        bodies.into(),
        Profile {
            margin_height: 1.5,
            swash_ratio: 0.5,
        },
    )
    .expect("disconnected water bodies");
    let long = vec![Component {
        wave_vector: [0.04, 0.0],
        amplitude: 0.2,
        phase: 0.0,
    }];
    let spectrum = Spectrum {
        long: long.clone(),
        cascades: [32.0, 16.0, 8.0].map(|length| Cascade::new(length, &[]).expect("empty cascade")),
        tail_slope_variance: 0.0,
    };
    let waves = Field {
        layers: [long, vec![], vec![], vec![]]
            .map(|modes| LongWaves::new(modes, 0.0).expect("waves")),
    };
    let class = gpu_ground::GroundClass {
        share: 0.69,
        porosity: 0.96,
        film_roughness: 0.13,
        ..Default::default()
    };
    let mut wet = WetGround::new_mapped_shore(&map, &spectrum, class).expect("shore projection");
    let mut prepared = PreparedWetness::new(&opened.device, &opened.queue, &wet.provider())
        .expect("prepared shore");
    let points: Vec<_> = (1..1400)
        .map(|i| {
            let x = f64::from(i) / 100.0;
            let bed = map.bed().height([x, 2.1]).expect("inside bed");
            [[x as f32, bed as f32, 2.1, 0.0], [0.0, 1.0, 0.0, 0.0]]
        })
        .collect();
    for (stages, margins) in [([0.0; 3], [0.0; 3]), ([-0.1, 0.1, -0.1], [0.2, 0.09, 0.12])] {
        for (id, stage) in stages.into_iter().enumerate() {
            map.set_stage(id, stage).expect("bounded stage");
        }
        assert!(wet.publish_mapped_shore(&map, &margins, class));
        prepared.upload(&opened.queue);
        let result = probe(opened, &prepared, &points);
        let mut swash_samples = [0; 3];
        let mut band_samples = [0; 3];
        for (point, [ground, _, shaded]) in points.iter().zip(result) {
            let xz = [f64::from(point[0][0]), f64::from(point[0][2])];
            let cpu = thrum_rain_model::shore_fill(&map, &waves, xz, &margins);
            assert!(
                (f64::from(ground[0]) - cpu).abs() < FILL_TOLERANCE,
                "{xz:?}, stages={stages:?}: Metal {ground:?}, model {cpu}"
            );
            let dark = 0.98 * (1.0 - 0.69) * 0.4 / (1.0 - 0.69 * 0.4);
            assert!(
                (f64::from(shaded[0]) - (0.4 + (dark - 0.4) * cpu * 0.96)).abs() < FILL_TOLERANCE
            );
            if let Some(support) = map.wave_support(&waves, xz) {
                if support.depth < 0.0 && support.inside() {
                    swash_samples[support.body] += 1;
                }
                if cpu > 0.0 && cpu < 1.0 {
                    band_samples[support.body] += 1;
                }
            }
        }
        assert!(swash_samples.iter().all(|&n| n > 0), "{swash_samples:?}");
        if margins[0] > 0.0 {
            assert!(band_samples.iter().all(|&n| n > 0), "{band_samples:?}");
        }
        eprintln!(
            "Metal sea/lake/pond swash samples {swash_samples:?}, damp-band samples {band_samples:?}"
        );
    }
}
