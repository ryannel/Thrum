//! Look: a look target turns the skeleton's look chain of neck and head joints, each by its share
//! and within its limit (ANIMATION mechanism 3).
use glam::{Quat, Vec3};
use thrum_asset::animation::LookJoint;

use crate::{Locomotion, Pose};

/// The look's turn approaches its target with this half-life, in seconds.
pub const LOOK_HALF_LIFE: f32 = 0.18;
/// A target behind the body that crosses to its other side beyond the chain's reach keeps the
/// head turned to the side it was on until it is this far, in radians, back within reach.
pub const LOOK_SIDE_MARGIN: f32 = 0.35;

/// Split `total` over the chain by share, so no joint passes its limit and what one cannot take
/// goes to those that can. Writes each joint's angle into `out`.
pub(crate) fn distribute(chain: &[LookJoint], total: f32, out: &mut [f32]) {
    let out = &mut out[..chain.len()];
    out.fill(0.0);
    let mut free: Vec<bool> = vec![true; chain.len()];
    for _ in 0..=chain.len() {
        let remaining = total - out.iter().sum::<f32>();
        let shares: f32 = chain
            .iter()
            .zip(&free)
            .filter(|(_, f)| **f)
            .map(|(j, _)| j.share)
            .sum();
        if remaining.abs() < 1e-7 || shares <= 0.0 {
            break;
        }
        for ((joint, angle), open) in chain.iter().zip(out.iter_mut()).zip(free.iter_mut()) {
            if !*open {
                continue;
            }
            let wanted = *angle + remaining * joint.share / shares;
            *angle = wanted.clamp(-joint.limit, joint.limit);
            if (*angle - wanted).abs() > 0.0 {
                *open = false;
            }
        }
    }
}

/// The chain's total reach about one axis: the sum of its limits.
pub(crate) fn reach(chain: &[LookJoint]) -> f32 {
    chain.iter().map(|j| j.limit).sum()
}

/// The turn, side to side and up and down, that faces `target` (model space) from the head in
/// `pose`, clamped to the chain's reach. `held` is the turn shown so far: a target that passes
/// behind the body keeps the head on that side until it comes back within reach.
pub(crate) fn wanted(locomotion: &Locomotion, pose: &Pose, target: Vec3, held: f32) -> (f32, f32) {
    let chain = locomotion.set().look();
    let Some(head) = chain.last() else {
        return (0.0, 0.0);
    };
    let forward = locomotion.forward();
    let left = Vec3::Y.cross(forward);
    let d = target - pose.model_position(head.joint as usize);
    let along = d.dot(forward);
    let side = d.dot(left);
    let mut yaw = side.atan2(along);
    let pitch = d.dot(Vec3::Y).atan2(along.hypot(side));
    let span = reach(chain);
    if yaw.abs() > span + LOOK_SIDE_MARGIN && held.abs() > 1e-3 && yaw.signum() != held.signum() {
        yaw = held.signum() * span;
    }
    (yaw.clamp(-span, span), pitch.clamp(-span, span))
}

/// Turn the look chain by `yaw` (to the left positive) and `pitch` (up positive) in model space,
/// split over the chain by share and limit, then refresh the model matrices.
pub(crate) fn turn(locomotion: &Locomotion, yaw: f32, pitch: f32, pose: &mut Pose) {
    let chain = locomotion.set().look();
    if chain.is_empty() || (yaw == 0.0 && pitch == 0.0) {
        return;
    }
    let mut yaws = [0.0; thrum_asset::animation::MAX_LOOK_JOINTS];
    let mut pitches = [0.0; thrum_asset::animation::MAX_LOOK_JOINTS];
    distribute(chain, yaw, &mut yaws);
    distribute(chain, pitch, &mut pitches);
    let parents = locomotion.parents();
    let lateral = locomotion.forward().cross(Vec3::Y);
    let mut turned = 0.0;
    for (k, joint) in chain.iter().enumerate() {
        let j = joint.joint as usize;
        turned += yaws[k];
        let axis = Quat::from_rotation_y(turned) * lateral;
        let delta = Quat::from_axis_angle(axis, pitches[k]) * Quat::from_rotation_y(yaws[k]);
        let above = parents[j].map_or(Quat::IDENTITY, |p| pose.model_rotation(p));
        pose.rotations[j] = (above.inverse() * delta * above * pose.rotations[j]).normalize();
        pose.globals_of(parents, j..=locomotion.lasts()[j]);
    }
}
