//! WP4.2 contact physics tests: head-on impacts, bounces, awake rest, slopes, rolling,
//! bowled terrain and kinematic pushing.
mod seams;

use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, CompoundShape, Contacts, FixedLevel, Heightfield,
    Inertia, LevelInput, Mass, MeshPlacement, MeshSource, PartShape, PieceBuilder, Settings,
    ShapePart, Turn, UnitTurn, Vector3,
};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn n(x: f32) -> N {
    N::literal(x)
}

fn flat_box_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let p = pb
        .solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(50.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 50.0)],
        )
        .expect("floor box");
    FixedLevel::assemble(&[p])
}

fn flat_mesh_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let src = MeshSource::new(
        vec![
            v(-20.0, 0.0, -20.0),
            v(-20.0, 0.0, 20.0),
            v(20.0, 0.0, 20.0),
            v(20.0, 0.0, -20.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .expect("flat mesh source");
    let p = pb
        .mesh(0, &src, MeshPlacement::IDENTITY)
        .expect("flat mesh piece");
    FixedLevel::assemble(&[p])
}

fn flat_heightfield_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let hf = Heightfield::new(9, 9, n(2.0), v(-8.0, 0.0, -8.0), vec![N::ZERO; 81])
        .expect("flat heightfield");
    let p = pb.heightfield(0, hf).expect("hf piece");
    FixedLevel::assemble(&[p])
}

fn bowled_heightfield_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let mut heights = Vec::with_capacity(81);
    let c = n(0.08);
    for gz in 0..9_i32 {
        for gx in 0..9_i32 {
            let x = N::from_i32(gx - 4);
            let z = N::from_i32(gz - 4);
            heights.push(c * (x * x + z * z));
        }
    }
    let hf = Heightfield::new(9, 9, n(1.0), v(-4.0, 0.0, -4.0), heights).expect("bowled hf");
    let p = pb.heightfield(0, hf).expect("bowled piece");
    FixedLevel::assemble(&[p])
}

fn slope_345_box_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let t_x = v(0.8, -0.6, 0.0);
    let n_y = v(0.6, 0.8, 0.0);
    let t_z = v(0.0, 0.0, 1.0);
    let p = pb
        .solid_box(
            0,
            n_y * n(-0.5),
            [t_x * n(20.0), n_y * n(0.5), t_z * n(10.0)],
        )
        .expect("slope box");
    FixedLevel::assemble(&[p])
}

fn slope_345_mesh_level() -> FixedLevel {
    let mut pb = PieceBuilder::default();
    let t_x = v(0.8, -0.6, 0.0);
    let t_z = v(0.0, 0.0, 1.0);
    // The diagonal crosses the crate's line 1 m below its start.
    let c0 = t_x * n(-6.0) + t_z * n(-4.0);
    let c1 = t_x * n(-6.0) + t_z * n(4.0);
    let c2 = t_x * n(8.0) + t_z * n(4.0);
    let c3 = t_x * n(8.0) + t_z * n(-4.0);
    let src =
        MeshSource::new(vec![c0, c1, c2, c3], vec![[0, 1, 2], [0, 2, 3]]).expect("slope mesh");
    let p = pb
        .mesh(0, &src, MeshPlacement::IDENTITY)
        .expect("slope mesh piece");
    FixedLevel::assemble(&[p])
}

fn make_body_with_mass(shape: BodyShape, kg: N, pos: Vector3, turn: Turn) -> Body {
    let inertia = match &shape {
        BodyShape::Sphere { radius } => Inertia::sphere(kg, *radius),
        BodyShape::Capsule {
            half_height,
            radius,
        } => Inertia::capsule(kg, *half_height, *radius),
        BodyShape::Cuboid { half_extents } => Inertia::cuboid(kg, *half_extents),
        BodyShape::Compound(_) => unreachable!("use solid for compound"),
    };
    let mass = Mass {
        kilograms: kg,
        centre: Vector3::ZERO,
        inertia,
    };
    Body::dynamic(shape, mass, pos, turn).expect("dynamic body")
}

#[test]
fn head_on_impacts_analytic_velocities_and_momentum() {
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };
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
        for (restitution, want_va, want_vb) in [
            (N::ZERO, n(2.0), n(2.0)),
            (n(0.5), n(1.5), n(3.5)),
            (N::ONE, n(1.0), n(5.0)),
        ] {
            let mut a = make_body_with_mass(
                shape.clone(),
                n(3.0),
                Vector3::new(-(half_x + n(0.1)), N::ZERO, N::ZERO),
                Turn::IDENTITY,
            );
            a.linear = v(3.0, 0.0, 0.0);
            a.restitution = restitution;
            a.friction = N::ZERO;

            let mut b = make_body_with_mass(
                shape.clone(),
                N::ONE,
                Vector3::new(half_x + n(0.1), N::ZERO, N::ZERO),
                Turn::IDENTITY,
            );
            b.linear = v(-1.0, 0.0, 0.0);
            b.restitution = restitution;
            b.friction = N::ZERO;

            let p0 = n(3.0) * n(3.0) - N::ONE;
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
            let mut events = Vec::new();
            for tick in 0..20 {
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
            let va = bodies[0].body.linear.x;
            let vb = bodies[1].body.linear.x;
            let p1 = n(3.0) * va + vb;

            assert!(
                (va - want_va).abs() <= n(0.02) * want_va.abs().max(N::ONE),
                "{name}/e={restitution:?}: va={va:?} != {want_va:?}"
            );
            assert!(
                (vb - want_vb).abs() <= n(0.02) * want_vb.abs().max(N::ONE),
                "{name}/e={restitution:?}: vb={vb:?} != {want_vb:?}"
            );
            assert!(
                (p1 - p0).abs() <= n(0.001) * p0.abs(),
                "{name}/e={restitution:?}: momentum {p1:?} != {p0:?}"
            );
        }
    }
}

#[test]
fn sphere_drop_bounce_heights() {
    let level = flat_box_level();
    let settings = Settings::default();
    let lv = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.5),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };

    // e = 0: settles within 0.02 m with no rebound above 0.02 m.
    {
        let mut s = make_body_with_mass(
            BodyShape::Sphere { radius: n(0.5) },
            N::ONE,
            v(0.0, 4.5, 0.0),
            Turn::IDENTITY,
        );
        s.restitution = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: s,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        let mut touched = false;
        let mut max_rebound = N::ZERO;
        for tick in 0..180 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
            let clearance = bodies[0].body.position.y - n(0.5);
            if contacts.touching() > 0 {
                touched = true;
            }
            if touched {
                max_rebound = max_rebound.max(clearance);
            }
        }
        assert!(touched, "e=0 sphere must touch floor");
        let final_clearance = bodies[0].body.position.y - n(0.5);
        assert!(
            final_clearance.abs() <= n(0.02),
            "e=0 final {final_clearance:?}"
        );
        assert!(max_rebound <= n(0.02), "e=0 max rebound {max_rebound:?}");
    }

    // e = 0.5: rebounds between 0.8 m and 1.2 m.
    {
        let mut s = make_body_with_mass(
            BodyShape::Sphere { radius: n(0.5) },
            N::ONE,
            v(0.0, 4.5, 0.0),
            Turn::IDENTITY,
        );
        s.restitution = n(0.5);
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: s,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        let mut bounced = false;
        let mut peak = N::ZERO;
        let mut prev_vy = N::ZERO;
        for tick in 0..180 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
            let vy = bodies[0].body.linear.y;
            let clearance = bodies[0].body.position.y - n(0.5);
            if !bounced && vy > n(0.5) {
                bounced = true;
            }
            if bounced {
                peak = peak.max(clearance);
                if prev_vy > N::ZERO && vy <= N::ZERO {
                    break;
                }
            }
            prev_vy = vy;
        }
        assert!(
            peak >= n(0.8) && peak <= n(1.2),
            "e=0.5 rebound peak {peak:?} not in [0.8, 1.2]"
        );
    }

    // e = 1.0: first bounce within 5% of 4 m, fifth bounce within 5% of first.
    {
        let mut s = make_body_with_mass(
            BodyShape::Sphere { radius: n(0.5) },
            N::ONE,
            v(0.0, 4.5, 0.0),
            Turn::IDENTITY,
        );
        s.restitution = N::ONE;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: s,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        let mut peaks = Vec::new();
        let mut prev_vy = N::ZERO;
        for tick in 0..900 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
            let vy = bodies[0].body.linear.y;
            let clearance = bodies[0].body.position.y - n(0.5);
            if prev_vy > N::ZERO && vy <= N::ZERO {
                peaks.push(clearance);
                if peaks.len() == 5 {
                    break;
                }
            }
            prev_vy = vy;
        }
        assert_eq!(peaks.len(), 5, "expected 5 bounces, got {}", peaks.len());
        let first = peaks[0];
        let fifth = peaks[4];
        assert!(
            (first - n(4.0)).abs() <= n(0.2),
            "e=1 first bounce {first:?} not within 5% of 4.0"
        );
        assert!(
            (fifth - first).abs() <= n(0.05) * first,
            "e=1 fifth bounce {fifth:?} not within 5% of first {first:?}"
        );
    }
}

#[test]
fn awake_rest_for_600_ticks_on_box_mesh_and_heightfield() {
    let settings = Settings {
        sleep_delay: n(1_000.0),
        ..Settings::default()
    };
    let levels = [
        ("box", flat_box_level()),
        ("mesh", flat_mesh_level()),
        ("heightfield", flat_heightfield_level()),
    ];

    let compound = CompoundShape::new(&[
        ShapePart {
            id: 1,
            shape: PartShape::Cuboid {
                half_extents: v(0.4, 0.25, 0.4),
            },
            offset: v(-0.2, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
        ShapePart {
            id: 2,
            shape: PartShape::Cuboid {
                half_extents: v(0.4, 0.25, 0.4),
            },
            offset: v(0.2, 0.0, 0.0),
            turn: UnitTurn::IDENTITY,
        },
    ])
    .expect("compound");
    let yaw = Turn::new(n(0.923_879_5), N::ZERO, n(0.382_683_43), N::ZERO).expect("yaw");

    for (surf_name, level) in levels {
        let mut bodies = vec![
            BodyEntry {
                id: StableId(1),
                body: Body::solid(
                    BodyShape::Cuboid {
                        half_extents: v(0.5, 0.5, 0.5),
                    },
                    N::ONE,
                    v(-3.0, 0.55, 0.0),
                    Turn::IDENTITY,
                )
                .expect("cuboid"),
            },
            BodyEntry {
                id: StableId(2),
                body: Body::solid(
                    BodyShape::Capsule {
                        half_height: n(0.4),
                        radius: n(0.25),
                    },
                    N::ONE,
                    v(-1.0, 0.30, 0.0),
                    Turn::new(n(0.707_106_77), N::ZERO, N::ZERO, n(0.707_106_77)).expect("horiz"),
                )
                .expect("capsule"),
            },
            BodyEntry {
                id: StableId(3),
                body: Body::solid(
                    BodyShape::Sphere { radius: n(0.4) },
                    N::ONE,
                    v(1.0, 0.45, 0.0),
                    Turn::IDENTITY,
                )
                .expect("sphere"),
            },
            BodyEntry {
                id: StableId(4),
                body: Body::solid(
                    BodyShape::Compound(compound.clone()),
                    N::ONE,
                    v(3.0, 0.30, 0.0),
                    yaw,
                )
                .expect("compound"),
            },
        ];
        for b in &mut bodies {
            b.body.restitution = N::ZERO;
            b.body.friction = n(0.6);
        }
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        let lv = LevelInput {
            level: &level,
            layers: 1,
            friction: n(0.6),
            restitution: N::ZERO,
            piece_ids: None,
            materials: None,
        };

        let mut pos_at_300 = [Vector3::ZERO; 4];
        let mut max_drift = [N::ZERO; 4];
        let mut max_pen_late = N::ZERO;

        for tick in 0..600_u64 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
            if tick == 300 {
                for (i, b) in bodies.iter().enumerate() {
                    pos_at_300[i] = b.body.position;
                }
            }
            if tick >= 300 {
                max_pen_late = max_pen_late.max(step.stats().deepest);
                for (i, b) in bodies.iter().enumerate() {
                    let dx = b.body.position.x - pos_at_300[i].x;
                    let dz = b.body.position.z - pos_at_300[i].z;
                    max_drift[i] = max_drift[i].max((dx * dx + dz * dz).sqrt());
                }
            }
        }
        assert!(
            max_pen_late <= n(0.02),
            "{surf_name}: late penetration {max_pen_late:?} > 0.02"
        );
        for (i, b) in bodies.iter().enumerate() {
            let speed = b.body.linear.length();
            assert!(
                max_drift[i] < n(0.01),
                "{surf_name}/body {i}: horizontal drift {:?} >= 0.01",
                max_drift[i]
            );
            assert!(
                speed < n(0.05),
                "{surf_name}/body {i}: final speed {speed:?} >= 0.05"
            );
        }
    }
}

#[test]
fn slope_345_hold_and_slide_across_box_and_mesh_seam() {
    let settings = Settings::default();
    let slope_turn =
        Turn::new(n(0.948_683_3), N::ZERO, N::ZERO, n(-0.316_227_76)).expect("slope turn");
    let t_x = v(0.8, -0.6, 0.0);
    let n_y = v(0.6, 0.8, 0.0);

    for (label, level) in [
        ("box", slope_345_box_level()),
        ("mesh", slope_345_mesh_level()),
    ] {
        // 1. Hold at combined friction 0.9 for 300 ticks.
        {
            let start_pos = n_y * n(0.5);
            let mut b = Body::solid(
                BodyShape::Cuboid {
                    half_extents: v(0.5, 0.5, 0.5),
                },
                N::ONE,
                start_pos,
                slope_turn,
            )
            .expect("cuboid");
            b.friction = n(0.9);
            b.restitution = N::ZERO;
            let mut bodies = vec![BodyEntry {
                id: StableId(1),
                body: b,
            }];
            let mut contacts = Contacts::new();
            let mut step = BodyStep::new();
            let mut events = Vec::new();
            let lv = LevelInput {
                level: &level,
                layers: 1,
                friction: n(0.9),
                restitution: N::ZERO,
                piece_ids: None,
                materials: None,
            };
            for tick in 0..300 {
                step.step_with_level(
                    tick,
                    &settings,
                    &mut bodies,
                    Some(lv),
                    &mut contacts,
                    &mut events,
                )
                .expect("step");
            }
            let disp = (bodies[0].body.position - start_pos).length();
            assert!(disp <= n(0.02), "{label}/hold: drifted {disp:?}");
        }

        // 2. Slide at combined friction 0.25 over 60 ticks across the diagonal seam.
        {
            let start_pos = n_y * n(0.5);
            let mut b = Body::solid(
                BodyShape::Cuboid {
                    half_extents: v(0.5, 0.5, 0.5),
                },
                N::ONE,
                start_pos,
                slope_turn,
            )
            .expect("cuboid");
            b.friction = n(0.25);
            b.restitution = N::ZERO;
            let mut bodies = vec![BodyEntry {
                id: StableId(1),
                body: b,
            }];
            let mut contacts = Contacts::new();
            let mut step = BodyStep::new();
            let mut events = Vec::new();
            let lv = LevelInput {
                level: &level,
                layers: 1,
                friction: n(0.25),
                restitution: N::ZERO,
                piece_ids: None,
                materials: None,
            };
            let mut max_hop = N::ZERO;
            let mut max_lat = N::ZERO;
            let mut touched = std::collections::BTreeSet::new();
            for tick in 0..60 {
                step.step_with_level(
                    tick,
                    &settings,
                    &mut bodies,
                    Some(lv),
                    &mut contacts,
                    &mut events,
                )
                .expect("step");
                touched.extend(
                    contacts
                        .entries()
                        .iter()
                        .filter(|e| e.touching())
                        .map(|e| e.key),
                );
                let rel = bodies[0].body.position - start_pos;
                max_hop = max_hop.max(rel.dot(n_y).max(N::ZERO));
                max_lat = max_lat.max(rel.z.abs());
            }
            let triangles = if label == "mesh" { 2 } else { 1 };
            assert_eq!(
                touched.len(),
                triangles,
                "{label}/slide: crossed the diagonal"
            );
            let a_analytic = n(9.81) * (n(0.6) - n(0.25) * n(0.8));
            let v_analytic = a_analytic;
            let d_analytic = n(0.5) * a_analytic;
            let v_got = bodies[0].body.linear.dot(t_x);
            let d_got = (bodies[0].body.position - start_pos).dot(t_x);

            assert!(
                (v_got - v_analytic).abs() <= n(0.05) * v_analytic,
                "{label}/slide: speed {v_got:?} vs {v_analytic:?}"
            );
            assert!(
                (d_got - d_analytic).abs() <= n(0.08) * d_analytic,
                "{label}/slide: disp {d_got:?} vs {d_analytic:?}"
            );
            assert!(max_hop <= n(0.02), "{label}/slide: hop {max_hop:?}");
            assert!(max_lat <= n(0.02), "{label}/slide: lateral {max_lat:?}");
        }
    }
}

#[test]
fn rolling_sphere_and_capsule_on_flat_floor() {
    let settings = Settings::default();
    let flat = flat_box_level();
    let lv = LevelInput {
        level: &flat,
        layers: 1,
        friction: n(0.5),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };

    // Solid sphere (R = 0.5 m) at 3.5 m/s, zero spin, mu = 0.5 -> transitions to rolling at 2.5 m/s.
    {
        let mut s = Body::solid(
            BodyShape::Sphere { radius: n(0.5) },
            N::ONE,
            v(0.0, 0.5, 0.0),
            Turn::IDENTITY,
        )
        .expect("sphere");
        s.linear = v(3.5, 0.0, 0.0);
        s.friction = n(0.5);
        s.restitution = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: s,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        for tick in 0..60 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
        }
        let vx = bodies[0].body.linear.x;
        let rim = bodies[0].body.angular.length() * n(0.5);
        assert!(
            (vx - n(2.5)).abs() <= n(0.03) * n(2.5),
            "rolling sphere vx={vx:?}"
        );
        assert!(
            (rim - vx.abs()).abs() <= n(0.02) * vx.abs(),
            "rolling sphere rim={rim:?} vs {vx:?}"
        );
    }

    // Horizontal capsule rolling crosswise reaches |omega| * R within 3% of |v|.
    {
        let along_z =
            Turn::new(n(0.707_106_77), n(0.707_106_77), N::ZERO, N::ZERO).expect("along z");
        let mut c = Body::solid(
            BodyShape::Capsule {
                half_height: n(0.5),
                radius: n(0.25),
            },
            N::ONE,
            v(0.0, 0.25, 0.0),
            along_z,
        )
        .expect("capsule");
        c.linear = v(3.0, 0.0, 0.0);
        c.friction = n(0.5);
        c.restitution = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: c,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        for tick in 0..60 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
        }
        let vx = bodies[0].body.linear.x.abs();
        let rim = bodies[0].body.angular.length() * n(0.25);
        assert!(vx > N::ONE, "capsule vx={vx:?}");
        assert!(
            (rim - vx).abs() <= n(0.03) * vx,
            "rolling capsule rim={rim:?} vs {vx:?}"
        );
    }
}

#[test]
fn bowled_heightfield_roll_and_slide_to_basin() {
    let settings = Settings::default();
    let bowl = bowled_heightfield_level();
    let lv = LevelInput {
        level: &bowl,
        layers: 1,
        friction: n(0.15),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };
    let rim_h = n(0.08) * n(2.8) * n(2.8);
    let specs = [
        (
            "sphere",
            BodyShape::Sphere { radius: n(0.35) },
            Vector3::new(n(2.8), rim_h + n(0.45), n(0.2)),
            Turn::IDENTITY,
        ),
        (
            "capsule",
            BodyShape::Capsule {
                half_height: n(0.3),
                radius: n(0.25),
            },
            Vector3::new(n(-2.8), rim_h + n(0.35), n(-0.2)),
            Turn::new(n(0.707_106_77), n(0.707_106_77), N::ZERO, N::ZERO).expect("along z"),
        ),
        (
            "cuboid",
            BodyShape::Cuboid {
                half_extents: v(0.25, 0.25, 0.25),
            },
            Vector3::new(n(0.2), rim_h + n(0.35), n(2.8)),
            Turn::IDENTITY,
        ),
    ];

    for (name, shape, start_pos, turn) in specs {
        let mut b = Body::solid(shape, N::ONE, start_pos, turn)
            .expect("bowl body")
            .with_damping(N::ONE, N::ONE)
            .expect("damping");
        b.friction = n(0.15);
        b.restitution = N::ZERO;
        let mut bodies = vec![BodyEntry {
            id: StableId(1),
            body: b,
        }];
        let mut contacts = Contacts::new();
        let mut step = BodyStep::new();
        let mut events = Vec::new();
        for tick in 0..600 {
            step.step_with_level(
                tick,
                &settings,
                &mut bodies,
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
        }
        let pos = bodies[0].body.position;
        let t = bodies[0].body.turn;
        // The body's lowest points, each held to the ground under that point: on a slope the
        // ground under the centre stands higher than the ground under the downhill corner.
        let low_points: Vec<Vector3> = match bodies[0].body.shape() {
            BodyShape::Sphere { radius } => vec![Vector3::new(pos.x, pos.y - *radius, pos.z)],
            BodyShape::Capsule {
                half_height,
                radius,
            } => [-N::ONE, N::ONE]
                .into_iter()
                .map(|end| {
                    let middle = pos + t.rotate(Vector3::new(N::ZERO, *half_height * end, N::ZERO));
                    Vector3::new(middle.x, middle.y - *radius, middle.z)
                })
                .collect(),
            BodyShape::Cuboid { half_extents: e } => (0..8)
                .map(|corner| {
                    let pick = |bit: i32, half: N| if corner & bit == 0 { -half } else { half };
                    pos + t.rotate(Vector3::new(pick(1, e.x), pick(2, e.y), pick(4, e.z)))
                })
                .collect(),
            BodyShape::Compound(_) => unreachable!(),
        };
        let clearance = low_points
            .into_iter()
            .map(|at| {
                let ground = bowl
                    .ground_height(at.x, at.z, 1)
                    .expect("ground_height")
                    .expect("inside bowl");
                at.y - ground
            })
            .fold(N::from_i32(9), N::min);
        let speed = bodies[0].body.linear.length();
        let r_basin = (pos.x * pos.x + pos.z * pos.z).sqrt();

        assert!(r_basin < n(2.2), "bowl/{name}: r={r_basin:?}");
        assert!(
            clearance.abs() <= n(0.03),
            "bowl/{name}: {clearance:?} off the ground"
        );
        assert!(speed < n(0.1), "bowl/{name}: final speed {speed:?}");
    }
}

#[test]
fn kinematic_cuboid_pushes_dynamic_cuboid_sphere_and_capsule() {
    let level = flat_box_level();
    let settings = Settings::default();
    let lv = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.2),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };

    let shapes = [
        (
            "cuboid",
            BodyShape::Cuboid {
                half_extents: v(0.4, 0.4, 0.4),
            },
            v(1.2, 0.4, 0.0),
            Turn::IDENTITY,
        ),
        (
            "sphere",
            BodyShape::Sphere { radius: n(0.4) },
            v(1.2, 0.4, 0.0),
            Turn::IDENTITY,
        ),
        (
            "capsule",
            BodyShape::Capsule {
                half_height: n(0.3),
                radius: n(0.25),
            },
            v(1.2, 0.55, 0.0),
            Turn::IDENTITY,
        ),
    ];

    for (name, shape, dyn_pos, dyn_turn) in shapes {
        let mut pusher = Body::kinematic(
            BodyShape::Cuboid {
                half_extents: v(0.5, 0.5, 0.5),
            },
            v(0.0, 0.5, 0.0),
            Turn::IDENTITY,
        )
        .expect("pusher");
        pusher.linear = v(2.0, 0.0, 0.0);

        let mut target = Body::solid(shape, N::ONE, dyn_pos, dyn_turn).expect("target");
        target.friction = n(0.2);
        target.restitution = N::ZERO;

        let mut bodies = vec![
            BodyEntry {
                id: StableId(1),
                body: pusher,
            },
            BodyEntry {
                id: StableId(2),
                body: target,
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
                Some(lv),
                &mut contacts,
                &mut events,
            )
            .expect("step");
        }
        assert!(
            (bodies[0].body.linear.x - n(2.0)).abs() < n(1.0e-5),
            "kinematic/{name}: pusher lost velocity"
        );
        assert!(
            (bodies[0].body.position.x - n(2.0)).abs() < n(1.0e-3),
            "kinematic/{name}: pusher pose drifted"
        );
        assert!(
            bodies[1].body.position.x > n(2.5),
            "kinematic/{name}: dynamic body was not pushed"
        );
    }
}

/// What a tool draws: a crate on the ground and a second on top of it, with the weight at each place.
#[test]
fn a_step_says_where_things_press_and_how_hard() {
    let level = flat_box_level();
    let crate_at = |id, y| BodyEntry {
        id: StableId(id),
        body: make_body_with_mass(
            BodyShape::Cuboid {
                half_extents: v(0.5, 0.5, 0.5),
            },
            n(100.0),
            v(0.0, y, 0.0),
            Turn::IDENTITY,
        ),
    };
    let mut bodies = vec![crate_at(1, 0.5), crate_at(2, 1.5)];
    let (mut contacts, mut step) = (Contacts::new(), BodyStep::new());
    let settings = Settings::default();
    let ground = LevelInput {
        level: &level,
        layers: 1,
        friction: n(0.6),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };
    for tick in 0..30 {
        let events = &mut Vec::new();
        step.step_with_level(
            tick,
            &settings,
            &mut bodies,
            Some(ground),
            &mut contacts,
            events,
        )
        .expect("step");
    }
    let carried = |height: f32| {
        let here = step
            .presses(settings.tick)
            .filter(|press| (press.point.y - n(height)).abs() < n(0.05));
        here.fold(N::ZERO, |sum, press| {
            assert!(press.normal.y.abs() > n(0.99), "{press:?}");
            sum + press.load
        })
    };
    let (ground, between) = (carried(0.0), carried(1.0));
    assert!((ground - n(1962.0)).abs() < n(20.0), "{ground:?} N");
    assert!((between - n(981.0)).abs() < n(10.0), "{between:?} N");
}
