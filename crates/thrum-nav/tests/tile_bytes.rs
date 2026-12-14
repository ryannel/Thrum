//! WP3.1: a tile's identity is worked out from the level alone, follows
//! exactly what the tile is a function of, and its stored bytes round-trip
//! and refuse every damaged form without a panic.

use thrum_core::profile::Number;
use thrum_nav::{
    BUILDER_VERSION, NavAgent, NavBox, NavLevel, NavMesh, NavTile, TileBuilder, TileError, TileId,
    TilePrice, tile_price, tile_price_for_version,
};
use thrum_nav_fixtures::levels::{
    agents, gate_ground, n, named_ground, quad, query_ground, ratio, solid, strip, strip_closed,
    trek, v, vi, walker,
};
use thrum_sim3d::{
    CONTACT_TOLERANCE_DENOMINATOR, FixedLevel, FixedPrimitive, Heightfield, Piece, PieceBuilder,
};

const TILE: [i32; 2] = [0, 0];

/// Where each piece of the test level stands. Two boxes inside the tile's
/// padded bounds differ along both ground axes, so no order by one axis
/// alone puts the tile input in order.
#[derive(Clone)]
struct Layout {
    /// A far piece's centre on the ground, well outside the padded bounds.
    far: Vec<[i32; 2]>,
    /// The z of a box whose low x face lies outside the padded bounds' high
    /// x side by less than SIM-3D's sweep tolerance.
    near_z: Option<Number>,
    /// Whether the first inner box's zero half-edge components are negative zeros.
    negative_zero: bool,
    /// Pieces in reverse recipe order.
    reversed: bool,
    /// Moves the second inner box along x by this many eighths.
    nudge: i32,
    /// The box only navigation sees, moved along x by this many eighths.
    nav_nudge: i32,
}

impl Layout {
    fn base() -> Self {
        Self {
            far: vec![[60, 4]],
            near_z: None,
            negative_zero: false,
            reversed: false,
            nudge: 0,
            nav_nudge: 0,
        }
    }
}

struct TestLevel {
    fixed: FixedLevel,
    nav_boxes: Vec<NavBox>,
}

impl TestLevel {
    fn nav(&self) -> NavLevel<'_> {
        NavLevel::new(&self.fixed).with_nav_boxes(&self.nav_boxes)
    }
}

fn zero(negative: bool) -> Number {
    if negative {
        Number::literal(-0.0)
    } else {
        Number::ZERO
    }
}

/// A heightfield under the tile, a mesh ramp, two boxes, a box only
/// navigation sees and far pieces, as the layout says. The ramp's centre
/// and the second box's share an x, so SIM-3D's index breaks their tie by
/// recipe order.
fn level(layout: &Layout) -> TestLevel {
    let mut b = PieceBuilder::default();
    let side = 10;
    let heights = (0..side * side)
        .map(|i| {
            let (x, z) = (i % side, i / side);
            ratio((x * z) % 3, 10)
        })
        .collect();
    let terrain = b
        .heightfield(
            0,
            Heightfield::new(side, side, Number::ONE, vi(-1, 0, -1), heights).expect("a grid"),
        )
        .expect("a layer");
    let ramp = quad(
        &mut b,
        [
            v(n(5), ratio(1, 2), n(5)),
            v(n(5), ratio(1, 2), n(7)),
            v(n(7), n(1), n(7)),
            v(n(7), n(1), n(5)),
        ],
    );
    let z = zero(layout.negative_zero);
    let first = b
        .solid_box(
            0,
            v(n(2), ratio(1, 4), n(6)),
            [
                v(ratio(1, 2), z, z),
                v(z, ratio(3, 4), z),
                v(z, z, ratio(1, 2)),
            ],
        )
        .expect("a box");
    let shift = ratio(layout.nudge, 8);
    let second = solid(
        &mut b,
        v(ratio(11, 2) + shift, n(-1), ratio(3, 2)),
        v(ratio(13, 2) + shift, ratio(3, 2), ratio(5, 2)),
    );
    let mut pieces: Vec<Piece> = vec![terrain, ramp, first, second];
    for [x, z] in &layout.far {
        pieces.push(solid(&mut b, vi(x - 1, -1, z - 1), vi(x + 1, 2, z + 1)));
    }
    if let Some(z) = layout.near_z {
        let (_, high) = walker().padded_bounds(TILE);
        let gap = Number::ONE / n(2 * CONTACT_TOLERANCE_DENOMINATOR);
        pieces.push(solid(
            &mut b,
            v(high[0] + gap, n(-1), z),
            v(high[0] + n(1), n(1), z + n(1)),
        ));
    }
    if layout.reversed {
        pieces.reverse();
    }
    let nav = ratio(layout.nav_nudge, 8);
    TestLevel {
        fixed: FixedLevel::assemble(&pieces),
        nav_boxes: vec![NavBox {
            min: v(n(3) + nav, n(-1), n(3)),
            max: v(n(4) + nav, n(2), n(4)),
        }],
    }
}

/// What the tile is: its identity, admitted cost and bytes.
fn tile_of(level: &TestLevel, agent: &NavAgent, coord: [i32; 2]) -> (TilePrice, Vec<u8>) {
    let price = tile_price(level.nav(), agent, coord);
    let bytes = TileBuilder::default()
        .build(level.nav(), agent, coord)
        .to_bytes();
    (price, bytes)
}

/// The primitives SIM-3D's visitor gives for the tile's padded bounds, in its order.
fn visited(level: &TestLevel, agent: &NavAgent) -> Vec<FixedPrimitive> {
    let (low, high) = agent.padded_bounds(TILE);
    let bound = n(thrum_sim3d::DOMAIN_BOUND);
    let mut out = Vec::new();
    level.fixed.visit_primitives(
        v(low[0], -bound, low[1]),
        v(high[0], bound, high[1]),
        agent.layers,
        |_, primitive| out.push(primitive),
    );
    out
}

#[test]
fn a_tile_identity_is_the_same_on_every_run_and_worked_out_without_a_build() {
    let agent = walker();
    let first = tile_of(&level(&Layout::base()), &agent, TILE);
    let second = tile_of(&level(&Layout::base()), &agent, TILE);
    assert_eq!(first, second);
    assert!(first.0.primitives >= 5, "{} primitives", first.0.primitives);
    let decoded = NavTile::from_bytes(TILE, &first.1).expect("the bytes decode");
    assert!(!decoded.polygons.is_empty(), "the tile has ground");
}

#[test]
fn a_tile_identity_changes_with_each_thing_the_tile_is_a_function_of() {
    let base_level = level(&Layout::base());
    let agent = walker();
    let base = tile_price(base_level.nav(), &agent, TILE).identity;
    let mut seen: Vec<(&str, TileId)> = vec![("base", base)];
    let mut differs = |name: &'static str, identity: TileId| {
        for (other, known) in &seen {
            assert_ne!(identity, *known, "{name} has the identity of {other}");
        }
        seen.push((name, identity));
    };
    differs(
        "place on the grid",
        tile_price(base_level.nav(), &agent, [1, 0]).identity,
    );
    let changed_agents: [(&str, NavAgent); 7] = [
        (
            "radius",
            NavAgent {
                radius: ratio(9, 20),
                ..agent
            },
        ),
        (
            "height",
            NavAgent {
                height: n(2),
                ..agent
            },
        ),
        (
            "step height",
            NavAgent {
                step_height: ratio(2, 5),
                ..agent
            },
        ),
        (
            "steepest slope",
            NavAgent {
                slope_limit: ratio(4, 5),
                ..agent
            },
        ),
        (
            "layers",
            NavAgent {
                layers: 0b11,
                ..agent
            },
        ),
        (
            "cell size",
            NavAgent {
                cell_divisions: 3,
                ..agent
            },
        ),
        (
            "radius and cell size together",
            NavAgent {
                radius: ratio(9, 20),
                cell_divisions: 3,
                ..agent
            },
        ),
    ];
    for (name, changed) in changed_agents {
        differs(name, tile_price(base_level.nav(), &changed, TILE).identity);
    }
    let moved = level(&Layout {
        nudge: 1,
        ..Layout::base()
    });
    differs(
        "a primitive reaching the padded bounds",
        tile_price(moved.nav(), &agent, TILE).identity,
    );
    let nav_moved = level(&Layout {
        nav_nudge: 1,
        ..Layout::base()
    });
    differs(
        "the piece only navigation sees",
        tile_price(nav_moved.nav(), &agent, TILE).identity,
    );
    differs(
        "the builder's version",
        tile_price_for_version(base_level.nav(), &agent, TILE, BUILDER_VERSION + 1).identity,
    );
    assert_eq!(
        tile_price_for_version(base_level.nav(), &agent, TILE, BUILDER_VERSION).identity,
        base,
        "the version given is the builder's own"
    );
}

/// The two levels give the tile the same identity, cost and bytes, though
/// SIM-3D's visitor gives its primitives in another order.
fn unchanged(name: &str, before: &Layout, after: &Layout, reorders: bool) {
    let agent = walker();
    let (a, b) = (level(before), level(after));
    let (first, second) = (visited(&a, &agent), visited(&b, &agent));
    assert_eq!(first.len(), second.len(), "{name}: the same primitives");
    for primitive in &first {
        assert!(second.contains(primitive), "{name}: {primitive:?} is kept");
    }
    if reorders {
        assert_ne!(
            first, second,
            "{name}: the visitor must give the primitives in another order"
        );
    }
    assert_eq!(
        tile_of(&a, &agent, TILE),
        tile_of(&b, &agent, TILE),
        "{name}"
    );
}

#[test]
fn a_far_piece_moved_so_the_longest_ground_axis_turns_changes_no_tile() {
    unchanged(
        "far piece moved",
        &Layout::base(),
        &Layout {
            far: vec![[4, 60]],
            ..Layout::base()
        },
        true,
    );
}

#[test]
fn a_far_piece_added_changes_no_tile() {
    let base = Layout {
        far: vec![[4, 60]],
        ..Layout::base()
    };
    unchanged(
        "far piece added",
        &base,
        &Layout {
            far: vec![[4, 60], [200, 4]],
            ..base.clone()
        },
        true,
    );
}

#[test]
fn the_pieces_in_another_order_change_no_tile() {
    unchanged(
        "pieces reversed",
        &Layout::base(),
        &Layout {
            reversed: true,
            ..Layout::base()
        },
        true,
    );
}

#[test]
fn a_piece_outside_by_less_than_the_sweep_tolerance_moved_changes_no_tile() {
    let base = Layout {
        near_z: Some(n(4)),
        ..Layout::base()
    };
    let agent = walker();
    let (_, high) = agent.padded_bounds(TILE);
    let fixed = level(&base).fixed;
    let near = fixed
        .pieces()
        .last()
        .expect("the near piece")
        .world_bounds();
    let gap = near.0.x - high[0];
    assert!(
        gap > Number::ZERO && gap < Number::ONE / n(CONTACT_TOLERANCE_DENOMINATOR),
        "the near piece lies outside by {gap:?}"
    );
    unchanged(
        "near piece moved",
        &base,
        &Layout {
            near_z: Some(n(90)),
            ..base.clone()
        },
        true,
    );
}

#[test]
fn a_zero_of_either_sign_changes_no_tile() {
    let after = Layout {
        negative_zero: true,
        ..Layout::base()
    };
    let agent = walker();
    let has_negative_zero = visited(&level(&after), &agent).iter().any(|p| match p {
        FixedPrimitive::Box { half_edges, .. } => half_edges
            .iter()
            .any(|e| [e.x, e.y, e.z].iter().any(|c| c.to_bits() == 0x8000_0000)),
        _ => false,
    });
    assert!(has_negative_zero, "the visitor gives a negative zero");
    unchanged("zero sign", &Layout::base(), &after, false);
}

/// Every tile of the levels of `thrum-nav`'s own tests, for both nav agents.
fn every_tile() -> Vec<(NavAgent, TilePrice, NavTile)> {
    let mut levels: Vec<FixedLevel> = vec![
        trek(),
        query_ground(),
        strip(),
        strip_closed(),
        gate_ground(true, false),
    ];
    for case in named_ground(&walker()) {
        levels.push(case.level());
    }
    let mut out = Vec::new();
    for (_, agent) in agents() {
        for fixed in &levels {
            let nav = NavLevel::new(fixed);
            let mesh = NavMesh::build_whole(nav, agent, &mut TileBuilder::default());
            for tile in mesh.tiles() {
                out.push((agent, tile_price(nav, &agent, tile.coord), tile.clone()));
            }
        }
    }
    out
}

#[test]
fn stored_bytes_decode_to_a_tile_that_encodes_to_the_same_bytes() {
    let tiles = every_tile();
    assert!(tiles.len() > 50, "{} tiles", tiles.len());
    for (agent, price, tile) in &tiles {
        let stored = tile.to_stored(price.identity);
        let decoded = NavTile::from_stored(agent, tile.coord, price.identity, &stored)
            .expect("stored bytes decode");
        assert_eq!(&decoded, tile);
        assert_eq!(decoded.to_stored(price.identity), stored);
        let plain = NavTile::from_bytes(tile.coord, &tile.to_bytes()).expect("bytes decode");
        assert_eq!(plain.to_bytes(), tile.to_bytes());
    }
}

/// A tile with polygons and portals, its identity and its stored bytes.
fn sample() -> (NavAgent, TilePrice, NavTile, Vec<u8>) {
    let (agent, price, tile) = every_tile()
        .into_iter()
        .find(|(_, _, tile)| {
            tile.polygons.len() > 2
                && tile
                    .polygons
                    .iter()
                    .any(|p| (0..usize::from(p.count)).any(|e| p.portal_side(e).is_some()))
        })
        .expect("a tile with portals");
    let stored = tile.to_stored(price.identity);
    (agent, price, tile, stored)
}

/// Byte offsets in the stored form: header of 24 bytes, then place and counts.
const PLACE: usize = 24;
const VERTICES: usize = PLACE + 16;

fn word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn decoding_refuses_bytes_cut_short_at_every_length() {
    let (agent, price, tile, stored) = sample();
    for length in 0..stored.len() {
        assert_eq!(
            NavTile::from_stored(&agent, tile.coord, price.identity, &stored[..length]),
            Err(TileError::Length),
            "cut to {length} of {} bytes",
            stored.len()
        );
    }
    let mut longer = stored.clone();
    longer.push(0);
    assert_eq!(
        NavTile::from_stored(&agent, tile.coord, price.identity, &longer),
        Err(TileError::Length)
    );
}

#[test]
fn decoding_refuses_another_version_and_another_tile() {
    let (agent, price, tile, stored) = sample();
    let mut version = stored.clone();
    word(&mut version, 4, BUILDER_VERSION + 1);
    assert_eq!(
        NavTile::from_stored(&agent, tile.coord, price.identity, &version),
        Err(TileError::Version)
    );
    let mut magic = stored.clone();
    magic[0] ^= 1;
    assert_eq!(
        NavTile::from_stored(&agent, tile.coord, price.identity, &magic),
        Err(TileError::Version)
    );
    let plain = tile.to_bytes();
    assert_eq!(
        NavTile::from_stored(&agent, tile.coord, price.identity, &plain),
        Err(TileError::Version),
        "the digest form is not the stored form"
    );
    let other = TileId([price.identity.0[0] ^ 1, price.identity.0[1]]);
    assert_eq!(
        NavTile::from_stored(&agent, tile.coord, other, &stored),
        Err(TileError::Identity)
    );
    let mut place = stored.clone();
    word(&mut place, PLACE, (tile.coord[0] + 1).cast_unsigned());
    assert_eq!(
        NavTile::from_stored(&agent, tile.coord, price.identity, &place),
        Err(TileError::Identity)
    );
    assert_eq!(
        NavTile::from_stored(
            &agent,
            [tile.coord[0], tile.coord[1] + 1],
            price.identity,
            &stored
        ),
        Err(TileError::Identity)
    );
}

#[test]
fn decoding_refuses_indices_outside_the_tile() {
    let (agent, price, tile, stored) = sample();
    let polygons = VERTICES + tile.vertices.len() * 12;
    let corners = polygons + 4;
    let neighbors = corners + 2 * thrum_nav::MAX_VERTS;
    let refuse = |at: usize, value: u16| {
        let mut bytes = stored.clone();
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
        NavTile::from_stored(&agent, tile.coord, price.identity, &bytes)
    };
    let vertex_count = u16::try_from(tile.vertices.len()).expect("few vertices");
    let polygon_count = u16::try_from(tile.polygons.len()).expect("few polygons");
    assert_eq!(refuse(corners, vertex_count), Err(TileError::Index));
    assert_eq!(refuse(corners, u16::MAX - 1), Err(TileError::Index));
    assert_eq!(refuse(neighbors, polygon_count), Err(TileError::Index));
    assert_eq!(refuse(neighbors, 0x8000 | 4), Err(TileError::Index));
    for count in [0u8, 1, 2, 7, u8::MAX] {
        let mut bytes = stored.clone();
        bytes[polygons] = count;
        assert_eq!(
            NavTile::from_stored(&agent, tile.coord, price.identity, &bytes),
            Err(TileError::Index),
            "polygon of {count} corners"
        );
    }
    // A count larger than the bytes can hold is refused before any allocation.
    for at in [PLACE + 8, PLACE + 12] {
        let mut bytes = stored.clone();
        word(&mut bytes, at, u32::MAX);
        assert_eq!(
            NavTile::from_stored(&agent, tile.coord, price.identity, &bytes),
            Err(TileError::Length)
        );
    }
}

#[test]
fn decoding_refuses_a_corner_outside_the_tile() {
    // Corners are whole cells, so the byte form cannot hold a number that is
    // not finite; the extremes of a cell word stand in for one.
    let (agent, price, tile, stored) = sample();
    for (axis, value) in [
        (0, -1),
        (0, thrum_nav::TILE_CELLS + 1),
        (2, -1),
        (2, thrum_nav::TILE_CELLS + 1),
        (0, i32::MIN),
        (2, i32::MAX),
        (1, i32::MAX),
        (1, i32::MIN),
        (
            1,
            (n(thrum_sim3d::DOMAIN_BOUND) / agent.cell_height()).to_i32() + 2,
        ),
    ] {
        let mut bytes = stored.clone();
        word(&mut bytes, VERTICES + 4 * axis, value.cast_unsigned());
        assert_eq!(
            NavTile::from_stored(&agent, tile.coord, price.identity, &bytes),
            Err(TileError::Corner),
            "axis {axis} at {value}"
        );
    }
}

#[test]
fn no_damaged_bytes_panic_or_decode_to_a_tile_out_of_range() {
    let (agent, price, tile, stored) = sample();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..20_000 {
        let mut bytes = stored.clone();
        let changes = 1 + next() % 4;
        for _ in 0..changes {
            let at = usize::try_from(next() % stored.len() as u64).expect("an offset");
            bytes[at] = u8::try_from(next() & 0xff).expect("a byte");
        }
        if let Ok(decoded) = NavTile::from_stored(&agent, tile.coord, price.identity, &bytes) {
            for polygon in &decoded.polygons {
                let count = usize::from(polygon.count);
                assert!((3..=thrum_nav::MAX_VERTS).contains(&count));
                for &corner in &polygon.vertices[..count] {
                    assert!(usize::from(corner) < decoded.vertices.len());
                }
            }
            for vertex in &decoded.vertices {
                assert!((0..=thrum_nav::TILE_CELLS).contains(&vertex[0]));
                assert!((0..=thrum_nav::TILE_CELLS).contains(&vertex[2]));
            }
        }
    }
}
