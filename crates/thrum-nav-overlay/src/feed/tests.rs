use thrum_nav::{OverlayGeometry, OverlayTileState};

use super::{MESH, OverlayFeed, PATH, SOLIDS, TILES};
use crate::batch::tests::{polygon, tile, v};
use crate::{OverlayLayers, OverlayStyle};

fn geometry() -> OverlayGeometry {
    OverlayGeometry {
        polygons: vec![polygon(
            0,
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        )],
        portals: vec![[v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)]],
        tiles: vec![tile([0, 0], 8.0, OverlayTileState::Usable)],
        path: vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 1.0)],
    }
}

#[test]
fn the_same_geometry_again_changes_nothing() {
    let feed = OverlayFeed::new(OverlayStyle::default());
    assert_eq!(feed.revisions(), [0; 4]);
    assert!(feed.set(&geometry()));
    assert_eq!(feed.revisions(), [1, 1, 1, 0]);
    let before = feed.try_snapshot().expect("uncontended").parts;
    assert!(!feed.set(&geometry()));
    assert_eq!(feed.revisions(), [1, 1, 1, 0]);
    let after = feed.try_snapshot().expect("uncontended").parts;
    for part in [MESH, TILES, PATH, SOLIDS] {
        assert!(
            std::sync::Arc::ptr_eq(&before[part].payload, &after[part].payload),
            "an unchanged part keeps its built bytes"
        );
    }
}

#[test]
fn only_the_part_that_changed_is_rebuilt() {
    let feed = OverlayFeed::new(OverlayStyle::default());
    feed.set(&geometry());
    let mut moved = geometry();
    moved.path[1] = v(2.0, 0.0, 1.0);
    assert!(feed.set(&moved));
    assert_eq!(feed.revisions(), [1, 1, 2, 0]);
    moved.tiles[0].state = OverlayTileState::Queued;
    assert!(feed.set_tiles(&moved.tiles));
    assert_eq!(feed.revisions(), [1, 2, 2, 0]);
    moved.portals.clear();
    assert!(feed.set_mesh(&moved.polygons, &moved.portals));
    assert_eq!(feed.revisions(), [2, 2, 2, 0]);
    let capsule = crate::OverlaySolid::Capsule {
        base: v(0.0, 0.0, 0.0),
        height: thrum_core::profile::Number::literal(1.8),
        radius: thrum_core::profile::Number::literal(0.4),
        colour: [1.0; 4],
    };
    assert!(feed.set_solids(&[capsule]));
    assert!(!feed.set_solids(&[capsule]));
    assert_eq!(feed.revisions(), [2, 2, 2, 1]);
    feed.clear();
    assert_eq!(feed.revisions(), [3, 3, 3, 2]);
    let parts = feed.try_snapshot().expect("uncontended").parts;
    assert_eq!(parts[MESH].payload.counts, [0; 3]);
    assert_eq!(parts[PATH].payload.counts, [0; 3]);
    assert_eq!(parts[TILES].payload.counts, [0; 3]);
    assert_eq!(parts[SOLIDS].payload.counts, [0; 3]);
}

#[test]
fn visibility_and_layers_reach_the_snapshot_without_a_rebuild() {
    let feed = OverlayFeed::new(OverlayStyle::default());
    let layers = OverlayLayers {
        portals: false,
        path: false,
        ..OverlayLayers::default()
    };
    feed.set_layers(layers);
    feed.set_visible(false);
    let snapshot = feed.try_snapshot().expect("uncontended");
    assert!(!snapshot.visible);
    assert_eq!(snapshot.layers, layers);
    assert_eq!(feed.revisions(), [0; 4]);
    assert!(!feed.visible());
    assert_eq!(feed.layers(), layers);
}

#[test]
fn a_held_feed_skips_the_frame_instead_of_waiting() {
    let feed = OverlayFeed::new(OverlayStyle::default());
    let held = feed.lock();
    assert!(feed.try_snapshot().is_none());
    drop(held);
    assert!(feed.try_snapshot().is_some());
}
