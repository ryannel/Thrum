//! Calm river caustics come from the flow bands: moving net over the riffle, none under the pool.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn calm_river_caustics_move_over_the_riffle_and_stay_flat_under_the_pool() {
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };
    use support::optics::{Rig, attach, camera, sun};
    use thrum_app::sky::StillWorld;
    use thrum_sea_model::{Cascade, Spectrum};
    use thrum_test_support::readback::{Mip, texture};
    use thrum_water::{CausticProjection, Profile, Water};
    use thrum_water_model::{
        Bed, Body, BodyKind, Chart, ChartSamples, FlowBands, FlowBandsProfile, FlowSample, Gauge,
        Map, River, Stage,
    };

    const RUNG_PIXELS: usize = 512 * 512;
    const RUNG: usize = 2;
    const WIDTH: usize = 48;
    const HEIGHT: usize = 48;
    const SPACING: f64 = 1.0;

    let Some(gpu) = thrum_test_support::gpu("river caustics", Some(wgpu::Backend::Metal)) else {
        return;
    };

    let build_water = |gains_value: [f64; 2], current_value: [f64; 2]| {
        let cells = WIDTH * HEIGHT;
        let mut bed = vec![1.5; cells];
        let mut footprint = vec![false; cells];
        let mut levels = vec![-2.0; cells];
        let mut currents = vec![[0.0; 2]; cells];
        let loss = vec![0.0; cells];
        let mut gains = vec![[0.0; 2]; cells];
        for y in 2..(HEIGHT - 2) {
            for x in 2..(WIDTH - 2) {
                let i = y * WIDTH + x;
                bed[i] = -1.0;
                footprint[i] = true;
                levels[i] = 0.0;
                currents[i] = current_value;
                gains[i] = gains_value;
            }
        }
        let body = Body {
            name: "Calm reach".into(),
            kind: BodyKind::Chart(Chart {
                levels: levels.clone(),
                currents: currents.clone(),
                footprint,
                ends: Vec::new(),
            }),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 100.0,
            gains: [0.0; 4],
        };
        let mut map = Map::prepare(
            Bed::new([-24.0, -24.0], SPACING, [WIDTH, HEIGHT], bed).expect("caustic river bed"),
            vec![body],
            thrum_water_model::Profile {
                margin_height: 0.1,
                swash_ratio: 0.7,
            },
        )
        .expect("caustic river map");
        map.add_river(River {
            name: "Calm reach".into(),
            gauges: vec![0.0],
            gauge: Gauge::Stage(Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            }),
            charts: vec![ChartSamples {
                body: 0,
                samples: vec![FlowSample {
                    levels,
                    currents,
                    loss,
                    gains,
                }],
                wetting: Vec::new(),
            }],
        })
        .expect("caustic river reach");
        map.set_flow_bands(Some(
            FlowBands::new(FlowBandsProfile::default()).expect("flow bands"),
        ));
        // Pure calm: zero wind cascades and zero swell.
        let spectrum = Spectrum {
            long: Vec::new(),
            cascades: [
                Cascade::new(160.0, &[]).expect("long cascade"),
                Cascade::new(37.0, &[]).expect("mid cascade"),
                Cascade::new(9.0, &[]).expect("short cascade"),
            ],
            tail_slope_variance: 0.0,
        };
        Water::mapped(
            Arc::new(Mutex::new(map)),
            spectrum,
            Profile {
                caustics: true,
                ..Profile::default()
            },
        )
        .expect("calm river water with caustics")
    };

    let read_rung = |rig: &Rig, ladder: &wgpu::Texture| -> Vec<f64> {
        let raw = texture(&rig.device, &rig.queue, ladder, Mip::level(0), ..);
        let chunks = raw.as_chunks::<8>().0;
        assert_eq!(chunks.len(), 13 * RUNG_PIXELS);
        for (rung, samples) in chunks.as_chunks::<RUNG_PIXELS>().0.iter().enumerate() {
            let sum = samples.iter().map(|value| {
                let v=f64::from(support::half_value(u16::from_le_bytes([value[0],value[1]])));
                assert!(v.is_finite() && v>=0.);
                v
            }).sum::<f64>();
            let mean = sum / (RUNG_PIXELS as f64);
            assert!((mean - 1.0).abs()<0.08, "unbalanced rung {rung} mean={mean}");
        }
        let start = RUNG * RUNG_PIXELS;
        raw.as_chunks::<8>()
            .0[start..start + RUNG_PIXELS]
            .iter()
            .map(|value| f64::from(support::half_value(u16::from_le_bytes([value[0], value[1]]))))
            .collect()
    };

    let scale = (RUNG_PIXELS as f64).recip();
    let view = camera([0.0, 2.0, 0.0], [0.0, 0.0, 2.0], 0.8, 1.0);

    for method in [CausticProjection::Sheets, CausticProjection::Cells] {
    // 1. Riffle (flow gains active): caustic net forms and moves over time.
    let mut riffle_rig = Rig::new(&gpu, &view, sun(1.0, 0.0), &[], None);
    *riffle_rig.host.world_mut() =
        StillWorld::with_tick_duration(Duration::from_millis(100)).expect("riffle clock");
    let mut riffle_water = build_water([0.9, 0.3], [0.0, 1.1]).with_caustic_projection(method);
    let report = riffle_water.report();
    let riffle_tap = riffle_water.tap_caustics();
    attach(&mut riffle_rig, riffle_water);
    assert_eq!(report.lock().expect("water report").caustic_projection, Some(method));
    let riffle_ladder = riffle_tap.texture().expect("riffle caustic ladder");
    riffle_rig.frame_at(Duration::from_millis(200));
    let first = read_rung(&riffle_rig, &riffle_ladder);
    riffle_rig.frame_at(Duration::from_millis(600));
    let second = read_rung(&riffle_rig, &riffle_ladder);

    let riffle_contrast: f64 = first.iter().map(|v| (v - 1.0).abs()).sum::<f64>() * scale;
    let riffle_motion: f64 = first
        .iter()
        .zip(&second)
        .map(|(a, b)| (a - b).abs())
        .sum::<f64>()
        * scale;
    assert!(
        riffle_contrast > 0.005,
        "riffle must form a caustic net from flow bands in calm: contrast={riffle_contrast:.6}"
    );
    assert!(
        riffle_motion > 0.005,
        "riffle caustic net must move over time: motion={riffle_motion:.6}"
    );

    // 2. Pool (zero flow gains in calm): caustic field stays flat unity.
    let mut pool_rig = Rig::new(&gpu, &view, sun(1.0, 0.0), &[], None);
    let mut pool_water = build_water([0.0, 0.0], [0.0, 0.05]).with_caustic_projection(method);
    let pool_tap = pool_water.tap_caustics();
    attach(&mut pool_rig, pool_water);
    let pool_ladder = pool_tap.texture().expect("pool caustic ladder");
    pool_rig.frame_at(Duration::from_millis(200));
    let pool = read_rung(&pool_rig, &pool_ladder);
    let pool_contrast: f64 = pool.iter().map(|v| (v - 1.0).abs()).sum::<f64>() * scale;
    assert!(
        pool_contrast < 1e-3,
        "pool in calm must have no caustic net: contrast={pool_contrast:.6}"
    );
    }
}
}
