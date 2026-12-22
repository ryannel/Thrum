//! ANIMATION WP1.5: a change of gait, a start, a stop and the start of a turn on the spot are
//! inertialised.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "short positive tick counts"
)]
use glam::Vec3;
use thrum_animation::{LONGEST_TRANSITION_SECONDS, Pose, TRANSITION_SECONDS};

use crate::rig::{self, DT, IDLE, Route, TROT_LOOP, TURN_LEFT, WALK_LOOP, hold, ramp};

/// Largest jump of any joint across a change, in metres.
const POSE_TOLERANCE: f32 = 2e-4;
/// Largest change of any joint's velocity across a change, in metres per second. A change made
/// without its rate jumps a foot's velocity by about a metre a second at a trot; what is left is
/// the rate a released foot carries, measured over the last tick.
const RATE_TOLERANCE: f32 = 0.1;
/// Part of a tick each side of the change the rate is measured over.
const RATE_STEP: f32 = 0.05;

fn positions(at: thrum_animation::Published, pose: &Pose) -> Vec<Vec3> {
    (0..pose.model.len())
        .map(|j| rig::world(at, pose, j))
        .collect()
}

fn shown<F: Fn(u64) -> thrum_animation::Published>(
    animator: &mut thrum_animation::Animator<F>,
    tick: u64,
    alpha: f32,
) -> Vec<Vec3> {
    let mut pose = Pose::default();
    let (at, _) = animator.sample(tick, alpha, &mut pose);
    positions(at, &pose)
}

fn largest(a: &[Vec3], b: &[Vec3], scale: f32) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.distance(*y) * scale)
        .fold(0.0, f32::max)
}

#[test]
fn every_change_is_continuous_decays_by_its_end_and_evaluates_one_pose_a_frame() {
    let route = Route::new(
        hold(1.0, 0.0, 0.0)
            .chain(ramp(1.5, (0.0, 0.0), (0.5, 0.0)))
            .chain(hold(1.0, 0.5, 0.0))
            .chain(ramp(1.0, (0.5, 0.0), (1.4, 0.0)))
            .chain(hold(1.0, 1.4, 0.0))
            .chain(ramp(2.0, (1.4, 0.0), (0.0, 0.0)))
            .chain(hold(1.0, 0.0, 0.0))
            .chain(hold(2.0, 0.0, 0.9)),
    );
    let mut animator = rig::animator(&route, 21);
    let mut changes = Vec::new();
    for tick in 1..route.ticks() {
        let before = animator.at(tick - 1).playing();
        let after = animator.at(tick).playing();
        if before != after {
            changes.push((tick, before, after));
        }
    }
    let kinds: Vec<(usize, usize)> = changes.iter().map(|&(_, a, b)| (a, b)).collect();
    for wanted in [
        (IDLE, WALK_LOOP),
        (WALK_LOOP, TROT_LOOP),
        (TROT_LOOP, WALK_LOOP),
        (WALK_LOOP, IDLE),
        (IDLE, TURN_LEFT),
    ] {
        assert!(kinds.contains(&wanted), "{wanted:?} not among {kinds:?}");
    }
    let mut pose = Pose::default();
    let rate = |a: &[Vec3], b: &[Vec3]| -> Vec<Vec3> {
        a.iter()
            .zip(b)
            .map(|(x, y)| (*y - *x) / (RATE_STEP * DT))
            .collect()
    };
    for &(k, from, to) in &changes {
        // The interval ending at the change shows the old loop; the next starts the new one.
        let early = shown(&mut animator, k - 1, 1.0 - RATE_STEP);
        let end = shown(&mut animator, k - 1, 1.0);
        let start = shown(&mut animator, k, 0.0);
        let late = shown(&mut animator, k, RATE_STEP);
        let jump = largest(&end, &start, 1.0);
        assert!(
            jump < POSE_TOLERANCE,
            "{from} to {to} at {k}: pose jumps {jump} m"
        );
        let change = largest(&rate(&early, &end), &rate(&start, &late), 1.0);
        assert!(
            change < RATE_TOLERANCE,
            "{from} to {to} at {k}: joint velocity changes {change} m/s"
        );
        // Through the transition one locomotion pose is evaluated for each drawn frame, and
        // the difference has decayed to nothing by its end.
        let seconds = animator.at(k).change_seconds().expect("a change decays");
        assert!(
            (TRANSITION_SECONDS..=LONGEST_TRANSITION_SECONDS).contains(&seconds),
            "a change takes {seconds} s"
        );
        let end_tick = k + (seconds / DT).ceil() as u64;
        for tick in k..end_tick + 2 {
            let body = animator.at(tick + 1);
            let remaining = body.remaining_change(0.5);
            if tick >= end_tick {
                assert_eq!(remaining, 0.0, "{from} to {to}: left at tick {tick}");
            }
            for alpha in [0.1, 0.6] {
                let before = thrum_animation::loop_poses_evaluated();
                let (_, report) = animator.sample(tick, alpha, &mut pose);
                assert_eq!(thrum_animation::loop_poses_evaluated() - before, 1);
                assert_eq!(report.locomotion_poses, 1);
            }
        }
    }
}

#[test]
fn a_change_records_a_difference_that_was_not_already_there() {
    // A walk-to-trot change shows a real difference, which decays; it is not a cross-fade.
    let route = Route::new(
        hold(1.0, 0.5, 0.0)
            .chain(ramp(1.0, (0.5, 0.0), (1.4, 0.0)))
            .chain(hold(1.0, 1.4, 0.0)),
    );
    let mut animator = rig::animator(&route, 1);
    let k = (1..route.ticks())
        .find(|&t| animator.at(t).playing() == TROT_LOOP)
        .expect("trots");
    let first = animator.at(k + 1).remaining_change(0.0);
    // A carried rate may first carry the difference further; it then decays to nothing.
    let late = animator
        .at(k + 1 + (0.8 * TRANSITION_SECONDS / DT) as u64)
        .remaining_change(0.0);
    assert!(
        first > 1e-3,
        "a change from walk to trot has a difference: {first}"
    );
    assert!(late < 0.5 * first, "it decays: {first} then {late}");
}

#[test]
fn a_standing_body_steps_off_rather_than_skimming_its_first_foot() {
    let route = Route::new(hold(1.0, 0.0, 0.0).chain(hold(2.0, 0.5, 0.0)));
    let mut stepped = 0;
    // Each body starts its walk at its own phase; most find a foot partway through its swing.
    for entity in 1..12 {
        let mut animator = rig::animator(&route, entity);
        let start = (1..route.ticks())
            .find(|&t| animator.at(t).playing() == WALK_LOOP)
            .expect("the body walks");
        let mut pose = Pose::default();
        for leg in 0..4 {
            if animator.at(start).held(leg).is_some() {
                continue;
            }
            let (mut top, mut air) = (0.0_f32, 0);
            let mut tick = start;
            while animator.at(tick).held(leg).is_none() {
                let (at, _) = animator.sample(tick - 1, 1.0, &mut pose);
                top = top.max(rig::world(at, &pose, rig::foot(leg)).y);
                (tick, air) = (tick + 1, air + 1);
            }
            let (at, _) = animator.sample(tick, 1.0, &mut pose);
            let ground = rig::world(at, &pose, rig::foot(leg)).y;
            // A foot due down within a few ticks has no time for a step.
            if air > 12 {
                stepped += 1;
                assert!(
                    top - ground > 0.02,
                    "entity {entity} leg {leg} rises {}",
                    top - ground
                );
            }
        }
    }
    assert!(stepped > 4, "only {stepped} first steps seen");
}
