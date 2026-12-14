//! WP4.3: on a level of at least nine tiles whose two halves are joined by one
//! nav link alone, the coarse graph visits fewer polygons than a fine search,
//! and closing the link makes the far half unreachable.

use thrum_nav::{NavLevel, NavLink, NavMesh, PathOutcome, TileBuilder};
use thrum_nav_fixtures::levels::{solid, vi, walker};
use thrum_sim3d::{FixedLevel, PieceBuilder};

const KIND_BRIDGE: u32 = 1;

pub(crate) fn two_halves_level(with_way_round: bool) -> (FixedLevel, Vec<NavLink>) {
    let mut b = PieceBuilder::default();
    // Each walker tile is 8 m x 8 m (radius 0.5, cs 0.125, 64 cells).
    // Two large halves (x in 0..40 and x in 46..86, z in 0..48) -> > 50 tiles.
    // Chasm x in 40..46 separates them.
    // A single nav link joins them near the north edge (z = 4), while start
    // and goal sit near the south edge (z = 42), so a fine search floods the
    // south half before finding the link, whereas the coarse graph steers
    // straight north to the link.
    let mut pieces = vec![
        solid(&mut b, vi(0, -1, 0), vi(40, 0, 48)),
        solid(&mut b, vi(46, -1, 0), vi(86, 0, 48)),
    ];
    if with_way_round {
        // A long way round at the south edge (z in 48..54) for WP4.9.
        pieces.push(solid(&mut b, vi(40, -1, 44), vi(46, 0, 48)));
    }
    let fixed = FixedLevel::assemble(&pieces);
    let links = vec![NavLink::two_way(1, vi(39, 0, 4), vi(47, 0, 4), KIND_BRIDGE)];
    (fixed, links)
}

#[test]
fn coarse_graph_steers_through_a_single_far_link_with_fewer_polygons() {
    let (fixed, links) = two_halves_level(false);
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    assert!(
        mesh.tiles().count() >= 9,
        "expected at least 9 tiles, got {}",
        mesh.tiles().count()
    );

    let start = vi(8, 0, 40);
    let goal = vi(78, 0, 40);
    let fine = mesh.path(start, goal, 100_000).expect("fine");
    let long = mesh.long_path(start, goal, 100_000).expect("long");
    assert_eq!(fine.outcome, PathOutcome::Complete);
    assert_eq!(long.outcome, PathOutcome::Complete);
    assert_eq!(fine.links.len(), 1);
    assert_eq!(long.links.len(), 1);
    assert!(long.coarse > 0, "coarse graph was searched");
    assert!(
        long.visited < fine.visited,
        "coarse visited {} should be < fine visited {}",
        long.visited,
        fine.visited
    );

    // Closing the link makes the far half unreachable.
    assert!(mesh.set_link_open(1, false));
    assert!(!mesh.reachable(start, goal));
}
