use super::{K, MistSurface, Mix, moisture};
use crate::{Affinity, Error, Fog, Ground, GroundProfile, Parameters, Sounding, State};

pub(super) fn layer() -> Ground {
    Ground::new(
        GroundProfile {
            shore_margin: 2.,
            calm: [1., 5.],
            twilight: [-5., 8.],
            cooling_seconds: 2700.,
            warming_seconds: 840.,
        },
        vec![Fog {
            liquid_water: 0.0006,
            droplet_radius: 6e-6,
            depth: 4.3,
            softness: 0.8,
            depression: 0.,
            pooling: 0.,
            drifting: false,
            affinity: Affinity::Any,
            centre: [0.; 2],
            radius: [40.; 2],
            noise: 1.,
            noise_scale: 5.,
            radiative: true,
        }],
    )
    .unwrap()
    .with_rolling_mist(0.)
    .unwrap()
}

pub(super) fn inflow(temperature: f64, dew_point: f64) -> Sounding {
    Sounding {
        temperature,
        dew_point,
        lapse_rate: 7.,
        cap: 1900.,
        shear: [1., 3.],
    }
}

pub(super) fn breeze(speed: f64, cover: f64) -> State {
    State::new(
        Parameters {
            coverage: cover,
            kind: 0.,
            wind: [speed, 0.],
            time_scale: 1.,
            tower: None,
        },
        2.,
        0,
    )
    .unwrap()
}

fn measure(state: &State) -> f64 {
    state.ground().surface_air(0).unwrap().liquid_water
}

#[test]
fn condensation_and_evaporation_return_the_missing_vapour_and_latent_heat() {
    // At fixed pressure the two reservoirs remain linear, while the
    // saturation curve is not. Mixing saturated parcels can create mist.
    let warm = Mix::new(23., 23.);
    let cold = Mix::new(2., 2.);
    let blend = cold.toward(warm, 0.15);
    let mist = blend.adjust();
    let liquid = mist.liquid_water / moisture::dry_density(mist.temperature, mist.vapour);
    assert!(liquid > 0.0003 && mist.temperature > blend.dry);
    assert!((liquid + mist.vapour - blend.total).abs() < 1e-14);
    assert!((mist.temperature + K * mist.vapour - (blend.dry + K * blend.total)).abs() < 1e-12);
    assert!((mist.vapour - moisture::saturated_ratio(mist.temperature)).abs() < 1e-11);
    let diluted = blend.toward(Mix::new(20., 4.), 0.5);
    let clear = diluted.adjust();
    assert_eq!(clear.liquid_water, 0.);
    assert_eq!(clear.vapour, diluted.total);
    assert_eq!(clear.temperature, diluted.dry);
}

#[test]
fn steam_forms_from_a_warm_surface_and_drifts_away_under_drier_air() {
    let ground = layer();
    let run = |t, fetch, dt, count| {
        let mut state = breeze(1.1, 0.);
        state
            .ground_mut()
            .set_surface_air(&ground, 0, inflow(3., 2.85), MistSurface::Water(t), fetch)
            .unwrap();
        assert_eq!(measure(&state), 0.);
        for i in 1..=count {
            state.step_day(i, dt, 18., &ground).unwrap();
        }
        state
    };
    let mut steam = run(22., 71., 1. / 60., 7200);
    let warm = measure(&steam);
    assert!((0.0002..0.0004).contains(&warm));
    assert!(steam.ground().surface_air(0).unwrap().sensible_flux > 25.);
    assert_eq!(measure(&run(3., 71., 1., 120)), 0.);
    assert!(measure(&run(22., 8., 1., 120)) < warm * 0.3);
    let spinup = run(22., 71., 120., 1);
    assert!((measure(&spinup) - warm).abs() < 1e-12);
    assert!(ground.turnover(0, &steam) > ground.turnover(0, &run(3., 71., 1., 120)));
    let dry = inflow(12., 0.);
    steam
        .ground_mut()
        .set_surface_air(&ground, 0, dry, MistSurface::Water(22.), 71.)
        .unwrap();
    // A changed sounding cannot instantaneously clear the whole lake.
    assert_eq!(warm, measure(&steam));
    steam.step_day(7201, 1., 18., &ground).unwrap();
    assert!(measure(&steam) > 0. && measure(&steam) < warm);
    steam.step_day(7202, 120., 18., &ground).unwrap();
    assert_eq!(measure(&steam), 0.);
    assert_eq!(steam.ground().amount(0, true), 0.);
}

#[test]
fn the_cold_pool_needs_a_clear_calm_night_and_evaporates_after_sunrise() {
    let ground = layer();
    let overnight = |wind, cover| {
        let mut state = breeze(wind, cover);
        state
            .ground_mut()
            .set_surface_air(&ground, 0, inflow(9., 8.4), MistSurface::Ground(5.), 1600.)
            .unwrap();
        for i in 1..=360 {
            state.step_day(i, 60., -12., &ground).unwrap();
        }
        state
    };
    let mut cold = overnight(0.65, 0.);
    assert!(measure(&cold) > 0.00025);
    assert!(cold.ground().surface_air(0).unwrap().sensible_flux < 0.);
    assert_eq!(measure(&overnight(6., 0.)), 0.);
    assert_eq!(measure(&overnight(0.65, 1.)), 0.);
    let before = measure(&cold);
    cold.step_day(361, 30., 25., &ground).unwrap();
    assert!(measure(&cold) > before * 0.9);
    for i in 362..=480 {
        cold.step_day(i, 30., 25., &ground).unwrap();
    }
    assert_eq!(measure(&cold), 0.);
}

#[test]
fn a_long_night_and_morning_keep_the_same_energy_and_condensate_at_different_step_sizes() {
    let ground = layer();
    let run = |n: u32| {
        let mut state = breeze(0.7, 0.);
        state
            .ground_mut()
            .set_surface_air(&ground, 0, inflow(9., 8.4), MistSurface::Ground(6.), 1300.)
            .unwrap();
        let mut readings = Vec::new();
        for (dt, sun) in [(7200., -15.), (1400., 14.), (3600., 30.)] {
            for _ in 0..n {
                state
                    .step_day(state.tick() + 1, dt / f64::from(n), sun, &ground)
                    .unwrap();
            }
            readings.push(state.ground().surface_air(0).unwrap());
        }
        readings
    };
    let long = run(1);
    assert!(long[0].liquid_water > 0.00015);
    assert!(long[1].liquid_water > 0. && long[1].liquid_water < long[0].liquid_water);
    assert_eq!(long[2].liquid_water, 0.);
    for (a, b) in long.into_iter().zip(run(3600)) {
        assert!((a.temperature - b.temperature).abs() < 1e-8, "{a:?} {b:?}");
        assert!((a.liquid_water - b.liquid_water).abs() < 1e-12);
    }
    let limit = super::Cooling {
        initial: 0.,
        target: 1.,
        response: 500.,
    };
    let exact = 0.5 * (1. - 2. * (-1_f64).exp());
    for r in [0.002, 0.002 + 1e-14, 0.002 - 1e-14] {
        assert!((limit.transfer(500., 0.001, r) - exact).abs() < 1e-10);
    }
}

#[test]
fn the_shear_keeps_its_history_when_the_wind_veers_and_the_view_changes() {
    let ground = layer();
    let mut steam = breeze(1.1, 0.);
    steam
        .ground_mut()
        .set_surface_air(&ground, 0, inflow(3., 2.85), MistSurface::Water(22.), 71.)
        .unwrap();
    steam.step_day(1, 180., 18., &ground).unwrap();
    let parcel = steam.ground().surface_air(0).unwrap();
    assert!(parcel.shear[0] > 1. && parcel.shear[1] == 0.);
    assert!(parcel.convective > 0.5 && parcel.convective < 1.);
    let mut covered = steam.clone();
    covered.ground_mut().set_radiative_day(false);
    assert!(covered.ground().surface_air(0).is_none());
    assert_eq!(covered.ground().amount(0, true), 0.);
    assert!(ground.turnover(0, &covered) < ground.turnover(0, &steam));
    for sky in [&mut steam, &mut covered] {
        sky.set_target(Parameters {
            wind: [0., 4.],
            ..sky.parameters()
        })
        .unwrap();
        sky.step_day(2, 0.25, 18., &ground).unwrap();
    }
    let turn = steam.ground().surface_air(0).unwrap();
    assert!(turn.shear[0] > 0.9 * parcel.shear[0] && turn.shear[0] < parcel.shear[0]);
    assert!(turn.shear[1] > 0.);
    assert!(turn.convective < parcel.convective);
    covered.ground_mut().set_radiative_day(true);
    assert_eq!(covered.ground(), steam.ground());
    steam.step_day(3, 180., 18., &ground).unwrap();
    let swept = steam.ground().surface_air(0).unwrap();
    assert!(swept.shear[0] < 0.01 && swept.shear[1] > 1.);
    assert!(swept.convective < turn.convective);
}

#[test]
fn a_rejected_exchange_preserves_the_parcel_and_the_committed_tick() {
    let mut ground = layer();
    ground.rows[0].affinity = Affinity::Water;
    let mut state = breeze(1., 0.25);
    let water = MistSurface::Water(19.);
    let incoming = inflow(3., 3.);
    state
        .ground_mut()
        .set_surface_air(&ground, 0, incoming, water, 80.)
        .unwrap();
    state.step_day(1, 120., 15., &ground).unwrap();
    let before = state.clone();
    for (row, air, source, fetch) in [
        (1, incoming, water, 80.),
        (0, incoming, MistSurface::Ground(0.), 80.),
        (0, incoming, MistSurface::Water(f64::NAN), 80.),
        (0, inflow(3., 4.), water, 80.),
        (0, incoming, water, 0.),
    ] {
        assert_eq!(
            state
                .ground_mut()
                .set_surface_air(&ground, row, air, source, fetch),
            Err(Error::Invalid)
        );
        assert_eq!(state.ground(), before.ground());
    }
    assert_eq!(state.step_day(2, 1., 95., &ground), Err(Error::Invalid));
    assert_eq!(state.tick(), before.tick());
    assert_eq!(state.ground(), before.ground());
}

#[test]
fn rising_mist_spreads_the_same_water_over_a_deeper_layer() {
    let ground = layer();
    let mut steam = breeze(1.1, 0.);
    steam
        .ground_mut()
        .set_surface_air(&ground, 0, inflow(3., 2.85), MistSurface::Water(22.), 71.)
        .unwrap();
    assert_eq!(steam.ground().envelope(0, true), [0.; 2]);
    for tick in 1..=48 {
        steam.step_day(tick, 5., 18., &ground).unwrap();
        let supply = measure(&steam) / ground.rows()[0].liquid_water;
        let [depth, peak] = steam.ground().envelope(0, true);
        assert!(depth > peak && depth <= 1. && peak > 0.);
        assert!((depth * peak - supply).abs() < 1e-14);
    }
    steam.ground_mut().set_radiative_day(false);
    assert_eq!(steam.ground().envelope(0, true), [0.; 2]);
}

#[test]
fn a_wake_evaporates_more_liquid_in_drier_air() {
    let local = Mix::new(21., 21.).toward(Mix::new(3., 2.85), 0.9);
    let warm = local.adjust();
    assert!(warm.liquid_water > 0.);
    let mut dry = warm;
    let mut damp = warm;
    for (sample, incoming) in [
        (&mut damp, Mix::new(3., 2.85)),
        (&mut dry, Mix::new(8., 1.)),
    ] {
        sample.entrainment(local, incoming);
        assert_eq!(sample.retained(0.), 1.);
        assert_eq!(sample.retained(sample.clearing_fraction), 0.);
        for step in 1..100 {
            let fraction = f64::from(step) / 100.;
            let after = local.toward(incoming, fraction).adjust();
            let expected = (after.liquid_water / warm.liquid_water).min(1.);
            assert!((sample.retained(fraction) - expected).abs() < 0.002);
        }
    }
    assert!(dry.clearing_fraction < damp.clearing_fraction);
    assert!(dry.retained(0.35) < damp.retained(0.35));
}

#[test]
fn cloud_and_sun_change_the_heat_budget_before_the_air_clears() {
    use crate::GroundRadiation;
    let ground = layer();
    let air = inflow(9., 8.4);
    let initial = || {
        let mut state = breeze(0.65, 0.);
        state
            .ground_mut()
            .set_surface_air(&ground, 0, air, MistSurface::Ground(5.), 1600.)
            .unwrap();
        state
    };
    let night = GroundRadiation::low_cloud(air, 400., 0., 0.).unwrap();
    let overcast = GroundRadiation::low_cloud(air, 400., 1., 0.).unwrap();
    let mut cold = initial();
    let mut covered = initial();
    cold.advance_ground_radiation(&ground, 21600., night)
        .unwrap();
    covered
        .advance_ground_radiation(&ground, 21600., overcast)
        .unwrap();
    assert!(cold.ground().cooling() > 0.99);
    assert!(covered.ground().cooling() < 0.3);
    assert!(measure(&cold) > 0.00025);
    assert!(measure(&covered) < measure(&cold) * 0.1);
    let sun = GroundRadiation {
        absorbed_sun: 2. * night.clear_loss,
        ..night
    };
    let shade = GroundRadiation {
        absorbed_sun: 0.5 * night.clear_loss,
        ..night
    };
    let mut lit = cold.clone();
    lit.advance_ground_radiation(&ground, 620., sun).unwrap();
    assert_eq!(lit.ground().cooling(), 0.);
    assert!(measure(&lit) > 0., "the air takes time to warm");
    let mut dim = cold.clone();
    dim.advance_ground_radiation(&ground, 620., shade).unwrap();
    assert!(dim.ground().cooling() > 0.5);
    assert!(measure(&dim) > measure(&lit));
    // At this irradiance the target is exactly -1. Cross zero
    // inside a two-second interval, then rejoin the long step.
    let before = 840. * cold.ground().cooling().ln_1p() - 1.;
    for hz in [30_u32, 60, 120] {
        let mut stepped = cold.clone();
        stepped
            .advance_ground_radiation(&ground, before, sun)
            .unwrap();
        for _ in 0..2 * hz {
            stepped
                .advance_ground_radiation(&ground, 1. / f64::from(hz), sun)
                .unwrap();
        }
        stepped
            .advance_ground_radiation(&ground, 618. - before, sun)
            .unwrap();
        assert!((measure(&stepped) - measure(&lit)).abs() < 1e-10);
        let temperature = |s: &State| s.ground().surface_air(0).unwrap().temperature;
        assert!((temperature(&stepped) - temperature(&lit)).abs() < 1e-8);
    }
    lit.advance_ground_radiation(&ground, 3600., sun).unwrap();
    assert_eq!(measure(&lit), 0.);
}

#[test]
fn rejected_radiation_leaves_the_air_and_cold_reservoir_alone() {
    use crate::GroundRadiation;
    let ground = layer();
    let mut state = breeze(0.65, 0.);
    let valid = GroundRadiation {
        clear_loss: 72.,
        sky_loss: 43.,
        absorbed_sun: 0.,
    };
    state
        .advance_ground_radiation(&ground, 600., valid)
        .unwrap();
    let original = state.clone();
    for (dt, bad) in [
        (-1., valid),
        (f64::NAN, valid),
        (
            10.,
            GroundRadiation {
                clear_loss: 0.,
                ..valid
            },
        ),
        (
            10.,
            GroundRadiation {
                sky_loss: f64::NAN,
                ..valid
            },
        ),
        (
            10.,
            GroundRadiation {
                absorbed_sun: -1.,
                ..valid
            },
        ),
    ] {
        assert_eq!(
            state.advance_ground_radiation(&ground, dt, bad),
            Err(Error::Invalid)
        );
        assert_eq!(state, original);
    }
}

#[test]
fn the_shared_inverse_closes_moisture_and_respects_both_sides_of_saturation() {
    // Includes the coldest cooled land, the ice transition and the
    // hottest legal water. Use a separate bracketed solve as reference.
    let mut worst = 0_f64;
    let mut sign_error = 0_f64;
    for i in -800..=900 {
        let dry = f64::from(i) * 0.05;
        let saturation = moisture::saturated_ratio(dry);
        let max = moisture::saturated_ratio(45.);
        for excess in [-1e-6, -1e-10, 0., 1e-11, 1e-7, 1e-5, 0.0004, 0.005, 0.08] {
            let total = (saturation + excess).clamp(0., max);
            let parcel = Mix { dry, total };
            assert_eq!(super::phase::cloudy(parcel), total > saturation);
            let balanced = parcel.adjust();
            let mut lo = 0.;
            let mut hi = ((45. - dry) / K).min(total);
            for _ in 0..52 {
                let at = f64::midpoint(lo, hi);
                if at + moisture::saturated_ratio(dry + K * at) < total {
                    lo = at;
                } else {
                    hi = at;
                }
            }
            worst = worst.max(((total - balanced.vapour) - lo).abs());
            if total <= saturation {
                assert_eq!(balanced.liquid_water, 0.);
            }
        }
        let sat = Mix {
            dry,
            total: saturation,
        };
        sign_error = sign_error.max(super::phase::estimate(sat).0.abs());
    }
    assert!(
        worst < 1e-14 && sign_error < 1e-9,
        "liquid {worst}, threshold {sign_error}"
    );
}
