//! The points a foot stands on, from the vertices that follow it.

use glam::{Mat4, Vec3};
use thrum_asset::animation::{JointTransform, SkinVertex, Sole};

use super::{named, step::Points};
use crate::locomotion::{Skeleton, globals};

/// Vertices this near the lowest are on the sole, as a share of the leg's length.
const SOLE: f32 = 0.025;
/// A foot whose sole is no longer than this has one point, as a hoof has.
const HOOF: f32 = 0.1;
/// How far a walk may push the point a foot tips over into the floor.
const SINKS: f32 = 0.012;

/// Where the joint is that `sole`'s ball follows.
pub(crate) fn points(sole: &Sole, foot: usize, global: &[Mat4]) -> Points {
    let ball = global[sole.toe_joint as usize];
    [
        global[foot].transform_point3(Vec3::from(sole.heel)),
        ball.transform_point3(Vec3::from(sole.ball)),
    ]
}

/// Whether `joint` is `above` or hangs from it.
fn hangs(skeleton: &Skeleton, joint: usize, above: usize) -> bool {
    let mut joint = Some(joint);
    while let Some(here) = joint {
        if here == above {
            return true;
        }
        joint = super::above(skeleton, here);
    }
    false
}

/// The toes: the joint below the foot that is named for them, or else the one furthest ahead.
fn toes(skeleton: &Skeleton, foot: usize, stood: &[Mat4], front: Vec3, leg: f32) -> Option<usize> {
    let place = |joint: usize| stood[joint].w_axis.truncate();
    let below = |joint: &usize| super::above(skeleton, *joint) == Some(foot);
    let children: Vec<usize> = (1..stood.len()).filter(below).collect();
    let by_name = |joint: &&usize| named(skeleton, **joint, &["toe", "ball"]);
    let ahead = |joint: usize| (place(joint) - place(foot)).dot(front);
    let toe = children.iter().find(by_name).copied().or_else(|| {
        let furthest = |a: &usize, b: &usize| ahead(*a).total_cmp(&ahead(*b));
        children.iter().copied().max_by(furthest)
    })?;
    (ahead(toe) > 0.05 * leg).then_some(toe)
}

/// The points that the foot at the end of `leg` stands on, of `length`. `stood` is where the joints
/// are as the model stands, `binds` what brings a vertex into its joint's space, and `goes` the
/// frames of its gaits.
pub(crate) fn find(
    skeleton: &Skeleton,
    vertices: &[SkinVertex],
    foot: usize,
    (front, length): (Vec3, f32),
    stood: &[Mat4],
    goes: &[&Vec<JointTransform>],
    one: bool,
) -> Sole {
    let ankle = stood[foot].w_axis.truncate();
    let toe = toes(skeleton, foot, stood, front, length);
    let mut own = Vec::new();
    for vertex in vertices {
        // The joint that moves it most says where it is.
        let strongest = (0..4).max_by(|a, b| vertex.weights[*a].total_cmp(&vertex.weights[*b]));
        let joint = vertex.joints[strongest.unwrap_or(0)] as usize;
        if hangs(skeleton, joint, foot) {
            let bind = Mat4::from_cols_array_2d(&skeleton.joints[joint].inverse_bind);
            let at = bind.transform_point3(Vec3::from(vertex.position));
            own.push(stood[joint].transform_point3(at));
        }
    }
    if own.is_empty() {
        own = (1..stood.len())
            .filter(|joint| hangs(skeleton, *joint, foot))
            .map(|joint| stood[joint].w_axis.truncate())
            .collect();
    }
    let low = own.iter().map(|at| at.y).fold(f32::INFINITY, f32::min);
    own.retain(|at| at.y < low + SOLE * length);
    let along = |at: &Vec3| (*at - ankle).dot(front);
    let back = own.iter().map(along).fold(f32::INFINITY, f32::min);
    let fore = own.iter().map(along).fold(f32::NEG_INFINITY, f32::max);
    let side = front.cross(Vec3::Y);
    // A point under the ankle's own line, or under the sole's middle at that place.
    let under = |along_front: f32| {
        let near = |at: &&Vec3| (along(at) - along_front).abs() < 0.03 * length;
        let beside: Vec<f32> = own
            .iter()
            .filter(near)
            .map(|at| (*at - ankle).dot(side))
            .collect();
        let (least, most) = beside
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(least, most), at| {
                (least.min(*at), most.max(*at))
            });
        let middle = if least <= most {
            f32::midpoint(least, most)
        } else {
            0.0
        };
        (ankle + front * along_front + side * middle).with_y(low)
    };
    let whole = |heel: Vec3, ball: Vec3, toe: usize| Sole {
        heel: stood[foot].inverse().transform_point3(heel).to_array(),
        ball: stood[toe].inverse().transform_point3(ball).to_array(),
        toe_joint: u32::try_from(toe).unwrap_or(0),
    };
    if one || fore - back < HOOF * length {
        let point = under(f32::midpoint(back, fore));
        return whole(point, point, foot);
    }
    let heel = under(back);
    if let Some(toe) = toe {
        let ahead = along(&stood[toe].w_axis.truncate()).clamp(back, fore);
        return whole(heel, under(ahead), toe);
    }
    // Without toes a foot tips over a place on its sole. It is the foremost that the gaits do not
    // push into the floor.
    let mut ball = under(fore);
    let inverse = stood[foot].inverse();
    let frames: Vec<Mat4> = goes
        .iter()
        .map(|frame| globals(&skeleton.joints, frame)[foot])
        .collect();
    let lowest = |at: Vec3| {
        let local = inverse.transform_point3(at);
        let heights = frames.iter().map(|foot| foot.transform_point3(local).y);
        heights.fold(f32::INFINITY, f32::min)
    };
    let floor = low.min(lowest(heel));
    for step in 0..=12_u8 {
        ball = under(fore - (fore - back) * 0.05 * f32::from(step));
        if lowest(ball) > floor - SINKS * length {
            break;
        }
    }
    whole(heel, ball, foot)
}
