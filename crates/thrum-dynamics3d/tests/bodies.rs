//! WP3.2 rigid-body dynamics tests: mass/inertia, static/kinematic/dynamic motion,
//! forces/torques/impulses/damping, determinism/rewind/restore and refusals.

use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyError, BodyShape, BodyStep, CompoundShape, Contacts, Inertia, Mass,
    PartShape, Settings, ShapePart, StepError, Turn, UnitTurn, Vector3,
};
use thrum_sim3d::{DOMAIN_BOUND, RayMode};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn turn(w: f32, x: f32, y: f32, z: f32) -> Turn {
    Turn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("unit turn")
}

fn uturn(w: f32, x: f32, y: f32, z: f32) -> UnitTurn {
    UnitTurn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("unit turn")
}

fn close_rel(got: N, expected: N, rel_tol: N) {
    let scale = expected.abs().max(N::literal(1e-6));
    let err = (got - expected).abs() / scale;
    assert!(
        err <= rel_tol,
        "got {got:?}, expected {expected:?} (rel err {err:?} > {rel_tol:?})"
    );
}

fn close_vec_rel(got: Vector3, expected: Vector3, rel_tol: N) {
    let scale = expected.length().max(N::literal(1e-6));
    let err = (got - expected).length() / scale;
    assert!(
        err <= rel_tol,
        "got {got:?}, expected {expected:?} (rel err {err:?} > {rel_tol:?})"
    );
}

fn asymmetric_compound(reversed: bool) -> CompoundShape {
    let mut parts = [
        ShapePart {
            id: 10,
            shape: PartShape::Sphere {
                radius: N::literal(0.4),
            },
            offset: v(-0.7, 0.3, 0.25),
            turn: UnitTurn::IDENTITY,
        },
        ShapePart {
            id: 20,
            shape: PartShape::Capsule {
                half_height: N::literal(0.6),
                radius: N::literal(0.25),
            },
            offset: v(0.45, -0.5, 0.35),
            turn: uturn(0.7, 0.4, -0.3, 0.5),
        },
        ShapePart {
            id: 30,
            shape: PartShape::Cuboid {
                half_extents: v(0.5, 0.3, 0.2),
            },
            offset: v(0.25, 0.6, -0.45),
            turn: uturn(0.6, -0.5, 0.4, 0.45),
        },
    ];
    if reversed {
        parts.reverse();
    }
    CompoundShape::new(&parts).expect("valid asymmetric compound")
}

/// (1) Mass, composite centre of mass and symmetric 3x3 inertia tensor from positive density
/// match closed-form formulas within 0.1% for sphere, capsule, cuboid and asymmetric compound,
/// unchanged when part order is reversed.
#[test]
fn mass_centre_and_inertia_from_density() {
    let density = N::literal(2.5);
    let pi = N::literal(std::f32::consts::PI);
    let tol = N::literal(0.001);

    // Sphere
    let r = N::literal(0.6);
    let sphere_mass = Mass::from_shape(&BodyShape::Sphere { radius: r }, density).expect("sphere");
    let exp_m = density * (N::from_i32(4) * pi * r * r * r / N::from_i32(3));
    let exp_i = N::from_i32(2) * exp_m * r * r / N::from_i32(5);
    close_rel(sphere_mass.kilograms, exp_m, tol);
    assert_eq!(sphere_mass.centre, Vector3::ZERO);
    close_rel(sphere_mass.inertia.xx, exp_i, tol);
    close_rel(sphere_mass.inertia.yy, exp_i, tol);
    close_rel(sphere_mass.inertia.zz, exp_i, tol);
    assert_eq!(sphere_mass.inertia.xy, N::ZERO);
    assert_eq!(sphere_mass.inertia.xz, N::ZERO);
    assert_eq!(sphere_mass.inertia.yz, N::ZERO);

    // Capsule: cylinder (height 2h) + two hemispheres shifted by parallel-axis theorem.
    let hh = N::literal(0.8);
    let cr = N::literal(0.3);
    let cap_mass = Mass::from_shape(
        &BodyShape::Capsule {
            half_height: hh,
            radius: cr,
        },
        density,
    )
    .expect("capsule");
    let m_cyl = density * (N::from_i32(2) * pi * cr * cr * hh);
    let m_hemi = density * (N::from_i32(2) * pi * cr * cr * cr / N::from_i32(3));
    let exp_cap_m = m_cyl + N::from_i32(2) * m_hemi;
    let iy_cyl = m_cyl * cr * cr / N::from_i32(2);
    let ix_cyl = m_cyl * (N::from_i32(3) * cr * cr + N::from_i32(4) * hh * hh) / N::from_i32(12);
    // Single hemisphere about its own centroid: Iy = 2/5 m r^2, Ix = (2/5 - 9/64) m r^2,
    // centroid at y = h + 3r/8.
    let iy_hemi = N::from_i32(2) * m_hemi * cr * cr / N::from_i32(5);
    let ix_hemi_com =
        (N::from_i32(2) / N::from_i32(5) - N::from_i32(9) / N::from_i32(64)) * m_hemi * cr * cr;
    let d_hemi = hh + N::from_i32(3) * cr / N::from_i32(8);
    let ix_hemi_shifted = ix_hemi_com + m_hemi * d_hemi * d_hemi;
    let exp_cap_iy = iy_cyl + N::from_i32(2) * iy_hemi;
    let exp_cap_ix = ix_cyl + N::from_i32(2) * ix_hemi_shifted;
    close_rel(cap_mass.kilograms, exp_cap_m, tol);
    assert_eq!(cap_mass.centre, Vector3::ZERO);
    close_rel(cap_mass.inertia.xx, exp_cap_ix, tol);
    close_rel(cap_mass.inertia.yy, exp_cap_iy, tol);
    close_rel(cap_mass.inertia.zz, exp_cap_ix, tol);

    // Cuboid
    let he = v(0.5, 0.3, 0.7);
    let box_mass =
        Mass::from_shape(&BodyShape::Cuboid { half_extents: he }, density).expect("cuboid");
    let exp_box_m = density * N::from_i32(8) * he.x * he.y * he.z;
    close_rel(box_mass.kilograms, exp_box_m, tol);
    assert_eq!(box_mass.centre, Vector3::ZERO);
    let third = exp_box_m / N::from_i32(3);
    close_rel(
        box_mass.inertia.xx,
        third * (he.y * he.y + he.z * he.z),
        tol,
    );
    close_rel(
        box_mass.inertia.yy,
        third * (he.x * he.x + he.z * he.z),
        tol,
    );
    close_rel(
        box_mass.inertia.zz,
        third * (he.x * he.x + he.y * he.y),
        tol,
    );

    // Asymmetric compound of turned and offset parts (off-diagonal inertia products included).
    let comp_fwd = asymmetric_compound(false);
    let comp_rev = asymmetric_compound(true);
    let m_fwd = Mass::from_shape(&BodyShape::Compound(comp_fwd.clone()), density).expect("fwd");
    let m_rev = Mass::from_shape(&BodyShape::Compound(comp_rev), density).expect("rev");
    assert_eq!(m_fwd, m_rev);

    // Independent closed-form check over the three parts.
    let p0 = Mass::from_shape(
        &BodyShape::Sphere {
            radius: N::literal(0.4),
        },
        density,
    )
    .expect("p0");
    let p1 = Mass::from_shape(
        &BodyShape::Capsule {
            half_height: N::literal(0.6),
            radius: N::literal(0.25),
        },
        density,
    )
    .expect("p1");
    let p2 = Mass::from_shape(
        &BodyShape::Cuboid {
            half_extents: v(0.5, 0.3, 0.2),
        },
        density,
    )
    .expect("p2");

    let parts = comp_fwd.parts();
    let part_masses = [p0.kilograms, p1.kilograms, p2.kilograms];
    let part_inertias = [p0.inertia, p1.inertia, p2.inertia];
    let exp_total_m = part_masses[0] + part_masses[1] + part_masses[2];
    let exp_com = (parts[0].offset * part_masses[0]
        + parts[1].offset * part_masses[1]
        + parts[2].offset * part_masses[2])
        / exp_total_m;

    let mut exp_inertia = Inertia::default();
    for i in 0..3 {
        let q = Turn::from(parts[i].turn);
        let rot_i = part_inertias[i].rotated(q);
        let d = parts[i].offset - exp_com;
        exp_inertia = exp_inertia.combined(rot_i.shifted(part_masses[i], d));
    }

    close_rel(m_fwd.kilograms, exp_total_m, tol);
    close_vec_rel(m_fwd.centre, exp_com, tol);
    // Confirm off-diagonal products are genuinely non-zero and match closed form.
    assert!(m_fwd.inertia.xy.abs() > N::literal(0.01));
    assert!(m_fwd.inertia.xz.abs() > N::literal(0.01));
    assert!(m_fwd.inertia.yz.abs() > N::literal(0.01));
    close_rel(m_fwd.inertia.xx, exp_inertia.xx, tol);
    close_rel(m_fwd.inertia.yy, exp_inertia.yy, tol);
    close_rel(m_fwd.inertia.zz, exp_inertia.zz, tol);
    close_rel(m_fwd.inertia.xy, exp_inertia.xy, tol);
    close_rel(m_fwd.inertia.xz, exp_inertia.xz, tol);
    close_rel(m_fwd.inertia.yz, exp_inertia.yz, tol);
}

/// (2) Over 60 ticks at 60 Hz in 9.81 m/s^2 downward gravity: static, kinematic, and dynamic
/// bodies with gravity_scale in {0, 0.5, 1, -1} (including turned asymmetric compound bodies
/// from rest and with initial spin).
#[test]
fn static_kinematic_and_dynamic_gravity_motion() {
    let settings = Settings::default(); // 60 Hz, 4 substeps, gravity (0, -9.81, 0)
    let g = N::literal(-9.81);

    // Static body with non-zero velocity fields and applied force, torque, impulse.
    let mut static_body = Body::fixed(
        BodyShape::Cuboid {
            half_extents: v(0.5, 0.5, 0.5),
        },
        v(-50.0, 2.0, 0.0),
        turn(0.8, 0.0, 0.6, 0.0),
    )
    .expect("static");
    static_body.linear = v(3.0, -2.0, 1.0);
    static_body.angular = v(1.0, 2.0, -1.5);
    let static_pos0 = static_body.position;
    let static_turn0 = static_body.turn;
    let static_lin0 = static_body.linear;
    let static_ang0 = static_body.angular;

    // Kinematic body near the origin so f32 translation fits 2^-16 m.
    let mut kin_body = Body::kinematic(
        BodyShape::Capsule {
            half_height: N::literal(0.5),
            radius: N::literal(0.25),
        },
        v(0.25, -0.5, 0.125),
        Turn::IDENTITY,
    )
    .expect("kinematic");
    kin_body.linear = v(2.0, -1.0, 0.5);
    kin_body.angular = v(0.0, 1.5, 0.0);
    let kin_pos0 = kin_body.position;
    let kin_turn0 = kin_body.turn;

    let mut bodies = vec![
        BodyEntry {
            id: StableId(1),
            body: static_body,
        },
        BodyEntry {
            id: StableId(2),
            body: kin_body,
        },
    ];

    // Dynamic bodies for gravity_scale = 0, 0.5, 1, -1: turned asymmetric compound,
    // both from rest and with initial angular velocity (1, -2, 0.5).
    let scales = [N::ZERO, N::literal(0.5), N::ONE, N::literal(-1.0)];
    let compound = BodyShape::Compound(asymmetric_compound(false));
    let init_turn = turn(0.7, 0.3, -0.5, 0.4);
    let init_v0 = v(1.5, 0.5, -0.75);
    let mut expected_meta = Vec::new();
    let mut next_id = 10_u128;
    for (idx, &scale) in scales.iter().enumerate() {
        for &with_spin in &[false, true] {
            let x = N::from_i32(
                40 + i32::try_from(idx).expect("idx") * 30 + if with_spin { 15 } else { 0 },
            );
            let mut b = Body::solid(
                compound.clone(),
                N::literal(1.5),
                Vector3::new(x, N::literal(10.0), N::ZERO),
                init_turn,
            )
            .expect("dynamic compound");
            b.gravity_scale = scale;
            b.linear = init_v0;
            if with_spin {
                b.angular = v(1.0, -2.0, 0.5);
            }
            let com0 = b.centre();
            let id = StableId(next_id);
            next_id += 1;
            expected_meta.push((id, scale, with_spin, com0));
            bodies.push(BodyEntry { id, body: b });
        }
    }

    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    for _ in 0..60 {
        // Apply forces/torques/impulses to static and kinematic every tick to prove they ignore them.
        bodies[0].body.apply_force(v(100.0, 50.0, -25.0));
        bodies[0].body.apply_torque(v(10.0, -20.0, 30.0));
        bodies[0].body.apply_impulse(v(5.0, 5.0, 5.0));
        bodies[1].body.apply_force(v(100.0, 50.0, -25.0));
        bodies[1].body.apply_torque(v(10.0, -20.0, 30.0));
        bodies[1].body.apply_impulse(v(5.0, 5.0, 5.0));
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("step");
    }

    // Check static body.
    assert_eq!(bodies[0].body.position, static_pos0);
    assert_eq!(bodies[0].body.turn, static_turn0);
    assert_eq!(bodies[0].body.linear, static_lin0);
    assert_eq!(bodies[0].body.angular, static_ang0);

    // Check kinematic body.
    let exp_kin_pos = kin_pos0 + v(2.0, -1.0, 0.5);
    assert!(
        (bodies[1].body.position - exp_kin_pos).length() <= N::ONE / N::from_i32(1 << 16),
        "kinematic position {:?} vs expected {:?}",
        bodies[1].body.position,
        exp_kin_pos
    );
    assert_ne!(bodies[1].body.turn, kin_turn0);
    assert!(bodies[1].body.turn.is_unit());
    assert_eq!(bodies[1].body.linear, v(2.0, -1.0, 0.5));
    assert_eq!(bodies[1].body.angular, v(0.0, 1.5, 0.0));

    // Check dynamic compound bodies.
    let half = N::ONE / N::from_i32(2);
    for (id, scale, with_spin, com0) in expected_meta {
        let b = &bodies.iter().find(|e| e.id == id).expect("body").body;
        let accel = Vector3::new(N::ZERO, g * scale, N::ZERO);
        let exp_v = init_v0 + accel;
        let exp_disp = init_v0 + accel * half;
        let got_disp = b.centre() - com0;
        close_vec_rel(b.linear, exp_v, N::literal(0.001));
        close_vec_rel(got_disp, exp_disp, N::literal(0.01));
        if with_spin {
            assert_eq!(b.angular, v(1.0, -2.0, 0.5));
            assert_ne!(b.turn, init_turn);
            assert!(b.turn.is_unit());
        } else {
            assert_eq!(b.angular, Vector3::ZERO);
            assert_eq!(b.turn, init_turn);
        }
    }
}

/// (3) Zero-gravity forces (at COM and at body origin with offset COM), pure torque,
/// off-centre impulse on a turned compound body, force/torque clearing, and damping.
#[test]
fn forces_torques_impulses_and_damping() {
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };
    let dt = settings.tick;
    let compound = BodyShape::Compound(asymmetric_compound(false));
    let q = turn(0.7, 0.3, -0.5, 0.4);

    // Constant force F at COM for 60 ticks.
    let force = v(3.0, -2.0, 4.5);
    let mut b_com =
        Body::solid(compound.clone(), N::literal(1.5), v(0.0, 0.0, 0.0), q).expect("compound");
    let mass = b_com.mass();
    let mut entries = [BodyEntry {
        id: StableId(1),
        body: b_com.clone(),
    }];
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    for _ in 0..60 {
        entries[0].body.apply_force(force);
        step.step(&settings, &mut entries, &mut contacts)
            .expect("step");
    }
    close_vec_rel(entries[0].body.linear, force / mass, N::literal(0.001));
    assert_eq!(entries[0].body.angular, Vector3::ZERO);

    // Forces and torques are cleared at the end of the step.
    let lin_after = entries[0].body.linear;
    step.step(&settings, &mut entries, &mut contacts)
        .expect("coast step");
    assert_eq!(entries[0].body.linear, lin_after);

    // Same force F applied at body's origin when COM is offset -> angular velocity over 1 step.
    let origin = v(2.0, -1.0, 3.0);
    b_com.position = origin;
    let c_world = b_com.centre();
    assert!((origin - c_world).length() > N::literal(0.01));
    let expected_w_origin = b_com.apply_inverse_inertia((origin - c_world).cross(force)) * dt;
    let mut entries_origin = [BodyEntry {
        id: StableId(2),
        body: b_com.clone(),
    }];
    entries_origin[0].body.apply_force_at(force, origin);
    step.step(&settings, &mut entries_origin, &mut contacts)
        .expect("origin force step");
    close_vec_rel(
        entries_origin[0].body.angular,
        expected_w_origin,
        N::literal(0.005),
    );

    // Pure torque tau over 1 step from rest.
    let torque = v(1.2, -0.8, 0.6);
    let expected_w_tau = b_com.apply_inverse_inertia(torque) * dt;
    let mut entries_tau = [BodyEntry {
        id: StableId(3),
        body: b_com.clone(),
    }];
    entries_tau[0].body.apply_torque(torque);
    step.step(&settings, &mut entries_tau, &mut contacts)
        .expect("torque step");
    close_vec_rel(
        entries_tau[0].body.angular,
        expected_w_tau,
        N::literal(0.005),
    );
    assert_eq!(entries_tau[0].body.linear, Vector3::ZERO);
    // Torque cleared after step.
    let w_after_tau = entries_tau[0].body.angular;
    step.step(&settings, &mut entries_tau, &mut contacts)
        .expect("coast after torque");
    assert_eq!(entries_tau[0].body.angular, w_after_tau);

    // Off-centre impulse J at world point p on a turned compound body.
    let impulse = v(-2.0, 3.5, 1.25);
    let point = origin + v(0.8, -0.4, 0.6);
    let mut b_imp = b_com.clone();
    let exp_dv = impulse / b_imp.mass();
    let exp_dw = b_imp.apply_inverse_inertia((point - b_imp.centre()).cross(impulse));
    b_imp.apply_impulse_at(impulse, point);
    close_vec_rel(b_imp.linear, exp_dv, N::literal(0.001));
    close_vec_rel(b_imp.angular, exp_dw, N::literal(0.001));

    // Damping: 1.0 s^-1 monotonically reduces speed and spin over 60 ticks to exp(-1) within 2%,
    // without reversing direction; zero damping preserves both bit-for-bit.
    let v0 = v(4.0, -2.0, 3.0);
    let w0 = v(-1.5, 2.5, -1.0);
    let mut damped = b_com
        .clone()
        .with_damping(N::ONE, N::ONE)
        .expect("valid damping");
    damped.linear = v0;
    damped.angular = w0;
    let mut undamped = b_com;
    undamped.position = v(100.0, 0.0, 0.0);
    undamped.linear = v0;
    undamped.angular = w0;

    let mut damp_entries = [
        BodyEntry {
            id: StableId(10),
            body: damped,
        },
        BodyEntry {
            id: StableId(11),
            body: undamped,
        },
    ];
    let mut prev_speed = v0.length();
    let mut prev_spin = w0.length();
    for _ in 0..60 {
        step.step(&settings, &mut damp_entries, &mut contacts)
            .expect("damping step");
        let cur_v = damp_entries[0].body.linear;
        let cur_w = damp_entries[0].body.angular;
        let cur_speed = cur_v.length();
        let cur_spin = cur_w.length();
        assert!(cur_speed < prev_speed, "speed must decrease monotonically");
        assert!(cur_spin < prev_spin, "spin must decrease monotonically");
        assert!(cur_v.dot(v0) > N::ZERO, "linear velocity must not reverse");
        assert!(cur_w.dot(w0) > N::ZERO, "angular velocity must not reverse");
        prev_speed = cur_speed;
        prev_spin = cur_spin;
    }
    let exp_decay = N::ONE / N::literal(std::f32::consts::E);
    close_rel(prev_speed, v0.length() * exp_decay, N::literal(0.02));
    close_rel(prev_spin, w0.length() * exp_decay, N::literal(0.02));
    assert_eq!(damp_entries[1].body.linear, v0);
    assert_eq!(damp_entries[1].body.angular, w0);
}

fn build_mixed_fixture(reversed_bodies: bool, reversed_parts: bool) -> Vec<BodyEntry> {
    let mut compound_dyn = Body::solid(
        BodyShape::Compound(asymmetric_compound(reversed_parts)),
        N::literal(1.5),
        v(-20.0, 15.0, 0.0),
        turn(0.7, 0.3, -0.5, 0.4),
    )
    .expect("compound dyn")
    .with_damping(N::literal(0.4), N::literal(0.6))
    .expect("damping");
    compound_dyn.linear = v(1.2, 0.5, -0.8);
    compound_dyn.angular = v(0.8, -1.2, 0.4);

    let mut capsule_dyn = Body::solid(
        BodyShape::Capsule {
            half_height: N::literal(0.45),
            radius: N::literal(0.2),
        },
        N::literal(2.0),
        v(25.0, 10.0, -5.0),
        turn(0.9, 0.2, 0.3, -0.2),
    )
    .expect("capsule dyn")
    .with_damping(N::literal(0.2), N::literal(0.3))
    .expect("damping");
    capsule_dyn.gravity_scale = N::literal(0.5);

    let mut kin = Body::kinematic(
        BodyShape::Cuboid {
            half_extents: v(0.6, 0.4, 0.5),
        },
        v(-45.0, 0.0, 10.0),
        Turn::IDENTITY,
    )
    .expect("kinematic");
    kin.linear = v(0.5, 0.25, -0.25);
    kin.angular = v(0.0, 0.75, 0.0);

    let static_box = Body::fixed(
        BodyShape::Cuboid {
            half_extents: v(1.0, 0.5, 1.0),
        },
        v(50.0, -5.0, 15.0),
        turn(0.8, 0.0, 0.6, 0.0),
    )
    .expect("static");

    // Zero-bounce touching sphere pair (collides around tick 20).
    let mut sphere_a = Body::solid(
        BodyShape::Sphere {
            radius: N::literal(0.5),
        },
        N::ONE,
        v(-1.5, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("sphere a");
    sphere_a.linear = v(2.0, 0.0, 0.0);
    sphere_a.gravity_scale = N::ZERO;
    sphere_a.restitution = N::ZERO;
    sphere_a.friction = N::ZERO;

    let mut sphere_b = Body::solid(
        BodyShape::Sphere {
            radius: N::literal(0.5),
        },
        N::ONE,
        v(1.5, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("sphere b");
    sphere_b.linear = v(-1.0, 0.0, 0.0);
    sphere_b.gravity_scale = N::ZERO;
    sphere_b.restitution = N::ZERO;
    sphere_b.friction = N::ZERO;

    let mut entries = vec![
        BodyEntry {
            id: StableId(10),
            body: compound_dyn,
        },
        BodyEntry {
            id: StableId(20),
            body: capsule_dyn,
        },
        BodyEntry {
            id: StableId(30),
            body: kin,
        },
        BodyEntry {
            id: StableId(40),
            body: static_box,
        },
        BodyEntry {
            id: StableId(50),
            body: sphere_a,
        },
        BodyEntry {
            id: StableId(60),
            body: sphere_b,
        },
    ];
    if reversed_bodies {
        entries.reverse();
    }
    entries
}

fn state_digest(bodies: &[BodyEntry], contacts: &Contacts) -> u64 {
    let mut sorted: Vec<&BodyEntry> = bodies.iter().collect();
    sorted.sort_unstable_by_key(|e| e.id);
    let mut digest = Digest::default();
    u32::try_from(sorted.len())
        .expect("body count fits")
        .encode(&mut digest);
    for entry in &sorted {
        entry.id.0.encode(&mut digest);
        entry.body.encode(&mut digest);
    }
    contacts.encode(&mut digest);
    digest.finish()
}

fn encode_world(bodies: &[BodyEntry], contacts: &Contacts) -> Vec<u8> {
    let mut sorted: Vec<&BodyEntry> = bodies.iter().collect();
    sorted.sort_unstable_by_key(|e| e.id);
    let mut bytes = StateBytes::new(65536);
    bytes.record(|digest| {
        u32::try_from(sorted.len())
            .expect("body count fits")
            .encode(digest);
        for entry in &sorted {
            entry.id.0.encode(digest);
            entry.body.encode(digest);
        }
        contacts.encode(digest);
    });
    bytes.into_bytes().expect("world fits")
}

fn decode_world(bytes: &[u8]) -> (Vec<BodyEntry>, Contacts) {
    let mut reader = StateReader::new(bytes, 65536).expect("reader");
    let count = usize::try_from(u32::decode(&mut reader).expect("count")).expect("usize");
    let mut bodies = Vec::with_capacity(count);
    for _ in 0..count {
        let id = StableId(u128::decode(&mut reader).expect("id"));
        let body = Body::decode(&mut reader).expect("body");
        bodies.push(BodyEntry { id, body });
    }
    let contacts = Contacts::decode(&mut reader).expect("contacts");
    (bodies, contacts)
}

fn apply_tick_inputs(tick: u32, bodies: &mut [BodyEntry]) {
    if tick.is_multiple_of(5)
        && let Some(entry) = bodies.iter_mut().find(|e| e.id == StableId(10))
    {
        entry.body.apply_force(v(1.0, 2.0, -0.5));
        entry.body.apply_torque(v(0.2, -0.3, 0.1));
    }
}

/// (4) 240-tick mixed fixture: paused index rebuilds + ray queries, 8-tick rewind,
/// fresh-state decode restore on touching tick (warm-start impulse included), and
/// reversed body + part insertion order.
#[test]
fn fixture_determinism_rewind_restore_and_order() {
    let settings = Settings::default();
    let mut bodies = build_mixed_fixture(false, false);
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();

    let mut straight_digests = Vec::with_capacity(240);
    let mut rewind_anchor: Option<(u32, Vec<u8>)> = None;
    let mut touch_snapshot: Option<(u32, Vec<u8>)> = None;

    for tick in 1..=240_u32 {
        apply_tick_inputs(tick, &mut bodies);
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("straight step");
        let d = state_digest(&bodies, &contacts);
        straight_digests.push(d);

        // Paused index rebuild and ray query must not alter the digest.
        if tick == 40 || tick == 120 {
            step.rebuild_index(&bodies).expect("paused rebuild");
            let mut hits = Vec::new();
            step.index()
                .ray(
                    v(-10.0, 0.0, -5.0),
                    v(20.0, 0.0, 10.0),
                    RayMode::All,
                    None,
                    &mut hits,
                )
                .expect("paused ray");
            assert_eq!(state_digest(&bodies, &contacts), d);
        }

        if touch_snapshot.is_none()
            && contacts
                .pairs()
                .iter()
                .any(|p| p.touching() && p.kept().iter().any(|pt| pt.normal_impulse > N::ZERO))
        {
            touch_snapshot = Some((tick, encode_world(&bodies, &contacts)));
        }
        if tick == 100 {
            rewind_anchor = Some((tick, encode_world(&bodies, &contacts)));
        }
    }

    let (touch_tick, touch_bytes) = touch_snapshot.expect("expected touching tick with impulse");
    let (anchor_tick, anchor_bytes) = rewind_anchor.expect("expected rewind anchor");

    // 8-tick rewind from tick 108 back to tick 100, then step through 240.
    let (mut rew_bodies, mut rew_contacts) = decode_world(&anchor_bytes);
    for tick in (anchor_tick + 1)..=240_u32 {
        apply_tick_inputs(tick, &mut rew_bodies);
        step.step(&settings, &mut rew_bodies, &mut rew_contacts)
            .expect("rewind step");
        assert_eq!(
            state_digest(&rew_bodies, &rew_contacts),
            straight_digests[(tick - 1) as usize],
            "rewind digest mismatch at tick {tick}"
        );
    }

    // Fresh-state decode restore into a brand-new BodyStep on the touching tick.
    let (mut res_bodies, mut res_contacts) = decode_world(&touch_bytes);
    let mut fresh_step = BodyStep::new();
    assert_eq!(
        state_digest(&res_bodies, &res_contacts),
        straight_digests[(touch_tick - 1) as usize]
    );
    for tick in (touch_tick + 1)..=240_u32 {
        apply_tick_inputs(tick, &mut res_bodies);
        fresh_step
            .step(&settings, &mut res_bodies, &mut res_contacts)
            .expect("restore step");
        assert_eq!(
            state_digest(&res_bodies, &res_contacts),
            straight_digests[(tick - 1) as usize],
            "fresh restore digest mismatch at tick {tick}"
        );
    }

    // Reversed body and part insertion order produces identical body & contact states by StableId.
    let mut rev_bodies = build_mixed_fixture(true, true);
    let mut rev_contacts = Contacts::new();
    let mut rev_step = BodyStep::new();
    for tick in 1..=240_u32 {
        apply_tick_inputs(tick, &mut rev_bodies);
        rev_step
            .step(&settings, &mut rev_bodies, &mut rev_contacts)
            .expect("reversed step");
        assert_eq!(
            state_digest(&rev_bodies, &rev_contacts),
            straight_digests[(tick - 1) as usize],
            "reversed order mismatch at tick {tick}"
        );
    }
    assert_eq!(rev_contacts, contacts);
    for entry in &bodies {
        let matched = rev_bodies
            .iter()
            .find(|e| e.id == entry.id)
            .expect("matching id");
        assert_eq!(matched.body, entry.body);
    }
}

/// (5a) Refusals by name on construction and StateDecode.
#[test]
fn construction_and_decode_refusals_by_name() {
    let unit_sphere = BodyShape::Sphere {
        radius: N::literal(0.5),
    };
    let ok_inertia = Inertia::sphere(N::ONE, N::literal(0.5));

    // Invalid masses (zero, negative, non-finite, reciprocal overflow).
    for (m, expected) in [
        (N::ZERO, BodyError::ZeroMass),
        (N::literal(-1.0), BodyError::NegativeMass),
        (N::literal(f32::NAN), BodyError::NonFiniteMass),
        (N::literal(f32::INFINITY), BodyError::NonFiniteMass),
        (N::literal(1e-40), BodyError::NonFiniteMass),
    ] {
        assert_eq!(
            Body::dynamic(
                unit_sphere.clone(),
                Mass {
                    kilograms: m,
                    centre: Vector3::ZERO,
                    inertia: ok_inertia,
                },
                Vector3::ZERO,
                Turn::IDENTITY,
            ),
            Err(expected)
        );
    }

    // Invalid densities.
    for d in [
        N::ZERO,
        N::literal(-2.0),
        N::literal(f32::NAN),
        N::literal(f32::INFINITY),
    ] {
        assert_eq!(
            Body::solid(unit_sphere.clone(), d, Vector3::ZERO, Turn::IDENTITY),
            Err(BodyError::InvalidDensity)
        );
    }
    // Reciprocal-overflowing tiny density.
    assert_eq!(
        Body::solid(
            unit_sphere.clone(),
            N::literal(1e-40),
            Vector3::ZERO,
            Turn::IDENTITY
        ),
        Err(BodyError::NonFiniteMass)
    );

    // Non-finite centre of mass.
    assert_eq!(
        Body::dynamic(
            unit_sphere.clone(),
            Mass {
                kilograms: N::ONE,
                centre: v(f32::NAN, 0.0, 0.0),
                inertia: ok_inertia,
            },
            Vector3::ZERO,
            Turn::IDENTITY,
        ),
        Err(BodyError::InvalidCentre)
    );

    // Non-finite or non-positive-definite inertia.
    for bad_i in [
        Inertia::principal(N::ZERO, N::ONE, N::ONE),
        Inertia::principal(N::literal(-1.0), N::ONE, N::ONE),
        Inertia::principal(N::literal(f32::NAN), N::ONE, N::ONE),
        Inertia {
            xx: N::ONE,
            yy: N::ONE,
            zz: N::ONE,
            xy: N::literal(2.0), // xx * yy - xy^2 < 0
            xz: N::ZERO,
            yz: N::ZERO,
        },
    ] {
        assert_eq!(
            Body::dynamic(
                unit_sphere.clone(),
                Mass {
                    kilograms: N::ONE,
                    centre: Vector3::ZERO,
                    inertia: bad_i,
                },
                Vector3::ZERO,
                Turn::IDENTITY,
            ),
            Err(BodyError::InvalidInertia)
        );
    }

    // Negative or non-finite damping.
    let valid_body =
        Body::solid(unit_sphere.clone(), N::ONE, Vector3::ZERO, Turn::IDENTITY).expect("valid");
    for (lin, ang) in [
        (N::literal(-0.1), N::ZERO),
        (N::ZERO, N::literal(-0.1)),
        (N::literal(f32::NAN), N::ZERO),
        (N::ZERO, N::literal(f32::INFINITY)),
    ] {
        assert_eq!(
            valid_body.clone().with_damping(lin, ang),
            Err(BodyError::InvalidDamping)
        );
    }

    // Non-positive or non-finite shape sizes.
    for bad_shape in [
        BodyShape::Sphere { radius: N::ZERO },
        BodyShape::Sphere {
            radius: N::literal(-1.0),
        },
        BodyShape::Capsule {
            half_height: N::ZERO,
            radius: N::literal(0.2),
        },
        BodyShape::Capsule {
            half_height: N::literal(0.5),
            radius: N::literal(f32::NAN),
        },
        BodyShape::Cuboid {
            half_extents: v(0.5, -0.5, 0.5),
        },
    ] {
        assert_eq!(
            Body::fixed(bad_shape, Vector3::ZERO, Turn::IDENTITY),
            Err(BodyError::InvalidShape)
        );
    }

    // Zero-norm, non-finite and non-unit turns refused on construction AND StateDecode.
    for bad_turn in [
        Turn {
            w: N::ZERO,
            x: N::ZERO,
            y: N::ZERO,
            z: N::ZERO,
        },
        Turn {
            w: N::literal(2.0),
            x: N::ZERO,
            y: N::ZERO,
            z: N::ZERO,
        },
        Turn {
            w: N::ONE,
            x: N::literal(0.05),
            y: N::ZERO,
            z: N::ZERO,
        },
        Turn {
            w: N::literal(f32::NAN),
            x: N::ZERO,
            y: N::ZERO,
            z: N::ZERO,
        },
    ] {
        assert_eq!(
            Body::fixed(unit_sphere.clone(), Vector3::ZERO, bad_turn),
            Err(BodyError::InvalidPose)
        );
        let mut raw = StateBytes::new(256);
        raw.record(|digest| bad_turn.encode(digest));
        let buf = raw.into_bytes().expect("buf");
        let mut reader = StateReader::new(&buf, 256).expect("reader");
        assert!(Turn::decode(&mut reader).is_err());
    }
}

/// (5b) Step refusals by name leave bodies and contacts completely unchanged.
#[test]
fn step_refusals_preserve_prior_state() {
    let mut step = BodyStep::new();
    let settings = Settings::default();
    let base_bodies = build_mixed_fixture(false, false);
    let mut base_contacts = Contacts::new();
    // Step until the sphere pair is actively touching before testing refusal preservation.
    let mut warmed = base_bodies.clone();
    for _ in 0..60 {
        step.step(&settings, &mut warmed, &mut base_contacts)
            .expect("warmup");
        if base_contacts.touching() > 0 {
            break;
        }
    }
    assert!(
        base_contacts.touching() > 0,
        "expected touching sphere pair"
    );

    // Duplicate StableId.
    let mut dup_bodies = warmed.clone();
    dup_bodies[1].id = dup_bodies[0].id;
    let before_b = dup_bodies.clone();
    let before_c = base_contacts.clone();
    assert_eq!(
        step.step(&settings, &mut dup_bodies, &mut base_contacts),
        Err(StepError::Duplicate(before_b[0].id))
    );
    assert_eq!(dup_bodies, before_b);
    assert_eq!(base_contacts, before_c);

    // Invalid Settings.
    for bad_settings in [
        Settings {
            tick: N::ZERO,
            ..settings
        },
        Settings {
            substeps: 0,
            ..settings
        },
        Settings {
            substeps: 65,
            ..settings
        },
        Settings {
            gravity: v(f32::NAN, 0.0, 0.0),
            ..settings
        },
    ] {
        let mut b = warmed.clone();
        let mut c = base_contacts.clone();
        assert_eq!(
            step.step(&bad_settings, &mut b, &mut c),
            Err(StepError::Settings)
        );
        assert_eq!(b, warmed);
        assert_eq!(c, base_contacts);
    }

    // Non-unit turn mutated onto raw field before step.
    let mut bad_turn_bodies = warmed.clone();
    bad_turn_bodies[0].body.turn = Turn {
        w: N::literal(3.0),
        x: N::ZERO,
        y: N::ZERO,
        z: N::ZERO,
    };
    let snap = bad_turn_bodies.clone();
    let mut c = base_contacts.clone();
    assert_eq!(
        step.step(&settings, &mut bad_turn_bodies, &mut c),
        Err(StepError::Body(snap[0].id))
    );
    assert_eq!(bad_turn_bodies, snap);
    assert_eq!(c, base_contacts);

    // Negative damping mutated onto raw field before step.
    let mut bad_damp_bodies = warmed.clone();
    bad_damp_bodies[0].body.linear_damping = N::literal(-0.5);
    let snap = bad_damp_bodies.clone();
    assert_eq!(
        step.step(&settings, &mut bad_damp_bodies, &mut c),
        Err(StepError::Body(snap[0].id))
    );
    assert_eq!(bad_damp_bodies, snap);
    assert_eq!(c, base_contacts);

    // Out-of-domain placed part.
    let mut oob_bodies = warmed.clone();
    oob_bodies[0].body.position = v(DOMAIN_BOUND as f32 + 10.0, 0.0, 0.0);
    let snap = oob_bodies.clone();
    assert_eq!(
        step.step(&settings, &mut oob_bodies, &mut c),
        Err(StepError::Body(snap[0].id))
    );
    assert_eq!(oob_bodies, snap);
    assert_eq!(c, base_contacts);

    // Body capacity limit exceeded.
    let cap_bodies_settings = Settings {
        max_bodies: 2,
        ..settings
    };
    let mut b = warmed.clone();
    assert_eq!(
        step.step(&cap_bodies_settings, &mut b, &mut c),
        Err(StepError::BodyCapacity {
            count: u32::try_from(warmed.len()).expect("len"),
            limit: 2,
        })
    );
    assert_eq!(b, warmed);
    assert_eq!(c, base_contacts);

    // Contact-pair capacity limit exceeded (the sphere pair is touching at tick 22).
    let cap_pairs_settings = Settings {
        max_contact_pairs: 0,
        ..settings
    };
    let mut b = warmed.clone();
    assert_eq!(
        step.step(&cap_pairs_settings, &mut b, &mut c),
        Err(StepError::ContactPairCapacity { count: 1, limit: 0 })
    );
    assert_eq!(b, warmed);
    assert_eq!(c, base_contacts);
}

#[test]
fn an_upright_body_moves_and_never_turns() {
    let shape = BodyShape::Capsule {
        half_height: N::literal(0.5),
        radius: N::literal(0.4),
    };
    let turn = Turn::new(N::ONE, N::ZERO, N::ONE, N::ZERO).expect("turn");
    let mut body = Body::solid(shape, N::ONE, Vector3::ZERO, turn)
        .expect("body")
        .with_upright();
    let top = Vector3::new(N::ZERO, N::ONE, N::ZERO);
    body.apply_impulse_at(Vector3::AXES[0], top);
    body.apply_force_at(Vector3::AXES[2], top);
    let mut entries = [BodyEntry {
        id: StableId(1),
        body,
    }];
    let mut step = BodyStep::new();
    step.step(&Settings::default(), &mut entries, &mut Contacts::new())
        .expect("step");
    let after = &entries[0].body;
    assert!(after.linear.x > N::ZERO && after.linear.z > N::ZERO);
    assert_eq!((after.turn, after.angular), (turn, Vector3::ZERO));

    // The state alone, joined to the shape again, is the same body, and so are its bytes.
    let joined = Body::new(after.shape().clone(), after.state());
    assert_eq!(&joined, after);
    let mut bytes = StateBytes::new(4096);
    bytes.record(|digest| after.encode(digest));
    let bytes = bytes.into_bytes().expect("bytes");
    let mut reader = StateReader::new(&bytes, bytes.len()).expect("reader");
    assert_eq!(&Body::decode(&mut reader).expect("read back"), after);
}
