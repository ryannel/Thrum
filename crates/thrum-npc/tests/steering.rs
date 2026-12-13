//! Each term does what its name says on one to three bodies, within the speed, acceleration and
//! turn-rate limits on every tick.

use thrum_core::profile::Number as N;
use thrum_npc::{
    Band, Mover, Region, Weighted, altitude_band, arrive, combine, flee, follow_leader, keep_apart,
    keep_together, match_heading, seek, stay_inside, wander,
};
use thrum_sim3d::{FixedLevel, Heightfield, PieceBuilder, Vector3 as V};

use crate::support::{Body, dt, n, v};

fn distance(a: V, b: V) -> N {
    (a - b).length()
}

#[test]
fn seek_closes_on_its_target() {
    let target = v(12, 0, 5);
    let mut body = Body::new(V::ZERO, v(0, 0, -2));
    let start = distance(body.mover.position, target);
    let mut last = start;
    let mut ticks = 0;
    while last > N::ONE / n(2) {
        body.step(seek(body.mover.position, target, body.limits.speed()));
        let now = distance(body.mover.position, target);
        // Once turned toward it, every tick closes.
        assert!(
            ticks < 6 || now < last,
            "tick {ticks}: {now:?} after {last:?}"
        );
        last = now;
        ticks += 1;
        assert!(ticks < 60, "still {last:?} away");
    }
    assert!(start > n(12));
}

#[test]
fn arrive_stops_at_its_target_without_passing_it() {
    let target = v(9, 0, 0);
    let mut body = Body::new(V::ZERO, V::ZERO);
    // Braking a little softer than the limits allow leaves the limiter nothing to cut.
    let deceleration = n(7);
    for tick in 0..80 {
        let wanted = arrive(
            body.mover.position,
            target,
            body.limits.speed(),
            deceleration,
            dt(),
        );
        body.step(wanted);
        assert!(
            body.mover.position.x <= target.x + N::ONE / n(4096),
            "passed the target at tick {tick}: {:?}",
            body.mover.position
        );
    }
    assert!(distance(body.mover.position, target) <= N::ONE / n(1024));
    assert!(body.mover.velocity.length() <= N::ONE / n(1024));
}

/// Arrive under every limit, the turn limit included, from starts that move across the line to
/// the target, sit on it moving, move away from it, or rest short of it, braking softer than,
/// just under and exactly at the acceleration limit: each settles on the target within thirty
/// seconds and stays there, and one resting on the line to it never passes it.
#[test]
fn arrive_settles_from_any_start_under_the_turn_limit() {
    let target = v(9, 0, 0);
    let starts = [
        (v(0, 0, 0), v(0, 0, 0)),
        (v(-21, 0, 0), v(0, 0, 0)),
        (v(8, 0, 0), v(0, 0, 0)),
        (v(7, 0, 0), v(0, 0, 4)),
        (v(0, 0, 0), v(0, 0, 2)),
        (v(0, 0, 0), v(0, 0, -3)),
        (v(9, 0, 0), v(0, 0, 3)),
        (v(9, 0, 0), v(4, 0, 0)),
        (v(5, 0, 0), v(-4, 0, 0)),
        (v(6, 2, 3), v(1, -3, 2)),
    ];
    let limit = n(8);
    for deceleration in [n(4), n(7), limit - N::ONE / n(100), limit] {
        for (start, velocity) in starts {
            let resting_on_line = velocity == V::ZERO && start.y == N::ZERO && start.z == N::ZERO;
            let mut body = Body::new(start, velocity);
            let mut settled = None;
            for tick in 0..600 {
                let wanted = arrive(
                    body.mover.position,
                    target,
                    body.limits.speed(),
                    deceleration,
                    dt(),
                );
                body.step(wanted);
                let close = distance(body.mover.position, target) <= N::ONE / n(1024)
                    && body.mover.velocity.length() <= N::ONE / n(1024);
                match (settled, close) {
                    (None, true) => settled = Some(tick),
                    (Some(at), false) => panic!(
                        "deceleration {deceleration:?} from {start:?} moving {velocity:?}: \
                         settled at tick {at}, left at {tick}: {:?} moving {:?}",
                        body.mover.position, body.mover.velocity
                    ),
                    _ => {}
                }
                if resting_on_line {
                    assert!(
                        body.mover.position.x <= target.x + N::ONE / n(4096),
                        "deceleration {deceleration:?} from {start:?}: passed at tick {tick}"
                    );
                }
            }
            assert!(
                settled.is_some_and(|at| at < 300),
                "deceleration {deceleration:?} from {start:?} moving {velocity:?}: settled at \
                 {settled:?}, ends {:?} away moving {:?}",
                distance(body.mover.position, target),
                body.mover.velocity.length()
            );
        }
    }
}

#[test]
fn flee_opens_the_distance() {
    let threat = v(1, 0, 1);
    let mut body = Body::new(v(2, 0, 3), v(-1, 0, 0));
    let mut last = distance(body.mover.position, threat);
    for tick in 0..30 {
        body.step(flee(body.mover.position, threat, body.limits.speed()));
        let now = distance(body.mover.position, threat);
        assert!(
            tick < 3 || now > last,
            "tick {tick}: {now:?} after {last:?}"
        );
        last = now;
    }
    assert!(last > n(8));
}

fn wandered(seed: u64, entity: u128) -> Vec<V> {
    let mut body = Body::new(V::ZERO, v(1, 0, 0));
    (0..40)
        .map(|tick| {
            let wanted = wander(
                seed,
                tick,
                entity,
                body.mover.velocity,
                body.limits.speed(),
                N::ONE / n(4),
            );
            body.step(wanted);
            body.mover.position
        })
        .collect()
}

#[test]
fn wander_replays_from_its_seed_and_differs_between_entities() {
    let first = wandered(7, 30);
    assert_eq!(first, wandered(7, 30), "the same seed and entity replay");
    assert_ne!(first, wandered(7, 31), "another entity wanders its own way");
    assert_ne!(first, wandered(8, 30), "another seed wanders its own way");
    let turns = first
        .windows(3)
        .filter(|w| {
            let a = w[1] - w[0];
            let b = w[2] - w[1];
            a.x * b.z - a.z * b.x != N::ZERO
        })
        .count();
    assert!(turns > 30, "the path turns on {turns} ticks");
}

/// A body heading along +z with two neighbours placed by the test.
fn turned_by(term: impl Fn(&Body, [Mover; 2]) -> V, neighbours: [Mover; 2]) -> V {
    let mut body = Body::new(V::ZERO, v(0, 0, 2));
    for _ in 0..10 {
        let ahead = V::AXES[2] * body.limits.speed() / n(2);
        body.step(combine(&[
            Weighted {
                weight: N::ONE,
                velocity: ahead,
            },
            Weighted {
                weight: n(2),
                velocity: term(&body, neighbours),
            },
        ]));
    }
    body.mover.velocity
}

fn still(x: i32, z: i32) -> Mover {
    Mover {
        position: v(x, 0, z),
        velocity: V::ZERO,
    }
}

#[test]
fn keep_apart_turns_away_from_close_neighbours() {
    let velocity = turned_by(
        |body, near| {
            keep_apart(
                body.mover.position,
                near.map(|m| m.position + V::AXES[2] * body.mover.position.z),
                n(3),
                body.limits.speed(),
            )
        },
        [still(1, 0), still(2, 1)],
    );
    assert!(velocity.x < -N::ONE / n(2), "turned to {velocity:?}");
    let alone = keep_apart(V::ZERO, [v(5, 0, 0), v(0, 0, -6)], n(3), n(4));
    assert_eq!(alone, V::ZERO, "neighbours beyond the radius push nothing");
}

#[test]
fn match_heading_turns_toward_the_neighbours_heading() {
    let moving = |x| Mover {
        position: v(x, 0, 0),
        velocity: v(3, 0, 0),
    };
    let velocity = turned_by(
        |_, near| match_heading(near.map(|m| m.velocity)),
        [moving(-2), moving(2)],
    );
    assert!(velocity.x > N::ONE, "turned to {velocity:?}");
}

#[test]
fn keep_together_turns_toward_the_neighbours_centre() {
    let velocity = turned_by(
        |body, near| {
            keep_together(
                body.mover.position,
                near.map(|m| m.position + V::AXES[2] * body.mover.position.z),
                n(4),
                body.limits.speed(),
            )
        },
        [still(-8, 0), still(-6, 2)],
    );
    assert!(velocity.x < -N::ONE, "turned to {velocity:?}");
}

#[test]
fn follow_a_leader_trails_it() {
    let behind = n(2);
    let mut leader = Mover {
        position: v(4, 0, 0),
        velocity: v(2, 0, 0),
    };
    let mut body = Body::new(v(-3, 0, 3), V::ZERO);
    for _ in 0..120 {
        let wanted = follow_leader(body.mover, leader, behind, body.limits.speed(), n(7), dt());
        body.step(wanted);
        leader.position = leader.position + leader.velocity * dt();
    }
    let gap = leader.position - body.mover.position;
    assert!(gap.x > N::ZERO, "the follower is behind the leader");
    assert!(
        (gap.length() - behind).abs() <= N::ONE / n(4),
        "trails at {gap:?}"
    );
    assert!((body.mover.velocity - leader.velocity).length() <= N::ONE / n(8));
}

#[test]
fn a_body_stays_inside_its_region() {
    let region = Region {
        low: v(-5, 0, -5),
        high: v(5, 0, 5),
    };
    let mut body = Body::new(V::ZERO, v(3, 0, 1));
    for tick in 0..300 {
        let ahead = wander(
            3,
            tick,
            1,
            body.mover.velocity,
            body.limits.speed(),
            N::ONE / n(8),
        );
        let wanted = combine(&[
            Weighted {
                weight: N::ONE,
                velocity: ahead,
            },
            Weighted {
                weight: n(3),
                velocity: stay_inside(body.mover.position, region, n(3), body.limits.speed()),
            },
        ]);
        body.step(wanted);
        let p = body.mover.position;
        assert!(
            p.x >= region.low.x
                && p.x <= region.high.x
                && p.z >= region.low.z
                && p.z <= region.high.z,
            "left the region at tick {tick}: {p:?}"
        );
        assert_eq!(p.y, N::ZERO, "an unlimited axis is left alone");
    }
    let near_face = stay_inside(v(4, 0, 0), region, n(3), n(4));
    assert!(near_face.x < N::ZERO && near_face.z == N::ZERO);
}

#[test]
fn a_flyer_stays_in_its_altitude_band_above_a_heightfield() {
    // A ridge across x = 16 rising four units above the plain.
    let heights = (0..17 * 3)
        .map(|i| {
            let x = i % 17;
            n(match x {
                7 | 9 => 2,
                8 => 4,
                _ => 0,
            })
        })
        .collect();
    let terrain = Heightfield::new(17, 3, n(2), v(0, 0, -2), heights).expect("ridge");
    let level = FixedLevel::assemble(&[PieceBuilder::default()
        .heightfield(0, terrain)
        .expect("ridge piece")]);
    let ground = |x: N, z: N| {
        level
            .ground_height(x, z, 1)
            .expect("inside the domain")
            .unwrap_or(N::ZERO)
    };
    let band = Band {
        floor: n(3),
        ceiling: n(7),
    };
    let mut body = Body::new(v(1, 5, 0), v(2, 0, 0));
    let mut over_ridge = 0;
    for tick in 0..140 {
        let p = body.mover.position;
        // The highest of the ground below and the ground a second ahead.
        let ahead = p + body.mover.velocity;
        let height = ground(p.x, p.z).max(ground(ahead.x.min(n(31)), ahead.z));
        let wanted = combine(&[
            Weighted {
                weight: N::ONE,
                velocity: v(2, 0, 0),
            },
            Weighted {
                weight: N::ONE,
                velocity: altitude_band(p, height, band, body.limits.speed()),
            },
        ]);
        body.step(wanted);
        let p = body.mover.position;
        if p.x >= n(31) {
            break;
        }
        let below = ground(p.x, p.z);
        assert!(
            p.y - below >= band.floor && p.y - below <= band.ceiling,
            "left the band at tick {tick}: {p:?} over {below:?}"
        );
        over_ridge += usize::from(below > n(2));
    }
    assert!(over_ridge > 0, "the flyer crossed the ridge");
    let below = altitude_band(v(0, 1, 0), N::ZERO, band, n(4));
    let above = altitude_band(v(0, 9, 0), N::ZERO, band, n(4));
    assert_eq!((below.y, above.y), (n(4), -n(4)));
}

/// Twenty thousand keyed random cases of limits, a previous velocity within them and a wanted
/// velocity up to fifteen times the speed in any direction: the limited velocity keeps the speed,
/// change and turn limits, and the turn limit binds in many of them.
#[test]
fn the_limits_hold_for_any_previous_and_wanted_velocity() {
    use thrum_core::profile::folded_random;
    use thrum_npc::Limits;
    let draw = |case: u64, stream: u32| folded_random(0x4c49_4d54, case, 0, stream) - N::ONE / n(2);
    let mut turn_bound = 0;
    for case in 0..20_000_u64 {
        let speed = (draw(case, 0) + N::ONE) * n(8);
        let acceleration = (draw(case, 1) + N::ONE) * n(20);
        let turn = (draw(case, 2) + N::ONE) * n(2);
        let limits = Limits::new(speed, acceleration, turn, dt()).expect("limits");
        let direction = |first: u32| {
            V::new(
                draw(case, first),
                draw(case, first + 1),
                draw(case, first + 2),
            )
        };
        let mut previous = direction(3) * (speed * n(2));
        if previous.length() > speed {
            previous = previous * (speed / previous.length() * (N::ONE - N::ONE / n(1000)));
        }
        if case % 7 == 0 {
            previous = V::ZERO;
        }
        let wanted = direction(6) * (speed * n(30));
        let used = limits.apply(previous, wanted);
        assert!(used.length() <= limits.speed(), "case {case}: speed");
        assert!(
            (used - previous).length() <= limits.change(),
            "case {case}: change"
        );
        let (from, to) = (previous.length(), used.length());
        if let (Some(cosine), true) = (limits.turn_cosine(), from > N::ZERO && to > N::ZERO) {
            let along = (previous / from).dot(used / to);
            assert!(
                along >= cosine - N::ONE / n(100_000),
                "case {case}: turned {along:?} past {cosine:?}"
            );
            if (previous / from).dot(wanted / wanted.length()) < cosine {
                turn_bound += 1;
            }
        }
    }
    assert!(
        turn_bound > 1_000,
        "the turn limit bound in {turn_bound} cases"
    );
}

#[test]
fn each_limit_binds_and_holds() {
    let mut body = Body::new(V::ZERO, v(3, 0, 0));
    // Wanted to the side at twice the top speed: the turn binds, and the body keeps only the part
    // of the wanted velocity along its turned heading.
    let used = body.step(v(0, 0, 8));
    let cosine = body.limits.turn_cosine().expect("a turn limit");
    let along = (used / used.length()).dot(v(1, 0, 0));
    assert!(along < N::ONE && along >= cosine - N::ONE / n(100_000));
    assert!(used.z > N::ZERO, "turned toward the wanted side");
    // Wanted straight back: no part of it lies along a heading the turn allows, so the body
    // brakes on its line by the change limit rather than swinging round at speed.
    let mut body = Body::new(V::ZERO, v(3, 0, 0));
    let used = body.step(v(-8, 0, 0));
    assert_eq!((used.y, used.z), (N::ZERO, N::ZERO), "braked on its line");
    assert!((used.x - (n(3) - body.limits.change())).abs() <= N::ONE / n(10_000));
    let mut ticks = 1;
    while body.mover.velocity.x > N::ZERO {
        body.step(v(-8, 0, 0));
        ticks += 1;
        assert!(ticks < 10, "still moving ahead");
    }
    // From rest it may set off any way, so it reverses.
    body.step(v(-8, 0, 0));
    assert!(
        body.mover.velocity.x < N::ZERO,
        "set off back the way it wanted"
    );
    // Wanted far ahead from rest: the change binds before the speed.
    let mut body = Body::new(V::ZERO, V::ZERO);
    let used = body.step(v(40, 0, 0));
    assert!((used.length() - body.limits.change()).abs() <= N::ONE / n(10_000));
    for _ in 0..20 {
        body.step(v(40, 0, 0));
    }
    assert!((body.mover.velocity.length() - body.limits.speed()).abs() <= N::ONE / n(10_000));
}
