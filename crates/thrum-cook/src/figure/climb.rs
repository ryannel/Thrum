//! A climb for a model on two legs that has no clip of one: from its idle, the feet and the hands
//! go up in turn, a foot with the hand across from it.

use glam::{Quat, Vec3};
use thrum_asset::animation::JointTransform;

use super::{Motion, Step, Use, Used, above, globals, named};
use crate::locomotion::Skeleton;

/// Its name says nothing else and holds no poses: they are written here.
static CLIP: Motion<'static> = Motion {
    name: "Climb",
    seconds: 0.0,
    poses: &[],
};
/// Frames of one cycle, which a body goes through as fast as it climbs.
const FRAMES: u8 = 20;
const DT: f32 = 1.0 / 30.0;
/// What a cycle climbs, in lengths of a leg.
const COVER: f32 = 0.6;
/// The part of the cycle that a foot or a hand holds on for.
const HOLDS: f32 = 0.65;
/// How far before the body a foot stands, and how much of that it comes back by on its way up, in
/// lengths of a leg.
const AHEAD: f32 = 0.24;
const CLEARS: f32 = 0.07;
/// How far a leg or an arm straightens.
const STRAIGHT: f32 = 0.97;

/// A climb on `legs`, whose thigh and shin are `length` together, for a model that faces `front`
/// and stands as in `idle`.
pub(super) fn written<'m, 'c>(
    skeleton: &Skeleton,
    legs: &[[usize; 3]],
    (front, length): (Vec3, f32),
    idle: &[JointTransform],
) -> Option<Used<'m, 'c>> {
    let [one, other] = legs else { return None };
    let stood = globals(&skeleton.joints, idle);
    let place = |joint: usize| stood[joint].w_axis.truncate();
    let across = Vec3::Y.cross(front);
    let side = |chain: &[usize; 3]| (place(chain[2]) - place(chain[0])).dot(across);
    let mut arms = arms(skeleton);
    arms.sort_by(|a, b| {
        let to = |arm: &[usize; 3]| place(arm[0]).dot(across);
        to(a).total_cmp(&to(b))
    });
    if arms.len() != 2 {
        arms.clear();
    }
    let hips = 0.5 * (place(one[0]) + place(other[0]));
    let cover = COVER * length;
    let went = HOLDS * cover;
    let frame = |index: u8| {
        let phase = f32::from(index) / f32::from(FRAMES);
        let mut frame = idle.to_vec();
        for leg in [one, other] {
            // The leg on the lower side of `across` goes first.
            let left = (place(leg[0]) - hips).dot(across) > 0.0;
            let (up, back) = way(phase + if left { 0.5 } else { 0.0 });
            let low = place(leg[2]) + Vec3::Y * 0.04 * length;
            let ahead = front * length * (AHEAD - CLEARS * back);
            let to = low + ahead + Vec3::Y * went * up;
            reach(skeleton, &mut frame, *leg, (to, front), true);
        }
        for (index, arm) in arms.iter().enumerate() {
            let (up, back) = way(phase + if index == 0 { 0.5 } else { 0.0 });
            let long =
                place(arm[0]).distance(place(arm[1])) + place(arm[1]).distance(place(arm[2]));
            let most = went.min(0.8 * long);
            let height = 0.1 * long + most * (up - 0.5);
            let ahead = front * long * (0.6 - CLEARS * back);
            let to = place(arm[0]) + ahead + Vec3::Y * height;
            let elbow = Vec3::NEG_Y + 0.4 * across * side(arm).signum();
            reach(skeleton, &mut frame, *arm, (to, elbow), false);
        }
        frame
    };
    Some(Used {
        index: usize::MAX,
        kind: Use::Climb,
        clip: &CLIP,
        frames: (0..FRAMES).map(frame).collect(),
        dt: DT,
        step: Step {
            contacts: vec![thrum_asset::animation::Contact::default(); legs.len()],
            cover,
            ..Step::default()
        },
    })
}

/// How high a foot or a hand is at `phase` of its cycle, from its lowest at 0 to its highest at 1,
/// and how far it is off what it held: it goes down as evenly as the body climbs.
fn way(phase: f32) -> (f32, f32) {
    let phase = phase.rem_euclid(1.0);
    if phase < HOLDS {
        return (1.0 - phase / HOLDS, 0.0);
    }
    let free = (phase - HOLDS) / (1.0 - HOLDS);
    let up = free * free * (3.0 - 2.0 * free);
    (up, (free * std::f32::consts::PI).sin())
}

/// The arms by the names of their hands: the upper arm, the forearm and the hand.
fn arms(skeleton: &Skeleton) -> Vec<[usize; 3]> {
    let hand = |joint: usize| named(skeleton, joint, &["hand", "wrist"]);
    let chain = |joint: usize| {
        let forearm = above(skeleton, joint).filter(|&up| !hand(up))?;
        // A finger's name can hold its hand's.
        let mut up = above(skeleton, forearm);
        let upper = up?;
        while let Some(joint) = up {
            if hand(joint) {
                return None;
            }
            up = above(skeleton, joint);
        }
        Some([upper, forearm, joint])
    };
    (1..skeleton.joints.len())
        .filter(|&joint| hand(joint))
        .filter_map(chain)
        .collect()
}

/// Bring the end of a chain of two bones to `to`, or as near as it goes, with its middle joint
/// towards `bend`. `level` keeps the end's own turn.
fn reach(
    skeleton: &Skeleton,
    frame: &mut [JointTransform],
    [top, middle, end]: [usize; 3],
    (to, bend): (Vec3, Vec3),
    level: bool,
) {
    let places = |frame: &[JointTransform]| {
        let global = globals(&skeleton.joints, frame);
        [top, middle, end].map(|joint| global[joint].w_axis.truncate())
    };
    let turned = |frame: &[JointTransform], joint: usize| {
        let global = globals(&skeleton.joints, frame);
        global[joint].to_scale_rotation_translation().1
    };
    let kept = turned(frame, end);
    let [at, knee, foot] = places(frame);
    let (upper, lower) = (at.distance(knee), knee.distance(foot));
    let Some(way) = (to - at).try_normalize() else {
        return;
    };
    let nearest = (upper - lower).abs() + 0.05 * (upper + lower);
    let far = (to - at)
        .length()
        .clamp(nearest, STRAIGHT * (upper + lower));
    let Some(side) = bend.reject_from_normalized(way).try_normalize() else {
        return;
    };
    let along = (upper * upper + far * far - lower * lower) / (2.0 * far);
    let off = (upper * upper - along * along).max(0.0).sqrt();
    let knee = at + way * along + side * off;
    let foot = at + way * far;
    let turn = |frame: &mut [JointTransform], joint: usize, by: Quat| {
        let parent = turned(frame, skeleton.joints[joint].parent as usize);
        let own = Quat::from_array(frame[joint].rotation);
        let own = parent.inverse() * by * parent * own;
        frame[joint].rotation = own.normalize().to_array();
    };
    let arc = |from: Vec3, to: Vec3| {
        Quat::from_rotation_arc(from.normalize_or(Vec3::Y), to.normalize_or(Vec3::Y))
    };
    let [_, now, _] = places(frame);
    turn(frame, top, arc(now - at, knee - at));
    let [_, now, last] = places(frame);
    turn(frame, middle, arc(last - now, foot - now));
    if level {
        let back = kept * turned(frame, end).inverse();
        turn(frame, end, back);
    }
}
