use super::{BreakerSection, G, Node, potential::Tank};
use crate::Bed;
use std::f64::consts::TAU;
use thrum_sea_model::Component;

fn reef() -> (Bed, Component) {
    let floor = (0..=120)
        .map(|i| ((f64::from(i) - 106.0) * 0.22).clamp(-9.0, -1.3))
        .collect::<Vec<_>>();
    let bed = Bed::new([0.0, 0.0], 1.0, [121, 2], floor.repeat(2)).unwrap();
    let wave = Component {
        wave_vector: [0.05444, 0.0],
        phase: 0.0,
        amplitude: 2.08,
    };
    (bed, wave)
}

fn section(bed: &Bed, wave: Component) -> BreakerSection {
    BreakerSection::from_swell(bed, 0., [0., 0.], [120., 0.], wave).expect("a wet transect")
}

#[test]
fn a_swell_overturns_at_the_ledge_of_a_reef() {
    let (bed, wave) = reef();
    let full = section(&bed, wave);
    let run = full.breaker().unwrap();
    let event = run.strike().expect("overturning at the ledge");
    assert!(event[0] > 4.0 && event[0] < 7.5 && event[4] > 1.0);
    assert!(run.rows().flatten().flatten().all(|v| v.is_finite()));
    // At normal incidence the two stations have the same section phase.
    // The exposed surface can still undulate across the falling sheet.
    let (entry, spacing) = run.grid();
    let arrival = wave.anchored_phase([entry, 0.], 0.) / wave.frequency();
    let before = arrival + event[0] - 0.2;
    let mut relief = 0.0_f64;
    for i in 0..=super::PANELS {
        let at = |along| {
            run.sample::<true>([i as f64 * spacing, along], before, wave)
                .0
        };
        let a = at(0.);
        let b = at(0.25);
        assert_eq!(a[0], b[0]);
        assert_eq!(a[2], b[2]);
        assert!(a[1].abs().max(b[1].abs()) <= run.vertical_reach());
        relief = relief.max((a[1] - b[1]).abs());
    }
    assert!(relief > 0.005);
    let roller = run.roller().collect::<Vec<_>>();
    assert_eq!(roller.len(), run.rows().len());
    assert_eq!(roller[0], roller[roller.len() - 1]);
    let mut peak = [0.0_f64; 2];
    for &[k, p, x, age] in run.roller().flatten() {
        assert!((0.0..=140. * k + 1e-10).contains(&x));
        assert!((0.0..=32. * k + 1e-10).contains(&age));
        assert!(k.is_finite() && p.is_finite() && k >= 0. && p >= 0.);
        peak = [peak[0].max(k), peak[1].max(p)];
    }
    assert!(peak[0] > 0.01 && peak[1] > 0.);
    let mut vent = run.venting();
    let interval = TAU / wave.frequency() / (vent.len() - 1) as f64;
    let first = vent.position(|q| q[0] > 0.).expect("cavity collapse");
    assert!((first as f64 * interval - event[0]).abs() < interval);
    let released = run.venting().map(|v| v[0] * interval).sum::<f64>();
    assert!(released > 0.1 && released < 2. * event[5] * wave.amplitude);
}

/// The free surface over a bed at half the resolution of a section, which costs an eighth. A swell that does
/// not overturn is followed for whole periods, so it is the dear one to solve.
fn half_as_fine(bed: &Bed, wave: Component) -> super::step::Solve {
    let step = 2. * 120. / super::PANELS as f64;
    let floors: Vec<f64> = (0..super::PANELS / 2)
        .map(|i| bed.height([step * (i as f64 + 0.5), 0.]).unwrap())
        .collect();
    super::step::integrate(
        &floors,
        step,
        wave.frequency(),
        wave.amplitude,
        super::STEPS / 2,
    )
    .expect("a wet transect")
}

#[test]
fn a_swell_overturns_only_where_it_is_high_and_the_bed_rises() {
    let (bed, wave) = reef();
    assert!(half_as_fine(&bed, wave).impact.is_some());
    let small = Component {
        amplitude: 0.3,
        ..wave
    };
    let flat = Bed::new([0.0, 0.0], 1.0, [121, 2], vec![-9.0; 242]).unwrap();
    for (bed, wave) in [(&bed, small), (&flat, wave)] {
        let quiet = half_as_fine(bed, wave);
        assert!(quiet.impact.is_none());
        assert_eq!(quiet.roller.len(), 0);
    }
}

#[test]
fn a_replayed_train_closes_without_resetting_the_trough() {
    let (bed, wave) = reef();
    let first = section(&bed, wave);
    let again = section(&bed, wave);
    let run = first.breaker().unwrap();
    let period = TAU / wave.frequency();
    let dt = period / super::STEPS as f64;
    let start = run.rows().next().unwrap();
    let last = run.rows().last().unwrap();
    let bits = |q: &[f64; 4]| q.map(f64::to_bits);
    assert!(start.iter().map(bits).eq(last.iter().map(bits)));
    assert!(
        run.rows()
            .flatten()
            .map(bits)
            .eq(again.breaker().unwrap().rows().flatten().map(bits))
    );
    let point = [85.0, 0.0];
    let station = [run.grid().0, 0.0];
    let begin = wave.anchored_phase(station, 0.) / wave.frequency();
    let query = |t| run.sample::<true>(point, t, wave);
    let (at, weight) = query(begin);
    assert!(weight > 0.999);
    let (before, _) = query(begin - 0.01 * dt);
    let (after, _) = query(begin + 0.01 * dt);
    assert!((before[1] - after[1]).abs() < 0.01);
    let (next, _) = query(begin + period);
    for (a, b) in at.into_iter().zip(next) {
        assert!((a - b).abs() < 1e-10);
    }
    let mut previous = f64::NEG_INFINITY;
    for t in [1.5, 2.1, 2.7, 3.3, 3.9] {
        let crest = (57..97)
            .max_by(|a, b| {
                let level = |i: &i32| run.sample::<true>([f64::from(*i), 0.], begin + t, wave).0[1];
                level(a).total_cmp(&level(b))
            })
            .unwrap();
        assert!(f64::from(crest) > previous, "crest did not advance at {t}s");
        previous = f64::from(crest);
    }
}

#[test]
fn the_airborne_crest_moves_across_the_sheet_with_bounded_energy() {
    let (_, wave) = reef();
    let period = TAU / wave.frequency();
    let amplitude = wave.amplitude;
    let speed = 10.;
    let at = |l, t| super::agitation::crest(l, t / period, amplitude, speed, wave);
    for (clear, forward) in [(0., speed), (-0.1, speed), (amplitude, 0.)] {
        assert_eq!(
            super::agitation::crest(0., 0., clear, forward, wave),
            [0.; 2]
        );
    }
    let mut mean = 0.;
    let mut energy = 0.;
    let mut across = 0.;
    for i in 0..256 {
        let t = period * f64::from(i) / 256.;
        let [rise, lift] = at(0., t);
        assert!(rise.abs() <= 0.125 * amplitude);
        let replay = at(0., t + period);
        assert!((replay[0] - rise).abs() < 1e-10 && (replay[1] - lift).abs() < 1e-10);
        let dt = 0.00001;
        let derivative = (at(0., t + dt)[0] - at(0., t - dt)[0]) / (2. * dt);
        assert!((derivative - lift).abs() < 1e-7);
        mean += rise / 256.;
        across += (rise - at(0.25, t)[0]).abs() / 256.;
        energy += lift * lift / 256.;
    }
    assert!(across > 0.005 && mean.abs() < 1e-10);
    assert!(energy > 0. && energy * 1000. <= 1.225 * speed * speed + 1e-10);
}

#[test]
fn airys_solution_gives_the_normal_speed_of_a_flat_free_boundary() {
    // Potential cos(kx) cosh(k(z+h)) / (k cosh(kh)) satisfies no flux
    // through all rigid walls. Its vertical derivative is known at z=0.
    let length = 40.;
    let k = 2. * TAU / length;
    let n = 320_u32;
    let station = |i| length * f64::from(i) / f64::from(n);
    let top = (0..=n)
        .map(|i| {
            let x = station(i);
            Node::new(x, 0., (k * x).cos() / k)
        })
        .collect::<Vec<_>>();
    for (depth, wall) in [(2., 16), (6., 48), (12., 96)] {
        let bed = (0..=n)
            .step_by(2)
            .map(|i| Node::new(station(i), -depth, 0.))
            .collect();

        let mut tank = Tank::new(bed, wall);
        let velocity = tank.solve(&top);
        for (p, v) in top.iter().zip(velocity) {
            if (1.0..=length - 1.).contains(&p.x) {
                let expected = (k * depth).tanh() * (k * p.x).cos();
                assert!(
                    (v.y - expected).abs() < 0.008,
                    "at x={} depth={depth} got {} expected {expected}",
                    p.x,
                    v.y
                );
            }
        }
    }
}

#[test]
fn dispersion_matches_gravity_and_bad_transects_are_rejected() {
    let (bed, wave) = reef();
    let w = wave.frequency();
    for depth in [2., 9., 120.] {
        let k = super::step::wavenumber(w, depth);
        assert!((k * (k * depth).tanh() * G - w * w).abs() < 1e-12);
    }
    for p in [[0., 0.], [121., 0.], [f64::NAN, 0.], [10., 0.]] {
        assert!(BreakerSection::from_swell(&bed, 0., [0., 0.], p, wave).is_err());
    }
    assert!(BreakerSection::from_swell(&bed, 0., [120., 0.], [0., 0.], wave).is_err());
}

#[test]
fn the_approaching_wind_sea_shifts_but_never_reverses_the_swell() {
    let bed = Bed::new(
        [-24., -6.],
        1.,
        [121, 13],
        (-24..=96)
            .map(|x| -f64::from(x) / 12.)
            .collect::<Vec<_>>()
            .repeat(13),
    )
    .unwrap();
    let k = (TAU / 6.4).powi(2) / G;
    let swell = Component {
        wave_vector: [-k, 0.],
        amplitude: 2.1 / 8.0_f64.sqrt(),
        phase: 0.,
    };
    let section = BreakerSection::from_beach(
        &bed,
        0.,
        [80., 0.],
        [3., 0.],
        swell,
        super::RunupProfile {
            inland: 20.,
            half_width: 6.,
            drag: 0.005,
        },
    )
    .unwrap();
    let run = section.breaker().unwrap();
    let approach = Component {
        wave_vector: [-0.8 * 1.44 * k, 0.6 * 1.44 * k],
        amplitude: 0.1 * swell.amplitude,
        phase: 1.4,
    };
    let away = Component {
        wave_vector: [k, 0.],
        ..approach
    };
    let short = Component {
        wave_vector: [-5. * k, k],
        ..approach
    };
    assert_eq!(run.inlet_modes(&[approach], 0.), [[0.; 4]; 4]);
    assert_eq!(run.inlet_modes(&[swell, away, short], 0.), [[0.; 4]; 4]);
    let time = 72_000.;
    let [along, rate, phase, gain] = run.inlet_modes(&[swell, approach], time)[0];
    assert!((along + 0.6 * 1.44 * k).abs() < 1e-12);
    assert!((rate - 0.2 * swell.frequency()).abs() < 1e-12);
    assert!((gain - 0.8 * 1.2 * 0.1).abs() < 1e-12);
    let at = [80. - run.grid().0, -3.];
    let actual = approach.anchored_phase(at, time) - swell.anchored_phase(at, time);
    assert!(((phase + 3. * along).sin() - actual.sin()).abs() < 1e-9);
    // Constructive interference in a much stronger sea reaches the
    // rate limit before it reaches the displacement limit.
    let mut field = vec![swell];
    field.extend((0..8).map(|i| Component {
        wave_vector: [-3.6 * k, f64::from(i) * 0.05 * k],
        amplitude: f64::from(i + 1) * swell.amplitude,
        ..approach
    }));
    let modes = run.inlet_modes(&field, time);
    assert!(modes.windows(2).all(|p| p[0][3] > p[1][3]));
    assert!(2. * modes.iter().map(|m| m[3]).sum::<f64>() < 1.);
    let max_rate = 2. * modes.iter().map(|m| m[3] * m[1].abs()).sum::<f64>();
    assert!((max_rate - 0.5 * swell.frequency()).abs() < 1e-10);
}
