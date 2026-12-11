//! Fixed edges reach avoidance through an edge source: wall edges keep a body's centre its
//! radius away, and boundary edges keep the centre on its side.

use std::sync::atomic::Ordering;

use thrum_core::profile::{Number as N, Vector, random};
use thrum_npc::{EdgeKind, SteeringWant, Want};
use thrum_sim3d::Vector3 as V;

use crate::{
    support::n,
    world::{Drive, Level, Run, Walker, both, edge, length, minus, misses, p, pi, run, tolerance},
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
pub(crate) fn twelve_through(kind: EdgeKind, half: N) -> Level {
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
    // Exactly two bodies wide: side by side, each touches a wall and the other.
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
                    edge(p(n(-20), -N::ONE), p(n(20), -N::ONE)),
                    edge(p(n(-20), N::ONE), p(n(20), N::ONE)),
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

/// Twelve bodies in the gap fixture's block, each start moved by up to a fifth of a unit along
/// each axis, keyed by `seed`.
pub(crate) fn twelve_jittered(kind: EdgeKind, half: N, seed: u64) -> Level {
    let mut level = twelve_through(kind, half);
    for (i, body) in level.walkers.iter_mut().enumerate() {
        let shift = |axis: u32| {
            (random(seed, 0, u128::try_from(i).expect("small"), axis) - N::ONE / n(2)) * n(2) / n(5)
        };
        body.position = p(body.position.x + shift(0), body.position.y + shift(1));
    }
    level
}

/// Step until every body has arrived, at most `ticks`; return the tick they all had, and the
/// least gap between bodies and from an edge seen on the way.
fn until_arrived(mut level: Level, ticks: usize) -> (Option<usize>, N, N) {
    let (mut closest, mut edge_closest) = (n(1000), n(1000));
    for chunk in 0..ticks / 50 {
        let seen = run(&mut level, 50, false);
        closest = closest.min(seen.closest.0);
        edge_closest = edge_closest.min(seen.edge_closest);
        if misses(&level).iter().all(|&miss| miss <= arrival()) {
            return (Some((chunk + 1) * 50), closest, edge_closest);
        }
    }
    (None, closest, edge_closest)
}

#[test]
fn twelve_bodies_pass_gaps_of_several_widths_from_shifted_starts() {
    // Gaps and shifted starts that jammed for good while bodies held up against one another
    // went first by entity order alone: a body pressed between two that went before it could
    // move neither way. Now the one nearer the place it heads for goes first. The first seed of
    // each gap is an ordinary one.
    for (kind, half, seeds) in [
        (EdgeKind::Wall, N::ONE / n(2), [0, 5, 6]),
        (EdgeKind::Wall, n(5) / n(8), [1, 3, 17]),
        (EdgeKind::Wall, n(7) / n(8), [0, 1, 2]),
        (EdgeKind::Boundary, N::ONE / n(20), [0, 18, 20]),
        (EdgeKind::Boundary, n(3) / n(20), [0, 3, 9]),
    ] {
        for seed in seeds {
            let (arrived, closest, edge_closest) =
                until_arrived(twelve_jittered(kind, half, seed), 2_500);
            let label = format!("{kind:?} gap {:?} seed {seed}", half * n(2));
            assert!(arrived.is_some(), "{label}: not every body got through");
            assert!(closest >= -tolerance(), "{label}: overlap {closest:?}");
            assert!(
                edge_closest >= -tolerance(),
                "{label}: edge {edge_closest:?}"
            );
        }
    }
}

#[test]
fn a_corridor_exactly_two_bodies_wide_is_passed_from_offset_starts_at_different_paces() {
    for three_d in [false, true] {
        for (offset, speeds) in [(0, (2, 2)), (1, (1, 3)), (-2, (3, 1)), (6, (2, 2))] {
            let shift = n(offset) / n(20);
            let (run, level) = both(
                || {
                    level(
                        vec![
                            Walker::to(p(n(-8), shift), pi(8, 0), n(speeds.0)),
                            Walker::to(p(n(8), -shift), pi(-8, 0), n(speeds.1)),
                        ],
                        EdgeKind::Wall,
                        vec![
                            edge(p(n(-20), -N::ONE), p(n(20), -N::ONE)),
                            edge(p(n(-20), N::ONE), p(n(20), N::ONE)),
                        ],
                    )
                },
                400,
            );
            let label = format!("3d {three_d} offset {shift:?} paces {speeds:?}");
            assert!(run.closest.0 >= -tolerance(), "{label}: {:?}", run.closest);
            assert!(run.edge_closest >= -tolerance(), "{label}");
            for miss in misses(&level) {
                assert!(miss <= arrival(), "{label}: ended {miss:?} from its goal");
            }
        }
    }
}

#[test]
fn one_body_passes_a_wall_gap_exactly_its_own_width() {
    for y in [0, 2, -8, 30] {
        let (run, level) = both(
            || {
                let mut body = Walker::to(p(n(-4), n(y) / n(20)), pi(5, 0), n(2));
                body.drive = Drive::Route([pi(2, 0), pi(2, 0), pi(5, 0)], 0, N::ONE);
                level(
                    vec![body],
                    EdgeKind::Wall,
                    vec![
                        edge(p(N::ZERO, n(-20)), p(N::ZERO, -N::ONE / n(2))),
                        edge(p(N::ZERO, N::ONE / n(2)), p(N::ZERO, n(20))),
                    ],
                )
            },
            300,
        );
        assert!(run.edge_closest >= -tolerance(), "start {y}");
        assert!(
            misses(&level)[0] <= arrival(),
            "start {y}: it never got through"
        );
    }
}
