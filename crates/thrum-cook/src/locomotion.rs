//! Locomotion sets: in-place loops on one skeleton turned into gaits, turns, contacts, matching
//! phases, legs, bending joints and a look chain. A `name.thloco` source binds the skeleton of `name.thanim`.
//! A rig's source may name further sets under stances, and activities each mapped to a clip
//! played as a loop or once (ANIMATION mechanism 8).
use std::collections::{BTreeMap, HashSet};

use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;
use thrum_asset::animation::{
    ActivityRecord, Bend, Contact, Joint, JointTransform, Leg, LocomotionParts, LocomotionSet,
    LookJoint, LoopLink, LoopRecord, MATCH_SAMPLES, MAX_BEND_LIMIT, MAX_FEET, MAX_JOINTS,
    MAX_LOOK_JOINTS, MAX_LOOK_LIMIT, MAX_POSE_ROWS, NAME_BYTES, NO_LOOP, Roll, Sole, StanceRecord,
    pack_name,
};
use thrum_asset::{ContentHash, ProductBytes};

use crate::CookError;
use crate::figure::step::{Step, reversed};

/// Height above the set's lowest foot within which a foot counts as down, in metres.
pub(crate) const CONTACT_HEIGHT: f32 = 0.005;
/// Forward speed, in metres per second, above which a low foot is still swinging.
const CONTACT_FORWARD_SPEED: f32 = 0.05;
/// Vertical speed, in metres per second, above which a low foot is lifting or landing.
const CONTACT_VERTICAL_SPEED: f32 = 0.03;
/// Smallest heading a turn on the spot must cover in one cycle.
const MIN_TURN: f32 = 0.017_453_3;
/// Candidate phases of the second gait searched for each matching phase.
const MATCH_CANDIDATES: usize = 256;

/// What a set is made of. A `.thloco` file holds one, and [`crate::figure`] finds one in a model.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    #[serde(default)]
    pub(crate) up_axis: Option<String>,
    #[serde(default)]
    pub(crate) handedness: Option<String>,
    pub(crate) clips: BTreeMap<String, SourceClip>,
    #[serde(default)]
    pub(crate) idle: Option<String>,
    #[serde(default)]
    pub(crate) gaits: Vec<SourceGait>,
    /// Gaits that go backwards. Only a figure has them.
    #[serde(skip)]
    pub(crate) back: Vec<SourceGait>,
    #[serde(default)]
    pub(crate) turns: Vec<String>,
    pub(crate) feet: Vec<SourceFoot>,
    #[serde(default)]
    pub(crate) bend: Vec<SourceBend>,
    #[serde(default)]
    pub(crate) look: Vec<SourceBend>,
    #[serde(default)]
    pub(crate) contacts: BTreeMap<String, BTreeMap<String, [f32; 2]>>,
    #[serde(default)]
    pub(crate) stances: Vec<SourceStance>,
    #[serde(default)]
    pub(crate) activities: Vec<SourceActivity>,
    /// How each clip of a figure stands on the points of its feet.
    #[serde(skip)]
    pub(crate) steps: BTreeMap<String, Step>,
    #[serde(skip)]
    pub(crate) soles: Vec<Sole>,
    /// The joints that keep the chest facing ahead while the hips turn.
    #[serde(skip)]
    pub(crate) torso: Vec<String>,
}

/// One locomotion set: an idle, travelling gaits and turns on the spot.
struct SourceSet {
    idle: Option<String>,
    gaits: Vec<SourceGait>,
    back: Vec<SourceGait>,
    turns: Vec<String>,
}

/// A further set under a named stance.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceStance {
    name: String,
    #[serde(default)]
    idle: Option<String>,
    #[serde(default)]
    gaits: Vec<SourceGait>,
    #[serde(default)]
    turns: Vec<String>,
}

/// An activity mapped to a clip, played as a loop, once or, in a figure, by the height climbed, and
/// the clip that follows one played once.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceActivity {
    pub(crate) name: String,
    pub(crate) clip: String,
    pub(crate) play: String,
    #[serde(default)]
    pub(crate) then: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceClip {
    pub(crate) joints: Vec<String>,
    pub(crate) duration: f32,
    pub(crate) poses: Vec<Vec<Transform>>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceGait {
    pub(crate) clip: String,
    #[serde(default)]
    pub(crate) band: Option<[f32; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceFoot {
    pub(crate) name: String,
    pub(crate) chain: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceBend {
    pub(crate) joint: String,
    pub(crate) share: f32,
    pub(crate) limit: f32,
}

#[derive(Deserialize)]
pub(crate) struct Transform(
    pub(crate) [f32; 3],
    pub(crate) [f32; 4],
    pub(crate) [f32; 3],
);

#[derive(Deserialize)]
struct Rig {
    joints: Vec<RigJoint>,
}

#[derive(Deserialize)]
struct RigJoint {
    name: String,
}

fn reject(reason: impl std::fmt::Display) -> CookError {
    CookError::Source(format!("locomotion: {reason}"))
}

/// Cook a `.thloco` source against its sibling `.thanim` rig.
pub(crate) fn cook(source: &[u8], rig: &[u8]) -> Result<Vec<u8>, CookError> {
    let parts = analyse(source, rig)?;
    let bytes = LocomotionSet::encode(&parts);
    LocomotionSet::open(ProductBytes::copy_from(&bytes))
        .map_err(|error| reject(format!("cooked set does not open: {error}")))?;
    Ok(bytes)
}

/// The joints of a skeleton and what they are called.
pub(crate) struct Skeleton {
    pub(crate) names: Vec<String>,
    pub(crate) joints: Vec<Joint>,
}

fn skeleton(rig: &[u8]) -> Result<Skeleton, CookError> {
    let names: Rig =
        serde_json::from_slice(rig).map_err(|error| reject(format!("skeleton source: {error}")))?;
    let joints = crate::animation::skeleton_joints(rig)?;
    Ok(Skeleton {
        names: names.joints.into_iter().map(|j| j.name).collect(),
        joints,
    })
}

struct Loop {
    name: String,
    role: u32,
    duration: f32,
    frames: Vec<Vec<JointTransform>>,
    band: Option<[f32; 2]>,
}

fn analyse(source: &[u8], rig: &[u8]) -> Result<LocomotionParts, CookError> {
    let source: Source =
        serde_json::from_slice(source).map_err(|error| reject(format!("source: {error}")))?;
    let rig_axis = crate::animation::skeleton_axis(rig)?;
    let axis = if source.up_axis.is_none() && source.handedness.is_none() {
        rig_axis
    } else {
        let parsed = crate::animation::AxisConversion::parse(
            source.up_axis.as_deref(),
            source.handedness.as_deref(),
        )?;
        if parsed != rig_axis {
            return Err(reject(format!(
                "axis convention '{}' does not match sibling skeleton '{}'",
                parsed.label().unwrap_or("Y-up"),
                rig_axis.label().unwrap_or("Y-up"),
            )));
        }
        parsed
    };
    let skeleton = skeleton(rig)?;
    let mut parts = assemble(&source, &skeleton, axis, None)?;
    bake(&mut parts, &skeleton.joints)?;
    Ok(parts)
}

/// Which frames of a loop a foot counts as down in.
struct Down {
    /// Height over the floor, in metres.
    height: f32,
    /// Vertical speed, in metres per second.
    rise: f32,
    /// How many times both may double for a foot that would never be down.
    doublings: i32,
    /// Whether each foot has its own floor in each loop. Loops made for different shoes, or by
    /// different people, do not stand at one height.
    own_floor: bool,
}

impl Down {
    /// The rule for loops this repository's scripts wrote, flat-footed and all at one height.
    const EXACT: Self = Self {
        height: CONTACT_HEIGHT,
        rise: CONTACT_VERTICAL_SPEED,
        doublings: 0,
        own_floor: false,
    };

    /// The rule for anyone's loops: as strict as a leg of this length allows.
    fn within(leg: f32) -> Self {
        Self {
            height: 0.015 * leg,
            rise: 0.1 * leg,
            doublings: 3,
            own_floor: true,
        }
    }
}

/// The sections of `source`'s set on `skeleton`, without its pose texture. The body faces
/// `front`, or without one the way joint 0's rest turns `+X`.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the source in the order the product is laid out"
)]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "frame counts are small and checked against u32 on write; phases are in 0 to 1"
)]
pub(crate) fn assemble(
    source: &Source,
    skeleton: &Skeleton,
    axis: crate::animation::AxisConversion,
    front: Option<Vec3>,
) -> Result<LocomotionParts, CookError> {
    let count = skeleton.joints.len();
    if count == 0 {
        return Err(reject("skeleton has no joints"));
    }
    if count > MAX_JOINTS {
        return Err(reject(format!(
            "pose texture has {count} joints, limit {MAX_JOINTS}"
        )));
    }
    let index = |name: &str| skeleton.names.iter().position(|n| n == name);
    let binding = *ContentHash::of(bytemuck::cast_slice(&skeleton.joints)).as_bytes();

    // Legs and bending joints.
    if source.feet.len() > MAX_FEET {
        return Err(reject(format!("more than {MAX_FEET} feet")));
    }
    let mut seen = HashSet::new();
    let mut seen_joints = HashSet::new();
    let mut legs = Vec::with_capacity(source.feet.len());
    for foot in &source.feet {
        if !seen.insert(foot.name.as_str()) {
            return Err(reject(format!("foot '{}' is named twice", foot.name)));
        }
        let segments = foot.chain.len().saturating_sub(1);
        if !(2..=3).contains(&segments) {
            return Err(reject(format!(
                "foot '{}' has a leg of {segments} segments; a leg has two or three",
                foot.name
            )));
        }
        let mut joints = [0; 4];
        for (slot, name) in foot.chain.iter().enumerate() {
            joints[slot] = index(name).ok_or_else(|| {
                reject(format!(
                    "foot '{}' names joint '{name}', which the skeleton lacks",
                    foot.name
                ))
            })? as u32;
        }
        for pair in joints[..=segments].windows(2) {
            if skeleton.joints[pair[1] as usize].parent != pair[0] {
                return Err(reject(format!(
                    "foot '{}' chain is not a parent-to-child run in the skeleton",
                    foot.name
                )));
            }
        }
        if !seen_joints.insert(joints[segments]) {
            return Err(reject(format!("foot '{}' is named twice", foot.name)));
        }
        legs.push(Leg {
            name: pack_name(&foot.name)
                .ok_or_else(|| reject(format!("foot name '{}' is empty or too long", foot.name)))?,
            joints,
            segments: segments as u32,
        });
    }
    if let Some(leg) = Leg::invalid_at_rest(&legs, &skeleton.joints) {
        return Err(reject(format!(
            "foot '{}' has unsolvable leg lengths at rest",
            leg.name()
        )));
    }
    let mut bends = Vec::with_capacity(source.bend.len());
    let mut bent = HashSet::new();
    for bend in &source.bend {
        let joint = index(&bend.joint).ok_or_else(|| {
            reject(format!(
                "bending joint '{}' is not in the skeleton",
                bend.joint
            ))
        })?;
        if !bent.insert(joint) {
            return Err(reject(format!(
                "bending joint '{}' is named twice",
                bend.joint
            )));
        }
        if !(bend.share.is_finite() && (0.0..=1.0).contains(&bend.share)) {
            return Err(reject(format!(
                "bending joint '{}' share {} is outside 0 to 1",
                bend.joint, bend.share
            )));
        }
        if !(bend.limit.is_finite() && bend.limit > 0.0 && bend.limit <= MAX_BEND_LIMIT) {
            return Err(reject(format!(
                "bending joint '{}' limit {} is outside (0, {MAX_BEND_LIMIT}] radians",
                bend.joint, bend.limit
            )));
        }
        bends.push(Bend {
            joint: joint as u32,
            share: bend.share,
            limit: bend.limit,
        });
    }

    let look = look_chain(&source.look, skeleton)?;

    // Every clip the rig plays, checked against the skeleton.
    let clip = |name: &str, role: u32, band| -> Result<Loop, CookError> {
        let clip = source
            .clips
            .get(name)
            .ok_or_else(|| reject(format!("names clip '{name}', which the set lacks")))?;
        if clip.joints != skeleton.names || clip.poses.iter().any(|frame| frame.len() != count) {
            return Err(reject(format!(
                "clip '{name}' does not share the skeleton's binding"
            )));
        }
        if pack_name(name).is_none() {
            return Err(reject(format!(
                "clip name '{name}' is empty or longer than {NAME_BYTES} bytes"
            )));
        }
        if clip.poses.is_empty() || !(clip.duration.is_finite() && clip.duration > 0.0) {
            return Err(reject(format!(
                "clip '{name}' has no frames or no duration"
            )));
        }
        let frames: Vec<Vec<JointTransform>> = clip
            .poses
            .iter()
            .map(|frame| {
                frame
                    .iter()
                    .map(|t| {
                        axis.transform(JointTransform {
                            translation: t.0,
                            rotation: t.1,
                            scale: t.2,
                        })
                    })
                    .collect()
            })
            .collect();
        let rest = skeleton.joints[0].rest;
        let heading = forward(Quat::from_array(rest.rotation).normalize());
        for frame in &frames {
            let root = frame[0];
            let root_forward = forward(Quat::from_array(root.rotation).normalize());
            if (root.translation[0] - rest.translation[0]).abs() > 1e-4
                || (root.translation[2] - rest.translation[2]).abs() > 1e-4
                || root_forward.dot(heading) < 0.999_99
            {
                return Err(reject(format!("clip '{name}' carries a travelling root")));
            }
        }
        Ok(Loop {
            name: name.to_owned(),
            role,
            duration: clip.duration,
            frames,
            band,
        })
    };

    // The rig's sets: the default, then one for each stance, each its idle, gaits and turns.
    let mut stance_names = HashSet::new();
    for stance in &source.stances {
        if pack_name(&stance.name).is_none() {
            return Err(reject(format!(
                "stance name '{}' is empty or longer than {NAME_BYTES} bytes",
                stance.name
            )));
        }
        if !stance_names.insert(stance.name.as_str()) {
            return Err(reject(format!("stance '{}' is named twice", stance.name)));
        }
    }
    let default = SourceSet {
        idle: source.idle.clone(),
        gaits: source.gaits.clone(),
        back: source.back.clone(),
        turns: source.turns.clone(),
    };
    let set_sources: Vec<SourceSet> = std::iter::once(default)
        .chain(source.stances.iter().map(|s| SourceSet {
            idle: s.idle.clone(),
            gaits: s.gaits.clone(),
            back: Vec::new(),
            turns: s.turns.clone(),
        }))
        .collect();
    let mut sets = Vec::with_capacity(set_sources.len());
    for set in &set_sources {
        sets.push(SetLoops {
            idle: set.idle.as_deref().map(|n| clip(n, 0, None)).transpose()?,
            gaits: set
                .gaits
                .iter()
                .map(|g| clip(&g.clip, 1, g.band))
                .collect::<Result<Vec<_>, _>>()?,
            back: set
                .back
                .iter()
                .map(|g| clip(&g.clip, 5, None))
                .collect::<Result<Vec<_>, _>>()?,
            turns: set
                .turns
                .iter()
                .map(|t| clip(t, 2, None))
                .collect::<Result<Vec<_>, _>>()?,
        });
    }

    // Activities, and the clips they play: each activity's clip, then each clip that follows
    // one, once each in the order first named.
    let mut activity_names = HashSet::new();
    let mut plays: Vec<(String, u32)> = Vec::new();
    let mut follows: Vec<(usize, String)> = Vec::new();
    let mut activity_clips = Vec::with_capacity(source.activities.len());
    for activity in &source.activities {
        if pack_name(&activity.name).is_none() {
            return Err(reject(format!(
                "activity name '{}' is empty or longer than {NAME_BYTES} bytes",
                activity.name
            )));
        }
        if !activity_names.insert(activity.name.as_str()) {
            return Err(reject(format!(
                "activity '{}' is named twice",
                activity.name
            )));
        }
        let role = match activity.play.as_str() {
            "loop" => 3,
            "once" => 4,
            "climb" if !source.steps.is_empty() => 6,
            other => {
                return Err(reject(format!(
                    "activity '{}' plays its clip as '{other}'; an activity plays its clip as \
                     'loop' or 'once'",
                    activity.name
                )));
            }
        };
        if let Some(then) = &activity.then {
            if role != 4 {
                return Err(reject(format!(
                    "activity '{}' names clip '{then}' to follow a loop; only a clip played \
                     once may name one",
                    activity.name
                )));
            }
            if !source.clips.contains_key(then) {
                return Err(reject(format!(
                    "activity '{}' names clip '{then}' to follow it, which the rig does not \
                     hold",
                    activity.name
                )));
            }
        }
        let slot = match plays.iter().position(|(n, _)| n == &activity.clip) {
            Some(slot) if plays[slot].1 == role => slot,
            Some(_) => {
                return Err(reject(format!(
                    "clip '{}' is played both as a loop and once",
                    activity.clip
                )));
            }
            None => {
                plays.push((activity.clip.clone(), role));
                plays.len() - 1
            }
        };
        if let Some(then) = &activity.then {
            follows.push((slot, then.clone()));
        }
        activity_clips.push(slot);
    }
    let mut links_then = vec![None; plays.len()];
    for (slot, then) in &follows {
        let target = if let Some(target) = plays.iter().position(|(n, _)| n == then) {
            target
        } else {
            plays.push((then.clone(), 3));
            plays.len() - 1
        };
        if links_then[*slot].is_some_and(|t| t != target) {
            return Err(reject(format!(
                "clip '{}' is named with two clips to follow it",
                plays[*slot].0
            )));
        }
        links_then[*slot] = Some(target);
        links_then.resize(plays.len(), None);
    }
    let activity_loops = plays
        .iter()
        .map(|(name, role)| clip(name, *role, None))
        .collect::<Result<Vec<_>, _>>()?;

    // Model-space foot tracks. The floor the feet stand on is the lowest foot of every set's
    // loops; an activity's clip is measured against the same floor.
    let rest_forward = front
        .unwrap_or_else(|| forward(Quat::from_array(skeleton.joints[0].rest.rotation).normalize()));
    let tracks = |l: &Loop| -> Vec<Vec<Vec3>> {
        l.frames
            .iter()
            .map(|frame| {
                let global = globals(&skeleton.joints, frame);
                legs.iter()
                    .map(|leg| global[leg.foot() as usize].w_axis.truncate())
                    .collect()
            })
            .collect()
    };
    let ground = sets
        .iter()
        .flat_map(SetLoops::all)
        .flat_map(&tracks)
        .flatten()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);
    let ground = if ground.is_finite() {
        ground
    } else {
        activity_loops
            .iter()
            .flat_map(&tracks)
            .flatten()
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min)
    };

    let rule = front.map_or(Down::EXACT, |_| {
        // Measured in the model's space: a rig in centimetres has its scale above the legs.
        let rest = at_rest(&skeleton.joints);
        let place = |joint: u32| rest[joint as usize].w_axis.truncate();
        let bone = |ends: &[u32]| place(ends[0]).distance(place(ends[1]));
        let length = |leg: &Leg| leg.chain().windows(2).map(bone).sum();
        Down::within(legs.iter().map(length).fold(0.0, f32::max))
    });
    let find_contacts = |l: &Loop, track: &[Vec<Vec3>]| -> Result<Vec<Contact>, CookError> {
        if let Some(step) = source.steps.get(&l.name) {
            return Ok(step.contacts.clone());
        }
        let n = track.len();
        let once = l.role == 4;
        let dt = l.duration / n.saturating_sub(usize::from(once)).max(1) as f32;
        let overrides = source.contacts.get(&l.name);
        legs.iter()
            .enumerate()
            .map(|(foot, leg)| {
                if let Some(&[start, end]) = overrides.and_then(|o| o.get(leg.name())) {
                    if !((0.0..=1.0).contains(&start) && (0.0..=1.0).contains(&end)) {
                        return Err(reject(format!(
                            "contact override for '{}' in '{}' is outside 0 to 1",
                            leg.name(),
                            l.name
                        )));
                    }
                    return Ok(Contact { start, end });
                }
                let floor = if rule.own_floor {
                    track
                        .iter()
                        .map(|feet| feet[foot].y)
                        .fold(f32::INFINITY, f32::min)
                } else {
                    ground
                };
                let stood = |doubled: i32| -> Vec<bool> {
                    let ease = 2.0_f32.powi(doubled);
                    (0..n)
                        .map(|i| {
                            let p = track[i][foot];
                            // A clip played once does not wrap: its last frame looks back.
                            let (a, b) = if once && i + 1 == n {
                                (track[i.saturating_sub(1)][foot], p)
                            } else {
                                (p, track[(i + 1) % n][foot])
                            };
                            let forward_speed = (b - a).dot(rest_forward) / dt;
                            let rise = (b.y - a.y).abs() / dt;
                            p.y <= floor + rule.height * ease
                                && rise <= rule.rise * ease
                                && (l.role != 1 || forward_speed <= CONTACT_FORWARD_SPEED)
                        })
                        .collect()
                };
                // One frame gives no step to measure a stride by.
                let down = (0..=rule.doublings)
                    .map(stood)
                    .find(|down| down.iter().filter(|down| **down).count() > 1)
                    .unwrap_or_else(|| stood(0));
                if once {
                    // The cycle fraction of frame `k` of a clip played once: its last frame
                    // is its end.
                    let at = |k: usize| k as f32 / (n - 1).max(1) as f32;
                    return Ok(longest_straight_run(&down).map_or(
                        Contact {
                            start: 0.0,
                            end: 0.0,
                        },
                        |(start, len)| Contact {
                            start: at(start),
                            end: if start + len == n {
                                1.0
                            } else {
                                at(start + len)
                            },
                        },
                    ));
                }
                match longest_run(&down) {
                    Some((_, len)) if len == n => Ok(Contact {
                        start: 0.0,
                        end: 1.0,
                    }),
                    Some((start, len)) => Ok(Contact {
                        start: start as f32 / n as f32,
                        end: ((start + len) % n) as f32 / n as f32,
                    }),
                    // An activity's foot may stay off the ground, as a lying animal's does.
                    None if l.role == 3 => Ok(Contact {
                        start: 0.0,
                        end: 0.0,
                    }),
                    None => Err(reject(format!(
                        "gait '{}' has foot '{}' that never lands",
                        l.name,
                        leg.name()
                    ))),
                }
            })
            .collect()
    };

    // Stride or turn angle from the planted feet's travel: the median step of a planted foot
    // between frames, over the whole cycle. The median ignores the frames at either end of a
    // contact, where a foot eases into or out of its swing.
    let planted_sweep =
        |track: &[Vec<Vec3>], contacts: &[Contact], measure: &dyn Fn(Vec3, Vec3) -> f32| {
            let n = track.len();
            let mut steps = Vec::new();
            for (foot, contact) in contacts.iter().enumerate() {
                let duty = contact.duty();
                if duty >= 1.0 || duty <= 0.0 {
                    continue;
                }
                let first = (contact.start * n as f32).round() as usize % n;
                let frames = (duty * n as f32).round() as usize;
                for k in 0..frames.saturating_sub(1) {
                    let a = track[(first + k) % n][foot];
                    let b = track[(first + k + 1) % n][foot];
                    steps.push(measure(a, b));
                }
            }
            if steps.is_empty() {
                return 0.0;
            }
            steps.sort_by(f32::total_cmp);
            steps[steps.len() / 2] * n as f32
        };

    // Each set laid out in product order: idle, travelling gaits by own speed, turns.
    let mut cooked: Vec<Cooked> = Vec::new();
    let mut set_idles = Vec::with_capacity(sets.len());
    for (set_index, set) in sets.into_iter().enumerate() {
        let set_index = set_index as u32;
        set_idles.push(set.idle.as_ref().map(|_| cooked.len() as u32));
        if let Some(idle) = set.idle {
            let contacts = find_contacts(&idle, &tracks(&idle))?;
            cooked.push(Cooked::new(idle, set_index, 0.0, 0.0, [0.0; 2], contacts));
        }
        let first_gait = cooked.len();
        let mut gaits = Vec::with_capacity(set.gaits.len());
        for l in set.gaits {
            let track = tracks(&l);
            let contacts = find_contacts(&l, &track)?;
            let stride = source.steps.get(&l.name).map_or_else(
                || -planted_sweep(&track, &contacts, &|a, b| (b - a).dot(rest_forward)),
                |step| step.cover,
            );
            if !(stride.is_finite() && stride > 1e-4) {
                return Err(reject(format!("gait '{}' covers no ground", l.name)));
            }
            gaits.push((l, stride, contacts));
        }
        gaits.sort_by(|a, b| (a.1 / a.0.duration).total_cmp(&(b.1 / b.0.duration)));
        // Bands: each gait serves the speeds round its own, split at the geometric mean.
        let speeds: Vec<f32> = gaits.iter().map(|(l, s, _)| s / l.duration).collect();
        let last = gaits.len().saturating_sub(1);
        for (i, (l, stride, contacts)) in gaits.into_iter().enumerate() {
            let band = l.band.unwrap_or_else(|| {
                let low = if i == 0 {
                    0.25 * speeds[0]
                } else {
                    (speeds[i - 1] * speeds[i]).sqrt()
                };
                let high = if i == last {
                    2.0 * speeds[i]
                } else {
                    (speeds[i] * speeds[i + 1]).sqrt()
                };
                [low, high]
            });
            if !(band[0].is_finite() && band[1].is_finite() && 0.0 <= band[0] && band[0] < band[1])
            {
                return Err(reject(format!("gait '{}' band is empty", l.name)));
            }
            cooked.push(Cooked::new(l, set_index, stride, 0.0, band, contacts));
        }
        if !source.soles.is_empty() {
            let ahead = first_gait..cooked.len();
            backwards(set.back, source, &mut cooked, ahead);
        }
        for l in set.turns {
            let track = tracks(&l);
            let contacts = find_contacts(&l, &track)?;
            // A point's yaw about up is atan2(-z, x), so a left turn (positive yaw) sweeps
            // planted feet backwards round the root.
            let swept = || {
                -planted_sweep(&track, &contacts, &|a, b| {
                    let yaw = |p: Vec3| (-p.z).atan2(p.x);
                    let d = yaw(b) - yaw(a);
                    (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI
                })
            };
            let step = source.steps.get(&l.name);
            let heading = step.map_or_else(swept, |step| step.cover);
            if !(heading.is_finite() && heading.abs() >= MIN_TURN) {
                return Err(reject(format!("turn '{}' covers no heading", l.name)));
            }
            cooked.push(Cooked::new(
                l,
                set_index,
                heading.abs(),
                heading.signum(),
                [0.0; 2],
                contacts,
            ));
        }
    }
    let first_activity = cooked.len();
    for l in activity_loops {
        let contacts = find_contacts(&l, &tracks(&l))?;
        let climbs = source.steps.get(&l.name).filter(|_| l.role == 6);
        let cover = climbs.map_or(0.0, |step| step.cover);
        cooked.push(Cooked::new(l, 0, cover, 0.0, [0.0; 2], contacts));
    }
    if cooked.is_empty() {
        return Err(reject("the rig plays no clip"));
    }

    // Matching phases between every ordered pair of travelling gaits, across the sets.
    let travel: Vec<&Cooked> = cooked
        .iter()
        .filter(|c| matches!(c.clip.role, 1 | 5))
        .collect();
    let mut matching = Vec::new();
    for (a, from) in travel.iter().enumerate() {
        for (b, to) in travel.iter().enumerate() {
            if a == b {
                continue;
            }
            for i in 0..MATCH_SAMPLES {
                matching.push(match_phase(
                    &from.contacts,
                    &to.contacts,
                    i as f32 / MATCH_SAMPLES as f32,
                ));
            }
        }
    }

    // Lay out the product.
    let rig = !source.stances.is_empty() || !source.activities.is_empty();
    let mut parts = LocomotionParts {
        binding,
        joints: count as u32,
        idle: set_idles[0],
        legs,
        bends,
        look,
        matching,
        stances: source
            .stances
            .iter()
            .zip(&set_idles[1..])
            .map(|(s, idle)| StanceRecord {
                name: pack_name(&s.name).unwrap_or([0; NAME_BYTES]),
                idle: idle.unwrap_or(NO_LOOP),
            })
            .collect(),
        activities: source
            .activities
            .iter()
            .zip(&activity_clips)
            .map(|(a, slot)| ActivityRecord {
                name: pack_name(&a.name).unwrap_or([0; NAME_BYTES]),
                clip: (first_activity + slot) as u32,
            })
            .collect(),
        forward: front.map(|front| front.to_array()),
        soles: source.soles.clone(),
        torso: source
            .torso
            .iter()
            .filter_map(|name| u32::try_from(index(name)?).ok())
            .collect(),
        ..LocomotionParts::default()
    };
    for (index, c) in cooked.iter().enumerate() {
        let first = (parts.poses.len() / count) as u32;
        parts.poses.extend(c.clip.frames.iter().flatten());
        // A gait that another reverses has its frames.
        let (first, frames) = c.of.map_or((first, c.clip.frames.len() as u32), |of| {
            let of: &LoopRecord = &parts.loops[of];
            (of.first, of.frames)
        });
        parts.loops.push(LoopRecord {
            name: pack_name(&c.clip.name).unwrap_or([0; NAME_BYTES]),
            role: c.clip.role,
            frames,
            first,
            duration: c.clip.duration,
            cover: c.cover,
            side: c.side,
            band_low: c.band[0],
            band_high: c.band[1],
        });
        parts.contacts.extend_from_slice(&c.contacts);
        if !source.soles.is_empty() {
            let step = source.steps.get(&c.clip.name);
            let step = step.map(|step| match c.of {
                Some(_) => reversed(step),
                None => step.clone(),
            });
            let still = vec![Roll::default(); source.soles.len()];
            parts.rolls.extend(step.map_or(still, |step| step.rolls));
        }
        if rig {
            let then = index
                .checked_sub(first_activity)
                .and_then(|slot| links_then.get(slot).copied().flatten())
                .map_or(NO_LOOP, |t| (first_activity + t) as u32);
            parts.links.push(LoopLink { set: c.set, then });
        }
    }
    Ok(parts)
}

// The texture and the local sampler share the same loop offsets, including
// stance and activity clips. No duplicate seam row or per-instance repacking.
fn bake(parts: &mut LocomotionParts, joints: &[Joint]) -> Result<(), CookError> {
    let rows = parts.poses.len() / joints.len();
    if rows > MAX_POSE_ROWS {
        return Err(reject(format!(
            "pose texture has {rows} rows, limit {MAX_POSE_ROWS}"
        )));
    }
    let mut model = vec![Mat4::IDENTITY; joints.len()];
    parts.matrices.reserve_exact(parts.poses.len());
    for frame in parts.poses.chunks_exact(joints.len()) {
        for (i, (joint, local)) in joints.iter().zip(frame).enumerate() {
            let parent = if i == 0 {
                Mat4::IDENTITY
            } else {
                model[joint.parent as usize]
            };
            model[i] = parent * local.matrix();
            let skin = model[i] * Mat4::from_cols_array_2d(&joint.inverse_bind);
            parts.matrices.push(skin.to_cols_array_2d());
        }
    }
    Ok(())
}

/// One set's loops as authored.
struct SetLoops {
    idle: Option<Loop>,
    gaits: Vec<Loop>,
    back: Vec<Loop>,
    turns: Vec<Loop>,
}

impl SetLoops {
    fn all(&self) -> impl Iterator<Item = &Loop> {
        self.idle.iter().chain(&self.gaits).chain(&self.turns)
    }
}

/// A loop and what the cooker found in it.
struct Cooked {
    clip: Loop,
    set: u32,
    cover: f32,
    side: f32,
    band: [f32; 2],
    contacts: Vec<Contact>,
    /// The gait whose frames this one plays from the last to the first.
    of: Option<usize>,
}

impl Cooked {
    fn new(
        clip: Loop,
        set: u32,
        cover: f32,
        side: f32,
        band: [f32; 2],
        contacts: Vec<Contact>,
    ) -> Self {
        Self {
            clip,
            set,
            cover,
            side,
            band,
            contacts,
            of: None,
        }
    }
}

/// How many gaits a figure without a clip for it goes backwards by, played from their last frame to
/// their first. Nobody sprints backwards.
const BACKWARDS: usize = 2;

/// The gaits of a set that go backwards, after those that go forwards: its own clips, or else its
/// slowest gaits reversed.
fn backwards(
    own: Vec<Loop>,
    source: &Source,
    cooked: &mut Vec<Cooked>,
    ahead: std::ops::Range<usize>,
) {
    let mut gaits: Vec<Cooked> = own
        .into_iter()
        .filter_map(|clip| {
            let step = source.steps.get(&clip.name)?;
            let contacts = step.contacts.clone();
            Some(Cooked::new(clip, 0, step.cover, 0.0, [0.0; 2], contacts))
        })
        .collect();
    if gaits.is_empty() {
        for of in ahead.take(BACKWARDS) {
            let gait = &cooked[of];
            let Some(step) = source.steps.get(&gait.clip.name).map(reversed) else {
                continue;
            };
            let clip = Loop {
                name: gait.clip.name.clone(),
                role: 5,
                duration: gait.clip.duration,
                frames: Vec::new(),
                band: None,
            };
            let mut back = Cooked::new(clip, 0, gait.cover, -1.0, [0.0; 2], step.contacts);
            back.of = Some(of);
            gaits.push(back);
        }
    }
    let pace = |gait: &Cooked| gait.cover / gait.clip.duration;
    gaits.sort_by(|a, b| pace(a).total_cmp(&pace(b)));
    let paces: Vec<f32> = gaits.iter().map(pace).collect();
    for (index, mut gait) in gaits.into_iter().enumerate() {
        let below = index.checked_sub(1).map(|below| paces[below]);
        let low = below.map_or(0.25 * paces[0], |below| (below * paces[index]).sqrt());
        let above = paces.get(index + 1);
        let high = above.map_or(2.0 * paces[index], |above| (paces[index] * above).sqrt());
        gait.band = [low, high];
        cooked.push(gait);
    }
}

/// Longest run of `true` that does not wrap: its first index and length.
fn longest_straight_run(down: &[bool]) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    let mut run: Option<(usize, usize)> = None;
    for (i, &d) in down.iter().enumerate() {
        if d {
            run = Some(run.map_or((i, 1), |(s, len)| (s, len + 1)));
            if let Some(r) = run
                && best.is_none_or(|b| r.1 > b.1)
            {
                best = Some(r);
            }
        } else {
            run = None;
        }
    }
    best
}

/// The look chain: joints from the neck to the head, each the child of the one before, with a
/// share in (0, 1] and a limit in (0, [`MAX_LOOK_LIMIT`]] radians.
fn look_chain(source: &[SourceBend], skeleton: &Skeleton) -> Result<Vec<LookJoint>, CookError> {
    if source.len() > MAX_LOOK_JOINTS {
        return Err(reject(format!(
            "look chain has {} joints; it may have at most {MAX_LOOK_JOINTS}",
            source.len()
        )));
    }
    let mut chain: Vec<LookJoint> = Vec::with_capacity(source.len());
    for joint in source {
        let index = skeleton
            .names
            .iter()
            .position(|n| n == &joint.joint)
            .ok_or_else(|| {
                reject(format!(
                    "look joint '{}' is not in the skeleton",
                    joint.joint
                ))
            })?;
        if let Some(previous) = chain.last()
            && skeleton.joints[index].parent != previous.joint
        {
            return Err(reject(format!(
                "look chain is not a parent-to-child run in the skeleton at '{}'",
                joint.joint
            )));
        }
        if !(joint.share.is_finite() && joint.share > 0.0 && joint.share <= 1.0) {
            return Err(reject(format!(
                "look joint '{}' share {} is outside (0, 1]",
                joint.joint, joint.share
            )));
        }
        if !(joint.limit.is_finite() && joint.limit > 0.0 && joint.limit <= MAX_LOOK_LIMIT) {
            return Err(reject(format!(
                "look joint '{}' limit {} is outside (0, {MAX_LOOK_LIMIT}] radians",
                joint.joint, joint.limit
            )));
        }
        chain.push(LookJoint {
            joint: u32::try_from(index).map_err(|_| reject("look joint index"))?,
            share: joint.share,
            limit: joint.limit,
        });
    }
    Ok(chain)
}

/// Longest cyclic run of `true`: its first index and length.
fn longest_run(down: &[bool]) -> Option<(usize, usize)> {
    let n = down.len();
    if down.iter().all(|&d| d) {
        return Some((0, n));
    }
    let start = down.iter().position(|&d| !d)?;
    let mut best: Option<(usize, usize)> = None;
    let mut run: Option<(usize, usize)> = None;
    for k in 1..=n {
        let i = (start + k) % n;
        if down[i] {
            run = Some(run.map_or((i, 1), |(s, len)| (s, len + 1)));
        } else if let Some(r) = run.take()
            && best.is_none_or(|b| r.1 > b.1)
        {
            best = Some(r);
        }
    }
    best
}

/// The phase of `to` with the most of the same feet down as `from` at `phase`. Ties go to the
/// phase whose shared feet are at the closest point in their contacts.
#[expect(clippy::cast_precision_loss, reason = "candidate counts are small")]
pub(crate) fn match_phase(from: &[Contact], to: &[Contact], phase: f32) -> f32 {
    let mut best = (0, i32::MIN, f32::INFINITY, 0.0);
    for j in 0..MATCH_CANDIDATES {
        let candidate = j as f32 / MATCH_CANDIDATES as f32;
        let mut same = 0;
        let mut differ = 0;
        let mut distance = 0.0;
        for (a, b) in from.iter().zip(to) {
            let (da, db) = (a.down(phase), b.down(candidate));
            if da && db {
                same += 1;
                distance += (a.progress(phase) - b.progress(candidate)).abs();
            } else if da != db {
                differ += 1;
            }
        }
        let score = (same, -differ, distance);
        if score.0 > best.0
            || (score.0 == best.0 && (score.1 > best.1 || (score.1 == best.1 && score.2 < best.2)))
        {
            best = (score.0, score.1, score.2, candidate);
        }
    }
    best.3
}

fn forward(rotation: Quat) -> Vec3 {
    let f = rotation * Vec3::X;
    Vec3::new(f.x, 0.0, f.z).normalize_or_zero()
}

pub(crate) fn at_rest(joints: &[Joint]) -> Vec<Mat4> {
    let rest: Vec<JointTransform> = joints.iter().map(|joint| joint.rest).collect();
    globals(joints, &rest)
}

pub(crate) fn globals(joints: &[Joint], frame: &[JointTransform]) -> Vec<Mat4> {
    let mut out: Vec<Mat4> = Vec::with_capacity(joints.len());
    for (joint, local) in joints.iter().zip(frame) {
        let parent = out
            .get(joint.parent as usize)
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        out.push(parent * local.matrix());
    }
    out
}
