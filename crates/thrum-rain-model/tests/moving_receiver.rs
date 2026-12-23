//! A deck, a closed wall and the area of its roof. All coordinates on
//! the craft stay fixed while the world motion and the lee change.
use glam::{DQuat, DVec3};
use std::sync::Arc;
use thrum_rain_model::{
    DropHistory, DropScratch, DropSurface, FallingDrop, GroundClass, MovingPatch, MovingReceiver,
    Precipitation, Profile, RainField, RainInterval, RainRegion, Receiver, ReceiverMotion, Shelter,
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
    boat_with_shares(0., 0.)
}

fn boat_with_shares(roof_share: f64, deck_share: f64) -> MovingReceiver {
    let roof = Shelter {
        name: "roof".into(),
        share: roof_share,
        triangles: vec![
            [[-0.5, 1., -0.5], [0.5, 1., -0.5], [0.5, 1., 0.5]],
            [[-0.5, 1., -0.5], [0.5, 1., 0.5], [-0.5, 1., 0.5]],
            [[-0.5, 0., -0.5], [-0.5, 1., -0.5], [-0.5, 1., 0.5]],
            [[-0.5, 0., -0.5], [-0.5, 1., 0.5], [-0.5, 0., 0.5]],
        ],
    };
    let deck = Shelter {
        name: "deck".into(),
        share: deck_share,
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

// From 0.3 to 0.5 seconds the boat turns under the shutter. A locked
// world position on the deck or a locked body position on the lake
// would both pass a straight, stationary take.
fn moving(t: f64) -> ReceiverMotion {
    ReceiverMotion {
        position: [8. * t, 1., 0.],
        velocity: [8., 0., 0.],
        rotation: DQuat::from_rotation_y(1.6 * t).to_array(),
        angular: [0., 1.6, 0.],
    }
}

fn falling(start: [f64; 3], at: f64) -> FallingDrop {
    FallingDrop {
        start,
        time: at,
        fall: 7.,
        class: 0,
        birth: 0.,
        shelter: 0.5,
    }
}

fn close(a: [f64; 3], b: [f64; 3]) {
    assert!(
        DVec3::from_array(a).distance(DVec3::from_array(b)) < 1e-8,
        "{a:?} vs {b:?}"
    );
}

#[test]
fn the_two_shutter_endpoints_and_the_live_splash_follow_different_poses() {
    let mut deck = boat();
    for tick in 0..48 {
        deck.apply(
            interval(tick),
            moving((tick + 1) as f64 * DT),
            [8., -7., 0.],
        )
        .unwrap();
    }
    let drop = falling([1.5, 1.4, 0.], 0.3);
    let impact = drop
        .trace(
            deck.history(),
            deck.grid(),
            &mut DropScratch::default(),
            |_, _| {
                Some(DropSurface {
                    height: -1.,
                    normal: [0., 1., 0.],
                    receiver: Receiver::Ground,
                })
            },
        )
        .unwrap();
    assert_eq!(impact.receiver, Receiver::Shelter(0));
    close(impact.point, [1.5, 0., 0.]);
    let airborne = deck.contact(impact, 0.42, 0.05).unwrap();
    let [head, tail] = airborne.phases.streak.unwrap();
    close(head, moving(0.42).to_world([1.5, 0.56, 0.]));
    close(tail, moving(0.37).to_world([1.5, 0.91, 0.]));
    assert_eq!(airborne.phases.splash, None);
    for now in [0.50, 0.54, 0.61] {
        let live = deck.contact(impact, now, DT).unwrap();
        assert!(live.phases.ring.is_none());
        assert!((live.phases.splash.unwrap() - (now - 0.50)).abs() < 1e-10);
        close(live.point, moving(now).to_world(impact.point));
        close(live.normal, [0., 1., 0.]);
    }
    assert!(deck.contact(impact, 0.63, DT).is_none());
}

#[test]
fn lake_interception_uses_the_pose_at_crossing_even_after_the_launch_has_moved() {
    let mut deck = boat();
    let mut world = DropHistory::new(DT).unwrap();
    let domain = RainRegion {
        origin: [-20., -20.],
        spacing: 40.,
        size: [1, 1],
    };
    for tick in 0..78 {
        let v = [0., -7., 0.];
        deck.apply(interval(tick), moving((tick + 1) as f64 * DT), v)
            .unwrap();
        world
            .commit(
                RainField::from_cells(
                    domain,
                    tick,
                    vec![Precipitation {
                        velocity: v,
                        flux: 0.03,
                    }],
                )
                .unwrap(),
            )
            .unwrap();
    }
    let mut scratch = DropScratch::default();
    let empty = ShelterGrid::prepare([-1., -1.], [2, 2], &[], &Profile::default()).unwrap();
    let lake = |x, z| {
        falling([x, 3.8, z], 0.1)
            .trace(&world, &empty, &mut DropScratch::default(), |_, _| {
                Some(DropSurface {
                    height: 0.,
                    normal: [0., 1., 0.],
                    receiver: Receiver::Water(3.),
                })
            })
            .unwrap()
    };
    let [x, _, z] = moving(0.5).to_world([1.7, 0., 0.]);
    let hidden = lake(x, z);
    assert_eq!(
        deck.water_exposure(hidden.point),
        1.,
        "already clear of the old contact"
    );
    assert!(deck.intercepts(hidden, &world, &mut scratch));
    let clear = lake(10.4, 0.);
    assert_eq!(deck.water_exposure(clear.point), 0., "now under the launch");
    assert!(!deck.intercepts(clear, &world, &mut scratch));
    close(clear.point, [10.4, 0., 0.]);
    for now in [0.70, 0.90, 1.30] {
        assert_eq!(clear.phases(&world, now, DT).ring, Some(now - clear.time));
    }
}

#[test]
fn heave_cannot_move_a_drop_that_landed_before_the_next_tick() {
    use thrum_rain_model::{ImpactSchedule, RainImpacts, RainWindow, RingProfile};
    use thrum_water_model::{RainBands, RainBandsProfile, RateHistory};
    let mut deck = boat();
    let mut rates = RateHistory::dry(DT, -1, 62);
    for tick in 0..165 {
        deck.apply(interval(tick), run(), WIND).unwrap();
        rates.commit(interval(tick).flux);
    }
    let bands = RainBands::new(
        RainBandsProfile::default(),
        Arc::new(RingProfile::default().table()),
        rates,
        Arc::new(deck.grid().canopy().clone()),
    )
    .unwrap();
    let view = RainWindow {
        centre: [0., 0.],
        top: 2.4,
        bottom: -0.1,
    };
    let now = 165. * DT;
    let mut schedule = ImpactSchedule::default();
    let mut landed = |body: &MovingReceiver| {
        schedule
            .evaluate(body, &bands, RainImpacts::High, view, now, DT)
            .iter()
            .filter(|e| {
                e.phases.splash.is_some() && matches!(e.impact.receiver, Receiver::Shelter(_))
            })
            .copied()
            .collect::<Vec<_>>()
    };
    let before = landed(&deck);
    assert!(before.len() > 4);
    let mut wave = run();
    wave.position[1] += DT;
    wave.velocity[1] = 1.;
    deck.apply(interval(165), wave, WIND).unwrap();
    let after = landed(&deck);
    let stable = before.iter().filter(|e| after.contains(e)).count();
    assert_eq!(
        stable,
        before.len(),
        "an already landed splash was re-timed"
    );
    assert_eq!(before.len(), after.len());
    assert_eq!(deck.pose_at(0.), None);
    close(deck.pose_at(now).unwrap().position, run().position);
}

// The brute-force view keeps every world bin and every scalar pose
// lookup. Compare the complete drop identities through changing wind,
// a retained-history eviction, sub-tick shutters and future previews.
struct Reference<'a> {
    field: thrum_rain_model::ReceiverField<'a>,
    boats: &'a [MovingReceiver],
}
impl thrum_rain_model::RainReceivers for Reference<'_> {
    fn field(&self) -> thrum_rain_model::ReceiverField<'_> {
        self.field
    }
    fn moving(&self) -> &[MovingReceiver] {
        self.boats
    }
    fn highest_bed(&self) -> f64 {
        0.
    }
    fn surface_at(&self, _: [f64; 2], _: f64) -> Option<DropSurface> {
        (!self.boats.is_empty()).then_some(DropSurface {
            height: 0.,
            normal: [0., 1., 0.],
            receiver: Receiver::Water(3.),
        })
    }
}

#[test]
fn shared_hull_traces_and_deck_bounds_preserve_every_contact_through_a_turn() {
    use thrum_rain_model::{
        ImpactSchedule, RainImpacts, RainReceivers, RainWindow, ReceiverField, RingProfile,
    };
    use thrum_water_model::{RainBands, RainBandsProfile, RateHistory};
    let domain = RainRegion {
        origin: [-64.; 2],
        spacing: 128.,
        size: [1, 1],
    };
    let open = ShelterGrid::prepare([-1.; 2], [2, 2], &[], &Profile::default()).unwrap();
    let mut deck = boat();
    let mut world = DropHistory::new(DT).unwrap();
    let mut rates = RateHistory::dry(DT, -1, 62);
    let mut scratch = DropScratch::default();
    let mut schedule = ImpactSchedule::default();
    let mut hits = [0; 3];
    for tick in 0..192 {
        let now = (tick + 1) as f64 * DT;
        let mut pose = moving(now);
        pose.position[1] += 0.12 * (now * 3.).sin();
        pose.velocity[1] = 0.36 * (now * 3.).cos();
        let velocity = if (tick / 23) % 2 == 0 {
            [11., -7., 0.]
        } else {
            [3., -8., -5.]
        };
        let flux = interval(tick).flux;
        deck.apply(interval(tick), pose, velocity).unwrap();
        world
            .commit(
                RainField::from_cells(domain, tick, vec![Precipitation { velocity, flux }])
                    .unwrap(),
            )
            .unwrap();
        rates.commit(flux);
        if !matches!(tick, 23 | 67 | 124 | 148 | 191) {
            continue;
        }
        let bands = RainBands::new(
            RainBandsProfile::default(),
            Arc::new(RingProfile::default().table()),
            rates.clone(),
            Arc::new(open.canopy().clone()),
        )
        .unwrap();
        let time = now - 0.31 * DT;
        let view = RainWindow {
            centre: [0., 0.],
            top: 3.3,
            bottom: -0.2,
        };
        let reference = Reference {
            field: deck.field(),
            boats: &[],
        };
        let full = schedule
            .evaluate(&reference, &bands, RainImpacts::High, view, time, DT)
            .iter()
            .copied()
            .filter(|r| matches!(r.impact.receiver, Receiver::Shelter(_)))
            .collect::<Vec<_>>();
        let culled = schedule.evaluate(&deck, &bands, RainImpacts::High, view, time, DT);
        assert_eq!(culled, full, "body schedule at {tick}");
        hits[0] += full.len();
        let lake = Reference {
            field: ReceiverField {
                weather: domain,
                region: domain,
                shelters: &open,
                exposures: &[1.],
                history: &world,
                cursor: deck.cursor(),
            },
            boats: std::slice::from_ref(&deck),
        };
        let view = RainWindow {
            centre: [pose.position[0], 0.],
            ..view
        };
        for r in schedule.evaluate(&lake, &bands, RainImpacts::High, view, time, DT) {
            assert!(matches!(r.impact.receiver, Receiver::Water(_)));
            let intercepted = deck.intercepts(r.impact, &world, &mut scratch);
            assert_eq!(r.intercepted, intercepted, "lake schedule at {tick}, {r:?}");
            hits[1 + usize::from(intercepted)] += 1;
        }
    }
    assert!(hits.iter().all(|n| *n > 100), "{hits:?}");
}

#[test]
fn visibility_matches_all_face_crossings_including_transparent_roofs_and_endpoints() {
    for (roof, deck) in [(0., 0.), (1., 0.), (0., 1.), (0.375, 0.5)] {
        let mut b = boat_with_shares(roof, deck);
        let mut hits = Vec::new();
        for tick in 0..6_u32 {
            let pose = ReceiverMotion {
                velocity: [11. - f64::from(tick) * 3., 0., 0.],
                rotation: DQuat::from_rotation_y(0.62 * f64::from(tick)).to_array(),
                ..run()
            };
            b.apply(interval(tick.into()), pose, WIND).unwrap();
            for ix in -12..=12 {
                for iz in -5..=5 {
                    for y in [-0.2, 0., 0.75, 1.] {
                        let p = pose.to_world([f64::from(ix) * 0.25, y, f64::from(iz) * 0.25]);
                        let local = pose.to_local(p);
                        let v = pose.relative_velocity(local, WIND);
                        let top = b.grid().ceiling();
                        let dt = (top - local[1]) / v[1];
                        let start = [local[0] + v[0] * dt, top, local[2] + v[2] * dt];
                        b.grid().crossings(start, local, &mut hits);
                        let full: f64 = hits
                            .iter()
                            .filter(|h| h.fraction < 1. - 1e-10)
                            .map(|h| h.share)
                            .product();
                        assert_eq!(b.water_exposure(p), full, "at {local:?}, wind {v:?}");
                    }
                }
            }
        }
    }
}
