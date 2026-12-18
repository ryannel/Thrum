//! Frame identity and a shore mask that must never travel with a bank.
use crate::ground_support;
use crate::support;
use thrum_cloud_model::{Affinity, Density};

#[test]
fn air_field_shapes_the_top_without_raising_the_column_bound() {
    let surface = ground_support::flat(0.0);
    let field = support::field(3, 0.0);
    let ground = ground_support::table(vec![ground_support::row()])
        .with_top_variation(20.0)
        .expect("valid top variation")
        .with_noise_rate(32.0)
        .expect("valid evolution rate");
    let mut state = support::state(0.0, 0.0);
    ground_support::controls(&mut state, vec![1.0], 0.0);
    let point = [0.0, 85.0, 0.0];
    let density = |state: &_, fidelity| ground.density(&surface, &field, point, state, fidelity);
    assert_eq!(ground.column(0, &surface, [0.0; 2], 1.0), [0.0, 100.0]);
    // The coarse half-height depression leaves five metres of the soft top above the sample.
    let mean = ground_support::row().extinction() * ground_support::ramp(0.0, 20.0, 5.0);
    assert!((density(&state, Density::Coarse) - mean).abs() < 1e-12);
    let bound = density(&state, Density::Uneroded);
    let first = density(&state, Density::Full);
    state.step(1, 16.0).expect("advance shape clock");
    let later = density(&state, Density::Full);
    assert!((first - later).abs() > 1e-6);
    assert!(first <= bound && later <= bound);
}

#[test]
fn world_factors_stay_at_the_shore_while_banks_travel() {
    let surface = ground_support::shore([0.0; 2]);
    let field = support::field(3, 0.0);
    let mut row = ground_support::row();
    row.centre = [-240.0, 0.0];
    row.radius = [500.0, 500.0];
    row.drifting = true;
    row.affinity = Affinity::Water;
    row.noise = 0.8;
    let ground = ground_support::table(vec![row]);
    let mut zero = support::state(0.0, 0.0);
    ground_support::controls(&mut zero, vec![1.0], 0.0);
    let mut witnessed_wrong_shore = false;
    for travel in [-200.0, 0.0, 200.0, 400.0] {
        let mut moved = zero.clone();
        let mut p = moved.parameters();
        p.wind = [travel / 10.0, 0.0];
        moved.set_target(p).expect("wind");
        moved.step(1, 10.0).expect("travel");
        assert_eq!(moved.travel(), [travel, 0.0]);
        let shifted = ground_support::shore([-travel, 0.0]);
        // Keep weather time identical to isolate travel.
        let mut still = zero.clone();
        still.step(1, 10.0).expect("same time");
        for x in -35..=35 {
            for y in [-5.0, 5.0, 25.0, 70.0, 120.0] {
                let p = [f64::from(x) * 20.0, y, 0.0];
                for fidelity in [Density::Full, Density::Coarse, Density::Uneroded] {
                    let a = ground.density(&surface, &field, p, &moved, fidelity);
                    let b =
                        ground.density(&shifted, &field, [p[0] - travel, y, 0.0], &still, fidelity);
                    assert_eq!(a.to_bits(), b.to_bits(), "travel {travel}, point {p:?}");
                    if p[0] > 40.0 || y < surface.sample([p[0], 0.0])[0] {
                        assert_eq!(a, 0.0);
                    }
                }
                let wrong = ground.density(
                    &surface,
                    &field,
                    [p[0] - travel, y, 0.0],
                    &still,
                    Density::Uneroded,
                );
                witnessed_wrong_shore |=
                    (travel - 200.0).abs() < 1e-12 && p[0] > 40.0 && wrong > 0.0;
            }
        }
        if (travel - 200.0).abs() < 1e-12 {
            assert!(
                ground.density(
                    &surface,
                    &field,
                    [-80.0, 10.0, 0.0],
                    &moved,
                    Density::Uneroded
                ) > 0.0,
                "bank remains on water behind shore"
            );
        }
        row.drifting = false;
        row.affinity = Affinity::Any;
        let held = ground_support::table(vec![row]);
        for x in -20..20 {
            let p = [f64::from(x) * 20.0, 30.0, 0.0];
            assert_eq!(
                held.density(&surface, &field, p, &moved, Density::Uneroded),
                held.density(&surface, &field, p, &still, Density::Uneroded)
            );
        }
    }
    assert!(witnessed_wrong_shore);
    row.affinity = Affinity::Land;
    let land = ground_support::table(vec![row]);
    for x in -30..=0 {
        assert_eq!(
            land.density(
                &surface,
                &field,
                [f64::from(x) * 20.0, 10.0, 0.0],
                &zero,
                Density::Uneroded
            ),
            0.0
        );
    }
}

#[test]
fn the_rolling_layer_is_carried_and_heated_with_the_weather() {
    use thrum_cloud_model::{AirMotion, State};
    let mut row = ground_support::row();
    row.depth = 3.;
    row.softness = 0.4;
    row.noise_scale = 3.55;
    row.noise = 1.;
    let surface = ground_support::flat(0.);
    let field = support::field(11, 0.);
    let ground = |heat| ground_support::table(vec![row]).with_rolling_mist(heat);
    assert!(ground(f64::NAN).is_err());
    let cold = ground(0.).expect("cold");
    let warm = ground(48.).expect("warm");
    let mut base = support::state(0., 0.);
    ground_support::controls(&mut base, vec![0.86], 0.);
    let mut later = base.clone();
    later.step(1, 5.).expect("wait");
    let mut moved = base.clone();
    let mut p = moved.parameters();
    p.wind = [1.5, -0.75];
    moved.set_target(p).expect("wind");
    moved.step(1, 5.).expect("move");
    let mut steady = State::new(p, 10., 0)
        .expect("state")
        .with_steady_history(5.)
        .expect("spin up");
    steady.set_ground(base.ground().clone());
    let mut disturbed = base.clone();
    for i in 1..=90 {
        disturbed.step(i, 1. / 60.).expect("air");
        let x = (i as f64 - 45.) / 12.;
        disturbed
            .stir_air(AirMotion {
                id: 17,
                from: [x - 1. / 12., 0.55, 0.],
                to: [x, 0.55, 0.],
                radius: 0.75,
            })
            .expect("cross");
    }
    let mut control = disturbed.clone();
    control.step(91, 10.).expect("recover");
    let mut dry = disturbed.clone();
    ground_support::controls(&mut dry, vec![0.], 1.);
    let weather = thrum_cloud_model::Weather {
        field: &field,
        surface: Some(&surface),
        ground: Some(&cold),
    };
    let mut change = [0.; 3];
    for i in -28..=28 {
        for j in -28..=28 {
            let point = [0.12 * f64::from(i), 1.2, 0.12 * f64::from(j)];
            let full = |layer: &thrum_cloud_model::Ground, s: &State| {
                layer.density(&surface, &field, point, s, Density::Full)
            };
            let first = full(&cold, &base);
            let bound = cold.density(&surface, &field, point, &base, Density::Uneroded);
            assert_eq!(first.to_bits(), full(&cold, &later).to_bits());
            assert_eq!(first.to_bits(), full(&cold, &control).to_bits());
            assert_eq!(
                full(&warm, &moved).to_bits(),
                full(&warm, &steady).to_bits()
            );
            assert_eq!(full(&warm, &dry).to_bits(), 0);
            let deltas = [
                full(&warm, &later),
                full(&cold, &moved),
                full(&cold, &disturbed),
            ];
            let reading = weather.extinction(point, &disturbed, |_| None);
            assert_eq!(reading.value.to_bits(), deltas[2].to_bits());
            for (value, score) in deltas.iter().zip(&mut change) {
                assert!((0.0..=bound).contains(value));
                *score += (*value - first).abs() / bound;
            }
        }
    }
    assert!(
        change.iter().all(|d| *d > 64.),
        "heat, wind, passage {change:?}"
    );
}
