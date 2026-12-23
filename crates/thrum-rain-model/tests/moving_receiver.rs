//! A deck, a closed wall and the area of its roof. All coordinates on
//! the craft stay fixed while the world motion and the lee change.
use glam::{DQuat, DVec3};
use std::sync::Arc;
use thrum_rain_model::{
    GroundClass, MovingPatch, MovingReceiver, Profile, RainInterval, ReceiverMotion, Shelter,
    ShelterGrid,
};

const DT: f64 = 1. / 60.;
const WIND: [f64; 3] = [11., -7., 0.];

fn interval(tick: u64) -> RainInterval {
    RainInterval {
        from_tick: tick,
        to_tick: tick + 1,
        source_revision: tick + 1,
        control_epoch: 1,
        product_revisions: [7, 3],
        flux: 0.03,
        drying: 0.,
        world_dt: DT,
    }
}
fn boat() -> MovingReceiver {
    let roof = Shelter {
        name: "roof".into(),
        share: 0.,
        triangles: vec![
            [[-0.5, 1., -0.5], [0.5, 1., -0.5], [0.5, 1., 0.5]],
            [[-0.5, 1., -0.5], [0.5, 1., 0.5], [-0.5, 1., 0.5]],
            [[-0.5, 0., -0.5], [-0.5, 1., -0.5], [-0.5, 1., 0.5]],
            [[-0.5, 0., -0.5], [-0.5, 1., 0.5], [-0.5, 0., 0.5]],
        ],
    };
    let deck = Shelter {
        name: "deck".into(),
        share: 0.,
        triangles: vec![
            [[-2.5, 0., -1.], [2.5, 0., -1.], [2.5, 0., 1.]],
            [[-2.5, 0., -1.], [2.5, 0., 1.], [-2.5, 0., 1.]],
        ],
    };
    let grid = ShelterGrid::prepare(
        [-3., -2.],
        [60, 40],
        &[deck, roof],
        &Profile {
            canopy_cell: 0.1,
            edge_width: 0.,
            ..Profile::default()
        },
    )
    .expect("deck and cabin form two layers");
    let wood = GroundClass {
        soak: 0.02,
        pores: 0.00005,
        relief: 0.00004,
        porosity: 0.62,
        ..GroundClass::bare(0.)
    };
    let seam = GroundClass {
        relief: 0.00001,
        ..GroundClass::bare(0.)
    };
    let plank = |x, z, class| MovingPatch {
        local: [x, 0., z],
        normal: [0., 1., 0.],
        area: 0.05,
        class,
    };
    let patches = vec![
        plank(-1.5, 0., 0),
        plank(1.5, 0., 0),
        plank(-1.5, 0.2, 1),
        plank(0., 0., 0),
        MovingPatch {
            local: [-0.5, 0.5, 0.],
            normal: [-1., 0., 0.],
            area: 1.,
            class: 1,
        },
        MovingPatch {
            local: [0., 1., 0.],
            normal: [0., 1., 0.],
            area: 1.,
            class: 1,
        },
    ];
    MovingReceiver::new(Arc::new(grid), patches, vec![wood, seam], DT)
        .expect("prepared deck and cabin")
}

fn run() -> ReceiverMotion {
    ReceiverMotion {
        position: [3., 2., -7.],
        rotation: DQuat::IDENTITY.to_array(),
        velocity: [11., 0., 0.],
        angular: [0.; 3],
    }
}

#[test]
fn matching_the_wind_keeps_vertical_mass_and_a_turn_moves_the_lee() {
    let mut deck = boat();
    let grid = Arc::clone(deck.grid());
    let first = deck.apply(interval(0), run(), WIND).unwrap();
    assert!(first.balance_error().abs() < 1e-12);
    for id in [0, 1, 2, 5] {
        assert!((deck.received()[id] - 0.03 * DT * deck.patches()[id].area).abs() < 1e-14);
    }
    assert!(deck.stores()[0].fill > 0. && deck.stores()[1].fill > 0.);
    assert!(deck.stores()[2].surface > deck.stores()[0].surface);
    assert_eq!(deck.received()[3], 0.);
    assert_eq!(deck.received()[4], 0.);
    assert_eq!(deck.water_exposure([3., 1., -7.]), 0.);
    assert_eq!(deck.water_exposure([6., 1., -7.]), 1.);
    let beam = ReceiverMotion {
        velocity: [0.; 3],
        ..run()
    };
    deck.apply(interval(1), beam, WIND).unwrap();
    assert!(deck.received()[0] > 0.);
    assert_eq!(deck.received()[1], 0.);
    assert!((deck.received()[4] - 0.03 * DT * 11. / 7.).abs() < 1e-12);
    assert_eq!(deck.water_exposure([6., 1., -7.]), 0.);
    assert_eq!(deck.water_exposure([0., 1., -7.]), 1.);
    let turn = ReceiverMotion {
        rotation: DQuat::from_rotation_y(std::f64::consts::PI).to_array(),
        ..beam
    };
    deck.apply(interval(2), turn, WIND).unwrap();
    assert_eq!(deck.received()[0], 0.);
    assert!(deck.received()[1] > 0.);
    assert_eq!(deck.received()[4], 0.);
    assert!(Arc::ptr_eq(&grid, deck.grid()));
}

#[test]
fn a_patch_uses_its_own_angular_velocity_in_the_rotated_frame() {
    let spin = ReceiverMotion {
        rotation: DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2).to_array(),
        angular: [0.5, 1., -0.25],
        velocity: [3., 1., 0.],
        ..run()
    };
    // Local +x points along world -z. omega cross (0,0,-2) is (-2,1,0).
    let got = spin.relative_velocity([2., 0., 0.], WIND);
    assert!((DVec3::from_array(got) - DVec3::new(0., -9., 10.)).length() < 1e-12);
}

#[test]
fn the_deck_exports_runoff_once_and_rejects_bad_predecessors_atomically() {
    let mut deck = boat();
    let (mut liquid, mut export, mut drying) = (0., 0., 0.);
    for n in 0..600 {
        let mut wet = interval(n);
        if n >= 400 {
            wet.flux = 0.;
            wet.drying = 0.005;
        }
        let receipt = deck.apply(wet, run(), WIND).unwrap();
        assert_eq!(deck.apply(wet, run(), WIND), Ok(receipt));
        liquid += receipt.incident;
        export += receipt.external_reservoir;
        drying += receipt.dried;
        assert!(receipt.balance_error().abs() < 1e-9);
        let held: f64 = deck
            .stores()
            .iter()
            .zip(deck.patches())
            .map(|(s, p)| s.water(if p.class == 0 { 0.00005 } else { 0. }) * p.area * 1000.)
            .sum();
        assert!((liquid - export - drying - held).abs() < 1e-9);
        if n == 399 {
            assert!(deck.stores()[0].fill > 0.95);
        }
    }
    assert!(export > 0. && drying > 0.);
    let before = deck.stores().to_vec();
    let cursor = deck.cursor();
    let bad = ReceiverMotion {
        position: [f64::NAN; 3],
        ..run()
    };
    assert!(deck.apply(interval(600), bad, WIND).is_err());
    assert!(deck.apply(interval(599), run(), [1., -7., 1.]).is_err());
    assert!(deck.apply(interval(601), run(), WIND).is_err());
    assert_eq!(cursor, deck.cursor());
    assert_eq!(before, deck.stores());
}
