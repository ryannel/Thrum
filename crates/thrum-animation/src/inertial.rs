//! Inertialisation: the difference between the pose shown before a change and the new pose,
//! recorded once with its rate of change and decayed to nothing by a quintic over the
//! transition (Bollo, "Inertialization: High-Performance Animation Transitions in Gears of War",
//! GDC 2018). The polynomial starts at the recorded difference and rate and ends at zero with
//! zero rate and acceleration, so the shown pose and its rate are continuous at the change. The
//! rate's part ends sooner than the difference's, so a fast limb does not overshoot.
use glam::{Quat, Vec3};

use crate::Pose;

/// How long a change takes to decay, in seconds, when no joint turns further than
/// [`SMALL_CHANGE`]: a change of gait or a step into a loop.
pub const TRANSITION_SECONDS: f32 = 0.3;
/// How long a change takes when some joint turns by [`LARGE_CHANGE`] or more: a whole-body change
/// such as kneeling to standing, which carries the body's weight rather than snapping.
pub const LONGEST_TRANSITION_SECONDS: f32 = 0.8;
/// The largest joint rotation, in radians, a change of [`TRANSITION_SECONDS`] covers.
pub const SMALL_CHANGE: f32 = 0.5;
/// The joint rotation, in radians, from which a change takes [`LONGEST_TRANSITION_SECONDS`].
pub const LARGE_CHANGE: f32 = 1.2;

/// The longest a change carries on the speed a joint had, in seconds: over a longer one a fast
/// swinging limb would be flung well past both the pose it leaves and the one it joins.
const CARRY_SECONDS: f32 = 0.12;

/// How long a change takes whose largest joint rotation is `angle` radians: the shortest time
/// for a small change, the longest for a whole-body one, and in proportion between.
#[must_use]
pub fn transition_seconds(angle: f32) -> f32 {
    let share = ((angle - SMALL_CHANGE) / (LARGE_CHANGE - SMALL_CHANGE)).clamp(0.0, 1.0);
    TRANSITION_SECONDS + share * (LONGEST_TRANSITION_SECONDS - TRANSITION_SECONDS)
}

/// One scalar's decay: its value at `t` seconds after the change.
#[derive(Clone, Copy, Debug, Default)]
struct Quintic {
    x0: f32,
    v0: f32,
    a0: f32,
    a: f32,
    b: f32,
    c: f32,
}

impl Quintic {
    fn new(x0: f32, v0: f32, t1: f32) -> Self {
        // Bollo's choice of starting acceleration keeps the curve from overshooting, taken
        // with the sign of the difference.
        let a0 = (-8.0 * v0 * t1 - 20.0 * x0) / (t1 * t1);
        let a0 = if a0 * x0 < 0.0 { 0.0 } else { a0 };
        let (t2, t3) = (t1 * t1, t1 * t1 * t1);
        Self {
            x0,
            v0,
            a0,
            a: -(a0 * t2 + 6.0 * v0 * t1 + 12.0 * x0) / (2.0 * t3 * t2),
            b: (3.0 * a0 * t2 + 16.0 * v0 * t1 + 30.0 * x0) / (2.0 * t2 * t2),
            c: -(3.0 * a0 * t2 + 12.0 * v0 * t1 + 20.0 * x0) / (2.0 * t3),
        }
    }

    fn at(&self, t: f32, t1: f32) -> f32 {
        if t >= t1 {
            return 0.0;
        }
        let t = t.max(0.0);
        ((((self.a * t + self.b) * t + self.c) * t + 0.5 * self.a0) * t + self.v0) * t + self.x0
    }
}

/// A world offset and its rate, decayed to nothing over `seconds` like a joint's difference.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Decay {
    axes: [Quintic; 3],
    seconds: f32,
}

impl Decay {
    pub(crate) fn new(offset: Vec3, rate: Vec3, seconds: f32) -> Self {
        Self {
            axes: [0, 1, 2].map(|i| Quintic::new(offset[i], rate[i], seconds)),
            seconds,
        }
    }

    /// The offset left `t` seconds after the start.
    pub(crate) fn at(&self, t: f32) -> Vec3 {
        Vec3::from_array(self.axes.map(|q| q.at(t, self.seconds)))
    }
}

/// A joint scalar's difference, and separately the speed it had, which is shed sooner.
#[derive(Clone, Copy, Debug, Default)]
struct Carried {
    difference: Quintic,
    speed: Quintic,
}

impl Carried {
    fn new(x0: f32, v0: f32, t1: f32) -> Self {
        Self {
            difference: Quintic::new(x0, 0.0, t1),
            speed: Quintic::new(0.0, v0, t1.min(CARRY_SECONDS)),
        }
    }

    fn at(&self, t: f32, t1: f32) -> f32 {
        self.difference.at(t, t1) + self.speed.at(t, t1.min(CARRY_SECONDS))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct JointOffset {
    rotation: [Carried; 3],
    translation: [Carried; 3],
    /// Seconds this joint's difference takes to decay: at most the change's.
    seconds: f32,
}

/// The recorded difference of one change, for every joint.
#[derive(Clone, Debug)]
pub(crate) struct Transition {
    /// Tick the change took effect at.
    pub(crate) start: u64,
    /// Seconds the difference takes to decay, from its largest joint rotation.
    seconds: f32,
    joints: Vec<JointOffset>,
}

/// A rotation's log map: axis times angle, on the short way round.
fn log(q: Quat) -> Vec3 {
    let q = if q.w < 0.0 { -q } else { q };
    let (axis, angle) = q.to_axis_angle();
    if angle.is_finite() && axis.is_finite() {
        axis * angle
    } else {
        Vec3::ZERO
    }
}

fn exp(v: Vec3) -> Quat {
    let angle = v.length();
    if angle < 1e-9 {
        Quat::IDENTITY
    } else {
        Quat::from_axis_angle(v / angle, angle)
    }
}

impl Transition {
    /// Record the change at tick `start` from the shown pose `old` (with `old_before`, the shown
    /// pose one tick of `dt` seconds earlier) to the new pose `new` (with `new_before`, where the
    /// new gait would have been one tick earlier under the same motion), to be gone within
    /// `longest` seconds. `sooner` gives the seconds by which a joint's difference must be gone
    /// when that is before the change's end.
    pub(crate) fn record(
        start: u64,
        dt: f32,
        old: &Pose,
        old_before: &Pose,
        new: &Pose,
        new_before: &Pose,
        longest: f32,
        sooner: impl Fn(usize) -> Option<f32>,
    ) -> Self {
        let angle = (0..new.rotations.len())
            .map(|j| log(old.rotations[j] * new.rotations[j].inverse()).length())
            .fold(0.0, f32::max);
        let seconds = transition_seconds(angle).min(longest);
        let joints = (0..new.rotations.len())
            .map(|j| {
                let x_rot = log(old.rotations[j] * new.rotations[j].inverse());
                let old_rate = log(old.rotations[j] * old_before.rotations[j].inverse()) / dt;
                let new_rate = log(new.rotations[j] * new_before.rotations[j].inverse()) / dt;
                let v_rot = old_rate - new_rate;
                let x_pos = old.translations[j] - new.translations[j];
                let v_pos = (old.translations[j]
                    - old_before.translations[j]
                    - (new.translations[j] - new_before.translations[j]))
                    / dt;
                let seconds = sooner(j).map_or(seconds, |s| s.min(seconds));
                JointOffset {
                    seconds,
                    rotation: [0, 1, 2].map(|i| Carried::new(x_rot[i], v_rot[i], seconds)),
                    translation: [0, 1, 2].map(|i| Carried::new(x_pos[i], v_pos[i], seconds)),
                }
            })
            .collect();
        Self {
            start,
            seconds,
            joints,
        }
    }

    /// Whether the difference has decayed to nothing by `seconds` after the change.
    pub(crate) fn finished(&self, seconds: f32) -> bool {
        seconds >= self.seconds
    }

    /// Seconds the difference takes to decay.
    pub(crate) fn seconds(&self) -> f32 {
        self.seconds
    }

    /// The largest rotation (radians) or translation (model units) left of the difference
    /// `seconds` after the change.
    pub(crate) fn remaining(&self, seconds: f32) -> f32 {
        if self.finished(seconds) {
            return 0.0;
        }
        self.joints
            .iter()
            .flat_map(|o| {
                let joint = o.rotation.iter().chain(&o.translation);
                joint.map(|q| q.at(seconds, o.seconds).abs())
            })
            .fold(0.0, f32::max)
    }

    /// Add the difference left `seconds` after the change on top of `pose`.
    pub(crate) fn apply(&self, seconds: f32, pose: &mut Pose) {
        if self.finished(seconds) {
            return;
        }
        for (j, offset) in self.joints.iter().enumerate() {
            let r = Vec3::from(offset.rotation.map(|q| q.at(seconds, offset.seconds)));
            let p = Vec3::from(offset.translation.map(|q| q.at(seconds, offset.seconds)));
            pose.rotations[j] = (exp(r) * pose.rotations[j]).normalize();
            pose.translations[j] += p;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_joint_due_sooner_sheds_its_difference_sooner() {
        let pose = |angle: f32| Pose {
            rotations: vec![Quat::from_rotation_z(angle); 2],
            translations: vec![Vec3::ZERO; 2],
            ..Pose::default()
        };
        // A large change, so the whole takes longest; the second joint is due in a tenth of a second.
        let (old, new) = (pose(1.4), pose(0.0));
        let sooner = |joint: usize| (joint == 1).then_some(0.1);
        let change = Transition::record(
            0,
            0.01,
            &old,
            &old,
            &new,
            &new,
            LONGEST_TRANSITION_SECONDS,
            sooner,
        );
        assert_eq!(change.seconds(), LONGEST_TRANSITION_SECONDS);
        let mut shown = new.clone();
        change.apply(0.1, &mut shown);
        assert!(shown.rotations[0].angle_between(Quat::IDENTITY) > 0.5);
        assert!(shown.rotations[1].angle_between(Quat::IDENTITY) < 1e-5);
    }

    #[test]
    fn a_fast_joint_is_not_flung_past_the_poses_it_changes_between() {
        let pose = |angle: f32| Pose {
            rotations: vec![Quat::from_rotation_z(angle)],
            translations: vec![Vec3::ZERO],
            ..Pose::default()
        };
        // A swinging limb at ten radians a second changes to a still one a little behind it.
        let (before, old, new) = (pose(0.1), pose(0.2), pose(0.0));
        let longest = LONGEST_TRANSITION_SECONDS;
        let change = Transition::record(0, 0.01, &old, &before, &new, &new, longest, |_| None);
        let furthest = (0..80_u8)
            .map(|i| {
                let mut shown = new.clone();
                change.apply(f32::from(i) * 0.01, &mut shown);
                shown.rotations[0].angle_between(Quat::IDENTITY)
            })
            .fold(0.0, f32::max);
        assert!(furthest < 0.4, "it swings on to {furthest} radians");
    }
}
