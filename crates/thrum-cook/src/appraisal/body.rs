//! What a model's bones are taken for, the way it faces, and what its clips do.

use glam::{Mat4, Vec3};
use thrum_asset::animation::JointTransform;

use super::{BodyPart, Facing, Plays, Seen, axis};
use crate::{
    figure::{above, named, report::row, words},
    locomotion::{Skeleton, at_rest, globals},
    rig::Posed,
};

/// How many poses of a clip are looked at for the box it fills.
const POSES: usize = 24;
/// How many vertices are followed through them.
const FOLLOWED: usize = 4096;
/// A clip leads back to its start when no joint is further from it than this share of the size.
const CLOSE: f32 = 0.01;

/// Parts that a model may have besides legs, each by the words that name its bones.
const PARTS: [(&str, &[&str]); 7] = [
    ("arm", &["arm", "elbow", "shoulder", "clavicle"]),
    ("hand", &["hand", "wrist"]),
    ("head", &["head"]),
    ("neck", &["neck"]),
    ("spine", &["spine", "chest", "torso"]),
    ("tail", &["tail"]),
    ("wing", &["wing"]),
];

impl Seen<'_> {
    pub(super) fn body(&self) -> (Vec<BodyPart>, Facing) {
        let nothing = Facing {
            way: "-z",
            from: "nothing",
        };
        let Some(posed) = self.posed else {
            return (Vec::new(), nothing);
        };
        let skeleton = &posed.skeleton;
        let rest = at_rest(&skeleton.joints);
        let mut body = Vec::new();
        let gaits = posed.gaits.as_ref();
        for leg in gaits.iter().flat_map(|gaits| &gaits.set.legs) {
            let bone = |&joint: &u32| skeleton.names[joint as usize].clone();
            body.push(BodyPart {
                part: "leg",
                bones: leg.chain().iter().map(bone).collect(),
                from: "shape",
            });
        }
        if body.is_empty() {
            body.extend(legs_by_name(skeleton));
        }
        for (part, names) in PARTS {
            let is = |joint: usize| {
                named(skeleton, joint, names)
                    && !is_digit(skeleton, joint)
                    && !named(skeleton, joint, &["armature"])
            };
            // The arm's bones end at the hand, and a hand is named once.
            let is = |joint: usize| {
                is(joint) && (part != "arm" || !named(skeleton, joint, &["hand", "wrist"]))
            };
            let mut chains = Vec::<Vec<usize>>::new();
            for joint in (1..skeleton.joints.len()).filter(|joint| is(*joint)) {
                let up = above(skeleton, joint);
                let chain = chains.iter_mut().find(|chain| chain.last() == up.as_ref());
                match chain {
                    Some(chain) => chain.push(joint),
                    None => chains.push(vec![joint]),
                }
            }
            body.extend(chains.into_iter().map(|chain| {
                BodyPart {
                    part,
                    bones: chain
                        .iter()
                        .map(|joint| skeleton.names[*joint].clone())
                        .collect(),
                    from: "name",
                }
            }));
        }
        body.extend(self.model.cloths.iter().map(|cloth| BodyPart {
            part: "cloth",
            bones: vec![cloth.clone()],
            from: "name",
        }));
        let forward = gaits
            .filter(|gaits| gaits.missing.is_none())
            .and_then(|gaits| gaits.set.forward);
        let faces = if let Some(forward) = forward {
            Facing {
                way: axis(Vec3::from(forward)),
                from: "gait",
            }
        } else if let Some(way) = feet(skeleton, &rest) {
            Facing {
                way: axis(way),
                from: "feet",
            }
        } else if let Some(way) = sides(skeleton, &rest) {
            Facing {
                way: axis(way),
                from: "sides",
            }
        } else {
            nothing
        };
        (body, faces)
    }

    pub(super) fn clips(&self) -> Vec<Plays> {
        let Some(posed) = self.posed else {
            return Vec::new();
        };
        let gaits = posed.gaits.as_ref();
        let size = self.surface.size().max_element();
        let followed = followed(posed);
        self.model
            .clips
            .iter()
            .enumerate()
            .zip(&posed.clips)
            .map(|((index, clip), (seconds, poses))| {
                let row = row(&clip.name, index, *seconds, gaits);
                let (low, high) = filled(posed, &followed, poses);
                Plays {
                    name: clip.name.clone(),
                    seconds: *seconds,
                    used_as: row.used_as,
                    speed: row.speed,
                    loops: leads_back(&posed.skeleton, poses, size),
                    lowest: low.y,
                    low: low.to_array(),
                    high: high.to_array(),
                }
            })
            .collect()
    }
}

fn is_digit(skeleton: &Skeleton, joint: usize) -> bool {
    const DIGITS: [&str; 7] = [
        "finger", "thumb", "index", "middle", "ring", "pinky", "little",
    ];
    named(skeleton, joint, &DIGITS)
}

/// Legs of a model that no gait shows them by: the bones that end in one named for a foot.
fn legs_by_name(skeleton: &Skeleton) -> Vec<BodyPart> {
    let foot = |joint: usize| named(skeleton, joint, &["foot", "ankle", "hoof", "paw"]);
    (1..skeleton.joints.len())
        .filter(|&joint| foot(joint) && above(skeleton, joint).is_none_or(|up| !foot(up)))
        .map(|joint| {
            let mut chain = vec![skeleton.names[joint].clone()];
            let mut up = above(skeleton, joint);
            for _ in 0..2 {
                let Some(here) = up else { break };
                chain.push(skeleton.names[here].clone());
                up = above(skeleton, here);
            }
            chain.reverse();
            BodyPart {
                part: "leg",
                bones: chain,
                from: "name",
            }
        })
        .collect()
}

/// The way from the ankles to the toes.
fn feet(skeleton: &Skeleton, rest: &[Mat4]) -> Option<Vec3> {
    let place = |joint: usize| rest[joint].w_axis.truncate();
    let way = (1..rest.len())
        .filter(|&joint| named(skeleton, joint, &["toe", "ball"]))
        .filter_map(|joint| Some(place(joint) - place(above(skeleton, joint)?)))
        .sum::<Vec3>();
    let level = Vec3::new(way.x, 0.0, way.z);
    (level.length() > 0.01).then_some(level)
}

/// Ahead of a body whose bones are named for its left and its right.
fn sides(skeleton: &Skeleton, rest: &[Mat4]) -> Option<Vec3> {
    let mut left = Vec3::ZERO;
    for joint in 1..rest.len() {
        let sign = words(&skeleton.names[joint])
            .iter()
            .find_map(|word| match &**word {
                "l" | "left" => Some(1.0),
                "r" | "right" => Some(-1.0),
                _ => None,
            });
        left += rest[joint].w_axis.truncate() * sign.unwrap_or(0.0);
    }
    let ahead = left.cross(Vec3::Y);
    (ahead.length() > 0.01).then_some(ahead)
}

/// Vertices that tell where a model is: some of all, and those it stands on.
fn followed(posed: &Posed) -> Vec<usize> {
    let vertices = &posed.vertices;
    let heights = || vertices.iter().map(|vertex| vertex.position[1]);
    let low = heights().fold(f32::INFINITY, f32::min);
    let high = heights().fold(f32::NEG_INFINITY, f32::max);
    let sole = low + (high - low) * 0.02;
    let step = vertices.len().div_ceil(FOLLOWED).max(1);
    let stood = heights()
        .enumerate()
        .filter(|(_, height)| *height <= sole)
        .map(|(index, _)| index)
        .take(FOLLOWED);
    let mut followed: Vec<_> = (0..vertices.len()).step_by(step).chain(stood).collect();
    followed.sort_unstable();
    followed.dedup();
    followed
}

/// The box that a clip fills.
fn filled(posed: &Posed, followed: &[usize], poses: &[JointTransform]) -> (Vec3, Vec3) {
    let joints = &posed.skeleton.joints;
    let count = poses.len() / joints.len();
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for frame in poses
        .chunks_exact(joints.len())
        .step_by(count.div_ceil(POSES).max(1))
    {
        let palette: Vec<Mat4> = globals(joints, frame)
            .into_iter()
            .zip(joints)
            .map(|(global, joint)| global * Mat4::from_cols_array_2d(&joint.inverse_bind))
            .collect();
        for index in followed {
            let vertex = &posed.vertices[*index];
            let at = Vec3::from(vertex.position);
            let moved: Vec3 = vertex
                .joints
                .iter()
                .zip(vertex.weights)
                .map(|(joint, weight)| palette[*joint as usize].transform_point3(at) * weight)
                .sum();
            low = low.min(moved);
            high = high.max(moved);
        }
    }
    (low, high)
}

/// Whether the last pose is the first one again, or a step before it.
fn leads_back(skeleton: &Skeleton, poses: &[JointTransform], size: f32) -> bool {
    let joints = &skeleton.joints;
    let places =
        |frame: &[JointTransform]| {
            let globals = globals(joints, frame);
            // Joint 0 is the origin. A walk may carry the body along: where it is does not count.
            let top = globals
                .get(1)
                .map_or(Vec3::ZERO, |top| top.w_axis.truncate());
            let along = Vec3::new(top.x, 0.0, top.z);
            let mut places: Vec<_> = globals
                .iter()
                .skip(1)
                .map(|global| global.w_axis.truncate() - along)
                .collect();
            // Where a point beside the last joint is tells a turn that moves no other joint.
            places.extend(globals.iter().skip(1).map(|global| {
                global.transform_vector3(Vec3::ONE).normalize_or_zero() * size * 0.05
            }));
            places
        };
    let far = |one: &[Vec3], other: &[Vec3]| {
        let far = one.iter().zip(other).map(|(a, b)| a.distance(*b));
        far.fold(0.0, f32::max)
    };
    let frames: Vec<_> = poses.chunks_exact(joints.len()).map(places).collect();
    let [first, .., last] = &frames[..] else {
        return true;
    };
    let mut steps: Vec<_> = frames
        .windows(2)
        .map(|pair| far(&pair[0], &pair[1]))
        .collect();
    steps.sort_unstable_by(f32::total_cmp);
    let whole = frames.iter().map(|frame| far(first, frame));
    let whole = whole.fold(0.0, f32::max);
    let gap = far(first, last);
    let step = steps[steps.len() / 2];
    gap <= size * CLOSE || (gap <= step * 1.5 && gap < whole * 0.25)
}
