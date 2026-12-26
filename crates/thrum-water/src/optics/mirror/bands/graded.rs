//! Mirrors count visible receivers, independently of flow registration.
use super::{Bands, COUNT, Level, LevelKey, choose, select};
use thrum_render::contribution::{ContributionFrame, EffectTime};
use thrum_water_model::{
    Bed, Body, BodyKind, Chart, ChartSamples, FlowSample, Gauge, Map, Profile, River, Stage,
};

const WIDTH: usize = 41;
const HEIGHT: usize = 101;

fn graded(slope: f64, registered: bool, bottom: f64) -> Map {
    let count = WIDTH * HEIGHT;
    let wet: Vec<_> = (0..count)
        .map(|i| (2..WIDTH - 2).contains(&(i % WIDTH)) && (2..HEIGHT - 2).contains(&(i / WIDTH)))
        .collect();
    let bed = Bed::new(
        [-40.0, -6.0],
        2.0,
        [WIDTH, HEIGHT],
        wet.iter().map(|&v| if v { bottom } else { 25.0 }).collect(),
    )
    .expect("bed");
    let sample = |level: f64| FlowSample {
        levels: (0..count)
            .map(|i| level + slope * (2.0 * (i / WIDTH) as f64 - 6.0))
            .collect(),
        currents: vec![[0.0, 1.0]; count],
        loss: vec![0.0; count],
        gains: vec![[0.0; 2]; count],
    };
    let first = sample(3.0);
    let chart = Chart {
        levels: first.levels.clone(),
        currents: first.currents.clone(),
        footprint: wet,
        ends: Vec::new(),
    };
    let stage = Stage {
        min: 0.0,
        max: 1.0,
        value: 0.0,
    };
    let mut map = Map::prepare(
        bed,
        vec![Body {
            name: "Bend".into(),
            kind: BodyKind::Chart(chart),
            level: 0.0,
            stage: if registered {
                Stage { max: 0.0, ..stage }
            } else {
                stage
            },
            fetch: 1.0,
            gains: [0.0; 4],
        }],
        Profile {
            margin_height: 0.0,
            swash_ratio: 0.0,
        },
    )
    .expect("chart");
    if registered {
        map.add_river(River {
            name: "Survey".into(),
            gauges: vec![0.0, 1.0],
            gauge: Gauge::Stage(stage),
            charts: vec![ChartSamples {
                body: 0,
                samples: vec![first, sample(4.0)],
                wetting: vec![vec![None; count]],
            }],
        })
        .expect("register");
    }
    map
}

fn frame(x: f32, y: f32) -> ContributionFrame {
    let camera = [x, y, 0.0];
    let view = thrum_render::synthetic::SyntheticView::perspective(
        camera,
        [x, 3.0, 20.0],
        [0.0, 1.0, 0.0],
        58_f32.to_radians(),
        16.0 / 9.0,
        0.1,
        192.0,
    )
    .expect("view");
    ContributionFrame {
        time: EffectTime {
            epoch: 1,
            timeline: 0,
            tick: 0,
            tick_duration: std::time::Duration::from_secs_f64(1.0 / 60.0),
            alpha: 1.0,
            display_phase: 1.0,
            capture: false,
        },
        exposure_side: 0,
        environment: None,
        view_proj: view.view_proj_columns(),
        unjittered_view_proj: view.view_proj_columns(),
        render_extent: [1280, 720],
        view_uniform_offset: 0,
        camera,
        generation: 1,
        sun_casters: None,
        lamps: thrum_render::contribution::LampsReached::default(),
        sun_layers: thrum_render::contribution::SunLayers::default(),
        history_reset: false,
    }
}

#[test]
fn graded_mirror_follows_the_wet_level_with_and_without_a_survey() {
    for registered in [false, true] {
        let mut map = graded(0.0025, registered, 0.0);
        let mut bands = Bands::default();
        let mut previous = [None; COUNT];
        let mut last = None;
        for stage in [0.0, 0.1, 0.62, 1.0] {
            if registered {
                map.set_gauge(0, stage).expect("gauge");
            } else {
                map.set_stage(0, stage).expect("stage");
            }
            let point = [0.0, 24.0];
            let level = map.sample(point).expect("wet").row.level;
            assert!((level - 3.06 - stage).abs() < 1e-10);
            for count in [0, 1, 2, 1] {
                let (picks, _) = select(
                    &frame(0., 6.),
                    &map,
                    &[],
                    None,
                    None,
                    (previous, count),
                    &mut bands,
                    None,
                );
                let mut offset = frame(0., 6.);
                for col in &mut offset.view_proj {
                    col[1] += col[3] * 0.9 / 720.;
                    col[0] -= col[3] * 0.7 / 1280.;
                }
                let (shifted, _) = select(
                    &offset,
                    &map,
                    &[],
                    None,
                    None,
                    (previous, count),
                    &mut bands,
                    None,
                );
                let heights = |slots: [Option<super::Pick>; COUNT]| {
                    slots.map(|slot| slot.map(|v| v.height.to_bits()))
                };
                assert_eq!(heights(picks), heights(shifted));
                previous = picks.map(|pick| pick.map(|p| p.key));
                assert_eq!(
                    map.sample(point).expect("still wet").row.level.to_bits(),
                    level.to_bits()
                );
                if count == 0 {
                    assert!(picks.iter().all(Option::is_none));
                    continue;
                }
                let height = picks[0].expect("visible graded receiver").height;
                assert!(
                    (height - level).abs() < 0.06,
                    "plane {height} at gauge {stage}"
                );
                if count == 2 {
                    if let Some(old) = last {
                        assert!(height > old);
                    }
                    last = Some(height);
                }
            }
        }
        let (picks, _) = select(
            &frame(400., 6.),
            &map,
            &[],
            None,
            None,
            (previous, 2),
            &mut bands,
            None,
        );
        assert!(picks.iter().all(Option::is_none));
        let (picks, _) = select(
            &frame(0., 2.),
            &map,
            &[],
            None,
            None,
            (previous, 2),
            &mut bands,
            None,
        );
        assert!(picks.iter().all(Option::is_none));
    }
}

#[test]
fn graded_mirror_dry_receivers_and_more_levels_than_slots() {
    let mut bands = Bands::default();
    let mut picks = |map: &Map, count| {
        select(
            &frame(0., 7.),
            map,
            &[],
            None,
            None,
            ([None; COUNT], count),
            &mut bands,
            None,
        )
    };
    let dry = graded(0.0025, false, 8.);
    assert!(picks(&dry, 2).0.iter().all(Option::is_none));
    let steep = graded(0.08, false, -1.);
    let (both, competing) = picks(&steep, 2);
    assert!(competing);
    let [a, b] = both.map(|p| p.expect("wet plane").height);
    assert!((a - b).abs() > 0.05);
    assert_eq!(picks(&steep, 1).0.iter().flatten().count(), 1);
}

#[test]
fn graded_mirror_keeps_a_competing_basin_until_the_quarter_boundary() {
    let basin = LevelKey {
        body: 0,
        band: 0,
        hollows: false,
    };
    let mut levels = vec![Level {
        key: basin,
        height: 0.,
        pixels: 8,
        receivers: 0,
        samples: vec![0.],
        has_film: false,
    }];
    let river = super::chart::band(&mut levels, 1, 3.015, 6.);
    assert_eq!(river, 1);
    let slot = |levels: &[Level]| {
        choose(levels, [Some(basin), None], 1)[0]
            .expect("winner")
            .key
            .body
    };
    levels[river].pixels = 10;
    assert_eq!(slot(&levels), 0);
    levels[river].pixels = 11;
    assert_eq!(slot(&levels), 1);
}
