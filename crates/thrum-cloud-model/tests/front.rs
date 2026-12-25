use thrum_cloud_model::{ColdPool, Condensate, Front, Parameters, Sounding, State};

const AIR: Sounding = Sounding {
    temperature: 25.0,
    dew_point: 19.0,
    lapse_rate: 7.6,
    cap: 10200.0,
    shear: [13.0, -4.0],
};

const POOL: ColdPool = ColdPool {
    origin: [0.0, 0.0, -21000.0],
    direction: [0.0, 1.0],
    depth: 1200.0,
    deficit: 7.0,
};

fn state(time: f64) -> State {
    State::new(
        Parameters {
            coverage: 0.9,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
            tower: None,
        },
        2.0,
        0,
    )
    .expect("valid weather parameters")
    .with_initial_time(time)
    .expect("finite initial weather time")
}

#[test]
fn the_vertical_scan_finds_the_peak_at_the_actual_drifting_axis_of_each_phase() {
    let source = Front::isolated(
        33,
        AIR,
        ColdPool {
            origin: [0., 180., -21_000.],
            ..POOL
        },
    )
    .unwrap()
    .with_local_trigger(0.)
    .unwrap();
    let frame = source.frame(&state(1450.));
    assert!(frame.parcel_maxima(f64::NAN).is_err());
    let [x, y, z] = frame.origin();
    let mut found = [false; 3];
    for level in 0..110 {
        let h = f64::from(level) * 100.;
        let mut measured = [0.0_f64; 3];
        for p in frame.parcels() {
            let [a, b, c] = p.centre;
            let [u, v] = p.incline;
            let [dx, dy, dz] = p.descent;
            let rise = (h - b) / p.radii[1];
            let fall = if dy < 0. {
                (1. + h / dy).clamp(0., 1.)
            } else {
                0.
            };
            let [sx, sz] = p.spread.map_or([0.; 2], |s| s.travel);
            let point = [
                x + a + rise * u + fall * dx - 0.5 * sx,
                y + h,
                z + c + rise * v + fall * dz - 0.5 * sz,
            ];
            let values = frame.concentrations(point).unwrap();
            for i in 0..3 {
                measured[i] = measured[i].max(values[i]);
                found[i] |= values[i] > 0.01;
            }
        }
        let peaks = frame.parcel_maxima(y + h).unwrap();
        for i in 0..3 {
            assert!((peaks[i] - measured[i]).abs() < 1e-10, "{i} at {h}");
        }
    }
    assert!(found.into_iter().all(|v| v));
}

#[test]
fn isolated_lift_keeps_the_central_feeder_and_its_wind_history() {
    let point = Front::isolated(39, AIR, POOL)
        .unwrap()
        .with_local_trigger(0.0)
        .unwrap();
    let line = Front::new(39, AIR, POOL)
        .unwrap()
        .with_local_trigger(0.0)
        .unwrap();
    let start = || {
        State::new(
            Parameters {
                wind: [2.0, -11.0],
                time_scale: 60.0,
                ..state(0.0).parameters()
            },
            2.0,
            0,
        )
        .unwrap()
    };
    let mut continuous = start();
    assert_eq!(point.frame(&continuous).parcels(), []);
    for tick in 1..=64 {
        continuous.step(tick, 0.25).unwrap();
    }
    let seek = start().with_steady_history(960.0).unwrap();
    assert_eq!(continuous.world_travel(), seek.world_travel());
    assert_eq!(seek.travel(), seek.previous_travel());
    let tower = point.frame(&seek);
    assert_eq!(point.frame(&continuous), tower);
    let row = line.frame(&seek);
    let rain = |p: &&thrum_cloud_model::Parcel| p.phase == Condensate::Rain && p.descent[1] < 0.;
    let shaft = tower.parcels().iter().filter(rain).collect::<Vec<_>>();
    assert_eq!(shaft.len(), 1);
    assert!(row.parcels().contains(shaft[0]));
    let upper = tower
        .parcels()
        .iter()
        .filter(|p| p.phase == Condensate::Rain && p.descent[1] == 0.)
        .collect::<Vec<_>>();
    assert_eq!(upper.len(), 1);
    assert_eq!(upper[0].floor, -shaft[0].descent[1]);
    assert!(row.parcels().contains(upper[0]));
    assert!(row.parcels().iter().filter(rain).count() > 1);
    assert!(point.bounds()[1][0] < line.bounds()[1][0]);
    assert!(continuous.with_steady_history(5.0).is_err());
    assert!(start().with_steady_history(-1.0).is_err());
    assert!(start().with_steady_history(f64::MAX).is_err());
}

#[test]
fn the_same_lift_can_produce_clear_air_a_low_bank_or_deep_convection() {
    let dry = Sounding {
        dew_point: -10.0,
        ..AIR
    };
    let stable = Sounding {
        lapse_rate: 4.5,
        ..AIR
    };
    let calm = ColdPool {
        deficit: 0.0,
        ..POOL
    };
    let at = |air, pool| Front::new(39, air, pool).unwrap().frame(&state(1140.0));
    assert_eq!(at(dry, POOL).parcels(), []);
    assert_eq!(at(AIR, calm).parcels(), []);
    let low = at(stable, POOL);
    assert_ne!(low.parcels(), []);
    assert!(
        low.parcels()
            .iter()
            .all(|p| p.phase == Condensate::Cloud && p.centre[1] + p.radii[1] < 3000.0)
    );
    let storm = at(AIR, POOL);
    assert!(
        storm
            .parcels()
            .iter()
            .any(|p| p.phase == Condensate::Ice && p.centre[1] > 9000.0)
    );
    assert!(storm.parcels().iter().any(|p| p.phase == Condensate::Rain));
}

#[test]
fn rain_is_carried_by_the_wind_while_the_cold_pool_advances() {
    let source = Front::new(
        39,
        Sounding {
            shear: [0.0; 2],
            ..AIR
        },
        POOL,
    )
    .unwrap();
    let t = 1200.0;
    let frame = source.frame(&state(t));
    let p = frame
        .parcels()
        .iter()
        .find(|p| p.phase == Condensate::Rain && p.floor < 0.0)
        .unwrap();
    let [dx, dy, dz] = p.descent;
    assert!(dy < 0.0 && dx.abs() < 1e-10 && dz < 0.0);
    let at_release = source.frame(&state(t + dy / Front::RAIN_FALL_SPEED));
    assert!((frame.origin()[2] + dz - at_release.origin()[2]).abs() < 1e-8);
    let [x, _, z] = frame.origin();
    let ground = frame
        .concentrations([x + p.centre[0], 0.0, z + p.centre[2] + dz])
        .unwrap();
    assert!(ground[2] > 0.0);
    assert!(
        frame
            .parcels()
            .iter()
            .filter(|q| q.phase != Condensate::Rain)
            .all(|q| q.descent.iter().all(|v| v.abs() < 1e-10))
    );
}

#[test]
fn a_local_trigger_spreads_with_the_density_current() {
    let source = Front::new(73, AIR, POOL).unwrap();
    assert!(source.clone().with_local_trigger(f64::NAN).is_err());
    let front = source.clone().with_local_trigger(0.0).unwrap();
    assert_eq!(front.frame(&state(0.0)).parcels(), []);
    let early = front.frame(&state(350.0));
    let middle = front.frame(&state(850.0));
    let late = front.frame(&state(1950.0));
    let reach = |f: &thrum_cloud_model::FrontFrame| {
        f.parcels()
            .iter()
            .filter(|p| p.phase == Condensate::Cloud && p.centre[1] < 1800.0)
            .map(|p| p.centre[0].abs())
            .fold(0.0, f64::max)
    };
    assert!(reach(&early) > 0.0 && reach(&early) < reach(&middle) && reach(&middle) < reach(&late));
    assert!(early.parcels().iter().all(|p| p.phase == Condensate::Cloud));
    // Weaker forcing also slows lateral activation. The travel
    // of the boundary itself remains independent of its trigger.
    let slow = Front::new(
        73,
        AIR,
        ColdPool {
            deficit: POOL.deficit * 0.49,
            ..POOL
        },
    )
    .unwrap()
    .with_local_trigger(0.0)
    .unwrap()
    .frame(&state(850.0));
    assert!(reach(&slow) > 0.0 && reach(&slow) < reach(&middle));
    let saved = source.frame(&state(850.0));
    assert_eq!(saved.origin(), middle.origin());
    assert_eq!(
        middle,
        source
            .with_local_trigger(-800.0)
            .unwrap()
            .with_local_trigger(0.0)
            .unwrap()
            .frame(&state(850.0))
    );
    let calm = Front::new(
        73,
        AIR,
        ColdPool {
            deficit: 0.0,
            ..POOL
        },
    )
    .unwrap()
    .with_local_trigger(0.0)
    .unwrap();
    assert_eq!(calm.frame(&state(10000.0)).parcels(), []);
    // Changing the speed of the line changes the drift in its frame,
    // but does not stretch ice in a uniformly translating layer.
    assert_ne!(calm.outflow_velocity(), front.outflow_velocity());
    assert_eq!(calm.outflow_shear(), front.outflow_shear());
    assert_ne!(front.outflow_shear(), [0.0; 2]);
    let still = Front::new(
        73,
        Sounding {
            shear: [0.0; 2],
            ..AIR
        },
        POOL,
    )
    .unwrap();
    assert_eq!(still.outflow_shear(), [0.0; 2]);
    assert_ne!(still.outflow_velocity(), [0.0; 2]);
}

#[test]
fn rainfall_lags_initial_growth_and_passes_the_far_ridge_before_the_viewer() {
    let front = Front::new(39, AIR, POOL).unwrap();
    let early = front.frame(&state(180.0));
    assert_ne!(early.parcels(), []);
    assert!(early.parcels().iter().all(|p| p.phase == Condensate::Cloud));
    let rain = |age, z| {
        front
            .frame(&state(age))
            .concentrations([0.0, 0.0, z])
            .unwrap()[2]
    };
    // The boundary sweeps past the ridge before the falling core.
    assert!(rain(900.0, -9000.0) < 1e-8);
    assert!(rain(1020.0, -9000.0) > 0.6 && rain(1020.0, 0.0) < 1e-8);
    assert!(rain(1260.0, -4500.0) > 0.5 && rain(1260.0, 0.0) < 1e-8);
    assert!(rain(1560.0, -9000.0) < 1e-8 && rain(1560.0, 0.0) > 0.2);
    assert!(rain(2100.0, 0.0) < 1e-8);
    let late = front.frame(&state(2940.0));
    assert_ne!(late.parcels(), []);
    assert!(late.parcels().iter().all(|p| p.phase == Condensate::Ice));
    assert_eq!(front.frame(&state(4200.0)).parcels(), []);
}

#[test]
fn sampling_is_repeatable_and_transport_tracks_committed_wind() {
    let front = Front::new(
        39,
        AIR,
        ColdPool {
            direction: [-1.0, 0.0],
            ..POOL
        },
    )
    .unwrap();
    let mut moving = state(1200.0);
    let mut steady = moving.clone();
    let mut frame = front.frame(&moving);
    let storage = frame.parcels().as_ptr();
    moving
        .set_target(Parameters {
            wind: [1.0, 2.0],
            ..moving.parameters()
        })
        .unwrap();
    for tick in 1..=240 {
        moving.step(tick, 1.0 / 60.0).unwrap();
        steady.step(tick, 1.0 / 60.0).unwrap();
        front.sample_into(&moving, &mut frame);
    }
    assert_eq!(frame, front.frame(&moving));
    assert_eq!(storage, frame.parcels().as_ptr());
    let reference = front.frame(&steady);
    let [dx, dz] = moving.travel();
    assert!(dx > 0.0 && dz > 0.0);
    assert_eq!(frame.parcels(), reference.parcels());
    for parcel in reference.parcels() {
        let [a, b, c] = parcel.centre;
        let [x, y, z] = reference.origin();
        let original = reference.concentrations([x - c, y + b, z + a]).unwrap();
        let advected = frame
            .concentrations([x - c + dx, y + b, z + a + dz])
            .unwrap();
        assert!(
            original
                .into_iter()
                .zip(advected)
                .all(|(p, q)| (p - q).abs() < 1e-9)
        );
    }
}

#[test]
fn upper_wind_deflects_anvil_and_keeps_surface_position() {
    let sample = |shear| {
        Front::new(39, Sounding { shear, ..AIR }, POOL)
            .unwrap()
            .frame(&state(1390.0))
    };
    let left = sample([-10.0, 0.0]);
    let right = sample([10.0, 0.0]);
    assert_eq!(left.origin(), right.origin());
    assert!(
        left.parcels()
            .iter()
            .zip(right.parcels())
            .any(|(l, r)| l.phase == Condensate::Ice && r.centre[0] - l.centre[0] > 10_000.0)
    );
    let mut above = false;
    let mut below = false;
    for (l, r) in left
        .parcels()
        .iter()
        .zip(right.parcels())
        .filter(|(l, _)| l.phase == Condensate::Rain)
    {
        let [dx, dy, dz] = l.descent;
        let mut reflected = *l;
        if dy < 0. {
            // The release point agrees. Opposite winds carry drops
            // to opposite sides beneath cloud base.
            assert!(dx < 0.);
            reflected.descent = [-dx, dy, dz];
            below = true;
        } else {
            // The wind already moved the rising source. The lower
            // tip of the falling column drifts farther still.
            assert!(l.centre[0] < r.centre[0] && l.incline[0] > 0.);
            assert!((l.incline[0] + r.incline[0]).abs() < 1e-8);
            reflected.centre[0] = r.centre[0];
            reflected.incline[0] = r.incline[0];
            above = true;
        }
        assert_eq!(reflected, *r);
    }
    assert!(above && below);
}

#[test]
fn rejects_bad_inputs_and_clear_control_removes_all_constituents() {
    for air in [
        Sounding {
            dew_point: 26.0,
            ..AIR
        },
        Sounding {
            temperature: f64::NAN,
            ..AIR
        },
        Sounding {
            cap: f64::INFINITY,
            ..AIR
        },
        Sounding {
            shear: [1.0, f64::NAN],
            ..AIR
        },
    ] {
        assert!(Front::new(6, air, POOL).is_err());
    }
    assert!(
        Front::new(
            6,
            AIR,
            ColdPool {
                direction: [0.0; 2],
                ..POOL
            }
        )
        .is_err()
    );
    let front = Front::new(39, AIR, POOL).unwrap();
    let mut weather = state(1230.0);
    assert!(front.frame(&weather).concentrations([f64::NAN; 3]).is_err());
    weather
        .set_target(Parameters {
            coverage: 0.0,
            ..weather.parameters()
        })
        .unwrap();
    for tick in 1..=180 {
        weather.step(tick, 1.0 / 60.0).unwrap();
    }
    assert_eq!(front.frame(&weather).parcels(), []);
}

#[test]
fn wind_turns_a_rising_head_more_than_its_attached_feeder() {
    let line = |shear| {
        Front::new(73, Sounding { shear, ..AIR }, POOL)
            .unwrap()
            .frame(&state(720.0))
    };
    let west = line([-10.0, 0.0]);
    let east = line([10.0, 0.0]);
    assert_eq!(west.parcels().len(), east.parcels().len());
    let mut carried = 0;
    let mut anchored = 0;
    for (a, b) in west.parcels().iter().zip(east.parcels()) {
        if a.phase != Condensate::Cloud {
            continue;
        }
        let delta = b.centre[0] - a.centre[0];
        assert!((a.centre[1] - b.centre[1]).abs() < 1e-10);
        assert!(delta >= -1e-8);
        if a.centre[1] < 1800.0 && delta.abs() < 1e-8 {
            anchored += 1;
        }
        if a.centre[1] > 8000.0 && delta > 2500.0 {
            carried += 1;
        }
    }
    assert!(anchored > 0 && carried > 0);
}

#[test]
fn the_formation_and_decay_of_the_bank_are_continuous_across_a_tick() {
    let front = Front::new(73, AIR, POOL).unwrap();
    // A cut may skip ticks, but replaying a sample directly must not
    // pop in a new support with a finite share of the column.
    let mut volume = [0.0_f64; 3];
    for second in (-400..3800).step_by(17) {
        let age = f64::from(second);
        let amount = |t| {
            let mut weight = [0.0_f64; 3];
            for parcel in front.frame(&state(t)).parcels() {
                let km3 = parcel.radii.iter().product::<f64>() * 1e-9;
                weight[parcel.phase as usize] += km3 * parcel.concentration;
            }
            weight
        };
        let before = amount(age);
        let after = amount(age + 1.0 / 60.0);
        for i in 0..3 {
            volume[i] = volume[i].max(before[i]);
            assert!(
                (after[i] - before[i]).abs() < 0.002 * (1.0 + before[i]),
                "{age}: {before:?} -> {after:?}"
            );
        }
    }
    assert!(volume.iter().all(|v| *v > 0.0));
}

#[test]
fn the_sounding_freezes_the_same_updraft_progressively_above_its_own_datum() {
    let source = Front::isolated(
        33,
        AIR,
        ColdPool {
            origin: [0., 180., -21_000.],
            ..POOL
        },
    )
    .unwrap()
    .with_local_trigger(0.)
    .unwrap();
    let weather = state(1200.);
    let mut field = source.frame(&weather);
    let [x, y, z] = field.origin();
    assert!(field.frozen_fraction(f64::NAN).is_err());
    for (degrees, expected) in [(7., 0.), (0., 0.), (-19., 0.5), (-38., 1.)] {
        let h = y + 1000. * (AIR.temperature - degrees) / AIR.lapse_rate;
        assert!((field.frozen_fraction(h).unwrap() - expected).abs() < 1e-12);
    }
    let mut sampled = [false; 3];
    for p in field
        .parcels()
        .iter()
        .filter(|p| p.phase == Condensate::Cloud)
    {
        let [a, b, c] = p.centre;
        let point = [x + a, y + b, z + c];
        let ([cloud, anvil, rain], _) = field.constituents(point).unwrap();
        let [liquid, ice, drops] = field.concentrations(point).unwrap();
        let f = field.frozen_fraction(y + b).unwrap();
        assert!((liquid - cloud * (1. - f)).abs() < 1e-10);
        assert!((ice - anvil.max(f * cloud)).abs() < 1e-10);
        assert!((rain - drops).abs() < 1e-10);
        if cloud > 0.1 {
            sampled[usize::from(f > 0.) + usize::from(f >= 1.)] = true;
        }
    }
    assert!(sampled.into_iter().all(|v| v), "{sampled:?}");
    // A caller can reuse a frame for another front, including a deck
    // with an independent prescribed phase.
    Front::stratified(33, AIR)
        .unwrap()
        .sample_into(&weather, &mut field);
    assert_eq!(field.freezing_profile(), [0.; 3]);
    let capped = Front::isolated(33, Sounding { cap: 2100., ..AIR }, POOL).unwrap();
    capped.sample_into(&weather, &mut field);
    assert_eq!(field.frozen_fraction(12_000.).unwrap(), 0.);
}

#[test]
fn a_warm_inversion_can_stop_ascent_without_freezing_the_outflow() {
    let shallow = Front::new(39, Sounding { cap: 1950.0, ..AIR }, POOL).unwrap();
    let bank = shallow.frame(&state(850.0));
    assert_ne!(bank.parcels(), []);
    assert!(bank.parcels().iter().all(|p| p.phase == Condensate::Cloud));
    let deep = Front::new(39, AIR, POOL).unwrap().frame(&state(850.0));
    assert!(deep.parcels().iter().any(|p| p.phase == Condensate::Ice));
}

#[test]
fn detached_cloud_stays_with_the_air_as_the_line_runs_ahead() {
    let front = Front::new(
        39,
        Sounding {
            shear: [0.0; 2],
            ..AIR
        },
        POOL,
    )
    .unwrap();
    // In a still column a released fragment keeps its horizontal world
    // position. Every attached lip advances with the cold pool.
    let mut matched = 0;
    for age in [980.0, 1220.0, 1540.0, 1810.0] {
        let start = front.frame(&state(age));
        let end = front.frame(&state(age + 15.0));
        let advance = end.origin()[2] - start.origin()[2];
        assert!(advance > 200.0);
        for p in start.parcels().iter().filter(|p| {
            p.phase == Condensate::Cloud
                && p.centre[1] < 2_500.0
                && p.centre[2] < -7_000.0
                && p.concentration > 0.1
        }) {
            if let Some(q) = end.parcels().iter().find(|q| {
                q.phase == p.phase
                    && (q.centre[0] - p.centre[0]).abs() < 1e-8
                    && (q.centre[2] - p.centre[2] + advance).abs() < 1e-8
            }) {
                assert!(q.centre[1] < p.centre[1]);
                assert!(q.radii[1] < p.radii[1] && q.radii[2] > p.radii[2]);
                matched += 1;
            }
        }
    }
    assert!(
        matched >= 4,
        "only {matched} detached fragments in still air"
    );
}

#[test]
fn the_fixed_domain_contains_every_active_support_including_shear_and_fallout() {
    for (seed, air) in [
        (39, AIR),
        (
            77,
            Sounding {
                dew_point: 25.0,
                cap: 1000.0,
                shear: [-60.0, 60.0],
                ..AIR
            },
        ),
        (
            7,
            Sounding {
                dew_point: -15.0,
                lapse_rate: 10.0,
                cap: 16000.0,
                shear: [60.0, -60.0],
                ..AIR
            },
        ),
        (
            122,
            Sounding {
                lapse_rate: 4.5,
                ..AIR
            },
        ),
    ] {
        let front = Front::new(
            seed,
            air,
            ColdPool {
                direction: [-1.0, 2.0],
                ..POOL
            },
        )
        .unwrap();
        let [lo, hi] = front.bounds();
        let mut frame = front.frame(&state(-500.0));
        let mut occupied = false;
        for t in (-500..4000).step_by(23) {
            front.sample_into(&state(f64::from(t)), &mut frame);
            occupied |= !frame.parcels().is_empty();
            assert!(frame.parcels().len() <= Front::MAX_PARCELS);
            for p in frame.parcels() {
                for axis in 0..3 {
                    let shift = if axis == 1 { 0.0 } else { p.descent[axis] };
                    let drift = p.spread.map_or([0.0; 2], |s| s.travel);
                    let tilt = [p.incline[0], 0.0, p.incline[1]][axis].abs()
                        + 0.5 * [drift[0], 0.0, drift[1]][axis].abs();
                    let bottom = p.centre[axis] - p.radii[axis] - tilt + shift.min(0.0);
                    let top = p.centre[axis] + p.radii[axis] + tilt + shift.max(0.0);
                    assert!(
                        p.radii[axis] > 0.0 && top <= hi[axis] + 1e-8,
                        "{seed} {axis} {t} {hi:?} {p:?}"
                    );
                    let lower = if axis == 1 {
                        bottom.max(p.floor)
                    } else {
                        bottom
                    };
                    assert!(lower >= lo[axis] - 1e-8, "{seed} {axis} {t} {lo:?} {p:?}");
                }
            }
        }
        assert!(occupied);
    }
}

#[test]
fn the_mixed_layer_requires_heat_and_reaches_the_common_dew_point() {
    let source = Front::new(39, AIR, POOL).unwrap();
    let after = state(6000.0);
    for (depth, flux) in [(400.0, 0.004), (750.0, 0.004), (1800.0, 0.0)] {
        let field = source
            .clone()
            .with_mixed_layer(depth, flux)
            .unwrap()
            .frame(&after);
        assert!(field.mixed_layer().is_none() && field.parcels().is_empty());
    }
    for (depth, flux) in [
        (399.0, 0.004),
        (3700.0, 0.004),
        (1800.0, -0.1),
        (f64::NAN, 0.01),
        (1800.0, f64::INFINITY),
    ] {
        assert!(source.clone().with_mixed_layer(depth, flux).is_err());
    }
    let warm = source.clone().with_mixed_layer(1800.0, 0.004).unwrap();
    let mut field = warm.frame(&after);
    assert_eq!(field.parcels(), &[]);
    let layer = field.mixed_layer().unwrap();
    assert_eq!(layer.limits(), [750.0, 1800.0]);
    assert!(layer.parcels().len() > 40);
    for p in layer.parcels() {
        assert_eq!(p.phase, Condensate::Cloud);
        assert!((p.floor - 750.0).abs() < 1e-10);
        assert!(p.centre[1] + p.radii[1] <= 1800.0 + 1e-10);
        assert!((0.0..=1.0).contains(&p.concentration));
    }
    source.sample_into(&after, &mut field);
    assert_eq!(source.frame(&after), field);
    warm.sample_into(&after, &mut field);
    assert_eq!(warm.frame(&after), field);
}

#[test]
fn turning_over_twice_as_fast_preserves_the_thermal_cycle_and_tracks_the_air() {
    let pool = ColdPool {
        direction: [-3.0, 4.0],
        ..POOL
    };
    let line = Front::new(31, AIR, pool).unwrap();
    let slow = line.clone().with_mixed_layer(2000.0, 0.001).unwrap();
    let fast = line.with_mixed_layer(2000.0, 0.008).unwrap();
    let mut blown = State::new(
        Parameters {
            wind: [7.0, -3.0],
            ..state(0.0).parameters()
        },
        2.0,
        0,
    )
    .unwrap();
    blown.step(1, 240.0).unwrap();
    let a = slow.frame(&blown);
    let b = fast.frame(&state(120.0));
    let low = a.mixed_layer().unwrap();
    let high = b.mixed_layer().unwrap();
    assert!((low.rise() - high.rise()).abs() < 1e-8);
    assert_eq!(low.parcels().len(), high.parcels().len());
    for (x, y) in low.parcels().iter().zip(high.parcels()) {
        assert!((x.concentration - y.concentration).abs() < 1e-10);
        assert!((x.centre[1] - y.centre[1]).abs() < 1e-8);
    }
    for (j, i) in [0, 2].into_iter().enumerate() {
        let drift = blown.travel()[j] + 240.0 * AIR.shear[j] * 1375.0 / AIR.cap;
        assert!((low.origin()[i] - pool.origin[i] - drift).abs() < 1e-8);
    }
    assert_ne!(low.origin(), a.origin());
}

#[test]
fn shallow_cloud_is_continuous_across_a_repeating_region_in_world_space() {
    use thrum_cloud_model::MixedLayer;
    let line = Front::new(39, AIR, POOL)
        .unwrap()
        .with_mixed_layer(2000.0, 0.004)
        .unwrap();
    let field = line.frame(&state(4600.0));
    let layer = field.mixed_layer().unwrap();
    let [x, y, z] = layer.origin();
    let mut crossed = 0;
    for p in layer.parcels() {
        if p.concentration < 0.18 {
            continue;
        }
        let [u, h, v] = p.centre;
        let point = [x + u, y + h, z + v];
        let value = field.concentrations(point).unwrap();
        assert!(value[0] > 0.0 && value[1] + value[2] == 0.0);
        let shifted = field
            .concentrations([
                point[0] + MixedLayer::PERIOD,
                point[1],
                point[2] - MixedLayer::PERIOD,
            ])
            .unwrap();
        assert!((value[0] - shifted[0]).abs() < 1e-8);
        for j in [0, 2] {
            let d = p.centre[j].min(MixedLayer::PERIOD - p.centre[j]);
            if d < p.radii[j] * 0.75 {
                let mut left = point;
                left[j] = layer.origin()[j] - 0.0001;
                let mut right = left;
                right[j] += 0.0002;
                let a = field.concentrations(left).unwrap()[0];
                let b = field.concentrations(right).unwrap()[0];
                assert!(a > 0.0 && (a - b).abs() < 1e-5);
                crossed += 1;
            }
        }
    }
    assert!(crossed > 0);
}

#[test]
fn faster_overturning_opens_gaps_without_steering_the_high_ice() {
    let source = Front::stratified(33, AIR).unwrap();
    let sample = |buoyancy| {
        let feed = thrum_cloud_model::IceFeed {
            centre: [16400., -4000.],
            radius: 22500.,
            shear: [0.38, 0.08],
            depth: 115.,
            water_path: 19.,
            buoyancy,
        };
        source
            .clone()
            .with_ice_feed(feed)
            .unwrap()
            .frame(&state(900.))
    };
    let [still, weak, strong] = [0., 0.0007, 0.0075].map(sample);
    let [a, b, c] = [&still, &weak, &strong].map(|s| s.cirrus().unwrap());
    assert_eq!(a.origin(), c.origin());
    assert_eq!(a.lag(), c.lag());
    assert_eq!(a.plume().unwrap().centre, c.plume().unwrap().centre);
    assert_eq!(a.optical_depth().to_bits(), c.optical_depth().to_bits());
    let mut fading = 0;
    let mut saturated = 0;
    for ((low, mid), high) in a
        .releases()
        .iter()
        .flatten()
        .zip(b.releases().iter().flatten())
        .zip(c.releases().iter().flatten())
    {
        assert!(low >= mid && mid >= high);
        fading += usize::from(low > high && *high == 0);
        saturated += usize::from(*high > 230);
    }
    assert!(fading > 0 && saturated > 0);
}

#[test]
fn cirrus_ages_along_the_falling_crystals_and_tracks_the_upper_wind() {
    let bare = Front::new(
        73,
        AIR,
        ColdPool {
            direction: [-3.0, 4.0],
            ..POOL
        },
    )
    .unwrap();
    let source = bare.clone().with_cirrus(1600., 0.4).unwrap();
    let mut blown = State::new(
        Parameters {
            wind: [7., -3.],
            ..state(0.).parameters()
        },
        2.,
        0,
    )
    .unwrap();
    blown.step(1, 1000.).unwrap();
    let early = source.frame(&state(0.));
    let later = source.frame(&blown);
    let ice = later.cirrus().unwrap();
    let head = early.cirrus().unwrap();
    // Turning off background ice must leave the storm anvil's
    // motion intact, including the wind integrated by the clock.
    assert_eq!(later.outflow_origin(), ice.origin());
    assert_eq!(bare.frame(&blown).outflow_origin(), ice.origin());
    // In a quarter transit (1000 seconds, 400 m down), the
    // earlier channel must describe the very same releases.
    assert!(head.releases().iter().any(|a| a[0] != a[1]));
    for (a, b) in head.releases().iter().zip(ice.releases()) {
        assert_eq!(a[..3], b[1..]);
    }
    for (axis, component) in [0, 2].into_iter().enumerate() {
        let travel = blown.travel()[axis] + 1000. * AIR.shear[axis];
        assert!((ice.origin()[component] - head.origin()[component] - travel).abs() < 1e-8);
    }
    assert_eq!(later, source.frame(&blown));
}

#[test]
fn high_ice_queries_follow_a_quadratic_trail_and_wrap() {
    use thrum_cloud_model::Cirrus;
    let line = Front::new(13, AIR, POOL)
        .unwrap()
        .with_cirrus(1600., 0.5)
        .unwrap();
    let field = line.frame(&state(6100.));
    assert_eq!(field.parcels(), []);
    let ice = field.cirrus().unwrap();
    for (lag, velocity) in ice.lag().into_iter().zip(AIR.shear) {
        assert!((lag - velocity * 1600. * 2000. / AIR.cap).abs() < 1e-8);
    }
    let size = f64::from(Cirrus::SIDE);
    assert_eq!(ice.period(), Cirrus::PERIOD);
    let step = Cirrus::PERIOD / size;
    let [x, y, z] = ice.origin();
    let [dx, dz] = ice.lag();
    let mut occupied = 0;
    for (index, row) in ice.releases().iter().enumerate().step_by(7) {
        let id = u32::try_from(index).unwrap();
        let px = x + (f64::from(id % Cirrus::SIDE) + 0.5) * step;
        let pz = z + (f64::from(id / Cirrus::SIDE) + 0.5) * step;
        for (f, &amount) in [0.125, 0.375, 0.625, 0.875].into_iter().zip(row) {
            let at = [px - dx * f * f, y - ice.depth() * f, pz - dz * f * f];
            let expected = 4. * f * (1. - f) * f64::from(amount) / 255.;
            occupied += usize::from(amount > 0);
            let even = field.concentrations(at).unwrap()[1];
            let other = field
                .concentrations([at[0] - Cirrus::PERIOD, at[1], at[2] + Cirrus::PERIOD])
                .unwrap()[1];
            assert!((even - expected).abs() < 1e-8 && (other - expected).abs() < 1e-8);
        }
    }
    assert!(occupied > 20);
    for altitude in [y + 0.01, y, y - ice.depth(), y - ice.depth() - 0.01] {
        assert!(field.concentrations([x, altitude, z]).unwrap()[1].abs() < f64::EPSILON);
    }
}

#[test]
fn cirrus_respects_its_inputs_and_resets_the_frame() {
    let line = Front::new(31, AIR, POOL).unwrap();
    for (depth, tau) in [
        (0., 1.),
        (4000., 0.2),
        (f64::NAN, 0.2),
        (1400., 1.2),
        (1400., -0.1),
        (1400., f64::NAN),
    ] {
        assert!(line.clone().with_cirrus(depth, tau).is_err());
    }
    let source = line.clone().with_cirrus(1500., 0.25).unwrap();
    let clear = State::new(
        Parameters {
            coverage: 0.,
            ..state(0.).parameters()
        },
        2.,
        0,
    )
    .unwrap();
    let mut frame = source.frame(&state(500.));
    let layer = frame.cirrus().unwrap();
    assert!(layer.optical_depth() > 0. && layer.optical_depth() <= 0.25);
    let half = State::new(
        Parameters {
            coverage: 0.5,
            ..state(0.).parameters()
        },
        2.,
        0,
    )
    .unwrap()
    .with_initial_time(500.)
    .unwrap();
    let reduced = source.frame(&half);
    let reduced = reduced.cirrus().unwrap();
    assert_eq!(layer.origin(), reduced.origin());
    assert!(layer.releases().iter().flatten().any(|&a| a > 128));
    for (a, b) in layer
        .releases()
        .iter()
        .flatten()
        .zip(reduced.releases().iter().flatten())
    {
        assert!(b <= a && *b <= 128);
    }
    source.sample_into(&clear, &mut frame);
    assert!(frame.cirrus().is_none());
    source.sample_into(&state(500.), &mut frame);
    assert_eq!(frame, source.frame(&state(500.)));
    line.sample_into(&state(500.), &mut frame);
    assert_eq!(frame, line.frame(&state(500.)));
    let warm = Sounding {
        lapse_rate: 1.0,
        ..AIR
    };
    let air = Front::new(31, warm, POOL)
        .unwrap()
        .with_cirrus(1500., 0.25)
        .unwrap();
    assert!(air.frame(&state(0.)).cirrus().is_none());
}

#[test]
fn older_fall_streaks_are_first_to_clear_at_the_dry_edge() {
    use thrum_cloud_model::IceFeed;
    let sample = |distance| {
        let surface = IceFeed {
            centre: [distance, 0.],
            radius: 24_000.,
            depth: 1600.,
            water_path: 15.,
            shear: [0.; 2],
            buoyancy: 0.,
        };
        Front::stratified(33, AIR)
            .unwrap()
            .with_ice_feed(surface)
            .unwrap()
            .frame(&state(0.))
    };
    let centre = sample(0.);
    let outer = sample(12_000.);
    let dry = sample(24_000.);
    // At the exact centre of the first release texel the measured
    // strength, after the known dry loss, must equal one stored age.
    let ice = centre.cirrus().unwrap();
    assert_eq!(ice.period(), 48_000.);
    let half = 0.5 * ice.period() / f64::from(thrum_cloud_model::Cirrus::SIDE);
    let deficit = 2. * (half / 24_000.).powi(2);
    let mut survived = 0;
    for (i, age) in [0.125, 0.375, 0.625, 0.875].into_iter().enumerate() {
        let p = [half, AIR.cap - 1600. * age, half];
        let raw = f64::from(ice.releases()[0][i]) / 255.;
        let expected = 4. * age * (1. - age) * (raw - deficit - age * deficit).max(0.);
        assert!((centre.constituents(p).unwrap().1 - expected).abs() < 1e-10);
        let point = [0., AIR.cap - 1600. * age, 0.];
        let value = |f: &thrum_cloud_model::FrontFrame| f.constituents(point).unwrap().1;
        let release = value(&centre);
        // One quarter less available at release. The same deficit
        // keeps consuming projected area for as long as crystals fall.
        let loss = 0.25 * (1. + age) * (4. * age * (1. - age));
        let expected = (release - loss).max(0.);
        assert!((value(&outer) - expected).abs() < 1e-10);
        assert_eq!(value(&dry), 0.);
        survived += usize::from(expected > 0.);
    }
    assert!(survived > 0);
}

#[test]
fn the_sheared_ice_trail_integrates_dry_air_along_the_fall() {
    // At 0.4 m/s this layer takes 4000 s to cross. Relative to the
    // middle wind the velocity at fall fraction t is (0.5 - t) * shear.
    let sample = |centre| {
        Front::stratified(33, AIR)
            .unwrap()
            .with_ice_feed(thrum_cloud_model::IceFeed {
                centre,
                radius: 24_000.,
                depth: 1600.,
                water_path: 15.,
                shear: [8., -6.],
                buoyancy: 0.,
            })
            .unwrap()
            .frame(&state(0.))
    };
    let core = sample([0.; 2]);
    let ice = core.cirrus().unwrap();
    let side = thrum_cloud_model::Cirrus::SIDE;
    let spacing = ice.period() / f64::from(side);
    let age = 0.875;
    let (index, deposit) = (0_u32..)
        .zip(ice.releases())
        .max_by_key(|(_, a)| a[3])
        .unwrap();
    let head = [index % side, index / side].map(|i| (f64::from(i) + 0.5) * spacing);
    let release = f64::from(deposit[3]) / 255.0;
    let point = [
        head[0] - 16000. * age * age,
        AIR.cap - 1600. * age,
        head[1] + 12000. * age * age,
    ];

    let compare = |x: f64, z: f64| {
        // Hold the exact release site on the lattice. Move the moist core
        // so the crystal starts on either side of it with the same supply.
        let field = sample([head[0] - 16000. * age - x, head[1] + 12000. * age - z]);
        let actual = field.constituents(point).unwrap().1;
        let dt = age / 2048.;
        let mut loss = 0.;
        let mut position = [x, z];
        let deficit = |[u, v]: [f64; 2]| (u * u + v * v) / (24000. * 24000.);
        for step in 0..2048 {
            let at = (f64::from(step) + 0.5) * dt;
            let drift = (0.5 - at) * dt * 4000.;
            let next = [position[0] + 8. * drift, position[1] - 6. * drift];
            loss += 0.5 * dt * (deficit(position) + deficit(next));
            position = next;
        }
        let remaining = (release - deficit([x, z]) - loss).max(0.);
        let expected = 4. * age * (1. - age) * remaining;
        assert!((actual - expected).abs() < 1e-7, "{actual} vs {expected}");
        actual
    };
    let towards = compare(-7200., 5400.);
    let away = compare(7200., -5400.);
    assert!(towards > away && away > 0.);
    assert_eq!(compare(24000., 0.), 0.);
}

#[test]
fn layer_profiles_reject_bad_bounds_and_do_not_create_water_in_dry_or_warm_air() {
    use thrum_cloud_model::{ElevatedLayer, IceFeed};
    let unit = Front::stratified(33, AIR).unwrap();
    let layer = ElevatedLayer {
        altitude: 3000.,
        depth: 790.,
        deficit: 2.,
        buoyancy: 0.004,
        wind: [-4., 5.],
    };
    let patch = IceFeed {
        centre: [0.; 2],
        radius: 23000.,
        depth: 1500.,
        water_path: 10.,
        shear: [3., -4.],
        buoyancy: 0.,
    };
    for bad in [
        ElevatedLayer {
            altitude: 9800.,
            ..layer
        },
        ElevatedLayer {
            deficit: -1.,
            ..layer
        },
        ElevatedLayer {
            wind: [f64::INFINITY, 1.],
            ..layer
        },
        ElevatedLayer {
            depth: f64::NAN,
            ..layer
        },
    ] {
        assert!(unit.clone().with_elevated_layer(bad).is_err());
    }
    for bad in [
        IceFeed {
            centre: [0., f64::NAN],
            ..patch
        },
        IceFeed {
            shear: [100., 0.],
            ..patch
        },
        IceFeed {
            water_path: 25.,
            ..patch
        },
        IceFeed {
            radius: 0.,
            ..patch
        },
        IceFeed {
            buoyancy: -1.,
            ..patch
        },
    ] {
        assert!(unit.clone().with_ice_feed(bad).is_err());
    }
    assert!(
        Front::new(33, AIR, POOL)
            .unwrap()
            .with_ice_feed(patch)
            .is_err()
    );
    let wet = unit
        .clone()
        .with_ice_feed(patch)
        .unwrap()
        .with_elevated_layer(layer)
        .unwrap();
    let mut sample = wet.frame(&state(90.));
    assert!(
        sample.parcels().is_empty() && sample.cirrus().is_some() && sample.mixed_layer().is_some()
    );
    let dry = Front::stratified(
        33,
        Sounding {
            cap: 4000.,
            lapse_rate: 5.,
            ..AIR
        },
    )
    .unwrap()
    .with_ice_feed(patch)
    .unwrap()
    .with_elevated_layer(ElevatedLayer {
        deficit: 8.,
        ..layer
    })
    .unwrap();
    dry.sample_into(&state(90.), &mut sample);
    assert!(sample.cirrus().is_none() && sample.mixed_layer().is_none());
    assert_eq!(sample.concentrations([0., 3500., 0.]).unwrap(), [0.; 3]);
    assert_eq!(sample, dry.frame(&state(90.)));
}

#[test]
fn closing_requires_relative_ascent_and_a_valid_moist_layer() {
    use thrum_cloud_model::Overrun;
    let wedge = Overrun {
        normal: [1., 0.],
        offset: -80000.,
        speed: 12.,
        slope: 0.007,
        ceiling: 3900.,
        below: 1.0,
    };
    let column = Front::stratified(6, AIR).unwrap();
    let weather = |wind: f64| {
        State::new(
            Parameters {
                coverage: 1.,
                wind: [wind, 0.],
                kind: 1.,
                time_scale: 1.,
                tower: None,
            },
            2.,
            0,
        )
        .unwrap()
    };
    for bad in [
        Overrun {
            normal: [1., 1.],
            ..wedge
        },
        Overrun {
            offset: f64::NAN,
            ..wedge
        },
        Overrun {
            speed: -1.,
            ..wedge
        },
        Overrun {
            slope: 0.1,
            ..wedge
        },
        Overrun {
            below: -1.,
            ..wedge
        },
        Overrun {
            ceiling: AIR.cap + 1.,
            ..wedge
        },
    ] {
        assert!(column.clone().with_overrun(bad).is_err());
    }
    assert!(
        Front::new(6, AIR, POOL)
            .unwrap()
            .with_overrun(wedge)
            .is_err()
    );
    let wet = column.clone().with_overrun(wedge).unwrap();
    let mut f = wet.frame(&weather(23.));
    let eye = [0., 2100., 0.];
    assert!(f.concentrations(eye).unwrap()[0] > 0.3);
    let extent = f.deck().unwrap().width() * 0.5;
    for x in [-extent, extent, 1e15] {
        assert_eq!(f.concentrations([x, 2100., 0.]).unwrap(), [0.; 3]);
    }
    for wind in [11., 12.] {
        wet.sample_into(&weather(wind), &mut f);
        assert!(
            f.deck()
                .unwrap()
                .columns()
                .iter()
                .all(|c| c[2] == 0. && c[3] == 0.)
        );
    }
    let flat = column
        .clone()
        .with_overrun(Overrun { slope: 0., ..wedge })
        .unwrap();
    flat.sample_into(&weather(23.), &mut f);
    assert_eq!(f.concentrations(eye).unwrap(), [0.; 3]);
    column.sample_into(&weather(23.), &mut f);
    assert_eq!(column.frame(&weather(23.)), f);
}

#[test]
fn a_surface_layer_validates_its_heat_budget_and_stays_out_of_the_cold_pool() {
    use thrum_cloud_model::{Inversion, Marine};
    let unit = Front::stratified(33, AIR).unwrap();
    let fog = Inversion {
        depth: 39.,
        cooling: 0.4,
        heat: 60.,
        sunrise: 240.,
    };
    let sea = Marine {
        depth: 960.,
        heat: 71.,
        contrast: 150.,
        inland: [1., 0.],
        coast: -47.,
        shear: 5.,
    };
    for bad in [
        Inversion { depth: -1., ..fog },
        Inversion {
            heat: f64::INFINITY,
            ..fog
        },
        Inversion {
            sunrise: f64::NAN,
            ..fog
        },
        Inversion { cooling: 9., ..fog },
    ] {
        assert!(unit.clone().with_inversion(bad).is_err());
    }
    for bad in [
        Marine { depth: 0., ..sea },
        Marine {
            inland: [0.; 2],
            ..sea
        },
        Marine { heat: -1., ..sea },
        Marine {
            contrast: f64::NAN,
            ..sea
        },
        Marine { shear: 41., ..sea },
    ] {
        assert!(unit.clone().with_marine_layer(bad).is_err());
    }
    assert!(
        Front::isolated(33, AIR, POOL)
            .unwrap()
            .with_inversion(fog)
            .is_err()
    );
    assert!(
        Front::new(33, AIR, POOL)
            .unwrap()
            .with_marine_layer(sea)
            .is_err()
    );
    let mut sample = unit
        .clone()
        .with_marine_layer(sea)
        .unwrap()
        .frame(&state(450.));
    let bank = unit.with_inversion(fog).unwrap();
    bank.sample_into(&state(450.), &mut sample);
    assert_eq!(sample, bank.frame(&state(450.)));
    assert_eq!(sample.deck().unwrap().depth_scale(), fog.depth);
}

#[test]
fn the_wave_requires_a_moist_stable_layer_and_a_finite_barrier() {
    use thrum_cloud_model::Ridge;
    let ridge = Ridge {
        summit: [0., 0.],
        across: [1., 0.],
        elevation: 560.,
        height: 1240.,
        width: 1000.,
        length: 6000.,
        level: 3200.,
        supply: 17000.,
    };
    let air = Sounding {
        dew_point: 24.,
        lapse_rate: 4.2,
        ..AIR
    };
    let unit = Front::stratified(33, air).unwrap();
    for bad in [
        Ridge {
            across: [0., 0.],
            ..ridge
        },
        Ridge {
            summit: [0., f64::NAN],
            ..ridge
        },
        Ridge {
            height: 0.,
            ..ridge
        },
        Ridge {
            width: f64::INFINITY,
            ..ridge
        },
        Ridge {
            elevation: -10.,
            ..ridge
        },
        Ridge {
            length: 0.,
            ..ridge
        },
        Ridge {
            level: 9000.,
            ..ridge
        },
        Ridge {
            supply: 0.,
            ..ridge
        },
    ] {
        assert!(unit.clone().with_ridge(bad).is_err());
    }
    assert!(
        Front::new(33, air, POOL)
            .unwrap()
            .with_ridge(ridge)
            .is_err()
    );
    let flow = |u| {
        State::new(
            Parameters {
                coverage: 1.,
                wind: [u, 0.],
                kind: 1.,
                time_scale: 1.,
                tower: None,
            },
            2.,
            0,
        )
        .unwrap()
    };
    let source = unit.clone().with_ridge(ridge).unwrap();
    assert_eq!(source.deck_layers(), 2);
    let layer = thrum_cloud_model::RidgeLayer {
        level: 4100.,
        deficit: 0.5,
    };
    assert!(unit.clone().with_upper_ridge_layer(layer).is_err());
    for bad in [
        thrum_cloud_model::RidgeLayer {
            level: ridge.level,
            ..layer
        },
        thrum_cloud_model::RidgeLayer {
            level: 2. * ridge.level,
            ..layer
        },
        thrum_cloud_model::RidgeLayer {
            level: f64::NAN,
            ..layer
        },
        thrum_cloud_model::RidgeLayer {
            deficit: -1.,
            ..layer
        },
        thrum_cloud_model::RidgeLayer {
            deficit: f64::INFINITY,
            ..layer
        },
    ] {
        assert!(source.clone().with_upper_ridge_layer(bad).is_err());
    }
    let stacked = source.clone().with_upper_ridge_layer(layer).unwrap();
    assert_eq!(stacked.deck_layers(), 3);
    let mut f = source.frame(&flow(-16.));
    let wet = |x: &thrum_cloud_model::FrontFrame| {
        x.deck()
            .unwrap()
            .columns()
            .as_chunks::<{ thrum_cloud_model::Deck::SIDE.pow(2) }>()
            .0
            .iter()
            .filter(|grid| grid.iter().any(|c| c[2] > 0.2))
            .count()
    };
    assert_eq!(wet(&f), 2);
    stacked.sample_into(&flow(-16.), &mut f);
    assert_eq!(wet(&f), 3);
    assert_eq!(stacked.frame(&flow(-16.)), f);
    source.sample_into(&flow(-16.), &mut f);
    assert_eq!(source.frame(&flow(-16.)), f);
    source.sample_into(&state(0.), &mut f);
    assert_eq!(wet(&f), 0);
    unit.sample_into(&state(0.), &mut f);
    assert!(f.deck().is_none());
}

#[test]
fn the_warm_conveyor_continues_well_offshore_without_extending_the_cold_sector() {
    use thrum_cloud_model::{Deck, Overrun};
    let unit = Front::stratified(6, AIR)
        .unwrap()
        .with_overrun(Overrun {
            normal: [1., 0.],
            offset: 0.,
            speed: 10.,
            slope: 0.025,
            ceiling: 3900.,
            below: 0.5,
        })
        .unwrap();
    let weather = State::new(
        Parameters {
            wind: [24., 0.],
            coverage: 1.,
            kind: 1.,
            time_scale: 1.,
            tower: None,
        },
        2.,
        0,
    )
    .unwrap();
    let frame = unit.frame(&weather);
    let deck = frame.deck().unwrap();
    assert_eq!(deck.columns().len(), Deck::SIDE * Deck::SIDE);
    assert_eq!(deck.linear_radius(), 48_000.);
    let point = |x| frame.concentrations([x, 2100., 0.]).unwrap()[0];
    assert!(point(-150_000.) > 0.3);
    assert_eq!(point(150_000.), 0.);
    assert_eq!(point(0.5 * deck.width()), 0.);
    // The local contact, including the first derivative, must be
    // continuous where spacing starts to increase.
    let hinge = -0.5 * deck.linear_radius();
    let near = point(hinge + 0.1) - point(hinge);
    let far = point(hinge) - point(hinge - 0.1);
    assert!((near - far).abs() < 1e-8);
}
