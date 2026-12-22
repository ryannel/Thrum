//! Bodies crossing the joins between level triangles and level boxes: they must move as on
//! one whole floor, while a real step, wall or open edge still stops them.
use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, ContactEventKind, ContactTarget, Contacts, FixedLevel,
    Heightfield, LevelInput, MeshPlacement, MeshSource, PieceBuilder, Settings, Turn, Vector3,
};

use super::{flat_heightfield_level, n, v};

const HALF: f32 = 24.0;

fn mesh_level(corners: Vec<Vector3>, triangles: Vec<[u32; 3]>) -> FixedLevel {
    let source = MeshSource::new(corners, triangles).expect("mesh source");
    let piece = PieceBuilder::default()
        .mesh(0, &source, MeshPlacement::IDENTITY)
        .expect("mesh piece");
    FixedLevel::assemble(&[piece])
}

fn box_floor() -> FixedLevel {
    let piece = PieceBuilder::default()
        .solid_box(
            0,
            v(0.0, -0.5, 0.0),
            [v(HALF, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, HALF)],
        )
        .expect("floor");
    FixedLevel::assemble(&[piece])
}

/// Boxes laid side by side along x, each a piece of its own.
fn tiled_box_floor() -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let pieces: Vec<_> = (-6..6_i32)
        .map(|tile| {
            let middle = N::from_i32(tile * 4 + 2);
            builder
                .solid_box(
                    0,
                    Vector3::new(middle, n(-0.5), N::ZERO),
                    [v(2.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, HALF)],
                )
                .expect("tile")
        })
        .collect();
    FixedLevel::assemble(&pieces)
}

fn two_triangle_floor() -> FixedLevel {
    mesh_level(
        vec![
            v(-24.0, 0.0, -24.0),
            v(-24.0, 0.0, 24.0),
            v(24.0, 0.0, 24.0),
            v(24.0, 0.0, -24.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
}

fn grid_mesh_floor() -> FixedLevel {
    let cells = 48_u32;
    let at = |i: u32| N::from_i32(i32::try_from(i).expect("cell")) - n(HALF);
    let corners = (0..=cells)
        .flat_map(|z| (0..=cells).map(move |x| Vector3::new(at(x), N::ZERO, at(z))))
        .collect();
    let row = cells + 1;
    let triangles = (0..cells)
        .flat_map(|z| (0..cells).map(move |x| z * row + x))
        .flat_map(|a| [[a, a + row, a + row + 1], [a, a + row + 1, a + 1]])
        .collect();
    mesh_level(corners, triangles)
}

fn grid_heightfield_floor() -> FixedLevel {
    let field = Heightfield::new(49, 49, N::ONE, v(-24.0, 0.0, -24.0), vec![N::ZERO; 49 * 49])
        .expect("heightfield");
    let piece = PieceBuilder::default()
        .heightfield(0, field)
        .expect("heightfield piece");
    FixedLevel::assemble(&[piece])
}

struct Run {
    entry: BodyEntry,
    path: Vec<(Vector3, Vector3)>,
    begins: usize,
    ends: usize,
    primitives: Vec<u32>,
}

/// Step one body over `level` and record where it went, how fast and what it touched.
fn run(level: &FixedLevel, body: Body, friction: N, ticks: u64) -> Run {
    let mut bodies = vec![BodyEntry {
        id: StableId(1),
        body,
    }];
    let input = LevelInput {
        level,
        layers: 1,
        friction,
        restitution: N::ZERO,
        piece_ids: None,
    };
    let (mut contacts, mut step, mut events) = (Contacts::new(), BodyStep::new(), Vec::new());
    let mut path = Vec::new();
    let mut primitives = Vec::new();
    for tick in 0..ticks {
        step.step_with_level(
            tick,
            &Settings::default(),
            &mut bodies,
            Some(input),
            &mut contacts,
            &mut events,
        )
        .expect("step");
        path.push((bodies[0].body.position, bodies[0].body.linear));
        for entry in contacts.entries().iter().filter(|entry| entry.touching()) {
            if let ContactTarget::LevelPrimitive { primitive, .. } = entry.key.target
                && !primitives.contains(&primitive)
            {
                primitives.push(primitive);
            }
        }
    }
    let count = |kind| events.iter().filter(|event| event.kind == kind).count();
    Run {
        begins: count(ContactEventKind::Begin),
        ends: count(ContactEventKind::End),
        entry: bodies.remove(0),
        path,
        primitives,
    }
}

/// A turn of `heading` about y, then `lay` in the body's own frame.
fn headed(heading: (f32, f32), lay: [f32; 4]) -> Turn {
    // Half-angle form of the heading (cos, sin): body x turns to (cos, 0, sin).
    let w = ((N::ONE + n(heading.0)) * n(0.5)).sqrt();
    let y = -n(heading.1) / (n(2.0) * w);
    let [lw, lx, ly, lz] = lay.map(n);
    Turn::new(
        w * lw - y * ly,
        w * lx + y * lz,
        w * ly + y * lw,
        w * lz - y * lx,
    )
    .expect("turn")
}

const LIE: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn movers(heading: (f32, f32)) -> [(&'static str, BodyShape, f32, Turn, Option<f32>); 6] {
    let cuboid = |half: f32| BodyShape::Cuboid {
        half_extents: v(half, half, half),
    };
    let capsule = BodyShape::Capsule {
        half_height: n(0.4),
        radius: n(0.25),
    };
    let upright = headed(heading, [1.0, 0.0, 0.0, 0.0]);
    [
        ("crate", cuboid(0.5), 0.5, upright, None),
        ("small crate", cuboid(0.2), 0.2, upright, None),
        (
            "capsule lengthwise",
            capsule.clone(),
            0.25,
            headed(heading, [LIE, 0.0, 0.0, LIE]),
            None,
        ),
        (
            "capsule crosswise",
            capsule,
            0.25,
            headed(heading, [LIE, LIE, 0.0, 0.0]),
            Some(0.25),
        ),
        (
            "ball",
            BodyShape::Sphere { radius: n(0.5) },
            0.5,
            upright,
            Some(0.5),
        ),
        (
            "small ball",
            BodyShape::Sphere { radius: n(0.11) },
            0.11,
            upright,
            Some(0.11),
        ),
    ]
}

/// Slide or roll every mover over `floor` and over a box, and hold the two runs together.
fn match_box_floor(label: &str, floor: &FixedLevel, one_piece: bool) {
    let whole = box_floor();
    for speed in [1.0_f32, 5.0, 20.0] {
        for heading in [(1.0_f32, 0.0_f32), (0.8, 0.6), (0.28, -0.96)] {
            for start in [(0.3_f32, 0.13_f32), (0.97, -0.02)] {
                for (name, shape, height, turn, radius) in movers(heading) {
                    let along = v(heading.0, 0.0, heading.1);
                    let across = Vector3::new(-n(heading.1), N::ZERO, n(heading.0));
                    let from = along * -n(speed).min(n(10.0)) + v(start.0, height, start.1);
                    let mut body = Body::solid(shape, N::ONE, from, turn).expect("body");
                    body.linear = along * n(speed);
                    body.restitution = N::ZERO;
                    let friction = match radius {
                        Some(radius) => {
                            body.angular = -across * (n(speed) / n(radius));
                            n(0.5)
                        }
                        None => N::ZERO,
                    };
                    body.friction = friction;
                    // Two rolling line contacts are solved one after the other, so a capsule
                    // yaws a little even on the box. The seams may add to that, not start it.
                    let aside = 0.02;
                    let ticks = if speed > 10.0 { 60 } else { 100 };
                    let want = run(&whole, body.clone(), friction, ticks);
                    let got = run(floor, body, friction, ticks);
                    let case =
                        format!("{label}/{name} at {speed} m/s along {heading:?} from {start:?}");
                    for (tick, (got, want)) in got.path.iter().zip(&want.path).enumerate() {
                        let off = got.0 - want.0;
                        assert!(
                            (got.1.dot(along) - want.1.dot(along)).abs() <= n(0.02) * n(speed),
                            "{case}, tick {tick}: speed {:?}, box {:?}",
                            got.1,
                            want.1
                        );
                        assert!(
                            off.y.abs() <= n(0.02),
                            "{case}, tick {tick}: height off {off:?}"
                        );
                        assert!(
                            off.dot(across).abs() <= n(aside),
                            "{case}, tick {tick}: pushed aside {off:?}"
                        );
                    }
                    assert!(
                        got.primitives.len() > 1 || !one_piece || speed < 5.0,
                        "{case}: no seam"
                    );
                    if one_piece {
                        assert_eq!((got.begins, got.ends), (1, 0), "{case}: events");
                    }
                }
            }
        }
    }
}

#[test]
fn two_triangle_floor_carries_bodies_like_a_box() {
    match_box_floor("two triangles", &two_triangle_floor(), true);
}

#[test]
fn grid_mesh_floor_carries_bodies_like_a_box() {
    match_box_floor("grid mesh", &grid_mesh_floor(), true);
}

#[test]
fn heightfield_floor_carries_bodies_like_a_box() {
    match_box_floor("heightfield", &grid_heightfield_floor(), true);
}

#[test]
fn tiled_box_floor_carries_bodies_like_a_box() {
    match_box_floor("tiled boxes", &tiled_box_floor(), false);
}

/// The slope test's 3-4-5 slide with the mesh diagonal laid across the crate's path.
#[test]
fn slope_slide_keeps_its_line_wherever_the_diagonal_crosses() {
    let down = v(0.8, -0.6, 0.0);
    let up = v(0.6, 0.8, 0.0);
    let side = v(0.0, 0.0, 1.0);
    let turn = Turn::new(n(0.948_683_3), N::ZERO, N::ZERO, n(-0.316_227_76)).expect("turn");
    let acceleration = n(9.81) * (n(0.6) - n(0.25) * n(0.8));
    for (length, width) in [(14.0_f32, 8.0_f32), (16.0, 8.0), (10.0, 20.0), (8.0, 8.0)] {
        for flip in [false, true] {
            for crossing in [0.4_f32, 0.8, 1.2, 1.6, 2.0] {
                // The diagonal passes the crate's line `crossing` down the slope from its start.
                let (top, far) = (
                    n(crossing) - n(length) * n(0.5),
                    n(crossing) + n(length) * n(0.5),
                );
                let half = n(width) * n(if flip { -0.5 } else { 0.5 });
                let corner = |x: N, z: N| down * x + side * z;
                let level = mesh_level(
                    vec![
                        corner(top, -half),
                        corner(top, half),
                        corner(far, half),
                        corner(far, -half),
                    ],
                    vec![[0, 1, 2], [0, 2, 3]],
                );
                let from = up * n(0.5);
                let mut body = Body::solid(
                    BodyShape::Cuboid {
                        half_extents: v(0.5, 0.5, 0.5),
                    },
                    N::ONE,
                    from,
                    turn,
                )
                .expect("crate");
                body.friction = n(0.25);
                body.restitution = N::ZERO;
                let ran = run(&level, body, n(0.25), 60);
                let case = format!("{length} by {width} m, flip {flip}, crossing at {crossing} m");
                assert_eq!(ran.primitives.len(), 2, "{case}: both triangles touched");
                let speed = ran.entry.body.linear.dot(down);
                let slid = (ran.entry.body.position - from).dot(down);
                assert!(
                    (speed - acceleration).abs() <= n(0.05) * acceleration,
                    "{case}: speed {speed:?}, want {acceleration:?}"
                );
                let want = acceleration * n(0.5);
                assert!(
                    (slid - want).abs() <= n(0.08) * want,
                    "{case}: slid {slid:?}"
                );
                for (position, _) in ran.path {
                    let off = position - from;
                    assert!(off.dot(up) <= n(0.02), "{case}: hopped {off:?}");
                    assert!(off.z.abs() <= n(0.02), "{case}: pushed aside {off:?}");
                }
            }
        }
    }
}

/// A round body dropped straight down stays where it lands, wherever that is in a cell.
#[test]
fn round_bodies_dropped_on_a_flat_heightfield_stay_put() {
    let level = flat_heightfield_level();
    let shapes = [
        (BodyShape::Sphere { radius: n(0.4) }, 0.4, Turn::IDENTITY),
        (
            BodyShape::Capsule {
                half_height: n(0.4),
                radius: n(0.25),
            },
            0.25,
            headed((1.0, 0.0), [LIE, 0.0, 0.0, LIE]),
        ),
    ];
    for (shape, height, turn) in shapes {
        for drop in [0.05_f32, 1.0] {
            for (x, z) in [
                (0.0_f32, 0.0_f32),
                (0.03, 0.5),
                (0.5, 0.03),
                (0.5, 0.52),
                (0.98, 1.0),
                (1.4, 0.3),
                (1.97, 1.98),
            ] {
                let from = Vector3::new(n(x), n(height) + n(drop), n(z));
                let mut body = Body::solid(shape.clone(), N::ONE, from, turn).expect("body");
                body.friction = n(0.6);
                body.restitution = N::ZERO;
                let ran = run(&level, body, n(0.6), 600);
                let off = ran.entry.body.position - ran.path[300].0;
                assert!(
                    (off.x * off.x + off.z * off.z).sqrt() < n(0.01),
                    "from {from:?}: drifted {off:?}"
                );
                let landed = ran.entry.body.position - from;
                assert!(
                    (landed.x * landed.x + landed.z * landed.z).sqrt() < n(0.02),
                    "from {from:?}: rolled away {landed:?}"
                );
                assert!(
                    ran.entry.body.linear.length() < n(0.05),
                    "from {from:?}: moving"
                );
            }
        }
    }
}

/// Edges the surface really has still stop a body: a kerb and wall inside one mesh, and the
/// rim of an open mesh met from the side.
#[test]
fn real_edges_still_stop_bodies() {
    let stepped = |rise: f32| {
        mesh_level(
            vec![
                v(-8.0, 0.0, -8.0),
                v(-8.0, 0.0, 8.0),
                v(1.0, 0.0, 8.0),
                v(1.0, 0.0, -8.0),
                v(1.0, rise, 8.0),
                v(1.0, rise, -8.0),
                v(8.0, rise, 8.0),
                v(8.0, rise, -8.0),
            ],
            vec![
                [0, 1, 2],
                [0, 2, 3],
                [3, 2, 4],
                [3, 4, 5],
                [5, 4, 6],
                [5, 6, 7],
            ],
        )
    };
    let shelf = mesh_level(
        vec![
            v(1.0, 0.45, -8.0),
            v(1.0, 0.45, 8.0),
            v(8.0, 0.45, 8.0),
            v(8.0, 0.45, -8.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    for (label, level) in [
        ("kerb", stepped(0.15)),
        ("wall", stepped(3.0)),
        ("shelf", shelf),
    ] {
        for speed in [1.0_f32, 5.0, 20.0] {
            for z in [0.13_f32, 3.0, -2.4] {
                let mut body = Body::solid(
                    BodyShape::Cuboid {
                        half_extents: v(0.5, 0.5, 0.5),
                    },
                    N::ONE,
                    v(-1.0, 0.5, z),
                    Turn::IDENTITY,
                )
                .expect("crate");
                body.linear = v(speed, 0.0, 0.0);
                body.friction = N::ZERO;
                body.restitution = N::ZERO;
                body.gravity_scale = if label == "shelf" { N::ZERO } else { N::ONE };
                let ran = run(&level, body, N::ZERO, 120);
                let case = format!("{label} at {speed} m/s, z {z}");
                // A fast crate may tip over the kerb. The other two hold it back for good.
                if label != "kerb" || speed < 5.0 {
                    let reached = ran.path.iter().fold(n(-9.0), |far, at| far.max(at.0.x));
                    assert!(reached <= n(0.55), "{case}: reached {reached:?}");
                }
                let hit = ran.path.iter().any(|at| at.1.x <= n(0.7) * n(speed));
                assert!(hit, "{case}: passed through");
            }
        }
    }
}
