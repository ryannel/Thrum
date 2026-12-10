//! Analytic leg solve: a two-bone chain to its foot's target. A third segment keeps its authored
//! angle and rides as part of the lower bone (Holden, "Simple Two Joint IK", 2017).
use glam::{Quat, Vec3};
use thrum_asset::animation::Leg;

use crate::Pose;

/// A leg stops this share of its reach short of straight.
pub const STRAIGHT_SHARE: f32 = 0.999;

/// The reach of `leg` in `pose`: top joint to knee plus knee to foot, model space.
pub(crate) fn reach(pose: &Pose, leg: &Leg) -> f32 {
    let chain = leg.chain();
    let (a, b, c) = (
        pose.model_position(chain[0] as usize),
        pose.model_position(chain[1] as usize),
        pose.model_position(leg.foot() as usize),
    );
    a.distance(b) + b.distance(c)
}

/// Solve `leg` in `pose` so its foot reaches `target` (model space) and turns to `rotation`
/// (model space), then refresh the model matrices. A target out of reach leaves the leg
/// [`STRAIGHT_SHARE`] of its length towards it, short of straight. A third segment keeps the
/// angle it had.
pub fn solve(pose: &mut Pose, parents: &[Option<usize>], leg: &Leg, target: Vec3, rotation: Quat) {
    let chain = leg.chain();
    let (top, knee, foot) = (chain[0] as usize, chain[1] as usize, leg.foot() as usize);
    let a = pose.model_position(top);
    let b = pose.model_position(knee);
    let c = pose.model_position(foot);
    let lab = a.distance(b);
    let lcb = b.distance(c);
    let longest = (lab + lcb) * STRAIGHT_SHARE;
    let shortest = (lab - lcb).abs() * 1.001 + 1e-5;
    let lat = a.distance(target).clamp(shortest, longest);
    let acos = |x: f32| x.clamp(-1.0, 1.0).acos();
    let dir = |v: Vec3| v.normalize_or_zero();
    // The angle between two directions, exact near zero where an arc cosine is not.
    let between = |u: Vec3, v: Vec3| u.cross(v).length().atan2(u.dot(v));
    let ac_ab_0 = between(c - a, b - a);
    let ba_bc_0 = between(a - b, c - b);
    let ac_at_0 = between(c - a, target - a);
    let ac_ab_1 = acos((lcb * lcb - lab * lab - lat * lat) / (-2.0 * lab * lat));
    let ba_bc_1 = acos((lat * lat - lab * lab - lcb * lcb) / (-2.0 * lab * lcb));
    let bend_axis = dir((c - a).cross(b - a));
    let bend_axis = if bend_axis == Vec3::ZERO {
        // A straight leg bends about the model's lateral axis.
        Vec3::Z
    } else {
        bend_axis
    };
    let swing_axis = dir((c - a).cross(target - a));
    let a_rot = pose.model_rotation(top);
    let b_rot = pose.model_rotation(knee);
    let r0 = Quat::from_axis_angle(a_rot.inverse() * bend_axis, ac_ab_1 - ac_ab_0);
    let r1 = Quat::from_axis_angle(b_rot.inverse() * bend_axis, ba_bc_1 - ba_bc_0);
    let r2 = if swing_axis == Vec3::ZERO {
        Quat::IDENTITY
    } else {
        Quat::from_axis_angle(a_rot.inverse() * swing_axis, ac_at_0)
    };
    pose.rotations[top] = (pose.rotations[top] * r2 * r0).normalize();
    pose.rotations[knee] = (pose.rotations[knee] * r1).normalize();
    pose.globals(parents);
    if let Some(parent) = parents[foot] {
        let above = pose.model_rotation(parent);
        pose.rotations[foot] = (above.inverse() * rotation).normalize();
        pose.globals(parents);
    }
}
