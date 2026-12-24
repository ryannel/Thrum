//! A figure's product: the set of gaits of a glTF model that stands and walks, found by the names
//! of its clips and the shape of its skeleton.
//!
//! The file says nothing else, so everything here is found: which clips are the idle and the
//! gaits, which bones are the legs, and which way the model faces. The way is read from the feet,
//! since a foot on the ground is carried against the way the body goes.

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{
    JointTransform, LocomotionParts, LocomotionSet, MAX_FEET, NAME_BYTES,
};

use crate::CookError;
use crate::animation::AxisConversion;
use crate::locomotion::{
    Skeleton, Source, SourceBend, SourceClip, SourceFoot, SourceGait, Transform, assemble, at_rest,
    globals,
};

/// Version of what this finds. It joins the product's key.
pub(crate) const VERSION: u32 = 2;
/// How far a turn at full rate bends the spine, in radians over its joints together.
const SPINE_BEND: f32 = 0.35;
/// How far one joint of the spine bends into a turn, in radians.
const SPINE_LIMIT: f32 = 0.3;
/// Hips that travel further than this share of the leg's length in a gait's clip travel with it.
const TRAVEL_SHARE: f32 = 0.1;

/// What a clip's name says it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Use {
    Idle,
    /// A way of going, by its place in [`GAITS`].
    Gait(usize),
}

/// The words that name a gait, each with the forms that count as it.
const GAITS: [&[&str]; 7] = [
    &["walk", "walking"],
    &["jog", "jogging"],
    &["run", "running"],
    &["sprint", "sprinting"],
    &["trot", "trotting"],
    &["canter", "cantering"],
    &["gallop", "galloping"],
];

/// The words of a clip's name in small letters, without the exporter's prefix or `loop`.
pub(crate) fn words(name: &str) -> Vec<String> {
    let name = name.rsplit('|').next().unwrap_or(name);
    let mut words = vec![String::new()];
    let mut before = ' ';
    for letter in name.chars() {
        if !letter.is_alphanumeric() || (letter.is_uppercase() && before.is_lowercase()) {
            words.push(String::new());
        }
        if letter.is_alphanumeric()
            && let Some(word) = words.last_mut()
        {
            word.extend(letter.to_lowercase());
        }
        before = letter;
    }
    words.retain(|word| !word.is_empty() && word != "loop");
    words
}

/// What a clip called `name` is for, and which of several such clips it is: a plain name comes
/// before one that ends in a letter, and those go by letter. Any other word makes it a clip of
/// its own.
fn used_for(name: &str) -> Option<(Use, String)> {
    let words = words(name);
    let (first, rest) = words.split_first()?;
    let kind = if first == "idle" {
        Use::Idle
    } else {
        Use::Gait(GAITS.iter().position(|names| names.contains(&&**first))?)
    };
    let rest = match rest {
        [way, rest @ ..] if kind != Use::Idle && matches!(&**way, "fwd" | "forward") => rest,
        rest => rest,
    };
    match rest {
        [] => Some((kind, String::new())),
        [letter] if letter.len() == 1 => Some((kind, letter.clone())),
        _ => None,
    }
}

/// The idle and the gaits among clips of these names, as places in the list. `None` without an
/// idle and at least one gait.
pub(crate) fn chosen<'n>(names: impl Iterator<Item = &'n str>) -> Option<Vec<(usize, Use)>> {
    let mut found: Vec<(Use, String, usize)> = names
        .enumerate()
        .filter_map(|(index, name)| used_for(name).map(|(kind, which)| (kind, which, index)))
        .collect();
    found.sort();
    found.dedup_by_key(|(kind, ..)| *kind);
    let gaits = found.iter().any(|(kind, ..)| *kind != Use::Idle);
    (gaits && found.first().is_some_and(|(kind, ..)| *kind == Use::Idle)).then(|| {
        found
            .into_iter()
            .map(|(kind, _, index)| (index, kind))
            .collect()
    })
}

/// What a model with clips of these names lacks to walk as a figure, or `None` for one that has it.
pub(crate) fn lacks<'n>(names: impl Iterator<Item = &'n str>) -> Option<&'static str> {
    let (mut idle, mut gait, mut any) = (false, false, false);
    for name in names {
        any = true;
        match used_for(name) {
            Some((Use::Idle, _)) => idle = true,
            Some((Use::Gait(_), _)) => gait = true,
            None => {}
        }
    }
    match (idle, gait) {
        (true, true) => None,
        (true, false) => Some("it has no clip of a gait, such as Walk or Run"),
        (false, true) => Some("it has no clip called Idle"),
        (false, false) if any => {
            Some("it has no clip called Idle and none of a gait, such as Walk")
        }
        (false, false) => Some("it has no clips"),
    }
}

/// One clip of a model: seconds, and its poses with the last at its end.
pub(crate) struct Motion<'m> {
    pub(crate) name: &'m str,
    pub(crate) seconds: f32,
    pub(crate) poses: &'m [JointTransform],
}

/// The set of `clips` on `skeleton`, where `chosen` says what they are for.
///
/// # Errors
/// The model has no legs to find, or a gait whose feet never stand: one sentence for its maker.
pub(crate) fn find(
    skeleton: &Skeleton,
    clips: &[Motion<'_>],
    chosen: &[(usize, Use)],
) -> Result<LocomotionParts, CookError> {
    let count = skeleton.joints.len();
    let rest = at_rest(&skeleton.joints);
    let mut loops: Vec<(Use, &Motion<'_>, Vec<Vec<JointTransform>>)> = chosen
        .iter()
        .map(|&(index, kind)| (kind, &clips[index], frames(&clips[index], count)))
        .collect();
    let legs = legs(skeleton, &rest, &loops);
    if legs.is_empty() {
        return Err(CookError::Source(
            "no legs were found: a leg is a run of three bones, thigh, shin and foot, whose foot \
             is lowest at rest and moves in the walk"
                .into(),
        ));
    }
    let mut front = Vec3::ZERO;
    for (kind, _, frames) in &mut loops {
        if *kind != Use::Idle {
            front += stand(skeleton, &rest, &legs, frames);
        }
        front -= sweep(skeleton, &legs, frames);
    }
    let front = straight(front);

    let feet = legs.iter().map(|chain| SourceFoot {
        name: skeleton.names[chain[2]].clone(),
        chain: chain
            .iter()
            .map(|&joint| skeleton.names[joint].clone())
            .collect(),
    });
    let spine = spine(skeleton);
    let share = 1.0 / spine.len().max(1) as f32;
    let source = Source {
        idle: loops
            .iter()
            .find(|(kind, ..)| *kind == Use::Idle)
            .map(|(_, clip, _)| title(clip.name)),
        gaits: loops
            .iter()
            .filter(|(kind, ..)| *kind != Use::Idle)
            .map(|(_, clip, _)| SourceGait {
                clip: title(clip.name),
                band: None,
            })
            .collect(),
        feet: feet.collect(),
        bend: spine
            .into_iter()
            .map(|joint| SourceBend {
                joint: skeleton.names[joint].clone(),
                share: share * SPINE_BEND,
                limit: SPINE_LIMIT,
            })
            .collect(),
        clips: loops
            .iter()
            .map(|(_, clip, frames)| {
                let closed = clip.poses.len() / count > frames.len();
                let steps = (clip.poses.len() / count).max(2) as f32 - 1.0;
                let seconds = if closed {
                    clip.seconds
                } else {
                    clip.seconds * (steps + 1.0) / steps
                };
                let clip_poses = frames.iter().map(|frame| {
                    let local = |t: &JointTransform| Transform(t.translation, t.rotation, t.scale);
                    frame.iter().map(local).collect()
                });
                let source = SourceClip {
                    joints: skeleton.names.clone(),
                    duration: seconds,
                    poses: clip_poses.collect(),
                };
                (title(clip.name), source)
            })
            .collect(),
        ..Source::default()
    };
    assemble(&source, skeleton, AxisConversion::None, Some(front))
}

/// `parts` as a product, checked by opening it.
pub(crate) fn encode(parts: &LocomotionParts) -> Result<Vec<u8>, CookError> {
    let bytes = LocomotionSet::encode(parts);
    LocomotionSet::open(thrum_asset::ProductBytes::copy_from(&bytes))?;
    Ok(bytes)
}

/// The product of a model whose clips are named like a figure's and that is not one: a set that
/// only stands, without legs.
pub(crate) fn standing(
    skeleton: &Skeleton,
    clips: &[Motion<'_>],
    chosen: &[(usize, Use)],
) -> Result<LocomotionParts, CookError> {
    let (index, _) = chosen[0];
    let clip = &clips[index];
    let count = skeleton.joints.len();
    let poses = frames(clip, count);
    let source = SourceClip {
        joints: skeleton.names.clone(),
        duration: clip.seconds,
        poses: poses
            .iter()
            .map(|frame| {
                let local = |t: &JointTransform| Transform(t.translation, t.rotation, t.scale);
                frame.iter().map(local).collect()
            })
            .collect(),
    };
    let source = Source {
        idle: Some(title(clip.name)),
        clips: std::iter::once((title(clip.name), source)).collect(),
        ..Source::default()
    };
    assemble(&source, skeleton, AxisConversion::None, Some(Vec3::Z))
}

/// A clip's name as a set holds it: a long one without its exporter's prefix, or two clips under one
/// long prefix would be cut to the same name.
pub(crate) fn title(name: &str) -> String {
    let own = name.rsplit('|').next().unwrap_or(name);
    let name = if name.len() > NAME_BYTES { own } else { name };
    let mut end = name.len().min(NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

/// A clip's frames for a loop, whose last leads to its first: without the last of a clip that
/// ends as it begins.
fn frames(clip: &Motion<'_>, joints: usize) -> Vec<Vec<JointTransform>> {
    let mut frames: Vec<_> = clip.poses.chunks_exact(joints).map(<[_]>::to_vec).collect();
    if frames.len() > 1 {
        let (first, last) = (&frames[0], &frames[frames.len() - 1]);
        let same = first.iter().zip(last).all(|(a, b)| {
            let turn = Quat::from_array(a.rotation).dot(Quat::from_array(b.rotation));
            turn.abs() > 0.999_9
        });
        if same {
            frames.pop();
        }
    }
    frames
}

/// The parent of `joint`, but for the origin's.
fn above(skeleton: &Skeleton, joint: usize) -> Option<usize> {
    let parent = skeleton.joints[joint].parent as usize;
    (joint > 0 && parent > 0).then_some(parent)
}

fn named(skeleton: &Skeleton, joint: usize, parts: &[&str]) -> bool {
    let name = skeleton.names[joint].to_lowercase();
    let helper = words(&skeleton.names[joint]).iter().any(|word| {
        matches!(
            &**word,
            "ik" | "ctrl" | "control" | "pole" | "target" | "roll" | "end"
        )
    });
    !helper && parts.iter().any(|part| name.contains(part))
}

/// The legs: thigh, shin and foot, by the names of the feet, and without those by which chains end
/// lowest at rest and move in the gaits.
fn legs(
    skeleton: &Skeleton,
    rest: &[Mat4],
    loops: &[(Use, &Motion<'_>, Vec<Vec<JointTransform>>)],
) -> Vec<[usize; 3]> {
    let count = rest.len();
    let place = |joint: usize| rest[joint].w_axis.truncate();
    let heights = || (1..count).map(|joint| place(joint).y);
    let low = heights().fold(f32::INFINITY, f32::min);
    let height = heights().fold(f32::NEG_INFINITY, f32::max) - low;
    // The three bones a foot hangs from, over any that adds no length.
    let chain = |foot: usize| {
        let shin = above(skeleton, foot)?;
        let thigh = above(skeleton, shin)?;
        let least = height * 0.02;
        (place(thigh).distance(place(shin)) > least && place(shin).distance(place(foot)) > least)
            .then_some([thigh, shin, foot])
    };
    // How far each joint goes, side to side and back and forth, in the gait that moves it most.
    let moves = |joint: usize| {
        loops
            .iter()
            .filter(|(kind, ..)| *kind != Use::Idle)
            .map(|(.., frames)| {
                let mut low = Vec3::INFINITY;
                let mut high = Vec3::NEG_INFINITY;
                for frame in frames {
                    let at = globals(&skeleton.joints, frame)[joint].w_axis.truncate();
                    (low, high) = (low.min(at), high.max(at));
                }
                (high - low).with_y(0.0).length()
            })
            .fold(0.0, f32::max)
    };
    let stands = |foot: usize| place(foot).y < low + height * 0.2 && moves(foot) > height * 0.05;
    let topmost = |feet: Vec<usize>| -> Vec<usize> {
        let below = |foot: &usize| {
            let mut joint = *foot;
            while let Some(parent) = above(skeleton, joint) {
                if feet.contains(&parent) {
                    return true;
                }
                joint = parent;
            }
            false
        };
        feet.iter().copied().filter(|foot| !below(foot)).collect()
    };
    let by_name =
        (1..count).filter(|&joint| named(skeleton, joint, &["foot", "ankle", "hoof", "paw"]));
    let mut feet = topmost(by_name.filter(|&joint| stands(joint)).collect());
    if feet.iter().filter_map(|&foot| chain(foot)).count() < 2 {
        // The end of a chain is the toe when the bone above it is as low, and else the foot.
        let ends = (1..count).filter(|&joint| {
            skeleton
                .joints
                .iter()
                .all(|other| other.parent as usize != joint)
                && stands(joint)
        });
        let ankle = ends.map(|end| match above(skeleton, end) {
            Some(parent) if place(parent).y < low + height * 0.12 => parent,
            _ => end,
        });
        feet = ankle.collect();
        feet.sort_unstable();
        feet.dedup();
        feet = topmost(feet);
    }
    let mut legs: Vec<_> = feet.into_iter().filter_map(chain).collect();
    // More ends than legs are toes or a skirt: the lowest pairs stand.
    legs.sort_by(|a, b| place(a[2]).y.total_cmp(&place(b[2]).y));
    legs.truncate(MAX_FEET.min(4));
    legs.sort_unstable();
    if legs.len() < 2 { Vec::new() } else { legs }
}

/// The spine: joints named for it, each above the next.
fn spine(skeleton: &Skeleton) -> Vec<usize> {
    let mut spine: Vec<usize> = Vec::new();
    for joint in 1..skeleton.joints.len() {
        if !named(
            skeleton,
            joint,
            &["spine", "chest", "torso", "neck", "head"],
        ) {
            continue;
        }
        let mut parent = above(skeleton, joint);
        while let (Some(up), Some(last)) = (parent, spine.last()) {
            if up == *last {
                break;
            }
            parent = above(skeleton, up);
        }
        if spine.is_empty() || parent.is_some() {
            spine.push(joint);
        }
    }
    spine
}

/// Keep a gait's clip in its place: straight travel from its first frame to its last is taken out
/// of the joint that carries it. Returns that travel.
fn stand(
    skeleton: &Skeleton,
    rest: &[Mat4],
    legs: &[[usize; 3]],
    frames: &mut [Vec<JointTransform>],
) -> Vec3 {
    let count = frames.len();
    if count < 2 {
        return Vec3::ZERO;
    }
    let hips = |frame: &[JointTransform]| {
        let global = globals(&skeleton.joints, frame);
        let sum: Vec3 = legs
            .iter()
            .map(|leg| global[leg[0]].w_axis.truncate())
            .sum();
        sum / legs.len() as f32
    };
    let place = |joint: usize| rest[joint].w_axis.truncate();
    let length = |leg: &[usize; 3]| {
        place(leg[0]).distance(place(leg[1])) + place(leg[1]).distance(place(leg[2]))
    };
    // The last frame leads to the first, so the whole way is one step longer.
    let steps = (count - 1) as f32;
    let travel = ((hips(&frames[count - 1]) - hips(&frames[0])) / steps * count as f32).with_y(0.0);
    let leg = legs.iter().map(length).fold(0.0, f32::max);
    if travel.length() < leg * TRAVEL_SHARE {
        return Vec3::ZERO;
    }
    // The highest joint over the legs that the clip moves.
    let mut carrier = legs[0][0];
    let mut joint = Some(legs[0][0]);
    while let Some(up) = joint {
        let at = |frame: &[JointTransform]| Vec3::from(frame[up].translation);
        let moved = at(&frames[count - 1]) - at(&frames[0]);
        let parent = rest[skeleton.joints[up].parent as usize];
        if parent.transform_vector3(moved).length() > leg * 1e-3 {
            carrier = up;
        }
        joint = above(skeleton, up);
    }
    let parent = skeleton.joints[carrier].parent as usize;
    for (step, frame) in frames.iter_mut().enumerate() {
        let gone = travel * (step as f32 / count as f32);
        let gone = globals(&skeleton.joints, frame)[parent]
            .inverse()
            .transform_vector3(gone);
        let at = &mut frame[carrier].translation;
        *at = (Vec3::from(*at) - gone).to_array();
    }
    travel
}

/// How far the feet are carried while they stand, all together.
fn sweep(skeleton: &Skeleton, legs: &[[usize; 3]], frames: &[Vec<JointTransform>]) -> Vec3 {
    let tracks: Vec<Vec<Vec3>> = frames
        .iter()
        .map(|frame| {
            let global = globals(&skeleton.joints, frame);
            legs.iter()
                .map(|leg| global[leg[2]].w_axis.truncate())
                .collect()
        })
        .collect();
    let mut swept = Vec3::ZERO;
    for leg in 0..legs.len() {
        let heights = || tracks.iter().map(|feet| feet[leg].y);
        let low = heights().fold(f32::INFINITY, f32::min);
        let high = heights().fold(f32::NEG_INFINITY, f32::max);
        for (index, feet) in tracks.iter().enumerate() {
            let next = tracks[(index + 1) % tracks.len()][leg];
            if feet[leg].y.max(next.y) < low + 0.2 * (high - low) {
                swept += (next - feet[leg]).with_y(0.0);
            }
        }
    }
    swept
}

/// The axis nearest to `way`, and glTF's own front when the feet say nothing.
fn straight(way: Vec3) -> Vec3 {
    [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X]
        .into_iter()
        .fold(Vec3::Z, |best, axis| {
            if way.dot(axis) > way.dot(best) + 1e-4 {
                axis
            } else {
                best
            }
        })
}

#[cfg(test)]
mod tests;
