//! Submitted waterfall geometry, frame attachments and runtime spacing.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn sheet_draws_before_the_gather_and_writes_temporal_inputs() {
    use glam::{Mat4, Vec3};
    use support::{Fixture, fall};
    use thrum_app::sky::Camera;
    use thrum_render::{runtime::FrameWorld, synthetic::{DisplayOverlay, SyntheticView}};

    let Some(gpu) = thrum_test_support::gpu("fall sheet", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let extent = [160, 112];
    let camera = Camera::look_at([0.0, 2.5, 5.6], [0.0, 1.6, 0.9], 45.0);
    let projection = SyntheticView::perspective(camera.position, camera.target, [0.0, 1.0, 0.0],
        45_f32.to_radians(), 160.0 / 112.0, 0.1, 30_000.0).expect("sheet lens");
    let matrix = Mat4::from_cols_array_2d(&projection.view_proj_columns());
    let start = |enabled| {
        let fall::Scene { game, report, map, .. } = fall::scene(1.0, enabled, !enabled, camera);
        let game = game.with_display_overlay(DisplayOverlay::TemporalInputs);
        (Fixture::from_game(&gpu, extent, game, report), map)
    };

    let (mut fixture, map) = start(true);
    let knob = fixture.host.quality_knobs().into_iter()
        .find(|entry| entry.name.ends_with("river.fall_path_spacing")).expect("sheet spacing knob");
    assert_eq!(knob.range, 100..=1200);
    assert_eq!(knob.invalidation, thrum_render::contribution::QualityInvalidation::None);
    for tick in 0..5 {
        fixture.frame_without_timings((fall::STEP * tick).as_secs_f64());
    }
    fixture.frame_without_timings((fall::STEP * 5).as_secs_f64());
    let graph = fixture.host.scene_graph().expect("prepared Metal scene");
    let names = graph.pass_names().map(str::to_owned).collect::<Vec<_>>();
    let index = |name: &str| names.iter().position(|candidate| candidate.ends_with(name)).unwrap_or_else(|| panic!("{name} absent: {names:?}"));
    assert!(index("waterfall sheet") < index("water gather"));
    assert!(index("waterfall sheet") < index("waterfall translucency"));
    assert!(index("waterfall translucency") < index("water gather"));

    let pixels = fixture.witness();
    let moving = pixels.iter().filter(|[reactive, depth, _, y]| {
        *reactive > 0.15 && *depth > 0.0 && *y < -0.05 && *y > -24.0
    }).count();
    assert!(moving > 100, "fall needs moving reactive pixels ({moving})");
    let sample = |target: Vec3, values: &[[f32; 4]]| {
        let p = matrix.project_point3(target);
        let [x, y] = pixel(p, extent);
        values[y * extent[0] as usize + x]
    };
    let path = |time: f32| Vec3::new(0.0, 3.0 - 4.905 * time * time, time * 2.0);
    let low = sample(path(0.36), &pixels);
    let foot = sample(path(0.67), &pixels);
    eprintln!("Metal waterfall vertical motion at lip={low:?}, foot={foot:?}, pixels={moving}");
    assert!(foot[3] < low[3], "the foot moves faster across the submitted frame");
    for time in [0.28, 0.40, 0.50, 0.60, 0.68] {
        let world = path(time);
        let actual = sample(world, &pixels)[1];
        let expected = matrix.project_point3(world).z;
        assert!((actual - expected).abs() < 0.002, "world {world} depth {actual} vs {expected}");
    }

    let creations = fixture.host.pipeline_creation_count();
    let authority = map.lock().expect("fall map").sample(fall::POOL);
    fixture.host.set_quality_knob(&knob.name, 600).expect("set sheet spacing");
    fixture.frame_without_timings((fall::STEP * 6).as_secs_f64());
    assert_eq!(fixture.host.pipeline_creation_count(), creations);
    assert_eq!(map.lock().expect("fall map").sample(fall::POOL), authority);
    let lower = fixture.witness();
    map.lock().expect("fall map").set_stage(1, 0.33).expect("upper pool stage");
    for tick in 7..=9 {
        fixture.frame_without_timings((fall::STEP * tick).as_secs_f64());
    }
    let raised = fixture.witness();
    let covered = path(0.76);
    let lower_hit = sample(covered, &lower);
    let upper_hit = sample(covered, &raised);
    eprintln!("Metal sheet foot at the two pool stages {lower_hit:?} / {upper_hit:?}");
    assert!(upper_hit[1] > lower_hit[1] + 0.0004, "raised pool covers the foot");
    map.lock().expect("fall map").set_gauge(0, 0.5).expect("trickle sample");
    for tick in 10..=12 {
        fixture.frame_without_timings((fall::STEP * tick).as_secs_f64());
    }
    let trickle = fixture.witness();
    let thin = trickle.iter().zip(&raised)
        .filter(|(trickle, flood)| flood[0] > 0.28 && trickle[1] < flood[1] - 0.001)
        .count();
    eprintln!("Metal flood pixels that open into gaps at the lowest running sample {thin}");
    assert!(thin > 40, "the trickle leaves gaps in the flood's sheet");
    let row = |time| pixel(matrix.project_point3(path(time)), extent)[1] * extent[0] as usize;
    let moving_strands = &trickle[row(0.27)..row(0.64)];
    let moves = |sample: &[f32; 4]| sample[0] > 0.035 && (-12.0..-0.2).contains(&sample[3]);
    let withdrawn_depth = moving_strands.iter().filter(|sample| moves(sample) && sample[1] < 0.001).count();
    let written_depth = moving_strands.iter().filter(|sample| moves(sample) && sample[1] > 0.015).count();
    eprintln!("Metal moving trickle pixels between the lip and pool, with background depth={withdrawn_depth}, with sheet depth={written_depth}");
    assert!(withdrawn_depth > 10, "the visible translucent strands must write their own motion");
    assert!(written_depth > 10, "the same flow must write depth at its covered cores");
    fixture.host.world_mut().pause();
    let time = fixture.host.world().source().tick;
    fixture.frame_without_timings(2.0);
    let held = fixture.host.capture_pixels().expect("capture held sheet");
    fixture.frame_without_timings(4.0);
    assert_eq!(fixture.host.world().source().tick, time);
    assert_eq!(held, fixture.host.capture_pixels().expect("capture at held time"));
    drop(fixture);

    let (mut off, _) = start(false);
    off.frame_without_timings(0.0);
    let graph = off.host.scene_graph().expect("disabled graph");
    assert!(graph.pass_names().all(|name| !name.contains("waterfall")));
    assert!(off.host.quality_knobs().iter().all(|entry| entry.name != knob.name));
    assert!(off.report.lock().expect("resources").resources.iter().all(|(name, _)| !name.contains("waterfall")));
}
}

thrum_test_support::macos_gpu_test! {
fn the_metal_gather_reads_translucent_water_over_the_unchanged_opaque_depth() {
    use support::{Fixture, fall};
    use thrum_app::sky::Camera;

    let Some(gpu) = thrum_test_support::gpu("fall gather input", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let camera = Camera::look_at([0.0, 4.4, 5.6], [0.0, 1.7, 0.4], 45.0);
    let fall::Scene { game, report, map, gather, .. } = fall::scene(0.0, true, false, camera);
    let game = game.with_ground(Some([0.24, 0.19, 0.13])).with_temporal_sampling(false);
    let mut fixture = Fixture::from_game(&gpu, [160, 112], game, report);
    let gather = gather.expect("attached gather");
    let input = |fixture: &Fixture| {
        let buffer = gather.buffer().expect("prepared gather witness");
        support::foam_buffer::<[f32; 8]>(fixture, &buffer)
    };
    for tick in 0..5 {
        fixture.frame_without_timings((fall::STEP * tick).as_secs_f64());
    }
    let dry = input(&fixture);
    map.lock().expect("fall map").set_gauge(0, 0.5).expect("running trickle");
    for tick in 5..10 {
        fixture.frame_without_timings((fall::STEP * tick).as_secs_f64());
    }
    let wet = input(&fixture);
    let mut blended = 0;
    let mut depth_writing = 0;
    for (dry, wet) in dry.iter().zip(&wet) {
        let changed = dry[..3].iter().zip(&wet[..3]).any(|(a, b)| (a - b).abs() > 0.003);
        if dry[7] > 0.5 && wet[7] > 0.5 && changed {
            if dry[4] > 0.0 && (wet[4] - dry[4]).abs() < 0.000_000_2 {
                blended += 1;
            } else if wet[4] > dry[4] + 0.00001 && wet[3] < dry[3] - 0.015 {
                depth_writing += 1;
            }
        }
    }
    eprintln!("Metal gather input changed at {blended} translucent pixels over opaque depth and {depth_writing} depth-writing pixels");
    assert!(blended > 25, "visible colour from depth-preserving water must reach the gather");
    assert!(depth_writing > 25, "the same gather includes the depth-writing strand cores");
}
}

thrum_test_support::macos_gpu_test! {
fn a_uniform_sampled_chart_uses_the_single_current_resources() {
    use std::sync::{Arc, Mutex};
    use support::Fixture;
    use thrum_app::sky::{Camera, ContentStatus, Controls, Look, SkyGame};
    use thrum_water_model::{Bed, Body, BodyKind, Chart, ChartSamples, FlowSample, Gauge, Map, River, Stage};

    let Some(gpu) = thrum_test_support::gpu("uniform river opt-out", Some(wgpu::Backend::Metal)) else { return; };
    let prepare = |speed, sampled| {
        let footprint = (0..36).map(|i| (1..5).contains(&(i % 6)) && (1..5).contains(&(i / 6))).collect::<Vec<_>>();
        let levels = footprint.iter().map(|&wet| if wet { 0.0 } else { -0.05 }).collect::<Vec<_>>();
        let currents = footprint.iter().map(|&wet| if wet { [speed, 0.0] } else { [0.0; 2] }).collect::<Vec<_>>();
        let bed = footprint.iter().map(|&wet| if wet { -0.25 } else { 0.4 }).collect();
        let chart = Chart { currents: currents.clone(), levels: levels.clone(), footprint, ends: Vec::new() };
        let stage = Stage { min: 0.0, max: 0.0, value: 0.0 };
        let mut map = Map::prepare(
            Bed::new([-2.5; 2], 1.0, [6; 2], bed).expect("uniform bed"),
            vec![Body { name: "Uniform test chart".into(), kind: BodyKind::Chart(chart), level: 0.0, stage, fetch: 100.0, gains: [0.0; 4] }],
            thrum_water_model::Profile { margin_height: 0.05, swash_ratio: 0.7 },
        ).expect("uniform chart");
        if sampled {
            let sample = FlowSample { levels, currents, loss: vec![0.0; 36], gains: vec![[0.0; 2]; 36] };
            map.add_river(River {
                name: "Uniform test river".into(),
                gauge: Gauge::Stage(stage),
                gauges: vec![0.0, 1.0],
                charts: vec![ChartSamples { body: 0, samples: vec![sample.clone(), sample], wetting: vec![vec![None; 36]] }],
            }).expect("sampled chart");
        }
        let spectrum = thrum_sea_model::Spectrum {
            long: Vec::new(), tail_slope_variance: 0.0,
            cascades: [160.0, 37.0, 9.0].map(|m| thrum_sea_model::Cascade::new(m, &[]).expect("rest spectrum")),
        };
        let water = thrum_water::Water::mapped(
            Arc::new(Mutex::new(map)), spectrum,
            thrum_water::Profile {
                interaction: Some(thrum_water::interaction::Limits::default()),
                ..Default::default()
            },
        ).expect("water with interaction and no falls");
        let report = water.report();
        let game = SkyGame::new(Controls::new(), Camera::look_at([0.0, 4.0, -0.5], [0.0; 3], 48.0), |_, _| {}).with_look(Look::reference())
            .with_ground(None)
            .with_contribution(Box::new(water), || ContentStatus::Drawn(1));
        let mut fixture = Fixture::from_game(&gpu, [12, 8], game, report);
        fixture.frame_without_timings(0.0);
        let resources = fixture.report.lock().expect("resources").resources.iter()
            .filter(|(name, _)| name.starts_with("interaction")).cloned().collect::<Vec<_>>();
        assert!(fixture.host.scene_graph().expect("graph").pass_names().all(|name| !name.contains("waterfall")));
        resources
    };
    for speed in [0.0, 0.65] {
        let ordinary = prepare(speed, false);
        let sampled = prepare(speed, true);
        eprintln!("Metal uniform chart, {speed} m/s, interaction resources {sampled:?}");
        assert_ne!(ordinary, []);
        assert_eq!(sampled, ordinary);
    }
}
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture points lie inside the frame"
)]
fn pixel(point: glam::Vec3, [width, height]: [u32; 2]) -> [usize; 2] {
    [
        (point.x.midpoint(1.0) * width as f32).floor() as usize,
        ((1.0 - point.y) * 0.5 * height as f32).floor() as usize,
    ]
}

thrum_test_support::macos_gpu_test! {
fn metal_map_agrees_with_the_model_down_the_rock_below_a_brink() {
    use thrum_fixtures::brink_receiver::{CENTRE, LEVEL, RISE, flanks, points, rock};
    const EPS_METRES: f64 = 0.000_04;
    let Some(gpu) = thrum_test_support::open(
        "brink receiver map", Some(wgpu::Backend::Metal), thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    for width in [1, 4] {
        let mut locations: Vec<_> = points(width).collect();
        if width == 1 {
            locations.extend(flanks());
        }
        #[expect(clippy::cast_possible_truncation, reason = "quarter-cell positions are exact in shader metres")]
        let input: Vec<_> = locations.iter().map(|[x, z]| [*x as f32, *z as f32]).collect();
        for basin in [false, true] {
            let mut map = support::fall::receiver_bank(width, basin);
            let receiver = 1;
            for stage in [0.0, RISE] {
                map.set_stage(receiver, stage).expect("receiver stage");
                let answers = support::map_probe::sample(
                    &gpu, &map, &input, include_str!("support/brink_probe.wgsl"), std::convert::identity,
                );
                for (&place, answer) in locations.iter().zip(answers) {
                    let want = map.sample(place);
                    let bed = if place[1].to_bits() == CENTRE.to_bits() {
                        rock(width, place[0])
                    } else {
                        map.bed().height(place).expect("cliff flank")
                    };
                    let got = answer.map(f64::from);
                    assert!((got[2] - bed).abs() < EPS_METRES);
                    let owner = match want.map(|water| water.body) {
                        Some(0) => 0.0,
                        Some(1) => 1.0,
                        None => -1.0,
                        other => panic!("unexpected body {other:?}"),
                    };
                    assert_eq!(got[0], owner, "width {width}, basin={basin}, stage {stage}, at {place:?}");
                    if let Some(water) = want {
                        assert!((got[1] - water.row.level).abs() < EPS_METRES);
                        assert!((got[3] - water.depth).abs() < EPS_METRES);
                        if water.body == receiver {
                            assert!((got[3] - (LEVEL + stage - bed)).abs() < EPS_METRES);
                        }
                    }
                }
                eprintln!("Metal and f64 agree at {} stations, width {width}, basin={basin}, stage {stage}", input.len());
            }
        }
    }
}
}
