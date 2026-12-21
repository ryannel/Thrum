//! Ragdoll pose-to-shape and shape-to-pose mappings and joint limit checks
//! (ANIMATION mechanism 11).
use std::fmt;
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use thrum_asset::animation::{JointTransform, ROOT_PARENT, RagdollJointKind, RagdollRig, Skeleton};

/// Tolerance below which angular limit excess is treated as rounding noise, in radians.
const LIMIT_EPSILON: f32 = 1e-4;

/// World-space rigid placement of one ragdoll shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapePose {
    /// World position of the shape's centre, in metres.
    pub position: Vec3,
    /// World orientation of the shape (unit quaternion).
    pub rotation: Quat,
}

/// World-space anchor and orientation of one ragdoll joint, for diagnostics and overlays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointFrame {
    /// World position of the joint pivot, in metres.
    pub position: Vec3,
    /// World orientation of the joint frame (local +X is the primary hinge/twist/slider axis).
    pub rotation: Quat,
    /// Joint kind.
    pub kind: RagdollJointKind,
}

/// A joint whose relative rotation in a pose lies outside its cooked angular limits.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitViolation {
    /// Name of the child bone of the joint.
    pub bone: String,
    /// Index of the joint in [`RagdollRig::joints`].
    pub joint: usize,
    /// How far the pose exceeds the joint's limit, in radians.
    pub excess_radians: f32,
}

/// Errors returned when constructing or applying a [`RagdollMap`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RagdollError {
    /// The ragdoll rig's binding hash does not match the skeleton.
    BindingMismatch,
    /// A ragdoll body references a skeleton joint index that does not exist.
    JointOutOfRange {
        /// Index of the ragdoll body.
        body: usize,
        /// Referenced skeleton joint index.
        joint: u32,
    },
    /// The local pose slice length does not equal the skeleton's joint count.
    PoseLengthMismatch {
        /// Expected number of joints.
        expected: usize,
        /// Provided number of joints.
        actual: usize,
    },
    /// The shape pose slice length does not equal the ragdoll rig's body count.
    ShapeCountMismatch {
        /// Expected number of bodies.
        expected: usize,
        /// Provided number of shapes.
        actual: usize,
    },
}

impl fmt::Display for RagdollError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BindingMismatch => {
                write!(f, "ragdoll rig binding does not match the skeleton")
            }
            Self::JointOutOfRange { body, joint } => {
                write!(
                    f,
                    "ragdoll body {body} references out-of-range joint {joint}"
                )
            }
            Self::PoseLengthMismatch { expected, actual } => {
                write!(f, "pose has {actual} joints, skeleton has {expected}")
            }
            Self::ShapeCountMismatch { expected, actual } => {
                write!(f, "expected {expected} ragdoll shapes, got {actual}")
            }
        }
    }
}

impl std::error::Error for RagdollError {}

/// Maps between a skeleton's local pose and its cooked [`RagdollRig`]'s rigid shape placements,
/// and reports joints whose pose exceeds their cooked limits.
#[derive(Clone, Debug)]
pub struct RagdollMap {
    skeleton: Arc<Skeleton>,
    rig: Arc<RagdollRig>,
    joint_to_body: Vec<Option<usize>>,
}

impl RagdollMap {
    /// Bind a [`RagdollRig`] to its [`Skeleton`].
    ///
    /// # Errors
    /// Returns [`RagdollError::BindingMismatch`] if the rig's binding hash does not match the
    /// skeleton, or [`RagdollError::JointOutOfRange`] if any body references a missing joint.
    pub fn new(skeleton: Arc<Skeleton>, rig: Arc<RagdollRig>) -> Result<Self, RagdollError> {
        if !rig.matches(&skeleton) {
            return Err(RagdollError::BindingMismatch);
        }
        let joint_count = skeleton.joints().len();
        let mut joint_to_body = vec![None; joint_count];
        for (body_idx, body) in rig.bodies().iter().enumerate() {
            let j = body.joint as usize;
            if j >= joint_count {
                return Err(RagdollError::JointOutOfRange {
                    body: body_idx,
                    joint: body.joint,
                });
            }
            joint_to_body[j] = Some(body_idx);
        }
        Ok(Self {
            skeleton,
            rig,
            joint_to_body,
        })
    }

    /// The bound skeleton.
    #[must_use]
    pub fn skeleton(&self) -> &Skeleton {
        &self.skeleton
    }

    /// The bound ragdoll rig.
    #[must_use]
    pub fn rig(&self) -> &RagdollRig {
        &self.rig
    }

    /// Map a local skeleton pose (under entity transform `root`) to the world-space placement of
    /// each ragdoll shape.
    ///
    /// # Errors
    /// Returns [`RagdollError::PoseLengthMismatch`] if `pose.len()` differs from the skeleton's
    /// joint count.
    pub fn pose_to_shapes(
        &self,
        root: Mat4,
        pose: &[JointTransform],
    ) -> Result<Vec<ShapePose>, RagdollError> {
        let world = self.world_poses(root, pose)?;
        let mut shapes = Vec::with_capacity(self.rig.bodies().len());
        for body in self.rig.bodies() {
            let (p_bone, q_bone, s_bone) = world[body.joint as usize];
            let position = p_bone + q_bone * (s_bone * body.offset_vec());
            let rotation = (q_bone * body.rotation_quat()).normalize();
            shapes.push(ShapePose { position, rotation });
        }
        Ok(shapes)
    }

    /// Recover a local skeleton pose from world-space ragdoll shape placements.
    ///
    /// Unmapped joints (such as a ground `root` joint above `pelvis`) and joint scales are taken
    /// from `base`.
    ///
    /// # Errors
    /// Returns [`RagdollError::ShapeCountMismatch`] or [`RagdollError::PoseLengthMismatch`] if
    /// slice lengths do not match the rig or skeleton.
    pub fn shapes_to_pose(
        &self,
        root: Mat4,
        shapes: &[ShapePose],
        base: &[JointTransform],
    ) -> Result<Vec<JointTransform>, RagdollError> {
        let bodies = self.rig.bodies();
        if shapes.len() != bodies.len() {
            return Err(RagdollError::ShapeCountMismatch {
                expected: bodies.len(),
                actual: shapes.len(),
            });
        }
        let joints = self.skeleton.joints();
        if base.len() != joints.len() {
            return Err(RagdollError::PoseLengthMismatch {
                expected: joints.len(),
                actual: base.len(),
            });
        }

        let (_, q_root, p_root) = root.to_scale_rotation_translation();
        let q_root = q_root.normalize();

        let mut bone_world = Vec::with_capacity(joints.len());
        let mut out = Vec::with_capacity(joints.len());

        for (j, joint) in joints.iter().enumerate() {
            let (p_parent, q_parent) = if joint.parent == ROOT_PARENT {
                (p_root, q_root)
            } else {
                bone_world[joint.parent as usize]
            };

            if let Some(body_idx) = self.joint_to_body[j] {
                let body = &bodies[body_idx];
                let shape = shapes[body_idx];
                let q_bone =
                    (shape.rotation.normalize() * body.rotation_quat().conjugate()).normalize();
                let p_bone = shape.position - q_bone * body.offset_vec();
                let local_rot = (q_parent.conjugate() * q_bone).normalize();
                let local_trans = q_parent.conjugate() * (p_bone - p_parent);
                bone_world.push((p_bone, q_bone));
                out.push(JointTransform {
                    translation: local_trans.to_array(),
                    rotation: local_rot.to_array(),
                    scale: base[j].scale,
                });
            } else {
                let local_q = Quat::from_array(base[j].rotation).normalize();
                let p_bone = p_parent + q_parent * Vec3::from_array(base[j].translation);
                let q_bone = (q_parent * local_q).normalize();
                bone_world.push((p_bone, q_bone));
                out.push(base[j]);
            }
        }
        Ok(out)
    }

    /// World-space anchor and frame orientation of each ragdoll joint for a pose.
    ///
    /// # Errors
    /// Returns [`RagdollError::PoseLengthMismatch`] if `pose.len()` differs from the skeleton's
    /// joint count.
    pub fn joint_frames(
        &self,
        root: Mat4,
        pose: &[JointTransform],
    ) -> Result<Vec<JointFrame>, RagdollError> {
        let world = self.world_poses(root, pose)?;
        let bodies = self.rig.bodies();
        let mut frames = Vec::with_capacity(self.rig.joints().len());
        for joint in self.rig.joints() {
            let child_body = &bodies[joint.child_body as usize];
            let (p_bone, q_bone, s_bone) = world[child_body.joint as usize];
            let position = p_bone + q_bone * (s_bone * joint.child_anchor_vec());
            let rotation = (q_bone * joint.child_frame_quat()).normalize();
            let kind = joint.kind().unwrap_or(RagdollJointKind::Fixed);
            frames.push(JointFrame {
                position,
                rotation,
                kind,
            });
        }
        Ok(frames)
    }

    /// Report every ragdoll joint that `pose` places outside its cooked angular limits, naming
    /// the child bone and how far (in radians) it exceeds the limit.
    ///
    /// # Errors
    /// Returns [`RagdollError::PoseLengthMismatch`] if `pose.len()` differs from the skeleton's
    /// joint count.
    pub fn check_limits(
        &self,
        pose: &[JointTransform],
    ) -> Result<Vec<LimitViolation>, RagdollError> {
        let world = self.world_poses(Mat4::IDENTITY, pose)?;
        let bodies = self.rig.bodies();
        let mut violations = Vec::new();
        for (joint_index, joint) in self.rig.joints().iter().enumerate() {
            let parent_body = &bodies[joint.parent_body as usize];
            let child_body = &bodies[joint.child_body as usize];
            let q_parent =
                (world[parent_body.joint as usize].1 * joint.parent_frame_quat()).normalize();
            let q_child =
                (world[child_body.joint as usize].1 * joint.child_frame_quat()).normalize();
            let q_rel = canonical((q_parent.conjugate() * q_child).normalize());
            let kind = joint.kind().unwrap_or(RagdollJointKind::Fixed);
            let excess = joint_limit_excess(kind, joint.limits, q_rel);
            if excess > LIMIT_EPSILON {
                violations.push(LimitViolation {
                    bone: child_body.name().to_owned(),
                    joint: joint_index,
                    excess_radians: excess,
                });
            }
        }
        Ok(violations)
    }

    fn world_poses(
        &self,
        root: Mat4,
        pose: &[JointTransform],
    ) -> Result<Vec<(Vec3, Quat, Vec3)>, RagdollError> {
        let joints = self.skeleton.joints();
        if pose.len() != joints.len() {
            return Err(RagdollError::PoseLengthMismatch {
                expected: joints.len(),
                actual: pose.len(),
            });
        }
        let (s_root, q_root, p_root) = root.to_scale_rotation_translation();
        let q_root = q_root.normalize();
        let mut world = Vec::with_capacity(joints.len());
        for (joint, local) in joints.iter().zip(pose) {
            let (p_par, q_par, s_par) = if joint.parent == ROOT_PARENT {
                (p_root, q_root, s_root)
            } else {
                world[joint.parent as usize]
            };
            let p = p_par + q_par * (s_par * Vec3::from_array(local.translation));
            let q = (q_par * Quat::from_array(local.rotation).normalize()).normalize();
            let s = s_par * Vec3::from_array(local.scale);
            world.push((p, q, s));
        }
        Ok(world)
    }
}

fn canonical(q: Quat) -> Quat {
    if q.w < 0.0 { -q } else { q }
}

fn total_angle(q: Quat) -> f32 {
    let q = canonical(q);
    2.0 * q.xyz().length().atan2(q.w)
}

/// Decompose `q` into `q_swing * q_twist` where `q_twist` rotates about local +X.
fn decompose_swing_twist_x(q: Quat) -> (Quat, f32) {
    let q = canonical(q);
    let twist_len = q.x.hypot(q.w);
    let q_twist = if twist_len > 1e-6 {
        Quat::from_xyzw(q.x / twist_len, 0.0, 0.0, q.w / twist_len)
    } else {
        Quat::IDENTITY
    };
    let twist_angle = 2.0 * q_twist.x.atan2(q_twist.w);
    let q_swing = canonical((q * q_twist.conjugate()).normalize());
    (q_swing, twist_angle)
}

fn elliptical_cone_excess(q_swing: Quat, swing_y: f32, swing_z: f32) -> f32 {
    let angle = total_angle(q_swing);
    if angle <= LIMIT_EPSILON {
        return 0.0;
    }
    let r = q_swing.y.hypot(q_swing.z);
    if r <= 1e-6 {
        return 0.0;
    }
    let uy = q_swing.y / r;
    let uz = q_swing.z / r;
    let limit = match (swing_y > 0.0, swing_z > 0.0) {
        (true, true) => {
            let denom = (uy / swing_y).hypot(uz / swing_z);
            if denom > 0.0 { 1.0 / denom } else { 0.0 }
        }
        (true, false) => {
            if uz.abs() > 1e-6 {
                return (angle * uz.abs()).max((angle * uy.abs() - swing_y).max(0.0));
            }
            swing_y
        }
        (false, true) => {
            if uy.abs() > 1e-6 {
                return (angle * uy.abs()).max((angle * uz.abs() - swing_z).max(0.0));
            }
            swing_z
        }
        (false, false) => 0.0,
    };
    (angle - limit).max(0.0)
}

fn joint_limit_excess(kind: RagdollJointKind, limits: [f32; 4], q_rel: Quat) -> f32 {
    match kind {
        RagdollJointKind::Fixed | RagdollJointKind::Slider => total_angle(q_rel),
        RagdollJointKind::Ball => (total_angle(q_rel) - limits[0]).max(0.0),
        RagdollJointKind::Hinge => {
            let (q_swing, angle) = decompose_swing_twist_x(q_rel);
            let swing = total_angle(q_swing);
            let twist_excess = (limits[0] - angle).max(0.0).max(angle - limits[1]);
            twist_excess.max(swing)
        }
        RagdollJointKind::SwingTwist => {
            let (q_swing, twist) = decompose_swing_twist_x(q_rel);
            let twist_excess = (limits[2] - twist).max(0.0).max(twist - limits[3]);
            let swing_excess = elliptical_cone_excess(q_swing, limits[0], limits[1]);
            swing_excess.max(twist_excess)
        }
    }
}
