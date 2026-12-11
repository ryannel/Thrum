//! ANIMATION WP8.5: an instance's scale scales its stride and its gaits' bands, and its entity
//! keys a phase offset that keeps two bodies given the same motion out of step.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "short positive tick counts"
)]
use glam::{Mat4, Vec3};
use thrum_animation::{Animator, Pose, Published};

use crate::activity::HOLD_TOLERANCE;
use crate::rig::{
    self, DT, IDLE, IDLE_SECONDS, Route, TROT_LOOP, WALK, WALK_LOOP, foot, hold, ramp,
};

fn ticks(seconds: f32) -> u64 {
    (seconds / DT).round() as u64
}

fn cycle_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(1.0);
    d.min(1.0 - d)
}

/// Every planted foot is drawn where it is held, at every sampled moment.
fn feet_held<F: Fn(u64) -> Published>(animator: &mut Animator<F>, ticks: u64, what: &str) -> usize {
    let mut pose = Pose::default();
    let mut checked = 0;
    for tick in 1..ticks - 1 {
        for alpha in [0.0, 0.5] {
            let (at, _) = animator.sample(tick, alpha, &mut pose);
            let body = animator.at(tick + 1);
            let held: Vec<_> = (0..4).map(|leg| body.held_before(leg)).collect();
            for (leg, h) in held.into_iter().enumerate() {
                let Some((position, _)) = h else { continue };
                let shown = rig::world(at, &pose, foot(leg));
                checked += 1;
                let error = position.distance(shown);
                assert!(
                    error < HOLD_TOLERANCE,
                    "{what}, tick {tick}: leg {leg} moved {error} m"
                );
            }
        }
    }
    checked
}

/// The world position of joint `j` of a body drawn at `base`.
fn world_at(base: Mat4, at: Published, pose: &Pose, j: usize) -> Vec3 {
    at.world(base).transform_point3(pose.model_position(j))
}

#[test]
fn a_scaled_instance_advances_by_distance_over_its_scaled_stride_and_changes_gait_at_scaled_speeds()
{
    let stride = WALK.2 / WALK.1;
    for scale in [0.5, 2.0] {
        let base = Mat4::from_scale(Vec3::splat(scale));
        // A steady walk at the walk's own speed for this scale.
        let speed = stride / WALK.0 * scale;
        let route = Route::new(
            hold(0.3, 0.0, 0.0)
                .chain(ramp(1.0, (0.0, 0.0), (speed, 0.0)))
                .chain(hold(3.0, speed, 0.0)),
        );
        let mut animator = rig::rig_animator(&route, 1, base);
        let tick = ticks(2.5);
        let (a, b) = (animator.at(tick).phase(), animator.at(tick + 1).phase());
        assert_eq!(animator.at(tick + 1).playing(), WALK_LOOP, "scale {scale}");
        let step =
            (route.at[tick as usize + 1].position - route.at[tick as usize].position).length();
        let advance = (b - a).rem_euclid(1.0);
        let wanted = step / (stride * scale);
        assert!(
            (advance - wanted).abs() < 1e-4,
            "scale {scale}: advances {advance}, wanted {wanted}"
        );
        // Planted feet are held where they landed at this scale.
        let mut pose = Pose::default();
        let mut checked = 0;
        for tick in 1..route.ticks() - 1 {
            let (at, _) = animator.sample(tick, 0.5, &mut pose);
            let body = animator.at(tick + 1);
            for leg in 0..4 {
                let Some((position, _)) = body.held_before(leg) else {
                    continue;
                };
                let error = world_at(base, at, &pose, foot(leg)).distance(position);
                assert!(
                    error < HOLD_TOLERANCE * scale.max(1.0),
                    "scale {scale}, tick {tick}: leg {leg} moved {error} m"
                );
                checked += 1;
            }
        }
        assert!(checked > 300, "scale {scale}: {checked}");
        // The walk gives way to the trot at the band's edge times the scale, and not before.
        let set = rig::rig_locomotion();
        let edge = set.set().loops()[WALK_LOOP].band_high * scale;
        for (speed, wanted) in [(edge * 0.95, WALK_LOOP), (edge * 1.2, TROT_LOOP)] {
            let route = Route::new(
                hold(0.3, 0.0, 0.0)
                    .chain(ramp(1.0, (0.0, 0.0), (speed, 0.0)))
                    .chain(hold(2.0, speed, 0.0)),
            );
            let mut animator = rig::rig_animator(&route, 2, base);
            assert_eq!(
                animator.at(route.ticks()).playing(),
                wanted,
                "scale {scale} at {speed} m/s"
            );
        }
    }
}

#[test]
fn two_entities_given_the_same_motion_differ_in_phase_by_their_keyed_offsets() {
    let route = Route::new(
        hold(1.0, 0.0, 0.0)
            .chain(ramp(1.0, (0.0, 0.0), (0.4, 0.0)))
            .chain(hold(2.0, 0.4, 0.0)),
    );
    let offset = |entity| {
        // A body standing from tick 0 shows its idle at its own offset.
        let mut animator = rig::rig_animator(&route, entity, Mat4::IDENTITY);
        let body = animator.at(0);
        assert_eq!(body.playing(), IDLE);
        body.phase()
    };
    let (e1, e2) = (21, 22);
    let (o1, o2) = (offset(e1), offset(e2));
    assert!(cycle_gap(o1, o2) > 0.05, "the offsets differ: {o1} {o2}");
    let mut a = rig::rig_animator(&route, e1, Mat4::IDENTITY);
    let mut b = rig::rig_animator(&route, e2, Mat4::IDENTITY);
    // The idle by game time, and the gait by distance, each differ by the offsets' difference.
    let tick = ticks(0.7);
    let wanted = (tick as f32 * DT / IDLE_SECONDS + o1).rem_euclid(1.0);
    assert!(cycle_gap(a.at(tick).phase(), wanted) < 1e-4);
    let gap = (o2 - o1).rem_euclid(1.0);
    assert!(
        cycle_gap(
            (b.at(tick).phase() - a.at(tick).phase()).rem_euclid(1.0),
            gap
        ) < 1e-4
    );
    let tick = ticks(3.5);
    assert_eq!(a.at(tick).playing(), WALK_LOOP);
    assert_eq!(b.at(tick).playing(), WALK_LOOP);
    assert!(
        cycle_gap(
            (b.at(tick).phase() - a.at(tick).phase()).rem_euclid(1.0),
            gap
        ) < 1e-4,
        "walk phases differ by the offsets' difference"
    );
    // Each still holds its planted feet.
    for (name, animator) in [("first", &mut a), ("second", &mut b)] {
        assert!(feet_held(animator, route.ticks(), name) > 200);
    }
}

#[test]
fn an_entitys_offset_is_the_same_on_a_second_run_and_among_other_instances() {
    let route = Route::new(hold(2.0, 0.0, 0.0));
    let first: Vec<f32> = (100..110)
        .map(|e| rig::rig_animator(&route, e, Mat4::IDENTITY).at(5).phase())
        .collect();
    // A second run, with other instances made and dropped between.
    let mut others: Vec<_> = (0..50)
        .map(|e| rig::rig_animator(&route, 1000 + e, Mat4::IDENTITY))
        .collect();
    for o in &mut others {
        o.at(30);
    }
    others.truncate(7);
    let second: Vec<f32> = (100..110)
        .rev()
        .map(|e| rig::rig_animator(&route, e, Mat4::IDENTITY).at(5).phase())
        .collect();
    let second: Vec<f32> = second.into_iter().rev().collect();
    assert_eq!(first, second);
    assert!(first.windows(2).any(|w| cycle_gap(w[0], w[1]) > 0.05));
}
