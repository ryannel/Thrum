//! Mac Metal proof of the public query mailbox through the renderer.
use crate::swash_gpu;

use crate::frame_fixture::{Clock, QUERY_EXTENT, Source, query_host};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_render::runtime::{FrameHost, SurfaceOutput};
use thrum_sea_model::{Cascade, Forcing, LongWaves, Spectrum};
use thrum_water::{
    Profile, Water,
    query::{BodyQuery, QueryLimits, QueryPoint},
};

#[test]
fn mailbox_samples_the_gale_at_its_use_tick() {
    let Some(thrum_test_support::Opened {
        device,
        queue,
        capabilities: caps,
        ..
    }) = thrum_test_support::open(
        "mailbox_samples_the_gale_at_its_use_tick",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let extent = QUERY_EXTENT;
    let (mut host, target) = query_host(&device, &queue, &caps, Clock::new(false), extent);
    let surface = SurfaceOutput {
        view: &target,
        extent,
    };
    let map = Arc::new(Mutex::new(swash_gpu::beach(0.7, 3.0)));
    let mut spectrum = Spectrum::build(&Forcing {
        wind_speed: 25.0,
        wind_direction: 0.0,
        fetch: 100_000.0,
        swells: Vec::new(),
    })
    .expect("gale");
    // Sparse bands allow an independent direct sum of filtered texels.
    spectrum.cascades = [160.0, 37.0, 9.0].map(|length| {
        Cascade::new(length, &[(11, 7, 0.0001, 0.8), (-21, 13, 0.000_065, 1.9)]).expect("band")
    });
    let oracle = LongWaves::new(spectrum.long.clone(), 0.2).expect("long model");
    let mut profile = Profile {
        query: Some(QueryLimits {
            points: 2050,
            max_age: 3,
        }),
        ..Profile::default()
    };
    profile.waves.choppiness = 0.2;
    let water = Water::mapped(Arc::clone(&map), spectrum.clone(), profile).expect("water");
    let mailbox = water.query_mailbox().expect("query enabled");
    host.set_scene_contribution(Box::new(water))
        .expect("query contribution");
    let step = Duration::from_secs_f64(1.0 / 60.0);
    let n = 2048_u16;
    let points: Vec<_> = (0..n)
        .map(|i| QueryPoint {
            position: [-52.0 - f32::from(i % 64) * 0.37, f32::from(i / 64) * 0.53],
            radius: [0.0, 0.5, 1.0, 2.0][usize::from(i % 4)],
            use_tick: 2,
        })
        .collect();
    let dry = QueryPoint {
        position: [45.0, 0.0],
        radius: 0.0,
        use_tick: 1,
    };
    let swash = QueryPoint {
        position: [15.0, 0.0],
        radius: 0.0,
        use_tick: 2,
    };
    mailbox.post(
        host.world().endpoint(1),
        vec![
            BodyQuery {
                id: 9,
                generation: 1,
                points: vec![dry; 2],
            },
            BodyQuery {
                id: 7,
                generation: 1,
                points: vec![dry],
            },
            BodyQuery {
                id: 5,
                generation: 1,
                points: vec![swash],
            },
            BodyQuery {
                id: 1,
                generation: 7,
                points,
            },
        ],
    );
    assert_eq!(mailbox.stats().refused, 1);
    drop(
        host.advance(step)
            .expect("discarded frame")
            .encode_scene()
            .expect("tentative query"),
    );
    assert_eq!(mailbox.stats().dispatches, 0);
    assert!(
        host.drive(step + step / 2, Some(&surface))
            .expect("submitted")
            .submitted
    );
    assert!(mailbox.drain(host.world().endpoint(1), step).is_empty());
    // This wait is in the test driver only; the mailbox is callable beforehand.
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("test completion");
    assert_eq!(mailbox.stats().dispatches, 0, "the first view only seeds");
    host.ask_tick_stage().expect("first asking after seeding");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("first tick readback");
    mailbox.post(
        host.world().endpoint(2),
        vec![
            BodyQuery {
                id: 1,
                generation: 7,
                points: vec![],
            },
            BodyQuery {
                id: 5,
                generation: 1,
                points: vec![],
            },
            BodyQuery {
                id: 7,
                generation: 2,
                points: vec![],
            },
        ],
    );
    let mut answer = mailbox.drain(host.world().endpoint(2), step);
    assert_eq!(
        answer.iter().map(|body| body.id).collect::<Vec<_>>(),
        [1, 5]
    );
    let swash = answer.pop().expect("swash");
    let domain = map.lock().expect("model");
    let row = domain.sample([15.0, 0.0]).expect("swash margin");
    assert!(row.depth < 0.0);
    assert!(!swash.points[0].surface.wet);
    assert!((swash.points[0].surface.depth - row.depth).abs() < 0.00004);
    check_waves(&answer[0].points, &spectrum, &oracle, step);
    assert_eq!(mailbox.stats().dispatches, 1);
    assert_eq!(mailbox.stats().blocking_reads, 0);
    drop(domain);
    check_delay(&mut host, &device, &surface, &mailbox, step);

    host.drive(9 * step, Some(&surface))
        .expect("seed recent cascades");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("recent cascades ready");
    let point = QueryPoint {
        position: [22.0, 0.0],
        radius: 0.5,
        use_tick: 12,
    };
    let position = point.position.map(f64::from);
    assert!(map.lock().expect("beach").sample(position).is_none());
    mailbox.post(
        host.world().endpoint(10),
        vec![BodyQuery {
            id: 1,
            generation: 7,
            points: vec![point],
        }],
    );
    assert!(
        host.drive(10 * step, Some(&surface))
            .expect("submit dry point")
            .submitted
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("dry point readback");
    map.lock()
        .expect("beach")
        .set_stage(0, 3.0)
        .expect("rise after dispatch");
    let flooded = mailbox.drain(host.world().endpoint(12), step);
    assert_eq!(flooded.len(), 1);
    let domain = map.lock().expect("beach");
    check_flooded_waves(&flooded[0].points[0], &domain, &spectrum, &oracle, step);
    assert_eq!(
        mailbox.stats().late,
        2,
        "on-time stage correction is not extrapolation"
    );
}

#[test]
fn chart_queries_keep_both_tick_pages_and_sample_their_own_stage() {
    use thrum_water_model::{Bed, BodyKind, Chart, Map, Stage};
    let Some(thrum_test_support::Opened {
        device,
        queue,
        capabilities: caps,
        ..
    }) = thrum_test_support::open(
        "chart_queries_keep_both_tick_pages_and_sample_their_own_stage",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let extent = [48, 32];
    let (mut host, target) = query_host(&device, &queue, &caps, Clock::new(true), extent);
    host.set_timing_requested(false);
    let output = SurfaceOutput {
        view: &target,
        extent,
    };
    let step = Duration::from_nanos(16_666_667);
    let footprint: Vec<_> = (0..25)
        .map(|i| (1..=3).contains(&(i % 5)) && (1..=3).contains(&(i / 5)))
        .collect();
    let heights = footprint
        .iter()
        .map(|&wet| if wet { 0.0 } else { 1.6 })
        .collect();
    let map = Arc::new(Mutex::new(
        Map::prepare(
            Bed::new([0.0; 2], 0.5, [5, 5], heights).expect("chart bed"),
            vec![thrum_water_model::Body {
                name: "Sloped chart".into(),
                kind: BodyKind::Chart(Chart {
                    levels: (0..25).map(|i| 0.80 + 0.005 * f64::from(i % 5)).collect(),
                    currents: vec![[2.0, 0.4]; 25],
                    footprint,
                    ends: Vec::new(),
                }),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.5,
                    value: 0.0,
                },
                fetch: 100.0,
                gains: [0.0; 4],
            }],
            thrum_water_model::Profile {
                margin_height: 0.3,
                swash_ratio: 0.7,
            },
        )
        .expect("chart map"),
    ));
    let spectrum = Spectrum {
        long: Vec::new(),
        cascades: [160.0, 37.0, 9.0].map(|length| Cascade::new(length, &[]).expect("calm band")),
        tail_slope_variance: 0.0,
    };
    let water = Water::mapped(
        Arc::clone(&map),
        spectrum,
        Profile {
            query: Some(QueryLimits {
                points: 1,
                max_age: 3,
            }),
            ..Profile::default()
        },
    )
    .expect("chart contribution");
    let mailbox = water.query_mailbox().expect("chart mailbox");
    host.set_scene_contribution(Box::new(water))
        .expect("chart scene");
    let request = |use_tick| {
        vec![BodyQuery {
            id: 1,
            generation: 7,
            points: vec![QueryPoint {
                position: [0.738, 0.656],
                radius: 0.0,
                use_tick,
            }],
        }]
    };
    mailbox.post(host.world().endpoint(7), request(7));
    map.lock()
        .expect("chart")
        .set_stage(0, 0.10)
        .expect("stage at tick 8");
    mailbox.post(host.world().endpoint(8), request(10));
    drop(
        host.advance(8 * step)
            .expect("tentative frame")
            .encode_scene()
            .expect("encode two pages"),
    );
    assert_eq!(mailbox.stats().dispatches, 0);
    assert!(
        host.drive(8 * step + step / 4, Some(&output))
            .expect("submit")
            .submitted
    );
    host.ask_tick_stage().expect("first asking after seeding");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("both test readbacks complete");
    let results = mailbox.drain(host.world().endpoint(9), step);
    assert_eq!(mailbox.stats().dispatches, 2);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].posted, 7);
    assert_eq!(mailbox.stats().age_two, 1);

    let check = |answer: &thrum_water::query::QueryAnswer, stage: f64| {
        let model = map
            .lock()
            .expect("chart")
            .sample_stages(&[stage])
            .expect("oracle stage");
        let point = answer.point.position.map(f64::from);
        let row = model.sample(point).expect("chart support");
        assert_eq!(answer.surface.body, Some(row.body));
        assert!(answer.surface.wet);
        assert!((answer.surface.sample.height - row.row.level).abs() < 0.000_002);
        assert!((answer.surface.depth - row.depth).abs() < 0.000_002);
        assert!((answer.surface.current[0] - 2.0).abs() < 0.000_002);
        assert!((answer.surface.current[1] - 0.4).abs() < 0.000_002);
        for (gpu, cpu) in answer
            .surface
            .sample
            .slope
            .into_iter()
            .zip(model.level_slope(row.body, point))
        {
            assert!((gpu - cpu).abs() < 0.000_002, "{gpu} vs {cpu}");
        }
        assert!((answer.surface.sample.slope[0] - 0.01).abs() < 0.000_002);
    };
    check(&results[0].points[0], 0.0);

    map.lock()
        .expect("chart")
        .set_stage(0, 0.20)
        .expect("stage at tick 9");
    mailbox.post(host.world().endpoint(9), request(10));
    assert!(
        host.drive(9 * step + step / 4, Some(&output))
            .expect("quarter-alpha stage frame")
            .submitted
    );
    let submitted = host.last_submitted_clock().expect("stage submission");
    assert!((submitted.presentation_alpha - 0.25).abs() < 0.001);
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("stage result");
    let second = mailbox.drain(host.world().endpoint(10), step);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].posted, 8);
    assert_eq!(second[0].points[0].point.use_tick, 10);
    check(&second[0].points[0], 0.20);
    assert_eq!(mailbox.stats().late, 1, "only the historical page is late");
    map.lock()
        .expect("chart")
        .set_stage(0, 0.30)
        .expect("stage at tick 11");
    let third = mailbox.drain(host.world().endpoint(11), step);
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].posted, 9);
    check(&third[0].points[0], 0.20);
    assert_eq!(mailbox.stats().age_two, 3);

    // A hitch can make three pages ready together. Keep the two timely
    // replies rather than getting stuck one tick late as new pages arrive.
    for tick in 12..=14 {
        mailbox.post(host.world().endpoint(tick), request(tick + 2));
    }
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("retire prior chart");
    assert!(
        host.drive(14 * step, Some(&output))
            .expect("catch-up submission")
            .submitted
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("catch-up replies");
    assert_eq!(mailbox.stats().dispatches, 6);
    assert_eq!(mailbox.drain(host.world().endpoint(15), step)[0].posted, 13);
    assert_eq!(mailbox.drain(host.world().endpoint(16), step)[0].posted, 14);
    assert_eq!(mailbox.stats().age_older, 0);
}

fn check_flooded_waves(
    answer: &thrum_water::query::QueryAnswer,
    map: &thrum_water_model::Map,
    spectrum: &Spectrum,
    oracle: &LongWaves,
    step: Duration,
) {
    let position = answer.point.position.map(f64::from);
    let row = map.sample(position).expect("new stage owns this point");
    let variances = [
        spectrum
            .long
            .iter()
            .map(|c| 0.5 * c.amplitude.powi(2))
            .sum(),
        spectrum.cascades[0].variance(),
        spectrum.cascades[1].variance(),
        spectrum.cascades[2].variance(),
    ];
    let gains = thrum_water_model::limit(row.row, row.depth, variances, map.profile()).gains;
    let time = 12.0 * step.as_secs_f64();
    let frame = 9.0 * step.as_secs_f64();
    assert_eq!(answer.surface.body, Some(0));
    assert!((answer.surface.depth - row.depth).abs() < 0.000_002);
    assert_eq!(
        answer.sources,
        [Some(time), Some(frame), Some(frame), Some(frame), None]
    );
    let long = oracle
        .scaled(gains[0])
        .expect("depth-limited gain")
        .evaluate(position, time)
        .expect("long wave");
    assert!((f64::from(answer.wave_heights[0]) - long.height).abs() < 0.002);
    let mut height = row.row.level + long.height;
    for (band, cascade) in spectrum.cascades.iter().enumerate() {
        let expected = gains[band + 1]
            * Filtered::new(cascade, frame).height(
                position,
                0.5,
                (time - frame).min(5.0 * step.as_secs_f64()),
            );
        let error = (f64::from(answer.wave_heights[band + 1]) - expected).abs();
        assert!(
            error / cascade.variance().sqrt() < 0.0004,
            "recovered band {band}: {error}"
        );
        height += expected;
    }
    assert!((answer.surface.sample.height - height).abs() < 0.002);
    assert_eq!(answer.surface.wet, row.bed.is_none_or(|bed| height > bed));
}

fn check_delay(
    host: &mut FrameHost<Clock, Source>,
    device: &wgpu::Device,
    surface: &SurfaceOutput<'_>,
    mailbox: &thrum_water::query::QueryMailbox,
    step: Duration,
) {
    let request = |use_tick| {
        vec![BodyQuery {
            id: 1,
            generation: 7,
            points: vec![
                QueryPoint {
                    position: [-72.0, 1.0],
                    radius: 0.2,
                    use_tick,
                },
                QueryPoint {
                    position: [45.0, 0.0],
                    radius: 0.0,
                    use_tick,
                },
            ],
        }]
    };
    mailbox.post(host.world().endpoint(3), request(4));
    assert!(
        host.drive(3 * step, Some(surface))
            .expect("new pass")
            .submitted
    );
    // Two discarded presentation opportunities at the same 60 Hz endpoint.
    // No maintenance call in these paths can release the readback.
    host.advance_without_rendering(4 * step).expect("skip view");
    host.advance_without_rendering(4 * step + step / 2)
        .expect("skip repeat");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("test releases stalled observation");
    let answer = mailbox.drain(host.world().endpoint(5), step);
    assert_eq!(answer.len(), 1);
    assert_eq!(answer[0].posted, 3);
    assert_eq!(answer[0].points[0].point.use_tick, 4);
    assert_eq!(answer[0].points[1].surface.body, None);
    assert!(!answer[0].points[1].surface.wet);
    assert_eq!(mailbox.stats().age_two, 1);
    assert_eq!(mailbox.stats().late, 2);
    assert!(
        mailbox.drain(host.world().endpoint(5), step).is_empty(),
        "a result can be carried once"
    );
    mailbox.post(host.world().endpoint(6), request(7));
    assert!(
        host.drive(6 * step, Some(surface))
            .expect("third pass")
            .submitted
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("test completes expired result");
    assert!(mailbox.drain(host.world().endpoint(10), step).is_empty());
    assert_eq!(mailbox.stats().unavailable, 1);
    assert_eq!(mailbox.stats().blocking_reads, 0);
}

fn check_waves(
    points: &[thrum_water::query::QueryAnswer],
    spectrum: &Spectrum,
    oracle: &LongWaves,
    step: Duration,
) {
    // Every answer of one dispatch reads the bands of the same frame.
    let frame = points[0].sources[1].expect("supported cascade");
    let bands = spectrum
        .cascades
        .each_ref()
        .map(|cascade| Filtered::new(cascade, frame));
    for point in points {
        let world = point.point.position.map(f64::from);
        let use_time = 2.0 * step.as_secs_f64();
        let expected = oracle.evaluate(world, use_time).expect("contractive model");
        assert_eq!(point.sources[0], Some(use_time));
        assert_eq!(point.sources[4], None);
        assert!((f64::from(point.wave_heights[0]) - expected.height).abs() < 0.002);
        assert_eq!(point.surface.body, Some(0));
        assert!(point.surface.wet && point.surface.depth.is_infinite());
        assert_eq!(point.surface.current, [0.0; 2]);
        for (band, cascade) in spectrum.cascades.iter().enumerate() {
            assert_eq!(point.sources[band + 1], Some(frame));
            let expected =
                bands[band].height(world, f64::from(point.point.radius), use_time - frame);
            let error = (f64::from(point.wave_heights[band + 1]) - expected).abs();
            assert!(
                error / cascade.variance().sqrt() < 0.0004,
                "band {band} at {world:?}: {error}"
            );
        }
    }
}

/// One band's heights and their rates at an instant, averaged over blocks of 1, 2, 4 and so on texels a side, by the
/// model's own transform.
struct Filtered {
    width: f64,
    levels: Vec<Vec<[f64; 2]>>,
}

impl Filtered {
    fn new(cascade: &Cascade, time: f64) -> Self {
        let mut levels = vec![
            cascade
                .inverse_transform(time)
                .iter()
                .map(|texel| [texel.displacement[1], texel.velocity[1]])
                .collect::<Vec<_>>(),
        ];
        for size in (0..8).map(|level| 256_usize >> level) {
            let finer = &levels[levels.len() - 1];
            let block = |at: usize| {
                let corner = 2 * (at / (size / 2)) * size + 2 * (at % (size / 2));
                [0, 1].map(|part| {
                    [0, 1, size, size + 1]
                        .map(|next| finer[corner + next][part])
                        .iter()
                        .sum::<f64>()
                        / 4.0
                })
            };
            let coarser = (0..size * size / 4).map(block).collect();
            levels.push(coarser);
        }
        Self {
            width: cascade.length() / 256.0,
            levels,
        }
    }

    fn height(&self, p: [f64; 2], radius: f64, dt: f64) -> f64 {
        let lod = (radius * 2.0 / self.width).max(1.0).log2();
        let finer = (0..8_u8)
            .rfind(|&level| f64::from(level) <= lod)
            .expect("a mip for the footprint");
        let at_mip = |level: u8| {
            let size = 256_u16 >> level;
            let texel = self.width * f64::from(1_u16 << level);
            let coords = p.map(|value| value / texel - 0.5);
            let corner = coords.map(f64::floor);
            let [x, z] = std::array::from_fn(|i| coords[i] - corner[i]);
            let value = |dx: f64, dz: f64| {
                let [column, row] = [corner[0] + dx, corner[1] + dz].map(|at| {
                    let at = at.rem_euclid(f64::from(size));
                    (0..size).find(|&i| f64::from(i) >= at).expect("texel")
                });
                let [height, rate] =
                    self.levels[usize::from(level)][usize::from(row * size + column)];
                height + dt * rate
            };
            let near = (value(1.0, 0.0) - value(0.0, 0.0)).mul_add(x, value(0.0, 0.0));
            let far = (value(1.0, 1.0) - value(0.0, 1.0)).mul_add(x, value(0.0, 1.0));
            (far - near).mul_add(z, near)
        };
        let low = at_mip(finer);
        (at_mip(finer + 1) - low).mul_add(lod.fract(), low)
    }
}

fn tick_stage_gale() -> Spectrum {
    let mut spectrum = Spectrum::build(&Forcing {
        wind_speed: 25.0,
        wind_direction: 0.0,
        fetch: 100_000.0,
        swells: Vec::new(),
    })
    .expect("gale");
    spectrum.cascades = [160.0, 37.0, 9.0].map(|length| {
        Cascade::new(length, &[(11, 7, 0.0001, 0.8), (-21, 13, 0.000_065, 1.9)]).expect("band")
    });
    spectrum
}

fn station(position: [f32; 2], use_tick: u64) -> Vec<BodyQuery> {
    vec![BodyQuery {
        id: 17,
        generation: 7,
        points: vec![QueryPoint {
            position,
            radius: 0.0,
            use_tick,
        }],
    }]
}

#[test]
fn tick_stage_carry_uses_the_last_submitted_gale_view() {
    let Some(thrum_test_support::Opened {
        device,
        queue,
        capabilities,
        ..
    }) = thrum_test_support::open(
        "tick stage carry",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let (mut host, target) = query_host(
        &device,
        &queue,
        &capabilities,
        Clock::new(true),
        QUERY_EXTENT,
    );
    let output = SurfaceOutput {
        view: &target,
        extent: QUERY_EXTENT,
    };
    let spectrum = tick_stage_gale();
    let oracle = LongWaves::new(spectrum.long.clone(), 0.2).expect("long model");
    let mut profile = Profile {
        query: Some(QueryLimits {
            points: 1,
            max_age: 8,
        }),
        ..Profile::default()
    };
    profile.waves.choppiness = 0.2;
    let water = Water::mapped(
        Arc::new(Mutex::new(swash_gpu::beach(0.7, 3.0))),
        spectrum.clone(),
        profile,
    )
    .expect("gale water");
    let mailbox = water.query_mailbox().expect("gale query");
    host.set_scene_contribution(Box::new(water))
        .expect("gale contribution");
    let step = Duration::from_secs_f64(1.0 / 60.0);
    let position = [-70.0, 4.0];
    let world = position.map(f64::from);
    for (c, skipped, alpha, carry) in [
        (4_u32, 0_u32, 0.0, 4.0),
        (12, 0, 0.5, 3.5),
        (20, 1, 0.0, 5.0),
        (28, 2, 0.0, 6.0),
    ] {
        let last_view = c - skipped - 1;
        assert!(
            host.drive(step * last_view + step.mul_f64(alpha), Some(&output))
                .expect("submit previous view")
                .submitted
        );
        for tick in last_view + 1..c {
            assert!(!host.drive(step * tick, None).expect("skip view").submitted);
        }
        let endpoint = host.world().endpoint(u64::from(c));
        let use_tick = endpoint.tick + 2;
        let before = host.tick_submission_stats().submitted;
        mailbox.post(endpoint, station(position, use_tick));
        // The advance's tick submission must complete with no view submitted for C.
        assert!(!host.drive(step * c, None).expect("tick pass").submitted);
        assert_eq!(host.tick_submission_stats().submitted, before + 1);
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("tick result");
        let replies = mailbox.drain(host.world().endpoint(use_tick), step);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].endpoint, endpoint);
        let answer = &replies[0].points[0];
        let seconds = step.as_secs_f64();
        let display = (f64::from(last_view) - 1.0 + alpha) * seconds;
        let time = use_tick as f64 * seconds;
        assert_eq!(answer.sources[0], Some(time));
        assert!(answer.supported[0]);
        let long = oracle.evaluate(world, time).expect("long waves").height;
        assert!((f64::from(answer.wave_heights[0]) - long).abs() < 0.002);
        for (band, model) in spectrum.cascades.iter().enumerate() {
            assert!((answer.sources[band + 1].expect("cascade time") - display).abs() < 1e-8);
            assert_eq!(answer.supported[band + 1], carry <= 5.0, "carry {carry}");
            let expected =
                Filtered::new(model, display).height(world, 0.0, f64::min(carry, 5.0) * seconds);
            let error = (f64::from(answer.wave_heights[band + 1]) - expected).abs();
            assert!(
                error / model.variance().sqrt() < 0.0004,
                "carry {carry}, band {band}: {error}"
            );
        }
    }
}

#[test]
fn tick_stage_world_waits_for_its_view_and_rejects_old_timeline_results() {
    use thrum_water::interaction::Limits;
    use thrum_water_model::Impulse;
    let Some(thrum_test_support::Opened {
        device,
        queue,
        capabilities,
        ..
    }) = thrum_test_support::open(
        "tick stage world",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let (mut host, target) = query_host(
        &device,
        &queue,
        &capabilities,
        Clock::new(true),
        QUERY_EXTENT,
    );
    let output = SurfaceOutput {
        view: &target,
        extent: QUERY_EXTENT,
    };
    let spectrum = tick_stage_gale();
    let water = Water::mapped(
        Arc::new(Mutex::new(swash_gpu::beach(0.7, 3.0))),
        spectrum.clone(),
        Profile {
            query: Some(QueryLimits {
                points: 2,
                max_age: 8,
            }),
            interaction: Some(Limits::default()),
            ..Profile::default()
        },
    )
    .expect("gale water");
    let mailbox = water.query_mailbox().expect("query");
    let wake = water.interaction_mailbox().expect("wake");
    host.set_scene_contribution(Box::new(water))
        .expect("contribution");
    let step = Duration::from_secs_f64(1.0 / 60.0);
    let point = [-8.0, 0.0];
    mailbox.post(host.world().endpoint(0), station(point, 2));
    drop(
        host.advance(Duration::ZERO)
            .expect("advance")
            .encode_scene()
            .expect("discarded view"),
    );
    assert_eq!(mailbox.stats().dispatches, 0);
    assert!(
        !host
            .drive(step, None)
            .expect("advance after discard")
            .submitted
    );
    assert_eq!(mailbox.stats().dispatches, 0);
    assert!(mailbox.drain(host.world().endpoint(1), step).is_empty());
    assert!(
        host.drive(step, Some(&output))
            .expect("first seed")
            .submitted
    );
    assert_eq!(mailbox.stats().dispatches, 0);
    host.ask_tick_stage().expect("asking after first view");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("waiting result");
    let waiting = mailbox.drain(host.world().endpoint(2), step);
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].endpoint, host.world().endpoint(0));

    let offshore = [-70.0, 4.0];
    mailbox.post(host.world().endpoint(2), station(offshore, 4));
    host.ask_tick_stage().expect("post after seed");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("supported result");
    let reply = mailbox.drain(host.world().endpoint(4), step);
    for (band, model) in spectrum.cascades.iter().enumerate() {
        let answer = &reply[0].points[0];
        assert_eq!(answer.sources[band + 1], Some(0.0));
        assert!(answer.supported[band + 1]);
        let expected = Filtered::new(model, 0.0).height(
            offshore.map(f64::from),
            0.0,
            4.0 * step.as_secs_f64(),
        );
        assert!(
            (f64::from(answer.wave_heights[band + 1]) - expected).abs() / model.variance().sqrt()
                < 0.0004
        );
    }

    wake.post_impulse(Impulse {
        id: 1,
        tick: 2,
        place: point.map(f64::from),
        radius: 0.8,
        vertical: -900.0,
    });
    assert!(
        host.drive(step * 2, Some(&output))
            .expect("submit wake")
            .submitted
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("wake state");
    // Confirm what an identical old-world query reads, then leave the next
    // answer published and a further answer in flight across the restore.
    mailbox.post(host.world().endpoint(3), station(point, 4));
    assert!(
        !host
            .drive(step * 3, None)
            .expect("sample the wake")
            .submitted
    );
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("witness wake");
    let old = mailbox.drain(host.world().endpoint(4), step);
    assert_eq!(old[0].posted, 3);
    assert!(!old[0].held);
    assert!(
        old[0].points[0].wake_height > 0.001,
        "{:?}",
        old[0].points[0]
    );
    mailbox.post(host.world().endpoint(4), station(point, 4));
    assert!(!host.drive(step * 4, None).expect("old result").submitted);
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("published old result");
    mailbox.post(host.world().endpoint(5), station(point, 5));
    assert!(
        !host
            .drive(step * 5, None)
            .expect("old result in flight")
            .submitted
    );
    let before = mailbox.stats().dispatches;
    assert_eq!(before, 5);

    let old_endpoint = host.world().endpoint(5);
    host.world_mut().timeline += 1;
    let endpoint = host.world().endpoint(5);
    assert_eq!(old_endpoint.tick, endpoint.tick);
    assert_ne!(old_endpoint.timeline, endpoint.timeline);
    assert!(
        mailbox.drain(endpoint, step).is_empty(),
        "first restore drain precedes any new post"
    );
    mailbox.post(endpoint, station(point, 7));
    host.ask_tick_stage()
        .expect("asking before restored water exists");
    assert_eq!(mailbox.stats().dispatches, before);
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("old in-flight result returns");
    assert!(mailbox.drain(host.world().endpoint(6), step).is_empty());
    assert!(
        host.drive(step * 5, Some(&output))
            .expect("submit restored view")
            .submitted
    );
    assert_eq!(mailbox.stats().dispatches, before);
    host.ask_tick_stage().expect("asking after restored water");
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("restored answer");
    let replies = mailbox.drain(host.world().endpoint(7), step);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].endpoint, endpoint);
    assert!(!replies[0].held);
    assert_eq!(replies[0].points[0].wake_height, 0.0);
    let held = mailbox.drain(host.world().endpoint(8), step);
    assert_eq!(held.len(), 1);
    assert!(held[0].held);
    assert_eq!(held[0].endpoint, endpoint);
    assert_eq!(held[0].points[0].wake_height, 0.0);
}
