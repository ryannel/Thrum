//! The model and the float query see the same folded sheet and swash.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn float_queries_match_the_breaker_and_swash() {
    use std::sync::{Arc, Mutex};
    use support::surf::{CHOPPINESS, beach, check_lip};
    use water_scene::lens_probe::STEP;
    use thrum_water::{Profile, Water, query::QueryLimits};
    use thrum_water_model::SurfProfile;
    use water_scene::floating::{Body, Hull, sample_answer};

    use thrum_render::runtime::FrameWorld;
    const TOLERANCE: f64 = 0.015;
    const LIP: [f64; 2] = [-28.755, 3.2295];

    let (plain, spectrum, field) = beach();
    let mut surf = plain.clone();
    surf.enable_surf(SurfProfile::default())
        .expect("shore transform");
    let Some(gpu) = thrum_test_support::gpu("float queries in surf", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    let mut fixture = support::Fixture::paired(&gpu, [96, 64], false);
    let mut profile = Profile {
        query: Some(QueryLimits {
            points: 12,
            max_age: 3,
        }),
        ..Profile::default()
    };
    profile.waves.choppiness = CHOPPINESS;
    let water =
        Water::mapped(Arc::new(Mutex::new(surf.clone())), spectrum, profile).expect("mapped surf");
    let mailbox = water.query_mailbox().expect("query mailbox");
    fixture
        .host
        .set_scene_contribution(Box::new(water))
        .expect("surf contribution");
    fixture.frame_without_timings(0.0);
    let mut float = Body::new(1, Hull::Float, [0.0; 2], 0.0, 0.0);
    let mut largest_error = 0.0_f64;
    let station = float.station(0);
    for (tick, position, wet) in [
        (1_u32, LIP, true),
        (20, [2.5, 0.0], true),
        (98, [2.5, 0.0], false),
        (248, [2.5, 0.0], true),
        (348, [2.5, 0.0], false),
    ] {
        float.position.x = position[0] - station.x;
        float.position.z = position[1] - station.z;
        let request = float.request(u64::from(tick), STEP);
        mailbox.post(fixture.endpoint(u64::from(tick)), vec![request]);
        let frame = fixture.frame_without_timings((STEP * tick + STEP / 4).as_secs_f64());
        assert_eq!(frame.tick, u64::from(tick));
        let use_tick = tick + 2;
        let replies = mailbox.drain(fixture.endpoint(u64::from(use_tick)), STEP);
        assert_eq!(
            replies.len(),
            1,
            "float needs a GPU reply at use tick {use_tick}"
        );
        assert_eq!(replies[0].points.len(), 6);
        for (index, point) in replies[0].points.iter().enumerate() {
            assert_eq!(point.point.use_tick, u64::from(use_tick));
            let column = point.point.position.map(f64::from);
            let time = f64::from(use_tick) * STEP.as_secs_f64();
            let expected = surf.surface(&field, column, time).expect("model column");
            let (actual, _) = sample_answer(Some(&replies[0]), index, float.station(index))
                .expect("float station answer");
            let error = (actual.sample.height - expected.sample.height).abs();
            assert_eq!(actual.wet, expected.wet, "{column:?} at tick {use_tick}");
            assert!(
                error < TOLERANCE,
                "{column:?} at tick {use_tick}: {error} m"
            );
            largest_error = largest_error.max(error);
            if index == 0 {
                assert_eq!(actual.wet, wet, "lip and swash station at tick {use_tick}");
                if tick == 1 {
                    check_lip(&surf, &plain, &field, column, time, expected.sample.height);
                }
                eprintln!(
                    "use tick {use_tick}: station {column:?}, height {:.6} m, wet {}",
                    actual.sample.height, actual.wet
                );
            }
        }
    }
    assert_eq!(mailbox.stats().blocking_reads, 0);
    eprintln!("largest error at a float station: {largest_error:.6} m");
    let next = u32::try_from(fixture.host.world().source().tick).expect("short take") + 1;
    replace_with_reef(&mut fixture,next);
}
}

// Switch the shore under the same query host after the beach has run dry.
// The new support must follow the upper branch on the very next endpoint.
#[cfg(target_os = "macos")]
fn replace_with_reef(fixture: &mut support::Fixture, start: u32) {
    use std::sync::{Arc, Mutex};
    use thrum_sea_model::{Cascade, Component, LongWaves, Spectrum};
    use thrum_water::{Profile, Water, query::QueryLimits};
    use thrum_water_model::{Bed, Body, BodyKind, BreakerSection, Field, Map, Stage, SurfProfile};
    use water_scene::{floating, lens_probe::STEP};

    let floor = (0..=120)
        .map(|i| ((f64::from(i) - 106.0) * 0.22).clamp(-9.0, -1.3))
        .collect::<Vec<_>>();
    let bed = Bed::new([-100.0, -16.0], 1.0, [121, 33], floor.repeat(33)).expect("reef bed");
    let mut wave = Component {
        wave_vector: [0.05444, 0.0],
        phase: 0.0,
        amplitude: 2.08,
    };
    let section = BreakerSection::from_swell(&bed, 0.0, [-100.0, 0.0], [20.0, 0.0], wave)
        .expect("shoaling wave");
    let run = section.breaker().expect("solved section");
    let [hit, x, _, _, _, span] = run.strike().expect("lip strikes the water");
    wave.phase = -wave.wave_vector[0] * (run.grid().0 - 100.0)
        - wave.frequency() * (hit - 0.18 - (STEP * start).as_secs_f64());
    let sea = Body {
        name: "Reef".into(),
        kind: BodyKind::Sea,
        level: 0.0,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 100_000.0,
        gains: [1.0, 0.0, 0.0, 0.0],
    };
    let mut map = Map::prepare(
        bed,
        vec![sea],
        thrum_water_model::Profile {
            margin_height: 0.45,
            swash_ratio: 0.7,
        },
    )
    .expect("finite reef map");
    map.enable_surf(SurfProfile {
        section,
        ..Default::default()
    })
    .expect("admit breaker");
    let spectrum = Spectrum {
        long: vec![wave],
        cascades: [160.0, 37.0, 9.0].map(|l| Cascade::new(l, &[]).expect("calm wind band")),
        tail_slope_variance: 0.0,
    };
    let field = Field {
        layers: std::array::from_fn(|i| {
            LongWaves::new(if i == 0 { vec![wave] } else { vec![] }, 0.2).expect("one swell")
        }),
    };
    let mut profile = Profile {
        query: Some(QueryLimits {
            points: 12,
            max_age: 3,
        }),
        ..Profile::default()
    };
    profile.waves.choppiness = 0.2;
    let water = Water::mapped(Arc::new(Mutex::new(map.clone())), spectrum, profile)
        .expect("reef query profile");
    let mailbox = water.query_mailbox().expect("reef mailbox");
    fixture
        .host
        .set_scene_contribution(Box::new(water))
        .expect("replace beach with reef");
    fixture.frame_without_timings((STEP * start).as_secs_f64());
    let float = floating::Body::new(
        1,
        floating::Hull::Float,
        [x - 100.0 - 0.77 * span, 0.0],
        0.0,
        0.0,
    );
    for offset in [1_u32, 5, 21] {
        let tick = start + offset;
        let request = float.request(u64::from(tick), STEP);
        mailbox.post(fixture.endpoint(u64::from(tick)), vec![request]);
        fixture.frame_without_timings((STEP * tick + STEP / 4).as_secs_f64());
        let tick = tick + 2;
        let replies = mailbox.drain(fixture.endpoint(u64::from(tick)), STEP);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].points.len(), 6);
        for answer in &replies[0].points {
            let column = answer.point.position.map(f64::from);
            let expected = map
                .surface(&field, column, f64::from(tick) * STEP.as_secs_f64())
                .expect("wet float station")
                .sample;
            let resolved = answer.surface.sample;
            let dh = (resolved.height - expected.height).abs();
            let dv = resolved
                .velocity
                .into_iter()
                .zip(expected.velocity)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            assert!(
                dh < 0.015 && dv < 0.08,
                "{column:?} {expected:?} {resolved:?}"
            );
            if offset == 1 {
                assert!(
                    resolved.height > 1.0 && resolved.velocity[0] > 2.0,
                    "{resolved:?}"
                );
            }
        }
    }
    assert_eq!(mailbox.stats().blocking_reads, 0);
}
