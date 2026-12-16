//! A continuous channel climbing onto a shoal. Varying current across the
//! channel demands a separate carriage ladder for the same pressure sources.
use super::{Fixture, Limits, impact, interaction_fixture, pressure};
use thrum_water_model::{Bed, BodyKind, Chart, ChartSamples, FlowSample, Gauge, Map, River, Stage};

fn shoal() -> Map {
    let count = 65 * 65;
    let mut heights = Vec::new();
    let mut currents = Vec::new();
    let mut footprint = Vec::new();
    for z in -32_i32..=32 {
        for x in -32_i32..=32 {
            let wet = x.abs() <= 30 && (-29..=20).contains(&z);
            heights.push(if wet {
                -0.15 - 0.085 * f64::from(20 - z)
            } else {
                2.0
            });
            currents.push(if wet {
                [0.9 + 0.03 * f64::from(z), 0.0]
            } else {
                [0.0; 2]
            });
            footprint.push(wet);
        }
    }
    let bed = Bed::new([-32.0; 2], 1.0, [65, 65], heights).expect("graded channel");
    let mut map = interaction_fixture::map(
        bed,
        BodyKind::Chart(Chart {
            levels: vec![0.0; count],
            currents: currents.clone(),
            footprint,
            ends: vec![],
        }),
    );
    let sample = |level| FlowSample {
        levels: vec![level; count],
        currents: currents.clone(),
        loss: vec![0.0; count],
        gains: vec![[0.0; 2]; count],
    };
    map.add_river(River {
        name: "shoal".into(),
        gauges: vec![0.0, 0.2],
        gauge: Gauge::Stage(Stage {
            min: 0.0,
            max: 0.2,
            value: 0.0,
        }),
        charts: vec![ChartSamples {
            body: 0,
            samples: vec![sample(0.0), sample(0.2)],
            wetting: vec![vec![None; count]],
        }],
    })
    .expect("surveyed channel");
    map
}

pub(super) fn crossing() {
    let Some(mut fixture) = Fixture::new_base(
        shoal(),
        Limits {
            solves: 16,
            ..Limits::default()
        },
    ) else {
        return;
    };
    fixture.draw(0);
    // M3 Max, portable Metal, 16 heights every tenth tick with the
    // per-solve source loop. Keep the measurement window fixed so this
    // compares projection, independent of how the moving window follows.
    let mut before = include_str!("source_sum/metal.csv").lines();
    for tick in 1..=120_u32 {
        let t = f64::from(tick) / 60.0;
        let place = [-10.0 + 10.0 * t, 1.5 * t - 1.5];
        let tick = u64::from(tick);
        fixture
            .mailbox()
            .post_bodies(tick, None, vec![pressure(1, place, 0.15)]);
        if tick == 53 {
            fixture.mailbox().post_impulse(impact(tick, 77, 0.0, 710.0));
        }
        fixture.draw(tick);
        let report = fixture
            .report
            .lock()
            .expect("water report")
            .interaction
            .expect("interaction");
        assert_eq!(report.regions[0], 1);
        assert!(report.solves[0] >= 12, "{report:?}");
        assert_eq!(report.source_sums[0], 1);
        assert_eq!(report.source_reuses[0], report.solves[0] - 1);
        if tick % 10 != 0 {
            continue;
        }
        let field = fixture.read();
        let values: [f32; 16] = std::array::from_fn(|i| {
            field.height([-9.5 + 5.0 * (i % 4) as f32, -2.25 + 1.5 * (i / 4) as f32])
        });
        let heights = field.level(0);
        let rms = (heights.iter().map(|h| f64::from(h[0]).powi(2)).sum::<f64>()
            / heights.len() as f64)
            .sqrt();
        assert!(rms.is_finite() && rms > 1e-8);
        let expected = before.next().expect("gauge row").split(',');
        assert_eq!(expected.clone().count(), values.len());
        for (i, (value, raw)) in values.into_iter().zip(expected).enumerate() {
            let reference = raw.parse::<f32>().expect("gauge height");
            assert!(
                f64::from((value - reference).abs()) <= 0.0001 * rms,
                "tick {tick}, gauge {i}: {value} vs {reference} at RMS {rms}"
            );
        }
    }
    assert!(before.next().is_none());
}
