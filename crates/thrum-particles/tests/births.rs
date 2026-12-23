use super::{Birth, Duration, Kind, Spread, Vec2, Vec3, kind, launch, time};
use thrum_particles::{Emitter, Error, History, Record, Source, Status};
use thrum_render::extract::SourceTick;

struct Spray;

impl Source for Spray {
    fn births(&self, tick: SourceTick, out: &mut Emitter<'_>) {
        let mut b = launch(3);
        b.position.x += (tick.tick % 32) as f32;
        b.position_spread = Vec3::splat(0.1);
        b.velocity_spread = Vec3::splat(0.2);
        out.post(b);
    }

    fn wind(&self, tick: SourceTick, position: Vec3) -> Vec2 {
        Vec2::new(position.x, (tick.tick % 32) as f32)
    }
}

fn held(history: &History) -> Vec<Record> {
    history.held(0).copied().collect()
}

fn step(h: &mut History, tick: u64) {
    h.begin(1, time(tick), &Spray);
    h.submitted();
}

#[test]
fn the_draw_uses_both_halves_of_each_key_and_the_particle_index() {
    let k = Kind {
        drag: Spread {
            centre: 3.0,
            radius: 2.0,
        },
        lifetime: Spread {
            centre: 2.0,
            radius: 1.0,
        },
        ..kind(256)
    };
    let mut b = launch(256);
    b.velocity_spread = Vec3::splat(0.5);
    b.position_spread = Vec3::splat(0.25);
    let at = |batch: Birth, tick, i| batch.particle(&k, tick, i, Vec2::X).expect("in range");
    let sample = at(b, 23, 0);
    for other in [
        at(
            Birth {
                cause: b.cause + (1 << 32),
                ..b
            },
            23,
            0,
        ),
        at(b, (1 << 32) + 23, 0),
        at(b, 24, 0),
        at(b, 23, 1),
    ] {
        assert_ne!(other.position, sample.position);
        assert_ne!(other.velocity, sample.velocity);
        assert_ne!(other.lifetime, sample.lifetime);
        assert_ne!(other.drag, sample.drag);
    }
    let draws: Vec<_> = (0..256).map(|i| at(b, 23, i)).collect();
    for i in (0..256).rev() {
        let p = at(b, 23, i);
        assert_eq!(p, draws[i as usize]);
        assert!((1.0..=3.0).contains(&p.lifetime));
        assert!((1.0..=5.0).contains(&p.drag));
        assert!((p.velocity - b.velocity).abs().max_element() <= 0.5);
        assert!((p.position - b.position).abs().max_element() <= 0.25);
    }
    assert!(b.particle(&k, 23, 256, Vec2::X).is_none());
}

#[test]
fn a_hitch_and_repeated_frames_give_the_same_launches_and_wind() {
    let mut mist = kind(420);
    mist.lifetime = Spread::fixed(1.0);
    let run = |ticks: &[u64]| {
        let mut h = History::new(&[mist]).expect("mist");
        for &tick in ticks {
            step(&mut h, tick);
        }
        let rows = held(&h);
        assert_eq!(rows.len(), 61);
        assert_eq!(rows[0].tick, 540);
        assert_eq!(rows[60].tick, 600);
        rows.into_iter()
            .flat_map(|r| {
                (0..r.birth.count).map(move |index| {
                    assert_eq!(r.wind.x, r.birth.position.x);
                    assert_eq!(r.wind.y, (r.tick % 32) as f32);
                    let p = r
                        .birth
                        .particle(&mist, r.tick, index, r.wind)
                        .expect("in range");
                    (
                        r.tick,
                        p,
                        p.at(thrum_particles::age_seconds(time(600), r.tick)),
                    )
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        run(&(0..=600).collect::<Vec<_>>()),
        run(&[0, 1, 1, 5, 21, 21, 23, 575, 591, 600, 600])
    );
}

#[test]
fn a_discarded_attempt_or_detached_capture_never_moves_the_ring() {
    let mut h = History::new(&[kind(48)]).expect("spray");
    step(&mut h, 5);
    assert_eq!(h.status(), Status::default());
    step(&mut h, 7);
    let before = held(&h);
    h.begin(1, time(20), &Spray);
    assert_eq!(h.staged(0).count(), 15);
    assert_eq!(held(&h), before);
    assert_eq!(h.status().accepted, 2);
    let mut other = time(90);
    other.capture = true;
    h.begin(1, other, &Spray);
    assert_eq!(h.staged(0).copied().collect::<Vec<_>>(), before);
    h.submitted();
    assert_eq!(held(&h), before);
    step(&mut h, 8);
    assert_eq!(h.status().accepted, 3);
    assert_eq!(h.held(0).map(|r| r.tick).collect::<Vec<_>>(), [6, 7, 8]);
}

#[test]
fn discontinuities_clear_only_on_submission_and_camera_time_is_read_only() {
    for case in 0..4 {
        let mut h = History::new(&[kind(12)]).expect("spray");
        step(&mut h, 5);
        step(&mut h, 7);
        let mut t = time(7);
        t.alpha = 0.25;
        t.display_phase = 0.25;
        h.begin(1, t, &Spray);
        h.submitted();
        assert_eq!(h.held(0).count(), 2);
        let mut generation = 1;
        match case {
            0 => t.epoch += 1,
            1 => t.timeline += 1,
            2 => t.tick -= 1,
            _ => generation += 1,
        }
        h.begin(generation, t, &Spray);
        assert_eq!(h.held(0).count(), 2);
        assert_eq!(h.staged(0).count(), 0);
        h.submitted();
        assert_eq!(h.held(0).count(), 0);
        assert_eq!(h.status(), Status::default());
    }
}

#[test]
fn overflow_keeps_the_oldest_and_reuses_space_without_losing_the_previous_endpoint() {
    let mut mist = kind(5);
    mist.lifetime = Spread::fixed(0.25);
    let mut h = History::new(&[mist]).expect("mist");
    let at = |n| {
        let mut t = time(n);
        t.tick_duration = Duration::from_millis(125);
        t
    };
    h.begin(1, at(0), &Spray);
    h.submitted();
    let ((), cost) = thrum_test_support::allocations::count(|| {
        for n in 1..=501 {
            h.begin(1, at(n), &Spray);
            h.submitted();
            assert_eq!(
                h.held(0).last().map(|r| r.tick),
                Some(n - u64::from(n % 2 == 0))
            );
        }
    });
    assert_eq!(cost.count, 0);
    assert_eq!(
        h.status(),
        Status {
            accepted: 251,
            full: 250,
            invalid: 0
        }
    );
    assert_eq!(h.held(0).map(|r| r.tick).collect::<Vec<_>>(), [499, 501]);
    let sample = |phase| {
        let mut t = at(501);
        t.display_phase = phase;
        h.held(0)
            .filter_map(|r| {
                let p = r.birth.particle(&mist, r.tick, 0, r.wind)?;
                p.at(thrum_particles::age_seconds(t, r.tick))
                    .map(|_| r.tick)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sample(0.8), [499]);
    assert_eq!(sample(1.0), [501]);
}

#[test]
fn an_invalid_description_is_refused_before_any_birth() {
    let k = kind(4);
    let mut broken = [k; 11];
    broken[0].capacity = 0;
    broken[1].drag = Spread::fixed(f32::NAN);
    broken[2].lifetime = Spread {
        centre: 0.1,
        radius: 0.1,
    };
    broken[3].wind = Spread {
        centre: f32::MAX,
        radius: f32::MAX,
    };
    broken[4].appearance.radius = [0.0; 2];
    broken[5].appearance.opacity[0] = 1.01;
    broken[6].appearance.softness = 0.0;
    broken[7].appearance.radius_spread = f32::NAN;
    broken[8].appearance.radius_spread = 1.0;
    broken[9].appearance.radius_spread = -0.1;
    broken[10].appearance.radius_spread = 0.5;
    broken[10].appearance.radius = [f32::MAX; 2];
    for invalid in broken {
        assert!(matches!(
            History::new(&[k, invalid]),
            Err(Error::InvalidKind(1))
        ));
    }
    assert!(matches!(
        History::new(&[kind(u32::MAX)]),
        Err(Error::Capacity(0))
    ));
}

#[test]
fn a_bad_input_or_full_kind_does_not_consume_a_later_record() {
    struct Hits;
    impl Source for Hits {
        fn births(&self, _: SourceTick, out: &mut Emitter<'_>) {
            for b in [
                launch(0),
                Birth {
                    kind: 2,
                    ..launch(1)
                },
                Birth {
                    position: Vec3::NAN,
                    ..launch(1)
                },
                Birth {
                    velocity_spread: -Vec3::Y,
                    ..launch(1)
                },
                Birth {
                    level: Some(f32::INFINITY),
                    ..launch(1)
                },
                Birth {
                    position: Vec3::ZERO,
                    ..launch(1)
                },
                Birth {
                    velocity: Vec3::splat(f32::MAX),
                    velocity_spread: Vec3::splat(f32::MAX),
                    ..launch(1)
                },
            ] {
                assert!(!out.post(b));
            }
            assert!(out.post(launch(3)));
            assert!(!out.post(Birth {
                cause: 12,
                ..launch(2)
            }));
            assert!(out.post(Birth {
                cause: 13,
                ..launch(1)
            }));
            assert!(out.post(Birth {
                kind: 1,
                cause: 14,
                ..launch(2)
            }));
            assert!(!out.post(Birth {
                kind: 1,
                cause: 15,
                ..launch(u32::MAX)
            }));
        }
        fn wind(&self, _: SourceTick, p: Vec3) -> Vec2 {
            if p == Vec3::ZERO { Vec2::NAN } else { Vec2::Y }
        }
    }
    let mut h = History::new(&[kind(4), kind(2)]).expect("two kinds");
    h.begin(0, time(0), &Hits);
    h.submitted();
    h.begin(0, time(1), &Hits);
    assert_eq!(h.status(), Status::default());
    h.begin(0, time(1), &Hits);
    h.submitted();
    assert_eq!(
        h.status(),
        Status {
            accepted: 3,
            invalid: 7,
            full: 2
        }
    );
    assert_eq!(
        h.held(0).map(|r| r.birth.cause).collect::<Vec<_>>(),
        [11, 13]
    );
    assert_eq!(h.held(1).map(|r| r.birth.cause).collect::<Vec<_>>(), [14]);
    assert!(h.held(0).chain(h.held(1)).all(|r| r.wind == Vec2::Y));
}

#[test]
fn lowering_the_budget_keeps_a_subset_from_every_cause_without_redrawing_it() {
    let b = Birth {
        velocity_spread: Vec3::splat(1.0),
        ..launch(307)
    };
    let k = kind(b.count);
    let selected = |p| {
        (0..b.draw_count(p).expect("percent"))
            .map(|index| b.particle(&k, 42, index, Vec2::Y).expect("in range"))
            .collect::<Vec<_>>()
    };
    let full = selected(100);
    assert_eq!(full.len(), 307);
    assert_eq!(b.draw_count(0), Some(0));
    assert_eq!(b.draw_count(101), None);
    for p in 1..=100 {
        let draws = selected(p);
        assert!(draws.starts_with(&selected(p - 1)));
        assert!(full.starts_with(&draws));
        for n in [1, 3, 100, 307, u32::MAX] {
            let count = launch(n).draw_count(p).expect("percentage");
            assert_eq!(
                u64::from(count),
                (u64::from(n) * u64::from(p)).div_ceil(100)
            );
            assert!(count >= 1);
        }
    }
}

#[test]
fn capacity_decisions_survive_multiple_wraps_and_discarded_hitches() {
    let mut k = kind(10);
    k.lifetime = Spread::fixed(0.125);
    let mut steady = History::new(&[k]).expect("small ring");
    let mut uneven = History::new(&[k]).expect("small ring");
    let mut start = 0;
    step(&mut steady, 0);
    step(&mut uneven, 0);
    for width in [1, 8, 2, 7, 3, 6, 4, 5].into_iter().cycle().take(360) {
        let end = start + width;
        for t in start + 1..=end {
            step(&mut steady, t);
        }
        uneven.begin(1, time(end + 7), &Spray);
        step(&mut uneven, end);
        assert_eq!(held(&steady), held(&uneven));
        assert_eq!(steady.status(), uneven.status());
        start = end;
    }
    assert!(steady.status().accepted > 100 && steady.status().full > 100);
}
