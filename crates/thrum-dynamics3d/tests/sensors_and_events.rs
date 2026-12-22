//! WP4.3 tests: exact-overlap sensors, partner-grouped contact events, dominant-entry
//! selection, order independence, rewind/decode restore and material/capacity refusals.
use thrum_core::{
    StableId,
    profile::{Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyError, BodyShape, BodyStep, CompoundShape, ContactEvent, ContactEventKind,
    ContactPartner, Contacts, FixedLevel, Heightfield, Inertia, LevelInput, Mass, MeshPlacement,
    MeshSource, PartShape, PieceBuilder, Settings, ShapePart, StepError, Turn, UnitTurn, Vector3,
    event_id,
};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn n(x: f32) -> N {
    N::literal(x)
}

fn make_body_with_mass(shape: BodyShape, kg: N, pos: Vector3, turn: Turn) -> Body {
    let inertia = match &shape {
        BodyShape::Sphere { radius } => Inertia::sphere(kg, *radius),
        BodyShape::Capsule {
            half_height,
            radius,
        } => Inertia::capsule(kg, *half_height, *radius),
        BodyShape::Cuboid { half_extents } => Inertia::cuboid(kg, *half_extents),
        BodyShape::Compound(_) => unreachable!(),
    };
    Body::dynamic(
        shape,
        Mass {
            kilograms: kg,
            centre: Vector3::ZERO,
            inertia,
        },
        pos,
        turn,
    )
    .expect("dynamic body")
}

fn assert_normal_within(label: &str, got: Vector3, want: Vector3) {
    let tol = N::ONE / N::from_i32(1024);
    assert!(
        (got.x - want.x).abs() <= tol
            && (got.y - want.y).abs() <= tol
            && (got.z - want.z).abs() <= tol,
        "{label}: normal {got:?} != {want:?}"
    );
}

fn assert_zero_geometry(label: &str, ev: &ContactEvent) {
    assert_eq!(ev.point, Vector3::ZERO, "{label}: point must be zero");
    assert_eq!(ev.normal, Vector3::ZERO, "{label}: normal must be zero");
    assert_eq!(ev.speed, N::ZERO, "{label}: speed must be zero");
    assert_eq!(ev.impulse, N::ZERO, "{label}: impulse must be zero");
}

#[test]
fn sensors_ignore_speculative_margin_across_all_shapes() {
    let settings = Settings {
        gravity: Vector3::ZERO,
        report_threshold: N::ZERO,
        ..Settings::default()
    };
    let sensor_shapes = [
        (BodyShape::Sphere { radius: n(0.5) }, n(0.5)),
        (
            BodyShape::Capsule {
                half_height: n(0.4),
                radius: n(0.25),
            },
            n(0.65),
        ),
        (
            BodyShape::Cuboid {
                half_extents: v(0.5, 0.5, 0.5),
            },
            n(0.5),
        ),
        (
            BodyShape::Compound(
                CompoundShape::new(&[
                    ShapePart {
                        id: 1,
                        shape: PartShape::Sphere { radius: n(0.4) },
                        offset: v(-0.3, 0.0, 0.0),
                        turn: UnitTurn::IDENTITY,
                    },
                    ShapePart {
                        id: 2,
                        shape: PartShape::Cuboid {
                            half_extents: v(0.3, 0.4, 0.4),
                        },
                        offset: v(0.3, 0.0, 0.0),
                        turn: UnitTurn::IDENTITY,
                    },
                ])
                .expect("compound sensor"),
            ),
            n(0.4),
        ),
    ];

    for (idx, (sensor_shape, sensor_top_y)) in sensor_shapes.into_iter().enumerate() {
        let sensor = if idx % 2 == 0 {
            Body::fixed(sensor_shape, v(0.0, 0.0, 0.0), Turn::IDENTITY)
                .expect("static sensor")
                .with_sensor()
        } else {
            Body::kinematic(sensor_shape, v(0.0, 0.0, 0.0), Turn::IDENTITY)
                .expect("kinematic sensor")
                .with_sensor()
        };
        let mut mover = make_body_with_mass(
            BodyShape::Sphere { radius: n(0.5) },
            N::ONE,
            Vector3::new(n(-2.0), sensor_top_y + n(0.5) + n(0.01), N::ZERO),
            Turn::IDENTITY,
        );
        mover.linear = v(4.0, 0.0, 0.0);

        let mut bodies = vec![
            BodyEntry {
                id: StableId(10),
                body: mover,
            },
            BodyEntry {
                id: StableId(20),
                body: sensor,
            },
        ];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        for tick in 0..60 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                None,
                &mut contacts,
                &mut events,
            )
            .expect("step");
        }
        assert!(
            events.is_empty(),
            "sensor {idx}: speculative 0.01 m miss emitted events: {events:?}"
        );
    }
}

#[test]
fn sensors_compound_crossing_removal_and_no_perturbation() {
    let settings = Settings {
        gravity: Vector3::ZERO,
        report_threshold: N::ZERO,
        ..Settings::default()
    };

    let comp_mover_shape = BodyShape::Compound(
        CompoundShape::new(&[
            ShapePart {
                id: 1,
                shape: PartShape::Cuboid {
                    half_extents: v(0.4, 0.4, 0.4),
                },
                offset: v(-0.6, 0.0, 0.0),
                turn: UnitTurn::IDENTITY,
            },
            ShapePart {
                id: 2,
                shape: PartShape::Cuboid {
                    half_extents: v(0.4, 0.4, 0.4),
                },
                offset: v(0.6, 0.0, 0.0),
                turn: UnitTurn::IDENTITY,
            },
        ])
        .expect("comp mover"),
    );
    let comp_sensor_shape = BodyShape::Compound(
        CompoundShape::new(&[
            ShapePart {
                id: 10,
                shape: PartShape::Cuboid {
                    half_extents: v(0.4, 0.4, 0.4),
                },
                offset: v(-0.5, 0.0, 0.0),
                turn: UnitTurn::IDENTITY,
            },
            ShapePart {
                id: 20,
                shape: PartShape::Cuboid {
                    half_extents: v(0.4, 0.4, 0.4),
                },
                offset: v(0.5, 0.0, 0.0),
                turn: UnitTurn::IDENTITY,
            },
        ])
        .expect("comp sensor"),
    );

    let mut mover =
        Body::solid(comp_mover_shape, N::ONE, v(-3.0, 0.0, 0.0), Turn::IDENTITY).expect("mover");
    mover.linear = v(3.0, 0.0, 0.0);
    mover.angular = v(0.0, 0.5, 0.0);

    let sensor = Body::fixed(comp_sensor_shape, v(0.0, 0.0, 0.0), Turn::IDENTITY)
        .expect("sensor")
        .with_sensor();

    let mut bodies_with = vec![
        BodyEntry {
            id: StableId(5),
            body: mover.clone(),
        },
        BodyEntry {
            id: StableId(9),
            body: sensor,
        },
    ];
    let mut bodies_without = vec![BodyEntry {
        id: StableId(5),
        body: mover,
    }];
    let mut contacts_with = Contacts::new();
    let mut contacts_without = Contacts::new();
    let mut step_with = BodyStep::new();
    let mut step_without = BodyStep::new();
    let mut all_events = Vec::new();
    let mut dummy_events = Vec::new();

    for tick in 0..150_u64 {
        let mut tick_events = Vec::new();
        step_with
            .step_with_level(
                tick,
                &settings,
                &mut bodies_with,
                None,
                &mut contacts_with,
                &mut tick_events,
            )
            .expect("step with sensor");
        step_without
            .step_with_level(
                tick,
                &settings,
                &mut bodies_without,
                None,
                &mut contacts_without,
                &mut dummy_events,
            )
            .expect("step without sensor");

        assert_eq!(
            bodies_with[0].body.position,
            bodies_without[0].body.position
        );
        assert_eq!(bodies_with[0].body.turn, bodies_without[0].body.turn);
        assert_eq!(bodies_with[0].body.linear, bodies_without[0].body.linear);
        assert_eq!(bodies_with[0].body.angular, bodies_without[0].body.angular);

        for ev in tick_events {
            assert!(ev.sensor);
            assert_eq!(ev.a, StableId(5));
            assert_eq!(ev.partner, ContactPartner::Body(StableId(9)));
            assert_eq!(ev.id, event_id(tick, ev.a, ev.partner, ev.kind));
            assert_zero_geometry("sensor event", &ev);
            all_events.push(ev);
        }
    }
    assert_eq!(
        all_events.len(),
        2,
        "expected Begin and End: {all_events:?}"
    );
    assert_eq!(all_events[0].kind, ContactEventKind::Begin);
    assert_eq!(all_events[1].kind, ContactEventKind::End);

    // Removing an overlapping endpoint emits End with zero geometry.
    let mut bodies_rem = vec![
        BodyEntry {
            id: StableId(1),
            body: make_body_with_mass(
                BodyShape::Sphere { radius: n(0.5) },
                N::ONE,
                v(0.0, 0.0, 0.0),
                Turn::IDENTITY,
            ),
        },
        BodyEntry {
            id: StableId(2),
            body: Body::fixed(
                BodyShape::Sphere { radius: n(0.5) },
                v(0.2, 0.0, 0.0),
                Turn::IDENTITY,
            )
            .expect("sensor")
            .with_sensor(),
        },
    ];
    let mut contacts_rem = Contacts::new();
    let mut step_rem = BodyStep::new();
    let mut evs = Vec::new();
    step_rem
        .step_with_level(
            0,
            &settings,
            &mut bodies_rem,
            None,
            &mut contacts_rem,
            &mut evs,
        )
        .expect("overlap tick");
    assert_eq!(evs.len(), 1);
    assert_eq!(evs[0].kind, ContactEventKind::Begin);

    bodies_rem.pop();
    evs.clear();
    step_rem
        .step_with_level(
            1,
            &settings,
            &mut bodies_rem,
            None,
            &mut contacts_rem,
            &mut evs,
        )
        .expect("removal tick");
    assert_eq!(evs.len(), 1);
    assert_eq!(evs[0].kind, ContactEventKind::End);
    assert!(evs[0].sensor);
    assert_eq!(
        evs[0].id,
        event_id(
            1,
            StableId(1),
            ContactPartner::Body(StableId(2)),
            ContactEventKind::End
        )
    );
    assert_zero_geometry("sensor removal End", &evs[0]);
}

#[test]
fn head_on_impact_events_and_threshold_gating() {
    let shapes = [
        ("sphere", BodyShape::Sphere { radius: n(0.5) }, n(0.5)),
        (
            "capsule",
            BodyShape::Capsule {
                half_height: n(0.4),
                radius: n(0.25),
            },
            n(0.25),
        ),
        (
            "cuboid",
            BodyShape::Cuboid {
                half_extents: v(0.5, 0.5, 0.5),
            },
            n(0.5),
        ),
    ];

    for (name, shape, half_x) in shapes {
        for (restitution, want_impulse) in [(N::ZERO, n(3.0)), (n(0.5), n(4.5)), (N::ONE, n(6.0))] {
            for (threshold, expect_pressed) in [
                (want_impulse * n(0.5), true),
                (want_impulse * n(1.5), false),
            ] {
                let settings = Settings {
                    gravity: Vector3::ZERO,
                    report_threshold: threshold,
                    ..Settings::default()
                };
                let mut a = make_body_with_mass(
                    shape.clone(),
                    n(3.0),
                    Vector3::new(-(half_x + n(0.005)), N::ZERO, N::ZERO),
                    Turn::IDENTITY,
                );
                a.linear = v(3.0, 0.0, 0.0);
                a.restitution = restitution;
                a.friction = N::ZERO;

                let mut b = make_body_with_mass(
                    shape.clone(),
                    N::ONE,
                    Vector3::new(half_x + n(0.005), N::ZERO, N::ZERO),
                    Turn::IDENTITY,
                );
                b.linear = v(-1.0, 0.0, 0.0);
                b.restitution = restitution;
                b.friction = N::ZERO;

                let mut bodies = vec![
                    BodyEntry {
                        id: StableId(1),
                        body: a,
                    },
                    BodyEntry {
                        id: StableId(2),
                        body: b,
                    },
                ];
                let mut contacts = Contacts::new();
                let mut step = BodyStep::new();
                let mut all_events = Vec::new();
                for tick in 0..10_u64 {
                    let mut evs = Vec::new();
                    step.step_with_level(
                        tick,
                        &settings,
                        &mut bodies,
                        None,
                        &mut contacts,
                        &mut evs,
                    )
                    .expect("step");
                    for ev in evs {
                        assert_eq!(ev.id, event_id(tick, ev.a, ev.partner, ev.kind));
                        all_events.push(ev);
                    }
                }
                let begin = all_events
                    .iter()
                    .find(|e| e.kind == ContactEventKind::Begin)
                    .expect("Begin event");
                assert_eq!(begin.a, StableId(1));
                assert_eq!(begin.partner, ContactPartner::Body(StableId(2)));
                assert_normal_within(name, begin.normal, v(1.0, 0.0, 0.0));
                assert!((begin.speed - n(4.0)).abs() <= n(0.02) * n(4.0));
                if name == "cuboid" {
                    assert!(begin.point.length() <= n(0.02));
                }

                let pressed: Vec<&ContactEvent> = all_events
                    .iter()
                    .filter(|e| e.kind == ContactEventKind::Pressed)
                    .collect();
                if expect_pressed {
                    assert!(!pressed.is_empty(), "{name}: expected Pressed");
                    assert!((pressed[0].impulse - want_impulse).abs() <= n(0.05) * want_impulse);
                } else {
                    assert!(pressed.is_empty(), "{name}: unexpected Pressed");
                }

                if restitution > N::ZERO {
                    let end = all_events
                        .iter()
                        .find(|e| e.kind == ContactEventKind::End)
                        .expect("End event");
                    assert_zero_geometry("head-on End", end);
                }
            }
        }
    }
}

#[test]
fn rolling_across_mesh_heightfield_and_separate_piece_seams() {
    let settings = Settings {
        report_threshold: N::ONE,
        ..Settings::default()
    };

    let mut pb = PieceBuilder::default();
    let mesh_src = MeshSource::new(
        vec![
            v(-5.0, 0.0, -5.0),
            v(-5.0, 0.0, 5.0),
            v(5.0, 0.0, 5.0),
            v(5.0, 0.0, -5.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .expect("mesh src");
    let mesh_level = FixedLevel::assemble(&[pb
        .mesh(0, &mesh_src, MeshPlacement::IDENTITY)
        .expect("mesh")]);

    let hf_level = FixedLevel::assemble(&[pb
        .heightfield(
            0,
            Heightfield::new(7, 7, n(1.5), v(-4.5, 0.0, -4.5), vec![N::ZERO; 49]).expect("hf"),
        )
        .expect("hf piece")]);

    for (label, level) in [("mesh", mesh_level), ("heightfield", hf_level)] {
        let mut s = make_body_with_mass(
            BodyShape::Sphere { radius: n(0.5) },
            N::ONE,
            v(-3.0, 0.5, 0.0),
            Turn::IDENTITY,
        );
        s.linear = v(4.0, 0.0, 0.0);
        s.friction = n(0.5);
        s.restitution = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: s,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let lv = LevelInput {
            level: &level,
            layers: 1,
            friction: n(0.5),
            restitution: N::ZERO,
            piece_ids: Some(&[42]),
        };
        let mut begins = 0;
        let mut ends = 0;
        for tick in 0..90_u64 {
            let mut evs = Vec::new();
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut evs,
            )
            .expect("step");
            for ev in evs {
                assert_eq!(ev.partner, ContactPartner::LevelPiece(42));
                match ev.kind {
                    ContactEventKind::Begin => begins += 1,
                    ContactEventKind::End => ends += 1,
                    ContactEventKind::Pressed => {}
                }
            }
        }
        assert_eq!(begins, 1, "{label}: expected 1 Begin");
        assert_eq!(ends, 0, "{label}: expected 0 End");

        bodies[0].body.position.y = n(3.0);
        bodies[0].body.linear = Vector3::ZERO;
        let mut evs = Vec::new();
        step.step_with_level(
            90,
            &settings,
            &mut bodies,
            Some(lv),
            &mut contacts,
            &mut evs,
        )
        .expect("lift");
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].kind, ContactEventKind::End);
        assert_eq!(evs[0].partner, ContactPartner::LevelPiece(42));
        assert_zero_geometry("lift End", &evs[0]);
    }

    let p0 = pb
        .solid_box(
            0,
            v(-2.5, -0.5, 0.0),
            [v(2.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 5.0)],
        )
        .expect("p0");
    let p1 = pb
        .solid_box(
            0,
            v(2.5, -0.5, 0.0),
            [v(2.5, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 5.0)],
        )
        .expect("p1");
    let two_piece_level = FixedLevel::assemble(&[p0, p1]);
    let mut s = make_body_with_mass(
        BodyShape::Sphere { radius: n(0.5) },
        N::ONE,
        v(-1.5, 0.5, 0.0),
        Turn::IDENTITY,
    );
    s.linear = v(3.0, 0.0, 0.0);
    s.friction = n(0.5);
    s.restitution = N::ZERO;
    let mut bodies = vec![BodyEntry {
        id: StableId(1),
        body: s,
    }];
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let lv = LevelInput {
        level: &two_piece_level,
        layers: 1,
        friction: n(0.5),
        restitution: N::ZERO,
        piece_ids: Some(&[100, 200]),
    };
    let mut ev_log = Vec::new();
    for tick in 0..70_u64 {
        let mut evs = Vec::new();
        step.step_with_level(
            tick,
            &settings,
            &mut bodies,
            Some(lv),
            &mut contacts,
            &mut evs,
        )
        .expect("step");
        ev_log.extend(evs);
    }
    assert!(ev_log.iter().any(|e| {
        e.kind == ContactEventKind::Begin && e.partner == ContactPartner::LevelPiece(200)
    }));
    assert!(ev_log.iter().any(|e| {
        e.kind == ContactEventKind::End && e.partner == ContactPartner::LevelPiece(100)
    }));
    assert!(!ev_log.iter().any(|e| e.kind == ContactEventKind::Pressed));
}

#[test]
fn split_landings_aggregate_impulse_while_contacts_retain_subshapes() {
    let settings = Settings {
        gravity: Vector3::ZERO,
        report_threshold: n(5.0),
        ..Settings::default()
    };

    // 1 kg cuboid striking flat at 6.0 m/s straddling a two-triangle FixedLevel mesh diagonal.
    {
        let mut pb = PieceBuilder::default();
        let src = MeshSource::new(
            vec![
                v(-5.0, 0.0, -5.0),
                v(-5.0, 0.0, 5.0),
                v(5.0, 0.0, 5.0),
                v(5.0, 0.0, -5.0),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
        )
        .expect("diag mesh");
        let level =
            FixedLevel::assemble(&[pb.mesh(0, &src, MeshPlacement::IDENTITY).expect("mesh")]);
        let mut b = make_body_with_mass(
            BodyShape::Cuboid {
                half_extents: v(0.5, 0.5, 0.5),
            },
            N::ONE,
            v(0.0, 0.51, 0.0),
            Turn::IDENTITY,
        );
        b.linear = v(0.0, -6.0, 0.0);
        b.restitution = N::ZERO;
        b.friction = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: b,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let lv = LevelInput {
            level: &level,
            layers: 1,
            friction: N::ZERO,
            restitution: N::ZERO,
            piece_ids: Some(&[7]),
        };
        let mut evs = Vec::new();
        step.step_with_level(0, &settings, &mut bodies, Some(lv), &mut contacts, &mut evs)
            .expect("step");
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, ContactEventKind::Begin);
        assert_eq!(evs[1].kind, ContactEventKind::Pressed);
        assert_normal_within("diag landing", evs[1].normal, v(0.0, -1.0, 0.0));
        assert!((evs[1].speed - n(6.0)).abs() <= n(0.02) * n(6.0));
        assert!((evs[1].impulse - n(6.0)).abs() <= n(0.05) * n(6.0));
        assert_eq!(contacts.entries().len(), 2);
        assert!(
            contacts
                .entries()
                .iter()
                .all(|e| e.solved_impulse > N::ZERO)
        );
    }

    // 1 kg two-part compound body landing symmetrically on both parts at 6.0 m/s against a static body.
    {
        let comp = CompoundShape::new(&[
            ShapePart {
                id: 1,
                shape: PartShape::Cuboid {
                    half_extents: v(0.3, 0.3, 0.3),
                },
                offset: v(-0.5, 0.0, 0.0),
                turn: UnitTurn::IDENTITY,
            },
            ShapePart {
                id: 2,
                shape: PartShape::Cuboid {
                    half_extents: v(0.3, 0.3, 0.3),
                },
                offset: v(0.5, 0.0, 0.0),
                turn: UnitTurn::IDENTITY,
            },
        ])
        .expect("comp");
        let mass = Mass::from_shape(&BodyShape::Compound(comp.clone()), N::ONE).expect("mass");
        let unit_mass = Mass {
            kilograms: N::ONE,
            centre: mass.centre,
            inertia: Inertia::cuboid(N::ONE, v(0.8, 0.3, 0.3)),
        };
        let mut mover = Body::dynamic(
            BodyShape::Compound(comp),
            unit_mass,
            v(0.0, 0.31, 0.0),
            Turn::IDENTITY,
        )
        .expect("mover");
        mover.linear = v(0.0, -6.0, 0.0);
        mover.restitution = N::ZERO;
        mover.friction = N::ZERO;

        let mut floor = Body::fixed(
            BodyShape::Cuboid {
                half_extents: v(5.0, 0.5, 5.0),
            },
            v(0.0, -0.5, 0.0),
            Turn::IDENTITY,
        )
        .expect("floor");
        floor.restitution = N::ZERO;
        floor.friction = N::ZERO;

        let mut bodies = vec![
            BodyEntry {
                id: StableId(1),
                body: mover,
            },
            BodyEntry {
                id: StableId(2),
                body: floor,
            },
        ];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut evs = Vec::new();
        step.step_with_level(0, &settings, &mut bodies, None, &mut contacts, &mut evs)
            .expect("step");
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, ContactEventKind::Begin);
        assert_eq!(evs[1].kind, ContactEventKind::Pressed);
        assert_normal_within("compound landing", evs[1].normal, v(0.0, -1.0, 0.0));
        assert!((evs[1].speed - n(6.0)).abs() <= n(0.02) * n(6.0));
        assert!((evs[1].impulse - n(6.0)).abs() <= n(0.05) * n(6.0));
        assert_eq!(contacts.entries().len(), 2);
        assert!(
            contacts
                .entries()
                .iter()
                .all(|e| e.solved_impulse > N::ZERO)
        );
    }
}

#[test]
fn floor_into_wall_separate_pieces() {
    let mut pb = PieceBuilder::default();
    let p_floor = pb
        .solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(10.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 10.0)],
        )
        .expect("p_floor");
    let p_wall = pb
        .solid_box(
            0,
            v(2.5, 2.0, 0.0),
            [v(0.5, 0.0, 0.0), v(0.0, 2.0, 0.0), v(0.0, 0.0, 10.0)],
        )
        .expect("p_wall");
    let separate_level = FixedLevel::assemble(&[p_floor, p_wall]);

    for threshold in [n(10.0), N::ONE] {
        let settings = Settings {
            report_threshold: threshold,
            ..Settings::default()
        };
        let mut b = make_body_with_mass(
            BodyShape::Cuboid {
                half_extents: v(0.5, 0.5, 0.5),
            },
            N::ONE,
            v(0.0, 0.5, 0.0),
            Turn::IDENTITY,
        );
        b.linear = v(5.0, 0.0, 0.0);
        b.friction = N::ZERO;
        b.restitution = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: b,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let lv = LevelInput {
            level: &separate_level,
            layers: 1,
            friction: N::ZERO,
            restitution: N::ZERO,
            piece_ids: Some(&[10, 20]),
        };

        let mut init_evs = Vec::new();
        step.step_with_level(
            0,
            &settings,
            &mut bodies,
            Some(lv),
            &mut contacts,
            &mut init_evs,
        )
        .expect("tick 0");

        let mut wall_begins = Vec::new();
        let mut wall_pressed = Vec::new();
        let mut floor_evs = Vec::new();
        for tick in 1..30_u64 {
            let mut evs = Vec::new();
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut evs,
            )
            .expect("step");
            for ev in evs {
                if ev.partner == ContactPartner::LevelPiece(20) {
                    if ev.kind == ContactEventKind::Begin {
                        wall_begins.push(ev);
                    } else if ev.kind == ContactEventKind::Pressed {
                        wall_pressed.push(ev);
                    }
                } else if ev.partner == ContactPartner::LevelPiece(10) {
                    floor_evs.push(ev);
                }
            }
        }
        assert_eq!(floor_evs.len(), 0);
        assert_eq!(wall_begins.len(), 1);
        if threshold > n(5.0) {
            assert_eq!(wall_pressed.len(), 0);
        } else {
            assert_ne!(wall_pressed.len(), 0);
            assert_normal_within("sep wall", wall_pressed[0].normal, v(1.0, 0.0, 0.0));
            assert!((wall_pressed[0].point.x - n(2.0)).abs() <= n(0.05));
            assert!((wall_pressed[0].speed - n(5.0)).abs() <= n(0.05) * n(5.0));
            let sum_imp = wall_pressed.iter().fold(N::ZERO, |acc, e| acc + e.impulse);
            assert!((sum_imp - n(5.0)).abs() <= n(0.05) * n(5.0));
        }
    }
}

#[test]
fn floor_into_wall_single_mesh_and_l_compound() {
    let mut pb = PieceBuilder::default();
    let room_src = MeshSource::new(
        vec![
            v(-5.0, 0.0, -5.0),
            v(-5.0, 0.0, 5.0),
            v(2.0, 0.0, 5.0),
            v(2.0, 0.0, -5.0),
            v(2.0, 4.0, 5.0),
            v(2.0, 4.0, -5.0),
        ],
        vec![[0, 1, 2], [0, 2, 3], [2, 4, 5], [2, 5, 3]],
    )
    .expect("room mesh");
    let room_level = FixedLevel::assemble(&[pb
        .mesh(0, &room_src, MeshPlacement::IDENTITY)
        .expect("room piece")]);

    let l_comp = CompoundShape::new(&[
        ShapePart {
            id: 1,
            shape: PartShape::Cuboid {
                half_extents: v(5.0, 0.5, 5.0),
            },
            offset: v(0.0, -0.5, 0.0),
            turn: UnitTurn::IDENTITY,
        },
        ShapePart {
            id: 2,
            shape: PartShape::Cuboid {
                half_extents: v(0.5, 2.0, 5.0),
            },
            offset: v(2.5, 2.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
    ])
    .expect("L compound");

    for use_room_mesh in [true, false] {
        let label = if use_room_mesh {
            "p_room"
        } else {
            "L_compound"
        };
        for threshold in [n(10.0), N::ONE] {
            let settings = Settings {
                report_threshold: threshold,
                ..Settings::default()
            };
            let mut b = make_body_with_mass(
                BodyShape::Cuboid {
                    half_extents: v(0.5, 0.5, 0.5),
                },
                N::ONE,
                v(0.0, 0.5, 0.0),
                Turn::IDENTITY,
            );
            b.linear = v(5.0, 0.0, 0.0);
            b.friction = N::ZERO;
            b.restitution = N::ZERO;

            let mut bodies = vec![BodyEntry {
                id: StableId(1),
                body: b,
            }];
            let lv = if use_room_mesh {
                Some(LevelInput {
                    level: &room_level,
                    layers: 1,
                    friction: N::ZERO,
                    restitution: N::ZERO,
                    piece_ids: Some(&[99]),
                })
            } else {
                let mut l_body = Body::fixed(
                    BodyShape::Compound(l_comp.clone()),
                    Vector3::ZERO,
                    Turn::IDENTITY,
                )
                .expect("L body");
                l_body.friction = N::ZERO;
                l_body.restitution = N::ZERO;
                bodies.push(BodyEntry {
                    id: StableId(2),
                    body: l_body,
                });
                None
            };

            let mut contacts = Contacts::new();
            let mut step = BodyStep::new();
            let mut init_evs = Vec::new();
            step.step_with_level(0, &settings, &mut bodies, lv, &mut contacts, &mut init_evs)
                .expect("tick 0");

            let mut late_begins = Vec::new();
            let mut late_pressed = Vec::new();
            for tick in 1..30_u64 {
                let mut evs = Vec::new();
                step.step_with_level(tick, &settings, &mut bodies, lv, &mut contacts, &mut evs)
                    .expect("step");
                for ev in evs {
                    match ev.kind {
                        ContactEventKind::Begin => late_begins.push(ev),
                        ContactEventKind::Pressed => late_pressed.push(ev),
                        ContactEventKind::End => {}
                    }
                }
            }
            assert_eq!(late_begins.len(), 0);
            if threshold > n(5.0) {
                assert_eq!(late_pressed.len(), 0);
            } else {
                assert_ne!(late_pressed.len(), 0);
                let first = &late_pressed[0];
                assert_normal_within(label, first.normal, v(1.0, 0.0, 0.0));
                assert!((first.point.x - n(2.0)).abs() <= n(0.05));
                assert!((first.speed - n(5.0)).abs() <= n(0.05) * n(5.0));
                let k = N::from_i32(i32::try_from(late_pressed.len()).expect("k"));
                let want_sum = n(5.0) + k * (n(9.81) / N::from_i32(60));
                let got_sum = late_pressed.iter().fold(N::ZERO, |acc, e| acc + e.impulse);
                assert!((got_sum - want_sum).abs() <= n(0.05) * want_sum);
            }
        }
    }
}

fn build_mixed_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let floor_box = pb
        .solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(10.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 10.0)],
        )
        .expect("floor");
    let slope_src = MeshSource::new(
        vec![
            v(3.0, 0.0, -2.0),
            v(3.0, 0.0, 2.0),
            v(7.0, 2.0, 2.0),
            v(7.0, 2.0, -2.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .expect("slope");
    let slope = pb
        .mesh(0, &slope_src, MeshPlacement::IDENTITY)
        .expect("slope piece");
    let hf = pb
        .heightfield(
            0,
            Heightfield::new(5, 5, N::ONE, v(-7.0, 0.0, -2.0), vec![N::ZERO; 25]).expect("hf"),
        )
        .expect("hf piece");
    FixedLevel::assemble(&[floor_box, slope, hf])
}

fn build_mixed_bodies(reverse: bool) -> Vec<BodyEntry> {
    let mut parts = vec![
        ShapePart {
            id: 1,
            shape: PartShape::Cuboid {
                half_extents: v(0.3, 0.3, 0.3),
            },
            offset: v(-0.35, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
        ShapePart {
            id: 2,
            shape: PartShape::Sphere { radius: n(0.3) },
            offset: v(0.35, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
    ];
    if reverse {
        parts.reverse();
    }
    let comp = CompoundShape::new(&parts).expect("comp");

    let mut b1 = Body::solid(
        BodyShape::Compound(comp.clone()),
        N::ONE,
        v(-1.0, 0.32, 0.0),
        Turn::IDENTITY,
    )
    .expect("b1");
    b1.linear = v(1.5, 0.0, 0.0);
    let mut b2 = Body::solid(
        BodyShape::Cuboid {
            half_extents: v(0.4, 0.4, 0.4),
        },
        N::ONE,
        v(5.0, 1.5, 0.0),
        Turn::IDENTITY,
    )
    .expect("b2");
    b2.friction = n(0.4);
    let mut b3 = Body::solid(
        BodyShape::Sphere { radius: n(0.35) },
        N::ONE,
        v(-5.0, 0.4, 0.0),
        Turn::IDENTITY,
    )
    .expect("b3");
    b3.linear = v(2.0, 0.0, 0.0);
    let sensor = Body::fixed(BodyShape::Compound(comp), v(0.0, 0.3, 0.0), Turn::IDENTITY)
        .expect("sensor")
        .with_sensor();

    let mut list = vec![
        BodyEntry {
            id: StableId(1),
            body: b1,
        },
        BodyEntry {
            id: StableId(2),
            body: b2,
        },
        BodyEntry {
            id: StableId(3),
            body: b3,
        },
        BodyEntry {
            id: StableId(4),
            body: sensor,
        },
    ];
    if reverse {
        list.reverse();
    }
    list
}

#[test]
fn mixed_scene_order_independence_rewind_and_mid_contact_sensor_restore() {
    let level = build_mixed_level();
    let settings = Settings {
        report_threshold: n(0.05),
        ..Settings::default()
    };
    let lv = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.4),
        restitution: n(0.2),
        piece_ids: Some(&[10, 20, 30]),
    };

    let mut bodies_fwd = build_mixed_bodies(false);
    let mut bodies_rev = build_mixed_bodies(true);
    let mut contacts_fwd = Contacts::new();
    let mut contacts_rev = Contacts::new();
    let mut step_fwd = BodyStep::new();
    let mut step_rev = BodyStep::new();

    let mut snap_tick: Option<usize> = None;
    let mut snap_bytes: Option<(Vec<u8>, Vec<u8>)> = None;
    let mut history_bodies: Vec<Vec<BodyEntry>> = Vec::new();
    let mut history_contacts: Vec<Contacts> = Vec::new();
    let mut straight_events: Vec<Vec<ContactEvent>> = Vec::new();
    let mut straight_states: Vec<(Vec<BodyEntry>, Contacts)> = Vec::new();

    for tick in 0..120_usize {
        let tick_u64 = u64::try_from(tick).expect("tick");
        let mut ev_fwd = Vec::new();
        let mut ev_rev = Vec::new();
        step_fwd
            .step_with_level(
                tick_u64,
                &settings,
                &mut bodies_fwd,
                Some(lv),
                &mut contacts_fwd,
                &mut ev_fwd,
            )
            .expect("fwd");
        step_rev
            .step_with_level(
                tick_u64,
                &settings,
                &mut bodies_rev,
                Some(lv),
                &mut contacts_rev,
                &mut ev_rev,
            )
            .expect("rev");

        let mut fwd_sorted = bodies_fwd.clone();
        let mut rev_sorted = bodies_rev.clone();
        fwd_sorted.sort_by_key(|e| e.id);
        rev_sorted.sort_by_key(|e| e.id);
        assert_eq!(fwd_sorted, rev_sorted);
        assert_eq!(contacts_fwd, contacts_rev);
        assert_eq!(ev_fwd, ev_rev);

        straight_events.push(ev_fwd);
        straight_states.push((fwd_sorted, contacts_fwd.clone()));
        history_bodies.push(bodies_fwd.clone());
        history_contacts.push(contacts_fwd.clone());

        if snap_tick.is_none()
            && !contacts_fwd.sensors().is_empty()
            && contacts_fwd.entries().iter().any(|e| {
                e.touching()
                    && e.kept().iter().any(|p| {
                        p.normal_impulse > N::ZERO
                            && (p.tangent_impulse[0] != N::ZERO || p.tangent_impulse[1] != N::ZERO)
                    })
            })
        {
            snap_tick = Some(tick);
            let mut b_bytes = StateBytes::new(1 << 20);
            b_bytes.record(|d| {
                u64::try_from(bodies_fwd.len()).expect("len").encode(d);
                for entry in &bodies_fwd {
                    entry.id.0.encode(d);
                    entry.body.encode(d);
                }
            });
            let mut c_bytes = StateBytes::new(1 << 20);
            c_bytes.record(|d| contacts_fwd.encode(d));
            snap_bytes = Some((
                b_bytes.into_bytes().expect("body bytes"),
                c_bytes.into_bytes().expect("contact bytes"),
            ));
        }
    }

    let snap_t = snap_tick.expect("scene must hit simultaneous cached contact + sensor overlap");
    let (b_buf, c_buf) = snap_bytes.expect("snapshot bytes");

    let mut b_reader = StateReader::new(&b_buf, 1 << 20).expect("body reader");
    let b_len = usize::try_from(u64::decode(&mut b_reader).expect("len")).expect("usize");
    let mut restored_bodies = Vec::with_capacity(b_len);
    for _ in 0..b_len {
        let id = StableId(u128::decode(&mut b_reader).expect("id"));
        let body = Body::decode(&mut b_reader).expect("body");
        restored_bodies.push(BodyEntry { id, body });
    }
    let mut c_reader = StateReader::new(&c_buf, 1 << 20).expect("contact reader");
    let mut restored_contacts = Contacts::decode(&mut c_reader).expect("contacts");
    assert_eq!(restored_contacts, straight_states[snap_t].1);

    let mut fresh_step = BodyStep::new();
    for tick in (snap_t + 1)..120_usize {
        let mut evs = Vec::new();
        fresh_step
            .step_with_level(
                u64::try_from(tick).expect("tick"),
                &settings,
                &mut restored_bodies,
                Some(lv),
                &mut restored_contacts,
                &mut evs,
            )
            .expect("restored step");
        let mut sorted = restored_bodies.clone();
        sorted.sort_by_key(|e| e.id);
        assert_eq!(sorted, straight_states[tick].0);
        assert_eq!(restored_contacts, straight_states[tick].1);
        assert_eq!(evs, straight_events[tick]);
    }

    let rewind_from = (snap_t + 8).min(119);
    let rewind_to = rewind_from - 8;
    let mut rw_bodies = history_bodies[rewind_to].clone();
    let mut rw_contacts = history_contacts[rewind_to].clone();
    for tick in (rewind_to + 1)..120_usize {
        let mut evs = Vec::new();
        step_fwd
            .step_with_level(
                u64::try_from(tick).expect("tick"),
                &settings,
                &mut rw_bodies,
                Some(lv),
                &mut rw_contacts,
                &mut evs,
            )
            .expect("rewind step");
        let mut sorted = rw_bodies.clone();
        sorted.sort_by_key(|e| e.id);
        assert_eq!(sorted, straight_states[tick].0);
        assert_eq!(rw_contacts, straight_states[tick].1);
        assert_eq!(evs, straight_events[tick]);
    }
}

#[test]
fn material_threshold_and_capacity_refusals_leave_state_unchanged() {
    let base_body = Body::solid(
        BodyShape::Sphere { radius: n(0.5) },
        N::ONE,
        v(0.0, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("base");

    assert_eq!(
        base_body.clone().with_material(n(-0.1), N::ZERO),
        Err(BodyError::InvalidFriction)
    );
    assert_eq!(
        base_body
            .clone()
            .with_material(N::literal(f32::NAN), N::ZERO),
        Err(BodyError::InvalidFriction)
    );
    assert_eq!(
        base_body.clone().with_material(n(0.5), n(-0.01)),
        Err(BodyError::InvalidRestitution)
    );
    assert_eq!(
        base_body.clone().with_material(n(0.5), n(1.01)),
        Err(BodyError::InvalidRestitution)
    );
    assert_eq!(
        base_body
            .clone()
            .with_material(n(0.5), N::literal(f32::INFINITY)),
        Err(BodyError::InvalidRestitution)
    );

    let mut step = BodyStep::new();
    let bodies = vec![
        BodyEntry {
            id: StableId(1),
            body: make_body_with_mass(
                BodyShape::Sphere { radius: n(0.5) },
                N::ONE,
                v(0.0, 0.0, 0.0),
                Turn::IDENTITY,
            ),
        },
        BodyEntry {
            id: StableId(2),
            body: make_body_with_mass(
                BodyShape::Sphere { radius: n(0.5) },
                N::ONE,
                v(0.9, 0.0, 0.0),
                Turn::IDENTITY,
            ),
        },
    ];
    let contacts = Contacts::new();
    let events: Vec<ContactEvent> = Vec::new();

    for bad_thresh in [n(-1.0), N::literal(f32::NAN)] {
        let mut b = bodies.clone();
        let mut c = contacts.clone();
        let mut e = events.clone();
        let bad_settings = Settings {
            report_threshold: bad_thresh,
            ..Settings::default()
        };
        assert_eq!(
            step.step_with_level(0, &bad_settings, &mut b, None, &mut c, &mut e),
            Err(StepError::Settings)
        );
        assert_eq!(b, bodies);
        assert_eq!(c, contacts);
        assert_eq!(e, events);
    }

    {
        let mut b = bodies.clone();
        b[0].body.friction = n(-0.5);
        let snap = b.clone();
        let mut c = contacts.clone();
        let mut e = events.clone();
        assert_eq!(
            step.step_with_level(0, &Settings::default(), &mut b, None, &mut c, &mut e),
            Err(StepError::Body(StableId(1)))
        );
        assert_eq!(b, snap);
        assert_eq!(c, contacts);
        assert_eq!(e, events);
    }

    {
        let mut b = bodies.clone();
        let mut c = contacts.clone();
        let mut e = events.clone();
        let cap_settings = Settings {
            max_contact_pairs: 0,
            ..Settings::default()
        };
        assert_eq!(
            step.step_with_level(0, &cap_settings, &mut b, None, &mut c, &mut e),
            Err(StepError::ContactPairCapacity { count: 1, limit: 0 })
        );
        assert_eq!(b, bodies);
        assert_eq!(c, contacts);
        assert_eq!(e, events);
    }

    {
        let mut b = bodies.clone();
        let mut c = contacts.clone();
        let mut e = events.clone();
        let cap_settings = Settings {
            max_events: 0,
            ..Settings::default()
        };
        assert_eq!(
            step.step_with_level(0, &cap_settings, &mut b, None, &mut c, &mut e),
            Err(StepError::EventCapacity { count: 1, limit: 0 })
        );
        assert_eq!(b, bodies);
        assert_eq!(c, contacts);
        assert_eq!(e, events);
    }
}
