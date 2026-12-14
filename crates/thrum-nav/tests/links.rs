//! WP4.1: nav links (jump, drop, ladder) in path search, next corner,
//! reachable, path length, cost comparison, agent specificity, straight walk
//! refusal, and kinematic move arrival.

use thrum_core::profile::Number;
use thrum_nav::{NavLevel, NavLink, NavMesh, NextCorner, PathOutcome, TileBuilder};
use thrum_nav_fixtures::{
    levels::{n, ratio, small, solid, vi, walker},
    mover::step_toward,
};
use thrum_sim3d::{FixedLevel, PieceBuilder, Vector3};

const KIND_JUMP: u32 = 1;
const KIND_DROP: u32 = 2;
const KIND_LADDER: u32 = 3;

pub(crate) fn link_level() -> (FixedLevel, Vec<NavLink>) {
    let mut b = PieceBuilder::default();
    let pieces = vec![
        // West and east grounds separated by a 4 m chasm (x in 12..16).
        solid(&mut b, vi(0, -1, 0), vi(12, 0, 30)),
        solid(&mut b, vi(16, -1, 0), vi(28, 0, 30)),
        // Long way round the south end of the chasm (z in 24..30).
        solid(&mut b, vi(12, -1, 24), vi(16, 0, 30)),
        // Elevated ledge on the east side (y = 2) with one-way drop.
        solid(&mut b, vi(18, 0, 2), vi(26, 2, 10)),
        // Tall block on the west side (y = 3) with two-way ladder to its roof.
        solid(&mut b, vi(2, 0, 14), vi(8, 3, 20)),
        // Closed room on the east side (x in 20..26, z in 16..22), no link.
        solid(&mut b, vi(20, 0, 16), vi(26, 4, 17)),
        solid(&mut b, vi(20, 0, 21), vi(26, 4, 22)),
        solid(&mut b, vi(20, 0, 17), vi(21, 4, 21)),
        solid(&mut b, vi(25, 0, 17), vi(26, 4, 21)),
    ];
    let fixed = FixedLevel::assemble(&pieces);
    let links = vec![
        NavLink::two_way(1, vi(11, 0, 6), vi(17, 0, 6), KIND_JUMP),
        NavLink::one_way(2, vi(22, 2, 9), vi(22, 0, 12), KIND_DROP),
        NavLink::two_way(3, vi(9, 0, 17), vi(7, 3, 17), KIND_LADDER),
    ];
    (fixed, links)
}

fn carry_mover(
    fixed: &FixedLevel,
    mesh: &NavMesh,
    path: &thrum_nav::NavPath,
    start: Vector3,
    goal: Vector3,
) {
    let agent = *mesh.agent();
    let mut foot = start;
    let step_len = ratio(1, 5);
    let reach = ratio(3, 10);
    for _ in 0..800 {
        match mesh.next_corner(path, foot, reach).expect("fresh path") {
            NextCorner::Arrived => break,
            NextCorner::Link { far, .. } => {
                // Game's rule places the body at the far end of the link.
                foot = far;
            }
            NextCorner::Corner { at, .. } => {
                foot = step_toward(fixed, &agent, agent.layers, foot, at, step_len);
            }
        }
    }
    let flat_err = Vector3::new(foot.x - goal.x, Number::ZERO, foot.z - goal.z).length();
    assert!(
        flat_err <= n(1) && (foot.y - goal.y).abs() <= n(1),
        "mover did not arrive: foot={foot:?}, goal={goal:?}"
    );
}

#[test]
fn jump_drop_and_ladder_links_are_found_followed_and_checked() {
    let (fixed, links) = link_level();
    let level = NavLevel::new(&fixed).with_links(&links);
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    let west_bank = vi(6, 0, 6);
    let east_bank = vi(22, 0, 14);
    let ledge_top = vi(22, 2, 6);
    let roof_top = vi(5, 3, 17);
    let closed_room = vi(23, 0, 19);

    // 1. Two-way jump over chasm (both directions).
    for (from, to) in [(west_bank, vi(17, 0, 6)), (vi(17, 0, 6), west_bank)] {
        let path = mesh.path(from, to, 10_000).expect("jump path");
        assert_eq!(path.outcome, PathOutcome::Complete);
        assert_eq!(path.links.len(), 1);
        let step = path.links[0];
        assert_eq!(step.kind, KIND_JUMP);
        assert_eq!(path.corners[step.corner - 1], step.near);
        assert_eq!(path.corners[step.corner], step.far);
        let next = mesh
            .next_corner(&path, step.near, ratio(1, 4))
            .expect("fresh");
        assert!(
            matches!(
                next,
                NextCorner::Link {
                    link: 1,
                    kind: KIND_JUMP,
                    far,
                    ..
                } if far == step.far
            ),
            "expected Link at near end, got {next:?}"
        );
        carry_mover(&fixed, &mesh, &path, from, to);
    }

    // 2. One-way drop from ledge top to ground.
    let drop_path = mesh.path(ledge_top, east_bank, 10_000).expect("drop path");
    assert_eq!(drop_path.outcome, PathOutcome::Complete);
    assert_eq!(drop_path.links.len(), 1);
    assert_eq!(drop_path.links[0].kind, KIND_DROP);
    let next = mesh
        .next_corner(&drop_path, drop_path.links[0].near, ratio(1, 4))
        .expect("fresh");
    assert!(matches!(
        next,
        NextCorner::Link {
            link: 2,
            kind: KIND_DROP,
            ..
        }
    ));
    carry_mover(&fixed, &mesh, &drop_path, ledge_top, east_bank);

    // 3. Two-way ladder up wall to roof and back down.
    for (from, to) in [(west_bank, roof_top), (roof_top, west_bank)] {
        let ladder_path = mesh.path(from, to, 10_000).expect("ladder path");
        assert_eq!(ladder_path.outcome, PathOutcome::Complete);
        assert_eq!(ladder_path.links.len(), 1);
        assert_eq!(ladder_path.links[0].kind, KIND_LADDER);
        let next = mesh
            .next_corner(&ladder_path, ladder_path.links[0].near, ratio(1, 4))
            .expect("fresh");
        assert!(matches!(
            next,
            NextCorner::Link {
                link: 3,
                kind: KIND_LADDER,
                ..
            }
        ));
        carry_mover(&fixed, &mesh, &ladder_path, from, to);
    }

    // 4. Reachable respects link direction and closed room.
    assert!(mesh.reachable(west_bank, vi(17, 0, 6)));
    assert!(mesh.reachable(vi(17, 0, 6), west_bank));
    assert!(mesh.reachable(ledge_top, east_bank));
    assert!(!mesh.reachable(east_bank, ledge_top));
    assert!(mesh.reachable(west_bank, roof_top));
    assert!(mesh.reachable(roof_top, west_bank));
    assert!(!mesh.reachable(east_bank, closed_room));

    // 5. Straight walk refuses crossing the chasm link.
    assert!(!mesh.straight_walk(vi(11, 0, 6), vi(17, 0, 6)));
}

#[test]
fn link_cost_chooses_link_or_detour_and_counts_in_path_length() {
    let (fixed, mut links) = link_level();
    let west = vi(11, 0, 6);
    let east = vi(17, 0, 6);

    // Default cost: straight distance between attached ends.
    let level_default = NavLevel::new(&fixed).with_links(&links);
    let mesh_default = NavMesh::build_whole(level_default, walker(), &mut TileBuilder::default());
    let path_default = mesh_default.path(west, east, 10_000).expect("default path");
    assert_eq!(path_default.links.len(), 1);
    let step = path_default.links[0];
    let expected_default = (step.far - step.near).length();
    assert_eq!(step.cost, expected_default);

    // Custom cost below the way round (~46 m): takes the link, length uses custom cost.
    links[0] = links[0].with_cost(n(20));
    let level_cheap = NavLevel::new(&fixed).with_links(&links);
    let mesh_cheap = NavMesh::build_whole(level_cheap, walker(), &mut TileBuilder::default());
    let path_cheap = mesh_cheap.path(west, east, 10_000).expect("cheap path");
    assert_eq!(path_cheap.outcome, PathOutcome::Complete);
    assert_eq!(path_cheap.links.len(), 1);
    assert_eq!(path_cheap.links[0].cost, n(20));
    let walked: Number = path_cheap
        .corners
        .windows(2)
        .enumerate()
        .filter(|(i, _)| *i + 1 != path_cheap.links[0].corner)
        .fold(Number::ZERO, |sum, (_, pair)| {
            sum + (pair[1] - pair[0]).length()
        });
    assert_eq!(path_cheap.length(), walked + n(20));

    // Custom cost above the way round: walks round the south end instead.
    links[0] = links[0].with_cost(n(80));
    let level_dear = NavLevel::new(&fixed).with_links(&links);
    let mesh_dear = NavMesh::build_whole(level_dear, walker(), &mut TileBuilder::default());
    let path_dear = mesh_dear.path(west, east, 10_000).expect("detour path");
    assert_eq!(path_dear.outcome, PathOutcome::Complete);
    assert!(path_dear.links.is_empty(), "expected detour without link");
    assert!(path_dear.corners.iter().any(|c| c.z > n(20)));
}

#[test]
fn a_link_declared_for_one_nav_agent_is_not_taken_by_the_other() {
    let (fixed, links) = link_level();
    let mesh_walker = NavMesh::build_whole(
        NavLevel::new(&fixed).with_links(&links),
        walker(),
        &mut TileBuilder::default(),
    );
    let mesh_small =
        NavMesh::build_whole(NavLevel::new(&fixed), small(), &mut TileBuilder::default());
    let west = vi(6, 0, 6);
    let roof = vi(5, 3, 17);
    assert!(mesh_walker.reachable(west, roof));
    assert!(!mesh_small.reachable(west, roof));
    let p_walker = mesh_walker.path(west, vi(17, 0, 6), 10_000).expect("w");
    let p_small = mesh_small.path(west, vi(17, 0, 6), 10_000).expect("s");
    assert_eq!(p_walker.links.len(), 1);
    assert_eq!(p_small.links.len(), 0);
}
