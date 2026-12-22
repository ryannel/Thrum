//! A sloping shore. Check the transported liquid, material query velocity
//! and submitted mesh against the f64 model, including above datum.
use crate::frame_fixture::{Clock, QUERY_EXTENT, query_host};
use std::{
    f64::consts::TAU,
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_render::runtime::SurfaceOutput;
use thrum_sea_model::{Cascade, Component, LongWaves, Spectrum};
use thrum_water::{
    Profile, Water,
    query::{BodyQuery, QueryLimits, QueryPoint},
};
use thrum_water_model::{
    Bed, Body, BodyKind, BreakerSection, Field, Map, RunupProfile, Sheet, Stage, SurfProfile,
};

fn beach(start: f64, shoal: bool) -> (Map, Spectrum, Field) {
    let bed = Bed::new(
        [-24., -24.],
        1.,
        [129, 49],
        (-24..=24)
            .flat_map(|z| {
                (-24..=104).map(move |x| {
                    let bar = if shoal && (54..=76).contains(&x) {
                        f64::from(z) * 0.067
                    } else {
                        0.
                    };
                    bar - f64::from(x) / 12.
                })
            })
            .collect(),
    )
    .expect("survey of the beach");
    let theta = 3.34_f64;
    let k = TAU * TAU / (9.81 * 6.4 * 6.4);
    let wave = Component {
        wave_vector: [k * theta.cos(), k * theta.sin()],
        amplitude: 2.1 / 8.0_f64.sqrt(),
        phase: -82. * k * theta.cos() - TAU * start / 6.4,
    };
    let section = BreakerSection::from_beach(
        &bed,
        0.,
        [80., 0.],
        [3., 0.],
        wave,
        RunupProfile {
            inland: 20.,
            half_width: 18.,
            drag: 0.005,
        },
    )
    .expect("periodic breaker with a dry dune");
    let mut map = Map::prepare(
        bed,
        vec![Body {
            name: "beach".into(),
            kind: BodyKind::Sea,
            level: 0.,
            stage: Stage {
                min: 0.,
                max: 0.,
                value: 0.,
            },
            fetch: 28000.,
            gains: [1.; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 3.5,
            swash_ratio: 0.45,
        },
    )
    .expect("sloping water map");
    map.enable_surf(SurfProfile {
        section,
        ..Default::default()
    })
    .expect("shore transform");
    let mut long = vec![wave];
    if shoal {
        // Exercise both the surveyed phase lag and a moving arrival in
        // the submitted mesh, its motion and the later query.
        long.push(Component {
            wave_vector: [-0.18, 0.12],
            amplitude: 0.1,
            phase: 1.7,
        });
    }
    let spectrum = Spectrum {
        long,
        cascades: [160., 37., 9.].map(|size| Cascade::new(size, &[]).expect("calm bands")),
        tail_slope_variance: 0.,
    };
    let field = Field {
        layers: std::array::from_fn(|i| {
            LongWaves::new(
                if i == 0 {
                    spectrum.long.clone()
                } else {
                    vec![]
                },
                0.2,
            )
            .expect("incident wave")
        }),
    };
    (map, spectrum, field)
}

pub(super) fn check(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
) {
    compare(device, queue, capabilities, 2.7, false);
    compare(device, queue, capabilities, 4.6, true);
}

// The first instant covers the thin wash on land. The second catches
// a rolling face, including a column where the front turns back.
fn compare(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
    start: f64,
    turning: bool,
) {
    let (mut host, target) =
        query_host(device, queue, capabilities, Clock::new(true), QUERY_EXTENT);
    host.source_mut().view = thrum_render::synthetic::SyntheticView::perspective(
        [0., 15., 0.],
        [0.; 3],
        [0., 0., -1.],
        60_f32.to_radians(),
        1.5,
        0.1,
        500.,
    )
    .expect("submitted view");
    let output = SurfaceOutput {
        view: &target,
        extent: QUERY_EXTENT,
    };
    // Keep the plane beach for the returning face. The other visit
    // exercises the cross-shore section and wash over an oblique bar.
    let (map, spectrum, field) = beach(start, !turning);
    let run = map
        .surf_profile()
        .expect("surf")
        .section
        .breaker()
        .expect("breaker");
    let strike = run.transect().0[0] - run.strike().expect("impact")[1];
    let delays = run.runup().expect("beach strip").arrival_delays();
    if turning {
        assert!(delays.iter().all(|d| d.abs() < 1e-12));
    } else {
        assert!(delays[0] > 0.02 && delays[delays.len() - 1] < -0.02);
    }
    let mut profile = Profile {
        query: Some(QueryLimits {
            points: 128,
            max_age: 3,
        }),
        ..Profile::default()
    };
    profile.waves.choppiness = 0.2;
    let mut water = Water::mapped(Arc::new(Mutex::new(map.clone())), spectrum, profile)
        .expect("water contribution");
    let tap = water.tap_surf();
    let queries = water.query_mailbox().expect("body query mailbox");
    host.set_scene_contribution(Box::new(water))
        .expect("attach water");
    let step = Duration::from_secs_f64(1. / 60.);
    assert!(
        host.drive(Duration::ZERO, Some(&output))
            .expect("seed frame")
            .submitted,
        "{:?}",
        host.contribution_error()
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("seed completion");
    let points = (0_u16..128)
        .map(|i| QueryPoint {
            position: [
                if turning {
                    3.23 + 0.12 * f32::from(i % 32)
                } else {
                    -9.83 + 0.48 * f32::from(i % 32)
                },
                1.37 * f32::from(i / 32) - 2.17,
            ],
            radius: 0.,
            use_tick: 2,
        })
        .collect();
    queries.post(
        host.world().endpoint(1),
        vec![BodyQuery {
            id: 7,
            generation: 1,
            points,
        }],
    );
    assert!(
        host.drive(step + step / 4, Some(&output))
            .expect("query frame")
            .submitted,
        "{:?}",
        host.contribution_error()
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("query completion");
    let answer = queries
        .drain(host.world().endpoint(2), step)
        .pop()
        .expect("query");
    let mut dry = 0;
    let mut inland = 0;
    for hit in answer.points {
        let at = hit.point.position.map(f64::from);
        let reference = map
            .surface(&field, at, 2. * step.as_secs_f64())
            .expect("reference surface");
        let got = hit.surface;
        assert_eq!(got.wet, reference.wet, "{at:?} {got:?} {reference:?}");
        assert!(
            (got.sample.height - reference.sample.height).abs() < 0.004,
            "{at:?} {got:?} {reference:?}"
        );
        if got.wet && at[0] < -1.0 {
            inland += 1;
            for k in [0, 2] {
                assert!(
                    (got.sample.velocity[k] - reference.sample.velocity[k]).abs() < 0.04,
                    "{at:?} {got:?} {reference:?}"
                );
            }
        }
        dry += usize::from(!got.wet);
    }
    if turning {
        assert_eq!(dry, 0);
    } else {
        assert!(dry > 8 && inland > 8, "{inland} inland, {dry} dry");
    }
    let witness = tap.witness().expect("submitted wave cache");
    let clock = host.last_submitted_clock().expect("submitted clock");
    let seconds = f64::from(clock.presentation_alpha) * step.as_secs_f64();
    let sheet = map.surf_sheet(&field, 0, seconds).expect("reference sheet");
    let positions = thrum_test_support::readback::buffer(device, queue, &witness.nodes, ..);
    let samples = thrum_test_support::readback::buffer(device, queue, &witness.samples, ..);
    let [ox, oz] = witness.anchor.map(f32::floor);
    let mut checked = 0;
    let mut crest = 0;
    let mut folded = 0;
    let interval = if turning { 2.0..=7.4 } else { -7.0..=4.0 };
    let vertices: &[[f32; 4]] = bytemuck::cast_slice(&positions);
    let motion: &[[f32; 12]] = bytemuck::cast_slice(&samples);
    for (&[x, z, pitch, slot], q) in vertices.iter().zip(motion) {
        let at = [f64::from(ox + x), f64::from(oz + z)];
        let at_crest =
            !turning && (at[0] - strike).abs() <= 2. && (3.0..=10.).contains(&at[1].abs());
        if slot == 0.
            && pitch <= 0.5
            && q[3] != 0.
            && (at_crest || (interval.contains(&at[0]) && at[1].abs() <= 3.))
        {
            let wet = sheet.forward(at);
            assert!(
                (f64::from(q[1]) - wet.height).abs() < 0.004,
                "{at:?} {q:?} {wet:?}"
            );
            for (k, c) in [0, 2].into_iter().enumerate() {
                assert!(
                    (at[k] + f64::from(q[c]) - wet.world[k]).abs() < 0.004,
                    "{at:?} {q:?} {wet:?}"
                );
            }
            if turning {
                let left = sheet.forward([at[0] - 0.05, at[1]]);
                folded += usize::from(left.world[0] > wet.world[0]);
            }
            crest += usize::from(at_crest);
            checked += usize::from(!at_crest);
        }
    }
    assert!(checked >= 100, "{checked} measured");
    if !turning {
        assert!(crest >= 20, "{crest} measured around the break");
    }
    if turning {
        assert!(
            folded > 0,
            "missing returning face among {checked} vertices"
        );
    }
}
