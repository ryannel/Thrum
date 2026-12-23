//! Bodies crossing the joins between level triangles and level boxes: they must move as on
//! one whole floor, while a real step, wall or open edge still stops them.
use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, CompoundShape, ContactEventKind, ContactTarget, Contacts,
    FixedLevel, Heightfield, LevelInput, MeshPlacement, MeshSource, PartShape, PieceBuilder,
    Settings, ShapePart, Turn, UnitTurn, Vector3,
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
    turns: Vec<Turn>,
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
    let mut turns = Vec::new();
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
        turns.push(bodies[0].body.turn);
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
        turns,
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

/// Repeatable numbers for a sweep of poses.
struct Sweep(u64);

impl Sweep {
    /// The next number from `low` to `high`.
    fn next(&mut self, low: f32, high: f32) -> N {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let step = i32::try_from(self.0 >> 48).expect("sixteen bits");
        n(low) + (n(high) - n(low)) * (N::from_i32(step) / n(65_536.0))
    }

    fn yaw(&mut self) -> Turn {
        loop {
            let (w, y) = (self.next(-1.0, 1.0), self.next(-1.0, 1.0));
            let square = w * w + y * y;
            if square > n(0.01) && square <= N::ONE {
                let length = square.sqrt();
                return Turn::new(w / length, N::ZERO, y / length, N::ZERO).expect("yaw");
            }
        }
    }
}

fn frictionless_crate(half: N, position: Vector3, turn: Turn, linear: Vector3) -> Body {
    let shape = BodyShape::Cuboid {
        half_extents: Vector3::new(half, half, half),
    };
    let mut body = Body::solid(shape, N::ONE, position, turn).expect("crate");
    body.linear = linear;
    body.friction = N::ZERO;
    body.restitution = N::ZERO;
    body
}

fn cells(cell: f32, count: i32) -> FixedLevel {
    let half = -n(cell) * N::from_i32(count) * n(0.5);
    let samples = usize::try_from((count + 1) * (count + 1)).expect("samples");
    let field = Heightfield::new(
        count + 1,
        count + 1,
        n(cell),
        Vector3::new(half, N::ZERO, half),
        vec![N::ZERO; samples],
    )
    .expect("heightfield");
    let piece = PieceBuilder::default()
        .heightfield(0, field)
        .expect("heightfield piece");
    FixedLevel::assemble(&[piece])
}

/// One tick from each of many poses whose leading side is about to pass, or has just reached,
/// a point 0 to 10 mm from a grid corner. A flat floor may only push such a crate upwards.
#[test]
fn a_flat_floor_never_pushes_a_turned_crate_sideways() {
    let mut sweep = Sweep(20_261_223);
    for (label, level) in [
        ("0.5 m cells", cells(0.5, 16)),
        ("1 m cells", cells(1.0, 12)),
        ("2 m cells", cells(2.0, 8)),
        ("1 m mesh", grid_mesh_floor()),
    ] {
        for pose in 0..2500 {
            let turn = sweep.yaw();
            let ahead = turn.rotate(v(1.0, 0.0, 0.0));
            let aside = turn.rotate(v(0.0, 0.0, 1.0));
            let speed = sweep.next(0.5, 20.0);
            let gap = sweep.next(-0.004, 1.0).max(N::ZERO) * speed / n(60.0);
            let near = sweep.yaw().rotate(v(1.0, 0.0, 0.0)) * sweep.next(0.0, 0.01);
            let mut position = near - ahead * (n(0.5) + gap) + aside * sweep.next(-0.5, 0.5);
            position.y = n(0.5) - sweep.next(0.0, 0.002);
            let linear = ahead * speed;
            let ran = run(
                &level,
                frictionless_crate(n(0.5), position, turn, linear),
                N::ZERO,
                1,
            );
            let change = ran.entry.body.linear - linear;
            let push = change.x.abs().max(change.z.abs());
            let spin = ran.entry.body.angular.length();
            assert!(
                push <= n(0.002) && spin <= n(0.02),
                "{label}, pose {pose}: pushed {change:?}, spin {spin:?}, from {position:?} {turn:?}"
            );
        }
    }
}

#[test]
fn turned_crates_slide_straight_over_any_cells() {
    let mut sweep = Sweep(7);
    for (label, level) in [
        ("0.5 m cells", cells(0.5, 96)),
        ("1 m mesh", grid_mesh_floor()),
    ] {
        for trial in 0..60 {
            let speed = [3.0_f32, 8.0, 20.0][trial % 3];
            let half = [0.5_f32, 0.2][trial % 2];
            let along = sweep.yaw().rotate(v(1.0, 0.0, 0.0));
            let mut from = Vector3::new(sweep.next(0.0, 2.0), N::ZERO, sweep.next(0.0, 2.0))
                - along * n(speed).min(n(10.0));
            from.y = n(half);
            let crated = frictionless_crate(n(half), from, sweep.yaw(), along * n(speed));
            let ran = run(&level, crated, N::ZERO, 60);
            for (position, linear) in ran.path {
                let off = position - from;
                let aside = off - along * off.dot(along);
                assert!(
                    (linear.length() - n(speed)).abs() <= n(0.02) * n(speed)
                        && aside.length() <= n(0.02),
                    "{label}, trial {trial}: at {off:?} moving {linear:?}, sent {along:?} at {speed}"
                );
            }
        }
    }
}

/// Down a 10% bank and over the fold onto a flat floor: dividing the same ground finely must
/// not cost the crate its speed or lift it.
#[test]
fn a_fold_in_fine_ground_acts_as_in_coarse_ground() {
    let folded = |lines: &[i32], rows: i32| {
        let mut corners = Vec::new();
        for row in 0..=rows {
            let z = N::from_i32(row * 32 / rows - 16);
            for &x in lines {
                let x = N::from_i32(x);
                let height = (n(-4.0) - x).max(N::ZERO) * n(0.1);
                corners.push(Vector3::new(x, height, z));
            }
        }
        let across = u32::try_from(lines.len()).expect("lines");
        let triangles = (0..u32::try_from(rows).expect("rows"))
            .flat_map(|row| (0..across - 1).map(move |x| row * across + x))
            .flat_map(|a| [[a, a + across, a + across + 1], [a, a + across + 1, a + 1]])
            .collect();
        mesh_level(corners, triangles)
    };
    let coarse = folded(&[-20, -4, 20], 1);
    let fine = folded(&(-20..=20).collect::<Vec<_>>(), 32);
    // The bank falls by 0.1 in 1 along x: its unit direction, its normal and the matching turn.
    let down = v(0.995_037_2, -0.099_503_72, 0.0);
    let up = v(0.099_503_72, 0.995_037_2, 0.0);
    let turn = Turn::new(n(0.998_758_5), N::ZERO, N::ZERO, n(-0.049_813_7)).expect("bank turn");
    for speed in [2.0_f32, 6.0] {
        for start in 0..30_i32 {
            let z = N::from_i32(start) * n(0.133) - n(2.0);
            let x = N::from_i32(start) * n(0.03) - n(7.0);
            let from = Vector3::new(x, (n(-4.0) - x) * n(0.1), z) + up * n(0.4);
            let send = |level: &FixedLevel| {
                let body = frictionless_crate(n(0.4), from, turn, down * n(speed));
                run(level, body, N::ZERO, 150)
            };
            let (want, got) = (send(&coarse), send(&fine));
            let case = format!("{speed} m/s, start {start}");
            let (kept, whole) = (got.entry.body.linear, want.entry.body.linear);
            assert!(
                kept.x >= n(0.95) * whole.x && kept.z.abs() <= n(0.05),
                "{case}: left at {kept:?}, coarse ground {whole:?}"
            );
            let top = got
                .path
                .iter()
                .filter(|at| at.0.x > n(-3.4))
                .fold(N::ZERO, |high, at| high.max(at.0.y));
            assert!(top <= n(0.45), "{case}: hopped to {top:?}");
        }
    }
}

/// The corner of a turned crate meets a real edge 0 to 10 mm from one of the edge's many
/// corners. It has to be stopped there as by an edge that is not divided.
#[test]
fn a_finely_divided_edge_still_stops_a_crate_at_its_corners() {
    let shelf = |rows: i32| {
        let corners = (0..=rows)
            .flat_map(|row| {
                let z = N::from_i32(row * 8 / rows - 4);
                [
                    Vector3::new(N::ZERO, N::ZERO, z),
                    Vector3::new(N::ONE, N::ZERO, z),
                ]
            })
            .collect();
        let triangles = (0..u32::try_from(rows).expect("rows"))
            .flat_map(|row| {
                let a = row * 2;
                [[a, a + 2, a + 3], [a, a + 3, a + 1]]
            })
            .collect();
        mesh_level(corners, triangles)
    };
    let (whole, divided) = (shelf(1), shelf(8));
    let mut sweep = Sweep(11);
    for trial in 0..200 {
        let speed = [1.0_f32, 5.0, 20.0][trial % 3];
        // Up to 45 degrees either way, so that a corner leads.
        let y = sweep.next(-0.38, 0.38);
        let turn = Turn::new((N::ONE - y * y).sqrt(), N::ZERO, y, N::ZERO).expect("turn");
        let lead = [n(0.5), n(-0.5)]
            .map(|z| turn.rotate(Vector3::new(n(0.5), N::ZERO, z)))
            .into_iter()
            .reduce(|a, b| if a.x > b.x { a } else { b })
            .expect("two corners");
        let reaches = Vector3::new(-sweep.next(0.0, 0.3), N::ZERO, sweep.next(-0.01, 0.01));
        let mut body = frictionless_crate(n(0.5), reaches - lead, turn, v(speed, 0.0, 0.0));
        body.gravity_scale = N::ZERO;
        let send = |level: &FixedLevel| run(level, body.clone(), N::ZERO, 20);
        let (want, got) = (send(&whole), send(&divided));
        let case = format!("trial {trial} at {speed} m/s, {turn:?}, corner at {reaches:?}");
        let struck = |run: &Run| {
            let slowed = run.entry.body.linear.x < n(0.95) * n(speed);
            slowed || run.entry.body.angular.length() > n(0.05) * n(speed)
        };
        assert!(
            struck(&want) || speed < 2.0,
            "{case}: missed the whole edge"
        );
        // How far any corner of the crate gets past the edge, which stands across x at 0.
        let past = |run: &Run| {
            let corners = run.path.iter().zip(&run.turns).flat_map(|(at, turn)| {
                [(0.5, 0.5), (0.5, -0.5), (-0.5, 0.5), (-0.5, -0.5)]
                    .map(|(x, z)| (at.0 + turn.rotate(v(x, 0.0, z))).x)
            });
            corners.fold(n(-9.0), N::max)
        };
        let (allowed, reached) = (past(&want).max(N::ZERO) + n(0.01), past(&got));
        assert!(
            reached <= allowed,
            "{case}: {reached:?} past the divided edge, {allowed:?} allowed"
        );
    }
}

/// A crate's lowest share of its speed, and greatest rise, as it slides from x -2 over 4 m of
/// `ground` whose join is at x 0.
fn slide_over(
    ground: &[Body],
    level: Option<&FixedLevel>,
    (speed, ticks): (f32, u64),
    yaw: (f32, f32),
) -> (N, N) {
    let turn = headed(yaw, [1.0, 0.0, 0.0, 0.0]);
    let mut bodies: Vec<_> = ground
        .iter()
        .zip([1, 20])
        .map(|(body, id)| BodyEntry {
            id: StableId(id),
            body: body
                .clone()
                .with_material(N::ZERO, N::ZERO)
                .expect("smooth"),
        })
        .collect();
    let at = bodies.len();
    // Between the two identities, so that the crate is each side of a contact in turn.
    bodies.push(BodyEntry {
        id: StableId(9),
        body: frictionless_crate(n(0.5), v(-2.0, 0.5, 0.13), turn, v(speed, 0.0, 0.0)),
    });
    let input = level.map(|level| LevelInput {
        level,
        layers: 1,
        friction: N::ZERO,
        restitution: N::ZERO,
        piece_ids: None,
    });
    let (mut contacts, mut step, mut events) = (Contacts::new(), BodyStep::new(), Vec::new());
    let (mut kept, mut rose) = (N::ONE, N::ZERO);
    for tick in 0..ticks {
        let settings = Settings::default();
        step.step_with_level(
            tick,
            &settings,
            &mut bodies,
            input,
            &mut contacts,
            &mut events,
        )
        .expect("step");
        kept = kept.min(bodies[at].body.linear.x / n(speed));
        rose = rose.max(bodies[at].body.position.y - n(0.5));
    }
    (kept, rose)
}

/// Static and kinematic boxes laid side by side are one floor, as level boxes are, whether they
/// are two bodies, two parts of one, or a body beside the level. A kerb still stops the crate.
#[test]
fn boxes_side_by_side_carry_a_crate_as_one_floor() {
    let half = v(5.0, 0.5, 5.0);
    let slab = BodyShape::Cuboid { half_extents: half };
    let fixed = |x: f32, top: f32| {
        let middle = Vector3::new(n(x), n(top) - n(0.5), N::ZERO);
        Body::fixed(slab.clone(), middle, Turn::IDENTITY).expect("slab")
    };
    let part = |id, x: f32| ShapePart {
        id,
        shape: PartShape::Cuboid { half_extents: half },
        offset: v(x, 0.0, 0.0),
        turn: UnitTurn::IDENTITY,
    };
    let pair = CompoundShape::new(&[part(1, -5.0), part(2, 5.0)]).expect("two parts");
    let whole = Body::fixed(BodyShape::Compound(pair), v(0.0, -0.5, 0.0), Turn::IDENTITY);
    let lift = Body::kinematic(slab.clone(), v(5.0, -0.5, 0.0), Turn::IDENTITY).expect("lift");
    let beside = PieceBuilder::default()
        .solid_box(
            0,
            v(-5.0, -0.5, 0.0),
            [v(5.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 5.0)],
        )
        .expect("piece");
    let beside = FixedLevel::assemble(&[beside]);
    // Ground that ends at the join, 4 m wide, on one side of the crate's path or on both.
    let bank = |id, z: f32| ShapePart {
        id,
        shape: PartShape::Cuboid {
            half_extents: v(5.0, 0.5, 2.0),
        },
        offset: v(0.0, 0.0, z),
        turn: UnitTurn::IDENTITY,
    };
    let banks = |parts: &[ShapePart]| {
        let shape = BodyShape::Compound(CompoundShape::new(parts).expect("banks"));
        Body::fixed(shape, v(-5.0, -0.5, 0.0), Turn::IDENTITY).expect("banks")
    };
    let floors: [(&str, Vec<Body>, Option<&FixedLevel>); 8] = [
        (
            "a hole on one side",
            vec![banks(&[bank(1, 2.0)]), fixed(5.0, 0.0)],
            None,
        ),
        (
            "a trench between",
            vec![banks(&[bank(1, 2.25), bank(2, -2.25)]), fixed(5.0, 0.0)],
            None,
        ),
        ("two bodies", vec![fixed(-5.0, 0.0), fixed(5.0, 0.0)], None),
        ("two parts", vec![whole.expect("whole")], None),
        ("body and lift", vec![fixed(-5.0, 0.0), lift.clone()], None),
        ("level and lift", vec![lift], Some(&beside)),
        (
            "2 mm crack",
            vec![fixed(-5.0, 0.0), fixed(5.002, 0.0)],
            None,
        ),
        ("2 mm lip", vec![fixed(-5.0, 0.0), fixed(5.0, 0.002)], None),
    ];
    for pace in [(1.0_f32, 240), (5.0, 48), (20.0, 12)] {
        let speed = pace.0;
        for yaw in [(1.0_f32, 0.0_f32), (0.92, 0.391_918), (0.6, 0.8)] {
            for (name, ground, level) in &floors {
                let (kept, rose) = slide_over(ground, *level, pace, yaw);
                assert!(
                    kept >= n(0.98) && rose <= n(0.003),
                    "{name} at {speed} m/s, yaw {yaw:?}: kept {kept:?} of its speed, rose {rose:?}"
                );
            }
            let kerb = [fixed(-5.0, 0.0), fixed(5.0, 0.02)];
            let (kept, _) = slide_over(&kerb, None, pace, yaw);
            assert!(
                kept <= n(0.7),
                "kerb at {speed} m/s, yaw {yaw:?}: kept {kept:?}"
            );
        }
    }
}

/// Down a box ramp onto a box floor whose top meets it at the origin. The floor's rim lies in
/// the ramp's surface there, and is no step.
#[test]
fn a_fold_between_two_boxes_does_not_trip_a_body() {
    for (sine, cosine) in [
        (0.034_899_5_f32, 0.999_390_8_f32),
        (0.104_528_46, 0.994_521_9),
    ] {
        let (down, up) = (v(cosine, -sine, 0.0), v(sine, cosine, 0.0));
        let half = N::ONE / n(2.0);
        let bank = Turn::new(
            ((N::ONE + n(cosine)) * half).sqrt(),
            N::ZERO,
            N::ZERO,
            -((N::ONE - n(cosine)) * half).sqrt(),
        )
        .expect("bank turn");
        let mut builder = PieceBuilder::default();
        let long = v(0.0, 0.0, 5.0);
        let ramp = builder.solid_box(
            0,
            down * n(-5.0) - up * half,
            [down * n(5.0), up * half, long],
        );
        let floor = builder.solid_box(
            0,
            v(5.0, -0.5, 0.0),
            [v(5.0, 0.0, 0.0), v(0.0, 0.5, 0.0), long],
        );
        let level = FixedLevel::assemble(&[ramp.expect("ramp"), floor.expect("floor")]);
        let shapes = [
            BodyShape::Sphere { radius: n(0.4) },
            BodyShape::Cuboid {
                half_extents: v(0.4, 0.4, 0.4),
            },
        ];
        for (shape, hop) in shapes.into_iter().zip([0.001_f32, 0.02]) {
            for speed in [2.0_f32, 6.0] {
                let from = down * n(-1.5) + up * n(0.4) + v(0.0, 0.0, 0.13);
                let mut body = Body::solid(shape.clone(), N::ONE, from, bank).expect("body");
                body.linear = down * n(speed);
                body.friction = N::ZERO;
                body.restitution = N::ZERO;
                let ticks = if speed > 3.0 { 28 } else { 84 };
                let ran = run(&level, body, N::ZERO, ticks);
                let case = format!("{shape:?} at {speed} m/s down a slope of {sine}");
                for (at, linear) in ran.path {
                    assert!(linear.length() >= n(0.99) * n(speed), "{case}: {linear:?}");
                    let clear = at.y.min(at.dot(up)) - n(0.4);
                    assert!(clear <= n(hop), "{case}: hopped {clear:?} at {at:?}");
                }
            }
        }
    }
}

/// Box of centre and half extents.
type Slab = ([f32; 3], [f32; 3]);

fn vector([x, y, z]: [f32; 3]) -> Vector3 {
    v(x, y, z)
}

/// The slabs as level pieces, static or kinematic bodies, or each in turn. The first body is
/// given the identity 1.
fn built(build: &str, slabs: &[Slab]) -> (Vec<BodyEntry>, FixedLevel) {
    let mut bodies = Vec::new();
    let mut pieces = Vec::new();
    for (&(centre, half), at) in slabs.iter().zip(0_u8..) {
        let (centre, half) = (vector(centre), vector(half));
        let kind = match build {
            "mixed" => ["level", "static", "kinematic"][usize::from(at % 3)],
            _ => build,
        };
        if kind == "level" {
            let edges = [
                Vector3::new(half.x, N::ZERO, N::ZERO),
                Vector3::new(N::ZERO, half.y, N::ZERO),
                Vector3::new(N::ZERO, N::ZERO, half.z),
            ];
            let piece = PieceBuilder::default().solid_box(0, centre, edges);
            pieces.push(piece.expect("piece"));
            continue;
        }
        let make = if kind == "static" {
            Body::fixed
        } else {
            Body::kinematic
        };
        let shape = BodyShape::Cuboid { half_extents: half };
        bodies.push(BodyEntry {
            id: StableId(1 + u128::from(at)),
            body: make(shape, centre, Turn::IDENTITY).expect("slab"),
        });
    }
    (bodies, FixedLevel::assemble(&pieces))
}

fn step_among(
    step: &mut BodyStep,
    level: &FixedLevel,
    bodies: &mut [BodyEntry],
    contacts: &mut Contacts,
) {
    let input = LevelInput {
        level,
        layers: 1,
        friction: n(0.6),
        restitution: N::ZERO,
        piece_ids: None,
    };
    let settings = Settings::default();
    step.step_with_level(0, &settings, bodies, Some(input), contacts, &mut Vec::new())
        .expect("step");
}

/// The lowest corner of a cuboid body.
fn lowest(body: &Body) -> N {
    let BodyShape::Cuboid { half_extents } = body.shape() else {
        panic!("a cuboid");
    };
    let half = *half_extents;
    let axis = |edge: Vector3| body.turn.rotate(edge).y.abs();
    let drop = axis(Vector3::new(half.x, N::ZERO, N::ZERO))
        + axis(Vector3::new(N::ZERO, half.y, N::ZERO))
        + axis(Vector3::new(N::ZERO, N::ZERO, half.z));
    body.position.y - drop
}

/// Ground that the body beside it nearly fills. The floor's top is at 0 and `gap` is left on
/// each side of a body of `half`.
fn snug_places(half: [f32; 3], gap: f32) -> [(&'static str, Vec<Slab>); 6] {
    let [x, _, z] = half;
    let floor = ([0.0, -0.5, 0.0], [5.0, 0.5, 5.0]);
    let side = |sign: f32, rise: f32, long: f32| {
        let middle = sign * (x + gap + 0.5);
        ([middle, rise - 1.0, 0.0], [0.5, 1.0, long])
    };
    let end = |sign: f32| ([0.0, 1.0, sign * (z + gap + 0.5)], [2.0, 2.0, 0.5]);
    // The body stands over the join, with most of it on the second.
    let tiles = [
        ([-4.7 * x - 0.7, -0.5, 0.0], [4.0 * x + 0.7, 0.5, 5.0]),
        ([3.3 * x + 0.7, -0.5, 0.0], [4.0 * x + 0.7, 0.5, 5.0]),
    ];
    let ledge = |sign: f32| ([sign * (x + 0.45), -0.5, 0.0], [0.5, 0.5, 5.0]);
    let slot = [side(1.0, 2.0, 3.0), side(-1.0, 2.0, 3.0)];
    let place = |ground: &[Slab], walls: &[Slab]| [ground, walls].concat();
    [
        ("slot", place(&[floor], &slot)),
        (
            "shaft",
            place(&[floor], &[slot[0], slot[1], end(1.0), end(-1.0)]),
        ),
        (
            "gap in a row of blocks",
            place(&[floor], &[side(1.0, 1.0, z), side(-1.0, 1.0, z)]),
        ),
        (
            "kerbs",
            place(&[floor], &[side(1.0, 0.1, 5.0), side(-1.0, 0.1, 5.0)]),
        ),
        ("slot over a join", place(&tiles, &slot)),
        (
            "shaft with ledges",
            place(
                &[ledge(1.0), ledge(-1.0)],
                &[slot[0], slot[1], end(1.0), end(-1.0)],
            ),
        ),
    ]
}

/// A wall beside a floor rises past it just as the next tile of a floor runs on past a tile's
/// side. Only the second may take the push away.
#[test]
fn a_box_floor_holds_a_body_whatever_stands_beside_it() {
    let bodies: [(&str, [f32; 3]); 4] = [
        ("crate", [0.5, 0.5, 0.5]),
        ("small crate", [0.2, 0.2, 0.2]),
        ("book", [0.02, 0.12, 0.085]),
        ("card", [0.003, 0.1, 0.1]),
    ];
    for build in ["level", "static", "kinematic", "mixed"] {
        for (name, half) in bodies {
            for gap in [0.0_f32, 0.001, 0.003, 0.004] {
                for (place, slabs) in snug_places(half, gap) {
                    // The ledges reach 5 cm under a body's sides. How the slabs are built
                    // matters the same to every body, so only the crates try each way.
                    let small = half[0] < 0.2;
                    if small && (build != "static" || place == "shaft with ledges") {
                        continue;
                    }
                    let (mut entries, level) = built(build, &slabs);
                    let mut stand = |id: u128, y: f32| {
                        let shape = BodyShape::Cuboid {
                            half_extents: vector(half),
                        };
                        let body = Body::solid(shape, N::ONE, v(0.0, y, 0.0), Turn::IDENTITY);
                        entries.push(BodyEntry {
                            id: StableId(id),
                            body: body.expect("body"),
                        });
                    };
                    stand(100, half[1] + 0.06);
                    stand(101, half[1] * 3.0 + 0.12);
                    let (mut step, mut contacts) = (BodyStep::new(), Contacts::new());
                    let case = format!("{name} in a {place}, {build}, {gap} m to each side");
                    for tick in 0..30 {
                        step_among(&mut step, &level, &mut entries, &mut contacts);
                        let low = entries
                            .iter()
                            .find(|entry| entry.id.0 == 100)
                            .map(|entry| lowest(&entry.body))
                            .expect("the lower body");
                        let landed = tick < 20 || low <= n(0.002);
                        assert!(low >= n(-0.003) && landed, "{case}: {low:?} at {tick}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_lift_carries_a_crate_up_a_shaft_that_fits_it() {
    for build in ["level", "static", "kinematic", "mixed"] {
        for gap in [0.0_f32, 0.001, 0.002, 0.003, 0.004] {
            let wall = 1.0 + gap;
            let walls = [
                ([wall, 0.0, 0.0], [0.5, 5.0, 2.0]),
                ([-wall, 0.0, 0.0], [0.5, 5.0, 2.0]),
                ([0.0, 0.0, wall], [2.0, 5.0, 0.5]),
                ([0.0, 0.0, -wall], [2.0, 5.0, 0.5]),
            ];
            let (mut entries, level) = built(build, &walls);
            let deck = BodyShape::Cuboid {
                half_extents: v(0.5, 0.1, 0.5),
            };
            let mut deck = Body::kinematic(deck, v(0.0, -0.1, 0.0), Turn::IDENTITY).expect("deck");
            deck.linear = v(0.0, 0.5, 0.0);
            let half = v(0.5, 0.5, 0.5);
            let shape = BodyShape::Cuboid { half_extents: half };
            let load = Body::solid(shape, N::ONE, v(0.0, 0.5, 0.0), Turn::IDENTITY);
            for (id, body) in [(100, deck), (101, load.expect("load"))] {
                entries.push(BodyEntry {
                    id: StableId(id),
                    body,
                });
            }
            let (mut step, mut contacts) = (BodyStep::new(), Contacts::new());
            for tick in 0..90 {
                step_among(&mut step, &level, &mut entries, &mut contacts);
                let at = |id: u128| entries.iter().find(|entry| entry.id.0 == id);
                let deck = at(100).expect("deck").body.position.y + n(0.1);
                let above = lowest(&at(101).expect("load").body) - deck;
                assert!(
                    above.abs() <= n(0.003),
                    "{build}, {gap} m to each side, tick {tick}: {above:?} above the deck"
                );
            }
        }
    }
}
