//! Analytic leg solve: a two-bone chain to its foot's target. A third segment keeps its authored
//! angle and rides as part of the lower bone (Holden, "Simple Two Joint IK", 2017).
use glam::{Quat, Vec3};
use thrum_asset::animation::Leg;

use crate::Pose;

/// A leg stops this share of its reach short of straight.
pub const STRAIGHT_SHARE: f32 = Leg::STRAIGHT_SHARE;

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

/// From this share of its reach on a swinging leg gives, so that it nears straight without a stop.
const GIVES: f32 = 0.94;

/// `target` brought nearer to the top of `leg` where that is about to be out of reach, as far as
/// `share` says: a knee that a leg pulls straight and lets go again snaps, however smoothly the foot
/// goes.
pub(crate) fn eased(pose: &Pose, leg: &Leg, target: Vec3, share: f32) -> Vec3 {
    let top = pose.model_position(leg.chain()[0] as usize);
    let whole = reach(pose, leg);
    let (from, over) = (whole * GIVES, whole * (STRAIGHT_SHARE - GIVES));
    let away = target - top;
    let far = away.length();
    if share <= 0.0 || far <= from || over <= 0.0 {
        return target;
    }
    let eased = from + over * (1.0 - (-(far - from) / over).exp());
    top + away * ((far + (eased - far) * share.min(1.0)) / far)
}

/// Below this sine of the angle between its two bones a leg is too straight for its pose to say
/// which way its knee bends: rounding sets the direction, and can turn it from one frame to the
/// next.
pub(crate) const STRAIGHT_SINE: f32 = 0.02;

/// The knee's bend in `pose`, top-to-foot crossed with top-to-knee, whose length is the
/// sine-weighted bend, and the top joint's model rotation.
pub(crate) fn bend(pose: &Pose, leg: &Leg) -> (Vec3, Quat) {
    let chain = leg.chain();
    let a = pose.model_position(chain[0] as usize);
    let b = pose.model_position(chain[1] as usize);
    let c = pose.model_position(leg.foot() as usize);
    let cross = (c - a)
        .normalize_or_zero()
        .cross((b - a).normalize_or_zero());
    (cross, pose.model_rotation(chain[0] as usize))
}

/// Solve `leg` in `pose` so its foot reaches `target` (model space) and turns to `rotation`
/// (model space), then refresh the model matrices. A target out of reach leaves the leg
/// [`STRAIGHT_SHARE`] of its length towards it, short of straight. A third segment keeps the
/// angle it had. A leg posed straight bends about the model's lateral axis.
pub fn solve(pose: &mut Pose, parents: &[Option<usize>], leg: &Leg, target: Vec3, rotation: Quat) {
    let n = parents.len();
    if !(2..=3).contains(&leg.segments)
        || [
            pose.model.len(),
            pose.translations.len(),
            pose.rotations.len(),
            pose.scales.len(),
        ] != [n; 4]
        || parents
            .iter()
            .enumerate()
            .any(|(i, p)| p.is_some_and(|j| j >= i))
        || leg
            .chain()
            .windows(2)
            .any(|pair| parents.get(pair[1] as usize) != Some(&Some(pair[0] as usize)))
    {
        return;
    }
    let lasts = crate::lasts(parents);
    solve_about(pose, (parents, &lasts), leg, target, rotation, None, false);
}

/// [`solve`], with a leg posed too straight to say which way its knee bends bending about
/// `hinge`, an axis in its top joint's frame. A two-legged transition can
/// overshoot straight. In that case recover the knee on the rig's side.
///
/// `skeleton` is each joint's parent and the last joint that hangs from it: only what hangs from the
/// leg moves.
pub(crate) fn solve_about(
    pose: &mut Pose,
    (parents, lasts): (&[Option<usize>], &[usize]),
    leg: &Leg,
    target: Vec3,
    rotation: Quat,
    hinge: Option<Vec3>,
    keep_bend: bool,
) {
    let chain = leg.chain();
    let (top, knee, foot) = (chain[0] as usize, chain[1] as usize, leg.foot() as usize);
    let a = pose.model_position(top);
    let b = pose.model_position(knee);
    let c = pose.model_position(foot);
    let Some((lab, lcb, bounds)) = leg.solve_lengths(&pose.model) else {
        return;
    };
    let distance = a.distance(target);
    if !distance.is_finite() || !rotation.is_normalized() {
        return;
    }
    let lat = distance.clamp(bounds.start, bounds.end);
    let acos = |x: f32| x.clamp(-1.0, 1.0).acos();
    let dir = |v: Vec3| v.normalize_or_zero();
    // The angle between two directions, exact near zero where an arc cosine is not.
    let between = |u: Vec3, v: Vec3| u.cross(v).length().atan2(u.dot(v));
    let ac_ab_0 = between(c - a, b - a);
    let ba_bc_0 = between(a - b, c - b);
    let ac_at_0 = between(c - a, target - a);
    let ac_ab_1 = acos((lcb * lcb - lab * lab - lat * lat) / (-2.0 * lab * lat));
    let ba_bc_1 = acos((lat * lat - lab * lab - lcb * lcb) / (-2.0 * lab * lcb));
    let (bent, top_rotation) = bend(pose, leg);
    // The decaying offset of a previous gait can carry the knee through
    // straight. Treat the *initial* angles as signed about the chosen axis.
    // Merely flipping the axis moves the foot away from its target.
    let reversed = keep_bend && hinge.is_some_and(|h| bent.dot(top_rotation * h) < 0.0);
    let (bent, ac_ab_0, ba_bc_0) = if reversed {
        (-bent, -ac_ab_0, std::f32::consts::TAU - ba_bc_0)
    } else {
        (bent, ac_ab_0, ba_bc_0)
    };
    let bend_axis = if bent.length() > STRAIGHT_SINE {
        bent.normalize()
    } else if let Some(hinge) = hinge {
        // Too straight for the pose to say: the leg's own hinge, turned with its top joint.
        dir(top_rotation * hinge)
    } else {
        // A straight leg bends about the model's lateral axis.
        Vec3::Z
    };
    let bend_axis = if bend_axis == Vec3::ZERO {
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
    let upper = (pose.rotations[top] * r2 * r0).normalize();
    let lower = (pose.rotations[knee] * r1).normalize();
    if !upper.is_finite() || !lower.is_finite() {
        return;
    }
    pose.rotations[top] = upper;
    pose.rotations[knee] = lower;
    pose.globals_of(parents, top..=lasts[top]);
    if let Some(parent) = parents[foot] {
        let above = pose.model_rotation(parent);
        let local = (above.inverse() * rotation).normalize();
        if !local.is_finite() {
            return;
        }
        pose.rotations[foot] = local;
        pose.globals_of(parents, foot..=lasts[foot]);
    }
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};
    use thrum_asset::animation::{Leg, pack_name};

    use super::{solve, solve_about};
    use crate::Pose;

    /// A leg posed dead straight, as a standing clip may hold it, with the rounding a sampled
    /// pose carries: a tiny turn of the knee about `axis`.
    fn straight(axis: Vec3) -> (Pose, Vec<Option<usize>>, Leg) {
        let parents = vec![None, Some(0), Some(1)];
        let mut pose = Pose::default();
        pose.resize(3);
        pose.translations[1] = Vec3::new(0.0, -0.35, 0.0);
        pose.translations[2] = Vec3::new(0.0, -0.35, 0.0);
        pose.rotations[1] = Quat::from_axis_angle(axis.normalize(), 1e-6);
        pose.globals(&parents);
        let leg = Leg {
            name: pack_name("leg").expect("short"),
            joints: [0, 1, 2, 0],
            segments: 2,
        };
        (pose, parents, leg)
    }

    #[test]
    fn a_leg_posed_straight_bends_about_its_hinge_whatever_rounding_its_pose_carries() {
        let target = Vec3::new(0.05, -0.6, 0.0);
        let mut knees = Vec::new();
        for axis in [
            Vec3::Z,
            -Vec3::Z,
            Vec3::X,
            Vec3::Y,
            Vec3::new(1.0, -1.0, 1.0),
        ] {
            for hinge in [Vec3::Z, -Vec3::Z] {
                let (mut pose, parents, leg) = straight(axis);
                solve_about(
                    &mut pose,
                    (&parents, &[2; 3]),
                    &leg,
                    target,
                    Quat::IDENTITY,
                    Some(hinge),
                    false,
                );
                let reached = pose.model_position(2).distance(target);
                assert!(reached < 1e-4, "about {axis}: the foot is {reached} m off");
                knees.push((hinge, pose.model_position(1)));
            }
        }
        // The hinge, not the rounding, says which way the knee goes, and an opposite hinge
        // bends it the other way.
        for (hinge, knee) in &knees {
            let (_, first) = knees.iter().find(|(h, _)| h == hinge).expect("one");
            assert!(knee.distance(*first) < 1e-4, "{knees:?}");
        }
        let (forward, backward) = (knees[0].1, knees[1].1);
        assert!(forward.distance(backward) > 0.05, "{knees:?}");
        // The pose's own bend still wins once the leg is bent enough to say.
        let (mut pose, parents, leg) = straight(Vec3::Z);
        pose.rotations[1] = Quat::from_rotation_z(0.3);
        pose.globals(&parents);
        let mut plain = pose.clone();
        solve_about(
            &mut pose,
            (&parents, &[2; 3]),
            &leg,
            target,
            Quat::IDENTITY,
            Some(-Vec3::Z),
            false,
        );
        solve(&mut plain, &parents, &leg, target, Quat::IDENTITY);
        assert!(pose.model_position(1).distance(plain.model_position(1)) < 1e-5);
    }
}
