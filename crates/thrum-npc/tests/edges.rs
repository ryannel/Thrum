//! Fixed edges reach avoidance through an edge source: wall edges keep a body's centre its
//! radius away, and boundary edges keep the centre on its side.

use std::sync::atomic::Ordering;

use thrum_core::profile::{Number as N, Vector};
use thrum_npc::{EdgeKind, SteeringWant, Want};
use thrum_sim3d::Vector3 as V;

use crate::{
    support::n,
    world::{Drive, Level, Run, Walker, both, edge, length, minus, misses, p, pi, tolerance},
};

/// Distance from a goal a body counts as arrived at: one twentieth of a unit.
fn arrival() -> N {
    N::ONE / n(20)
}

fn level(walkers: Vec<Walker>, kind: EdgeKind, edges: Vec<thrum_npc::Edge>) -> Level {
    Level::with_edges(walkers, false, kind, edges)
}

/// The edges kept every body at its distance, no two bodies overlapped, no body crossed an
/// edge, and the source was asked once for each body solved in each tick.
fn kept(label: &str, make: impl Fn() -> Level, ticks: usize) -> (Run, Level) {
    let (run, level) = both(&make, ticks);
    assert!(
        run.edge_closest >= -tolerance(),
        "{label}: a centre came {:?} nearer an edge than allowed",
        -run.edge_closest
    );
    assert!(
        run.closest.0 >= -tolerance(),
        "{label}: bodies {} and {} overlapped by {:?} at tick {}",
        run.closest.2,
        run.closest.3,
        -run.closest.0,
        run.closest.1
    );
    assert_eq!(run.crossed, 0, "{label}: a body passed an edge");
    assert!(
        run.over_speed <= N::ZERO,
        "{label}: an answer exceeded its speed"
    );
    // The run above asked on one worker; the run with many asked a fresh source.
    let asked = level.source.asked.load(Ordering::Relaxed);
    assert_eq!(
        asked, run.solved,
        "{label}: the source was not asked once for each body"
    );
    assert_eq!(run.solved, (level.walkers.len() * ticks) as u64);
    (run, level)
}

fn seek(goal: Vector) -> Drive {
    Drive::Want(SteeringWant::new(Want::Seek(V::new(
        goal.x,
        N::ZERO,
        goal.y,
    ))))
}

#[test]
fn a_body_steered_straight_at_a_wall_slides_along_it() {
    let (run, level) = kept(
        "slide",
        || {
            let mut body = Walker::to(pi(-4, -3), pi(4, 3), n(2));
            body.drive = seek(pi(4, 3));
            level(
                vec![body],
                EdgeKind::Wall,
                vec![edge(pi(-20, 0), pi(20, 0))],
            )
        },
        60,
    );
    let last = level.walkers[0].position;
    // It went on along the wall well past where it met it, held at its radius.
    assert!(last.x > n(3), "it stopped at {last:?}");
    assert!(
        (last.y + N::ONE / n(2)).abs() <= N::ONE / n(100),
        "it left the wall: {last:?}"
    );
    assert!(run.exact[0] < 60, "the wall never changed its velocity");
}

#[test]
fn a_body_steered_into_a_corner_of_two_walls_stops_there() {
    let (_, level) = kept(
        "corner",
        || {
            level(
                vec![Walker::to(pi(-4, -3), pi(3, 3), n(2))],
                EdgeKind::Wall,
                vec![edge(pi(-10, 0), pi(0, 0)), edge(pi(0, -10), pi(0, 0))],
            )
        },
        200,
    );
    let body = level.walkers[0];
    let corner = p(-N::ONE / n(2), -N::ONE / n(2));
    assert!(
        length(minus(body.position, corner)) <= N::ONE / n(10),
        "it stopped at {:?}",
        body.position
    );
    assert!(
        length(body.velocity) <= N::ONE / n(100),
        "still moving {:?}",
        body.velocity
    );
}

/// Twelve bodies in a block to the left of a line of edges with one gap at y in [-half, half],
/// each routed through the gap to a goal of its own beyond it.
fn twelve_through(kind: EdgeKind, half: N) -> Level {
    let walkers = (0..12)
        .map(|i| {
            let (row, column) = (i / 3, i % 3);
            let start = p(n(-3) - n(row) * n(3) / n(2), n(column - 1) * n(3) / n(2));
            // The first through take the farthest goals, so none walks through the others.
            let goal = p(n(5) + n(3 - row) * n(5) / n(2), n(column - 1) * n(5) / n(2));
            let mut body = Walker::to(start, goal, n(2));
            body.drive = Drive::Route([p(n(2), N::ZERO), p(n(2), N::ZERO), goal], 0, N::ONE);
            body
        })
        .collect();
    level(
        walkers,
        kind,
        vec![
            edge(p(N::ZERO, n(-20)), p(N::ZERO, -half)),
            edge(p(N::ZERO, half), p(N::ZERO, n(20))),
        ],
    )
}

fn all_through(label: &str, level: &Level, run: &Run, half: N) {
    for (i, miss) in misses(level).into_iter().enumerate() {
        assert!(
            miss <= arrival(),
            "{label}: body {i} ended {miss:?} from its goal"
        );
    }
    // One at a time: never two bodies in the gap's mouth together.
    for (tick, places) in run.places.iter().enumerate() {
        let inside = places
            .iter()
            .filter(|place| place.x.abs() <= N::ONE / n(100) && place.y.abs() <= half)
            .count();
        assert!(
            inside <= 1,
            "{label}: {inside} bodies in the gap at tick {tick}"
        );
    }
}

#[test]
fn twelve_bodies_pass_one_at_a_time_through_a_wall_gap_wider_than_one_and_narrower_than_two() {
    // The gap is 1.5 wide: one body is 1 wide.
    let half = n(3) / n(4);
    let (run, level) = kept("wall gap", || twelve_through(EdgeKind::Wall, half), 600);
    all_through("wall gap", &level, &run, half);
}

#[test]
fn two_bodies_meeting_head_on_in_a_corridor_two_bodies_wide_pass() {
    // Two bodies wide, and a tenth of a body to spare on each side: side by side in a corridor
    // of exactly two bodies their centres could only ever come to exactly the sum of their radii,
    // which a tick-by-tick guarantee approaches and never reaches.
    let (run, level) = kept(
        "corridor",
        || {
            level(
                vec![
                    Walker::to(pi(-8, 0), pi(8, 0), n(2)),
                    Walker::to(pi(8, 0), pi(-8, 0), n(2)),
                ],
                EdgeKind::Wall,
                vec![
                    edge(p(n(-20), -n(11) / n(10)), p(n(20), -n(11) / n(10))),
                    edge(p(n(-20), n(11) / n(10)), p(n(20), n(11) / n(10))),
                ],
            )
        },
        300,
    );
    for (i, miss) in misses(&level).into_iter().enumerate() {
        assert!(
            miss <= arrival(),
            "corridor: body {i} ended {miss:?} from its goal"
        );
    }
    drop(run);
}

#[test]
fn a_body_steered_at_a_point_on_a_boundary_edge_arrives_there() {
    let (_, level) = kept(
        "boundary point",
        || {
            level(
                vec![Walker::to(pi(-2, -4), pi(2, 0), n(2))],
                EdgeKind::Boundary,
                vec![edge(pi(-20, 0), pi(20, 0))],
            )
        },
        200,
    );
    let miss = misses(&level)[0];
    assert!(
        miss <= arrival(),
        "it ended {miss:?} from the point on the edge"
    );
}

#[test]
fn a_body_rounds_an_outward_corner_of_boundary_edges_to_a_goal_beyond_it() {
    let (run, level) = kept(
        "outward corner",
        || {
            let mut body = Walker::to(pi(-4, 2), pi(3, -2), n(2));
            body.drive = Drive::Route([pi(0, 0), pi(0, 0), pi(3, -2)], 0, arrival());
            // A block from (0, 0) to (4, 4) that no centre may enter, seen from outside.
            level(
                vec![body],
                EdgeKind::Boundary,
                vec![edge(pi(0, 0), pi(0, 4)), edge(pi(0, 0), pi(4, 0))],
            )
        },
        300,
    );
    match level.walkers[0].drive {
        Drive::Route(_, at, _) => assert_eq!(at, 2, "it never reached the corner"),
        _ => unreachable!(),
    }
    let miss = misses(&level)[0];
    assert!(
        miss <= arrival(),
        "it ended {miss:?} from the goal beyond the corner"
    );
    drop(run);
}

#[test]
fn twelve_bodies_pass_one_at_a_time_through_a_boundary_gap_narrower_than_one_body() {
    // The gap is 0.6 wide: one body is 1 wide, and only its centre must pass.
    let half = n(3) / n(10);
    let (run, level) = kept(
        "boundary gap",
        || twelve_through(EdgeKind::Boundary, half),
        600,
    );
    all_through("boundary gap", &level, &run, half);
}
