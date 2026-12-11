//! WP2.4: the coarse graph of tile components steers a long search round a
//! lake, and a goal beyond the built tiles gives an incomplete path to the
//! built frontier nearest it.

use thrum_core::profile::Number;
use thrum_nav::{NavLevel, NavMesh, PathOutcome, TileBuilder, level_tiles};
use thrum_nav_fixtures::levels::{lake, n, plain, v, walker};

fn straight_walks(mesh: &NavMesh, corners: &[thrum_sim3d::Vector3]) {
    for pair in corners.windows(2) {
        assert!(
            mesh.straight_walk(pair[0], pair[1]),
            "{:?} to {:?} is a straight walk",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn the_coarse_graph_takes_a_search_round_a_lake_with_fewer_polygons() {
    let (fixed, water) = lake();
    let level = NavLevel {
        fixed: &fixed,
        nav_boxes: &water,
    };
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    for (start, goal) in [
        (v(n(8), Number::ZERO, n(24)), v(n(88), Number::ZERO, n(24))),
        (v(n(88), Number::ZERO, n(20)), v(n(6), Number::ZERO, n(30))),
    ] {
        let fine = mesh.path(start, goal, 100_000).expect("a fine path");
        let long = mesh.long_path(start, goal, 100_000).expect("a long path");
        assert_eq!(fine.outcome, PathOutcome::Complete);
        assert_eq!(long.outcome, PathOutcome::Complete);

        assert!(long.coarse > 0, "the coarse graph was searched");
        assert!(
            long.visited < fine.visited,
            "coarse {} visited, fine {}",
            long.visited,
            fine.visited
        );
        straight_walks(&mesh, &fine.corners);
        straight_walks(&mesh, &long.corners);
        // Both go round the lake. Both searches measure through portal
        // midpoints, so the corners the funnel pulls may differ a little.
        assert!(
            long.length() <= fine.length() * n(51) / n(50),
            "{:?} against {:?}",
            long.length(),
            fine.length()
        );
        assert!(long.corners.iter().any(|c| c.z < n(6) || c.z > n(42)));
    }
}

#[test]
fn a_goal_beyond_the_built_tiles_ends_at_the_frontier_nearest_it() {
    let fixed = plain();
    let level = NavLevel::new(&fixed);
    let agent = walker();
    let mut mesh = NavMesh::new(agent);
    // Build only the tiles west of x 24.
    mesh.want(level_tiles(level, &agent).into_iter().filter(|c| c[0] < 3));
    mesh.build_pending(level, &mut TileBuilder::default());
    let goal = v(n(80), Number::ZERO, n(14));
    for long in [false, true] {
        let start = v(n(2), Number::ZERO, n(4));
        let path = if long {
            mesh.long_path(start, goal, 100_000)
        } else {
            mesh.path(start, goal, 100_000)
        }
        .expect("a path");
        assert_eq!(path.outcome, PathOutcome::Incomplete);
        let end = *path.corners.last().expect("an end");
        let cell = agent.cell_size();
        assert!(
            (end.x - n(24)).abs() <= cell,
            "ends at the frontier x 24, not {:?}",
            end.x
        );
        assert!(
            (end.z - n(14)).abs() <= cell,
            "nearest the goal's z, not {:?}",
            end.z
        );
        straight_walks(&mesh, &path.corners);
    }
}
