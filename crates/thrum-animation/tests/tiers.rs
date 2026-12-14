//! Compare reduced-rate and unposed playback against the full body.
use crate::rig::{self, DT};
use glam::{Mat4, Vec3};
use thrum_animation::{
    Body, Label, MidPose, Playback, Pose, Published, Tier, loop_poses_evaluated,
};

#[test]
fn richest_visible_request_including_mirror_and_shadow_only() {
    use Tier::{Far, Mid, Near};
    let mut views = [Far; 3];
    for (sizes, expected) in [
        ([12., 64., 200.], Near),
        ([0., 115., 0.], Mid),
        ([0., 0., 110.], Mid),
        ([0., 0., 12.], Far),
    ] {
        for (old, size) in views.iter_mut().zip(sizes) {
            *old = old.select(size);
        }
        assert_eq!(views.into_iter().max(), Some(expected));
    }
    for (tier, edge) in [(Far, 96.), (Mid, 96.), (Mid, 160.), (Near, 160.)] {
        assert_eq!(tier.select(edge - 1.).select(edge + 1.), tier);
    }
}

#[test]
fn no_joint_work_even_across_changes() {
    let rig = rig::rig_locomotion();
    let mut at = Published::new(Vec3::ZERO, 0.);
    let mut near = Body::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
    let mut count = loop_poses_evaluated();
    let mut far = Playback::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
    let mut speeds = vec![];
    for &index in rig.set().travel() {
        let gait = &rig.set().loops()[index];
        speeds.extend([gait.band_low, gait.own_speed(), gait.band_high]);
    }
    let mut seen = vec![false; rig.set().loops().len()];
    let travel = speeds.into_iter().map(|speed| (speed, 0., None, None));
    for (speed, turn, stance, activity) in travel.chain([
        (0., 0., None, None),
        (0., 1., None, None),
        (0.4, 0., Some(Label::new("crouched")), None),
        (0., 0., None, Some(Label::new("drink"))),
    ]) {
        for _ in 0..150 {
            at.position.x += speed * DT;
            at.yaw += turn * DT;
            at.stance = stance;
            at.activity = activity;
            far.advance(&rig, at);
            let phase = far.sample(&rig, 0.);
            assert_eq!(loop_poses_evaluated(), count);
            assert_eq!(phase.clip, near.playing());
            assert!((phase.phase - near.phase()).abs() < 1e-6);
            seen[phase.clip] = true;
            near.advance(&rig, at);
            count = loop_poses_evaluated();
        }
    }
    for i in [
        rig::TURN_LEFT,
        rig::WALK_LOOP,
        rig::TROT_LOOP,
        rig::CROUCH_WALK,
        rig::DRINK,
    ] {
        assert!(seen[i], "{i}");
    }
}

#[test]
fn mid_reuses_samples_and_skips_to_the_same_pose() {
    let rig = rig::rig_locomotion();
    let mut mid = MidPose::default();
    let mut sparse = MidPose::default();
    let mut at = Published::new(Vec3::ZERO, 0.);
    let mut far = Playback::new(&rig, 7, Mat4::IDENTITY, DT, 0, at);
    let mut near = Body::new(&rig, 7, Mat4::IDENTITY, DT, 0, at);
    let mut out = Pose::default();
    let mut reference = Pose::default();
    let mut evaluations = 0;
    for tick in 0..300 {
        at.position.x += DT * rig.set().loops()[rig::WALK_LOOP].own_speed();
        near.advance(&rig, at);
        far.advance(&rig, at);
        let phase = far.sample(&rig, 0.35);
        let before = loop_poses_evaluated();
        mid.interpolate(&rig, phase, &mut out);
        evaluations += loop_poses_evaluated() - before;
        if tick % 7 == 0 {
            sparse.interpolate(&rig, phase, &mut reference);
            assert_eq!(out.model, reference.model);
        }
        if tick > 100 {
            near.locomotion_pose(&rig, 0.35, &mut reference);
            reference.globals(rig.parents());
            for (a, b) in out.model.iter().zip(&reference.model) {
                assert!(a.w_axis.distance(b.w_axis) < 0.02, "{tick} {a:?} {b:?}");
            }
        }
    }
    assert!((100..135).contains(&evaluations), "{evaluations}");
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a bounded cycle indexes the fixture's sixty rows"
)]
fn straight_travel_matches_across_tiers_at_the_edges_and_centre_of_each_band() {
    let rig = rig::rig_locomotion();
    for &index in rig.set().travel() {
        let gait = &rig.set().loops()[index];
        for speed in [gait.band_low, gait.own_speed(), gait.band_high] {
            let mut at = Published::new(Vec3::ZERO, 0.);
            let mut near = Body::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
            let mut far = Playback::new(&rig, 13, Mat4::IDENTITY, DT, 0, at);
            let mut mid = MidPose::default();
            let mut full = Pose::default();
            let mut reduced = Pose::default();
            let mut rows = [
                vec![Mat4::IDENTITY; rig.joint_count()],
                vec![Mat4::IDENTITY; rig.joint_count()],
            ];
            for tick in 0..360 {
                // Enter the band at its own speed to settle the gait before testing hysteresis.
                at.position.x += DT * if tick < 90 { gait.own_speed() } else { speed };
                near.advance(&rig, at);
                far.advance(&rig, at);
                if tick < 180 {
                    continue;
                }
                let phase = far.sample(&rig, 0.5);
                assert_eq!(phase.clip, index);
                near.pose(&rig, 0.5, &mut full);
                mid.interpolate(&rig, phase, &mut reduced);
                // Emulate two GPU rows in model space. The common inverse bind cancels.
                let cursor = phase.phase * gait.frames as f32;
                for (offset, row) in rows.iter_mut().enumerate() {
                    let first =
                        (cursor as usize + offset) % gait.frames as usize * rig.joint_count();
                    for (i, parent) in rig.parents().iter().enumerate() {
                        let local = rig.set().frames(index)[first + i].matrix();
                        row[i] = parent.map_or(local, |p| row[p] * local);
                    }
                }
                for (i, joint) in full.model.iter().enumerate() {
                    let baked = rows[0][i].w_axis.lerp(rows[1][i].w_axis, cursor.fract());
                    let a = joint.w_axis;
                    let b = reduced.model[i].w_axis;
                    // Three centimetres on a body about a metre high, including the loss of foot planting.
                    let error = a.distance(b).max(a.distance(baked)).max(b.distance(baked));
                    assert!(
                        error < 0.03,
                        "{} speed {speed} tick {tick} joint {i} error {error}",
                        gait.name()
                    );
                }
            }
            far.advance(&rig, at);
            let before = far.sample(&rig, 0.);
            assert_eq!(before, far.sample(&rig, 1.));
        }
    }
}
