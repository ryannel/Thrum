//! ANIMATION WP8.3: an activity the world publishes plays the clip the rig maps it to in place of
//! the gait while the body stands, as a loop, once and followed by a loop, or once and giving way
//! to the idle; each change is inertialised; feet the clip has down stay where they stood and
//! meet the ground; the look turns over the clip; a held body and one in the air advance no gait.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "short positive tick counts"
)]
use std::sync::Arc;

use glam::{Mat4, Vec3};
use thrum_animation::{
    Animator, LONGEST_TRANSITION_SECONDS, Label, Pose, Published, Support, TRANSITION_SECONDS,
    loop_poses_evaluated,
};

use crate::ground::{Terrain, on, up_of};
use crate::rig::{
    self, DRINK, DRINK_SECONDS, DT, GET_UP, GET_UP_SECONDS, IDLE, LIE_DOWN, LIE_DOWN_SECONDS,
    LYING, LYING_SECONDS, Route, WALK_LOOP, foot, hold, ramp,
};

/// Largest jump of any joint across a change, in metres.
pub(crate) const POSE_TOLERANCE: f32 = 2e-4;
/// Largest change of any joint's velocity across a change, in metres per second.
pub(crate) const RATE_TOLERANCE: f32 = 0.1;
/// Part of a tick each side of a change the rate is measured over.
const RATE_STEP: f32 = 0.05;
/// A foot the clip has down is drawn within this distance of where it stood, in metres.
pub(crate) const HOLD_TOLERANCE: f32 = 1e-3;
/// A held sole lies within this height of the ground under it, in metres: the clips find
/// contact within 5 mm of a foot's lowest height.
const SOLE_TOLERANCE: f32 = 6e-3;

pub(crate) const DRINKING: Label = Label::new("drink");
const LYING_DOWN: Label = Label::new("lie-down");
const GETTING_UP: Label = Label::new("get-up");

/// `route` with what a rule wrote on each tick: an activity, a stance and a support.
pub(crate) fn written(
    route: &Route,
    rule: impl Fn(u64) -> (Option<Label>, Option<Label>, Support),
) -> Route {
    Route {
        at: route
            .at
            .iter()
            .enumerate()
            .map(|(tick, p)| {
                let (activity, stance, support) = rule(tick as u64);
                p.doing(activity).in_stance(stance).supported(support)
            })
            .collect(),
    }
}

/// An activity from tick `from` to tick `to`, on the ground.
fn between(
    activity: Label,
    from: u64,
    to: u64,
) -> impl Fn(u64) -> (Option<Label>, Option<Label>, Support) {
    move |tick| {
        (
            (from..to).contains(&tick).then_some(activity),
            None,
            Support::Ground,
        )
    }
}

fn ticks(seconds: f32) -> u64 {
    (seconds / DT).round() as u64
}

/// The first tick at which a clip of `seconds` started at `start` has reached its end.
fn end_of(start: u64, seconds: f32) -> u64 {
    start + ((seconds / DT - 1e-3).ceil() as u64)
}

pub(crate) fn positions(at: Published, pose: &Pose) -> Vec<Vec3> {
    (0..pose.model.len())
        .map(|j| rig::world(at, pose, j))
        .collect()
}

pub(crate) fn shown<F: Fn(u64) -> Published>(
    animator: &mut Animator<F>,
    tick: u64,
    alpha: f32,
) -> Vec<Vec3> {
    let mut pose = Pose::default();
    let (at, _) = animator.sample(tick, alpha, &mut pose);
    positions(at, &pose)
}

fn largest(a: &[Vec3], b: &[Vec3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.distance(*y))
        .fold(0.0, f32::max)
}

/// Every change of what plays in `animator` over `ticks`: the tick it took effect, from and to.
pub(crate) fn changes<F: Fn(u64) -> Published>(
    animator: &mut Animator<F>,
    ticks: u64,
) -> Vec<(u64, usize, usize)> {
    let mut out = Vec::new();
    for tick in 1..ticks {
        let before = animator.at(tick - 1).playing();
        let after = animator.at(tick).playing();
        if before != after {
            out.push((tick, before, after));
        }
    }
    out
}

/// The pose and its rate are continuous across the change at tick `k`, one locomotion pose is
/// evaluated for each sample through it, and its difference has decayed by its end.
pub(crate) fn continuous<F: Fn(u64) -> Published>(animator: &mut Animator<F>, k: u64, what: &str) {
    let rate = |a: &[Vec3], b: &[Vec3]| -> Vec<Vec3> {
        a.iter()
            .zip(b)
            .map(|(x, y)| (*y - *x) / (RATE_STEP * DT))
            .collect()
    };
    let early = shown(animator, k - 1, 1.0 - RATE_STEP);
    let end = shown(animator, k - 1, 1.0);
    let start = shown(animator, k, 0.0);
    let late = shown(animator, k, RATE_STEP);
    let jump = largest(&end, &start);
    assert!(jump < POSE_TOLERANCE, "{what} at {k}: pose jumps {jump} m");
    let change = largest(&rate(&early, &end), &rate(&start, &late));
    assert!(
        change < RATE_TOLERANCE,
        "{what} at {k}: joint velocity changes {change} m/s"
    );
    let mut pose = Pose::default();
    let seconds = animator.at(k).change_seconds().expect("a change decays");
    assert!(
        (TRANSITION_SECONDS..=LONGEST_TRANSITION_SECONDS).contains(&seconds),
        "a change takes {seconds} s"
    );
    let end_tick = k + (seconds / DT).ceil() as u64;
    for tick in k..end_tick + 2 {
        // Bring the body to the tick first: a change measures what it records then.
        let remaining = animator.at(tick + 1).remaining_change(0.5);
        if tick >= end_tick {
            assert_eq!(remaining, 0.0, "{what}");
        }
        for alpha in [0.1, 0.6] {
            let before = loop_poses_evaluated();
            let (_, report) = animator.sample(tick, alpha, &mut pose);
            assert_eq!(
                loop_poses_evaluated() - before,
                1,
                "{what}: one clip's pose"
            );
            assert_eq!(report.locomotion_poses, 1);
        }
    }
}

fn standing(seconds: f32) -> Route {
    Route::new(hold(seconds, 0.0, 0.0))
}

#[test]
fn a_standing_body_plays_its_activitys_clip_by_game_time_from_the_tick_it_took_the_gaits_place() {
    let from = ticks(1.0) + 7;
    let route = written(&standing(6.0), between(DRINKING, from, ticks(5.0)));
    let mut animator = rig::rig_animator(&route, 3, Mat4::IDENTITY);
    assert_eq!(animator.at(from - 1).playing(), IDLE);
    for tick in from..ticks(5.0) {
        let body = animator.at(tick);
        assert_eq!(body.playing(), DRINK, "tick {tick}");
        assert_eq!(body.activity(), Some(0));
        let wanted = ((tick - from) as f32 * DT / DRINK_SECONDS).rem_euclid(1.0);
        let phase = body.phase();
        assert!(
            (phase - wanted).abs() < 1e-4,
            "tick {tick}: phase {phase}, wanted {wanted}"
        );
    }
    assert_eq!(animator.at(ticks(5.0)).playing(), IDLE, "back to the idle");
}

#[test]
fn a_clip_played_once_is_followed_by_its_loop_from_the_tick_it_ends() {
    let from = ticks(0.5);
    let route = written(&standing(8.0), between(LYING_DOWN, from, ticks(8.0)));
    let mut animator = rig::rig_animator(&route, 4, Mat4::IDENTITY);
    let end = end_of(from, LIE_DOWN_SECONDS);
    for tick in from..end {
        let body = animator.at(tick);
        assert_eq!(body.playing(), LIE_DOWN, "tick {tick}");
        let wanted = ((tick - from) as f32 * DT / LIE_DOWN_SECONDS).min(1.0);
        assert!((body.phase() - wanted).abs() < 1e-4, "tick {tick}");
    }
    for tick in end..ticks(7.0) {
        let body = animator.at(tick);
        assert_eq!(body.playing(), LYING, "tick {tick}");
        let wanted = ((tick - end) as f32 * DT / LYING_SECONDS).rem_euclid(1.0);
        assert!((body.phase() - wanted).abs() < 1e-4, "tick {tick}");
    }
}

#[test]
fn a_clip_played_once_with_none_to_follow_gives_way_to_the_idle() {
    let from = ticks(0.5);
    // The rule still writes getting up after the clip has ended.
    let route = written(&standing(5.0), between(GETTING_UP, from, ticks(5.0)));
    let mut animator = rig::rig_animator(&route, 5, Mat4::IDENTITY);
    let end = end_of(from, GET_UP_SECONDS);
    assert_eq!(animator.at(end - 1).playing(), GET_UP);
    for tick in end..ticks(5.0) {
        let body = animator.at(tick);
        assert_eq!(body.playing(), IDLE, "tick {tick}");
        assert_eq!(body.activity(), None);
    }
}

#[test]
fn each_change_into_between_and_out_of_activities_is_inertialised() {
    // Drink, then lie down (followed by lying), get up, and back to the idle.
    let marks = [ticks(0.8), ticks(3.0), ticks(6.5), ticks(9.0)];
    let rule = move |tick| {
        let activity = if tick < marks[0] {
            None
        } else if tick < marks[1] {
            Some(DRINKING)
        } else if tick < marks[2] {
            Some(LYING_DOWN)
        } else if tick < marks[3] {
            Some(GETTING_UP)
        } else {
            None
        };
        (activity, None, Support::Ground)
    };
    let route = written(&standing(10.5), rule);
    let mut animator = rig::rig_animator(&route, 6, Mat4::IDENTITY);
    let found = changes(&mut animator, route.ticks());
    let kinds: Vec<(usize, usize)> = found.iter().map(|&(_, a, b)| (a, b)).collect();
    assert_eq!(
        kinds,
        vec![
            (IDLE, DRINK),
            (DRINK, LIE_DOWN),
            (LIE_DOWN, LYING),
            (LYING, GET_UP),
            (GET_UP, IDLE),
        ],
        "every change, in order"
    );
    for (k, from, to) in found {
        continuous(&mut animator, k, &format!("{from} to {to}"));
    }
}

#[test]
fn an_activity_given_while_travelling_starts_from_its_beginning_when_the_body_stands() {
    let route = Route::new(
        ramp(0.5, (0.0, 0.0), (0.5, 0.0))
            .chain(hold(1.5, 0.5, 0.0))
            .chain(ramp(1.0, (0.5, 0.0), (0.0, 0.0)))
            .chain(hold(3.0, 0.0, 0.0)),
    );
    let route = written(&route, between(DRINKING, ticks(0.8), route.ticks() + 1));
    let mut animator = rig::rig_animator(&route, 7, Mat4::IDENTITY);
    let mut started = None;
    for tick in ticks(0.8)..route.ticks() {
        let body = animator.at(tick);
        if body.playing() == DRINK {
            started.get_or_insert((tick, body.phase()));
        } else {
            assert!(started.is_none(), "tick {tick}: drinking stopped");
            assert_ne!(body.playing(), DRINK);
        }
    }
    let (tick, phase) = started.expect("drinks once it stands");
    assert!(tick > ticks(2.0), "plays its gait until it stands: {tick}");
    assert_eq!(phase, 0.0, "the clip starts from its beginning");
}

#[test]
fn a_body_that_starts_to_travel_or_turn_during_an_activity_plays_its_gait_from_that_tick() {
    for (name, motion) in [("travel", (0.5, 0.0)), ("turn", (0.0, 0.9))] {
        let controls = || {
            hold(1.5, 0.0, 0.0)
                .chain(ramp(0.5, (0.0, 0.0), motion))
                .chain(hold(1.0, motion.0, motion.1))
        };
        let plain = Route::new(controls());
        let route = written(&plain, between(DRINKING, ticks(0.3), plain.ticks() + 1));
        let mut gait = rig::rig_animator(&plain, 8, Mat4::IDENTITY);
        let mut doing = rig::rig_animator(&route, 8, Mat4::IDENTITY);
        let left = (1..plain.ticks())
            .find(|&t| gait.at(t).playing() != IDLE)
            .expect("the gait starts");
        assert_eq!(doing.at(left - 1).playing(), DRINK, "{name}");
        assert_eq!(
            doing.at(left).playing(),
            gait.at(left).playing(),
            "{name}: the gait plays from the tick it starts"
        );
    }
}

/// Every foot the clip has down is drawn where it stood, from `from` to `to`.
fn feet_stay<F: Fn(u64) -> Published>(animator: &mut Animator<F>, from: u64, to: u64) -> usize {
    let mut pose = Pose::default();
    let mut checked = 0;
    for tick in from..to {
        let held: Vec<_> = (0..4).map(|leg| animator.at(tick).held(leg)).collect();
        for alpha in [0.0, 0.5] {
            let (at, _) = animator.sample(tick, alpha, &mut pose);
            for (leg, h) in held.iter().enumerate() {
                let Some((position, _)) = *h else { continue };
                let error = rig::world(at, &pose, foot(leg)).distance(position);
                assert!(
                    error < HOLD_TOLERANCE,
                    "tick {tick} alpha {alpha}: leg {leg} moved {error} m"
                );
                checked += 1;
            }
        }
    }
    checked
}

#[test]
fn a_foot_the_activitys_clip_has_down_holds_where_it_stood() {
    let route = written(&standing(6.0), between(LYING_DOWN, ticks(0.5), ticks(6.0)));
    let mut animator = rig::rig_animator(&route, 9, Mat4::IDENTITY);
    let stood: Vec<_> = (0..4)
        .map(|leg| animator.at(ticks(0.5)).held(leg).expect("down").0)
        .collect();
    for tick in ticks(0.5)..ticks(6.0) {
        for (leg, first) in stood.iter().enumerate() {
            let (now, _) = animator.at(tick).held(leg).expect("still down");
            assert!(
                now.distance(*first) < HOLD_TOLERANCE,
                "tick {tick}: leg {leg} held {} m from where it stood",
                now.distance(*first)
            );
        }
    }
    let checked = feet_stay(&mut animator, ticks(0.5), ticks(6.0));
    assert!(checked > 1000, "{checked}");
    let route = written(&standing(4.0), between(DRINKING, ticks(0.5), ticks(4.0)));
    let mut animator = rig::rig_animator(&route, 10, Mat4::IDENTITY);
    assert!(feet_stay(&mut animator, ticks(0.5), ticks(4.0)) > 500);
}

#[test]
fn over_a_slope_a_lying_bodys_held_soles_lie_on_the_ground() {
    let terrain = Terrain::Slope(0.2);
    let route = on(&standing(6.0), terrain);
    let route = written(&route, between(LYING_DOWN, ticks(0.5), ticks(6.0)));
    let mut animator = rig::rig_animator(&route, 11, Mat4::IDENTITY).on_ground(Arc::new(terrain));
    let mut checked = 0;
    for tick in ticks(0.5)..ticks(6.0) {
        let body = animator.at(tick);
        for leg in 0..4 {
            let Some((position, rotation)) = body.held(leg) else {
                continue;
            };
            let sole = position - up_of(rotation) * rig::SOLE;
            let above = sole.y - terrain.at(sole.x, sole.z).height;
            assert!(
                (-2e-3..SOLE_TOLERANCE).contains(&above),
                "tick {tick}: leg {leg}'s sole {above} m above the slope"
            );
            checked += 1;
        }
    }
    assert!(checked > 1000, "{checked}");
    assert!(feet_stay(&mut animator, ticks(0.5), ticks(6.0)) > 1000);
}

#[test]
fn a_look_target_turns_the_look_chain_over_the_activitys_pose() {
    let plain = written(&standing(4.0), between(DRINKING, ticks(0.2), ticks(4.0)));
    let target = Vec3::new(1.0, 0.6, -3.0);
    let watching = Route {
        at: plain
            .at
            .iter()
            .map(|p| p.looking_at(Some(target)))
            .collect(),
    };
    let mut a = rig::rig_animator(&plain, 12, Mat4::IDENTITY);
    let mut b = rig::rig_animator(&watching, 12, Mat4::IDENTITY);
    let tick = ticks(3.0);
    assert_eq!(b.at(tick).playing(), DRINK);
    let (mut pa, mut pb) = (Pose::default(), Pose::default());
    let (at, _) = a.sample(tick, 0.5, &mut pa);
    b.sample(tick, 0.5, &mut pb);
    // The head turns towards the target, to the body's left, and nothing below the chain moves.
    let head = rig::HEAD as usize;
    let towards = |pose: &Pose| {
        let d = target - rig::world(at, pose, head);
        let facing = (rig::world(at, pose, head) - rig::world(at, pose, rig::NECK as usize))
            .with_y(0.0)
            .normalize();
        facing.angle_between(d.with_y(0.0).normalize())
    };
    assert!(
        towards(&pb) + 0.2 < towards(&pa),
        "turned towards it: {} against {}",
        towards(&pb),
        towards(&pa)
    );
    for j in [0, 1, 2, foot(0), foot(1), foot(2), foot(3)] {
        let moved = rig::world(at, &pa, j).distance(rig::world(at, &pb, j));
        assert!(moved < 1e-5, "joint {j} moved {moved} m");
    }
}

#[test]
fn a_held_body_and_one_in_the_air_play_their_activity_or_idle_and_advance_no_gait() {
    let moving = Route::new(hold(0.5, 0.0, 0.0).chain(hold(3.0, 0.8, 0.3)));
    for support in [Support::Held, Support::Air] {
        for activity in [None, Some(DRINKING)] {
            let route = written(&moving, move |_| (activity, None, support));
            let mut animator = rig::rig_animator(&route, 13, Mat4::IDENTITY);
            let wanted = if activity.is_some() { DRINK } else { IDLE };
            for tick in 0..route.ticks() {
                let body = animator.at(tick);
                assert_eq!(
                    body.playing(),
                    wanted,
                    "{support:?} {activity:?} tick {tick}"
                );
            }
            let mut pose = Pose::default();
            animator.sample(ticks(2.0), 0.3, &mut pose);
            assert!(pose.model.iter().all(Mat4::is_finite));
        }
    }
    // Back on the ground it travels again.
    let route = written(&moving, |tick| {
        (
            None,
            None,
            if tick < ticks(2.0) {
                Support::Held
            } else {
                Support::Ground
            },
        )
    });
    let mut animator = rig::rig_animator(&route, 13, Mat4::IDENTITY);
    assert_eq!(animator.at(ticks(1.9)).playing(), IDLE);
    assert_ne!(animator.at(ticks(2.5)).playing(), IDLE);
}

#[test]
fn a_held_pause_advances_no_clip_and_posing_leaves_the_committed_transform() {
    let route = written(&standing(4.0), between(LYING_DOWN, ticks(0.5), ticks(4.0)));
    let mut animator = rig::rig_animator(&route, 14, Mat4::IDENTITY);
    let tick = ticks(1.0);
    let first = shown(&mut animator, tick, 0.4);
    let phase = animator.at(tick + 1).phase();
    for _ in 0..5 {
        assert_eq!(shown(&mut animator, tick, 0.4), first, "a paused tick");
        assert_eq!(animator.at(tick + 1).phase(), phase);
    }
    let source = route.source();
    for t in [ticks(0.2), ticks(1.3), ticks(3.0)] {
        let mut pose = Pose::default();
        animator.sample(t, 0.0, &mut pose);
        assert_eq!(animator.at(t + 1).committed(), source(t + 1));
        assert_eq!(
            animator.at(t + 1).presented(1.0).position,
            source(t + 1).position
        );
    }
}

#[test]
fn the_same_motion_and_activity_give_the_same_pose_at_another_draw_cadence() {
    let route = Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(0.5, (0.0, 0.0), (0.5, 0.0)))
            .chain(hold(1.0, 0.5, 0.0))
            .chain(ramp(0.5, (0.5, 0.0), (0.0, 0.0)))
            .chain(hold(5.0, 0.0, 0.0)),
    );
    let route = written(&route, |tick| {
        let activity = match tick {
            t if t < ticks(1.0) => None,
            t if t < ticks(5.0) => Some(LYING_DOWN),
            _ => Some(GETTING_UP),
        };
        (activity, None, Support::Ground)
    });
    let mut every = rig::rig_animator(&route, 15, Mat4::IDENTITY);
    let mut sparse = rig::rig_animator(&route, 15, Mat4::IDENTITY);
    let mut checked = 0;
    for tick in 0..route.ticks() - 1 {
        for k in 0..3 {
            let alpha = k as f32 / 3.0;
            let a = shown(&mut every, tick, alpha);
            if tick % 7 == 3 && k == 1 {
                assert_eq!(a, shown(&mut sparse, tick, alpha), "tick {tick}");
                checked += 1;
            }
        }
    }
    assert!(checked > 20);
    // It walks, then lies down, then gets up.
    let played: Vec<usize> = changes(&mut every, route.ticks())
        .into_iter()
        .map(|(_, _, to)| to)
        .collect();
    assert!(played.contains(&WALK_LOOP) && played.contains(&LIE_DOWN) && played.contains(&GET_UP));
}

/// The share of a whole-body change's movement a change may show by [`EARLY_SECONDS`] after it.
/// A change decayed over 0.3 s from rest shows about half; one carrying its weight far less.
const EARLY_SHARE: f32 = 0.35;
/// How soon after a change [`EARLY_SHARE`] is measured, in seconds.
const EARLY_SECONDS: f32 = 0.15;
/// A change moving some joint further than this, in metres, is a whole-body change.
const WHOLE_BODY: f32 = 0.4;
/// The fastest a whole-body change may move any joint, per metre of its movement, in metres per
/// second: a change decayed over 0.3 s from rest peaks near seven.
const FASTEST_PER_METRE: f32 = 4.5;

/// For each change in `animator` over `ticks`: how far its joints move over it, the share of that
/// shown [`EARLY_SECONDS`] after it, the fastest any joint moves through it, and its seconds.
fn weights<F: Fn(u64) -> Published>(
    animator: &mut Animator<F>,
    ticks: u64,
) -> Vec<(usize, usize, f32, f32, f32, f32)> {
    let mut out = Vec::new();
    for (k, from, to) in changes(animator, ticks) {
        let seconds = animator.at(k).change_seconds().expect("a change decays");
        let start = shown(animator, k, 0.0);
        let settled = shown(animator, k + (seconds / DT).ceil() as u64, 0.0);
        let moved = largest(&start, &settled);
        let early = shown(animator, k + (EARLY_SECONDS / DT) as u64, 0.0);
        let share = largest(&start, &early) / moved.max(1e-6);
        let mut fastest = 0.0_f32;
        let mut last = start;
        let steps = 4;
        for i in 1..=(seconds / DT).ceil() as u64 * steps {
            let at = shown(animator, k + i / steps, (i % steps) as f32 / steps as f32);
            fastest = fastest.max(largest(&last, &at) / (DT / steps as f32));
            last = at;
        }
        out.push((from, to, moved, share, fastest, seconds));
    }
    out
}

#[test]
fn a_whole_body_change_carries_its_weight() {
    // How long a change takes follows the largest joint rotation it records, the shortest time
    // for a small change and the longest for a whole-body one.
    assert_eq!(thrum_animation::transition_seconds(0.0), TRANSITION_SECONDS);
    assert_eq!(
        thrum_animation::transition_seconds(thrum_animation::SMALL_CHANGE),
        TRANSITION_SECONDS
    );
    assert_eq!(
        thrum_animation::transition_seconds(thrum_animation::LARGE_CHANGE),
        LONGEST_TRANSITION_SECONDS
    );
    assert_eq!(
        thrum_animation::transition_seconds(3.0),
        LONGEST_TRANSITION_SECONDS
    );
    let mut last = 0.0;
    for i in 0..=40 {
        let seconds = thrum_animation::transition_seconds(i as f32 * 0.05);
        assert!(seconds >= last, "longer for a larger change");
        last = seconds;
    }
    // Out of an activity, from one to another, out of the idle into one, a stance changed while
    // standing, and the body made to walk off in the middle of a loop: every change whose joints
    // move a long way shows little of its movement in its first 0.15 s and moves no joint
    // quickly for the distance it covers.
    let drink = written(&standing(10.5), {
        let marks = [ticks(0.8), ticks(3.0), ticks(6.5), ticks(9.0)];
        move |tick| {
            let activity = match tick {
                t if t < marks[0] => None,
                t if t < marks[1] => Some(DRINKING),
                t if t < marks[2] => Some(LYING_DOWN),
                t if t < marks[3] => Some(GETTING_UP),
                _ => None,
            };
            (activity, None, Support::Ground)
        }
    });
    let walk_off = Route::new(hold(3.0, 0.0, 0.0).chain(ramp(1.0, (0.0, 0.0), (0.6, 0.0))));
    let walk_off = written(&walk_off, between(DRINKING, ticks(0.5), ticks(4.0)));
    let crouch = written(&Route::new(hold(4.0, 0.0, 0.0)), |tick| {
        (
            None,
            (ticks(1.0)..ticks(2.5))
                .contains(&tick)
                .then_some(Label::new("crouched")),
            Support::Ground,
        )
    });
    let mut whole = 0;
    for (name, route, entity) in [
        ("activities", &drink, 6),
        ("walk off", &walk_off, 7),
        ("stance", &crouch, 8),
    ] {
        let mut animator = rig::rig_animator(route, entity, Mat4::IDENTITY);
        for (from, to, moved, share, fastest, seconds) in weights(&mut animator, route.ticks()) {
            eprintln!(
                "{name}: {from} to {to} moves {moved:.3} m over {seconds:.2} s, \
                 {share:.2} of it by {EARLY_SECONDS} s, fastest {fastest:.2} m/s"
            );
            if moved > WHOLE_BODY {
                whole += 1;
                assert!(
                    share <= EARLY_SHARE,
                    "{name}: {from} to {to} shows {share} of {moved} m by {EARLY_SECONDS} s"
                );
                assert!(
                    fastest <= FASTEST_PER_METRE * moved,
                    "{name}: {from} to {to} moves a joint at {fastest} m/s over {moved} m"
                );
            }
        }
    }
    assert!(whole >= 3, "the scenarios hold whole-body changes: {whole}");
}
