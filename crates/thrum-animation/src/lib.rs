//! A body's pose from the motion the world committed for it (ANIMATION mechanisms 1 to 3).
//!
//! Each published tick gives an animated entity's committed transform. [`Body`] reads the
//! displacement and heading it achieved and plays one gait of its [`LocomotionSet`] at a time:
//! a travelling gait's phase advances by achieved distance over the gait's stride, a turn on the
//! spot by achieved heading over its turn angle, and the idle by committed game time. A change
//! of what plays is inertialised: the difference between the shown pose and the new one is
//! recorded once and decays on top of the one pose evaluated. Turn rate bends the joints the set
//! names and leans the body. Planted feet hold where they landed, and each leg is solved
//! analytically to its foot's target. On a [`Ground`] each foot's target meets the ground under
//! it and turns to its normal, the hips lower to keep every target in reach, a four-footed body
//! pitches and rolls to the ground's plane, and a look target turns the neck and head.
//!
//! Each tick also publishes what the game chose for the body (mechanisms 1 and 8): its activity,
//! which plays the clip the rig maps it to in place of the gait while the body stands, its
//! stance, which chooses the locomotion set whose gaits play, and its support. A held body, and
//! one in the air, plays its activity or its idle and advances no gait.
//!
//! Everything a body remembers advances once for each published tick. A pose is a pure function
//! of the last two ticks and the presentation fraction, so a pause holds it and a second run at
//! another draw cadence shows the same pose at the same tick and fraction. Nothing here writes or
//! offsets the entity's committed transform.

pub mod acts;
mod body;
pub mod cloth;
mod face;
pub mod fallen;
mod ground;
mod inertial;
mod leg;
mod look;
mod ragdoll;
pub mod rise;
mod sample;
mod tiers;
pub use face::{Face, FaceError, FacePose, FaceSurface};
pub use ragdoll::{JointFrame, LimitViolation, RagdollError, RagdollMap, ShapePose};
pub use tiers::{MidPose, Tier, TierState};

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::AssetError;
use thrum_asset::animation::{LocomotionSet, Skeleton};

pub use body::{
    Animator, BEND_SECONDS, Body, ClipPhase, Foothold, HYSTERESIS, LAND_HEIGHT, LEAN_SHARE,
    MAX_LEAN, OVERREACH_SHARE, OVERREACH_SLACK, PACE_HALF_LIFE, Playback, PoseReport,
    RELEASE_SECONDS, SETTLE_HALF_LIFE, START_SHARE, STEP_HEIGHT, STEP_SECONDS, TURN_START,
};
pub use ground::{
    BODY_HALF_LIFE, DROP_HALF_LIFE, EXTENSION_SHARE, FOOT_TILT_LIMIT, GROUND_HALF_LIFE, Ground,
    GroundHit, LANDING_HORIZON, MAX_DROP_SHARE, MAX_PITCH, MAX_ROLL, REACH_SHARE, RISE_HALF_LIFE,
    RISE_RATE, ROLL_SHARE, SWING_AHEAD, ground_queries_made,
};
pub use inertial::{
    LARGE_CHANGE, LONGEST_TRANSITION_SECONDS, SMALL_CHANGE, TRANSITION_SECONDS, transition_seconds,
};
pub use leg::{STRAIGHT_SHARE, solve as solve_leg};
pub use look::{LOOK_HALF_LIFE, LOOK_SIDE_MARGIN};
pub(crate) use sample::ONCE_END;
pub use sample::loop_poses_evaluated;

/// A name a rule writes for a body, as a rig names its stances and activities. It is compared
/// by a hash of the name, so it is a small copyable value a tick can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Label(u64);

impl Label {
    /// The label of `name`.
    #[must_use]
    pub const fn new(name: &str) -> Self {
        // FNV-1a, 64 bits.
        let bytes = name.as_bytes();
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
            i += 1;
        }
        Self(hash)
    }
}

/// What holds a body up on a tick (ANIMATION mechanism 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Support {
    /// It stands or travels on the ground.
    #[default]
    Ground,
    /// It is in the air.
    Air,
    /// A rule says it neither stands nor flies: a bird on a perch, a character on a ladder or
    /// carried.
    Held,
}

/// An entity's committed transform as one published tick gave it, with what the game chose for
/// the body on that tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Published {
    /// World position of the entity's origin.
    pub position: Vec3,
    /// Heading about world up, in radians. Zero faces the skeleton's rest forward.
    pub yaw: f32,
    /// How much further it is still turning, in radians, to face the way it is told to. A body goes
    /// forwards or backwards by the way it is told to face, and not by how far round it is.
    pub turning: f32,
    /// What the entity watches, in world space, if anything: its look target.
    pub look: Option<Vec3>,
    /// What the body is doing, if anything: its activity.
    pub activity: Option<Label>,
    /// The body's stance, if any: it chooses the locomotion set whose gaits play.
    pub stance: Option<Label>,
    /// What holds the body up.
    pub support: Support,
}

impl Published {
    /// A transform at `position` facing `yaw`.
    #[must_use]
    pub const fn new(position: Vec3, yaw: f32) -> Self {
        Self {
            position,
            yaw,
            turning: 0.0,
            look: None,
            activity: None,
            stance: None,
            support: Support::Ground,
        }
    }

    /// The same transform, doing `activity`.
    #[must_use]
    pub const fn doing(mut self, activity: Option<Label>) -> Self {
        self.activity = activity;
        self
    }

    /// The same transform, in `stance`.
    #[must_use]
    pub const fn in_stance(mut self, stance: Option<Label>) -> Self {
        self.stance = stance;
        self
    }

    /// The same transform, held up by `support`.
    #[must_use]
    pub const fn supported(mut self, support: Support) -> Self {
        self.support = support;
        self
    }

    /// The same transform, still turning `rest` radians further.
    #[must_use]
    pub const fn turning(mut self, rest: f32) -> Self {
        self.turning = rest;
        self
    }

    /// The same transform, watching `target`.
    #[must_use]
    pub const fn looking_at(mut self, target: Option<Vec3>) -> Self {
        self.look = target;
        self
    }

    /// A transform at `position`, given as an array, facing `yaw`.
    #[must_use]
    pub const fn at(position: [f32; 3], yaw: f32) -> Self {
        Self::new(Vec3::from_array(position), yaw)
    }

    /// The transform the entity is drawn with, on a placement whose own transform is `base`.
    /// It matches the skinned draw's model: base translation plus position, then yaw about the
    /// placement origin, then the base's rotation and scale.
    #[must_use]
    pub fn world(self, base: Mat4) -> Mat4 {
        let mut linear = base;
        let origin = linear.w_axis.truncate();
        linear.w_axis = glam::Vec4::W;
        Mat4::from_translation(origin + self.position) * Mat4::from_quat(self.rotation()) * linear
    }

    /// The heading as a rotation about world up.
    #[must_use]
    pub fn rotation(self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    /// Interpolate published motion for view selection before posing the body.
    #[must_use]
    pub fn lerp(self, to: Self, alpha: f32) -> Self {
        Self {
            position: self.position.lerp(to.position, alpha),
            yaw: self.yaw + wrap(to.yaw - self.yaw) * alpha,
            ..to
        }
    }
}

/// An angle wrapped to `[-pi, pi)`.
pub(crate) fn wrap(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// A locomotion set admitted for its skeleton, shared by every body that plays it.
#[derive(Debug)]
pub struct Locomotion {
    set: Arc<LocomotionSet>,
    parents: Vec<Option<usize>>,
    forward: Vec3,
    grounds: Vec<f32>,
    /// Each foot's lowest height in each loop, loop by loop in leg order.
    lows: Vec<f32>,
    /// For each change from one travel loop to another, by both loops, the phases of the first
    /// where its legs come nearest the second's: a bit for each of `GROUND_SAMPLES`.
    eases: Vec<u64>,
    stance: ground::Stance,
    reach: f32,
    landings: Vec<Vec3>,
    /// How much higher the ball of each foot is than its heel then.
    strikes: Vec<f32>,
    hinges: Vec<Vec3>,
    /// Where the heel and the ball of each foot are from its ankle as the body stands, over the
    /// floor. None for a set whose feet are their joints.
    soles: Vec<[Vec3; 2]>,
    /// The place between the tops of the legs, on the floor.
    hips: Vec3,
    /// The last joint that hangs from each, or the last of all where they do not follow it.
    lasts: Vec<usize>,
    stances: Vec<Label>,
    activities: Vec<Label>,
    /// What a body does over its walk is done by these.
    acts: acts::Parts,
}

/// Phases each loop is sampled at to find where its feet meet the ground.
const GROUND_SAMPLES: u16 = 64;
/// How far from the nearest to the furthest its legs come, over a cycle, a gait may be from the
/// next when it changes to it.
const EASE_SHARE: f32 = 0.25;

impl Locomotion {
    /// Admit `set` for `skeleton`.
    ///
    /// # Errors
    /// Refuses a mismatched skeleton or a leg that cannot be solved at rest.
    pub fn new(set: Arc<LocomotionSet>, skeleton: &Skeleton) -> Result<Self, AssetError> {
        set.bind(skeleton)?;
        if thrum_asset::animation::Leg::invalid_at_rest(set.legs(), skeleton.joints()).is_some() {
            return Err(AssetError::Malformed(
                "locomotion leg hierarchy or rest lengths",
            ));
        }
        let joints = skeleton.joints();
        let root = Quat::from_array(joints[0].rest.rotation).normalize();
        let forward = set.forward().map_or(root * Vec3::X, Vec3::from);
        let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::X);
        let mut locomotion = Self {
            set,
            parents: joints
                .iter()
                .map(|j| usize::try_from(j.parent).ok().filter(|&p| p < joints.len()))
                .collect(),
            forward,
            grounds: Vec::new(),
            lows: Vec::new(),
            eases: Vec::new(),
            stance: ground::Stance::default(),
            reach: 0.0,
            landings: Vec::new(),
            strikes: Vec::new(),
            hinges: Vec::new(),
            soles: Vec::new(),
            hips: Vec3::ZERO,
            lasts: Vec::new(),
            stances: Vec::new(),
            activities: Vec::new(),
            acts: acts::Parts::default(),
        };
        locomotion.lasts = lasts(&locomotion.parents);
        locomotion.stances = locomotion
            .set
            .stances()
            .iter()
            .map(|s| Label::new(s.name()))
            .collect();
        locomotion.activities = locomotion
            .set
            .activities()
            .iter()
            .map(|a| Label::new(a.name()))
            .collect();
        locomotion.lows = locomotion.find_lows();
        locomotion.grounds = locomotion.find_grounds();
        locomotion.eases = locomotion.find_eases();
        locomotion.hinges = locomotion.find_hinges();
        locomotion.stance = locomotion.find_stance();
        (locomotion.landings, locomotion.strikes) = locomotion.find_landings();
        locomotion.acts = acts::Parts::new(&locomotion);
        Ok(locomotion)
    }

    /// Each leg's knee hinge in its top joint's frame: the axis it bends about where its clips
    /// bend it most. A leg the clips hold straight bends about the body's lateral axis.
    fn find_hinges(&self) -> Vec<Vec3> {
        let legs = self.set.legs();
        let lateral = self.forward.cross(Vec3::Y);
        let mut best = vec![(0.0_f32, None); legs.len()];
        let mut pose = Pose::default();
        for index in 0..self.set.loops().len() {
            for k in 0..GROUND_SAMPLES {
                sample::sample(
                    self,
                    index,
                    f32::from(k) / f32::from(GROUND_SAMPLES),
                    &mut pose,
                );
                pose.globals(&self.parents);
                for ((sine, hinge), l) in best.iter_mut().zip(legs) {
                    let (bend, top) = leg::bend(&pose, l);
                    if bend.length() > *sine {
                        *sine = bend.length();
                        *hinge = Some(top.inverse() * bend.normalize());
                    }
                }
            }
        }
        legs.iter()
            .zip(best)
            .map(|(l, (sine, hinge))| {
                hinge
                    .filter(|_| sine > leg::STRAIGHT_SINE)
                    .unwrap_or_else(|| {
                        // Straight in every clip: the lateral axis, in the rest pose's top frame.
                        sample::sample(self, 0, 0.0, &mut pose);
                        pose.globals(&self.parents);
                        pose.model_rotation(l.chain()[0] as usize).inverse() * lateral
                    })
            })
            .collect()
    }

    /// The joints that what a body does over its walk is done by.
    pub(crate) fn acts(&self) -> &acts::Parts {
        &self.acts
    }

    /// Each leg's knee hinge in its top joint's frame, in leg order.
    pub(crate) fn hinges(&self) -> &[Vec3] {
        &self.hinges
    }

    /// Each foot's lowest height over the loops a body stands and travels in: where the clips have
    /// it stand on flat ground. An activity may fold a leg lower than it stands, as a deer lying
    /// down does, so it counts only in a rig with nothing else.
    fn find_grounds(&self) -> Vec<f32> {
        let legs = self.set.legs().len();
        let standing: Vec<usize> = (0..self.set.loops().len())
            .filter(|&i| !self.set.loops()[i].role().is_activity())
            .collect();
        let loops = if standing.is_empty() {
            (0..self.set.loops().len()).collect()
        } else {
            standing
        };
        (0..legs)
            .map(|leg| {
                loops
                    .iter()
                    .map(|&l| self.lows[l * legs + leg])
                    .fold(f32::INFINITY, f32::min)
            })
            .collect()
    }

    /// The lowest loop `index` may carry `leg`'s foot over flat ground: where it stands, or lower
    /// in an activity that folds it lower.
    pub(crate) fn floor(&self, index: usize, leg: usize) -> f32 {
        self.grounds[leg].min(self.lows[index * self.set.legs().len() + leg])
    }

    fn find_lows(&self) -> Vec<f32> {
        let legs = self.set.legs();
        let mut lows = vec![f32::INFINITY; self.set.loops().len() * legs.len()];
        let mut pose = Pose::default();
        for index in 0..self.set.loops().len() {
            for k in 0..GROUND_SAMPLES {
                sample::sample(
                    self,
                    index,
                    f32::from(k) / f32::from(GROUND_SAMPLES),
                    &mut pose,
                );
                pose.globals(&self.parents);
                for (low, leg) in lows[index * legs.len()..].iter_mut().zip(legs) {
                    *low = low.min(pose.model_position(leg.foot() as usize).y);
                }
            }
        }
        lows
    }

    /// Whether `from`'s legs at `phase` are near enough `to`'s for one travel loop to change to the
    /// other. A change from any other loop may start at once.
    pub(crate) fn eases(&self, from: usize, to: usize, phase: f32) -> bool {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a phase in 0 to 1"
        )]
        let slot = (phase.rem_euclid(1.0) * f32::from(GROUND_SAMPLES)) as u16 % GROUND_SAMPLES;
        self.eases[from * self.set.loops().len() + to] >> slot & 1 == 1
    }

    fn find_eases(&self) -> Vec<u64> {
        let count = self.set.loops().len();
        let mut eases = vec![u64::MAX; count * count];
        let [mut old, mut new] = [Pose::default(), Pose::default()];
        for from in 0..count {
            for to in 0..count {
                let phase = |k: u16| f32::from(k) / f32::from(GROUND_SAMPLES);
                let apart: Option<Vec<f32>> = (0..GROUND_SAMPLES)
                    .map(|k| {
                        let matched = self.set.matching_phase(from, to, phase(k))?;
                        sample::sample(self, from, phase(k), &mut old);
                        sample::sample(self, to, matched, &mut new);
                        old.globals(&self.parents);
                        new.globals(&self.parents);
                        let joints = self
                            .set
                            .legs()
                            .iter()
                            .flat_map(thrum_asset::animation::Leg::chain);
                        Some(
                            joints
                                .map(|&j| {
                                    let j = j as usize;
                                    (old.model_position(j) - new.model_position(j)).length()
                                })
                                .sum(),
                        )
                    })
                    .collect();
                let Some(apart) = apart else { continue };
                let near = apart.iter().copied().fold(f32::INFINITY, f32::min);
                let far = apart.iter().copied().fold(0.0, f32::max);
                let within = near + EASE_SHARE * (far - near);
                eases[from * count + to] = apart
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| **d <= within)
                    .fold(0, |bits, (k, _)| bits | 1 << k);
            }
        }
        eases
    }

    /// Where each foot stands in the idle's first frame (or the first loop's), and the longest
    /// leg's reach there.
    fn find_stance(&mut self) -> ground::Stance {
        let mut pose = Pose::default();
        sample::sample(self, self.set.idle().unwrap_or(0), 0.0, &mut pose);
        pose.globals(&self.parents);
        let legs = self.set.legs();
        self.reach = legs
            .iter()
            .map(|l| leg::reach(&pose, l))
            .fold(0.0, f32::max);
        let tops = legs
            .iter()
            .map(|l| pose.model_position(l.chain()[0] as usize))
            .sum::<Vec3>();
        #[expect(clippy::cast_precision_loss, reason = "at most eight feet")]
        let count = legs.len().max(1) as f32;
        self.hips = (tops / count).with_y(0.0);
        let homes: Vec<Vec3> = legs
            .iter()
            .map(|l| pose.model_position(l.foot() as usize))
            .collect();
        if !self.set.soles().is_empty() {
            let flat = |(leg, home): (usize, &Vec3)| {
                body::soles(self, leg, &pose).map(|point| (point - *home).with_y(0.0))
            };
            self.soles = homes.iter().enumerate().map(flat).collect();
        }
        ground::Stance::of(homes, self.forward, self.reach)
    }

    /// Where each loop's clip puts each foot when its contact starts, in model space, loop by
    /// loop in leg order.
    fn find_landings(&self) -> (Vec<Vec3>, Vec<f32>) {
        let legs = self.set.legs();
        let mut out = Vec::with_capacity(self.set.loops().len() * legs.len());
        let mut strikes = Vec::with_capacity(out.capacity());
        let mut pose = Pose::default();
        for index in 0..self.set.loops().len() {
            for (i, l) in legs.iter().enumerate() {
                sample::sample(self, index, self.set.contact(index, i).start, &mut pose);
                pose.globals(&self.parents);
                out.push(pose.model_position(l.foot() as usize));
                let [heel, ball] = body::soles(self, i, &pose);
                strikes.push(ball.y - heel.y);
            }
        }
        (out, strikes)
    }

    /// How much higher the ball of `leg`'s foot is than its heel as loop `index` lands it.
    pub(crate) fn strike(&self, index: usize, leg: usize) -> f32 {
        self.strikes[index * self.set.legs().len() + leg]
    }

    /// Where loop `index`'s clip puts `leg`'s foot when its contact starts, in model space.
    pub(crate) fn landing(&self, index: usize, leg: usize) -> Vec3 {
        self.landings[index * self.set.legs().len() + leg]
    }

    pub(crate) fn stance(&self) -> &ground::Stance {
        &self.stance
    }

    /// Where the heel and the ball of `leg`'s foot are from its ankle as the body stands, over the
    /// floor, or `None` for a set whose feet are their joints.
    pub(crate) fn sole(&self, leg: usize) -> Option<[Vec3; 2]> {
        self.soles.get(leg).copied()
    }

    /// The place between the tops of the legs, on the floor.
    pub(crate) fn hips(&self) -> Vec3 {
        self.hips
    }

    /// The last joint that hangs from each joint.
    pub(crate) fn lasts(&self) -> &[usize] {
        &self.lasts
    }

    /// The longest leg's reach in model space.
    #[must_use]
    pub fn leg_reach(&self) -> f32 {
        self.reach
    }

    /// The height, in model space, at which each foot stands on flat ground, in leg order. No
    /// foot is drawn below it.
    #[must_use]
    pub fn grounds(&self) -> &[f32] {
        &self.grounds
    }

    /// The locomotion set `stance` chooses: the stance's own when the rig names it, otherwise
    /// the default set, 0.
    #[must_use]
    pub fn set_for(&self, stance: Option<Label>) -> usize {
        stance
            .and_then(|s| self.stances.iter().position(|&l| l == s))
            .map_or(0, |n| n + 1)
    }

    /// The activity the rig maps `activity` to, by its index, if it names it.
    #[must_use]
    pub fn activity_for(&self, activity: Option<Label>) -> Option<usize> {
        activity.and_then(|a| self.activities.iter().position(|&l| l == a))
    }

    /// The set.
    #[must_use]
    pub fn set(&self) -> &LocomotionSet {
        &self.set
    }

    /// Palette length.
    #[must_use]
    pub fn joint_count(&self) -> usize {
        self.parents.len()
    }

    /// Each joint's parent, `None` at the root.
    #[must_use]
    pub fn parents(&self) -> &[Option<usize>] {
        &self.parents
    }

    /// The skeleton's rest forward in model space, on the ground plane.
    #[must_use]
    pub fn forward(&self) -> Vec3 {
        self.forward
    }
}

/// The last joint that hangs from each: those between hang from it too, but in a skeleton whose
/// joints are in another order, where it is the last of all.
pub(crate) fn lasts(parents: &[Option<usize>]) -> Vec<usize> {
    let count = parents.len();
    let mut lasts: Vec<usize> = (0..count).collect();
    for joint in (0..count).rev() {
        if let Some(parent) = parents[joint] {
            lasts[parent] = lasts[parent].max(lasts[joint]);
        }
    }
    let within = |joint: usize, above: usize| {
        let mut joint = Some(joint);
        while let Some(here) = joint.filter(|here| *here != above) {
            joint = parents[here];
        }
        joint.is_some()
    };
    let ordered = |joint: &usize| (*joint..=lasts[*joint]).all(|below| within(below, *joint));
    let whole: Vec<bool> = (0..count).map(|joint| ordered(&joint)).collect();
    for (last, whole) in lasts.iter_mut().zip(whole) {
        if !whole {
            *last = count - 1;
        }
    }
    lasts
}

/// A pose in model space: each joint's local transform and its model-space matrix.
#[derive(Clone, Debug, Default)]
pub struct Pose {
    /// Parent-relative rotation of each joint.
    pub rotations: Vec<Quat>,
    /// Parent-relative translation of each joint.
    pub translations: Vec<Vec3>,
    /// Parent-relative scale of each joint.
    pub scales: Vec<Vec3>,
    /// Model-space matrix of each joint, filled by [`Pose::globals`].
    pub model: Vec<Mat4>,
}

impl Pose {
    pub(crate) fn resize(&mut self, joints: usize) {
        self.rotations.resize(joints, Quat::IDENTITY);
        self.translations.resize(joints, Vec3::ZERO);
        self.scales.resize(joints, Vec3::ONE);
        self.model.resize(joints, Mat4::IDENTITY);
    }

    /// Recompute every model-space matrix from the local transforms.
    pub fn globals(&mut self, parents: &[Option<usize>]) {
        self.globals_of(parents, 0..=parents.len().saturating_sub(1));
    }

    /// The same for `joints` alone, whose parents outside them have theirs.
    pub(crate) fn globals_of(
        &mut self,
        parents: &[Option<usize>],
        joints: std::ops::RangeInclusive<usize>,
    ) {
        for i in joints.take_while(|joint| *joint < parents.len()) {
            let parent = parents[i];
            let local = Mat4::from_scale_rotation_translation(
                self.scales[i],
                self.rotations[i],
                self.translations[i],
            );
            self.model[i] = parent.map_or(local, |p| self.model[p] * local);
        }
    }

    /// Model-space rotation of joint `i`, from its matrix.
    #[must_use]
    pub fn model_rotation(&self, i: usize) -> Quat {
        let (_, rotation, _) = self.model[i].to_scale_rotation_translation();
        rotation
    }

    /// Model-space position of joint `i`.
    #[must_use]
    pub fn model_position(&self, i: usize) -> Vec3 {
        self.model[i].w_axis.truncate()
    }
}
