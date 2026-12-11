//! ANIMATION WP8.4: the stance a tick publishes chooses the locomotion set whose gait plays; one
//! gait plays at a time; a change of stance is a change of gait, at the cooked matching phase and
//! inertialised, with the feet both gaits have down held through it.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "short positive tick counts"
)]
use glam::{Mat4, Vec3};
use thrum_animation::{Label, Pose, Support, loop_poses_evaluated};

use crate::activity::{HOLD_TOLERANCE, changes, continuous, shown, written};
use crate::rig::{
    self, CROUCH_IDLE, CROUCH_WALK, DT, IDLE, Route, TROT_LOOP, WALK_LOOP, foot, hold, ramp,
};

const CROUCHED: Label = Label::new("crouched");

fn ticks(seconds: f32) -> u64 {
    (seconds / DT).round() as u64
}

/// Crouched from `from` to `to`.
fn crouched(from: u64, to: u64) -> impl Fn(u64) -> (Option<Label>, Option<Label>, Support) {
    move |tick| {
        (
            None,
            (from..to).contains(&tick).then_some(CROUCHED),
            Support::Ground,
        )
    }
}

/// Stand, walk on, then stop.
fn walk() -> Route {
    Route::new(
        hold(0.5, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (0.4, 0.0)))
            .chain(hold(4.0, 0.4, 0.0))
            .chain(ramp(1.0, (0.4, 0.0), (0.0, 0.0)))
            .chain(hold(2.0, 0.0, 0.0)),
    )
}

#[test]
fn the_stance_chooses_the_set_whose_gait_plays_and_one_gait_plays_on_every_tick() {
    let route = written(&walk(), crouched(0, u64::MAX));
    let mut animator = rig::rig_animator(&route, 1, Mat4::IDENTITY);
    let mut pose = Pose::default();
    let mut walked = false;
    for tick in 0..route.ticks() - 1 {
        let body = animator.at(tick + 1);
        assert_eq!(body.set(), 1, "tick {tick}");
        let playing = body.playing();
        assert!(
            [CROUCH_IDLE, CROUCH_WALK].contains(&playing),
            "tick {tick}: {playing}"
        );
        walked |= playing == CROUCH_WALK;
        let before = loop_poses_evaluated();
        let (_, report) = animator.sample(tick, 0.5, &mut pose);
        assert_eq!(loop_poses_evaluated() - before, 1, "no blend of two gaits");
        assert_eq!(report.locomotion_poses, 1);
    }
    assert!(walked);
    assert_eq!(animator.at(route.ticks()).playing(), CROUCH_IDLE);
}

#[test]
fn a_stance_the_rig_does_not_name_plays_the_default_set() {
    let route = written(&walk(), |_| {
        (None, Some(Label::new("stalking")), Support::Ground)
    });
    let plain = walk();
    let mut a = rig::rig_animator(&route, 2, Mat4::IDENTITY);
    let mut b = rig::rig_animator(&plain, 2, Mat4::IDENTITY);
    for tick in 0..route.ticks() {
        assert_eq!(a.at(tick).set(), 0);
        assert_eq!(a.at(tick).playing(), b.at(tick).playing(), "tick {tick}");
    }
    assert!((0..route.ticks()).any(|t| a.at(t).playing() == WALK_LOOP));
}

#[test]
fn a_change_of_stance_while_travelling_starts_the_other_gait_at_the_matching_phase() {
    let down = ticks(2.5);
    let up = ticks(4.2);
    let route = written(&walk(), crouched(down, up));
    let mut animator = rig::rig_animator(&route, 3, Mat4::IDENTITY);
    let set = rig::rig_locomotion();
    let found = changes(&mut animator, route.ticks());
    let at = |from, to| {
        found
            .iter()
            .find(|c| c.1 == from && c.2 == to)
            .unwrap_or_else(|| panic!("{from} to {to} among {found:?}"))
            .0
    };
    for (k, from, to) in [
        (at(WALK_LOOP, CROUCH_WALK), WALK_LOOP, CROUCH_WALK),
        (at(CROUCH_WALK, WALK_LOOP), CROUCH_WALK, WALK_LOOP),
    ] {
        assert!(
            k == down || k == up,
            "the change is on the stance's tick: {k}"
        );
        // Where the old gait reached at the change, and the phase the cooker matched to it.
        let before = animator.at(k - 1);
        let reached =
            before.phase() + (before.phase() - animator.at(k - 2).phase()).rem_euclid(1.0);
        let wanted = set
            .set()
            .matching_phase(from, to, reached)
            .expect("both travel");
        let phase = animator.at(k).phase();
        let off = (phase - wanted)
            .rem_euclid(1.0)
            .min((wanted - phase).rem_euclid(1.0));
        assert!(
            off < 1e-4,
            "{from} to {to}: phase {phase}, matched {wanted}"
        );
        continuous(&mut animator, k, &format!("{from} to {to}"));
    }
}

#[test]
fn a_change_of_stance_while_standing_goes_to_the_other_sets_idle_inertialised() {
    let route = written(
        &Route::new(hold(4.0, 0.0, 0.0)),
        crouched(ticks(1.0), ticks(2.5)),
    );
    let mut animator = rig::rig_animator(&route, 4, Mat4::IDENTITY);
    let found = changes(&mut animator, route.ticks());
    assert_eq!(
        found.iter().map(|&(k, a, b)| (k, a, b)).collect::<Vec<_>>(),
        vec![
            (ticks(1.0), IDLE, CROUCH_IDLE),
            (ticks(2.5), CROUCH_IDLE, IDLE)
        ]
    );
    for (k, from, to) in found {
        continuous(&mut animator, k, &format!("{from} to {to}"));
    }
}

#[test]
fn a_foot_both_gaits_have_down_at_a_change_of_stance_holds_where_it_stood() {
    for (entity, down) in [(5, ticks(2.5)), (6, ticks(2.63)), (7, ticks(2.81))] {
        let route = written(&walk(), crouched(down, ticks(4.4)));
        let mut animator = rig::rig_animator(&route, entity, Mat4::IDENTITY);
        let set = rig::rig_locomotion();
        let mut pose = Pose::default();
        let mut checked = 0;
        for k in [down, ticks(4.4)] {
            let (from, to) = (animator.at(k - 1).playing(), animator.at(k).playing());
            assert_ne!(from, to, "a change at {k}");
            let before = animator.at(k - 1);
            let held: Vec<Option<Vec3>> = (0..4).map(|leg| before.held(leg).map(|h| h.0)).collect();
            let phase = animator.at(k).phase();
            for (leg, h) in held.iter().enumerate() {
                let Some(position) = *h else { continue };
                if !set.set().contact(to, leg).down(phase) {
                    continue;
                }
                // Held through the change and its decay.
                for tick in k - 1..k + ticks(0.3) {
                    let body = animator.at(tick);
                    let Some((now, _)) = body.held(leg) else {
                        break;
                    };
                    assert!(
                        now.distance(position) < HOLD_TOLERANCE,
                        "leg {leg} at {tick}"
                    );
                    for alpha in [0.0, 0.5] {
                        let (at, _) = animator.sample(tick, alpha, &mut pose);
                        if animator.at(tick + 1).held_before(leg).is_none() {
                            continue;
                        }
                        let error = rig::world(at, &pose, foot(leg)).distance(position);
                        assert!(
                            error < HOLD_TOLERANCE,
                            "entity {entity}, {from} to {to}: leg {leg} at {tick} moved {error} m"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 20, "entity {entity}: {checked}");
    }
}

#[test]
fn a_body_faster_than_its_stances_fastest_band_plays_that_sets_fastest_gait() {
    let fast = Route::new(
        hold(0.3, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (2.5, 0.0)))
            .chain(hold(2.0, 2.5, 0.0)),
    );
    let route = written(&fast, crouched(0, u64::MAX));
    let mut animator = rig::rig_animator(&route, 8, Mat4::IDENTITY);
    assert_eq!(animator.at(route.ticks()).playing(), CROUCH_WALK);
    let mut upright = rig::rig_animator(&fast, 8, Mat4::IDENTITY);
    assert_eq!(upright.at(route.ticks()).playing(), TROT_LOOP);
}

#[test]
fn the_same_motion_and_stance_give_the_same_pose_at_another_draw_cadence() {
    let route = written(&walk(), crouched(ticks(2.0), ticks(5.0)));
    let mut every = rig::rig_animator(&route, 9, Mat4::IDENTITY);
    let mut sparse = rig::rig_animator(&route, 9, Mat4::IDENTITY);
    let mut checked = 0;
    for tick in 0..route.ticks() - 1 {
        for k in 0..4 {
            let alpha = k as f32 / 4.0;
            let a = shown(&mut every, tick, alpha);
            if tick % 5 == 2 && k == 3 {
                assert_eq!(a, shown(&mut sparse, tick, alpha), "tick {tick}");
                checked += 1;
            }
        }
    }
    assert!(checked > 50);
}
