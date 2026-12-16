//! WP4.9: routes crossing nav links (Corner up to near end, Link at near end
//! and while off-mesh with no search served, Corner again after far end ->
//! Arrived), closing a link mid-walk, query filters refusing/scaling link
//! kinds on one mesh, coarse search under a 0.5 link scale, and nav links
//! near a point.

use thrum_core::{StableId, profile::Number};
use thrum_nav::{
    DEFAULT_ROUTE_ALLOWANCE, Demand, Interest, MemoryStore, NavFilter, NavLevel, NavLink, NavMesh,
    Next, PathOutcome, RouteRequest, TileBuilder,
};
use thrum_nav_fixtures::{
    levels::{n, ratio, solid, vi, walker},
    mover::step_toward,
};
use thrum_sim3d::{FixedLevel, PieceBuilder, Vector3};

use crate::{link_far::two_halves_level, links::link_level};

const KIND_JUMP: u32 = 1;
const KIND_DROP: u32 = 2;
const KIND_LADDER: u32 = 3;

#[test]
fn route_gives_corner_then_link_while_off_mesh_with_no_search_then_corner_and_arrives() {
    let (fixed, links) = link_level();
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    let agent = *mesh.agent();

    let cases = [
        ("jump", vi(6, 0, 6), vi(20, 0, 14), 1u32, KIND_JUMP),
        ("drop", vi(22, 2, 6), vi(22, 0, 14), 2u32, KIND_DROP),
        ("ladder", vi(6, 0, 6), vi(5, 3, 17), 3u32, KIND_LADDER),
    ];

    for (name, start, goal, expected_link, expected_kind) in cases {
        let id = StableId(u128::from(expected_link));
        mesh.set_route(id, RouteRequest::to(goal, ratio(1, 2)));
        let mut foot = start;
        let mut saw_corner_before_link = false;
        let mut link_ticks = 0usize;
        let mut crossing_progress: Option<(Vector3, Vector3, usize)> = None;
        let mut searches_during_link = 0usize;
        let mut saw_corner_after_link = false;
        let mut arrived = false;

        for _ in 0..400 {
            let report = mesh.route_pass(&|_| Some(foot), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
                jobs.iter_mut().for_each(run);
            });
            let next = mesh.next_step(id).expect("route step");
            match next {
                Next::Searching => {}
                Next::Corner { at, .. } => {
                    if let Some((_, far, _)) = crossing_progress.take() {
                        // Finish placing the body at the link's far end as a game's
                        // crossing rule does when its move completes.
                        foot = far;
                    }
                    if link_ticks == 0 {
                        saw_corner_before_link = true;
                    } else {
                        saw_corner_after_link = true;
                    }
                    foot = step_toward(&fixed, &agent, agent.layers, foot, at, ratio(1, 4));
                }
                Next::Link {
                    link,
                    kind,
                    near,
                    far,
                } => {
                    assert_eq!(link, expected_link, "{name}: wrong link id");
                    assert_eq!(kind, expected_kind, "{name}: wrong link kind");
                    if link_ticks == 0 {
                        // Must stand at near end when Link is first given.
                        let flat_err =
                            Vector3::new(foot.x - near.x, Number::ZERO, foot.z - near.z).length();
                        assert!(
                            flat_err <= mesh.agent().radius,
                            "{name}: Link given before standing at near end (err={flat_err:?})"
                        );
                        crossing_progress = Some((near, far, 0));
                    } else {
                        searches_during_link += report.served;
                    }
                    link_ticks += 1;
                    // Move along the link across 6 ticks (passing through off-mesh air!).
                    let (a, b, step_i) = crossing_progress.unwrap();
                    let next_i = step_i + 1;
                    let t = ratio(i32::try_from(next_i).unwrap(), 6);
                    foot = a + (b - a) * t;
                    crossing_progress = Some((a, b, next_i));
                }
                Next::Arrived => {
                    arrived = true;
                    break;
                }
                other => panic!("{name}: unexpected next step {other:?}"),
            }
        }
        assert!(arrived, "{name}: did not arrive");
        assert!(
            saw_corner_before_link,
            "{name}: expected Corner before Link"
        );
        assert!(
            link_ticks >= 2,
            "{name}: expected Link across crossing ticks, got {link_ticks}"
        );
        assert_eq!(
            searches_during_link, 0,
            "{name}: route served searches while crossing link"
        );
        assert!(
            saw_corner_after_link || (goal - foot).length() <= n(2),
            "{name}: expected Corner after Link or arrival"
        );
        mesh.clear_route(id);
    }
}

#[test]
fn closing_link_mid_walk_reroutes_or_gives_no_way() {
    let (fixed, links) = link_level();
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    // 1. Chasm has a way round: closing jump reroutes round south end.
    let id1 = StableId(10);
    let start = vi(6, 0, 6);
    let east = vi(18, 0, 6);
    mesh.set_route(id1, RouteRequest::to(east, ratio(1, 2)));
    mesh.route_pass(&|_| Some(start), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
        jobs.iter_mut().for_each(run);
    });
    mesh.route_pass(&|_| Some(start), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
        jobs.iter_mut().for_each(run);
    });
    assert!(matches!(mesh.next_step(id1), Some(Next::Corner { .. })));

    // Close the jump link while walking towards it.
    assert!(mesh.set_link_open(1, false));
    let report = mesh.route_pass(&|_| Some(start), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
        jobs.iter_mut().for_each(run);
    });
    assert_eq!(report.served, 1, "closing link triggered a search");
    let view = mesh.route(id1).unwrap();
    assert_eq!(view.outcome, Some(PathOutcome::Complete));
    assert!(
        view.corners_left.iter().any(|c| c.z > n(20)),
        "rerouted round south end of chasm"
    );
    mesh.clear_route(id1);

    // 2. Roof has no way round: closing ladder gives NoWay.
    let id2 = StableId(11);
    let roof = vi(5, 3, 17);
    mesh.set_route(id2, RouteRequest::to(roof, ratio(1, 2)));
    mesh.route_pass(&|_| Some(start), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
        jobs.iter_mut().for_each(run);
    });
    mesh.route_pass(&|_| Some(start), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
        jobs.iter_mut().for_each(run);
    });
    assert!(mesh.set_link_open(3, false));
    let report = mesh.route_pass(&|_| Some(start), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
        jobs.iter_mut().for_each(run);
    });
    assert_eq!(report.served, 1);
    assert_eq!(mesh.route(id2).unwrap().outcome, Some(PathOutcome::NoWay));
}

#[test]
fn query_filter_refuses_and_scales_link_kinds_on_one_mesh() {
    let (fixed, links) = link_level();
    let level = NavLevel::new(&fixed).with_links(&links);
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    let west = vi(6, 0, 6);
    let east = vi(18, 0, 6);
    let roof = vi(5, 3, 17);

    // Filter refusing jump and ladder on the SAME mesh as the default filter.
    let no_links = NavFilter::new()
        .refuse_link(KIND_JUMP)
        .refuse_link(KIND_LADDER);

    let p_allow = mesh
        .path_filtered(west, east, 10_000, &NavFilter::new())
        .unwrap();
    let p_refuse = mesh.path_filtered(west, east, 10_000, &no_links).unwrap();
    assert_eq!(p_allow.links.len(), 1);
    assert_eq!(p_refuse.links.len(), 0);
    assert!(p_refuse.corners.iter().any(|c| c.z > n(20)));

    let r_allow = mesh
        .path_filtered(west, roof, 10_000, &NavFilter::new())
        .unwrap();
    let r_refuse = mesh.path_filtered(west, roof, 10_000, &no_links).unwrap();
    assert_eq!(r_allow.outcome, PathOutcome::Complete);
    assert_eq!(r_refuse.outcome, PathOutcome::NoWay);

    // Scaling jump cost up past the way round walks round; scaling down takes the link.
    let dear = NavFilter::new().link_scale(KIND_JUMP, n(20));
    let cheap = NavFilter::new().link_scale(KIND_JUMP, ratio(1, 2));
    let p_dear = mesh.path_filtered(west, east, 10_000, &dear).unwrap();
    let p_cheap = mesh.path_filtered(west, east, 10_000, &cheap).unwrap();
    assert_eq!(p_dear.links.len(), 0);
    assert_eq!(p_cheap.links.len(), 1);
}

#[test]
fn coarse_search_under_half_link_scale_matches_fine_search_cost() {
    let (fixed, mut links) = two_halves_level(true);
    // Place the link straight between start and goal at z = 24 with cost 32:
    // at scale 1.0 the way round (z = 46, ~81 m) beats the link (~94 m);
    // at scale 0.5 the link (~78 m) beats the way round.
    links[0] = NavLink::two_way(1, vi(39, 0, 24), vi(47, 0, 24), 1).with_cost(n(32));
    let level = NavLevel::new(&fixed).with_links(&links);
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    let filter = NavFilter::new().link_scale(1, ratio(1, 2));
    let start = vi(8, 0, 24);
    let goal = vi(78, 0, 24);
    let fine = mesh
        .path_filtered(start, goal, 100_000, &filter)
        .expect("fine");
    let long = mesh
        .long_path_filtered(start, goal, 100_000, &filter)
        .expect("long");
    assert_eq!(fine.outcome, PathOutcome::Complete);
    assert_eq!(long.outcome, PathOutcome::Complete);
    assert_eq!(fine.links.len(), 1);
    assert_eq!(long.links.len(), 1);
    assert!(long.coarse > 0);
    assert!(
        (long.cost - fine.cost).abs() <= fine.cost / n(100_000),
        "coarse search cost {:?} should match fine search cost {:?}",
        long.cost,
        fine.cost
    );
}

#[test]
fn links_near_lists_only_usable_attached_links_within_radius_once() {
    let (fixed, mut links) = link_level();
    // Unattached link with an end near (11, 0, 6) and other end over chasm.
    links.push(NavLink::two_way(9, vi(11, 0, 7), vi(14, 0, 7), KIND_JUMP));
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    // Near jump's west end (11, 0, 6), radius 3: sees link 1, not unattached link 9, not far links 2 or 3.
    let near_jump = mesh.links_near(vi(11, 0, 6), n(3));
    assert_eq!(near_jump.len(), 1);
    assert_eq!(near_jump[0].id, 1);
    assert_eq!(near_jump[0].kind, KIND_JUMP);

    // Radius large enough to cover BOTH ends of link 1 still lists link 1 only once.
    let wide = mesh.links_near(vi(14, 0, 6), n(5));
    assert_eq!(wide.len(), 1);
    assert_eq!(wide[0].id, 1);

    // Closing link 1 removes it from links_near.
    assert!(mesh.set_link_open(1, false));
    assert_eq!(mesh.links_near(vi(11, 0, 6), n(3)).len(), 0);
}

#[test]
fn stale_far_tile_across_chasm_jump_stops_at_near_end_until_rebuilt_and_served() {
    // Two islands separated by a chasm across tile boundaries:
    // tile [0, 0] (x in 0..8) and tile [2, 0] (x in 16..24), chasm x in 8..16.
    let mut b = PieceBuilder::default();
    let pieces = vec![
        solid(&mut b, vi(0, -1, 0), vi(8, 0, 12)),
        solid(&mut b, vi(16, -1, 0), vi(24, 0, 12)),
    ];
    let fixed = FixedLevel::assemble(&pieces);
    let links = vec![NavLink::two_way(1, vi(7, 0, 6), vi(17, 0, 6), KIND_JUMP)];
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut builder = TileBuilder::default();
    let mut mesh = NavMesh::build_whole(level, walker(), &mut builder);
    let agent = *mesh.agent();

    let id = StableId(41);
    let mut pos = vi(2, 0, 6);
    let goal = vi(22, 0, 6);
    mesh.set_route(id, RouteRequest::to(goal, ratio(1, 2)));
    for _ in 0..2 {
        drop(
            mesh.route_pass(&|_| Some(pos), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
                jobs.iter_mut().for_each(run);
            }),
        );
    }
    assert!(
        matches!(mesh.next_step(id), Some(Next::Corner { .. })),
        "got {:?}, links={:?}",
        mesh.next_step(id),
        mesh.overlay([0, 0], [3, 2], None).links
    );

    // Invalidate tile [2, 0] (the jump's far end) leaving it queued/absent.
    mesh.level_changed(vi(18, 0, 5), vi(20, 2, 7));

    // Walk toward the jump's near end while tile [2, 0] is absent:
    // every Corner must stay on the mesh and never cross past link.near (x <= 7.25),
    // and at link.near the route waits (Next::Searching) rather than stepping into the chasm.
    let mut waited_at_near = false;
    for _ in 0..80 {
        drop(
            mesh.route_pass(&|_| Some(pos), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
                jobs.iter_mut().for_each(run);
            }),
        );
        let next = mesh.next_step(id).expect("route step");
        match next {
            Next::Corner { at, .. } => {
                assert!(
                    mesh.nearest_point(at).is_some(),
                    "Corner {at:?} must lie on walkable mesh while far tile is absent"
                );
                assert!(
                    at.x <= n(7) + ratio(1, 4),
                    "Corner {at:?} must not cross beyond link.near into the chasm"
                );
                pos = step_toward(&fixed, &agent, agent.layers, pos, at, ratio(1, 4));
                assert!(
                    pos.y >= -ratio(1, 2),
                    "mover must not fall into chasm: {pos:?}"
                );
            }
            Next::Searching => {
                assert!(
                    (pos.x - n(7)).abs() <= n(1),
                    "should wait near link.near, waited at {pos:?}"
                );
                waited_at_near = true;
                break;
            }
            other => panic!("unexpected Next while far tile absent: {other:?}"),
        }
    }
    assert!(
        waited_at_near,
        "route should reach link.near and wait while far tile is absent"
    );

    // Rebuild tile [2, 0] at a new generation, then run a tick with zero route allowance
    // (simulating waiting in the round-robin queue): still must not emit an off-mesh Corner.
    let store = MemoryStore::default();
    let interests = [Interest {
        at: vi(12, 0, 6),
        radius: n(40),
    }];
    let demand = Demand {
        allowance: 100_000,
        margin: n(8),
    };
    for _ in 0..20 {
        mesh.step_with_store(level, &interests, demand, &store);
        mesh.ready(level, &store, |jobs, build| {
            jobs.iter_mut().for_each(build);
        });
    }
    drop(mesh.route_pass(&|_| Some(pos), 0, |jobs, run| {
        jobs.iter_mut().for_each(run);
    }));
    match mesh.next_step(id).expect("route step") {
        Next::Searching => {}
        Next::Corner { at, .. } => {
            assert!(mesh.nearest_point(at).is_some());
            assert!(at.x <= n(7) + ratio(1, 4));
        }
        other => panic!("unexpected Next while waiting in round-robin queue: {other:?}"),
    }

    // Once served with allowance, the route re-searches, takes the jump, and arrives.
    let mut saw_link = false;
    let mut arrived = false;
    for _ in 0..160 {
        drop(
            mesh.route_pass(&|_| Some(pos), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
                jobs.iter_mut().for_each(run);
            }),
        );
        match mesh.next_step(id).expect("route step") {
            Next::Corner { at, .. } => {
                assert!(mesh.nearest_point(at).is_some());
                pos = step_toward(&fixed, &agent, agent.layers, pos, at, ratio(1, 4));
            }
            Next::Link { far, .. } => {
                saw_link = true;
                pos = far;
            }
            Next::Arrived => {
                arrived = true;
                break;
            }
            Next::Searching => {}
            other => panic!("unexpected Next after rebuild: {other:?}"),
        }
    }
    assert!(saw_link, "should cross the jump link after rebuild");
    assert!(arrived, "should arrive at goal after rebuild");
}

#[test]
fn stale_far_tile_across_one_way_drop_never_emits_midair_corner() {
    // High ledge in tile [0, 0] (x in 0..7, y = 3) dropping to lower floor in tile [1, 0] (x in 8..16, y = 0).
    let mut b = PieceBuilder::default();
    let pieces = vec![
        solid(&mut b, vi(0, 2, 0), vi(7, 3, 10)),
        solid(&mut b, vi(8, -1, 0), vi(16, 0, 10)),
    ];
    let fixed = FixedLevel::assemble(&pieces);
    let links = vec![NavLink::one_way(
        2,
        Vector3::new(ratio(62, 10), n(3), n(4)),
        Vector3::new(ratio(95, 10), n(0), n(4)),
        KIND_DROP,
    )];
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut builder = TileBuilder::default();
    let mut mesh = NavMesh::build_whole(level, walker(), &mut builder);
    let agent = *mesh.agent();

    let id = StableId(42);
    let mut pos = vi(2, 3, 4);
    let goal = vi(14, 0, 4);
    mesh.set_route(id, RouteRequest::to(goal, ratio(1, 2)));
    drop(
        mesh.route_pass(&|_| Some(pos), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
            jobs.iter_mut().for_each(run);
        }),
    );

    // Invalidate the lower floor tile [1, 0] while approaching the ledge drop.
    mesh.level_changed(vi(10, 0, 3), vi(12, 1, 5));

    let mut waited_on_ledge = false;
    for _ in 0..80 {
        drop(
            mesh.route_pass(&|_| Some(pos), DEFAULT_ROUTE_ALLOWANCE, |jobs, run| {
                jobs.iter_mut().for_each(run);
            }),
        );
        match mesh.next_step(id).expect("route step") {
            Next::Corner { at, .. } => {
                assert!(
                    mesh.nearest_point(at).is_some(),
                    "Corner {at:?} must be on walkable mesh, never mid-air past the ledge"
                );
                assert!(
                    at.x <= ratio(65, 10) && (at.y - n(3)).abs() <= ratio(1, 2),
                    "Corner {at:?} must stay on the y=3 ledge at or before drop.near"
                );
                pos = step_toward(&fixed, &agent, agent.layers, pos, at, ratio(1, 4));
                assert!(
                    pos.y >= n(2) + ratio(1, 2),
                    "mover must stay on y=3 ledge while lower tile absent: {pos:?}"
                );
            }
            Next::Searching => {
                waited_on_ledge = true;
                break;
            }
            other => panic!("unexpected Next on ledge while lower tile absent: {other:?}"),
        }
    }
    assert!(
        waited_on_ledge,
        "walker should stop and wait at drop.near on the ledge"
    );
}
