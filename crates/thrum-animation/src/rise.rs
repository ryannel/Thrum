//! Getting up from the ground: from the back by sitting up and gathering the feet under, and from
//! the front by the hands and knees.
//!
//! No clip says how. Each way is a few key poses in parts of the body's own size, for its hips, its
//! back, its hands and its feet, and both arms and both legs are solved to them. So a short one and
//! a long one each get up as their limbs let them, and end as they stand.
use glam::{Mat3, Mat4, Quat, Vec3};
use thrum_asset::animation::{Arm, Leg, LimbKind};

use crate::{Locomotion, Pose};

/// How long it takes, in seconds.
pub const SECONDS: f32 = 2.4;
/// How much of that it takes to gather itself, from however it lies onto its back or its front.
const GATHERS: f32 = 0.6;
/// Where the hips of one that gets up from its back begin, behind where it is to stand, in metres
/// of a body whose legs reach one metre.
pub const BEHIND: f32 = 0.35;

/// One foot: how far out of where it stands, over it and ahead of it in the reach of a leg, how far
/// its toes point down in degrees, and how far out its knee points for each part ahead, and up.
type Foot = [f32; 6];
/// One hand: out from the middle, over the ground and ahead, in the reach of a leg, how flat it is
/// on the ground, and how much it goes there rather than hang from its shoulder.
type Hand = [f32; 5];

/// A body on its way up. Lengths are in the reach of its legs and turns in degrees.
#[derive(Clone, Copy)]
struct Key {
    /// The share of the way up.
    at: f32,
    /// Its hips to the side, over the ground and ahead.
    hips: [f32; 3],
    /// How far they tip ahead, lean to the right and turn to the left.
    tilt: [f32; 3],
    /// How far the back bends ahead, twists to the left, and how far the head nods.
    back: [f32; 3],
    /// The right foot first, which comes under first.
    feet: [Foot; 2],
    hands: [Hand; 2],
}

const HANGS: Hand = [0.3, 0.9, 0.05, 0.0, 0.0];

/// As it stands.
const STOOD: Key = Key {
    at: 1.0,
    hips: [0.0, 1.0, 0.0],
    tilt: [0.0; 3],
    back: [0.0; 3],
    feet: [[0.0, 0.0, 0.0, 0.0, 0.0, 0.0]; 2],
    hands: [HANGS; 2],
};

const FROM_BACK: [Key; 6] = [
    Key {
        at: 0.0,
        hips: [0.0, 0.14, -BEHIND],
        tilt: [-86.0, 0.0, 0.0],
        back: [6.0, 0.0, 8.0],
        feet: [
            [0.05, 0.0, 0.42, -40.0, 0.2, 1.0],
            [0.1, 0.0, 0.55, -50.0, 0.4, 1.0],
        ],
        hands: [[0.42, 0.05, -0.45, 1.0, 1.0], [0.42, 0.05, -0.45, 1.0, 1.0]],
    },
    Key {
        at: 0.24,
        hips: [0.0, 0.15, -BEHIND],
        tilt: [-42.0, 0.0, 0.0],
        back: [48.0, 0.0, 18.0],
        feet: [
            [0.02, 0.0, 0.12, -6.0, 0.1, 1.0],
            [0.1, 0.0, 0.3, -30.0, 0.6, 1.0],
        ],
        hands: [[0.42, 0.05, -0.72, 1.0, 1.0], [0.42, 0.05, -0.66, 1.0, 1.0]],
    },
    Key {
        at: 0.45,
        hips: [0.03, 0.27, -0.26],
        tilt: [6.0, 0.0, 0.0],
        back: [46.0, -8.0, 6.0],
        feet: [
            [0.02, 0.0, 0.07, 0.0, 0.1, 1.0],
            [0.02, 0.02, 0.0, 14.0, 0.4, 1.0],
        ],
        hands: [[0.3, 0.42, 0.1, 0.2, 0.9], [0.4, 0.05, -0.5, 1.0, 1.0]],
    },
    Key {
        at: 0.64,
        hips: [0.02, 0.5, -0.17],
        tilt: [34.0, 0.0, 0.0],
        back: [38.0, 0.0, -14.0],
        feet: [
            [0.02, 0.0, 0.07, 0.0, 0.1, 1.0],
            [0.02, 0.0, 0.0, 0.0, 0.3, 1.0],
        ],
        hands: [[0.24, 0.55, 0.12, 0.2, 0.9], [0.24, 0.5, 0.06, 0.2, 0.8]],
    },
    Key {
        at: 0.84,
        hips: [0.0, 0.87, -0.02],
        tilt: [16.0, 0.0, 0.0],
        back: [18.0, 0.0, -10.0],
        feet: [
            [0.0, 0.03, 0.04, 6.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ],
        hands: [HANGS; 2],
    },
    STOOD,
];

const FROM_FRONT: [Key; 6] = [
    Key {
        at: 0.0,
        hips: [0.0, 0.13, -0.1],
        tilt: [88.0, 0.0, 0.0],
        back: [-4.0, 0.0, -10.0],
        feet: [
            [0.06, 0.02, -1.06, 62.0, 0.7, -0.4],
            [0.06, 0.02, -1.06, 62.0, 0.7, -0.4],
        ],
        hands: [[0.34, 0.05, 0.42, 1.0, 1.0], [0.34, 0.05, 0.42, 1.0, 1.0]],
    },
    Key {
        at: 0.26,
        hips: [0.0, 0.44, -0.3],
        tilt: [64.0, 0.0, 0.0],
        back: [-2.0, 0.0, -24.0],
        feet: [
            [0.04, 0.03, -0.72, 70.0, 0.1, 0.2],
            [0.04, 0.03, -0.72, 70.0, 0.1, 0.2],
        ],
        hands: [[0.3, 0.05, 0.4, 1.0, 1.0], [0.3, 0.05, 0.4, 1.0, 1.0]],
    },
    Key {
        at: 0.46,
        hips: [-0.04, 0.5, -0.24],
        tilt: [50.0, 0.0, 0.0],
        back: [20.0, 6.0, -26.0],
        feet: [
            [0.02, 0.06, -0.12, 14.0, 0.3, 1.0],
            [0.04, 0.03, -0.62, 62.0, 0.1, 0.2],
        ],
        hands: [[0.3, 0.1, 0.34, 0.8, 0.9], [0.3, 0.05, 0.36, 1.0, 1.0]],
    },
    Key {
        at: 0.64,
        hips: [0.0, 0.56, -0.14],
        tilt: [32.0, 0.0, 0.0],
        back: [22.0, 0.0, -20.0],
        feet: [
            [0.02, 0.0, 0.07, 0.0, 0.1, 1.0],
            [0.04, 0.03, -0.46, 48.0, 0.1, 0.3],
        ],
        hands: [[0.22, 0.6, 0.14, 0.2, 0.95], [0.26, 0.52, 0.1, 0.2, 0.6]],
    },
    Key {
        at: 0.84,
        hips: [0.0, 0.88, 0.0],
        tilt: [14.0, 0.0, 0.0],
        back: [14.0, 0.0, -12.0],
        feet: [
            [0.0, 0.03, 0.04, 6.0, 0.0, 0.0],
            [0.02, 0.06, -0.16, 24.0, 0.0, 0.0],
        ],
        hands: [HANGS; 2],
    },
    STOOD,
];

impl Key {
    /// Every number of it but its time, in one order.
    fn numbers(&self) -> [f32; 31] {
        let mut all = [0.0; 31];
        let parts = [&self.hips[..], &self.tilt, &self.back];
        let limbs = [
            &self.feet[0][..],
            &self.feet[1],
            &self.hands[0],
            &self.hands[1],
        ];
        let values = parts.into_iter().chain(limbs).flatten();
        for (own, value) in all.iter_mut().zip(values) {
            *own = *value;
        }
        all
    }

    fn of(at: f32, all: &[f32; 31]) -> Self {
        fn next<const COUNT: usize>(rest: &mut impl Iterator<Item = f32>) -> [f32; COUNT] {
            std::array::from_fn(|_| rest.next().unwrap_or(0.0))
        }
        let mut rest = all.iter().copied();
        Self {
            at,
            hips: next(&mut rest),
            tilt: next(&mut rest),
            back: next(&mut rest),
            feet: [next(&mut rest), next(&mut rest)],
            hands: [next(&mut rest), next(&mut rest)],
        }
    }

    /// The key `share` of the way through `keys`, smooth through each and never past two of them.
    fn through(keys: &[Self], share: f32) -> Self {
        let last = keys.len() - 1;
        let share = share.clamp(0.0, 1.0);
        let next = keys.iter().position(|key| key.at > share).unwrap_or(last);
        let from = next.max(1) - 1;
        let [a, b] = [&keys[from], &keys[from + 1]];
        let long = b.at - a.at;
        let t = ((share - a.at) / long).clamp(0.0, 1.0);
        let numbers: Vec<[f32; 31]> = keys.iter().map(Self::numbers).collect();
        // The slope through a key: none where it turns back or waits.
        let slope = |key: usize, own: usize| {
            if key == 0 || key == last {
                return 0.0;
            }
            let rate = |to: usize| {
                (numbers[to][own] - numbers[to - 1][own]) / (keys[to].at - keys[to - 1].at)
            };
            let (before, after) = (rate(key), rate(key + 1));
            if before * after <= 0.0 {
                0.0
            } else {
                2.0 * before * after / (before + after)
            }
        };
        let (t2, t3) = (t * t, t * t * t);
        let all = std::array::from_fn(|own| {
            let [p, q] = [numbers[from][own], numbers[from + 1][own]];
            let [m, n] = [slope(from, own) * long, slope(from + 1, own) * long];
            (2.0 * t3 - 3.0 * t2 + 1.0) * p
                + (t3 - 2.0 * t2 + t) * m
                + (3.0 * t2 - 2.0 * t3) * q
                + (t3 - t2) * n
        });
        Self::of(share, &all)
    }
}

/// Up, ahead and to the right of a body, in its model's space.
#[derive(Clone, Copy)]
struct Ways {
    ahead: Vec3,
    right: Vec3,
}

impl Ways {
    fn new(locomotion: &Locomotion) -> Self {
        let ahead = locomotion.forward();
        Self {
            ahead,
            right: ahead.cross(Vec3::Y),
        }
    }

    /// The turn that tips ahead, leans to the right and turns to the left, in degrees.
    fn tilt(self, [ahead, lean, left]: [f32; 3]) -> Quat {
        Quat::from_rotation_y(left.to_radians())
            * Quat::from_axis_angle(self.right, -ahead.to_radians())
            * Quat::from_axis_angle(self.ahead, lean.to_radians())
    }
}

/// Pose a body that began to get up `seconds` ago, from its back or else from its front. It gathers
/// itself from how it lay, or without that it begins on its back or its front.
pub fn pose(
    locomotion: &Locomotion,
    back: bool,
    seconds: f32,
    lay: Option<&Pose>,
    pose: &mut Pose,
) {
    keyed(locomotion, back, seconds, pose);
    if let Some(lay) = lay
        && seconds < GATHERS
        && lay.model.len() == pose.model.len()
    {
        gather(locomotion, lay, smooth(seconds / GATHERS), pose);
    }
}

fn smooth(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// Bring a body `share` of the way from how it `lay` to `pose`. Its hips, its hands and its feet go
/// there straight, so what is on the ground stays on it, and its back, elbows and knees follow.
fn gather(locomotion: &Locomotion, lay: &Pose, share: f32, pose: &mut Pose) {
    let set = locomotion.set();
    let parents = locomotion.parents();
    let Some(hips) = set.limbs().first().map(|limb| limb.joint as usize) else {
        return;
    };
    let arms = set.arms().iter().map(arm_chain);
    let chains: Vec<Leg> = set.legs().iter().copied().chain(arms).collect();
    // Where the end of each limb goes, and which way its middle joint points.
    let ends = chains.iter().map(|chain| {
        let end = chain.foot() as usize;
        let place = lay
            .model_position(end)
            .lerp(pose.model_position(end), share);
        let [from, to] = [lay, &*pose].map(|pose| pose.model_rotation(end));
        let way = points(lay, chain).lerp(points(pose, chain), share);
        (place, from.slerp(near(from, to), share), way)
    });
    let ends: Vec<_> = ends.collect();
    let [from, to] = [lay, &*pose].map(|pose| pose.model[hips].to_scale_rotation_translation());
    let trunk = Mat4::from_scale_rotation_translation(
        to.0,
        from.1.slerp(near(from.1, to.1), share),
        from.2.lerp(to.2, share),
    );
    for joint in hips + 1..=locomotion.lasts()[hips] {
        let [from, to] = [lay.rotations[joint], pose.rotations[joint]];
        pose.rotations[joint] = from.slerp(near(from, to), share).normalize();
        pose.translations[joint] = lay.translations[joint].lerp(pose.translations[joint], share);
    }
    place(pose, parents, hips, &trunk);
    pose.globals(parents);
    for (chain, (to, turn, way)) in chains.iter().zip(ends) {
        solve(locomotion, chain, (to, turn), way, 1.0, pose);
    }
}

/// An arm as a leg's chain.
fn arm_chain(arm: &Arm) -> Leg {
    Leg {
        name: [0; 32],
        joints: [arm.joints[0], arm.joints[1], arm.joints[2], 0],
        segments: 2,
    }
}

/// Which way the middle joint of a limb points, away from the line between its ends.
fn points(pose: &Pose, chain: &Leg) -> Vec3 {
    let [top, middle] = [chain.chain()[0], chain.chain()[1]];
    let [a, b, c] = [top, middle, chain.foot()].map(|joint| pose.model_position(joint as usize));
    let along = (c - a).normalize_or(Vec3::NEG_Y);
    (b - a).reject_from_normalized(along).normalize_or_zero()
}

/// The pose of the keys.
fn keyed(locomotion: &Locomotion, back: bool, seconds: f32, pose: &mut Pose) {
    let share = ((seconds - GATHERS) / (SECONDS - GATHERS)).clamp(0.0, 1.0);
    let set = locomotion.set();
    let parents = locomotion.parents();
    crate::sample::sample(locomotion, set.idle().unwrap_or(0), 0.0, pose);
    pose.globals(parents);
    let Some(hips) = set.limbs().first().map(|limb| limb.joint as usize) else {
        return;
    };
    let ways = Ways::new(locomotion);
    let reach = locomotion.leg_reach();
    let tops = set.legs().iter().map(|leg| leg.chain()[0] as usize);
    let tops: Vec<Vec3> = tops.map(|top| pose.model_position(top)).collect();
    #[expect(clippy::cast_precision_loss, reason = "a handful of legs")]
    let middle = tops.iter().sum::<Vec3>() / tops.len() as f32;
    let two = set.legs().len() == 2 && set.arms().len() == 2;
    let key = if two {
        let keys = if back { &FROM_BACK } else { &FROM_FRONT };
        Key::through(keys, share)
    } else {
        // One on four legs stands up on all of them at once.
        let up = smooth(share);
        Key {
            hips: [0.0, 0.35 + 0.65 * up, 0.0],
            ..STOOD
        }
    };
    let stood = Stood::new(locomotion, pose);
    let [side, over, ahead] = key.hips;
    let at = ways.right * side * reach + ways.ahead * ahead * reach;
    let at = at + middle.with_y(middle.y * over);
    let tilt = ways.tilt(key.tilt);
    let tipped =
        Mat4::from_translation(at) * Mat4::from_quat(tilt) * Mat4::from_translation(-middle);
    place(pose, parents, hips, &(tipped * pose.model[hips]));
    pose.globals(parents);
    bend(locomotion, tilt, &key, ways, pose);
    let side = |place: Vec3| {
        if (place - middle).dot(ways.right) < 0.0 {
            -1.0
        } else {
            1.0
        }
    };
    for (index, leg) in set.legs().iter().enumerate() {
        let own = side(tops[index]);
        let foot = key.feet[usize::from(own < 0.0)];
        let [out, over, ahead, toes, aside, up] = if two { foot } else { [0.0; 6] };
        let (at, turn) = stood.feet[index];
        let to = at + ways.right * (own * out * reach) + ways.ahead * ahead * reach;
        let to = to + Vec3::Y * over * reach;
        let toes = Quat::from_axis_angle(ways.right, -toes.to_radians());
        let way = ways.ahead + ways.right * own * aside + Vec3::Y * up;
        solve(locomotion, leg, (to, toes * turn), way, 1.0, pose);
    }
    if !two {
        return;
    }
    for (index, arm) in set.arms().iter().enumerate() {
        let own = side(stood.hands[index].0);
        let [out, over, ahead, flat, share] = key.hands[usize::from(own < 0.0)];
        let chain = arm_chain(arm);
        let to = ways.right * (own * out) + Vec3::Y * over + ways.ahead * ahead;
        let to = to * reach + middle.with_y(0.0);
        let hangs = pose.model_rotation(chain.foot() as usize);
        // Flat on the ground, its fingers go ahead and a little out, and its thumb goes in.
        let flat_turn = stood.hands[index].1.map_or(hangs, |palm| {
            let fingers = (ways.ahead + ways.right * own * 0.5).normalize();
            let thumb = fingers.cross(Vec3::Y) * -own;
            let palms = Mat3::from_cols(thumb.cross(-fingers), thumb, -fingers);
            (Quat::from_mat3(&palms) * palm.inverse()).normalize()
        });
        let turn = hangs.slerp(near(hangs, flat_turn), flat * share);
        let way = ways.right * own * 0.7 - ways.ahead + Vec3::Y * 0.2;
        solve(locomotion, &chain, (to, turn), way, share, pose);
    }
}

/// What the limbs of a body that stands have.
struct Stood {
    /// Where each foot is and how it is turned.
    feet: Vec<(Vec3, Quat)>,
    /// Where each hand is, and the frame of its palm in its joint's.
    hands: Vec<(Vec3, Option<Quat>)>,
}

impl Stood {
    fn new(locomotion: &Locomotion, pose: &Pose) -> Self {
        let set = locomotion.set();
        let feet = set.legs().iter().map(|leg| {
            let foot = leg.foot() as usize;
            (pose.model_position(foot), pose.model_rotation(foot))
        });
        let hands = set.arms().iter().map(|arm| {
            let hand = arm.joints[2];
            let palm = set.sockets().iter().find(|own| own.joint == hand);
            let palm = palm.map(|own| Quat::from_array(own.turn));
            (pose.model_position(hand as usize), palm)
        });
        Self {
            feet: feet.collect(),
            hands: hands.collect(),
        }
    }
}

/// Give a joint a matrix in the model's space.
fn place(pose: &mut Pose, parents: &[Option<usize>], joint: usize, model: &Mat4) {
    let above = parents[joint].map_or(Mat4::IDENTITY, |parent| pose.model[parent]);
    let (scale, turn, at) = (above.inverse() * *model).to_scale_rotation_translation();
    pose.scales[joint] = scale;
    pose.rotations[joint] = turn.normalize();
    pose.translations[joint] = at;
}

/// Bend the back and the neck, each joint by its share.
fn bend(locomotion: &Locomotion, tilt: Quat, key: &Key, ways: Ways, pose: &mut Pose) {
    let set = locomotion.set();
    let parents = locomotion.parents();
    let [curl, twist, nod] = key.back;
    let mut turn_by = |joint: usize, ahead: f32, left: f32| {
        let by = tilt
            * Quat::from_axis_angle(ways.right, -ahead.to_radians())
            * Quat::from_rotation_y(left.to_radians())
            * tilt.inverse();
        let above = parents[joint].map_or(Quat::IDENTITY, |up| pose.model_rotation(up));
        pose.rotations[joint] = (above.inverse() * by * above * pose.rotations[joint]).normalize();
        pose.globals_of(parents, joint..=locomotion.lasts()[joint]);
    };
    let torso = set.torso();
    let count = f32::from(u8::try_from(torso.len()).unwrap_or(u8::MAX)).max(1.0);
    for &joint in torso {
        turn_by(joint as usize, curl / count, twist / count);
    }
    let neck = set.limbs().iter();
    let neck = neck.filter(|limb| LimbKind::stored(limb.kind) == Some(LimbKind::Head));
    for limb in neck {
        turn_by(limb.joint as usize, nod, 0.0);
    }
}

/// `to` on the short way round from `from`.
fn near(from: Quat, to: Quat) -> Quat {
    if from.dot(to) < 0.0 { -to } else { to }
}

/// Bring the end of a limb of two bones `share` of the way to a place, with its middle joint the
/// `way` it is to point.
fn solve(
    locomotion: &Locomotion,
    limb: &Leg,
    (to, turn): (Vec3, Quat),
    way: Vec3,
    share: f32,
    pose: &mut Pose,
) {
    if share <= 0.0 {
        return;
    }
    let parents = locomotion.parents();
    let chain = limb.chain();
    let [top, middle] = [chain[0], chain[1]].map(|joint| joint as usize);
    let end = limb.foot() as usize;
    let [a, b, c] = [top, middle, end].map(|joint| pose.model_position(joint));
    let (upper, lower) = (a.distance(b), b.distance(c));
    let target = c.lerp(to, share);
    let away = (target - a).normalize_or(Vec3::NEG_Y);
    let far = a.distance(target);
    let far = far.clamp((upper - lower).abs() * 1.02 + 1e-4, (upper + lower) * 0.998);
    let bends = (way.reject_from_normalized(away)).normalize_or(away.any_orthonormal_vector());
    let along = (upper * upper + far * far - lower * lower) / (2.0 * far);
    let out = (upper * upper - along * along).max(0.0).sqrt();
    let knee = a + away * along + bends * out;
    let ends = a + away * far;
    let hinge =
        |a: Vec3, b: Vec3, c: Vec3, else_way: Vec3| (c - a).cross(b - a).normalize_or(else_way);
    let new_hinge = (ends - a).cross(bends).normalize_or(Vec3::X);
    // One that hangs straight bends the way it is to.
    let old_hinge = hinge(a, b, c, {
        let long = (c - a).normalize_or(Vec3::NEG_Y);
        let old = way.reject_from_normalized(long);
        long.cross(old).normalize_or(new_hinge)
    });
    let frame = |bone: Vec3, hinge: Vec3| {
        let bone = bone.normalize_or(Vec3::NEG_Y);
        let hinge = hinge
            .reject_from_normalized(bone)
            .normalize_or(bone.any_orthonormal_vector());
        Quat::from_mat3(&Mat3::from_cols(bone, hinge, bone.cross(hinge)))
    };
    let turned = |from: Vec3, to: Vec3| frame(to, new_hinge) * frame(from, old_hinge).inverse();
    let lasts = locomotion.lasts();
    let [top_turn, middle_turn] = [top, middle].map(|joint| {
        let (_, turn, _) = pose.model[joint].to_scale_rotation_translation();
        turn
    });
    set(
        pose,
        parents,
        top,
        turned(b - a, knee - a) * top_turn,
        lasts[top],
    );
    set(
        pose,
        parents,
        middle,
        turned(c - b, ends - knee) * middle_turn,
        lasts[middle],
    );
    set(pose, parents, end, turn, lasts[end]);
}

/// Turn a joint to a rotation in the model's space, with all that hangs from it.
fn set(pose: &mut Pose, parents: &[Option<usize>], joint: usize, model: Quat, last: usize) {
    let above = parents[joint].map_or(Quat::IDENTITY, |up| pose.model_rotation(up));
    pose.rotations[joint] = (above.inverse() * model).normalize();
    pose.globals_of(parents, joint..=last);
}
