//! The design's named ground and the levels of the tile, query and change tests.

use thrum_core::profile::Number;
use thrum_nav::{NavAgent, NavBox, NavLevel, NavMesh, TileBuilder};
use thrum_sim3d::{FixedLevel, MeshPlacement, MeshSource, Piece, PieceBuilder, Vector3};

/// A whole number.
pub fn n(value: i32) -> Number {
    Number::from_i32(value)
}

/// A ratio of whole numbers.
pub fn ratio(numerator: i32, denominator: i32) -> Number {
    n(numerator) / n(denominator)
}

/// A vector.
pub fn v(x: Number, y: Number, z: Number) -> Vector3 {
    Vector3::new(x, y, z)
}

/// A vector of whole numbers.
pub fn vi(x: i32, y: i32, z: i32) -> Vector3 {
    v(n(x), n(y), n(z))
}

/// The SDK's example nav agent: radius 0.5, height 1.8, step 0.3, slopes to 30 degrees.
///
/// # Panics
/// Never: the numbers are valid.
pub fn walker() -> NavAgent {
    NavAgent::new(
        ratio(1, 2),
        ratio(9, 5),
        ratio(3, 10),
        n(3).sqrt() / n(2),
        1,
    )
    .expect("a valid nav agent")
}

/// The example nav agent with half its radius.
pub fn small() -> NavAgent {
    NavAgent {
        radius: ratio(1, 4),
        ..walker()
    }
}

/// Both nav agents of the named ground.
pub fn agents() -> [(&'static str, NavAgent); 2] {
    [("walker", walker()), ("small", small())]
}

/// A solid box on layer 0 between two corners.
///
/// # Panics
/// Panics on a box the builder refuses.
pub fn solid(builder: &mut PieceBuilder, min: Vector3, max: Vector3) -> Piece {
    let center = (min + max) / n(2);
    let half = (max - min) / n(2);
    builder
        .solid_box(
            0,
            center,
            [
                v(half.x, Number::ZERO, Number::ZERO),
                v(Number::ZERO, half.y, Number::ZERO),
                v(Number::ZERO, Number::ZERO, half.z),
            ],
        )
        .expect("a valid box")
}

/// A two-triangle mesh quad on layer 0.
///
/// # Panics
/// Panics on a quad the builder refuses.
pub fn quad(builder: &mut PieceBuilder, corners: [Vector3; 4]) -> Piece {
    builder
        .mesh(
            0,
            &MeshSource::new(corners.to_vec(), vec![[0, 1, 2], [0, 2, 3]]).expect("a valid quad"),
            MeshPlacement::IDENTITY,
        )
        .expect("a valid placement")
}

/// What a named case expects of the mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// The goal is reachable and a mover gets there.
    Open,
    /// The goal is not reachable.
    Closed,
    /// The mesh ends between the radius less one cell and the radius plus
    /// one cell short of the drop at this x, and a mover reaches that end.
    Ledge,
}

/// One case of the named ground: a lane with one feature across it.
pub struct Case {
    /// The case's name.
    pub name: &'static str,
    /// The lane and its feature.
    pub pieces: Vec<Piece>,
    /// Boxes only navigation sees.
    pub nav_boxes: Vec<NavBox>,
    /// Where a walker starts.
    pub start: Vector3,
    /// Where it is asked to go.
    pub goal: Vector3,
    /// What the mesh must do.
    pub expect: Expect,
    /// The x of a feature whose own ground must be closed, or of the drop.
    pub feature: Option<Number>,
}

impl Case {
    /// The case's fixed level.
    pub fn level(&self) -> FixedLevel {
        FixedLevel::assemble(&self.pieces)
    }
}

/// The lane: a floor slab with a drop on each long side, from x -0.5 to
/// `end`, z -2 to 2, its top at y 0.
fn lane(builder: &mut PieceBuilder, end: Number) -> Piece {
    solid(
        builder,
        v(ratio(-1, 2), ratio(-1, 2), n(-2)),
        v(end, Number::ZERO, n(2)),
    )
}

fn across(builder: &mut PieceBuilder, x: [Number; 2], y: [Number; 2]) -> Piece {
    solid(builder, v(x[0], y[0], n(-2)), v(x[1], y[1], n(2)))
}

fn ramp(builder: &mut PieceBuilder, run_hundred_thousandths: i32) -> Vec<Piece> {
    // Rise 1 over the run, from x 3.
    let run = ratio(run_hundred_thousandths, 100_000);
    let top = n(3) + run;
    vec![
        quad(
            builder,
            [
                v(n(3), Number::ZERO, n(-2)),
                v(n(3), Number::ZERO, n(2)),
                v(top, Number::ONE, n(2)),
                v(top, Number::ONE, n(-2)),
            ],
        ),
        across(builder, [top, ratio(25, 2)], [Number::ZERO, Number::ONE]),
    ]
}

fn case(
    name: &'static str,
    pieces: Vec<Piece>,
    goal_y: Number,
    expect: Expect,
    feature: Option<Number>,
) -> Case {
    Case {
        name,
        pieces,
        nav_boxes: Vec::new(),
        start: v(Number::ONE, Number::ZERO, Number::ZERO),
        goal: v(n(11), goal_y, Number::ZERO),
        expect,
        feature,
    }
}

/// The named ground for one nav agent.
pub fn named_ground(agent: &NavAgent) -> Vec<Case> {
    let mut b = PieceBuilder::default();
    let end = ratio(25, 2);
    let mut cases = Vec::new();
    let with = |b: &mut PieceBuilder, mut extra: Vec<Piece>| {
        let mut pieces = vec![lane(b, end)];
        pieces.append(&mut extra);
        pieces
    };
    let six = n(6);
    // Slopes of 29 and 31 degrees against a limit of 30: rise 1 over 1.80405 and 1.66428.
    let extra = ramp(&mut b, 180_405);
    let pieces = with(&mut b, extra);
    cases.push(case("slope-under", pieces, Number::ONE, Expect::Open, None));
    let extra = ramp(&mut b, 166_428);
    let pieces = with(&mut b, extra);
    cases.push(case(
        "slope-over",
        pieces,
        Number::ONE,
        Expect::Closed,
        None,
    ));
    // Steps of 0.27 and 0.33 against 0.3.
    for (name, rise, expect) in [
        ("step-under", ratio(27, 100), Expect::Open),
        ("step-over", ratio(33, 100), Expect::Closed),
    ] {
        let extra = vec![across(&mut b, [six, end], [Number::ZERO, rise])];
        let pieces = with(&mut b, extra);
        cases.push(case(name, pieces, rise, expect, None));
    }
    // A step of 0.15 under a lintel 0.05 above or below the lower floor
    // lifted by the whole step and the body's height, 2.1.
    for (name, bottom, expect) in [
        ("lintel-high", ratio(215, 100), Expect::Open),
        ("lintel-low", ratio(205, 100), Expect::Closed),
    ] {
        let rise = ratio(15, 100);
        let extra = vec![
            across(&mut b, [six, end], [Number::ZERO, rise]),
            across(
                &mut b,
                [ratio(56, 10), ratio(64, 10)],
                [bottom, bottom + ratio(2, 5)],
            ),
        ];
        let pieces = with(&mut b, extra);
        cases.push(case(name, pieces, rise, expect, None));
    }
    // Gaps of 1.8 and 0.95 times the body's width in a wall across the lane.
    for (name, scale, expect) in [
        ("gap-wide", ratio(18, 10), Expect::Open),
        ("gap-narrow", ratio(95, 100), Expect::Closed),
    ] {
        let half = agent.radius * scale;
        let wall = [six, six + ratio(1, 5)];
        let height = [Number::ZERO, n(3)];
        let extra = vec![
            solid(
                &mut b,
                v(wall[0], height[0], n(-2)),
                v(wall[1], height[1], -half),
            ),
            solid(
                &mut b,
                v(wall[0], height[0], half),
                v(wall[1], height[1], n(2)),
            ),
        ];
        let pieces = with(&mut b, extra);
        let closed = (expect == Expect::Closed).then_some(six + ratio(1, 10));
        cases.push(case(name, pieces, Number::ZERO, expect, closed));
    }
    // Ceilings 0.1 above and below the body's height.
    for (name, bottom, expect) in [
        ("ceiling-high", ratio(19, 10), Expect::Open),
        ("ceiling-low", ratio(17, 10), Expect::Closed),
    ] {
        let extra = vec![across(
            &mut b,
            [n(5), n(7)],
            [bottom, bottom + ratio(3, 10)],
        )];
        let pieces = with(&mut b, extra);
        let closed = (expect == Expect::Closed).then_some(six);
        cases.push(case(name, pieces, Number::ZERO, expect, closed));
    }
    // A ledge: the lane ends at x 8 over nothing.
    let pieces = vec![lane(&mut b, n(8))];
    cases.push(case(
        "ledge",
        pieces,
        Number::ZERO,
        Expect::Ledge,
        Some(n(8)),
    ));
    // A wall one hundredth thick, between cell centres for every fraction compared.
    let thin = [ratio(6015, 1000), ratio(6025, 1000)];
    let extra = vec![across(&mut b, thin, [Number::ZERO, n(3)])];
    let pieces = with(&mut b, extra);
    let at = Some(ratio(602, 100));
    cases.push(case("thin-wall", pieces, Number::ZERO, Expect::Closed, at));
    // A wall of no thickness: two vertical triangles.
    let x = ratio(13, 2);
    let extra = vec![quad(
        &mut b,
        [
            v(x, Number::ZERO, n(-2)),
            v(x, n(3), n(-2)),
            v(x, n(3), n(2)),
            v(x, Number::ZERO, n(2)),
        ],
    )];
    let pieces = with(&mut b, extra);
    cases.push(case(
        "vertical-wall",
        pieces,
        Number::ZERO,
        Expect::Closed,
        Some(x),
    ));
    // A box only navigation sees, across the lane.
    let pieces = with(&mut b, Vec::new());
    let mut removed = case("nav-box", pieces, Number::ZERO, Expect::Closed, Some(six));
    removed.nav_boxes.push(NavBox {
        min: v(ratio(11, 2), ratio(-1, 2), n(-3)),
        max: v(ratio(13, 2), ratio(1, 2), n(3)),
    });
    cases.push(removed);
    cases
}

/// Build a case's mesh whole.
pub fn mesh_of(case: &Case, agent: NavAgent, builder: &mut TileBuilder) -> NavMesh {
    let level = case.level();
    let nav = NavLevel::new(&level).with_nav_boxes(&case.nav_boxes);
    NavMesh::build_whole(nav, agent, builder)
}

/// Farthest x the mesh reaches along the lane's middle third.
///
/// # Panics
/// Panics if a fixture piece or move is refused, which a valid fixture never is.
pub fn mesh_reach_x(mesh: &NavMesh) -> Option<Number> {
    let mut far: Option<Number> = None;
    for tile in mesh.tiles() {
        for (index, _) in tile.polygons.iter().enumerate() {
            let poly = thrum_nav::PolyRef {
                tile: tile.coord,
                poly: u16::try_from(index).expect("a polygon index"),
            };
            for corner in mesh.polygon(poly).expect("a usable polygon") {
                if corner.z.abs() <= Number::ONE {
                    far = Some(far.map_or(corner.x, |f| f.max(corner.x)));
                }
            }
        }
    }
    far
}

/// Whether the mesh holds a case as the design names it, apart from the mover.
pub fn judge(case: &Case, mesh: &NavMesh) -> bool {
    let cs = mesh.agent().cell_size();
    let radius = mesh.agent().radius;
    match case.expect {
        Expect::Open => mesh.reachable(case.start, case.goal),
        Expect::Closed => {
            let closed = !mesh.reachable(case.start, case.goal);
            // The feature's own ground is not walkable.
            let ground = case.feature.is_none_or(|x| {
                let probe = v(x, case.goal.y, Number::ZERO);
                mesh.nearest_point(probe)
                    .is_none_or(|point| (point.at.x - x).abs() >= radius - cs - cs)
            });
            closed && ground
        }
        Expect::Ledge => mesh_reach_x(mesh).is_some_and(|x| {
            let gap = case.feature.unwrap_or(Number::ZERO) - x;
            gap >= radius - cs && gap <= radius + cs
        }),
    }
}

/// The trek: hills of terrain 32 units square, a turned boulder, a step up
/// onto a terrace and a wall to go round. Nine or more tiles for each agent.
///
/// # Panics
/// Panics if a fixture piece or move is refused, which a valid fixture never is.
pub fn trek() -> FixedLevel {
    let mut b = PieceBuilder::default();
    let side = 33;
    let heights = (0..side * side)
        .map(|i| {
            let (x, z) = (i % side, i / side);
            let hill = |cx: i32, cz: i32, top: i32| {
                let d = (x - cx) * (x - cx) + (z - cz) * (z - cz);
                (n(top) - n(d) / n(120)).max(Number::ZERO)
            };
            hill(10, 22, 2).max(hill(24, 9, 1))
        })
        .collect();
    let terrain = b
        .heightfield(
            0,
            thrum_sim3d::Heightfield::new(side, side, Number::ONE, Vector3::ZERO, heights)
                .expect("a valid grid"),
        )
        .expect("a valid layer");
    let boulder = b
        .solid_box(
            0,
            v(n(17), Number::ONE, n(17)),
            [
                v(ratio(6, 5), Number::ZERO, ratio(8, 5)),
                v(Number::ZERO, n(2), Number::ZERO),
                v(ratio(-8, 5), Number::ZERO, ratio(6, 5)),
            ],
        )
        .expect("a valid box");
    let terrace = solid(&mut b, v(n(26), n(-1), n(24)), v(n(31), ratio(1, 5), n(31)));
    let wall = solid(&mut b, v(n(6), n(-1), n(12)), v(ratio(13, 2), n(3), n(28)));
    FixedLevel::assemble(&[terrain, boulder, terrace, wall])
}

/// The query level: open ground, a wall with one doorway, a boulder, a
/// closed room, and a chasm with a ledge on its far side.
///
/// # Panics
/// Panics if a fixture piece or move is refused, which a valid fixture never is.
pub fn query_ground() -> FixedLevel {
    let mut b = PieceBuilder::default();
    let top = Number::ZERO;
    let ground = solid(&mut b, v(n(0), n(-1), n(0)), v(n(34), top, n(24)));
    let ledge = solid(&mut b, v(n(38), n(-1), n(0)), v(n(42), top, n(24)));
    let height = [n(-1), n(3)];
    let wall = |b: &mut PieceBuilder, x: [Number; 2], z: [Number; 2]| {
        solid(b, v(x[0], height[0], z[0]), v(x[1], height[1], z[1]))
    };
    let x = [n(12), ratio(25, 2)];
    let pieces = vec![
        ground,
        ledge,
        // The wall across the ground with a doorway from z 10 to 12.
        wall(&mut b, x, [n(0), n(10)]),
        wall(&mut b, x, [n(12), n(24)]),
        // The boulder.
        b.solid_box(
            0,
            v(n(20), Number::ONE, n(6)),
            [
                v(ratio(9, 5), Number::ZERO, ratio(12, 5)),
                v(Number::ZERO, n(2), Number::ZERO),
                v(ratio(-12, 5), Number::ZERO, ratio(9, 5)),
            ],
        )
        .expect("a valid box"),
        // The closed room, 6 by 6 inside.
        wall(&mut b, [n(24), ratio(49, 2)], [n(14), n(21)]),
        wall(&mut b, [ratio(61, 2), n(31)], [n(14), n(21)]),
        wall(&mut b, [n(24), n(31)], [n(14), ratio(29, 2)]),
        wall(&mut b, [n(24), n(31)], [ratio(41, 2), n(21)]),
    ];
    FixedLevel::assemble(&pieces)
}

/// Fixed points asked of the query level.
pub fn query_points() -> Vec<(&'static str, Vector3)> {
    vec![
        ("west", vi(3, 0, 3)),
        ("west-far", vi(5, 0, 20)),
        ("east", vi(30, 0, 4)),
        ("behind-boulder", vi(24, 0, 9)),
        ("room", vi(27, 0, 17)),
        ("room-corner", vi(25, 0, 20)),
        ("ledge", vi(40, 0, 12)),
        ("over-chasm", vi(36, 0, 12)),
        ("high-above", v(n(8), ratio(19, 10), n(8))),
        ("low-above", v(n(8), ratio(17, 10), n(8))),
        ("beyond", vi(-3, 0, 5)),
    ]
}

/// The gate level: ground 32 by 24, a wall at x 15.5 to 15.9 from z 0 to 20
/// with a doorway from z 10 to 12 and a way round at its north end, and a
/// wall at x 11.8 to 12.2 the same way. Gates close either doorway.
pub fn gate_ground(gate_middle: bool, gate_edge: bool) -> FixedLevel {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![solid(
        &mut b,
        v(n(0), n(-1), n(0)),
        v(n(32), Number::ZERO, n(24)),
    )];
    let height = [n(-1), n(3)];
    for x in gate_walls() {
        pieces.push(solid(
            &mut b,
            v(x[0], height[0], n(0)),
            v(x[1], height[1], n(10)),
        ));
        pieces.push(solid(
            &mut b,
            v(x[0], height[0], n(12)),
            v(x[1], height[1], n(20)),
        ));
    }
    if gate_middle {
        let (min, max) = gate_box(0);
        pieces.push(solid(&mut b, min, max));
    }
    if gate_edge {
        let (min, max) = gate_box(1);
        pieces.push(solid(&mut b, min, max));
    }
    FixedLevel::assemble(&pieces)
}

/// The x extents of the two walls: one in the middle of the walker's tile
/// from 8 to 16, and one whose face is a fifth of the radius inside 16.
pub fn gate_walls() -> [[Number; 2]; 2] {
    [
        [ratio(59, 5), ratio(61, 5)],
        [ratio(155, 10), ratio(159, 10)],
    ]
}

/// A gate's bounds, filling its wall's doorway.
pub fn gate_box(which: usize) -> (Vector3, Vector3) {
    let x = gate_walls()[which];
    (v(x[0], n(-1), n(10)), v(x[1], n(3), n(12)))
}

/// A strip of country 80 by 24 units, ten tiles by three for the walker: a
/// heightfield of low hills, a mesh ramp up onto a terrace, a stand of boxes
/// and a wall with a gap, for tiles on demand round a moving point of interest.
///
/// # Panics
/// Never: the pieces are valid.
pub fn strip() -> FixedLevel {
    let mut b = PieceBuilder::default();
    let (width, depth) = (81, 25);
    let heights = (0..width * depth)
        .map(|i| {
            let (x, z) = (i % width, i / width);
            let hill = |cx: i32, cz: i32, top: i32, spread: i32| {
                let d = (x - cx) * (x - cx) + (z - cz) * (z - cz);
                (n(top) - n(d) / n(spread)).max(Number::ZERO)
            };
            hill(14, 6, 2, 60).max(hill(58, 18, 1, 40))
        })
        .collect();
    let mut pieces = vec![
        b.heightfield(
            0,
            thrum_sim3d::Heightfield::new(width, depth, Number::ONE, Vector3::ZERO, heights)
                .expect("a valid grid"),
        )
        .expect("a valid layer"),
    ];
    // A mesh ramp up to a terrace.
    pieces.push(quad(
        &mut b,
        [
            v(n(30), ratio(1, 50), n(3)),
            v(n(30), ratio(1, 50), n(7)),
            v(n(38), ratio(6, 5), n(7)),
            v(n(38), ratio(6, 5), n(3)),
        ],
    ));
    pieces.push(solid(
        &mut b,
        v(n(38), n(-1), n(2)),
        v(n(44), ratio(6, 5), n(8)),
    ));
    // A stand of posts.
    for (x, z) in [(20, 14), (23, 17), (21, 20), (26, 13), (25, 21), (28, 16)] {
        pieces.push(solid(
            &mut b,
            v(n(x) - ratio(1, 4), n(-1), n(z) - ratio(1, 4)),
            v(n(x) + ratio(1, 4), n(3), n(z) + ratio(1, 4)),
        ));
    }
    // A wall across the strip with a gap from z 10 to 13.
    pieces.push(solid(
        &mut b,
        v(n(50), n(-1), n(0)),
        v(ratio(101, 2), n(3), n(10)),
    ));
    pieces.push(solid(
        &mut b,
        v(n(50), n(-1), n(13)),
        v(ratio(101, 2), n(3), n(24)),
    ));
    FixedLevel::assemble(&pieces)
}

/// Where the strip's gate stands, closing the wall's gap.
pub fn strip_gate() -> (Vector3, Vector3) {
    (v(n(50), n(-1), n(10)), v(ratio(101, 2), n(3), n(13)))
}

/// The strip with its gate closed.
///
/// # Panics
/// Never: the pieces are valid.
pub fn strip_closed() -> FixedLevel {
    let open = strip();
    let mut b = PieceBuilder::default();
    let (min, max) = strip_gate();
    let mut pieces: Vec<Piece> = open.pieces().to_vec();
    pieces.push(solid(&mut b, min, max));
    FixedLevel::assemble(&pieces)
}

/// Ground 96 by 48 scattered with posts, with a lake from x 16 to 80 and z 6
/// to 42 that only navigation sees, between a start at x 8 and a goal at x 88.
///
/// # Panics
/// Never: the pieces are valid.
pub fn lake() -> (FixedLevel, Vec<NavBox>) {
    lake_with_gate(None)
}

/// The lake with an optional solid gate piece on its shore.
pub fn lake_with_gate(gate: Option<(Vector3, Vector3)>) -> (FixedLevel, Vec<NavBox>) {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![solid(
        &mut b,
        v(n(0), n(-1), n(0)),
        v(n(96), Number::ZERO, n(48)),
    )];
    let water = NavBox {
        min: v(n(16), n(-2), n(6)),
        max: v(n(80), n(1), n(42)),
    };
    // Posts on a staggered three-unit lattice break the land into many polygons.
    for row in 0..16 {
        for column in 0..32 {
            let x = n(column * 3) + ratio(3 * (row % 2), 2) + ratio(3, 4);
            let z = n(row * 3) + ratio(3, 4);
            let inside = x > n(15) && x < n(81) && z > n(5) && z < n(43);
            if !inside && x < n(95) {
                let half = ratio(1, 5);
                pieces.push(solid(
                    &mut b,
                    v(x - half, n(-1), z - half),
                    v(x + half, n(2), z + half),
                ));
            }
        }
    }
    if let Some((min, max)) = gate {
        pieces.push(solid(&mut b, min, max));
    }
    (FixedLevel::assemble(&pieces), vec![water])
}

/// Plain ground 96 by 24.
///
/// # Panics
/// Never: the pieces are valid.
pub fn plain() -> FixedLevel {
    let mut b = PieceBuilder::default();
    FixedLevel::assemble(&[solid(
        &mut b,
        v(n(0), n(-1), n(0)),
        v(n(96), Number::ZERO, n(24)),
    )])
}
