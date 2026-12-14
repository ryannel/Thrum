//! WP4.4: overlay geometry lists every nav link once with attached ends, kind,
//! direction, and state (usable, closed, waiting for a tile, or unattached
//! with the end at fault named), without changing the mesh or nav state.

use thrum_nav::{
    LinkFault, NavLevel, NavLink, NavMesh, OverlayLinkState, TileBuilder, level_tiles,
};
use thrum_nav_fixtures::levels::{vi, walker};

use crate::links::link_level;

#[test]
fn overlay_lists_links_with_attached_ends_direction_and_all_states() {
    let (fixed, mut links) = link_level();
    // Add a fourth link with its far end declared over the chasm (x = 14, > height from x=12 and x=16).
    links.push(NavLink::two_way(4, vi(11, 0, 12), vi(14, 0, 12), 4));
    // And a fifth link with its start end over the chasm.
    links.push(NavLink::one_way(5, vi(14, 0, 10), vi(17, 0, 10), 5));
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    // Close the ladder link (id 3).
    assert!(mesh.set_link_open(3, false));

    let state_before = mesh.state().clone();
    let geom = mesh.overlay([0, 0], [3, 3], None);
    assert_eq!(mesh.state(), &state_before, "overlay changes no nav state");

    assert_eq!(geom.links.len(), 5);
    // Listed once each in identity order.
    let ids: Vec<u32> = geom.links.iter().map(|l| l.id).collect();
    assert_eq!(ids, vec![1, 2, 3, 4, 5]);

    // Link 1: usable, two-way, kind 1, ends snapped to nearest points.
    assert_eq!(geom.links[0].kind, 1);
    assert!(geom.links[0].bidirectional);
    assert_eq!(geom.links[0].state, OverlayLinkState::Usable);
    assert_eq!(
        geom.links[0].start,
        mesh.nearest_point(links[0].start).unwrap().at
    );
    assert_eq!(
        geom.links[0].end,
        mesh.nearest_point(links[0].end).unwrap().at
    );

    // Link 2: usable, one-way, kind 2.
    assert_eq!(geom.links[1].kind, 2);
    assert!(!geom.links[1].bidirectional);
    assert_eq!(geom.links[1].state, OverlayLinkState::Usable);

    // Link 3: closed.
    assert_eq!(geom.links[2].kind, 3);
    assert!(geom.links[2].bidirectional);
    assert_eq!(geom.links[2].state, OverlayLinkState::Closed);

    // Link 4: far end over the chasm -> Unattached(End).
    assert_eq!(
        geom.links[3].state,
        OverlayLinkState::Unattached(LinkFault::End)
    );

    // Link 5: start end over the chasm -> Unattached(Start).
    assert_eq!(
        geom.links[4].state,
        OverlayLinkState::Unattached(LinkFault::Start)
    );

    // WaitingForTile: build only the west tiles (x < 2), leaving the east bank unbuilt.
    let agent = walker();
    let mut partial = NavMesh::new(agent);
    partial.declare_links(level);
    partial.want(level_tiles(level, &agent).into_iter().filter(|c| c[0] < 2));
    partial.build_pending(level, &mut TileBuilder::default());
    let partial_geom = partial.overlay([0, 0], [3, 3], None);
    let jump = partial_geom.links.iter().find(|l| l.id == 1).unwrap();
    assert_eq!(jump.state, OverlayLinkState::WaitingForTile);
}
