//! Exercise the physical upper bounds at the real near plane. The reference
//! field includes both transported bands, each remaining drop and the row's
//! depth response. No ray cast or previous visibility enters admission.
use super::*;
use crate::{flow::Flow, rain::RingCeiling};
use std::sync::{Arc, OnceLock};
use thrum_render::contribution::EffectTime;
use thrum_sea_model::{Cascade, Component};
use thrum_water_model::{
    Bed, Body, Chart, ChartSamples, Field, FlowBands, FlowBandsProfile, FlowSample, Gauge, OpenSky,
    Profile, RainBands, RainBandsProfile, RateHistory, RingTable, River, Stage,
};

const WIDTH: usize = 65;
const SIZE: usize = WIDTH * WIDTH;
const DT: f64 = 1.0 / 60.0;
const STAGE: Stage = Stage {
    min: 0.,
    max: 0.,
    value: 0.,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Sea,
    Lake,
    River,
}

fn map(site: Site) -> Map {
    let bed = Bed::new(
        [-32.; 2],
        1.,
        [WIDTH; 2],
        (0..SIZE)
            .map(|i| {
                let bank = !(3..WIDTH - 3).contains(&(i % WIDTH))
                    || !(3..WIDTH - 3).contains(&(i / WIDTH));
                if site != Site::Sea && bank { 4.0 } else { -3.0 }
            })
            .collect(),
    )
    .expect("bed");
    let levels: Vec<_> = (0..SIZE)
        .map(|i| 0.6 - 0.007 * f64::from(u32::try_from(i / WIDTH).expect("row")))
        .collect();
    let currents = vec![[0., 1.4]; SIZE];
    let kind = match site {
        Site::Sea => BodyKind::Sea,
        Site::Lake => BodyKind::Basin { seed: [0.; 2] },
        Site::River => BodyKind::Chart(Chart {
            levels: levels.clone(),
            currents: currents.clone(),
            footprint: (0..SIZE)
                .map(|i| {
                    (3..WIDTH - 3).contains(&(i % WIDTH)) && (3..WIDTH - 3).contains(&(i / WIDTH))
                })
                .collect(),
            ends: vec![],
        }),
    };
    let mut m = Map::prepare(
        bed,
        vec![Body {
            name: "lens".into(),
            kind,
            stage: STAGE,
            level: 0.,
            fetch: 30_000.,
            gains: [1.; 4],
        }],
        Profile {
            margin_height: 0.8,
            swash_ratio: 0.7,
        },
    )
    .expect("water body");
    if site == Site::River {
        m.add_river(River {
            name: "reach".into(),
            gauges: vec![0.],
            gauge: Gauge::Stage(STAGE),
            charts: vec![ChartSamples {
                body: 0,
                samples: vec![FlowSample {
                    levels,
                    currents,
                    loss: vec![0.; SIZE],
                    gains: vec![[0.84, 0.96]; SIZE],
                }],
                wetting: vec![],
            }],
        })
        .expect("river");
        m.set_flow_bands(Some(
            FlowBands::new(FlowBandsProfile::default()).expect("flow bands"),
        ));
    }
    m
}

fn shower(tick: i64) -> RainBands {
    static TABLE: OnceLock<Arc<RingTable>> = OnceLock::new();
    let p = RainBandsProfile {
        count: 256.,
        ..RainBandsProfile::default()
    };
    let table = TABLE.get_or_init(|| {
        Arc::new(
            thrum_rain_model::RingProfile {
                count: p.count,
                ..Default::default()
            }
            .table(),
        )
    });
    let history = RateHistory {
        tick: DT,
        last: tick,
        rates: (tick - 61..=tick)
            .map(|i| if i < 240 { 50.0 / 3600. } else { 0. })
            .collect(),
    };
    RainBands::new(p, Arc::clone(table), history, Arc::new(OpenSky)).expect("rain")
}

fn wind() -> (Field, Underwater) {
    let spectrum = Spectrum {
        long: vec![Component {
            wave_vector: [0.13, 0.04],
            amplitude: 0.295,
            phase: 0.6,
        }],
        cascades: [(128., 0.07), (64., 0.036), (32., 0.012)].map(|(side, a)| {
            Cascade::new(
                side,
                &[(7, 3, 0.5 * a * a, 0.5), (-1, 15, a * a / 32.0, 1.3)],
            )
            .expect("short waves")
        }),
        tail_slope_variance: 0.,
    };
    assert!((0.6..=1.).contains(&spectrum.significant_height()));
    let long = LongWaves::new(spectrum.long.clone(), 0.55).expect("wind");
    let lens = Underwater::new(
        long.clone(),
        &spectrum,
        crate::records::layer_heights(&spectrum),
    );
    let field = Field {
        layers: std::array::from_fn(|i| {
            if i == 0 {
                long.clone()
            } else {
                LongWaves::new(spectrum.cascades[i - 1].components().to_vec(), 0.55)
                    .expect("short waves")
            }
        }),
    };
    (field, lens)
}

fn frame([x, z]: [f32; 2], height: f32) -> ContributionFrame {
    let eye = Vec3::new(x, height, z);
    let view = thrum_render::synthetic::SyntheticView::perspective(
        eye.to_array(),
        [x, height, z + 24.0],
        [0.0, 1.0, 0.0],
        70_f32.to_radians(),
        1.77,
        0.1,
        30_000.0,
    )
    .expect("fixture view");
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
        render_extent: [853, 479],
        view_uniform_offset: 0,
        camera: eye.to_array(),
        generation: 1,
        sun_casters: None,
        lamps: thrum_render::contribution::LampsReached::default(),
        sun_layers: thrum_render::contribution::SunLayers::default(),
        history_reset: false,
    }
}

fn mesh() -> RestMesh {
    let mut mesh = RestMesh::default();
    mesh.grid(
        [-128; 2],
        [128; 2],
        0.25,
        crate::prepare::RingHole::default(),
        true,
        Vertices::Indexed {
            first: 0,
            surf_diagonal: false,
            lens_reach: 0.0,
        },
    );
    mesh
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a point within the periodic patch scaled to eight schedule cells"
)]
fn rain_bound(m: &Map, t: f64) -> f64 {
    let Some(r) = m.rain() else { return 0. };
    // An independent upper bound for the largest GPU tile list. One tile
    // widened on both sides by the ring radius fits within a schedule cell's
    // width, so it intersects at most two cells on each axis, including wrap.
    let peaks = std::array::from_fn(|b| {
        let side = r.profile().patches[b];
        assert!(2. * (r.table().reach() + 1.0e-6) + side / 64. < side / 8.);
        let mut bins = [[0_usize; 8]; 8];
        for d in r.drops(b, t).into_iter().filter(|d| d.weight > 0.) {
            let [x, z] = d.place.map(|v| (8. * v / side) as usize % 8);
            for row in [z, (z + 1) % 8] {
                for col in [x, (x + 1) % 8] {
                    bins[row][col] += 1;
                }
            }
        }
        bins.into_iter().flatten().max().expect("patch")
    });
    RingCeiling::new(r).height(r.active(t), peaks)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "drawn camera positions are f32"
)]
fn traverse(site: Site, raining: bool) {
    let (field, mut lens) = wind();
    let mut m = map(site);
    let mesh = mesh();
    let flow = Flow::new(&m);
    let mut seen = false;
    for tick in [7, 49, 116, 197, 239, 240, 258, 277, 293, 299, 301] {
        let t = f64::from(tick) * DT;
        if raining {
            m.set_rain(Some(shower(i64::from(tick))));
        }
        let rain = rain_bound(&m, t);
        assert!(rain < 9.0, "rain ceiling {rain}");
        if raining {
            assert_eq!(rain > 0., tick < 300);
        }
        let a = Admission {
            mesh: &mesh,
            horizontal: lens.ambient_reach(t),
            transformed_ceiling: None,
            live_ceiling: None,
            wake: None,
            rain,
            flow: flow.height_bound(0.),
            wind_current: true,
            domain: ShortWaveDomain::Mapped,
            level: 0.,
        };
        for xz in [[-8.3_f32, -11.2], [1.6, 2.7], [10.45, 9.3]] {
            let still = m.sample(xz.map(f64::from)).expect("wet").row.level;
            let high = frame(xz, still as f32 + 10.075);
            assert!(
                !lens.admitted(&high, &m, t, &a),
                "{site:?} {t} {xz:?} ceiling {rain}"
            );
            let plane = Plane::new(&high);
            let mut shown = f64::NEG_INFINITY;
            for x in [-1., -0.5, 0., 0.5, 1.] {
                let p = plane.point(x, -1.).xz().to_array().map(f64::from);
                let h = m
                    .surface(&field, p, t)
                    .expect("reference surface")
                    .sample
                    .height;
                shown = shown.max(h);
                if let Some(r) = m.rain() {
                    let ring = r.sample(p, t).height.abs();
                    seen |= ring > 1.0e-9;
                    assert!(ring <= rain, "ring {ring}, ceiling {rain}");
                }
            }
            let mut crossed = false;
            for i in 0..=340 {
                let view = frame(xz, (still + 2.070 - f64::from(i) * 0.01) as f32);
                let p = Plane::new(&view);
                let accepts = lens.admitted(&view, &m, t, &a);
                if p.lowest <= shown {
                    assert!(
                        accepts,
                        "{site:?} at {xz:?} {t}: near {} <= {shown}",
                        p.lowest
                    );
                    crossed = true;
                }
                if !raining && site != Site::River {
                    let rest = p
                        .rest_box(&mesh, view.camera, a.horizontal)
                        .expect("rest lattice");
                    let prior = !lens.proves_dry(&p, &m, view.camera, rest, t, &a);
                    assert_eq!(accepts, prior);
                    assert!(lens.admitted_where(&view, &m, t, &a, |r| r == rest));
                }
            }
            assert!(crossed);
        }
    }
    assert_eq!(seen, raining);
}

#[test]
fn rain_over_the_sea() {
    traverse(Site::Sea, true);
}
#[test]
fn rain_over_the_lake() {
    traverse(Site::Lake, true);
}
#[test]
fn river_with_flow_bands() {
    traverse(Site::River, false);
}
#[test]
fn river_with_flow_bands_and_retiring_rings() {
    traverse(Site::River, true);
}
#[test]
fn clear_sea_lake_and_overlapping_live_wake_keep_the_same_decisions() {
    traverse(Site::Sea, false);
    traverse(Site::Lake, false);
}

#[test]
fn a_remote_high_lake_does_not_submerge_a_sea_lens() {
    // A lake on a plateau behind a bank. The sea covers the western
    // half and the two surfaces differ in elevation by 12 metres.
    let bed = Bed::new(
        [-32.; 2],
        1.,
        [WIDTH; 2],
        (0..SIZE)
            .map(|i| {
                let x = i % WIDTH;
                let z = i / WIDTH;
                if x < 28 {
                    -3.
                } else if (42..55).contains(&x) && (24..40).contains(&z) {
                    10.
                } else {
                    14.
                }
            })
            .collect(),
    )
    .unwrap();
    let body = |name: &str, level, kind| Body {
        name: name.into(),
        kind,
        stage: STAGE,
        level,
        fetch: 30_000.,
        gains: [1.; 4],
    };
    let m = Map::prepare(
        bed,
        vec![
            body("sea", 0., BodyKind::Sea),
            body("lake", 12., BodyKind::Basin { seed: [16., 0.] }),
        ],
        Profile {
            margin_height: 0.8,
            swash_ratio: 0.7,
        },
    )
    .unwrap();
    let (_, lens) = wind();
    assert!(lens.still_bodies_below(&m, [-17., 0.], [1.; 2], 1.9));
    assert!(!lens.still_bodies_below(&m, [16., 0.], [1.; 2], 1.9));
    let bounds = m.surface_bounds(1).unwrap();
    assert!(!short::disjoint(bounds, [bounds[0][0] - 0.5, 0.], [0.5; 2]));
    assert!(!short::disjoint(
        [[2.31, -2.], [3.92, 1.]],
        [2.0, 0.],
        [0.; 2]
    ));
}
