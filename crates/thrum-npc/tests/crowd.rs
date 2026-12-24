//! People on open ground, without a level: they pass, make room, queue and stop as people do.

use thrum_core::profile::Number;
use thrum_npc::{Crowd, Held, Moved, Obstacle, Share, Stance, Walker};
use thrum_sim3d::Vector3;

const fn f(value: f32) -> Number {
    Number::literal(value)
}

fn v(x: f32, z: f32) -> Vector3 {
    Vector3::new(f(x), Number::ZERO, f(z))
}

fn person(at: Vector3, goal: Vector3) -> Walker {
    Walker {
        at,
        velocity: Vector3::ZERO,
        facing: v(1.0, 0.0),
        turns: Number::ZERO,
        wants: Vector3::ZERO,
        looks: Vector3::ZERO,
        goal,
        radius: f(0.245),
        girth: f(0.35),
        room: f(0.15),
        height: f(1.8),
        stance: if at == goal {
            Stance::Standing
        } else {
            Stance::Walking
        },
        haste: Number::ZERO,
        through: Vector3::ZERO,
    }
}

/// Step people towards their goals and take in what each step says, as a game's step does.
fn step(
    crowd: &mut Crowd,
    people: &mut [Walker],
    obstacles: &[Obstacle],
    share: Share,
) -> Vec<Moved> {
    for one in people.iter_mut() {
        let to = one.goal - one.at;
        let left = to.length();
        if left < f(0.1) {
            one.stance = Stance::Standing;
        }
        one.wants = if one.stance == Stance::Standing {
            Vector3::ZERO
        } else {
            to * (f(1.4).min(left * f(2.0)) / left)
        };
    }
    let mut out = Vec::new();
    let dt = Number::ONE / Number::from_i32(60);
    crowd.look(people, obstacles, dt);
    crowd.step(people, obstacles, [dt, f(0.125)], |_| share, &mut out);
    for (one, moved) in people.iter_mut().zip(&out) {
        one.velocity = (moved.to - one.at) * Number::from_i32(60);
        one.at = moved.to;
        one.facing = moved.facing;
        one.turns = moved.turns;
        one.stance = match (one.stance, moved.held) {
            (Stance::Standing, _) | (_, Held::Arrived) => Stance::Standing,
            (_, Held::Shut(queue)) => Stance::Waiting(queue),
            _ => Stance::Walking,
        };
    }
    out
}

/// The nearest that any two of them are.
fn nearest(people: &[Walker]) -> Number {
    let mut least = f(100.0);
    for (index, one) in people.iter().enumerate() {
        for other in &people[index + 1..] {
            least = least.min((one.at - other.at).length());
        }
    }
    least
}

#[test]
fn two_who_meet_head_on_pass_on_the_right_without_touching() {
    let mut people = [
        person(v(-4.0, 0.0), v(4.0, 0.0)),
        person(v(4.0, 0.0), v(-4.0, 0.0)),
    ];
    let mut crowd = Crowd::default();
    let mut least = f(100.0);
    for _ in 0..480 {
        step(&mut crowd, &mut people, &[], Share::Steers(1));
        least = least.min(nearest(&people));
        // Facing down x, the right is towards z.
        if people[0].at.x.abs() < f(0.2) {
            assert!(people[0].at.z > people[1].at.z, "{people:?}");
        }
    }
    assert!(least > f(0.49), "{least:?}");
    assert!(people.iter().all(|one| one.stance == Stance::Standing));
}

#[test]
fn sixty_who_cross_a_circle_come_through_and_never_stand_in_each_other() {
    let mut people: Vec<_> = (0..60)
        .map(|i| {
            let turn = Number::from_i32(i) / Number::from_i32(60);
            let out = thrum_core::profile::rotate_vector(
                turn,
                thrum_core::profile::Vector {
                    x: f(9.0),
                    y: Number::ZERO,
                },
            );
            let at = Vector3::new(out.x, Number::ZERO, out.y);
            person(at, at * f(-1.0))
        })
        .collect();
    let mut crowd = Crowd::default();
    let mut least = f(100.0);
    for _ in 0..1_800 {
        step(&mut crowd, &mut people, &[], Share::Steers(1));
        least = least.min(nearest(&people));
    }
    assert!(least > f(0.4), "{least:?}");
    let there = |one: &&Walker| (one.at - one.goal).length() < f(1.0);
    assert_eq!(people.iter().filter(there).count(), 60);
}

/// Whoever is stopped by those who have arrived has arrived too, so forty who are sent to one spot
/// stand round it.
#[test]
fn forty_sent_to_one_spot_stand_round_it() {
    let goal = v(0.0, 0.0);
    let mut people: Vec<_> = (0..40)
        .map(|i| person(v((i % 8) as f32 - 12.0, (i / 8) as f32 * 0.8 - 2.0), goal))
        .collect();
    let mut crowd = Crowd::default();
    for _ in 0..1_500 {
        step(&mut crowd, &mut people, &[], Share::Steers(1));
    }
    let standing = people.iter().filter(|one| one.stance == Stance::Standing);
    assert_eq!(standing.count(), 40);
    assert!(nearest(&people) > f(0.45), "{:?}", nearest(&people));
    let far = people.iter().map(|one| one.at.length());
    let far = far.fold(Number::ZERO, Number::max);
    assert!(far < f(3.5), "{far:?}");
}

/// A queue stands behind what does not give and counts its way back from it. People who hold up only
/// one another are let go.
#[test]
fn a_queue_waits_and_goes_on_when_the_way_is_free() {
    let goal = v(20.0, 0.0);
    let mut people: Vec<_> = (0..6)
        .map(|i| person(v(i as f32 * -0.8, 0.0), goal))
        .collect();
    let block = Obstacle {
        at: v(3.0, 0.0),
        velocity: Vector3::ZERO,
        along: v(1.0, 0.0),
        half: [Number::ZERO; 2],
        radius: f(0.35),
        height: f(1.8),
    };
    let mut crowd = Crowd::default();
    for _ in 0..300 {
        step(&mut crowd, &mut people, &[block], Share::Steers(1));
    }
    let queue: Vec<_> = people.iter().map(|one| one.stance).collect();
    let behind: Vec<_> = (1..=6).map(Stance::Waiting).collect();
    assert_eq!(queue, behind);
    let stood = people.clone();
    for _ in 0..60 {
        step(&mut crowd, &mut people, &[block], Share::Steers(1));
    }
    for (one, was) in people.iter().zip(&stood) {
        assert!((one.at - was.at).length() < f(0.05), "{one:?}");
    }
    for _ in 0..360 {
        step(&mut crowd, &mut people, &[], Share::Steers(1));
    }
    assert!(people.iter().all(|one| one.at.x > f(3.0)), "{people:?}");

    // Three who wait for each other, though nothing holds them.
    let ring = |i: f32| v(i, 0.0);
    let mut stuck: Vec<_> = [0.0, 0.5, 1.0].map(ring).map(|at| person(at, goal)).into();
    for one in &mut stuck {
        one.stance = Stance::Waiting(1);
    }
    for _ in 0..120 {
        step(&mut crowd, &mut stuck, &[], Share::Steers(1));
    }
    assert!(stuck.iter().all(|one| one.stance == Stance::Walking));
}

/// Somebody who stands in the way steps out of it and lets another past.
#[test]
fn one_who_stands_makes_room() {
    let mut people = [
        person(v(0.0, 0.05), v(0.0, 0.05)),
        person(v(-3.0, 0.0), v(3.0, 0.0)),
    ];
    let mut crowd = Crowd::default();
    let mut least = f(100.0);
    for _ in 0..360 {
        step(&mut crowd, &mut people, &[], Share::Steers(1));
        least = least.min(nearest(&people));
    }
    assert_eq!(people[1].stance, Stance::Standing);
    assert!(least > f(0.48), "{least:?}");
}

/// The order people are listed in shows in nothing.
#[test]
fn the_order_of_the_list_changes_nothing() {
    let mut people: Vec<_> = (0..30)
        .map(|i| {
            let at = v((i % 6) as f32 * 0.7, (i / 6) as f32 * 0.7);
            person(at, v(4.0 - (i % 6) as f32, 3.0 - (i / 6) as f32))
        })
        .collect();
    let mut turned: Vec<_> = people.iter().rev().copied().collect();
    let (mut crowd, mut other) = (Crowd::default(), Crowd::default());
    // Sums taken in another order differ in their last bits, and a crowd makes much of little.
    for _ in 0..20 {
        step(&mut crowd, &mut people, &[], Share::Steers(1));
        step(&mut other, &mut turned, &[], Share::Steers(1));
    }
    for (one, same) in people.iter().zip(turned.iter().rev()) {
        assert!((one.at - same.at).length() < f(0.001), "{one:?} {same:?}");
    }
}

/// Whoever glides goes on as he went and turns on as he did when he last steered.
#[test]
fn one_who_glides_goes_on_as_he_did() {
    let mut people = [person(v(0.0, 0.0), v(9.0, 0.0))];
    people[0].velocity = v(0.0, 1.2);
    let mut crowd = Crowd::default();
    let steers = step(&mut crowd, &mut people, &[], Share::Steers(4));
    assert!(steers[0].facing.z > Number::ZERO && steers[0].turns != Number::ZERO);
    let out = step(&mut crowd, &mut people, &[], Share::Glides);
    let apart = (out[0].velocity - steers[0].velocity).length();
    assert!(apart < f(0.001) && out[0].turns == steers[0].turns);
    assert!(out[0].facing.z > steers[0].facing.z);
    let rests = step(&mut crowd, &mut people, &[], Share::Rests);
    assert_eq!(rests[0].to, people[0].at);
}
