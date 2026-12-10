//! WP1.2: tiles are the same bytes in any build order and on any number of
//! workers, meet along their edges, and stand alone.

use std::collections::BTreeMap;

use thrum_nav::{NavLevel, NavMesh, NavTile, PolyRef, TILE_CELLS, TileBuilder, level_tiles};

use thrum_nav_fixtures::levels::{agents, small, trek, walker};

fn bytes_in_order(
    level: NavLevel<'_>,
    agent: &thrum_nav::NavAgent,
    order: &[[i32; 2]],
    workers: usize,
) -> BTreeMap<[i32; 2], Vec<u8>> {
    // Each worker keeps its own working memory, as on the job graph, and
    // takes every `workers`th tile of the order. Results join by tile.
    let mut builders: Vec<TileBuilder> = (0..workers).map(|_| TileBuilder::default()).collect();
    let mut out = BTreeMap::new();
    for (index, &coord) in order.iter().enumerate() {
        let tile = builders[index % workers].build(level, agent, coord);
        out.insert(coord, tile.to_bytes());
    }
    out
}

fn shuffled(tiles: &[[i32; 2]], seed: u64) -> Vec<[i32; 2]> {
    let mut order = tiles.to_vec();
    let mut state = seed;
    for i in (1..order.len()).rev() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(state >> 33).expect("a small index") % (i + 1);
        order.swap(i, j);
    }
    order
}

#[test]
fn the_same_bytes_in_any_order_and_on_any_number_of_workers() {
    let fixed = trek();
    let level = NavLevel::new(&fixed);
    for (_, agent) in agents() {
        let tiles = level_tiles(level, &agent);
        assert!(tiles.len() >= 9, "{} tiles", tiles.len());
        let reference = bytes_in_order(level, &agent, &tiles, 1);
        assert!(
            reference.values().any(|bytes| bytes.len() > 24),
            "an empty mesh"
        );
        let mut reversed = tiles.clone();
        reversed.reverse();
        for (order, workers) in [
            (reversed, 1),
            (shuffled(&tiles, 7), 2),
            (shuffled(&tiles, 11), 3),
            (shuffled(&tiles, 13), 8),
        ] {
            assert_eq!(bytes_in_order(level, &agent, &order, workers), reference);
        }
    }
}

#[test]
fn a_tile_built_alone_equals_the_tile_built_with_its_neighbours() {
    let fixed = trek();
    let level = NavLevel::new(&fixed);
    let agent = walker();
    let whole = NavMesh::build_whole(level, agent, &mut TileBuilder::default());
    for tile in whole.tiles() {
        let alone = TileBuilder::default().build(level, &agent, tile.coord);
        assert_eq!(&alone, tile);
        assert_eq!(
            NavTile::from_bytes(tile.coord, &tile.to_bytes()).as_ref(),
            Ok(tile)
        );
    }
}

/// Portal edges along one side of a tile, as global cell intervals.
fn side_intervals(tile: &NavTile, side: usize) -> Vec<[i32; 2]> {
    let axis = if side.is_multiple_of(2) { 2 } else { 0 };
    let base = tile.coord[axis / 2] * TILE_CELLS;
    let mut out = Vec::new();
    for polygon in &tile.polygons {
        let count = usize::from(polygon.count);
        for e in 0..count {
            if polygon.portal_side(e) == Some(side) {
                let a = tile.vertices[usize::from(polygon.vertices[e])][axis] + base;
                let b = tile.vertices[usize::from(polygon.vertices[(e + 1) % count])][axis] + base;
                out.push([a.min(b), a.max(b)]);
            }
        }
    }
    out.sort_unstable();
    out
}

fn union(intervals: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = Vec::new();
    for &[a, b] in intervals {
        match out.last_mut() {
            Some(last) if a <= last[1] => last[1] = last[1].max(b),
            _ => out.push([a, b]),
        }
    }
    out
}

#[test]
fn polygons_meet_along_every_shared_edge_with_no_gap_and_no_overlap() {
    let fixed = trek();
    let level = NavLevel::new(&fixed);
    for (name, agent) in agents() {
        let mesh = NavMesh::build_whole(level, agent, &mut TileBuilder::default());
        let mut shared = 0;
        for tile in mesh.tiles() {
            for (side, offset) in [(2, [1, 0]), (1, [0, 1])] {
                let Some(other) = mesh.tile([tile.coord[0] + offset[0], tile.coord[1] + offset[1]])
                else {
                    continue;
                };
                let mine = side_intervals(tile, side);
                let theirs = side_intervals(other, (side + 2) % 4);
                for list in [&mine, &theirs] {
                    for pair in list.windows(2) {
                        assert!(pair[0][1] <= pair[1][0], "{name}: overlap {pair:?}");
                    }
                }
                assert_eq!(
                    union(&mine),
                    union(&theirs),
                    "{name}: {:?} side {side}",
                    tile.coord
                );
                shared += mine.len();
            }
        }
        assert!(shared > 0, "{name}: no shared edges");
    }
}

#[test]
fn a_path_crosses_four_tiles_through_their_portals() {
    let fixed = trek();
    let level = NavLevel::new(&fixed);
    let agent = walker();
    let mesh = NavMesh::build_whole(level, agent, &mut TileBuilder::default());
    let start = thrum_nav_fixtures::levels::vi(2, 0, 2);
    let goal = thrum_nav_fixtures::levels::vi(29, 0, 29);
    let path = mesh
        .path(start, goal, 100_000)
        .expect("the start is on the mesh");
    assert!(path.is_complete(), "{path:?}");
    let mut tiles: Vec<[i32; 2]> = path.corridor.iter().map(|p| p.tile).collect();
    tiles.dedup();
    assert!(tiles.len() >= 4, "{tiles:?}");
    for pair in path.corridor.windows(2) {
        assert!(mesh.joined(pair[0]).contains(&pair[1]), "{pair:?}");
    }
    let crossings = path
        .corridor
        .windows(2)
        .filter(|pair: &&[PolyRef]| pair[0].tile != pair[1].tile)
        .count();
    assert!(crossings >= 3);
}

#[test]
fn a_second_nav_agent_gets_its_own_mesh_from_the_same_level() {
    let fixed = trek();
    let level = NavLevel::new(&fixed);
    let big = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    let little = NavMesh::build_whole(level, small(), &mut TileBuilder::default());
    assert_ne!(big.agent().cell_size(), little.agent().cell_size());
    assert!(little.tiles().count() > big.tiles().count());
    // The narrower body reaches closer to the boulder's face.
    let face = thrum_nav_fixtures::levels::v(
        thrum_nav_fixtures::levels::ratio(91, 5),
        thrum_nav_fixtures::levels::ratio(3, 2),
        thrum_nav_fixtures::levels::ratio(93, 5),
    );
    let near = |mesh: &NavMesh| {
        let point = mesh.nearest_point(face);
        point.map(|p| {
            let (dx, dz) = (p.at.x - face.x, p.at.z - face.z);
            (dx * dx + dz * dz).sqrt()
        })
    };
    let (Some(big_gap), Some(small_gap)) = (near(&big), near(&little)) else {
        panic!("both meshes reach near the boulder");
    };
    assert!(small_gap < big_gap, "{small_gap:?} {big_gap:?}");
}
