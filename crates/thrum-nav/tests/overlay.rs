//! WP2.9: the overlay geometry, read with no GPU, lists the mesh once and
//! changes nothing.

use std::collections::BTreeSet;

use thrum_core::profile::Number;
use thrum_nav::{NavLevel, NavMesh, OverlayTileState, PolyRef, TileBuilder, level_tiles};
use thrum_nav_fixtures::levels::{n, query_ground, query_points, v, walker};

fn key(a: thrum_sim3d::Vector3, b: thrum_sim3d::Vector3) -> [u32; 6] {
    let (a, b) = if (a.x.to_bits(), a.z.to_bits()) <= (b.x.to_bits(), b.z.to_bits()) {
        (a, b)
    } else {
        (b, a)
    };
    [a.x, a.y, a.z, b.x, b.y, b.z].map(Number::to_bits)
}

#[test]
fn the_overlay_lists_every_polygon_portal_and_tile_once_and_the_path() {
    let fixed = query_ground();
    let level = NavLevel::new(&fixed);
    let agent = walker();
    let mut mesh = NavMesh::build_whole(level, agent, &mut TileBuilder::default());
    let tiles = level_tiles(level, &agent);
    let low = tiles
        .iter()
        .fold([i32::MAX; 2], |m, c| [m[0].min(c[0]), m[1].min(c[1])]);
    let high = tiles
        .iter()
        .fold([i32::MIN; 2], |m, c| [m[0].max(c[0]), m[1].max(c[1])]);
    // One changed tile waits in the queue, and the range reaches one tile
    // beyond the level, which is absent.
    let changed = mesh.level_changed(v(n(20), n(0), n(6)), v(n(20), n(1), n(6)));
    assert_ne!(changed.len(), 0);
    let (west, east) = (query_points()[0].1, query_points()[2].1);
    let path = mesh.path(west, east, 100_000);
    let state = mesh.state().clone();
    let digests: Vec<u64> = mesh.tiles().map(thrum_nav::NavTile::digest).collect();
    let range_high = [high[0] + 1, high[1]];
    let geometry = mesh.overlay(low, range_high, path.as_ref());
    assert_eq!(
        mesh.state(),
        &state,
        "reading the overlay changes no nav state"
    );
    assert_eq!(
        mesh.tiles()
            .map(thrum_nav::NavTile::digest)
            .collect::<Vec<_>>(),
        digests
    );

    // Every polygon of every usable tile, once.
    let mut expected = BTreeSet::new();
    for tile in mesh.tiles() {
        for index in 0..tile.polygons.len() {
            expected.insert(PolyRef {
                tile: tile.coord,
                poly: u16::try_from(index).expect("small"),
            });
        }
    }
    let listed: Vec<PolyRef> = geometry.polygons.iter().map(|p| p.poly).collect();
    let unique: BTreeSet<PolyRef> = listed.iter().copied().collect();
    assert_eq!(listed.len(), unique.len(), "no polygon twice");
    assert_eq!(unique, expected);
    for polygon in &geometry.polygons {
        assert_eq!(Some(polygon.corners.clone()), mesh.polygon(polygon.poly));
    }

    // Every portal once: each joined pair of polygons gives its shared
    // segments once, whichever side they are read from.
    let mut seen = BTreeSet::new();
    for portal in &geometry.portals {
        assert!(
            seen.insert(key(portal[0], portal[1])),
            "portal listed twice"
        );
    }
    let mut both_ways = BTreeSet::new();
    for poly in &expected {
        for other in mesh.joined(*poly) {
            both_ways.insert(if *poly < other {
                (*poly, other)
            } else {
                (other, *poly)
            });
        }
    }
    assert!(geometry.portals.len() >= both_ways.len());
    assert_ne!(geometry.portals.len(), 0);

    // Every tile of the range with its state.
    let count = usize::try_from((range_high[0] - low[0] + 1) * (range_high[1] - low[1] + 1))
        .expect("small");
    assert_eq!(geometry.tiles.len(), count);
    for tile in &geometry.tiles {
        let want = if changed.contains(&tile.coord) {
            OverlayTileState::Queued
        } else if tiles.contains(&tile.coord) {
            OverlayTileState::Usable
        } else {
            OverlayTileState::Absent
        };
        assert_eq!(tile.state, want, "{:?}", tile.coord);
        assert_eq!(tile.max[0] - tile.min[0], agent.tile_size());
    }
    assert!(
        geometry
            .tiles
            .iter()
            .any(|t| t.state == OverlayTileState::Absent)
    );

    // The corners of the path asked for.
    let path = path.expect("a path");
    assert_eq!(geometry.path, path.corners);
    assert_eq!(mesh.overlay(low, high, None).path.len(), 0);
    mesh.build_pending(level, &mut TileBuilder::default());
}
