use super::super::tests::{breeze, inflow, layer};
use super::{COUNT, Cell, EDGE, Mix, Surface, phase, travel};
use crate::{Error, MistSurface, State, SurfacePoint};

fn lake(water: impl Fn(f64, f64) -> bool) -> Surface {
    let points = (0..=16)
        .flat_map(|j| (0..=16).map(move |i| (i, j)))
        .map(|(i, j)| {
            let submerged = water(f64::from(i * 4 - 32), f64::from(j * 4 - 32));
            SurfacePoint {
                ground: -1.,
                water: submerged.then_some(0.),
            }
        })
        .collect::<Vec<_>>();
    Surface::new([-32.; 2], [17; 2], 4., 20., &points).unwrap()
}

fn air(speed: f64, water: &Surface) -> State {
    let mut state = breeze(speed, 0.);
    let ground = layer();
    state
        .ground_mut()
        .set_surface_air(&ground, 0, inflow(3., 2.88), MistSurface::Water(21.), 64.)
        .unwrap();
    state.ground_mut().resolve_surface_air(0, water).unwrap();
    state
}

fn peak(state: &State, x: f64, z: f64) -> f64 {
    state.ground().envelope_at(0, true, [x, z])[1]
}

#[test]
fn the_phase_table_matches_closed_parcels_across_the_sounding_range() {
    let mut worst = 0_f64;
    let mut heat = 0_f64;
    for t in -20..=45 {
        for dew in [-60., f64::from(t) - 4., f64::from(t)] {
            let outside = Mix::new(f64::from(t), dew);
            for j in 0..=16 {
                let mix = outside.toward(Mix::new(45., 45.), f64::from(j) / 16.);
                let direct = mix.adjust();
                let fast = phase::resolve(mix, outside);
                worst = worst.max((direct.liquid_water - fast.liquid_water).abs());
                heat = heat.max((direct.temperature - fast.temperature).abs());
                if j == 0 {
                    assert_eq!(fast.liquid_water, 0.);
                }
            }
        }
    }
    assert!(
        worst < 5e-9 && heat < 1e-5,
        "liquid error {worst}, temperature {heat}"
    );
}

#[test]
fn oblique_transport_conserves_both_stores_until_they_reach_an_edge() {
    let base = Mix::new(3., 1.);
    let top = Mix::new(18., 16.);
    let edge = Cell {
        low: base,
        high: base,
    };
    let mut cells = [edge; COUNT];
    for j in 5..=9 {
        for i in 6..=8 {
            cells[j * EDGE + i].low = top;
        }
    }
    let check = |cells: &[Cell; COUNT]| {
        let mut sum = [0.; 2];
        for cell in cells {
            assert_eq!(cell.high, base);
            assert!((base.dry..=top.dry).contains(&cell.low.dry));
            assert!((base.total..=top.total).contains(&cell.low.total));
            sum[0] += cell.low.dry + super::super::K * cell.low.total;
            sum[1] += cell.low.total;
        }
        sum
    };
    let initial = check(&cells);
    for v in [[2.3, -1.7], [-0.2, 0.9], [-1.2, 1.3]] {
        travel::translate(&mut cells, v, edge);
        for (a, b) in initial.into_iter().zip(check(&cells)) {
            assert!((a - b).abs() < 2e-14 * a);
        }
    }
    travel::translate(&mut cells, [0., -16.], edge);
    assert!(cells.iter().all(|c| *c == edge));
}

#[test]
fn water_controls_the_source_while_wind_can_carry_mist_over_dry_ground() {
    let surface = lake(|x, _| x.abs() < 16.);
    let ground = layer();
    let mut still = air(0., &surface);
    still.step_day(1, 180., 14., &ground).unwrap();
    assert!(peak(&still, 0., 0.) > 0.4);
    assert_eq!(peak(&still, 26., 0.), 0.);
    let mut moving = air(1., &surface);
    moving.step_day(1, 180., 14., &ground).unwrap();
    assert_eq!(peak(&moving, -26., 0.), 0.);
    assert!(peak(&moving, 26., 0.) > 0.03);
    assert_eq!(peak(&moving, 36., 0.), 0.);
    let initial = moving.clone();
    let bad = Surface::new(
        [0.; 2],
        [2; 2],
        4.,
        4.,
        &[SurfacePoint {
            ground: 0.,
            water: None,
        }; 4],
    )
    .unwrap();
    assert_eq!(
        moving.ground_mut().resolve_surface_air(0, &bad),
        Err(Error::Invalid)
    );
    assert_eq!(moving.ground(), initial.ground());
    moving
        .ground_mut()
        .resolve_surface_air(0, &lake(|_, _| false))
        .unwrap();
    assert_eq!(peak(&moving, 26., 0.), peak(&initial, 26., 0.));
    moving.step_day(2, 180., 14., &ground).unwrap();
    assert_eq!(moving.ground().envelope(0, true), [0.; 2]);
}

#[test]
fn a_dry_change_clears_the_upwind_bank_first_at_either_heading() {
    let ground = layer();
    let surface = lake(|_, _| true);
    for sign in [1., -1.] {
        let mut state = air(sign * 2., &surface);
        state.step_day(1, 160., 14., &ground).unwrap();
        let up = |s: &State| peak(s, -sign * 12., 0.);
        let down = |s: &State| peak(s, sign * 22., 0.);
        assert!(up(&state) > 0.01 && down(&state) > up(&state));
        state
            .ground_mut()
            .set_surface_air(&ground, 0, inflow(7.5, 0.25), MistSurface::Water(21.), 64.)
            .unwrap();
        let mut slow = state.clone();
        let mut fine = state.clone();
        for (s, n) in [(&mut slow, 30), (&mut fine, 900)] {
            for i in 1..=n {
                s.step_day(1 + i, 15. / n as f64, 14., &ground).unwrap();
            }
            assert_eq!(up(s), 0.);
            assert!(down(s) > 0.03);
        }
        assert!((down(&slow) - down(&fine)).abs() < 0.02);
        assert!(peak(&fine, 1., 1.) <= fine.ground().envelope(0, true)[1]);
        fine.step_day(902, 36., 14., &ground).unwrap();
        assert_eq!(fine.ground().surface_air(0).unwrap().liquid_water, 0.);
    }
}
