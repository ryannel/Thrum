use super::{AirMotion, AirWake, Error, State};
use crate::Parameters;

fn weather(wind: [f64; 2]) -> State {
    State::new(
        Parameters {
            coverage: 0.,
            kind: 0.,
            wind,
            time_scale: 1.,
            tower: None,
        },
        1.,
        0,
    )
    .expect("weather")
}

fn pass(hz: u32, wind: [f64; 2]) -> State {
    let mut state = weather(wind);
    let at = |i| {
        let t = f64::from(i) / f64::from(hz);
        [-4.7 + (4.7 + wind[0]) * t, 0.64, wind[1] * t]
    };
    for i in 1..=hz * 2 {
        state.step(i.into(), 1. / f64::from(hz)).expect("step");
        state
            .stir_air(AirMotion {
                id: 8,
                from: at(i - 1),
                to: at(i),
                radius: 0.76,
            })
            .expect("stir");
    }
    state
}

fn motion(state: &State, point: [f64; 3]) -> [f64; 3] {
    state.air_wakes().fold([0.; 3], |sum, wake| {
        let v = wake.displacement(point, 0.);
        std::array::from_fn(|i| sum[i] + v[i])
    })
}

#[test]
fn the_middle_entrains_air_from_above_and_the_sides_rise() {
    let state = pass(60, [0., 0.]);
    let centre = motion(&state, [0., 0.64, 0.]);
    let shoulder = motion(&state, [0., 0.64, 1.3]);
    assert!(centre[0] > 0.3 && centre[1] < -0.3, "{centre:?}");
    assert!(shoulder[1] > 0.2, "{shoulder:?}");
    let other = motion(&state, [0., 0.64, -1.3]);
    assert!((shoulder[1] - other[1]).abs() < 1e-12 && (shoulder[2] + other[2]).abs() < 1e-12);
    for z in [0., 0.5, -1.2] {
        assert_eq!(motion(&state, [0., 0., z])[1].to_bits(), 0);
    }
    assert_eq!(motion(&state, [0., 0.64, 8.]), [0.; 3]);
    assert_eq!(motion(&state, [0., -0.1, 0.]), [0.; 3]);
    for sample in state.air_wakes() {
        assert_eq!(sample.displacement([0., 5., 0.], 4.), [0.; 3]);
    }
}

#[test]
fn transport_is_air_relative_with_or_without_frame_publication() {
    let base = pass(120, [0., 0.]);
    let mut windy = pass(30, [0.25, 1.2]);
    assert_eq!(windy, pass(30, [0.25, 1.2]));
    assert_eq!(base.air_wakes().len(), windy.air_wakes().len());
    for x in [-4., 0., 1.5, 4.7] {
        for z in [0., 0.5, 1.5] {
            let at = [x, 0.8, z];
            let fine = motion(&base, at);
            let coarse = motion(&windy, at);
            assert!(
                fine.iter().zip(coarse).all(|(a, b)| (*a - b).abs() < 1e-9),
                "{at:?} {fine:?} {coarse:?}"
            );
        }
    }
    let before = motion(&windy, [0., 0.7, 0.]);
    let place = windy.to_world([0., 0.]);
    windy.step(61, 1.).expect("drift");
    assert!((windy.to_world([0., 0.])[1] - place[1] - 1.2).abs() < 1e-10);
    let after = motion(&windy, [0., 0.7, 0.]);
    assert!(before[1] < after[1] && after[1] < -0.05);
    windy.step(62, 8.).expect("recover");
    assert_eq!(windy.air_wakes().len(), 0);
}

#[test]
fn oblique_motion_has_a_continuous_return_flow() {
    let sample = AirWake {
        centre: [0.6, 0.45, 0.],
        width: 1.2,
        radius: 1.,
        drag: [0.3, 0.12, 0.4],
        across: [-0.8, 0.6],
        overturn: 1.0,
        renewal: 0.7,
    };
    for point in [
        [0.45, 0.07, 0.85],
        [1.5, 0.5, -0.5],
        [1., 2., -1.6],
        [0., 3.7, 0.3],
    ] {
        let d = 1e-5;
        let mut divergence = 0.;
        for axis in 0..3 {
            let mut a = point;
            let mut b = point;
            a[axis] -= d;
            b[axis] += d;
            divergence +=
                (sample.displacement(b, 0.)[axis] - sample.displacement(a, 0.)[axis]) / (2. * d);
        }
        assert!(divergence.abs() < 1e-8, "{point:?} {divergence}");
    }
}

#[test]
fn still_air_and_a_body_drifting_with_the_air_leave_no_wake() {
    for wind in [[0., 0.], [1., 3.]] {
        let mut state = weather(wind);
        let motion = AirMotion {
            id: 1,
            from: [0.; 3],
            to: [wind[0], 0., wind[1]],
            radius: 1.,
        };
        assert_eq!(state.stir_air(motion), Err(Error::Tick));
        state.step(1, 1.).expect("step");
        let before = state.clone();
        state.stir_air(motion).expect("no slip");
        assert_eq!(state, before);
        for bad in [
            AirMotion {
                radius: f64::NAN,
                ..motion
            },
            AirMotion {
                radius: -1.,
                ..motion
            },
            AirMotion {
                from: [0., 0., f64::INFINITY],
                ..motion
            },
            AirMotion {
                to: [200., 5., 2.],
                ..motion
            },
        ] {
            assert_eq!(state.stir_air(bad), Err(Error::Invalid));
            assert_eq!(state, before);
        }
    }
}

#[test]
fn bounded_history_survives_turns_stops_and_capacity_pressure() {
    let mut state = weather([0.; 2]);
    state.step(1, 0.5).expect("step");
    let motion = AirMotion {
        id: 1,
        from: [0.; 3],
        to: [0., 0.5, 0.],
        radius: 1.,
    };
    state.stir_air(motion).expect("rise");
    let before = state.clone();
    assert_eq!(state.stir_air(motion), Err(Error::Overlap));
    assert_eq!(state, before);
    for i in 0..AirWake::LIMIT {
        state
            .stir_air(AirMotion {
                id: i as u64 + 2,
                ..motion
            })
            .expect("capacity");
    }
    assert_eq!(state.air_wakes().len(), AirWake::LIMIT);
    assert_eq!(state.displaced_air_wakes(), 1);
    state.step(2, 0.1).expect("step");
    state
        .stir_air(AirMotion {
            id: 2,
            from: motion.to,
            to: [0., 0.5, 0.3],
            ..motion
        })
        .expect("turn");
    assert_eq!(state.displaced_air_wakes(), 2);
    assert!(self::motion(&state, [0., 1., 0.])[1] > 0.);
}

#[test]
fn each_core_width_of_overturn_adds_one_exchange_along_the_trail() {
    let wake = pass(60, [0.; 2]).air_wakes().next().unwrap();
    // Isolate a single straight release from its reflection. Integrate
    // the kernel along the trail with the same spacing for both terms.
    let total = |turns| {
        let n = 120;
        let step = 2. * AirWake::SUPPORT / f64::from(n);
        (0..n)
            .map(|i| {
                let x = (f64::from(i) + 0.5) * step - AirWake::SUPPORT;
                wake.kernel(x, 0., 0., turns * wake.width).1 * step
            })
            .sum::<f64>()
    };
    let integral = 256. / 105.;
    assert!((total(0.) - integral * wake.renewal).abs() < 1e-6);
    assert!((total(1.) - total(0.) - integral).abs() < 1e-6);
}

#[test]
fn spreading_replaces_the_core_without_counting_a_pass_again_per_tick() {
    let renewal = |sky: &State, at| {
        let rate = sky
            .air_wakes()
            .map(|wake| wake.disturb(at, 0.).1)
            .sum::<f64>();
        -(-rate).exp_m1()
    };
    let mut slow = pass(30, [0.; 2]);
    let fast = pass(120, [0.; 2]);
    let centre = [0., 0.64, 0.];
    let stirred = renewal(&slow, centre);
    assert!((0.3..0.95).contains(&stirred), "{stirred}");
    assert!((stirred - renewal(&fast, centre)).abs() < 0.02);
    assert!(renewal(&fast, [0., 0.64, 1.3]) < 0.7 * stirred);
    assert_eq!(renewal(&fast, [0., 0.64, 4.]), 0.);
    assert_eq!(renewal(&fast, [0., -0.01, 0.]), 0.);
    slow.step(61, 12.).unwrap();
    assert_eq!(renewal(&slow, centre), 0.);
}

#[test]
fn swirling_parcels_keep_their_volume_and_stay_above_the_floor() {
    let state = pass(60, [0., 0.]);
    let at = |p: [f64; 3]| {
        let d = state.mist_shift(p, 0.);
        assert!(p[1] >= d[1] && d[3] >= 0.);
        [p[0] - d[0], p[1] - d[1], p[2] - d[2]]
    };
    let mut worst = 0_f64;
    let mut sum = 0.;
    let mut count = 0;
    for x in 0..23 {
        for y in 0..9 {
            for z in 0..10 {
                let p = [
                    f64::from(x) * 0.25,
                    f64::from(y) * 0.18,
                    f64::from(z) * 0.17,
                ];
                let q = at(p);
                if y == 0 {
                    assert!(q[1].abs() < 1e-12);
                }
                let derivative = |axis: usize| {
                    let mut to = p;
                    let delta = 1e-4;
                    to[axis] += delta;
                    let r = at(to);
                    std::array::from_fn::<_, 3, _>(|i| (r[i] - q[i]) / delta)
                };
                let [a, b, c] = derivative(0);
                let [d, e, f] = derivative(1);
                let [g, h, i] = derivative(2);
                let jacobian = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
                let error = (jacobian - 1.).abs();
                worst = worst.max(error);
                sum += error;
                count += 1;
            }
        }
    }
    let mean = sum / f64::from(count);
    assert!(worst < 0.05 && mean < 0.002, "worst {worst}, mean {mean}");
}

#[test]
fn crossing_wakes_carry_moisture_along_the_combined_path() {
    // The two bodies travel at 5 m/s and cross 0.6 seconds apart.
    let mut state = weather([0., 0.]);
    for tick in 1_u32..=108 {
        state.step(tick.into(), 1. / 60.).expect("advance");
        for id in 0..2 {
            let at = |i| {
                let x = (f64::from(i) - 102.) / 12.;
                if id == 0 {
                    [0., 0.608, -x]
                } else {
                    [x + 3., 0.608, 0.]
                }
            };
            state
                .stir_air(AirMotion {
                    id,
                    from: at(tick - 1),
                    to: at(tick),
                    radius: 0.76,
                })
                .expect("stir");
        }
    }
    // Independent midpoint quadrature at 1/32 of the kernel's interval.
    let motion = |p| {
        let mut sum = [0.; 4];
        for w in state.air_wakes() {
            let ([x, y, z], r) = w.disturb(p, 0.);
            let inc = [x, y, z, r];
            for i in 0..4 {
                sum[i] += inc[i];
            }
        }
        sum
    };
    let mut worst = 0_f64;
    let mut stirred = 0;
    for x in -2..=2 {
        for y in 1..=4 {
            for z in -2..=2 {
                let p = [
                    f64::from(x) * 0.43,
                    f64::from(y) * 0.25,
                    f64::from(z) * 0.45,
                ];
                let observed = state.mist_shift(p, 0.);
                if observed[3] > 0.5 {
                    stirred += 1;
                }
                let mut reference = [0.; 4];
                for _ in 0..32 {
                    let start = std::array::from_fn(|i| p[i] - reference[i]);
                    let v = motion(start);
                    let mid = motion(std::array::from_fn(|i| start[i] - v[i] / 64.));
                    for i in 0..4 {
                        reference[i] += mid[i] / 32.;
                    }
                }
                for i in 0..4 {
                    worst = worst.max((reference[i] - observed[i]).abs());
                }
            }
        }
    }
    assert!(
        stirred > 30 && worst < 0.03,
        "{stirred} disturbed, largest error {worst}"
    );
}
