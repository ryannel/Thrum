//! The levels of WP7's tests: routes, nav areas and the query filter, and
//! nav gates. Every box edge that matters lies on a binary fraction, so the
//! numbers the tests compare are exact, and away from the padded bounds of
//! tiles it should not reach.

use thrum_core::profile::Number;
use thrum_nav::{AreaBox, NavAgent, NavBox, NavGate};
use thrum_sim3d::{FixedLevel, Piece, PieceBuilder, Vector3};

use crate::levels::{n, ratio, solid, v, walker};

/// A floor slab with its top at y 0.
fn floor(b: &mut PieceBuilder, x: [Number; 2], z: [Number; 2]) -> Piece {
    solid(b, v(x[0], n(-1), z[0]), v(x[1], Number::ZERO, z[1]))
}

/// A wall three units tall.
fn wall(b: &mut PieceBuilder, x: [Number; 2], z: [Number; 2]) -> Piece {
    solid(b, v(x[0], n(-1), z[0]), v(x[1], n(3), z[1]))
}

fn w(b: &mut PieceBuilder, x0: i32, z0: i32, x1: i32, z1: i32) -> Piece {
    wall(b, [n(x0), n(x1)], [n(z0), n(z1)])
}

// ---------------------------------------------------------------------------
// WP7.1: routes.

/// Open ground 48 by 32 with a boulder, a wall at x 24 with one doorway from
/// z 14 to 17, and a closed room from x 36 to 44 and z 22 to 30.
///
/// # Panics
/// Never: the pieces are valid.
pub fn route_ground() -> FixedLevel {
    FixedLevel::assemble(&route_pieces(false))
}

/// The route ground with the block standing.
pub fn route_ground_blocked() -> FixedLevel {
    FixedLevel::assemble(&route_pieces(true))
}

fn route_pieces(blocked: bool) -> Vec<Piece> {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![
        floor(&mut b, [n(0), n(48)], [n(0), n(32)]),
        solid(&mut b, v(n(10), n(-1), n(5)), v(n(13), n(2), n(8))),
        w(&mut b, 24, 0, 25, 14),
        w(&mut b, 24, 17, 25, 32),
        wall(&mut b, [n(36), n(44)], [n(22), ratio(45, 2)]),
        wall(&mut b, [n(36), n(44)], [ratio(59, 2), n(30)]),
        wall(&mut b, [n(36), ratio(73, 2)], [n(22), n(30)]),
        wall(&mut b, [ratio(87, 2), n(44)], [n(22), n(30)]),
    ];
    if blocked {
        let (min, max) = route_block();
        pieces.push(solid(&mut b, min, max));
    }
    pieces
}

/// The block that a rule puts on the way east of the doorway: it closes over
/// the tiles from x 32 to 40.
pub fn route_block() -> (Vector3, Vector3) {
    (v(n(34), n(-1), n(8)), v(n(35), n(3), n(14)))
}

/// Where the route ground's walker starts.
pub fn route_start() -> Vector3 {
    v(n(4), Number::ZERO, n(6))
}

/// The goal past the doorway.
pub fn route_goal() -> Vector3 {
    v(n(40), Number::ZERO, n(8))
}

/// A goal inside the closed room.
pub fn room_goal() -> Vector3 {
    v(n(40), Number::ZERO, n(26))
}

// ---------------------------------------------------------------------------
// WP7.3: nav areas.

/// The nav area of the strip the area box marks.
pub const STRIP_AREA: u8 = 5;
/// The collision layer of the road.
pub const ROAD_LAYER: u8 = 2;
/// The nav area the area agent maps the road's layer to.
pub const ROAD_AREA: u8 = 3;

/// The walker, walking on layers 0 and 2, with the road's layer mapped to
/// the road's area.
///
/// # Panics
/// Never: the numbers are valid.
pub fn area_agent() -> NavAgent {
    NavAgent {
        layers: 1 | (1 << ROAD_LAYER),
        ..walker()
    }
    .with_layer_area(ROAD_LAYER, ROAD_AREA)
    .expect("a valid layer area")
}

/// The strip's area box: from x 18.25 to 29.75 and z 4.25 to 19.75, which
/// reaches the squares of every tile whose padded bounds it reaches.
pub fn strip_box() -> AreaBox {
    AreaBox {
        min: v(ratio(73, 4), n(-1), ratio(17, 4)),
        max: v(ratio(119, 4), n(1), ratio(79, 4)),
        area: STRIP_AREA,
    }
}

/// Plain ground 48 by 24 and a road along z 21 to 22.5 on the road's layer.
/// With `walled`, walls across x 23 to 24 shut the ways round the strip, on
/// either side of it from the level's edges to the strip's.
///
/// # Panics
/// Never: the pieces are valid.
pub fn area_ground(walled: bool) -> FixedLevel {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![
        floor(&mut b, [n(0), n(48)], [n(0), n(24)]),
        b.solid_box(
            ROAD_LAYER,
            v(n(24), ratio(-9, 40), ratio(87, 4)),
            [
                v(n(24), Number::ZERO, Number::ZERO),
                v(Number::ZERO, ratio(11, 40), Number::ZERO),
                v(Number::ZERO, Number::ZERO, ratio(3, 4)),
            ],
        )
        .expect("a valid road"),
    ];
    if walled {
        pieces.push(wall(&mut b, [n(23), n(24)], [n(0), ratio(9, 2)]));
        pieces.push(wall(&mut b, [n(23), n(24)], [ratio(39, 2), n(24)]));
    }
    FixedLevel::assemble(&pieces)
}

/// Where the area ground's walks start and end, either side of the strip.
pub fn area_ends() -> (Vector3, Vector3) {
    (v(n(4), Number::ZERO, n(12)), v(n(44), Number::ZERO, n(12)))
}

/// Points over plain ground, the strip and the road, and one off the level.
pub fn area_points() -> [(&'static str, Vector3); 4] {
    [
        ("plain", v(n(8), Number::ZERO, n(2))),
        ("strip", v(n(24), Number::ZERO, n(12))),
        ("road", v(n(10), ratio(1, 20), ratio(87, 4))),
        ("none", v(n(60), Number::ZERO, n(60))),
    ]
}

// ---------------------------------------------------------------------------
// WP7.4: the filtered long search and the random reachable point.

/// The nav area of the far side the third filter refuses.
pub const FAR_AREA: u8 = 7;

/// Ground 96 by 48 with a lake from x 16 to 80 and z 10 to 38 that only
/// navigation sees, a road along z 3 to 5 south of it on the road's layer,
/// posts on a lattice over the land beside the road, and plain ground to
/// the north, whose stretch from x 24 to 72 is the far side's area box.
///
/// # Panics
/// Never: the pieces are valid.
pub fn filter_lake() -> (FixedLevel, Vec<NavBox>, AreaBox) {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![
        floor(&mut b, [n(0), n(96)], [n(0), n(48)]),
        b.solid_box(
            ROAD_LAYER,
            v(n(48), ratio(-9, 40), n(4)),
            [
                v(n(44), Number::ZERO, Number::ZERO),
                v(Number::ZERO, ratio(11, 40), Number::ZERO),
                v(Number::ZERO, Number::ZERO, Number::ONE),
            ],
        )
        .expect("a valid road"),
    ];
    let water = NavBox {
        min: v(n(16), n(-2), n(10)),
        max: v(n(80), n(1), n(38)),
    };
    for row in 0..16 {
        for column in 0..32 {
            let x = n(column * 3) + ratio(3 * (row % 2), 2) + ratio(3, 4);
            let z = n(row * 3) + ratio(3, 4);
            let lake = x > n(15) && x < n(81) && z > n(9) && z < n(39);
            let road = z > n(2) && z < n(6);
            if !lake && !road && x < n(95) {
                let half = ratio(1, 5);
                pieces.push(solid(
                    &mut b,
                    v(x - half, n(-1), z - half),
                    v(x + half, n(2), z + half),
                ));
            }
        }
    }
    let far = AreaBox {
        min: v(n(24), n(-1), n(38)),
        max: v(n(72), n(1), n(48)),
        area: FAR_AREA,
    };
    (FixedLevel::assemble(&pieces), vec![water], far)
}

/// Where the lake's searches start and end.
pub fn lake_ends() -> (Vector3, Vector3) {
    (v(n(8), Number::ZERO, n(24)), v(n(88), Number::ZERO, n(24)))
}

/// The nav area of the refused square beside the closed room.
pub const REFUSED_AREA: u8 = 9;

/// Ground 24 by 24 with a closed room from x 2 to 8 and z 2 to 8, and an area
/// box from x 14 to 20 and z 14 to 20.
///
/// # Panics
/// Never: the pieces are valid.
pub fn room_and_square() -> (FixedLevel, AreaBox) {
    let mut b = PieceBuilder::default();
    let pieces = vec![
        floor(&mut b, [n(0), n(24)], [n(0), n(24)]),
        wall(&mut b, [n(2), n(8)], [n(2), ratio(5, 2)]),
        wall(&mut b, [n(2), n(8)], [ratio(15, 2), n(8)]),
        wall(&mut b, [n(2), ratio(5, 2)], [n(2), n(8)]),
        wall(&mut b, [ratio(15, 2), n(8)], [n(2), n(8)]),
    ];
    let square = AreaBox {
        min: v(n(14), n(-1), n(14)),
        max: v(n(20), n(1), n(20)),
        area: REFUSED_AREA,
    };
    (FixedLevel::assemble(&pieces), square)
}

// ---------------------------------------------------------------------------
// WP7.5 and WP7.13: nav gates.

/// The open gate's identity.
pub const DOOR: u16 = 1;
/// The locked gate's identity.
pub const LOCKED: u16 = 2;
/// The thin gate's identity.
pub const THIN: u16 = 3;
/// The locked gate's lock number.
pub const LOCK: u32 = 42;

/// Two rooms 48 by 40 split by a wall at x 20 to 21 from z 0 to 32, with a
/// doorway from z 5 to 7, another from z 17 to 19, and with `third` a third
/// from z 26 to 28. The way round is the corridor north of z 32, which
/// `walled` shuts.
///
/// # Panics
/// Never: the pieces are valid.
pub fn gate_rooms(walled: bool, third: bool) -> FixedLevel {
    FixedLevel::assemble(&gate_room_pieces(walled, third))
}

/// The pieces of [`gate_rooms`], for tests that add a leaf.
pub fn gate_room_pieces(walled: bool, third: bool) -> Vec<Piece> {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![
        floor(&mut b, [n(0), n(48)], [n(0), n(40)]),
        w(&mut b, 20, 0, 21, 5),
        w(&mut b, 20, 7, 21, 17),
    ];
    if third {
        pieces.push(w(&mut b, 20, 19, 21, 26));
        pieces.push(w(&mut b, 20, 28, 21, 32));
    } else {
        pieces.push(w(&mut b, 20, 19, 21, 32));
    }
    if walled {
        pieces.push(w(&mut b, 20, 32, 21, 40));
    }
    pieces
}

/// The open gate across the first doorway, shut when declared, and the gate
/// locked with [`LOCK`] across the second.
pub fn room_gates() -> Vec<NavGate> {
    let half = ratio(5, 4);
    vec![
        NavGate {
            id: DOOR,
            center: v(ratio(41, 2), half, n(6)),
            size: v(n(1), ratio(5, 2), n(2)),
            kind: 10,
            lock: 0,
            open: true,
        },
        NavGate {
            id: LOCKED,
            center: v(ratio(41, 2), half, n(18)),
            size: v(n(1), ratio(5, 2), n(2)),
            kind: 20,
            lock: LOCK,
            open: false,
        },
    ]
}

/// The thin gate across the third doorway: a sixteenth of a unit along the
/// passage, half a cell, as wide and tall as the doorway, its lower face on
/// the floor.
pub fn thin_gate() -> NavGate {
    NavGate {
        id: THIN,
        center: v(ratio(41, 2), ratio(5, 4), n(27)),
        size: v(ratio(1, 16), ratio(5, 2), n(2)),
        kind: 30,
        lock: 0,
        open: false,
    }
}

/// A solid box whose bounds are a gate's box, face for face.
///
/// # Panics
/// Never: the box is valid.
pub fn leaf_of(gate: &NavGate, offset: Vector3) -> Piece {
    let half = gate.size * ratio(1, 2);
    PieceBuilder::default()
        .solid_box(
            0,
            gate.center + offset,
            [
                v(half.x, Number::ZERO, Number::ZERO),
                v(Number::ZERO, half.y, Number::ZERO),
                v(Number::ZERO, Number::ZERO, half.z),
            ],
        )
        .expect("a valid leaf")
}

/// A smaller solid box wholly inside the open gate's box, moved by `dz`
/// along the doorway.
pub fn small_leaf(dz: Number) -> Piece {
    let mut b = PieceBuilder::default();
    solid(
        &mut b,
        v(
            ratio(41, 2) - ratio(1, 4),
            Number::ZERO,
            n(5) + ratio(1, 4) + dz,
        ),
        v(ratio(41, 2) + ratio(1, 4), n(2), n(6) + dz),
    )
}

/// West and east of the rooms, level with a doorway's middle.
pub fn across(z: Number) -> (Vector3, Vector3) {
    (v(n(8), Number::ZERO, z), v(n(34), Number::ZERO, z))
}

// ---------------------------------------------------------------------------
// WP8.1: routes at rest.

/// Open ground 40 by 32, a wall at x 24 with one doorway from z 14 to 17, a
/// closed room from x 30 to 38 and z 22 to 30, a crate three quarters of a
/// unit square and two and a half tall, too narrow to stand on and too high
/// to step onto, and a post at x 48 whose tiles reach past the ground's
/// eastern edge, so a goal beyond that edge lies inside the built tiles.
///
/// # Panics
/// Never: the pieces are valid.
pub fn rest_ground() -> FixedLevel {
    FixedLevel::assemble(&rest_pieces(None))
}

/// The rest ground with a pebble a rule puts down at a place: a piece that
/// closes over the tile it lies in.
pub fn rest_ground_with_pebble(at: Vector3) -> FixedLevel {
    FixedLevel::assemble(&rest_pieces(Some(at)))
}

/// The bounds of the pebble put down at a place.
pub fn pebble(at: Vector3) -> (Vector3, Vector3) {
    let half = ratio(1, 8);
    (
        v(at.x - half, n(-1), at.z - half),
        v(at.x + half, ratio(1, 4), at.z + half),
    )
}

fn rest_pieces(pebble_at: Option<Vector3>) -> Vec<Piece> {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![
        floor(&mut b, [n(0), n(40)], [n(0), n(32)]),
        w(&mut b, 24, 0, 25, 14),
        w(&mut b, 24, 17, 25, 32),
        wall(&mut b, [n(30), n(38)], [n(22), ratio(45, 2)]),
        wall(&mut b, [n(30), n(38)], [ratio(59, 2), n(30)]),
        wall(&mut b, [n(30), ratio(61, 2)], [n(22), n(30)]),
        wall(&mut b, [ratio(75, 2), n(38)], [n(22), n(30)]),
        // The crate.
        solid(
            &mut b,
            v(n(8), n(-1), n(20)),
            v(ratio(35, 4), ratio(5, 2), ratio(83, 4)),
        ),
        // The post.
        solid(
            &mut b,
            v(ratio(191, 4), n(-1), n(0)),
            v(n(48), n(2), ratio(1, 4)),
        ),
    ];
    if let Some(at) = pebble_at {
        let (min, max) = pebble(at);
        pieces.push(solid(&mut b, min, max));
    }
    pieces
}

/// Where the rest ground's walker starts.
pub fn rest_start() -> Vector3 {
    v(n(4), Number::ZERO, n(6))
}

/// The goals with no nearest point, each further from the mesh than the
/// walker's height: in the air above open ground, on top of the crate, and
/// beyond the ground's eastern edge.
pub fn off_mesh_goals() -> [(&'static str, Vector3); 3] {
    [
        ("air", v(n(8), n(4), n(8))),
        ("crate", v(ratio(67, 8), ratio(5, 2), ratio(163, 8))),
        ("beyond-edge", v(n(44), Number::ZERO, n(10))),
    ]
}

/// A goal inside the rest ground's closed room.
pub fn rest_room_goal() -> Vector3 {
    v(n(34), Number::ZERO, n(26))
}
