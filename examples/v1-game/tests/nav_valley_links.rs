//! NAVIGATION WP4.8: the proving ground's navigation selection with the solid
//! platform and the three nav links (two-way jump over the deep river, two-way
//! ladder up onto the platform, one-way drop down from the platform).

use thrum_nav::{NavMesh, OverlayLinkState, PathOutcome, TileBuilder};
use v1_game::navigation::{
    DROP_LINK, JUMP_LINK, KIND_DROP, KIND_JUMP, KIND_LADDER, LADDER_LINK, LinkValley, LinkWalker,
    ValleyCrop, walker,
};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/navigation");
const LIMIT: usize = 400_000;

fn link_valley() -> LinkValley {
    let crop = ValleyCrop::read(std::path::Path::new(FIXTURE)).expect("valley crop");
    let selection = crop.selection().expect("navigation selection");
    LinkValley::assemble(&selection).expect("link selection")
}

#[test]
fn platform_is_joined_by_links_alone_and_paths_use_jump_ladder_and_drop() {
    let valley = link_valley();
    let mut mesh = NavMesh::build_whole(valley.level(), walker(), &mut TileBuilder::default());

    // All three links are attached and usable on the valley mesh.
    let overlay = mesh.overlay([-6, -3], [0, 2], None);
    assert_eq!(overlay.links.len(), 3);
    for link in &overlay.links {
        assert_eq!(
            link.state,
            OverlayLinkState::Usable,
            "link {} should be usable, got {:?}",
            link.id,
            link.state
        );
    }

    // Path from near bank to platform top is complete and holds the jump and ladder.
    let up = mesh
        .long_path(valley.near_bank(), valley.platform_top(), LIMIT)
        .expect("up path");
    assert_eq!(up.outcome, PathOutcome::Complete);
    let up_kinds: Vec<(u32, u32)> = up.links.iter().map(|l| (l.link, l.kind)).collect();
    assert_eq!(
        up_kinds,
        vec![(JUMP_LINK, KIND_JUMP), (LADDER_LINK, KIND_LADDER)],
        "expected jump then ladder, got {up_kinds:?}"
    );

    // Path from platform top to ground south of platform holds the drop.
    let down = mesh
        .long_path(valley.platform_top(), valley.after_drop(), LIMIT)
        .expect("down path");
    assert_eq!(down.outcome, PathOutcome::Complete);
    let down_kinds: Vec<(u32, u32)> = down.links.iter().map(|l| (l.link, l.kind)).collect();
    assert_eq!(
        down_kinds,
        vec![(DROP_LINK, KIND_DROP)],
        "expected drop, got {down_kinds:?}"
    );

    // Platform top is joined to the rest by links alone: closing ladder and drop isolates it.
    assert!(mesh.set_link_open(LADDER_LINK, false));
    assert!(mesh.set_link_open(DROP_LINK, false));
    assert!(!mesh.reachable(valley.near_bank(), valley.platform_top()));
    assert!(!mesh.reachable(valley.platform_top(), valley.after_drop()));
    assert!(mesh.set_link_open(LADDER_LINK, true));
    assert!(mesh.set_link_open(DROP_LINK, true));

    // Closing the jump link stops any path from crossing the river there.
    assert!(mesh.set_link_open(JUMP_LINK, false));
    let closed_up = mesh
        .long_path(valley.near_bank(), valley.platform_top(), LIMIT)
        .expect("closed jump path");
    assert!(
        closed_up.links.iter().all(|l| l.link != JUMP_LINK),
        "closed jump link must not be taken"
    );
    // And near the jump, no leg crosses the deep river channel.
    assert!(
        !mesh.straight_walk(valley.links()[0].start, valley.links()[0].end),
        "river must not be directly walkable"
    );
}

#[test]
fn link_walker_takes_jump_ladder_and_drop_and_stops_when_jump_closed() {
    let valley = link_valley();

    // Open jump: walker crosses jump, climbs ladder to platform top, drops to ground and arrives.
    let mut walker_open = LinkWalker::new(&valley, true);
    for _ in 0..1_800 {
        walker_open.tick(&valley);
        if walker_open.arrived() {
            break;
        }
    }
    assert!(
        walker_open.arrived(),
        "walker did not arrive: counts={:?}, foot={:?}",
        walker_open.counts(),
        walker_open.foot()
    );
    let c = walker_open.counts();
    assert_eq!(c.jumps, 1, "expected 1 jump: {c:?}");
    assert_eq!(c.ladders, 1, "expected 1 ladder: {c:?}");
    assert_eq!(c.drops, 1, "expected 1 drop: {c:?}");

    // Closed jump: walker never takes the jump link.
    let mut walker_closed = LinkWalker::new(&valley, false);
    for _ in 0..600 {
        walker_closed.tick(&valley);
    }
    assert_eq!(walker_closed.counts().jumps, 0);
}
