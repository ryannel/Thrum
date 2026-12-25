//! A figure's product: the set of gaits of a glTF model that stands and walks, found by the names
//! of its clips and the shape of its skeleton.
//!
//! The file says nothing else, so everything here is found: which clips are the idle and the
//! gaits, which bones are the legs, and which way the model faces. The way is read from the feet,
//! since a foot on the ground is carried against the way the body goes.

use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{
    JointTransform, LocomotionParts, LocomotionSet, MAX_FEET, NAME_BYTES, SkinVertex,
};

use crate::CookError;
use crate::animation::AxisConversion;
use crate::locomotion::{
    Skeleton, Source, SourceBend, SourceClip, SourceFoot, SourceGait, SourceStance, Transform,
    assemble, at_rest, globals,
};

mod air;
mod climb;
pub(crate) mod file;
mod names;
mod parts;
pub(crate) mod report;
mod sole;
pub(crate) mod step;

use file::FigureFile;
pub(crate) use names::{NotThere, Use, chosen, lacks, stances, uses, words};
use step::{Points, Slide, Step, Way};

/// Version of what this finds. It joins the product's key.
pub(crate) const VERSION: u32 = 5;
/// How far a turn at full rate bends the spine, in radians over its joints together.
const SPINE_BEND: f32 = 0.35;
/// How far one joint of the spine bends into a turn, in radians.
const SPINE_LIMIT: f32 = 0.3;
/// Hips that travel further than this share of the leg's length in a gait's clip travel with it.
const TRAVEL_SHARE: f32 = 0.1;

/// One clip of a model: seconds, and its poses with the last at its end.
pub(crate) struct Motion<'m> {
    pub(crate) name: &'m str,
    pub(crate) seconds: f32,
    pub(crate) poses: &'m [JointTransform],
}

/// A figure found in a model.
pub(crate) struct Found {
    pub(crate) set: LocomotionParts,
    /// How the feet of each clip slide by themselves, by the clip's place in the model.
    pub(crate) slides: BTreeMap<usize, Slide>,
    /// Clips it goes without, one sentence each.
    pub(crate) notes: Vec<String>,
}

/// One clip that is used, on the way to a loop of the set.
struct Used<'m, 'c> {
    index: usize,
    /// The set it belongs to: 0 with no stance, and its stance's.
    set: usize,
    kind: Use,
    clip: &'c Motion<'m>,
    frames: Vec<Vec<JointTransform>>,
    /// Seconds from one frame to the next.
    dt: f32,
    step: Step,
}

impl Used<'_, '_> {
    fn name(&self) -> String {
        title(self.clip.name)
    }

    /// A clip that is played once, and does not lead to its own first frame.
    fn once(&self) -> bool {
        matches!(self.kind, Use::Jump | Use::Land)
    }

    fn goes(&self) -> bool {
        matches!(self.kind, Use::Gait(_) | Use::Back(_))
    }

    /// How long its frames last.
    fn seconds(&self) -> f32 {
        let steps = self.frames.len() - usize::from(self.once() && self.frames.len() > 1);
        self.dt * steps as f32
    }
}

/// The set of `clips` on `skeleton`, where `chosen` says what they are for, in the stances of these
/// names, and `skin` follows the joints as they rest. `file` names its maker's own sockets.
///
/// # Errors
/// The model has no legs to find, or a gait whose feet never stand: one sentence for its maker.
pub(crate) fn find(
    skeleton: &Skeleton,
    skin: &[SkinVertex],
    clips: &[Motion<'_>],
    (chosen, stances): (&[(usize, Use)], &[String]),
    file: Option<&FigureFile>,
) -> Result<Found, CookError> {
    let rest = at_rest(&skeleton.joints);
    let mut used: Vec<Used<'_, '_>> = chosen
        .iter()
        .map(|&(index, kind)| used(&clips[index], index, kind, rest.len()))
        .collect();
    let legs = legs(skeleton, &rest, &used);
    if legs.is_empty() {
        return Err(CookError::Source(
            "no legs were found: a leg is a run of three bones, thigh, shin and foot, whose foot \
             is lowest at rest and moves in the walk"
                .into(),
        ));
    }
    let mut front = Vec3::ZERO;
    for used in &mut used {
        match used.kind {
            Use::Gait(_) if used.set > 0 => {
                stand(skeleton, &rest, &legs, &mut used.frames);
            }
            Use::Gait(_) => {
                front += stand(skeleton, &rest, &legs, &mut used.frames);
                front -= sweep(skeleton, &legs, &used.frames);
            }
            Use::Back(_) => {
                stand(skeleton, &rest, &legs, &mut used.frames);
            }
            Use::TurnLeft | Use::TurnRight => face(skeleton, legs[0][0], &mut used.frames),
            Use::Idle if used.set == 0 => front -= sweep(skeleton, &legs, &used.frames),
            Use::Idle | Use::In(..) | Use::Jump | Use::Fall | Use::Land | Use::Climb => {}
        }
    }
    let front = straight(front);
    let place = |joint: usize| rest[joint].w_axis.truncate();
    let length = |leg: &[usize; 3]| {
        place(leg[0]).distance(place(leg[1])) + place(leg[1]).distance(place(leg[2]))
    };
    let length = legs.iter().map(length).fold(0.0, f32::max);
    let soles: Vec<_> = {
        let idle = used
            .iter()
            .find(|used| used.set == 0 && used.kind == Use::Idle);
        let stood = idle.map_or_else(
            || rest.clone(),
            |idle| globals(&skeleton.joints, &idle.frames[0]),
        );
        let goes: Vec<_> = used
            .iter()
            .filter(|used| used.set == 0 && matches!(used.kind, Use::Gait(_)))
            .flat_map(|used| &used.frames)
            .collect();
        let one = legs.len() > 2;
        legs.iter()
            .map(|leg| {
                let size = (front, length);
                sole::find(skeleton, skin, leg[2], size, &stood, &goes, one)
            })
            .collect()
    };
    let points = |frames: &[Vec<JointTransform>]| -> Vec<Vec<Points>> {
        let at = |frame: &Vec<JointTransform>| {
            let global = globals(&skeleton.joints, frame);
            let feet = legs.iter().zip(&soles);
            feet.map(|(leg, sole)| sole::points(sole, leg[2], &global))
                .collect()
        };
        frames.iter().map(at).collect()
    };
    let mut slides = BTreeMap::new();
    let mut notes = Vec::new();
    let mut kept = Vec::new();
    // The floor of a model is where its idle stands, or a clip whose feet are on another floor would
    // sink into it or float.
    for mut used in used {
        let way = match used.kind {
            Use::Idle | Use::Fall | Use::Climb | Use::In(..) => Way::Still,
            Use::Gait(_) => Way::Along(front),
            Use::Back(_) => Way::Along(-front),
            Use::TurnLeft | Use::TurnRight => Way::About,
            Use::Jump | Use::Land => Way::Once,
        };
        let found = step::find(&points(&used.frames), way, used.dt, length);
        let covers = |step: &Step| match used.kind {
            Use::Gait(_) | Use::Back(_) => step.cover > 1e-3 * length,
            Use::TurnLeft => step.cover > LEAST_TURN,
            Use::TurnRight => step.cover < -LEAST_TURN,
            _ => true,
        };
        let name = used.name();
        let step = match found {
            Ok(step) if covers(&step) => step,
            found => {
                let why = found.err().map_or_else(
                    || format!("the feet of clip '{name}' do not go the way its name says"),
                    |leg| {
                        let foot = &skeleton.names[legs[leg][2]];
                        format!("clip '{name}' has foot '{foot}' that never lands")
                    },
                );
                if used.set == 0 && matches!(used.kind, Use::Gait(_)) {
                    return Err(CookError::Source(why));
                }
                notes.push(format!("{why}, so a figure goes without it"));
                continue;
            }
        };
        used.step = step;
        if used.kind == Use::Idle || used.goes() || matches!(way, Way::About) {
            let floor = points(&[skeleton.joints.iter().map(|joint| joint.rest).collect()]);
            let floor = floor[0].iter().flatten().map(|at| at.y);
            let floor = floor.fold(f32::INFINITY, f32::min);
            raise(skeleton, legs[0][0], &mut used.frames, |_| {
                floor - used.step.stands
            });
            if let Some(slide) = step::slides(&points(&used.frames), way, used.dt, &used.step) {
                slides.insert(used.index, slide);
            }
        }
        kept.push(used);
    }
    let whole = |set: usize| {
        let has = |wanted: fn(&Use) -> bool| {
            let mut own = kept.iter().filter(|used| used.set == set);
            own.any(|used| wanted(&used.kind))
        };
        has(|kind| *kind == Use::Idle) && has(|kind| matches!(kind, Use::Gait(_)))
    };
    // A stance is left out whole, or a body in it would have no way to stand or to go.
    let whole: Vec<bool> = (0..=stances.len())
        .map(|set| set == 0 || whole(set))
        .collect();
    kept.retain(|used| whole[used.set]);
    let idle = kept
        .iter()
        .find(|used| used.set == 0 && used.kind == Use::Idle);
    if let Some(idle) = idle.filter(|_| kept.iter().all(|used| used.kind != Use::Climb)) {
        let written = climb::written(skeleton, &legs, (front, length), &idle.frames[0]);
        kept.extend(written);
    }
    air::fit(skeleton, &legs, length, &points, &mut kept);
    let mut set = assembled(skeleton, front, (&legs, stances), soles, &kept)?;
    let idle = kept
        .iter()
        .find(|used| used.set == 0 && used.kind == Use::Idle);
    let stood = idle.map_or_else(
        || rest.clone(),
        |idle| globals(&skeleton.joints, &idle.frames[0]),
    );
    let body = parts::Standing {
        skeleton,
        skin,
        stood: &stood,
        rest: &rest,
        front,
        legs: &legs,
    };
    parts::fit(&body, file, &mut set)?;
    Ok(Found { set, slides, notes })
}

/// The least a turn on the spot turns in a cycle, in radians.
const LEAST_TURN: f32 = 0.02;

/// The frames of a clip of `joints` as it is played.
fn used<'m, 'c>(clip: &'c Motion<'m>, index: usize, kind: Use, joints: usize) -> Used<'m, 'c> {
    let whole = clip.poses.len() / joints;
    let dt = clip.seconds / (whole.max(2) as f32 - 1.0);
    let (set, kind) = kind.parted();
    let mut used = Used {
        index,
        set,
        kind,
        clip,
        frames: Vec::new(),
        dt,
        step: Step::default(),
    };
    used.frames = if used.once() {
        clip.poses.chunks_exact(joints).map(<[_]>::to_vec).collect()
    } else {
        frames(clip, joints)
    };
    used
}

/// The set of clips that are ready to be its loops.
fn assembled(
    skeleton: &Skeleton,
    front: Vec3,
    (legs, stances): (&[[usize; 3]], &[String]),
    soles: Vec<thrum_asset::animation::Sole>,
    used: &[Used<'_, '_>],
) -> Result<LocomotionParts, CookError> {
    let feet = legs.iter().map(|chain| SourceFoot {
        name: skeleton.names[chain[2]].clone(),
        chain: chain
            .iter()
            .map(|&joint| skeleton.names[joint].clone())
            .collect(),
    });
    let spine = spine(skeleton);
    let share = 1.0 / spine.len().max(1) as f32;
    let named = |set: usize, wanted: fn(&Use) -> bool| {
        used.iter()
            .filter(move |used| used.set == set && wanted(&used.kind))
            .map(Used::name)
    };
    let gaits = |set, wanted| {
        named(set, wanted)
            .map(|clip| SourceGait { clip, band: None })
            .collect()
    };
    let ahead = |kind: &Use| matches!(kind, Use::Gait(_));
    let back = |kind: &Use| matches!(kind, Use::Back(_));
    let stances = stances.iter().enumerate().filter_map(|(index, name)| {
        Some(SourceStance {
            name: name.clone(),
            idle: Some(named(index + 1, |kind| *kind == Use::Idle).next()?),
            gaits: gaits(index + 1, ahead),
            back: gaits(index + 1, back),
            turns: Vec::new(),
        })
    });
    // The chest turns back where the hips turn, over the joints of the trunk that carry no leg.
    let carries = |joint: usize| {
        let mut up = above(skeleton, legs[0][0]);
        while let Some(here) = up {
            if here == joint {
                return true;
            }
            up = above(skeleton, here);
        }
        false
    };
    let trunk = |joint: &&usize| {
        !carries(**joint) && self::named(skeleton, **joint, &["spine", "chest", "torso"])
    };
    let torso: Vec<String> = spine
        .iter()
        .filter(trunk)
        .filter(|_| legs.len() == 2)
        .map(|joint| skeleton.names[*joint].clone())
        .collect();
    let source = Source {
        idle: named(0, |kind| *kind == Use::Idle).next(),
        gaits: gaits(0, ahead),
        back: gaits(0, back),
        turns: named(0, |kind| matches!(kind, Use::TurnLeft | Use::TurnRight)).collect(),
        stances: stances.collect(),
        look: parts::look(skeleton),
        activities: air::activities(used),
        feet: feet.collect(),
        bend: spine
            .iter()
            .map(|joint| SourceBend {
                joint: skeleton.names[*joint].clone(),
                share: share * SPINE_BEND,
                limit: SPINE_LIMIT,
            })
            .collect(),
        clips: used
            .iter()
            .map(|used| {
                let poses = used.frames.iter().map(|frame| {
                    let local = |t: &JointTransform| Transform(t.translation, t.rotation, t.scale);
                    frame.iter().map(local).collect()
                });
                let source = SourceClip {
                    joints: skeleton.names.clone(),
                    duration: used.seconds(),
                    poses: poses.collect(),
                };
                (used.name(), source)
            })
            .collect(),
        steps: used
            .iter()
            .map(|used| (used.name(), used.step.clone()))
            .collect(),
        soles,
        torso,
        ..Source::default()
    };
    assemble(&source, skeleton, AxisConversion::None, Some(front))
}

/// Move the whole body of every frame up by what `by` gives for it.
fn raise(
    skeleton: &Skeleton,
    thigh: usize,
    frames: &mut [Vec<JointTransform>],
    by: impl Fn(usize) -> f32,
) {
    // The joint that everything over the legs hangs from. Joint 0 is the origin and stands still.
    let mut top = thigh;
    while let Some(up) = above(skeleton, top) {
        top = up;
    }
    for (index, frame) in frames.iter_mut().enumerate() {
        frame[top].translation[1] += by(index);
    }
}

/// Keep a turn's clip facing one way: what it turns from its first frame to its last is taken out.
fn face(skeleton: &Skeleton, thigh: usize, frames: &mut [Vec<JointTransform>]) {
    let count = frames.len();
    let mut top = thigh;
    while let Some(up) = above(skeleton, top) {
        top = up;
    }
    let hips = above(skeleton, thigh).unwrap_or(thigh);
    let turned = |frame: &[JointTransform]| {
        globals(&skeleton.joints, frame)[hips]
            .to_scale_rotation_translation()
            .1
    };
    // How far it has turned since the first frame, step by step: a clip may go right round.
    let mut turns = vec![0.0_f32];
    for pair in frames.windows(2) {
        let step = turned(&pair[1]) * turned(&pair[0]).inverse();
        let step = 2.0 * step.y.atan2(step.w);
        let step = (step + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
        turns.push(turns[turns.len() - 1] + step - std::f32::consts::PI);
    }
    let whole = turns[count - 1] / (count.max(2) - 1) as f32;
    if whole.abs() * (count as f32) < 0.1 {
        return;
    }
    for (index, frame) in frames.iter_mut().enumerate() {
        let back = Quat::from_rotation_y(-whole * index as f32);
        let joint = &mut frame[top];
        joint.rotation = (back * Quat::from_array(joint.rotation)).to_array();
        joint.translation = (back * Vec3::from(joint.translation)).to_array();
    }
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
pub(crate) fn above(skeleton: &Skeleton, joint: usize) -> Option<usize> {
    let parent = skeleton.joints[joint].parent as usize;
    (joint > 0 && parent > 0).then_some(parent)
}

pub(crate) fn named(skeleton: &Skeleton, joint: usize, parts: &[&str]) -> bool {
    let name = skeleton.names[joint].to_lowercase();
    let helper = words(&skeleton.names[joint]).iter().any(|word| {
        matches!(
            &**word,
            "ik" | "ctrl" | "control" | "pole" | "target" | "roll" | "end" | "leaf"
        )
    });
    !helper && parts.iter().any(|part| name.contains(part))
}

/// The legs: thigh, shin and foot, by the names of the feet, and without those by which chains end
/// lowest at rest and move in the gaits.
fn legs(skeleton: &Skeleton, rest: &[Mat4], loops: &[Used<'_, '_>]) -> Vec<[usize; 3]> {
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
            .filter(|used| matches!(used.kind, Use::Gait(_)))
            .map(|used| {
                let mut low = Vec3::INFINITY;
                let mut high = Vec3::NEG_INFINITY;
                for frame in &used.frames {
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
pub(crate) fn straight(way: Vec3) -> Vec3 {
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
