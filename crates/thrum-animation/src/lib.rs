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
//! Everything a body remembers advances once for each published tick. A pose is a pure function
//! of the last two ticks and the presentation fraction, so a pause holds it and a second run at
//! another draw cadence shows the same pose at the same tick and fraction. Nothing here writes or
//! offsets the entity's committed transform.

mod body;
mod ground;
mod inertial;
mod leg;
mod look;
mod sample;

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::AssetError;
use thrum_asset::animation::{LocomotionSet, Skeleton};

pub use body::{
    Animator, BEND_SECONDS, Body, HYSTERESIS, LAND_HEIGHT, LEAN_SHARE, MAX_LEAN, OVERREACH_SHARE,
    OVERREACH_SLACK, PACE_HALF_LIFE, PoseReport, RELEASE_SECONDS, SETTLE_HALF_LIFE, START_SHARE,
    STEP_HEIGHT, STEP_SECONDS, TURN_START,
};
pub use ground::{
    BODY_HALF_LIFE, DROP_HALF_LIFE, EXTENSION_SHARE, FOOT_TILT_LIMIT, GROUND_HALF_LIFE, Ground,
    GroundHit, LANDING_HORIZON, MAX_DROP_SHARE, MAX_PITCH, MAX_ROLL, REACH_SHARE, RISE_HALF_LIFE,
    RISE_RATE, ROLL_SHARE, SWING_AHEAD, ground_queries_made,
};
pub use inertial::TRANSITION_SECONDS;
pub use leg::{STRAIGHT_SHARE, solve as solve_leg};
pub use look::{LOOK_HALF_LIFE, LOOK_SIDE_MARGIN};
pub use sample::loop_poses_evaluated;

/// An entity's committed transform as one published tick gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Published {
    /// World position of the entity's origin.
    pub position: Vec3,
    /// Heading about world up, in radians. Zero faces the skeleton's rest forward.
    pub yaw: f32,
    /// What the entity watches, in world space, if anything: its look target.
    pub look: Option<Vec3>,
}

impl Published {
    /// A transform at `position` facing `yaw`.
    #[must_use]
    pub const fn new(position: Vec3, yaw: f32) -> Self {
        Self {
            position,
            yaw,
            look: None,
        }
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

    fn lerp(self, to: Self, alpha: f32) -> Self {
        Self {
            position: self.position.lerp(to.position, alpha),
            yaw: self.yaw + wrap(to.yaw - self.yaw) * alpha,
            look: to.look,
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
    stance: ground::Stance,
    reach: f32,
    landings: Vec<Vec3>,
    hinges: Vec<Vec3>,
}

/// Phases each loop is sampled at to find where its feet meet the ground.
const GROUND_SAMPLES: u16 = 64;

impl Locomotion {
    /// Admit `set` for `skeleton`.
    ///
    /// # Errors
    /// Refuses a set cooked for another skeleton.
    pub fn new(set: Arc<LocomotionSet>, skeleton: &Skeleton) -> Result<Self, AssetError> {
        set.bind(skeleton)?;
        let joints = skeleton.joints();
        let root = Quat::from_array(joints[0].rest.rotation).normalize();
        let forward = root * Vec3::X;
        let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::X);
        let mut locomotion = Self {
            set,
            parents: joints
                .iter()
                .map(|j| usize::try_from(j.parent).ok().filter(|&p| p < joints.len()))
                .collect(),
            forward,
            grounds: Vec::new(),
            stance: ground::Stance::default(),
            reach: 0.0,
            landings: Vec::new(),
            hinges: Vec::new(),
        };
        locomotion.grounds = locomotion.find_grounds();
        locomotion.hinges = locomotion.find_hinges();
        locomotion.stance = locomotion.find_stance();
        locomotion.landings = locomotion.find_landings();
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

    /// Each leg's knee hinge in its top joint's frame, in leg order.
    pub(crate) fn hinges(&self) -> &[Vec3] {
        &self.hinges
    }

    /// Each foot's lowest height over every loop: where the clips have it stand on flat ground.
    fn find_grounds(&self) -> Vec<f32> {
        let legs = self.set.legs();
        let mut grounds = vec![f32::INFINITY; legs.len()];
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
                for (ground, leg) in grounds.iter_mut().zip(legs) {
                    *ground = ground.min(pose.model_position(leg.foot() as usize).y);
                }
            }
        }
        grounds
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
        let homes = legs
            .iter()
            .map(|l| pose.model_position(l.foot() as usize))
            .collect();
        ground::Stance::of(homes, self.forward, self.reach)
    }

    /// Where each loop's clip puts each foot when its contact starts, in model space, loop by
    /// loop in leg order.
    fn find_landings(&self) -> Vec<Vec3> {
        let legs = self.set.legs();
        let mut out = Vec::with_capacity(self.set.loops().len() * legs.len());
        let mut pose = Pose::default();
        for index in 0..self.set.loops().len() {
            for (i, l) in legs.iter().enumerate() {
                sample::sample(self, index, self.set.contact(index, i).start, &mut pose);
                pose.globals(&self.parents);
                out.push(pose.model_position(l.foot() as usize));
            }
        }
        out
    }

    /// Where loop `index`'s clip puts `leg`'s foot when its contact starts, in model space.
    pub(crate) fn landing(&self, index: usize, leg: usize) -> Vec3 {
        self.landings[index * self.set.legs().len() + leg]
    }

    pub(crate) fn stance(&self) -> &ground::Stance {
        &self.stance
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
        for (i, parent) in parents.iter().enumerate() {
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
