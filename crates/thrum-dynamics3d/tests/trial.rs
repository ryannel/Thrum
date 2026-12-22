//! WP1.1 trial cases for the 3D rigid-body kernel in the portable rules profile.
use thrum_core::{
    StableId,
    profile::{Number as N, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyError, BodyShape, BodyStep, Contacts, Inertia, Mass, Settings, Turn,
    Vector3,
};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn close_rel(got: N, expected: N, rel_tol: N) {
    let scale = expected.abs().max(N::literal(1e-6));
    let err = (got - expected).abs() / scale;
    assert!(
        err <= rel_tol,
        "got {got:?}, expected {expected:?} (rel error {err:?} > {rel_tol:?})"
    );
}

fn close_vec_rel(got: Vector3, expected: Vector3, rel_tol: N) {
    let scale = expected.length().max(N::literal(1e-6));
    let err = (got - expected).length() / scale;
    assert!(
        err <= rel_tol,
        "got {got:?}, expected {expected:?} (rel error {err:?} > {rel_tol:?})"
    );
}

/// Case 1: A 1 kg crate dropped in gravity of 9.81 has, after 60 ticks at 60 a second,
/// a downward speed of 9.81 within 0.1%, and has not turned.
#[test]
fn dropped_crate_reaches_gravity_speed_without_turning() {
    let shape = BodyShape::Cuboid {
        half_extents: v(0.5, 0.5, 0.5),
    };
    let mass = Mass {
        kilograms: N::ONE,
        centre: Vector3::ZERO,
        inertia: Inertia::cuboid(N::ONE, v(0.5, 0.5, 0.5)),
    };
    let body = Body::dynamic(shape, mass, v(0.0, 10.0, 0.0), Turn::IDENTITY).expect("valid crate");
    let mut bodies = [BodyEntry {
        id: StableId(1),
        body,
    }];
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let settings = Settings::default();

    for _ in 0..60 {
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("step succeeds");
    }

    let got = &bodies[0].body;
    close_rel(-got.linear.y, N::literal(9.81), N::literal(0.001));
    assert_eq!(got.linear.x, N::ZERO);
    assert_eq!(got.linear.z, N::ZERO);
    assert_eq!(got.angular, Vector3::ZERO);
    assert_eq!(got.turn, Turn::IDENTITY);
}

/// Case 2: An impulse applied to a free crate at a point off its centre gives the linear
/// velocity J/m and the angular velocity I⁻¹(r × J) within 0.1%, for a crate whose centre
/// of mass is off its shape's centre and for one that is turned.
#[test]
fn off_centre_impulse_matches_closed_form_for_offset_com_and_turned_crate() {
    let half = v(0.5, 0.25, 0.75);
    let shape = BodyShape::Cuboid { half_extents: half };
    let mass_val = N::literal(2.5);
    let inertia = Inertia::cuboid(mass_val, half);
    let impulse = v(1.5, -0.75, 2.25);

    // Subcase A: centre of mass off the shape's centre, unturned.
    let com_offset = v(0.2, -0.1, 0.15);
    let origin_a = v(1.0, 2.0, -0.5);
    let point_a = v(1.6, 2.3, -0.1);
    let mut crate_a = Body::dynamic(
        shape.clone(),
        Mass {
            kilograms: mass_val,
            centre: com_offset,
            inertia,
        },
        origin_a,
        Turn::IDENTITY,
    )
    .expect("valid offset-com crate");
    crate_a.apply_impulse_at(impulse, point_a);

    let expected_v = impulse / mass_val;
    let third = mass_val / N::from_i32(3);
    let ix = third * (half.y * half.y + half.z * half.z);
    let iy = third * (half.x * half.x + half.z * half.z);
    let iz = third * (half.x * half.x + half.y * half.y);

    let ra = point_a - (origin_a + com_offset);
    let tau_a = ra.cross(impulse);
    let expected_wa = Vector3::new(tau_a.x / ix, tau_a.y / iy, tau_a.z / iz);
    close_vec_rel(crate_a.linear, expected_v, N::literal(0.001));
    close_vec_rel(crate_a.angular, expected_wa, N::literal(0.001));

    // Subcase B: turned crate (arbitrary non-axis-aligned unit quaternion) with offset COM.
    let turn = Turn::new(
        N::literal(0.7),
        N::literal(0.3),
        N::literal(-0.5),
        N::literal(0.4),
    )
    .expect("valid turn");
    let mut crate_b = Body::dynamic(
        shape,
        Mass {
            kilograms: mass_val,
            centre: com_offset,
            inertia,
        },
        origin_a,
        turn,
    )
    .expect("valid turned crate");
    crate_b.apply_impulse_at(impulse, point_a);

    // Independent quaternion rotation from the raw components for reference.
    let raw = [
        N::literal(0.7),
        N::literal(0.3),
        N::literal(-0.5),
        N::literal(0.4),
    ];
    let q_len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2] + raw[3] * raw[3]).sqrt();
    let q = [
        raw[0] / q_len,
        raw[1] / q_len,
        raw[2] / q_len,
        raw[3] / q_len,
    ];
    let rot = |q: [N; 4], p: Vector3| -> Vector3 {
        let two = N::from_i32(2);
        let qv = Vector3::new(q[1], q[2], q[3]);
        let t = qv.cross(p) * two;
        p + t * q[0] + qv.cross(t)
    };
    let q_conj = [q[0], -q[1], -q[2], -q[3]];
    let com_b = origin_a + rot(q, com_offset);
    let rb = point_a - com_b;
    let tau_local = rot(q_conj, rb.cross(impulse));
    let w_local = Vector3::new(tau_local.x / ix, tau_local.y / iy, tau_local.z / iz);
    let expected_wb = rot(q, w_local);

    close_vec_rel(crate_b.linear, expected_v, N::literal(0.001));
    close_vec_rel(crate_b.angular, expected_wb, N::literal(0.001));

    // Stepping in zero gravity preserves the exact linear velocity and advances the turn.
    let mut bodies = [BodyEntry {
        id: StableId(2),
        body: crate_b,
    }];
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };
    step.step(&settings, &mut bodies, &mut contacts)
        .expect("step succeeds");
    close_vec_rel(bodies[0].body.linear, expected_v, N::literal(0.001));
    assert_ne!(bodies[0].body.turn, turn);
}

fn make_sphere(x: f32, vx: f32, restitution: f32) -> Body {
    let radius = N::literal(0.5);
    let shape = BodyShape::Sphere { radius };
    let mut body = Body::dynamic(
        shape,
        Mass {
            kilograms: N::ONE,
            centre: Vector3::ZERO,
            inertia: Inertia::sphere(N::ONE, radius),
        },
        v(x, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("valid sphere");
    body.linear = v(vx, 0.0, 0.0);
    body.restitution = N::literal(restitution);
    body.friction = N::ZERO;
    body
}

/// Case 3a: Two equal spheres meeting head-on with a bounce of 1 exchange their
/// velocities within 1%.
#[test]
fn elastic_head_on_spheres_exchange_velocities() {
    let mut bodies = [
        BodyEntry {
            id: StableId(1),
            body: make_sphere(-0.9975, 2.0, 1.0),
        },
        BodyEntry {
            id: StableId(2),
            body: make_sphere(0.9975, -1.0, 1.0),
        },
    ];
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };

    for _ in 0..60 {
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("step succeeds");
    }

    close_rel(bodies[0].body.linear.x, N::literal(-1.0), N::literal(0.01));
    close_rel(bodies[1].body.linear.x, N::literal(2.0), N::literal(0.01));
}

/// Case 3b: Two equal spheres meeting head-on with a bounce of 0 leave together with
/// the momentum they had within 1%, and carry a nonzero cached normal impulse on the
/// touching tick that round-trips through state encoding.
#[test]
fn inelastic_head_on_spheres_conserve_momentum_and_cache_impulse() {
    let mut bodies = [
        BodyEntry {
            id: StableId(1),
            body: make_sphere(-0.9975, 2.0, 0.0),
        },
        BodyEntry {
            id: StableId(2),
            body: make_sphere(0.9975, -1.0, 0.0),
        },
    ];
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };

    let mut saw_cached_impulse = false;
    for _ in 0..60 {
        step.step(&settings, &mut bodies, &mut contacts)
            .expect("step succeeds");
        if contacts
            .pairs()
            .iter()
            .any(|p| p.touching() && p.kept().iter().any(|pt| pt.normal_impulse > N::ZERO))
        {
            saw_cached_impulse = true;
            // Verify Contacts round-trips bit-identically through StateEncode/StateDecode.
            let mut sb = StateBytes::new(65536);
            sb.record(|digest| contacts.encode(digest));
            let bytes = sb.into_bytes().expect("contacts fit");
            let mut reader = StateReader::new(&bytes, 65536).expect("reader");
            let decoded = Contacts::decode(&mut reader).expect("decode contacts");
            assert_eq!(decoded, contacts);
        }
    }

    assert!(
        saw_cached_impulse,
        "expected touching tick with positive cached normal impulse"
    );
    let vx_a = bodies[0].body.linear.x;
    let vx_b = bodies[1].body.linear.x;
    close_rel(vx_a, N::literal(0.5), N::literal(0.01));
    close_rel(vx_b, N::literal(0.5), N::literal(0.01));
    close_rel(vx_a + vx_b, N::ONE, N::literal(0.01));
}

/// Invalid masses (zero, negative, NaN, infinity) are refused by name.
#[test]
fn invalid_masses_are_refused_by_name() {
    let shape = BodyShape::Cuboid {
        half_extents: v(0.5, 0.5, 0.5),
    };
    let inertia = Inertia::cuboid(N::ONE, v(0.5, 0.5, 0.5));
    let make = |mass: N| {
        Body::dynamic(
            shape.clone(),
            Mass {
                kilograms: mass,
                centre: Vector3::ZERO,
                inertia,
            },
            Vector3::ZERO,
            Turn::IDENTITY,
        )
    };

    assert_eq!(make(N::ZERO), Err(BodyError::ZeroMass));
    assert_eq!(make(N::literal(-1.0)), Err(BodyError::NegativeMass));
    assert_eq!(make(N::literal(f32::NAN)), Err(BodyError::NonFiniteMass));
    assert_eq!(
        make(N::literal(f32::INFINITY)),
        Err(BodyError::NonFiniteMass)
    );
    assert_eq!(
        make(N::literal(f32::NEG_INFINITY)),
        Err(BodyError::NonFiniteMass)
    );
    assert_eq!(make(N::literal(1e-40)), Err(BodyError::NonFiniteMass));
}
