//! Independent, freshly prepared water maps as the reference for a display sample.
use crate::support::{
    fixtures::{body, grid, profile},
    joined::declarations,
};
use thrum_water_model::{BodyKind, Chart, ChartSamples, End, FlowSample, Gauge, Map, River, Stage};

fn island([sea, a, b]: [f64; 3]) -> Map {
    let bed = grid([289, 181], |x, z| {
        let coast = 0.16 * (71.0 - (x - 144.0).hypot(z - 90.0));
        let pool = |centre: f64| ((x - centre).hypot(z - 90.0) - 11.0) * 0.45 + 5.0;
        coast.min(pool(117.0)).min(pool(171.0))
    });
    let mut bodies = vec![
        body("coast", BodyKind::Sea, 0.0),
        body(
            "west",
            BodyKind::Basin {
                seed: [117.0, 90.0],
            },
            4.0,
        ),
        body(
            "east",
            BodyKind::Basin {
                seed: [171.0, 90.0],
            },
            4.0,
        ),
    ];
    for (declaration, value) in bodies.iter_mut().zip([sea, a, b]) {
        declaration.stage = Stage {
            min: -0.5,
            max: 0.5,
            value,
        };
    }
    Map::prepare(bed, bodies, profile()).expect("two closed basins")
}

fn channels(source: f64, tide: f64, gauge: f64) -> Map {
    let (old, mut bodies) = declarations(source, tide, 1.0);
    let bed = grid([61, 21], |x, z| {
        if (8.0..=12.0).contains(&x) && (1.0..=4.0).contains(&z) {
            3.8
        } else {
            old.height([x, z]).expect("old bed")
        }
    });
    let count = 61 * 21;
    let sample = |height| FlowSample {
        levels: vec![height; count],
        currents: vec![[0.0, 0.6]; count],
        loss: vec![0.0; count],
        gains: vec![[0.0; 2]; count],
    };
    let samples = vec![sample(5.2), sample(5.6)];
    let chart = Chart {
        levels: samples[0].levels.clone(),
        currents: samples[0].currents.clone(),
        footprint: (0..count)
            .map(|i| (8..=12).contains(&(i % 61)) && (1..=4).contains(&(i / 61)))
            .collect(),
        ends: vec![End {
            body: 0,
            segment: [[8.0, 4.0], [12.0, 4.0]],
            length: 2.0,
            mouth: true,
        }],
    };
    bodies.push(body("independent", BodyKind::Chart(chart), 0.0));
    let mut map = Map::prepare(bed, bodies, profile()).expect("joined spring");
    map.add_river(River {
        name: "spring".into(),
        gauges: vec![0.0, 1.0],
        gauge: Gauge::Stage(Stage {
            min: 0.0,
            max: 1.0,
            value: gauge,
        }),
        charts: vec![ChartSamples {
            body: 3,
            samples,
            wetting: vec![vec![None; count]],
        }],
    })
    .expect("sampled spring");
    map
}

fn compare(a: &Map, b: &Map, count: usize) {
    let (origin, step, [w, h]) = a.bed().lattice();
    for body in 0..count {
        assert_eq!(a.support_origins(body), b.support_origins(body));
    }
    for i in 0..h {
        for j in 0..w {
            let p = [
                origin[0] + (j as f64 + 0.31) * step,
                origin[1] + (i as f64 + 0.23) * step,
            ];
            let bits = |m: &Map| {
                m.sample(p).map(|s| {
                    (
                        s.body,
                        s.bed.map(f64::to_bits),
                        s.depth.to_bits(),
                        s.row.level.to_bits(),
                        s.row.current.map(f64::to_bits),
                        s.row.gains.map(f64::to_bits),
                    )
                })
            };
            assert_eq!(bits(a), bits(b), "{p:?}");
        }
    }
}

#[test]
fn stage_sample_island_shares_unchanged_support_and_matches_a_fresh_flood() {
    let base = island([0.0; 3]);
    for stages in [
        [0.0; 3],
        [0.25, 0.0, 0.0],
        [-0.5, 0.5, 0.0],
        [0.4, -0.5, 0.25],
        [0.0, 0.075, -0.5],
    ] {
        let sample = base.sample_stages(&stages).expect("bounded");
        let target = island(stages);
        compare(&sample, &target, 3);
        for (i, value) in stages.into_iter().enumerate() {
            if value == 0.0 {
                assert!(std::ptr::eq(
                    sample.support_origins(i),
                    base.support_origins(i)
                ));
                assert!(std::ptr::eq(sample.body(i).unwrap(), base.body(i).unwrap()));
            }
        }
    }
}

#[test]
fn stage_sample_only_propagates_through_reachable_joins_and_gauges() {
    let base = channels(0.0, 0.0, 0.0);
    for [lake, sea, gauge] in [
        [0.0, 0.0, 0.0],
        [0.0, 0.7, 0.0],
        [-1.0, 1.0, 0.33],
        [1.0, -0.5, 1.0],
        [0.0, 0.0, 0.67],
    ] {
        let sample = base
            .sample_stages_and_gauges(&[lake, sea, 0.0, 0.0], &[Some(gauge)])
            .expect("sample");
        let target = channels(lake, sea, gauge);
        compare(&sample, &target, 4);
        let mut tick = base.clone();
        tick.set_stage(0, lake).unwrap();
        tick.set_stage(1, sea).unwrap();
        tick.set_gauge(0, gauge).unwrap();
        compare(&sample, &tick, 4);
        for view in [&sample, &tick] {
            assert_eq!(view.gauge(0).to_bits(), gauge.to_bits());
            assert!(std::ptr::eq(view.river(0).unwrap(), base.river(0).unwrap()));
        }
        if lake == 0.0 && gauge == 0.0 {
            assert!(std::ptr::eq(
                sample.support_origins(3),
                base.support_origins(3)
            ));
            assert!(std::ptr::eq(sample.body(3).unwrap(), base.body(3).unwrap()));
        }
        if lake == 0.0 && sea == 0.0 {
            assert!(std::ptr::eq(
                sample.support_origins(2),
                base.support_origins(2)
            ));
        }
    }
    assert_eq!(base.gauge(0).to_bits(), 0.0_f64.to_bits());
}
