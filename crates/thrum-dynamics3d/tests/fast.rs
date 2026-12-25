//! Fast bodies: a thin wall stops them, however they came by their speed and whichever of the two
//! moves, and what they only fly past does not.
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
        materials: None,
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

fn small_shapes() -> [(&'static str, BodyShape); 3] {
    let bullet = BodyShape::Capsule {
        half_height: n(0.1),
        radius: n(0.05),
    };
    [
        ("ball", BodyShape::Sphere { radius: n(0.1) }),
        ("dice", cuboid(0.1, 0.1, 0.1)),
        ("bullet", bullet),
    ]
}

#[test]
fn no_wall_is_too_thin_for_a_fast_body_even_one_that_spins() {
    for (name, shape) in small_shapes() {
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

/// The body stands still beside the wall when the tick starts, so only the tick itself can tell
/// how far it will go.
#[test]
fn a_wall_stops_what_gains_its_speed_beside_it() {
    let [_, (_, standing, _), ..] = walls();
    let standing = standing.expect("a fixed wall");
    for (name, shape) in small_shapes() {
        for speed in [20.0_f32, 40.0, 200.0, 1000.0] {
            for gap in [0.03_f32, 0.05, 0.1, 0.3] {
                for (kind, wall, level) in walls() {
                    let mut pushed = thrown(shape.clone(), v(-0.12 - gap, 1.03, 0.02), 0.0, 0.0);
                    let struck = pushed.clone();
                    let mass = pushed.mass();
                    pushed.apply_force(v(speed * 60.0, 0.0, 0.0) * mass);
                    let ball = BodyShape::Sphere { radius: n(0.6) };
                    let at = v(-3.0, 1.03, 0.02);
                    let mut striker =
                        Body::solid(ball, n(8.0), at, Turn::IDENTITY).expect("a heavy ball");
                    striker.linear = v(speed, 0.0, 0.0);
                    for (how, bodies) in
                        [("pushed", vec![pushed]), ("struck", vec![struck, striker])]
                    {
                        let bodies = bodies.into_iter().chain(wall.clone()).collect();
                        step(bodies, level.as_ref(), 30, |entries| {
                            // A wall that is not held turns when it is struck.
                            let wall = entries.last().expect("a body");
                            let seen = if kind == "heavy" {
                                &wall.body
                            } else {
                                &standing
                            };
                            let place = entries[0].body.position - seen.position;
                            let place = seen.turn.unrotate(place);
                            let beside = place.y.abs().max(place.z.abs()) < N::ONE;
                            let case = format!("{name} {how} to {speed} m/s, {gap} m from {kind}");
                            assert!(place.x < N::ZERO || !beside, "{case}: {place:?}");
                        });
                    }
                }
            }
        }
    }
}

/// A wall ten centimetres thick, moving toward a body that stands, flies at it or spins.
#[test]
fn a_moving_wall_never_passes_over_the_middle_of_a_body() {
    let stick = BodyShape::Capsule {
        half_height: n(0.15),
        radius: n(0.05),
    };
    let shapes = [("stick", stick), ("plank", cuboid(0.05, 0.4, 0.05))];
    for (name, shape) in shapes.into_iter().chain(small_shapes()) {
        for wall_speed in [5.0_f32, 10.0, 20.0, 40.0, 100.0] {
            for spin in [0.0_f32, 1.0, 3.0] {
                for speed in [0.0_f32, 5.0, 20.0, 60.0] {
                    for from in [-1.0_f32, -1.35, -2.1] {
                        let mut body = thrown(shape.clone(), v(from, 0.0, 0.0), speed, 0.0);
                        body.angular = v(0.0, 0.0, spin * std::f32::consts::TAU);
                        let at = v(3.0, 0.0, 0.0);
                        let mut wall =
                            Body::kinematic(cuboid(0.05, 10.0, 10.0), at, Turn::IDENTITY)
                                .expect("wall");
                        wall.linear = v(-wall_speed, 0.0, 0.0);
                        step(vec![body, wall], None, 60, |entries| {
                            let [x, wall] = [0, 1].map(|at: usize| entries[at].body.position.x);
                            let case = format!(
                                "{name} from {from} at {speed} m/s, spin {spin}, wall at {wall_speed}"
                            );
                            assert!(x < wall, "{case}: {x:?} past {wall:?}");
                        });
                    }
                }
            }
        }
    }
}

/// A door five centimetres thick that turns about its middle, up to twice a second.
#[test]
fn a_turning_door_carries_what_it_meets_on_the_side_it_came_from() {
    for (name, shape) in small_shapes() {
        for turns in [0.5_f32, 1.0, 2.0] {
            for out in [0.5_f32, 1.0, 1.6] {
                for spin in [0.0_f32, 6.0] {
                    let from = v(out, 0.0, -0.2);
                    let mut body = thrown(shape.clone(), from, 0.0, spin);
                    body.gravity_scale = N::ZERO;
                    let mut door =
                        Body::kinematic(cuboid(2.0, 2.0, 0.025), Vector3::ZERO, Turn::IDENTITY)
                            .expect("door");
                    door.angular = v(0.0, turns * std::f32::consts::TAU, 0.0);
                    let mut left = false;
                    step(vec![body, door], None, 60, |entries| {
                        let door = &entries[1].body;
                        let place = door.turn.unrotate(entries[0].body.position);
                        left |= place.x.abs().max(place.y.abs()) > n(1.9);
                        let case =
                            format!("{name} {out} m out, spin {spin}, {turns} turns a second");
                        assert!(left || place.z < N::ZERO, "{case}: {place:?}");
                    });
                }
            }
        }
    }
}

/// The body has nowhere to go, so the moving wall goes over it and the standing one holds.
#[test]
fn a_body_pressed_against_a_standing_wall_stays_in_front_of_it() {
    for (name, shape) in small_shapes() {
        for speed in [1.0_f32, 5.0, 11.0, 20.0, 100.0] {
            for (kind, wall, level) in walls().into_iter().take(3) {
                let body = thrown(shape.clone(), v(-0.4, 1.03, 0.02), 0.0, 0.0);
                let at = v(-0.9, 1.0, 0.0);
                let mut press =
                    Body::kinematic(cuboid(0.05, 1.0, 1.0), at, Turn::IDENTITY).expect("a press");
                press.linear = v(speed, 0.0, 0.0);
                let bodies = [body, press].into_iter().chain(wall).collect();
                step(bodies, level.as_ref(), 60, |entries| {
                    let x = entries[0].body.position.x;
                    assert!(
                        x < N::ZERO,
                        "{name} pressed at {speed} m/s to {kind}: {x:?}"
                    );
                });
            }
        }
    }
}

#[test]
fn two_small_fast_bodies_do_not_pass_through_each_other() {
    for (name, shape) in small_shapes() {
        for speeds in [
            (60.0_f32, 60.0_f32),
            (200.0, 200.0),
            (1000.0, 40.0),
            (40.0, 1000.0),
        ] {
            for from in [2.0_f32, 2.3, 3.7] {
                let left = thrown(shape.clone(), v(-from, 0.0, 0.0), speeds.0, 0.0);
                let right = thrown(shape.clone(), v(2.0, 0.0, 0.0), -speeds.1, 0.0);
                for bodies in [vec![left.clone(), right.clone()], vec![right, left]] {
                    let first_is_left = bodies[0].position.x < N::ZERO;
                    step(bodies, None, 10, |entries| {
                        let [a, b] = [0, 1].map(|at: usize| entries[at].body.position.x);
                        let apart = if first_is_left { a < b } else { b < a };
                        assert!(
                            apart,
                            "two of {name} at {speeds:?} from {from}: {a:?} {b:?}"
                        );
                    });
                }
            }
        }
    }
}

/// A closed room about the origin, twelve metres wide, with walls four centimetres thick.
fn room() -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let mut walls = Vec::new();
    for axis in 0..3 {
        for side in [-6.02_f32, 6.02] {
            let half = |along: usize| if along == axis { 0.02 } else { 6.04 };
            let mut at = [0.0; 3];
            at[axis] = side;
            let edges = [
                v(half(0), 0.0, 0.0),
                v(0.0, half(1), 0.0),
                v(0.0, 0.0, half(2)),
            ];
            let wall = builder.solid_box(0, v(at[0], at[1], at[2]), edges);
            walls.push(wall.expect("wall"));
        }
    }
    FixedLevel::assemble(&walls)
}

#[test]
fn what_bounces_about_a_closed_room_never_gets_out() {
    let ways = [
        v(200.0, 0.0, 0.0),
        v(120.0, 160.0, 0.0),
        v(-115.0, 115.0, 115.0),
        v(30.0, -190.0, 60.0),
        v(0.0, 141.0, -141.0),
        v(-199.0, 5.0, 10.0),
    ];
    let bodies: Vec<_> = ways
        .into_iter()
        .zip(small_shapes().into_iter().cycle())
        .zip(0_u8..)
        .map(|((way, (_, shape)), at)| {
            let from = v(f32::from(at) - 2.5, 0.0, 0.0);
            let body = Body::solid(shape, N::ONE, from, Turn::IDENTITY).expect("body");
            let mut body = body.with_material(n(0.2), N::ONE).expect("bouncy");
            body.linear = way;
            body
        })
        .collect();
    step(bodies, Some(&room()), 300, |entries| {
        for entry in entries {
            let at = entry.body.position;
            let out = at.x.abs().max(at.y.abs()).max(at.z.abs());
            assert!(out < n(6.0), "{:?} at {at:?}", entry.id);
        }
    });
}

#[test]
fn a_fast_body_looks_for_the_level_only_where_it_goes() {
    let ground = PieceBuilder::default().solid_box(
        0,
        v(0.0, -0.5, 0.0),
        [v(50.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 50.0)],
    );
    let level = FixedLevel::assemble(&[ground.expect("ground")]);
    // It covers three metres in a tick, half a metre over the ground.
    let car = thrown(cuboid(2.0, 0.35, 0.85), v(-20.0, 0.85, 0.0), 180.0, 0.0);
    let mut bodies = [BodyEntry {
        id: StableId(1),
        body: car,
    }];
    let settings = Settings {
        gravity: Vector3::ZERO,
        ..Settings::default()
    };
    let level = LevelInput {
        level: &level,
        layers: u64::MAX,
        friction: n(0.6),
        restitution: N::ZERO,
        piece_ids: None,
        materials: None,
    };
    let (mut run, mut contacts, mut events) = (BodyStep::new(), Contacts::new(), Vec::new());
    for down in [0.0_f32, -30.0] {
        bodies[0].body.linear.y = n(down);
        run.step_with_level(
            1,
            &settings,
            &mut bodies,
            Some(level),
            &mut contacts,
            &mut events,
        )
        .expect("a step");
        let found = usize::from(down < 0.0);
        assert_eq!(run.stats().pairs, found, "going down at {down} m/s");
    }
}
