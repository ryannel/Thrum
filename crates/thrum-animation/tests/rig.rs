//! A small four-legged rig and its locomotion set, built here so the tests need no cooker and no
//! device: an idle, a four-beat walk, a diagonal trot and a turn on the spot to each side. Its
//! fuller rig adds a crouched set under a stance, an idle and a walk, and three activities: a
//! drink played as a loop, lying down played once and followed by lying, and getting up played
//! once with nothing to follow.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a test rig of small counts and positive times"
)]
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_animation::{Animator, Locomotion, Pose, Published};
use thrum_asset::animation::{
    ActivityRecord, Bend, Contact, Joint, JointTransform, Leg, LocomotionParts, LocomotionSet,
    LookJoint, LoopLink, LoopRecord, MATCH_SAMPLES, NO_LOOP, ROOT_PARENT, Skeleton, StanceRecord,
    pack_name,
};
use thrum_asset::{ContentHash, ProductBytes};

pub(crate) const DT: f32 = 1.0 / 60.0;
pub(crate) const FRAMES: usize = 60;
pub(crate) const SEGMENT: f32 = 0.4;
pub(crate) const WALK: (f32, f32, f32) = (1.0, 0.65, 0.3);
pub(crate) const TROT: (f32, f32, f32) = (0.6, 0.4, 0.3);
pub(crate) const TURN: (f32, f32, f32) = (1.0, 0.7, 0.8);
pub(crate) const IDLE_SECONDS: f32 = 2.0;
pub(crate) const WALK_PHASES: [f32; 4] = [0.75, 0.25, 0.5, 0.0];
pub(crate) const TROT_PHASES: [f32; 4] = [0.0, 0.5, 0.5, 0.0];
pub(crate) const FEET: [&str; 4] = ["fore-left", "fore-right", "hind-left", "hind-right"];

pub(crate) const IDLE: usize = 0;
pub(crate) const WALK_LOOP: usize = 1;
pub(crate) const TROT_LOOP: usize = 2;
pub(crate) const TURN_LEFT: usize = 3;
pub(crate) const TURN_RIGHT: usize = 4;

struct Bone {
    name: &'static str,
    parent: Option<usize>,
    offset: Vec3,
}

const fn bone(name: &'static str, parent: Option<usize>, offset: Vec3) -> Bone {
    Bone {
        name,
        parent,
        offset,
    }
}

/// Root, body, spine, neck, then four legs of upper, lower and foot.
fn bones() -> Vec<Bone> {
    let mut b = vec![
        bone("root", None, Vec3::ZERO),
        bone("body", Some(0), Vec3::new(0.0, 0.9, 0.0)),
        bone("spine", Some(1), Vec3::ZERO),
        bone("neck", Some(2), Vec3::new(0.4, 0.1, 0.0)),
    ];
    for (i, name) in FEET.iter().enumerate() {
        let front = i < 2;
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let parent = if front { 2 } else { 1 };
        let x = if front { 0.4 } else { -0.4 };
        let upper = b.len();
        b.push(bone(
            leak(format!("{name}/upper")),
            Some(parent),
            Vec3::new(x, -0.1, side * 0.15),
        ));
        b.push(bone(
            leak(format!("{name}/lower")),
            Some(upper),
            Vec3::new(0.0, -SEGMENT, 0.0),
        ));
        b.push(bone(
            leak(format!("{name}/foot")),
            Some(upper + 1),
            Vec3::new(0.0, -SEGMENT, 0.0),
        ));
    }
    b.push(bone("head", Some(3), Vec3::new(0.25, 0.3, 0.0)));
    b
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Ordered joint records with inverse binds, as the cooker writes them.
pub(crate) fn joints_of(rest: &[(Option<usize>, Vec3, &str)]) -> Vec<Joint> {
    let mut globals: Vec<Mat4> = Vec::new();
    rest.iter()
        .map(|&(parent, offset, name)| {
            let local = Mat4::from_translation(offset);
            let global = parent.map_or(local, |p| globals[p] * local);
            globals.push(global);
            Joint {
                identity: *ContentHash::of(name.as_bytes()).as_bytes(),
                parent: parent.map_or(ROOT_PARENT, |p| p as u32),
                rest: JointTransform {
                    translation: offset.into(),
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                },
                inverse_bind: global.inverse().to_cols_array_2d(),
            }
        })
        .collect()
}

pub(crate) fn skeleton_of(joints: &[Joint]) -> Skeleton {
    Skeleton::open(ProductBytes::copy_from(&Skeleton::encode(joints))).expect("skeleton")
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Hip and knee angles that put a planar two-segment leg's foot at `(dx, dy)` from its hip.
fn planar(dx: f32, dy: f32, knee: f32) -> (f32, f32) {
    let reach = dx.hypot(dy).min(2.0 * SEGMENT * 0.999);
    let a = dx.atan2(-dy) + knee * (reach / (2.0 * SEGMENT)).clamp(-1.0, 1.0).acos();
    let b = (dx - SEGMENT * a.sin()).atan2(-(dy + SEGMENT * a.cos())) - a;
    (a, b)
}

/// A frame: body height, then each foot's root-frame target and heading.
fn frame(bones: &[Bone], body_y: f32, neck: f32, feet: [(Vec3, f32); 4]) -> Vec<JointTransform> {
    framed(bones, body_y, 0.0, neck, feet)
}

/// A frame with the body pitched by `pitch` (nose up positive) about its own joint.
fn framed(
    bones: &[Bone],
    body_y: f32,
    pitch: f32,
    neck: f32,
    feet: [(Vec3, f32); 4],
) -> Vec<JointTransform> {
    let mut out: Vec<JointTransform> = bones
        .iter()
        .map(|b| JointTransform {
            translation: b.offset.into(),
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        })
        .collect();
    out[1].translation = [0.0, body_y, 0.0];
    let body = Quat::from_rotation_z(pitch);
    out[1].rotation = body.to_array();
    out[3].rotation = Quat::from_rotation_z(neck).to_array();
    for (i, (target, yaw)) in feet.into_iter().enumerate() {
        let upper = 4 + 3 * i;
        let parent = if i < 2 { 2 } else { 1 };
        debug_assert_eq!(bones[upper].parent, Some(parent));
        let hip = Vec3::new(0.0, body_y, 0.0) + body * bones[upper].offset;
        // In the body's frame, which the leg's top joint hangs from.
        let d = body.inverse() * (target - hip);
        let roll = -d.z.atan2(-d.y);
        let reach = d.y.hypot(d.z);
        let knee = if i < 2 { -1.0 } else { 1.0 };
        let (a, b) = planar(d.x, -reach, knee);
        let upper_rot = Quat::from_rotation_x(roll) * Quat::from_rotation_z(a);
        let lower_rot = Quat::from_rotation_z(b);
        let foot_rot = (body * upper_rot * lower_rot).inverse() * Quat::from_rotation_y(yaw);
        out[upper].rotation = upper_rot.to_array();
        out[upper + 1].rotation = lower_rot.to_array();
        out[upper + 2].rotation = foot_rot.normalize().to_array();
    }
    out
}

/// Height of each foot joint above its sole, which the clips stand on the floor at the body's
/// origin: a hoof's joint sits above the hoof, as the clearing's roe's does (7 cm).
pub(crate) const SOLE: f32 = 0.07;

fn rest_foot(bones: &[Bone], i: usize) -> Vec3 {
    let o = bones[4 + 3 * i].offset;
    Vec3::new(o.x, SOLE, o.z)
}

/// Ahead of the hip and lift, through one travelling cycle with this stance and step.
fn stride_foot(u: f32, (cycle, stance, step): (f32, f32, f32)) -> (f32, f32) {
    if u < stance {
        return (step * (0.5 - u / stance), 0.0);
    }
    let w = (u - stance) / (1.0 - stance);
    let speed = step / (stance * cycle);
    (
        step * (-0.5 + smooth(w))
            - speed * cycle * (1.0 - stance) * w * (1.0 - w) * (1.0 - 2.0 * w),
        0.1 * (PI * w).sin().powi(2),
    )
}

#[expect(clippy::cast_precision_loss, reason = "small frame counts")]
fn travel(
    bones: &[Bone],
    gait: (f32, f32, f32),
    phases: [f32; 4],
    body_y: f32,
) -> Vec<JointTransform> {
    (0..FRAMES)
        .flat_map(|k| {
            let p = k as f32 / FRAMES as f32;
            let feet = std::array::from_fn(|i| {
                let (ahead, lift) = stride_foot((p + phases[i]).rem_euclid(1.0), gait);
                (rest_foot(bones, i) + Vec3::new(ahead, lift, 0.0), 0.0)
            });
            frame(bones, body_y + 0.01 * (2.0 * TAU * p).cos(), 0.0, feet)
        })
        .collect()
}

#[expect(clippy::cast_precision_loss, reason = "small frame counts")]
fn turn(bones: &[Bone], side: f32) -> Vec<JointTransform> {
    let (_, stance, angle) = TURN;
    let sweep = angle * stance;
    (0..FRAMES)
        .flat_map(|k| {
            let p = k as f32 / FRAMES as f32;
            let feet = std::array::from_fn(|i| {
                let u = (p + WALK_PHASES[i]).rem_euclid(1.0);
                let (yaw, lift) = if u < stance {
                    (side * sweep * (0.5 - u / stance), 0.0)
                } else {
                    let w = (u - stance) / (1.0 - stance);
                    (
                        side * sweep * (-0.5 + smooth(w)),
                        0.08 * (PI * w).sin().powi(2),
                    )
                };
                let at = Quat::from_rotation_y(yaw) * rest_foot(bones, i);
                (at + Vec3::Y * lift, yaw)
            });
            frame(bones, 0.77, 0.0, feet)
        })
        .collect()
}

#[expect(clippy::cast_precision_loss, reason = "small frame counts")]
fn idle(bones: &[Bone]) -> Vec<JointTransform> {
    (0..FRAMES)
        .flat_map(|k| {
            let t = TAU * k as f32 / FRAMES as f32;
            let feet = std::array::from_fn(|i| (rest_foot(bones, i), 0.0));
            frame(bones, 0.78 + 0.004 * t.sin(), 0.1 * t.sin(), feet)
        })
        .collect()
}

pub(crate) fn contacts(phases: [f32; 4], stance: f32) -> [Contact; 4] {
    phases.map(|phase| {
        let start = (1.0 - phase).rem_euclid(1.0);
        Contact {
            start,
            end: (start + stance).rem_euclid(1.0),
        }
    })
}

/// The phase of `to` with the most of the same feet down as `from` at `phase`.
#[expect(clippy::cast_precision_loss, reason = "small candidate counts")]
pub(crate) fn match_phase(from: &[Contact], to: &[Contact], phase: f32) -> f32 {
    let mut best = (0, i32::MIN, f32::INFINITY, 0.0);
    for j in 0..256 {
        let candidate = j as f32 / 256.0;
        let (mut same, mut differ, mut distance) = (0, 0, 0.0);
        for (a, b) in from.iter().zip(to) {
            let (da, db) = (a.down(phase), b.down(candidate));
            if da && db {
                same += 1;
                distance += (a.progress(phase) - b.progress(candidate)).abs();
            } else if da != db {
                differ += 1;
            }
        }
        if same > best.0
            || (same == best.0 && (-differ > best.1 || (-differ == best.1 && distance < best.2)))
        {
            best = (same, -differ, distance, candidate);
        }
    }
    best.3
}

fn record(
    name: &str,
    role: u32,
    first: usize,
    duration: f32,
    cover: f32,
    side: f32,
    band: [f32; 2],
) -> LoopRecord {
    LoopRecord {
        name: pack_name(name).expect("short name"),
        role,
        frames: FRAMES as u32,
        first: first as u32,
        duration,
        cover,
        side,
        band_low: band[0],
        band_high: band[1],
    }
}

/// The rig's skeleton and its locomotion set's parts, before encoding.
pub(crate) fn parts() -> (Vec<Joint>, LocomotionParts) {
    let bones = bones();
    let rest: Vec<_> = bones.iter().map(|b| (b.parent, b.offset, b.name)).collect();
    let joints = joints_of(&rest);
    let walk_speed = WALK.2 / WALK.1 / WALK.0;
    let trot_speed = TROT.2 / TROT.1 / TROT.0;
    let switch = (walk_speed * trot_speed).sqrt();
    let mut poses = Vec::new();
    poses.extend(idle(&bones));
    poses.extend(travel(&bones, WALK, WALK_PHASES, 0.76));
    poses.extend(travel(&bones, TROT, TROT_PHASES, 0.74));
    poses.extend(turn(&bones, 1.0));
    poses.extend(turn(&bones, -1.0));
    let loops = vec![
        record("idle", 0, 0, IDLE_SECONDS, 0.0, 0.0, [0.0; 2]),
        record(
            "walk",
            1,
            FRAMES,
            WALK.0,
            WALK.2 / WALK.1,
            0.0,
            [0.25 * walk_speed, switch],
        ),
        record(
            "trot",
            1,
            2 * FRAMES,
            TROT.0,
            TROT.2 / TROT.1,
            0.0,
            [switch, 2.0 * trot_speed],
        ),
        record("turn-left", 2, 3 * FRAMES, TURN.0, TURN.2, 1.0, [0.0; 2]),
        record("turn-right", 2, 4 * FRAMES, TURN.0, TURN.2, -1.0, [0.0; 2]),
    ];
    let full = [Contact {
        start: 0.0,
        end: 1.0,
    }; 4];
    let walk = contacts(WALK_PHASES, WALK.1);
    let trot = contacts(TROT_PHASES, TROT.1);
    let turning = contacts(WALK_PHASES, TURN.1);
    let mut matching = Vec::new();
    for (from, to) in [(&walk, &trot), (&trot, &walk)] {
        for i in 0..MATCH_SAMPLES {
            matching.push(match_phase(from, to, i as f32 / MATCH_SAMPLES as f32));
        }
    }
    let legs = (0..4)
        .map(|i| Leg {
            name: pack_name(FEET[i]).expect("short"),
            joints: [4 + 3 * i as u32, 5 + 3 * i as u32, 6 + 3 * i as u32, 0],
            segments: 2,
        })
        .collect();
    let parts = LocomotionParts {
        binding: *skeleton_of(&joints).binding().as_bytes(),
        joints: joints.len() as u32,
        idle: Some(0),
        loops,
        poses,
        contacts: [full, walk, trot, turning, turning].concat(),
        matching,
        legs,
        bends: vec![
            Bend {
                joint: 2,
                share: 0.5,
                limit: 0.3,
            },
            Bend {
                joint: 3,
                share: 0.4,
                limit: 0.35,
            },
        ],
        look: look_chain(),
        ..LocomotionParts::default()
    };
    (joints, parts)
}

/// The rig's look chain: the neck, then the head.
pub(crate) fn look_chain() -> Vec<LookJoint> {
    vec![
        LookJoint {
            joint: NECK,
            share: 0.4,
            limit: 0.6,
        },
        LookJoint {
            joint: HEAD,
            share: 0.6,
            limit: 0.8,
        },
    ]
}

/// The rig's neck and head joints.
pub(crate) const NECK: u32 = 3;
pub(crate) const HEAD: u32 = 16;

/// The rig's shared locomotion.
pub(crate) fn locomotion() -> Arc<Locomotion> {
    let (joints, parts) = parts();
    let set = LocomotionSet::open(ProductBytes::copy_from(&LocomotionSet::encode(&parts)))
        .expect("set opens");
    Arc::new(Locomotion::new(Arc::new(set), &skeleton_of(&joints)).expect("set binds"))
}

/// A route the world committed: the body's speed and turn rate for each tick, integrated.
#[derive(Clone)]
pub(crate) struct Route {
    pub(crate) at: Vec<Published>,
}

impl Route {
    /// Integrate `(speed, turn rate)` for each tick from the origin facing +X.
    pub(crate) fn new(controls: impl IntoIterator<Item = (f32, f32)>) -> Self {
        let mut at = vec![Published::new(Vec3::ZERO, 0.0)];
        for (speed, rate) in controls {
            let last = *at.last().expect("start");
            let yaw = last.yaw + rate * DT;
            let heading = Quat::from_rotation_y(yaw) * Vec3::X;
            at.push(Published::new(last.position + heading * speed * DT, yaw));
        }
        Self { at }
    }

    pub(crate) fn source(&self) -> impl Fn(u64) -> Published + use<> {
        let at = self.at.clone();
        move |tick| at[(tick as usize).min(at.len() - 1)]
    }

    pub(crate) fn ticks(&self) -> u64 {
        self.at.len() as u64 - 1
    }
}

/// Seconds of a control, as ticks.
pub(crate) fn hold(seconds: f32, speed: f32, rate: f32) -> impl Iterator<Item = (f32, f32)> {
    std::iter::repeat_n((speed, rate), (seconds / DT).round() as usize)
}

/// Ramp speed and rate linearly from one control to another over `seconds`.
#[expect(clippy::cast_precision_loss, reason = "small tick counts")]
pub(crate) fn ramp(
    seconds: f32,
    from: (f32, f32),
    to: (f32, f32),
) -> impl Iterator<Item = (f32, f32)> {
    let n = (seconds / DT).round() as usize;
    (0..n).map(move |i| {
        let t = (i + 1) as f32 / n as f32;
        (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
    })
}

pub(crate) fn animator(route: &Route, entity: u64) -> Animator<impl Fn(u64) -> Published + use<>> {
    Animator::new(locomotion(), entity, Mat4::IDENTITY, DT, 0, route.source())
}

/// World position of joint `j` in a sampled pose.
pub(crate) fn world(at: Published, pose: &Pose, j: usize) -> Vec3 {
    at.world(Mat4::IDENTITY)
        .transform_point3(pose.model_position(j))
}

/// Feet's joint indices in leg order.
pub(crate) fn foot(i: usize) -> usize {
    6 + 3 * i
}

/// The fuller rig's crouched set: its idle and walk.
pub(crate) const CROUCH_IDLE: usize = 5;
pub(crate) const CROUCH_WALK: usize = 6;
/// The fuller rig's activities' clips.
pub(crate) const DRINK: usize = 7;
pub(crate) const LIE_DOWN: usize = 8;
pub(crate) const LYING: usize = 9;
pub(crate) const GET_UP: usize = 10;
/// The crouched walk: cycle, stance share and step, with the body lower.
pub(crate) const CROUCH: (f32, f32, f32) = (1.2, 0.7, 0.24);
/// Seconds of each activity's clip.
pub(crate) const DRINK_SECONDS: f32 = 2.0;
pub(crate) const LIE_DOWN_SECONDS: f32 = 1.5;
pub(crate) const LYING_SECONDS: f32 = 3.0;
pub(crate) const GET_UP_SECONDS: f32 = 1.2;
/// Height of the body lying down.
pub(crate) const LYING_BODY: f32 = 0.34;

/// A clip played once of `FRAMES` frames, its first frame its start and its last its end, as
/// `at(u)` gives the frame at `u` from 0 to 1.
#[expect(clippy::cast_precision_loss, reason = "small frame counts")]
fn once(at: impl Fn(f32) -> Vec<JointTransform>) -> Vec<JointTransform> {
    (0..FRAMES)
        .flat_map(|k| at(k as f32 / (FRAMES - 1) as f32))
        .collect()
}

/// The fuller rig's skeleton and parts: the rig of [`parts`] with a crouched set under the stance
/// "crouched" and the activities "drink", "lie-down" and "get-up".
#[expect(clippy::cast_precision_loss, reason = "small frame counts")]
pub(crate) fn rig_parts() -> (Vec<Joint>, LocomotionParts) {
    let (joints, mut parts) = parts();
    let bones = bones();
    let rest = |i| (rest_foot(&bones, i), 0.0);
    let crouch_speed = CROUCH.2 / CROUCH.1 / CROUCH.0;
    let first = |parts: &LocomotionParts| parts.poses.len() / joints.len();
    // The crouched idle and walk.
    let start = first(&parts);
    parts.poses.extend((0..FRAMES).flat_map(|k| {
        let t = TAU * k as f32 / FRAMES as f32;
        frame(
            &bones,
            0.6 + 0.003 * t.sin(),
            -0.2,
            std::array::from_fn(rest),
        )
    }));
    parts.loops.push(record(
        "crouch-idle",
        0,
        start,
        IDLE_SECONDS,
        0.0,
        0.0,
        [0.0; 2],
    ));
    let start = first(&parts);
    parts.poses.extend(travel(&bones, CROUCH, WALK_PHASES, 0.6));
    parts.loops.push(record(
        "crouch-walk",
        1,
        start,
        CROUCH.0,
        CROUCH.2 / CROUCH.1,
        0.0,
        [0.25 * crouch_speed, 2.0 * crouch_speed],
    ));
    // Drinking: the body leans forward and down and the neck dips, on feet that do not move.
    let start = first(&parts);
    parts.poses.extend((0..FRAMES).flat_map(|k| {
        let t = TAU * k as f32 / FRAMES as f32;
        framed(
            &bones,
            0.72 + 0.01 * t.sin(),
            -0.25,
            -0.9 + 0.1 * t.sin(),
            std::array::from_fn(rest),
        )
    }));
    parts
        .loops
        .push(record("drink", 3, start, DRINK_SECONDS, 0.0, 0.0, [0.0; 2]));
    // Lying down: the body lowers through its legs, feet where they stand.
    let lie = |u: f32| 0.78 + (LYING_BODY - 0.78) * smooth(u);
    let start = first(&parts);
    parts.poses.extend(once(|u| {
        frame(&bones, lie(u), 0.1 * smooth(u), std::array::from_fn(rest))
    }));
    parts.loops.push(record(
        "lie-down",
        4,
        start,
        LIE_DOWN_SECONDS,
        0.0,
        0.0,
        [0.0; 2],
    ));
    let start = first(&parts);
    parts.poses.extend((0..FRAMES).flat_map(|k| {
        let t = TAU * k as f32 / FRAMES as f32;
        frame(
            &bones,
            LYING_BODY + 0.004 * t.sin(),
            0.1 + 0.05 * t.sin(),
            std::array::from_fn(rest),
        )
    }));
    parts
        .loops
        .push(record("lying", 3, start, LYING_SECONDS, 0.0, 0.0, [0.0; 2]));
    let start = first(&parts);
    parts.poses.extend(once(|u| {
        frame(
            &bones,
            lie(1.0 - u),
            0.1 * (1.0 - smooth(u)),
            std::array::from_fn(rest),
        )
    }));
    parts.loops.push(record(
        "get-up",
        4,
        start,
        GET_UP_SECONDS,
        0.0,
        0.0,
        [0.0; 2],
    ));
    let full = [Contact {
        start: 0.0,
        end: 1.0,
    }; 4];
    let crouch = contacts(WALK_PHASES, CROUCH.1);
    parts
        .contacts
        .extend([full, crouch, full, full, full, full].concat());
    // Matching phases over every ordered pair of the travelling gaits walk, trot and the
    // crouched walk, in loop order.
    let walk = contacts(WALK_PHASES, WALK.1);
    let trot = contacts(TROT_PHASES, TROT.1);
    let gaits = [walk, trot, crouch];
    parts.matching.clear();
    for (a, from) in gaits.iter().enumerate() {
        for (b, to) in gaits.iter().enumerate() {
            if a != b {
                for i in 0..MATCH_SAMPLES {
                    parts
                        .matching
                        .push(match_phase(from, to, i as f32 / MATCH_SAMPLES as f32));
                }
            }
        }
    }
    parts.links = (0..parts.loops.len())
        .map(|i| LoopLink {
            set: u32::from(i == CROUCH_IDLE || i == CROUCH_WALK),
            then: if i == LIE_DOWN { LYING as u32 } else { NO_LOOP },
        })
        .collect();
    parts.stances = vec![StanceRecord {
        name: pack_name("crouched").expect("short"),
        idle: CROUCH_IDLE as u32,
    }];
    parts.activities = [("drink", DRINK), ("lie-down", LIE_DOWN), ("get-up", GET_UP)]
        .map(|(name, clip)| ActivityRecord {
            name: pack_name(name).expect("short"),
            clip: clip as u32,
        })
        .to_vec();
    (joints, parts)
}

/// The fuller rig's shared locomotion.
pub(crate) fn rig_locomotion() -> Arc<Locomotion> {
    let (joints, parts) = rig_parts();
    let set = LocomotionSet::open(ProductBytes::copy_from(&LocomotionSet::encode(&parts)))
        .expect("rig opens");
    Arc::new(Locomotion::new(Arc::new(set), &skeleton_of(&joints)).expect("rig binds"))
}

/// An animator of the fuller rig, at `base`.
pub(crate) fn rig_animator(
    route: &Route,
    entity: u64,
    base: Mat4,
) -> Animator<impl Fn(u64) -> Published + use<>> {
    Animator::new(rig_locomotion(), entity, base, DT, 0, route.source())
}
