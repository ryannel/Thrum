//! Fast bodies: a thin wall stops them, and what they only fly past does not.
use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, Contacts, FixedLevel, LevelInput, PieceBuilder, Settings,
    Turn, Vector3,
};

fn n(x: f32) -> N {
    N::literal(x)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

fn cuboid(x: f32, y: f32, z: f32) -> BodyShape {
    BodyShape::Cuboid {
        half_extents: v(x, y, z),
    }
}

/// A body thrown along +x, with nothing pulling it down.
fn thrown(shape: BodyShape, from: Vector3, speed: f32, spin: f32) -> Body {
    let mut body = Body::solid(shape, N::ONE, from, Turn::IDENTITY).expect("body");
    body.linear = v(speed, 0.0, 0.0);
    body.angular = v(0.0, spin, spin);
    body
}

fn step(
    bodies: Vec<Body>,
    level: Option<&FixedLevel>,
    ticks: u32,
    mut seen: impl FnMut(&[BodyEntry]),
) {
    let mut entries: Vec<_> = (1_u128..)
        .zip(bodies)
        .map(|(id, body)| BodyEntry {
            id: StableId(id),
            body,
        })
        .collect();
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };
    let level = level.map(|level| LevelInput {
        level,
        layers: u64::MAX,
        friction: n(0.6),
        restitution: N::ZERO,
        piece_ids: None,
    });
    let (mut run, mut contacts, mut events) = (BodyStep::new(), Contacts::new(), Vec::new());
    for tick in 0..ticks {
        run.step_with_level(
            tick.into(),
            &settings,
            &mut entries,
            level,
            &mut contacts,
            &mut events,
        )
        .expect("a step");
        seen(&entries);
    }
}

/// Walls four centimetres thick, of every kind a body can meet, across the way at x = 0.
fn walls() -> [(&'static str, Option<Body>, Option<FixedLevel>); 4] {
    let (half, at) = (cuboid(0.02, 1.0, 1.0), v(0.0, 1.0, 0.0));
    let slab = PieceBuilder::default()
        .solid_box(
            0,
            at,
            [v(0.02, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0)],
        )
        .expect("slab");
    let turn = Turn::IDENTITY;
    [
        ("level", None, Some(FixedLevel::assemble(&[slab]))),
        (
            "fixed",
            Some(Body::fixed(half.clone(), at, turn).expect("wall")),
            None,
        ),
        (
            "kinematic",
            Some(Body::kinematic(half.clone(), at, turn).expect("wall")),
            None,
        ),
        (
            "heavy",
            Some(Body::solid(half, n(500.0), at, turn).expect("wall")),
            None,
        ),
    ]
}

#[test]
fn no_wall_is_too_thin_for_a_fast_body_even_one_that_spins() {
    let shapes = [
        ("ball", BodyShape::Sphere { radius: n(0.1) }),
        ("dice", cuboid(0.1, 0.1, 0.1)),
        (
            "bullet",
            BodyShape::Capsule {
                half_height: n(0.1),
                radius: n(0.05),
            },
        ),
    ];
    for (name, shape) in shapes {
        for speed in [20.0_f32, 60.0, 200.0, 1000.0] {
            for spin in [0.0_f32, 30.0] {
                for (kind, wall, level) in walls() {
                    let body = thrown(shape.clone(), v(-3.0, 1.03, 0.02), speed, spin);
                    let bodies = std::iter::once(body).chain(wall).collect();
                    step(bodies, level.as_ref(), 30, |entries| {
                        let x = entries[0].body.position.x;
                        let case = format!("{name} at {speed} m/s, spin {spin}, {kind} wall");
                        assert!(x < N::ZERO, "{case}: {x:?}");
                    });
                }
            }
        }
    }
}

#[test]
fn a_ball_thrown_past_a_crate_is_not_touched_by_it() {
    let ball = BodyShape::Sphere { radius: n(0.1) };
    for above in [0.05_f32, 0.1, 0.2, 0.5, 1.0] {
        for speed in [5.0_f32, 20.0, 60.0] {
            for start in [0.0_f32, 0.1, 0.2] {
                let from = v(start - 3.0, 1.1 + above, 0.0);
                let crate_shape = cuboid(0.5, 1.0, 1.0);
                let fixed = Body::fixed(crate_shape, Vector3::ZERO, Turn::IDENTITY).expect("crate");
                let bodies = vec![thrown(ball.clone(), from, speed, 0.0), fixed];
                step(bodies, None, 60, |entries| {
                    let now = entries[0].body.linear;
                    assert_eq!(now, v(speed, 0.0, 0.0), "{above} m over at {speed} m/s");
                });
            }
        }
    }
}
