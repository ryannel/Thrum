use super::*;
use thrum_water_model::{
    Bed, Body, Chart, ChartSamples, FlowBands, FlowBandsProfile, FlowSample, Gauge, Profile, River,
    Stage,
};

const WIDTH: usize = 33;
const STAGE: Stage = Stage {
    min: 0.,
    max: 0.,
    value: 0.,
};
const A: [f64; 2] = [8., 6.];
const B: [f64; 2] = [24., 6.];

pub(crate) fn survey() -> (Map, River) {
    let count = WIDTH * 13;
    let wet = |i: usize| {
        (3..10).contains(&(i / WIDTH)) && (i % WIDTH).abs_diff(8).min((i % WIDTH).abs_diff(24)) <= 3
    };
    let bed = Bed::new(
        [0.; 2],
        1.,
        [WIDTH, 13],
        (0..count).map(|i| if wet(i) { -0.8 } else { 3. }).collect(),
    )
    .unwrap();
    let levels: Vec<_> = (0..count)
        .map(|i| 0.6 - 0.04 * (i / WIDTH) as f64)
        .collect();
    let currents: Vec<_> = (0..count)
        .map(|i| if wet(i) { [0.01, 1.3] } else { [0.; 2] })
        .collect();
    let bodies = [8, 24]
        .into_iter()
        .map(|centre| Body {
            name: format!("reach-{centre}"),
            kind: BodyKind::Chart(Chart {
                footprint: (0..count)
                    .map(|i| (i % WIDTH).abs_diff(centre) <= 4 && (2..11).contains(&(i / WIDTH)))
                    .collect(),
                levels: levels.clone(),
                currents: currents.clone(),
                ends: vec![],
            }),
            level: 0.,
            stage: STAGE,
            fetch: 20.0,
            gains: [1.; 4],
        })
        .collect();
    let map = Map::prepare(
        bed,
        bodies,
        Profile {
            margin_height: 0.5,
            swash_ratio: 0.8,
        },
    )
    .unwrap();
    let sample = FlowSample {
        levels,
        currents,
        gains: (0..count)
            .map(|i| if wet(i) { [0.7, 0.44] } else { [0.; 2] })
            .collect(),
        loss: vec![0.; count],
    };
    let river = River {
        name: "survey".into(),
        gauge: Gauge::Stage(STAGE),
        gauges: vec![0.],
        charts: vec![ChartSamples {
            body: 0,
            samples: vec![sample],
            wetting: vec![],
        }],
    };
    (map, river)
}

fn bands() -> FlowBands {
    FlowBands::new(FlowBandsProfile::default()).unwrap()
}

fn check(r: &WaterReport, m: &Map, i: usize, p: [f64; 2]) -> SurveyedFlow {
    r.surveyed_flow(m, i, p, [0.0; 4]).unwrap()
}

#[test]
fn registration_is_per_reach_and_preserves_wet_and_dry_support() {
    let (mut m, river) = survey();
    let report = WaterReport {
        water_seconds: Some(1.0),
        prior_water_seconds: Some(1.0),
        flow_bands_ran: Some(true),
        ..Default::default()
    };
    let at = |map: &Map| [A, B, [10.0, 6.0], [6., 2.], [24., 9.5]].map(|p| map.sample(p));
    let before = at(&m);
    assert_eq!(check(&report, &m, 0, A).support, BandSupport::CurrentOnly);
    m.set_flow_bands(Some(bands()));
    assert_eq!(check(&report, &m, 0, A).support, BandSupport::CurrentOnly);
    let mut invalid = river.clone();
    invalid.charts[0].samples[0].currents[6 * WIDTH + 8][1] += 0.09;
    assert!(m.add_river(invalid).is_err());
    assert_eq!(m.river_of(0), None);
    assert_eq!(before, at(&m));
    m.add_river(river).unwrap();
    assert_eq!(before, at(&m));
    let a = check(&report, &m, 0, A);
    let b = check(&report, &m, 1, B);
    assert_eq!(a.support, BandSupport::Available);
    assert_eq!(a.registration, Some((0, 0)));
    assert_eq!(a.input_gains, [0.7, 0.44]);
    assert!(a.gains.iter().all(|v| *v > 0.0));
    assert_eq!(a.elapsed, Some(0.));
    assert_eq!(a.evaluated, Some(true));
    assert_eq!(b.registration, None);
    assert_eq!(b.support, BandSupport::CurrentOnly);
    assert!(
        b.support
            .correction()
            .is_some_and(|c| c.contains("Map::add_river"))
    );
    assert_eq!(a.support.correction(), None);
    assert_eq!(b.evaluated, Some(true));
    for (body, dry) in [(0, [8., 2.]), (1, [24., 2.])] {
        let dry = check(&report, &m, body, dry);
        assert_eq!(dry.support, BandSupport::Dry);
        assert_eq!(dry.support.correction(), None);
    }
}

#[test]
fn switches_zero_gains_and_reuse_are_distinct() {
    let (mut map, mut river) = survey();
    river.charts[0].samples[0].gains[6 * WIDTH + 9] = [0.; 2];
    map.add_river(river).unwrap();
    let mut report = WaterReport::default();
    let probe = |m: &Map, r: &WaterReport| check(r, m, 0, A);
    assert_eq!(probe(&map, &report).support, BandSupport::NoBands);
    map.set_flow_bands(Some(bands()));
    map.set_flow_bands_enabled(false);
    let off = probe(&map, &report);
    assert_eq!(off.support, BandSupport::BandsOff);
    assert_eq!(off.input_gains, [0.7, 0.44]);
    assert_eq!(off.gains, [0.; 2]);
    map.set_flow_bands_enabled(true);
    map.set_rivers_enabled(false);
    assert_eq!(probe(&map, &report).support, BandSupport::RiversOff);
    map.set_rivers_enabled(true);
    assert_eq!(
        check(&report, &map, 0, [9., 6.]).support,
        BandSupport::ZeroGains
    );
    report.flow_bands_ran = Some(false);
    report.prior_water_seconds = Some(1.);
    report.water_seconds = Some(1.25);
    let reused = probe(&map, &report);
    assert_eq!(reused.support, BandSupport::Available);
    assert_eq!(reused.elapsed, Some(0.25));
    assert_eq!(reused.evaluated, Some(false));
    // Hold the clock, then resume it. Neither submission changes the support.
    report.flow_bands_ran = Some(true);
    report.prior_water_seconds = report.water_seconds;
    let held = probe(&map, &report);
    assert_eq!(held.support, BandSupport::Available);
    assert_eq!((held.seconds, held.elapsed), (Some(1.25), Some(0.)));
    report.water_seconds = Some(1.5);
    let next = probe(&map, &report);
    assert_eq!(next.support, BandSupport::Available);
    assert_eq!(next.elapsed, Some(0.25));
    assert_eq!(next.evaluated, Some(true));
    assert!(report.surveyed_flow(&map, 9, B, [0.; 4]).is_none());
}
