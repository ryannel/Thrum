//! Local avoidance on two to four bodies, in a 2D level and on the ground of a 3D level.

use thrum_core::profile::Number as N;

use crate::{
    support::n,
    world::{Level, Walker, both, misses, pi, tolerance},
};

const TICKS: usize = 400;

/// Every body reached its goal, none came nearer than the sum of radii, none was given more than
/// its speed, and one worker and many agreed.
fn passes(name: &str, make: impl Fn(bool) -> Level) -> Vec<crate::world::Run> {
    [false, true]
        .into_iter()
        .map(|three_d| {
            let (run, level) = both(|| make(three_d), TICKS);
            let label = format!("{name} ({})", if three_d { "3D" } else { "2D" });
            assert!(
                run.closest.0 >= -tolerance(),
                "{label}: bodies {} and {} overlapped by {:?} at tick {}",
                run.closest.2,
                run.closest.3,
                -run.closest.0,
                run.closest.1
            );
            assert!(
                run.over_speed <= N::ZERO,
                "{label}: an answer exceeded its speed"
            );
            for (i, miss) in misses(&level).into_iter().enumerate() {
                assert!(
                    miss <= N::ONE / n(20),
                    "{label}: body {i} ended {miss:?} from its goal"
                );
            }
            assert!(run.work[0] > 0, "{label}: the bodies never read each other");
            run
        })
        .collect()
}

#[test]
fn two_meeting_head_on_pass() {
    passes("head on", |three_d| {
        Level::new(
            vec![
                Walker::to(pi(-6, 0), pi(6, 0), n(2)),
                Walker::to(pi(6, 0), pi(-6, 0), n(2)),
            ],
            three_d,
        )
    });
}

#[test]
fn two_meeting_exactly_head_on_turn_to_the_same_sides_on_every_run() {
    for run in passes("exactly head on", |three_d| {
        Level::new(
            vec![
                Walker::to(pi(-6, 0), pi(6, 0), n(2)),
                Walker::to(pi(6, 0), pi(-6, 0), n(2)),
            ],
            three_d,
        )
    }) {
        // The first body walks toward +x, so its right is -y; the second walks toward -x, so its
        // right is +y. Each turns to its own right, the first in entity order to the -y side.
        let first = run
            .places
            .iter()
            .map(|tick| tick[0].y)
            .fold(N::ZERO, N::min);
        let second = run
            .places
            .iter()
            .map(|tick| tick[1].y)
            .fold(N::ZERO, N::max);
        assert!(
            first < N::ZERO && second > N::ZERO,
            "sides {first:?} {second:?}"
        );
        assert!(
            run.places
                .iter()
                .all(|tick| tick[0].y <= N::ZERO && tick[1].y >= N::ZERO),
            "a body crossed to the other side"
        );
        // The whole run is a mirror image: each body's place is the other's turned half a turn.
        for tick in &run.places {
            assert_eq!(tick[0].x, -tick[1].x);
            assert_eq!(tick[0].y, -tick[1].y);
        }
    }
    // And the same bits on every run.
    let make = || {
        Level::new(
            vec![
                Walker::to(pi(-6, 0), pi(6, 0), n(2)),
                Walker::to(pi(6, 0), pi(-6, 0), n(2)),
            ],
            false,
        )
    };
    let (first, _) = both(make, TICKS);
    let (second, _) = both(make, TICKS);
    assert_eq!(first.bits, second.bits);
}

#[test]
fn two_crossing_at_right_angles_pass() {
    passes("crossing", |three_d| {
        Level::new(
            vec![
                Walker::to(pi(-6, 0), pi(6, 0), n(2)),
                Walker::to(pi(0, -6), pi(0, 6), n(2)),
            ],
            three_d,
        )
    });
}

#[test]
fn a_faster_body_overtakes_a_slower_one_going_the_same_way() {
    let runs = passes("overtaking", |three_d| {
        Level::new(
            vec![
                Walker::to(pi(-4, 0), pi(30, 0), N::ONE),
                Walker::to(pi(-8, 0), pi(26, 0), n(3)),
            ],
            three_d,
        )
    });
    for run in runs {
        // The faster starts behind and ends ahead.
        let last = run.places.last().expect("ticks");
        assert!(last[1].x < last[0].x, "the faster never passed: {last:?}");
        let passed = run.places.iter().any(|tick| tick[1].x > tick[0].x);
        assert!(passed, "the faster never got ahead");
    }
}

#[test]
fn a_body_passes_one_that_stands_still_which_is_not_moved() {
    for run in passes("standing", |three_d| {
        Level::new(
            vec![
                Walker::to(pi(-6, 0), pi(6, 0), n(2)),
                Walker::fixed(pi(0, 0), pi(0, 0)),
                Walker::to(pi(-6, 3), pi(6, 3), n(2)),
            ],
            three_d,
        )
    }) {
        assert!(
            run.places.iter().all(|tick| tick[1] == pi(0, 0)),
            "the standing body was moved"
        );
        assert_eq!(
            run.exact[1], TICKS,
            "the standing body was not given its own want"
        );
    }
}

#[test]
fn a_body_passes_one_on_another_layer_that_runs_no_avoidance() {
    for run in passes("other layer", |three_d| {
        let mut walker = Walker::fixed(pi(0, -6), pi(0, 1));
        walker.layer = 1;
        Level::new(
            vec![Walker::to(pi(-6, 0), pi(6, 0), N::ONE), walker],
            three_d,
        )
    }) {
        // The walker keeps its own line and pace, exactly.
        let mut place = pi(0, -6);
        for tick in &run.places {
            place = crate::world::p(place.x, place.y + N::ONE * crate::support::dt());
            assert_eq!(tick[1], place, "the walker was moved by its neighbour");
        }
    }
}

#[test]
fn a_body_alone_gets_exactly_what_steering_wanted() {
    let (run, _) = both(
        || {
            Level::new(
                vec![
                    Walker::to(pi(-30, 0), pi(-20, 0), n(2)),
                    Walker::to(pi(30, 0), pi(20, 3), n(2)),
                ],
                true,
            )
        },
        100,
    );
    assert_eq!(run.alone, vec![100, 100]);
    assert_eq!(run.exact, vec![100, 100]);
}

#[test]
fn four_bodies_crossing_through_one_point_pass() {
    passes("four", |three_d| {
        Level::new(
            vec![
                Walker::to(pi(-6, 0), pi(6, 0), n(2)),
                Walker::to(pi(6, 0), pi(-6, 0), n(2)),
                Walker::to(pi(0, -6), pi(0, 6), n(2)),
                Walker::to(pi(0, 6), pi(0, -6), n(2)),
            ],
            three_d,
        )
    });
}
