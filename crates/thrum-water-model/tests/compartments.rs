use thrum_water_model::{Compartment, Opening, WATER_DENSITY};

const STEP: f64 = 1.0 / 60.0;

fn port(sill_m: f64, outside_m: f64) -> Opening {
    Opening {
        sill_m,
        outside_m,
        effective_area_m2: 0.012,
    }
}

#[test]
fn filling_and_draining_stop_at_capacity_and_the_opening() {
    let mut tank = Compartment::new(0.25, 1.0, 0.0).unwrap();
    let mut ledger = 0.0;
    for _ in 0..180 {
        ledger += tank.advance(STEP, 0.002, []).unwrap().supplied_m3;
    }
    assert_eq!(tank.volume_m3(), 0.25);
    for _ in 0..1200 {
        let before = tank.depth_m();
        let receipt = tank.advance(STEP, 0.0, [port(0.375, -2.0)]).unwrap();
        ledger += receipt.transferred_m3[0];
        assert!(receipt.speeds_mps[0] <= 0.0);
        assert!(tank.depth_m() <= before && tank.depth_m() >= 0.375);
        assert!((ledger - tank.volume_m3()).abs() < 1e-12);
    }
    assert_eq!(tank.depth_m(), 0.375);
    assert_eq!(
        tank.advance(STEP, 0.0, [port(0.375, -2.0)])
            .unwrap()
            .transferred_m3,
        [0.0]
    );
}

#[test]
fn multiple_openings_reverse_with_the_outside_head() {
    let mut tank = Compartment::new(1.0, 1.0, 0.0).unwrap();
    let mut ledger = 0.0;
    for outside in [0.875, 0.625, 0.0] {
        let before = tank.volume_m3();
        let receipt = tank
            .advance(100.0, 0.0, [port(0.25, outside), port(0.5, outside)])
            .unwrap();
        ledger += receipt.transferred_m3.iter().sum::<f64>();
        assert!((tank.depth_m() - outside.max(0.25)).abs() < 1e-12);
        assert!((ledger * WATER_DENSITY - tank.mass_kg()).abs() < 1e-9);
        for volume in receipt.transferred_m3 {
            assert!(volume * (outside - before) >= 0.0);
        }
    }
}

#[test]
fn opposing_flows_share_one_endpoint_and_bad_input_is_atomic() {
    let mut tank = Compartment::new(2.0, 1.0, 1.0).unwrap();
    let before = tank;
    let receipt = tank
        .advance(STEP, 0.0, [port(0.0, 1.0), port(0.0, 0.0)])
        .unwrap();
    assert!(receipt.transferred_m3[0] > 0.0);
    assert_eq!(receipt.transferred_m3[0], -receipt.transferred_m3[1]);
    assert_eq!(tank, before);
    for invalid in [port(0.25, f64::NAN), port(-1.0, 0.0), port(2.0, 0.0)] {
        assert!(tank.advance(STEP, 0.1, [port(0.0, 0.0), invalid]).is_err());
        assert_eq!(tank, before);
    }
    assert!(tank.advance(f64::INFINITY, 0.0, []).is_err());
    assert!(tank.advance(STEP, -1.0, []).is_err());
    assert_eq!(tank, before);
}

#[test]
fn slot_flow_matches_pressure_head_integrated_across_the_opening() {
    for h in [0.0, 0.07, 0.12, 0.34, 0.6] {
        for outside in [0.0, 0.09, 0.15, 0.23, 0.75] {
            let mut liquid = Compartment::new(1.0, 0.8, h).unwrap();
            let slot = liquid.slot(0.06, 0.2, 0.4, outside).unwrap();
            let rate = liquid.advance(0.001, 0.0, [slot]).unwrap().transferred_m3[0] * 1000.0;
            let n = 4096;
            let reference = (0..n)
                .map(|i| {
                    let y = 0.06 + 0.2 * (f64::from(i) + 0.5) / f64::from(n);
                    let head = (outside - y).max(0.0) - (h - y).max(0.0);
                    (2.0 * thrum_water_model::GRAVITY * head.abs())
                        .sqrt()
                        .copysign(head)
                })
                .sum::<f64>()
                * 0.08
                / f64::from(n);
            assert!(
                (rate - reference).abs() < 2e-6,
                "{h} {outside} {rate} {reference}"
            );
            assert!(liquid.slot(0.0, -0.1, 0.4, outside).is_err());
        }
    }
}
