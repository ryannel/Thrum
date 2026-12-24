//! The ground under a body (ANIMATION mechanism 3, the ground under planted feet): each foot's
//! target moves to the ground under it and turns to its normal, the hips lower so the lowest
//! target is in reach, and a body with fore and hind, left and right feet pitches and rolls to
//! the plane through the ground under them.
//!
//! The layer reads the ground through [`Ground`], a height and normal query the host answers from
//! its published level, and keeps no GPU or collision dependency of its own.
use std::sync::Arc;

use glam::{Quat, Vec3};

use crate::{Locomotion, Pose};

thread_local! {
    static PROBED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Ground queries this thread has made, for counting what posing costs.
#[must_use]
pub fn ground_queries_made() -> u64 {
    PROBED.with(std::cell::Cell::get)
}

/// The ground at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundHit {
    /// World height of the ground.
    pub height: f32,
    /// Unit normal out of the ground.
    pub normal: Vec3,
}

/// The published ground a body stands on: terrain and fixed collision, asked for its height and
/// normal under a point.
pub trait Ground: Send + Sync {
    /// The first ground at or below height `top` under world `(x, z)`, or none.
    fn probe(&self, x: f32, z: f32, top: f32) -> Option<GroundHit>;

    /// What that ground belongs to, by a number of the host's own: 0 for ground that never moves.
    /// [`Body::ride`](crate::Body::ride) asks how each has moved.
    fn surface(&self, _x: f32, _z: f32, _top: f32) -> u64 {
        0
    }
}

/// A shared ground, as a body holds it.
#[derive(Clone)]
pub(crate) struct Shared(pub(crate) Arc<dyn Ground>);

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ground")
    }
}

impl Shared {
    pub(crate) fn probe(&self, x: f32, z: f32, top: f32) -> Option<GroundHit> {
        PROBED.with(|n| n.set(n.get() + 1));
        self.0
            .probe(x, z, top)
            .filter(|hit| hit.height.is_finite() && hit.normal.is_finite())
            .map(|hit| GroundHit {
                height: hit.height,
                normal: hit.normal.normalize_or(Vec3::Y),
            })
    }
}

/// A foot or hoof turns to the ground's normal up to this angle, in radians.
pub const FOOT_TILT_LIMIT: f32 = 0.6;
/// The ground a swinging foot travels over, and the normal under each foot, follow what is asked
/// with this half-life, in seconds, so a step's edge does not snap the leg.
pub const GROUND_HALF_LIFE: f32 = 0.03;
/// A swinging foot's landing is foreseen at most this many seconds ahead.
pub const LANDING_HORIZON: f32 = 1.0;
/// A swinging foot clears the ground this far ahead of it along its travel, in seconds.
pub const SWING_AHEAD: f32 = 0.07;
/// The body's pitch and roll follow the ground's plane with this half-life, in seconds.
pub const BODY_HALF_LIFE: f32 = 0.1;
/// Largest pitch of the body, in radians.
pub const MAX_PITCH: f32 = 0.5;
/// Share of the ground plane's roll the body takes: an animal on a side slope keeps its back
/// nearer level than the ground and reaches down with its downhill legs.
pub const ROLL_SHARE: f32 = 0.6;
/// Largest roll of the body, in radians.
pub const MAX_ROLL: f32 = 0.3;
/// The hips lower until every target is within this share of its leg's length, or within what
/// the clip itself reaches if that is further.
pub const REACH_SHARE: f32 = 0.98;
/// Share of the extension the ground asks beyond the clip's own that the legs take; the hips
/// lower for the rest, so a leg reaching down a bank or off a step keeps some of its bend rather
/// than straightening to a pole.
pub const EXTENSION_SHARE: f32 = 0.35;
/// The hips lower at most this share of the longest leg.
pub const MAX_DROP_SHARE: f32 = 0.3;
/// The hips' lowering follows what is needed with this half-life, in seconds.
pub const DROP_HALF_LIFE: f32 = 0.06;
/// A change of the committed height faster than this, in metres per second at unit scale, is a
/// step the body climbs or drops: the part above it is eased out over [`RISE_HALF_LIFE`].
pub const RISE_RATE: f32 = 2.0;
/// The eased part of a step's change of height decays with this half-life, in seconds.
pub const RISE_HALF_LIFE: f32 = 0.08;

/// `normal` turned towards up so it is at most [`FOOT_TILT_LIMIT`] from it.
pub(crate) fn limited(normal: Vec3) -> Vec3 {
    let angle = normal.angle_between(Vec3::Y);
    if angle <= FOOT_TILT_LIMIT || !angle.is_finite() {
        return normal;
    }
    Quat::from_rotation_arc(Vec3::Y, normal)
        .slerp(Quat::IDENTITY, 1.0 - FOOT_TILT_LIMIT / angle)
        .mul_vec3(Vec3::Y)
}

/// The rotation that turns a foot standing on flat ground onto ground with `normal`.
pub(crate) fn tilt(normal: Vec3) -> Quat {
    if normal == Vec3::ZERO {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_arc(Vec3::Y, normal.normalize())
    }
}

/// Where each leg's foot stands in the set's reference pose, and which side of the body it is
/// on, for the plane under the body.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stance {
    /// Each foot's model-space position in the reference pose.
    pub(crate) homes: Vec<Vec3>,
    /// Whether each foot is a fore foot.
    pub(crate) fore: Vec<bool>,
    /// Whether each foot is on the left.
    pub(crate) left: Vec<bool>,
    /// Model distance between the fore and hind feet's centres, if the body has both.
    pub(crate) length: Option<f32>,
    /// Model distance between the left and right feet's centres, if the body has both and fore
    /// and hind feet as well.
    pub(crate) width: Option<f32>,
}

impl Stance {
    pub(crate) fn of(homes: Vec<Vec3>, forward: Vec3, leg_length: f32) -> Self {
        let left_axis = Vec3::Y.cross(forward);
        let count = homes.len().max(1);
        #[expect(clippy::cast_precision_loss, reason = "at most eight feet")]
        let mean = homes.iter().copied().sum::<Vec3>() / count as f32;
        let fore: Vec<bool> = homes
            .iter()
            .map(|h| (*h - mean).dot(forward) > 0.0)
            .collect();
        let left: Vec<bool> = homes
            .iter()
            .map(|h| (*h - mean).dot(left_axis) > 0.0)
            .collect();
        let centre = |pick: &dyn Fn(usize) -> bool| {
            let chosen: Vec<Vec3> = (0..homes.len())
                .filter(|&i| pick(i))
                .map(|i| homes[i])
                .collect();
            #[expect(clippy::cast_precision_loss, reason = "at most eight feet")]
            (!chosen.is_empty()).then(|| chosen.iter().copied().sum::<Vec3>() / chosen.len() as f32)
        };
        let length = match (centre(&|i| fore[i]), centre(&|i| !fore[i])) {
            (Some(a), Some(b)) => Some((a - b).dot(forward)).filter(|d| *d > 0.1 * leg_length),
            _ => None,
        };
        let width = match (centre(&|i| left[i]), centre(&|i| !left[i])) {
            (Some(a), Some(b)) if length.is_some() => {
                Some((a - b).dot(left_axis)).filter(|d| *d > 0.05 * leg_length)
            }
            _ => None,
        };
        Self {
            homes,
            fore,
            left,
            length,
            width,
        }
    }
}

/// Pitch (nose up positive) and roll (left side up positive) of the plane through `heights`,
/// the ground's world height under each home foot, for a body of `scale`.
pub(crate) fn plane(stance: &Stance, heights: &[f32], scale: f32) -> (f32, f32) {
    // A staggered pair of feet does not define a plane for the torso.
    if stance.homes.len() == 2 {
        return (0.0, 0.0);
    }
    let mean = |pick: &dyn Fn(usize) -> bool| {
        let (sum, n) = heights
            .iter()
            .enumerate()
            .filter(|(i, _)| pick(*i))
            .fold((0.0, 0.0), |(s, n), (_, h)| (s + h, n + 1.0));
        sum / f32::max(n, 1.0)
    };
    let pitch = stance.length.map_or(0.0, |length| {
        (mean(&|i| stance.fore[i]) - mean(&|i| !stance.fore[i]))
            .atan2(length * scale)
            .clamp(-MAX_PITCH, MAX_PITCH)
    });
    let roll = stance.width.map_or(0.0, |width| {
        (ROLL_SHARE * (mean(&|i| stance.left[i]) - mean(&|i| !stance.left[i])).atan2(width * scale))
            .clamp(-MAX_ROLL, MAX_ROLL)
    });
    (pitch, roll)
}

/// Pitch and roll about the centre of the legs' top joints and shift the
/// root in model space, then refresh the model matrices.
pub(crate) fn fit_body(
    locomotion: &Locomotion,
    pitch: f32,
    roll: f32,
    shift: Vec3,
    pose: &mut Pose,
) {
    if pitch == 0.0 && roll == 0.0 && shift == Vec3::ZERO {
        return;
    }
    let forward = locomotion.forward();
    let lateral = forward.cross(Vec3::Y);
    let turn = Quat::from_axis_angle(lateral, pitch) * Quat::from_axis_angle(forward, roll);
    let legs = locomotion.set().legs();
    #[expect(clippy::cast_precision_loss, reason = "at most eight feet")]
    let pivot = if legs.is_empty() {
        pose.model_position(0)
    } else {
        legs.iter()
            .map(|l| pose.model_position(l.chain()[0] as usize))
            .sum::<Vec3>()
            / legs.len() as f32
    };
    pose.rotations[0] = (turn * pose.rotations[0]).normalize();
    pose.translations[0] = pivot + turn * (pose.translations[0] - pivot) + shift;
    pose.globals(locomotion.parents());
}

/// How far the hips must lower along up so a leg whose top is at `top` reaches `target` within
/// `limit`: none when it already does.
pub(crate) fn drop_for(top: Vec3, target: Vec3, limit: f32) -> f32 {
    let v = top - target;
    if v.length() <= limit {
        return 0.0;
    }
    let a = v.y;
    let disc = a * a - v.length_squared() + limit * limit;
    if disc >= 0.0 {
        (a - disc.sqrt()).max(0.0)
    } else {
        a.max(0.0)
    }
}
