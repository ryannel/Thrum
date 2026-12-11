//! Locomotion sets: in-place loops on one skeleton turned into gaits, turns, contacts, matching
//! phases, legs, bending joints and a look chain. A `name.thloco` source binds the skeleton of `name.thanim`.
use std::collections::{BTreeMap, HashSet};

use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;
use thrum_asset::animation::{
    Bend, Contact, Joint, JointTransform, Leg, LocomotionParts, LocomotionSet, LookJoint,
    LoopRecord, MATCH_SAMPLES, MAX_BEND_LIMIT, MAX_FEET, MAX_LOOK_JOINTS, MAX_LOOK_LIMIT, NAME_BYTES,
    pack_name,
};
use thrum_asset::{ContentHash, ProductBytes};

use crate::CookError;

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    clips: BTreeMap<String, SourceClip>,
    #[serde(default)]
    idle: Option<String>,
    #[serde(default)]
    gaits: Vec<SourceGait>,
    #[serde(default)]
    turns: Vec<String>,
    feet: Vec<SourceFoot>,
    #[serde(default)]
    bend: Vec<SourceBend>,
    #[serde(default)]
    look: Vec<SourceBend>,
    #[serde(default)]
    contacts: BTreeMap<String, BTreeMap<String, [f32; 2]>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceClip {
    joints: Vec<String>,
    duration: f32,
    poses: Vec<Vec<Transform>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceGait {
    clip: String,
    #[serde(default)]
    band: Option<[f32; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceFoot {
    name: String,
    chain: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceBend {
    joint: String,
    share: f32,
    limit: f32,
}

#[derive(Deserialize)]
struct Transform([f32; 3], [f32; 4], [f32; 3]);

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

struct Skeleton {
    names: Vec<String>,
    joints: Vec<Joint>,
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
fn analyse(source: &[u8], rig: &[u8]) -> Result<LocomotionParts, CookError> {
    let source: Source =
        serde_json::from_slice(source).map_err(|error| reject(format!("source: {error}")))?;
    let skeleton = skeleton(rig)?;
    let count = skeleton.joints.len();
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

    let look = look_chain(&source.look, &skeleton)?;

    // Loops, in product order: idle, travelling gaits by own speed, turns.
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
                    .map(|t| JointTransform {
                        translation: t.0,
                        rotation: t.1,
                        scale: t.2,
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
    let mut loops = Vec::new();
    if let Some(idle) = &source.idle {
        loops.push(clip(idle, 0, None)?);
    }
    let mut gaits = source
        .gaits
        .iter()
        .map(|g| clip(&g.clip, 1, g.band))
        .collect::<Result<Vec<_>, _>>()?;
    for turn in &source.turns {
        loops.push(clip(turn, 2, None)?);
    }
    let turns = loops.split_off(usize::from(source.idle.is_some()));

    // Model-space foot tracks for every loop.
    let rest_forward = forward(Quat::from_array(skeleton.joints[0].rest.rotation).normalize());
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
    let all: Vec<&Loop> = loops.iter().chain(&gaits).chain(&turns).collect();
    let feet_tracks: Vec<Vec<Vec<Vec3>>> = all.iter().map(|l| tracks(l)).collect();
    let ground = feet_tracks
        .iter()
        .flatten()
        .flatten()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);

    let find_contacts = |l: &Loop, track: &[Vec<Vec3>]| -> Result<Vec<Contact>, CookError> {
        let n = track.len();
        let dt = l.duration / n as f32;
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
                let down: Vec<bool> = (0..n)
                    .map(|i| {
                        let p = track[i][foot];
                        let next = track[(i + 1) % n][foot];
                        let forward_speed = (next - p).dot(rest_forward) / dt;
                        let rise = (next.y - p.y).abs() / dt;
                        p.y <= ground + CONTACT_HEIGHT
                            && rise <= CONTACT_VERTICAL_SPEED
                            && (l.role != 1 || forward_speed <= CONTACT_FORWARD_SPEED)
                    })
                    .collect();
                longest_run(&down)
                    .map(|(start, len)| {
                        if len == n {
                            Contact {
                                start: 0.0,
                                end: 1.0,
                            }
                        } else {
                            Contact {
                                start: start as f32 / n as f32,
                                end: ((start + len) % n) as f32 / n as f32,
                            }
                        }
                    })
                    .ok_or_else(|| {
                        reject(format!(
                            "gait '{}' has foot '{}' that never lands",
                            l.name,
                            leg.name()
                        ))
                    })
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

    let idle_contacts = loops
        .iter()
        .zip(&feet_tracks)
        .map(|(l, track)| find_contacts(l, track))
        .collect::<Result<Vec<_>, _>>()?;
    let mut gait_records = Vec::new();
    for (l, track) in gaits.iter().zip(&feet_tracks[loops.len()..]) {
        let contacts = find_contacts(l, track)?;
        let stride = -planted_sweep(track, &contacts, &|a, b| (b - a).dot(rest_forward));
        if !(stride.is_finite() && stride > 1e-4) {
            return Err(reject(format!("gait '{}' covers no ground", l.name)));
        }
        gait_records.push((stride, contacts));
    }
    let mut order: Vec<usize> = (0..gaits.len()).collect();
    order.sort_by(|&a, &b| {
        let speed = |i: usize| gait_records[i].0 / gaits[i].duration;
        speed(a).total_cmp(&speed(b))
    });
    gaits = {
        let mut slots: Vec<Option<Loop>> = gaits.into_iter().map(Some).collect();
        order
            .iter()
            .map(|&i| slots[i].take().expect("each gait once"))
            .collect()
    };
    let gait_records: Vec<_> = order.iter().map(|&i| gait_records[i].clone()).collect();
    let mut turn_records = Vec::new();
    let turn_tracks = &feet_tracks[loops.len() + gaits.len()..];
    for (l, track) in turns.iter().zip(turn_tracks) {
        let contacts = find_contacts(l, track)?;
        // A point's yaw about up is atan2(-z, x), so a left turn (positive yaw) sweeps planted
        // feet backwards round the root.
        let heading = -planted_sweep(track, &contacts, &|a, b| {
            let yaw = |p: Vec3| (-p.z).atan2(p.x);
            let d = yaw(b) - yaw(a);
            (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
        });
        if !(heading.is_finite() && heading.abs() >= MIN_TURN) {
            return Err(reject(format!("turn '{}' covers no heading", l.name)));
        }
        turn_records.push((heading, contacts));
    }

    // Bands: each gait serves the speeds round its own, split at the geometric mean.
    let speeds: Vec<f32> = gaits
        .iter()
        .zip(&gait_records)
        .map(|(l, (stride, _))| stride / l.duration)
        .collect();
    let bands: Vec<[f32; 2]> = (0..gaits.len())
        .map(|i| {
            gaits[i].band.unwrap_or_else(|| {
                let low = if i == 0 {
                    0.25 * speeds[0]
                } else {
                    (speeds[i - 1] * speeds[i]).sqrt()
                };
                let high = if i + 1 == gaits.len() {
                    2.0 * speeds[i]
                } else {
                    (speeds[i] * speeds[i + 1]).sqrt()
                };
                [low, high]
            })
        })
        .collect();
    for (l, band) in gaits.iter().zip(&bands) {
        if !(band[0].is_finite() && band[1].is_finite() && 0.0 <= band[0] && band[0] < band[1]) {
            return Err(reject(format!("gait '{}' band is empty", l.name)));
        }
    }

    // Matching phases between every ordered pair of travelling gaits.
    let mut matching = Vec::new();
    for (a, (_, from)) in gait_records.iter().enumerate() {
        for (b, (_, to)) in gait_records.iter().enumerate() {
            if a == b {
                continue;
            }
            for i in 0..MATCH_SAMPLES {
                matching.push(match_phase(from, to, i as f32 / MATCH_SAMPLES as f32));
            }
        }
    }

    // Lay out the product.
    let mut parts = LocomotionParts {
        binding,
        joints: count as u32,
        idle: source.idle.as_ref().map(|_| 0),
        legs,
        bends,
        look,
        matching,
        ..LocomotionParts::default()
    };
    let mut push = |l: &Loop, cover: f32, side: f32, band: [f32; 2], contacts: &[Contact]| {
        let first = (parts.poses.len() / count) as u32;
        parts.poses.extend(l.frames.iter().flatten());
        parts.loops.push(LoopRecord {
            name: pack_name(&l.name).unwrap_or([0; NAME_BYTES]),
            role: l.role,
            frames: l.frames.len() as u32,
            first,
            duration: l.duration,
            cover,
            side,
            band_low: band[0],
            band_high: band[1],
        });
        parts.contacts.extend_from_slice(contacts);
    };
    for (l, contacts) in loops.iter().zip(&idle_contacts) {
        push(l, 0.0, 0.0, [0.0, 0.0], contacts);
    }
    for ((l, (stride, contacts)), band) in gaits.iter().zip(&gait_records).zip(&bands) {
        push(l, *stride, 0.0, *band, contacts);
    }
    for (l, (heading, contacts)) in turns.iter().zip(&turn_records) {
        push(l, heading.abs(), heading.signum(), [0.0, 0.0], contacts);
    }
    Ok(parts)
}

/// Longest cyclic run of `true`: its first index and length.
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

fn globals(joints: &[Joint], frame: &[JointTransform]) -> Vec<Mat4> {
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
