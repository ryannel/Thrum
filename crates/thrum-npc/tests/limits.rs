//! Pace and priority are part of a character's limits.

use thrum_core::profile::Number as N;
use thrum_npc::{Limits, Mover, Pace, SteeringWant, Want};
use thrum_sim3d::Vector3 as V;

use crate::{
    support::{dt, n},
    world::{Drive, Level, Walker, both, length, misses, pi, tolerance},
};

const TROT: Pace = Pace::new(2_000);

fn paced() -> Limits {
    Limits::new(n(2), n(8), N::ONE / n(2), dt())
        .and_then(|limits| limits.with_pace(TROT, n(4)))
        .and_then(|limits| limits.with_pace(Pace::RUN, n(6)))
        .expect("paced limits")
}

/// Arrive from rest at a far place at a pace, moving by the limited velocity each tick; return
/// the fastest speed reached.
fn arrive_at(limits: Limits, want: SteeringWant) -> N {
    let mut me = Mover::default();
    let mut fastest = N::ZERO;
    for _ in 0..200 {
        let (wanted, at) = want.wanted(me, limits, dt());
        let velocity = at.apply(me.velocity, wanted);
        fastest = fastest.max(velocity.length());
        me.velocity = velocity;
        me.position = me.position + velocity * dt();
    }
    fastest
}

fn far() -> Want {
    Want::Arrive {
        target: V::new(n(1_000), N::ZERO, N::ZERO),
        deceleration: n(4),
    }
}

#[test]
fn arrive_at_each_pace_reaches_that_pace_and_never_exceeds_it() {
    for (pace, speed) in [(Pace::WALK, 2), (TROT, 4), (Pace::RUN, 6)] {
        let fastest = arrive_at(paced(), SteeringWant::at(far(), pace));
        assert!(fastest <= n(speed), "{pace:?} reached {fastest:?}");
        assert!(
            fastest >= n(speed) - N::ONE / n(1_000),
            "{pace:?} only reached {fastest:?}"
        );
    }
}

#[test]
fn a_want_with_no_pace_is_at_the_walk_and_flee_evade_and_pursue_at_the_run() {
    let limits = paced();
    let me = Mover::default();
    let other = Mover {
        position: V::new(n(10), N::ZERO, N::ZERO),
        velocity: V::ZERO,
    };
    assert_eq!(SteeringWant::new(far()).pace(), Pace::WALK);
    assert_eq!(
        SteeringWant::new(Want::Seek(other.position)).pace(),
        Pace::WALK
    );
    for want in [
        Want::Flee(other.position),
        Want::Evade {
            threat: other,
            horizon: N::ONE,
        },
        Want::Pursue {
            quarry: other,
            horizon: N::ONE,
        },
    ] {
        let want = SteeringWant::new(want);
        assert_eq!(want.pace(), Pace::RUN);
        let (velocity, at) = want.wanted(me, limits, dt());
        assert_eq!(at.speed(), n(6));
        assert!((velocity.length() - n(6)).abs() <= N::ONE / n(100_000));
    }
    let fastest = arrive_at(limits, SteeringWant::new(far()));
    assert!(
        fastest <= n(2) && fastest >= n(2) - N::ONE / n(1_000),
        "{fastest:?}"
    );
}

#[test]
fn a_want_at_a_pace_the_limits_lack_moves_at_the_nearest_slower_one() {
    let walk_and_run = Limits::new(n(2), n(8), N::ONE / n(2), dt())
        .and_then(|limits| limits.with_pace(Pace::RUN, n(6)))
        .expect("limits");
    assert_eq!(walk_and_run.held_pace(TROT), Pace::WALK);
    assert_eq!(walk_and_run.pace_speed(TROT), n(2));
    let gallop = Pace::new(4_000);
    assert_eq!(paced().held_pace(gallop), Pace::RUN);
    assert_eq!(paced().held_pace(Pace::new(2_500)), TROT);
    let fastest = arrive_at(walk_and_run, SteeringWant::at(far(), TROT));
    assert!(
        fastest <= n(2) && fastest >= n(2) - N::ONE / n(1_000),
        "{fastest:?}"
    );
    // With no run held, a flee moves at the walk.
    let walk = Limits::new(n(2), n(8), N::ONE / n(2), dt()).expect("limits");
    let (velocity, _) = SteeringWant::new(Want::Flee(V::new(n(1), N::ZERO, N::ZERO))).wanted(
        Mover::default(),
        walk,
        dt(),
    );
    assert!((velocity.length() - n(2)).abs() <= N::ONE / n(100_000));
}

#[test]
fn paces_whose_speeds_fall_as_they_rise_are_refused() {
    let limits = Limits::new(n(4), n(8), N::ONE / n(2), dt()).expect("limits");
    assert!(limits.with_pace(Pace::RUN, n(3)).is_err());
    assert!(limits.with_pace(Pace::new(500), n(5)).is_err());
    assert!(limits.with_pace(TROT, -N::ONE).is_err());
}

fn head_on(priorities: [u8; 2], three_d: bool) -> Level {
    let mut bodies = [
        Walker::to(pi(-6, 0), pi(6, 0), n(2)),
        Walker::to(pi(6, 0), pi(-6, 0), n(2)),
    ];
    for (body, priority) in bodies.iter_mut().zip(priorities) {
        body.limits = body.limits.with_priority(priority);
    }
    Level::new(bodies.to_vec(), three_d)
}

#[test]
fn of_two_meeting_head_on_the_higher_priority_is_given_exactly_what_steering_wanted() {
    for three_d in [false, true] {
        for priorities in [[3, 1], [0, 2]] {
            let (run, level) = both(|| head_on(priorities, three_d), 300);
            let high = usize::from(priorities[1] > priorities[0]);
            let low = 1 - high;
            assert_eq!(run.exact[high], 300, "the higher priority was turned");
            assert!(run.exact[low] < 300, "the lower priority never turned");
            assert!(run.closest.0 >= -tolerance(), "overlap {:?}", run.closest);
            for miss in misses(&level) {
                assert!(
                    miss <= N::ONE / n(20),
                    "a body ended {miss:?} from its goal"
                );
            }
            // The higher walks its straight line.
            assert!(run.places.iter().all(|tick| tick[high].y == N::ZERO));
            let _ = length;
        }
    }
}

#[test]
fn with_equal_priorities_the_result_is_the_one_with_none_said() {
    for three_d in [false, true] {
        let (said, _) = both(|| head_on([4, 4], three_d), 300);
        let (none, _) = both(|| head_on([0, 0], three_d), 300);
        assert_eq!(said.bits, none.bits);
    }
    let _ = Drive::Fixed;
}
