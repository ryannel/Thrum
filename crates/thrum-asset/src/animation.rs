//! Portable C05 skeleton, skin and in-place clip products.
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};

use crate::container::Container;
use crate::layout::{Submesh, material_tag, mesh_tag};
use crate::{AssetError, ContentHash, ProductBytes};

/// Container magic for a skeleton.
pub const SKELETON_MAGIC: [u8; 8] = *b"THRIG001";
/// Container magic for a skin.
pub const SKIN_MAGIC: [u8; 8] = *b"THSKN001";
/// Container magic for a clip.
pub const CLIP_MAGIC: [u8; 8] = *b"THCLP001";
/// Parent sentinel. Palette index zero is the sole root.
pub const ROOT_PARENT: u32 = u32::MAX;
/// Portable palette limit.
pub const MAX_JOINTS: usize = 256;

/// Local translation, unit rotation in XYZW order, and positive scale.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct JointTransform {
    /// Translation relative to the parent.
    pub translation: [f32; 3],
    /// Local orientation.
    pub rotation: [f32; 4],
    /// Local stretch.
    pub scale: [f32; 3],
}

impl JointTransform {
    /// Identity local transform.
    pub const IDENTITY: Self = Self {
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
    };

    /// Parent-relative matrix.
    #[must_use]
    pub fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            Vec3::from_array(self.scale),
            Quat::from_array(self.rotation).normalize(),
            Vec3::from_array(self.translation),
        )
    }

    fn interpolate(self, to: Self, fraction: f32) -> Self {
        let start = Quat::from_array(self.rotation).normalize();
        let end = Quat::from_array(to.rotation).normalize();
        Self {
            translation: Vec3::from(self.translation)
                .lerp(Vec3::from(to.translation), fraction)
                .into(),
            rotation: start.slerp(end, fraction).to_array(),
            scale: Vec3::from(self.scale)
                .lerp(Vec3::from(to.scale), fraction)
                .into(),
        }
    }

    fn valid(self) -> bool {
        Vec3::from(self.translation).is_finite()
            && Vec3::from(self.scale).is_finite()
            && Vec3::from(self.scale).min_element() >= 0.0001
            && (Quat::from_array(self.rotation).length_squared() - 1.0).abs() <= 0.0001
    }
}

fn ground_forward(rotation: Quat) -> Vec3 {
    let forward = rotation * Vec3::X;
    Vec3::new(forward.x, 0.0, forward.z)
}

#[derive(Clone, Copy)]
struct RootTilt {
    pitch: f32,
    roll: Quat,
}

impl RootTilt {
    fn new(heading: Quat, rotation: [f32; 4]) -> Self {
        let tilt = heading.conjugate() * Quat::from_array(rotation).normalize();
        let forward = tilt * Vec3::X;
        let pitch = forward.y.atan2(forward.x);
        let roll = Quat::from_rotation_z(-pitch) * tilt;
        // Drop the residual yaw allowed by the authored key tolerance.
        let roll = Quat::from_xyzw(roll.x, 0.0, 0.0, roll.w).normalize();
        Self { pitch, roll }
    }

    fn interpolate(self, to: Self, fraction: f32) -> Self {
        Self {
            pitch: self.pitch + (to.pitch - self.pitch) * fraction,
            roll: self.roll.slerp(to.roll, fraction),
        }
    }

    fn rotation(self, heading: Quat) -> [f32; 4] {
        (heading * Quat::from_rotation_z(self.pitch) * self.roll).to_array()
    }
}

/// One ordered joint. Its stable authored identity is hashed separately from its palette slot.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Joint {
    /// BLAKE3 of the authored joint identity.
    pub identity: [u8; 32],
    /// Earlier joint in this palette, except at the root.
    pub parent: u32,
    /// Parent-relative rest transform.
    pub rest: JointTransform,
    /// Inverse model-space bind transform.
    pub inverse_bind: [[f32; 4]; 4],
}

/// Vertex and its four normalized influences, in one GPU-ready record.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct SkinVertex {
    /// Bind position.
    pub position: [f32; 3],
    /// Bind normal.
    pub normal: [f32; 3],
    /// Material texture coordinates.
    pub uv: [f32; 2],
    /// Ordered palette indices. Unused slots have index zero.
    pub joints: [u32; 4],
    /// Nonnegative weights summing to one.
    pub weights: [f32; 4],
}

/// An immutable skeleton whose exact ordered records determine its binding identity.
#[derive(Debug)]
pub struct Skeleton {
    bytes: ProductBytes,
    joints: Range<usize>,
    binding: ContentHash,
}

impl Skeleton {
    /// Admit a hierarchy and verify each inverse bind against the ordered rest pose.
    ///
    /// # Errors
    /// Refuses a broken hierarchy, repeated identity or inconsistent transform.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let c = Container::parse(&bytes, SKELETON_MAGIC)?;
        let joints = c.range::<Joint>(*b"JNTS")?;
        let records = c.slice::<Joint>(*b"JNTS")?;
        validate_joints(records)?;
        let binding = ContentHash::of(&bytes[joints.clone()]);
        Ok(Self {
            bytes,
            joints,
            binding,
        })
    }

    /// Lay out a skeleton product from its ordered joints. The cooker writes skeletons this
    /// way, and a test may build one without it. [`Skeleton::open`] checks the result.
    #[must_use]
    pub fn encode(joints: &[Joint]) -> Vec<u8> {
        crate::container::write(
            SKELETON_MAGIC,
            &[crate::container::section(*b"JNTS", joints)],
        )
    }

    /// Content identity of joint identities, palette order, parentage and bind transforms.
    #[must_use]
    pub fn binding(&self) -> ContentHash {
        self.binding
    }

    /// Ordered palette records.
    #[must_use]
    pub fn joints(&self) -> &[Joint] {
        bytemuck::cast_slice(&self.bytes[self.joints.clone()])
    }
}

fn validate_joints(joints: &[Joint]) -> Result<(), AssetError> {
    if joints.is_empty() || joints.len() > MAX_JOINTS {
        return Err(AssetError::Malformed("skeleton joint count"));
    }
    let mut ids = HashSet::with_capacity(joints.len());
    let mut global = Vec::with_capacity(joints.len());
    for (index, joint) in joints.iter().enumerate() {
        let parent = joint.parent as usize;
        if !ids.insert(joint.identity)
            || !joint.rest.valid()
            || if index == 0 {
                joint.parent != ROOT_PARENT
            } else {
                parent >= index
            }
        {
            return Err(AssetError::Malformed(
                "skeleton hierarchy, identity or rest transform",
            ));
        }
        let world = if index == 0 {
            Mat4::IDENTITY
        } else {
            global[parent]
        } * joint.rest.matrix();
        let identity = world * Mat4::from_cols_array_2d(&joint.inverse_bind);
        if !identity.is_finite() || !identity.abs_diff_eq(Mat4::IDENTITY, 0.002) {
            return Err(AssetError::Malformed("skeleton inverse bind"));
        }
        global.push(world);
    }
    Ok(())
}

/// Immutable skin geometry and its declared skeleton binding.
#[derive(Debug)]
pub struct Skin {
    bytes: ProductBytes,
    vertices: Range<usize>,
    indices: Range<usize>,
    submeshes: Vec<Submesh>,
    material_uvs: Option<Range<usize>>,
    binding: ContentHash,
}

impl Skin {
    /// Check geometry and normalization. Palette range is checked at assembled draw admission.
    ///
    /// # Errors
    /// Refuses malformed geometry, non-finite attributes or invalid weights.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let c = Container::parse(&bytes, SKIN_MAGIC)?;
        let vertices = c.range::<SkinVertex>(*b"VERT")?;
        let indices = c.range::<u32>(*b"INDX")?;
        let mut submeshes = c.slice_or_empty::<Submesh>(mesh_tag::SUBMESHES)?.to_vec();
        if submeshes.is_empty() {
            submeshes.push(Submesh {
                index_count: u32::try_from(indices.len() / size_of::<u32>())
                    .map_err(|_| AssetError::Malformed("skin triangle indices"))?,
                ..Submesh::default()
            });
        }
        let material_uvs = c.range_or_empty::<[f32; 2]>(material_tag::UV)?;
        let binding = ContentHash::from_bytes(*c.one::<[u8; 32]>(*b"BIND")?);
        let skin = Self {
            bytes,
            vertices,
            indices,
            submeshes,
            material_uvs,
            binding,
        };
        if skin.vertices().is_empty()
            || skin.indices().is_empty()
            || !skin.indices().len().is_multiple_of(3)
            || skin
                .indices()
                .iter()
                .any(|&i| i as usize >= skin.vertices().len())
        {
            return Err(AssetError::Malformed("skin triangle indices"));
        }
        if skin.material_uvs().is_some_and(|uvs| {
            uvs.len() != skin.vertices().len() || !uvs.as_flattened().iter().all(|x| x.is_finite())
        }) {
            return Err(AssetError::Malformed("skin material texture coordinates"));
        }
        let mut covered = 0_usize;
        for submesh in &skin.submeshes {
            if submesh.index_offset as usize != covered || !submesh.index_count.is_multiple_of(3) {
                return Err(AssetError::Malformed("skin submesh range"));
            }
            covered += submesh.index_count as usize;
        }
        if covered != skin.indices().len() {
            return Err(AssetError::Malformed("skin submesh range"));
        }
        for v in skin.vertices() {
            if !v
                .position
                .iter()
                .chain(&v.normal)
                .chain(&v.uv)
                .all(|x| x.is_finite())
                || Vec3::from(v.normal).length_squared() < 0.0001
                || v.weights
                    .iter()
                    .zip(v.joints)
                    .any(|(&w, j)| !w.is_finite() || w < 0.0 || (w == 0.0 && j != 0))
                || (v.weights.iter().sum::<f32>() - 1.0).abs() > 0.00001
            {
                return Err(AssetError::Malformed(
                    "skin attributes or influence weights",
                ));
            }
        }
        Ok(skin)
    }

    /// GPU vertex records.
    #[must_use]
    pub fn vertices(&self) -> &[SkinVertex] {
        bytemuck::cast_slice(&self.bytes[self.vertices.clone()])
    }

    /// Triangle indices.
    #[must_use]
    pub fn indices(&self) -> &[u32] {
        bytemuck::cast_slice(&self.bytes[self.indices.clone()])
    }

    /// Index ranges, one per source primitive, covering every triangle in order. A skin has no
    /// meshlets, so those fields are zero.
    #[must_use]
    pub fn submeshes(&self) -> &[Submesh] {
        &self.submeshes
    }

    /// The model's own materials, as [`crate::MeshProduct::materials`].
    ///
    /// # Errors
    /// Refuses a material table that does not cover the submeshes or holds invalid values.
    pub fn materials(&self) -> Result<crate::ModelMaterials, AssetError> {
        let c = Container::parse(&self.bytes, SKIN_MAGIC)?;
        crate::ModelMaterials::read(&c, self.submeshes.len())
    }

    /// Texture coordinates of the model's own materials, as [`crate::MeshProduct::material_uvs`].
    #[must_use]
    pub fn material_uvs(&self) -> Option<&[[f32; 2]]> {
        self.material_uvs
            .clone()
            .map(|range| bytemuck::cast_slice(&self.bytes[range]))
    }

    /// Require the declared binding and validate every palette reference.
    ///
    /// # Errors
    /// Refuses a different binding or a vertex influence outside the selected palette.
    pub fn bind(&self, skeleton: &Skeleton) -> Result<(), AssetError> {
        if self.binding != skeleton.binding() {
            return Err(AssetError::Malformed("skin skeleton binding"));
        }
        if self.vertices().iter().any(|vertex| {
            vertex
                .joints
                .iter()
                .any(|&joint| joint as usize >= skeleton.joints().len())
        }) {
            return Err(AssetError::Malformed(
                "skin influence outside the selected palette",
            ));
        }
        Ok(())
    }
}

/// A looping clip with evenly spaced local poses in palette order. The last sample blends
/// to the first. Root convention zero is in-place only.
#[derive(Debug)]
pub struct Clip {
    bytes: ProductBytes,
    samples: Range<usize>,
    binding: ContentHash,
    joints: usize,
    duration: f32,
}

impl Clip {
    /// Open a clip, validating its range and local transforms.
    ///
    /// # Errors
    /// Refuses incomplete frames, unsupported root conventions or invalid transforms.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let c = Container::parse(&bytes, CLIP_MAGIC)?;
        let &[joints, duration, convention] = c.one::<[u32; 3]>(*b"META")?;
        let binding = ContentHash::from_bytes(*c.one::<[u8; 32]>(*b"BIND")?);
        let duration = f32::from_bits(duration);
        let joints = joints as usize;
        let samples = c.range::<JointTransform>(*b"POSE")?;
        let records = c.slice::<JointTransform>(*b"POSE")?;
        if convention != 0
            || !duration.is_finite()
            || duration <= 0.0
            || !(1..=MAX_JOINTS).contains(&joints)
            || records.is_empty()
            || !records.len().is_multiple_of(joints)
            || records.iter().any(|record| !record.valid())
        {
            return Err(AssetError::Malformed(
                "clip convention, samples or duration",
            ));
        }
        Ok(Self {
            bytes,
            samples,
            binding,
            joints,
            duration,
        })
    }

    /// Duration in seconds.
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.duration
    }

    /// Joints in each frame.
    #[must_use]
    pub fn joints(&self) -> usize {
        self.joints
    }

    /// Pose samples, one complete ordered palette per frame.
    #[must_use]
    pub fn samples(&self) -> &[JointTransform] {
        bytemuck::cast_slice(&self.bytes[self.samples.clone()])
    }

    /// Admit this clip against the selected skeleton, without route translation or heading.
    ///
    /// # Errors
    /// Refuses a different ordered binding or a travelling root.
    pub fn bind(&self, skeleton: &Skeleton) -> Result<(), AssetError> {
        if self.binding != skeleton.binding() || self.joints != skeleton.joints().len() {
            return Err(AssetError::Malformed("clip skeleton binding"));
        }
        let rest = skeleton.joints()[0].rest;
        let route = |pose: JointTransform| {
            [pose.translation[0], pose.translation[2]].map(|value| {
                let bits = value.to_bits();
                if bits == (-0.0_f32).to_bits() {
                    0
                } else {
                    bits
                }
            })
        };
        let orientation = Quat::from_array(rest.rotation).normalize();
        // The root's local +X is forward. Compare its heading in the Y-up
        // ground plane, not the whole rotation. A vertical forward has no heading.
        let heading = ground_forward(orientation).normalize_or_zero();
        let keeps_heading = |root: Quat| {
            let direction = ground_forward(root);
            direction.dot(heading) > 0.000_01
                && direction.cross(heading).length() <= 0.000_01 * direction.length()
        };
        if self.samples().chunks_exact(self.joints).any(|frame| {
            let root = frame[0];
            route(root) != route(rest)
                || !keeps_heading(Quat::from_array(root.rotation).normalize())
        }) {
            return Err(AssetError::Malformed(
                "in-place clip carries route travel or heading",
            ));
        }
        Ok(())
    }
}

/// An admitted, shared rig, skin and one or more clips. The conservative radius covers all clips,
/// rest and blends without a meshlet sphere or bind-normal cone.
#[derive(Debug)]
pub struct SkinnedProduct {
    skeleton: Skeleton,
    skin: Skin,
    clips: Vec<Arc<Clip>>,
    radius: f32,
    root_heading: Quat,
}

impl SkinnedProduct {
    /// Validate both bindings and compute the animated bound before draw admission.
    ///
    /// # Errors
    /// Refuses an incompatible triple or unrepresentable envelope.
    pub fn new(skeleton: Skeleton, skin: Skin, clip: Clip) -> Result<Self, AssetError> {
        Self::with_clips(skeleton, skin, vec![clip])
    }

    /// Validate a skin and one or more clips against the same skeleton and compute the
    /// conservative animated bound covering every clip and blend.
    ///
    /// # Errors
    /// Refuses an empty clip list, incompatible binding or unrepresentable envelope.
    pub fn with_clips(
        skeleton: Skeleton,
        skin: Skin,
        clips: Vec<Clip>,
    ) -> Result<Self, AssetError> {
        if clips.is_empty() {
            return Err(AssetError::Malformed("skin clip count"));
        }
        skin.bind(&skeleton)?;
        for clip in &clips {
            clip.bind(&skeleton)?;
        }
        let radius = bounds::radius(&skeleton, &skin, &clips);
        if !radius.is_finite() || radius <= 0.0 {
            return Err(AssetError::Malformed("skin animated envelope"));
        }
        let forward =
            ground_forward(Quat::from_array(skeleton.joints()[0].rest.rotation).normalize());
        let root_heading = Quat::from_rotation_y((-forward.z).atan2(forward.x));
        Ok(Self {
            skeleton,
            skin,
            clips: clips.into_iter().map(Arc::new).collect(),
            radius,
            root_heading,
        })
    }

    /// Shared cooked geometry.
    #[must_use]
    pub fn skin(&self) -> &Skin {
        &self.skin
    }

    /// Shared cooked skeleton.
    #[must_use]
    pub fn skeleton(&self) -> &Skeleton {
        &self.skeleton
    }

    /// Primary shared cooked clip.
    #[must_use]
    pub fn clip(&self) -> &Clip {
        &self.clips[0]
    }

    /// All shared cooked clips bound to this skeleton.
    #[must_use]
    pub fn clips(&self) -> &[Arc<Clip>] {
        &self.clips
    }

    /// Radius about the model-space origin.
    #[must_use]
    pub fn radius(&self) -> f32 {
        self.radius
    }

    /// Sample model-space skinning matrices in palette order from the primary clip.
    /// A zero blend samples the bind pose. The caller reuses the storage across frames.
    pub fn sample(
        &self,
        seconds: f32,
        blend: f32,
        global: &mut Vec<Mat4>,
        palette: &mut Vec<Mat4>,
    ) {
        self.sample_clip_from_rest(0, seconds, true, blend, global, palette);
    }

    /// Sample a selected clip blended from the rest pose (`blend = 0` rest, `blend = 1` clip).
    pub fn sample_clip_from_rest(
        &self,
        clip_index: usize,
        seconds: f32,
        looping: bool,
        blend: f32,
        global: &mut Vec<Mat4>,
        palette: &mut Vec<Mat4>,
    ) {
        global.clear();
        palette.clear();
        let joints = self.skeleton.joints();
        let clip = self.clips.get(clip_index).unwrap_or(&self.clips[0]);
        let (frame, next, fraction) = clip_frame_cursor(clip, joints.len(), seconds, looping);
        let samples = clip.samples();
        let blend = blend.clamp(0.0, 1.0);
        for (index, joint) in joints.iter().enumerate() {
            let start = samples[frame * joints.len() + index];
            let end = samples[next * joints.len() + index];
            let mut local = joint
                .rest
                .interpolate(start.interpolate(end, fraction), blend);
            // A whole-quaternion interpolation can add yaw even when both
            // ends face the same way. Interpolate root tilt at fixed heading
            // both between keys (including wrap) and from the rest pose.
            if index == 0 && blend > 0.0 {
                let bits = |pose: JointTransform| pose.rotation.map(f32::to_bits);
                let rest = bits(joint.rest);
                if bits(start) != rest || bits(end) != rest {
                    let tilt =
                        |pose: JointTransform| RootTilt::new(self.root_heading, pose.rotation);
                    let animated = tilt(start).interpolate(tilt(end), fraction);
                    local.rotation = tilt(joint.rest)
                        .interpolate(animated, blend)
                        .rotation(self.root_heading);
                }
            }
            let world = global
                .get(joint.parent as usize)
                .copied()
                .unwrap_or(Mat4::IDENTITY)
                * local.matrix();
            global.push(world);
            palette.push(world * Mat4::from_cols_array_2d(&joint.inverse_bind));
        }
    }

    /// Sample a cross-fade between two bound clips (`blend = 0` samples `from`, `blend = 1` samples `to`).
    #[expect(
        clippy::too_many_arguments,
        reason = "two clip cursors, blend weight and caller-owned output buffers"
    )]
    pub fn sample_clips(
        &self,
        from_clip: usize,
        from_seconds: f32,
        from_loop: bool,
        to_clip: usize,
        to_seconds: f32,
        to_loop: bool,
        blend: f32,
        global: &mut Vec<Mat4>,
        palette: &mut Vec<Mat4>,
    ) {
        let blend = blend.clamp(0.0, 1.0);
        if blend <= 0.0 {
            self.sample_clip_from_rest(from_clip, from_seconds, from_loop, 1.0, global, palette);
            return;
        }
        if blend >= 1.0 {
            self.sample_clip_from_rest(to_clip, to_seconds, to_loop, 1.0, global, palette);
            return;
        }
        global.clear();
        palette.clear();
        let joints = self.skeleton.joints();
        let clip_a = self.clips.get(from_clip).unwrap_or(&self.clips[0]);
        let clip_b = self.clips.get(to_clip).unwrap_or(&self.clips[0]);
        let (fa, na, fraca) = clip_frame_cursor(clip_a, joints.len(), from_seconds, from_loop);
        let (fb, nb, fracb) = clip_frame_cursor(clip_b, joints.len(), to_seconds, to_loop);
        let samples_a = clip_a.samples();
        let samples_b = clip_b.samples();
        for (index, joint) in joints.iter().enumerate() {
            let a0 = samples_a[fa * joints.len() + index];
            let a1 = samples_a[na * joints.len() + index];
            let b0 = samples_b[fb * joints.len() + index];
            let b1 = samples_b[nb * joints.len() + index];
            let pose_a = a0.interpolate(a1, fraca);
            let pose_b = b0.interpolate(b1, fracb);
            let mut local = pose_a.interpolate(pose_b, blend);
            if index == 0 {
                let tilt = |pose: JointTransform| RootTilt::new(self.root_heading, pose.rotation);
                let tilt_a = tilt(a0).interpolate(tilt(a1), fraca);
                let tilt_b = tilt(b0).interpolate(tilt(b1), fracb);
                local.rotation = tilt_a
                    .interpolate(tilt_b, blend)
                    .rotation(self.root_heading);
            }
            let world = global
                .get(joint.parent as usize)
                .copied()
                .unwrap_or(Mat4::IDENTITY)
                * local.matrix();
            global.push(world);
            palette.push(world * Mat4::from_cols_array_2d(&joint.inverse_bind));
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "positive phase is bounded by the stored frame count"
)]
fn clip_frame_cursor(
    clip: &Clip,
    joint_count: usize,
    seconds: f32,
    looping: bool,
) -> (usize, usize, f32) {
    let count = clip.samples().len() / joint_count;
    if count <= 1 {
        return (0, 0, 0.0);
    }
    let duration = clip.duration();
    if looping {
        let phase = (seconds.rem_euclid(duration) / duration) * count as f32;
        let frame = (phase as usize).min(count - 1);
        let fraction = (phase - frame as f32).clamp(0.0, 1.0);
        let next = (frame + 1) % count;
        (frame, next, fraction)
    } else {
        let clamped = seconds.clamp(0.0, duration);
        let phase = (clamped / duration) * (count - 1) as f32;
        let frame = (phase as usize).min(count - 1);
        let next = (frame + 1).min(count - 1);
        let fraction = (phase - frame as f32).clamp(0.0, 1.0);
        (frame, next, fraction)
    }
}

mod bounds;
mod cloth;
mod face;
mod locomotion;
mod ragdoll;
mod reach;

pub use cloth::{
    CLOTH_MAGIC, ClothHeld, ClothLength, ClothLevel, ClothLimb, ClothNet, ClothParts, ClothRig,
    ClothShare, MAX_CLOTH_LIMBS, MAX_CLOTH_POINTS,
};

pub use face::{
    Channel, ChannelParts, ChannelTarget, ClipParts, FACE_MAGIC, FaceClip, FaceParts, FaceRig,
    Interpolation, MAX_SHAPES, MIN_JOINT_SCALE, Shape, ShapeOffset, ShapeParts,
};

pub use locomotion::{
    ActivityRecord, Arm, Bend, Contact, LOCOMOTION_MAGIC, Leg, LimbKind, LimbRecord,
    LocomotionParts, LocomotionSet, LookJoint, LoopLink, LoopRecord, LoopRole, MATCH_SAMPLES,
    MAX_BEND_LIMIT, MAX_FEET, MAX_LIMBS, MAX_LOOK_JOINTS, MAX_LOOK_LIMIT, MAX_POSE_ROWS,
    NAME_BYTES, NO_LOOP, SocketRecord, Sole, StanceRecord, pack_name,
};

pub use ragdoll::{
    MAX_RAGDOLL_BODIES, RAGDOLL_MAGIC, RagdollBody, RagdollExclude, RagdollHeader, RagdollJoint,
    RagdollJointKind, RagdollParts, RagdollRig, RagdollShapeKind,
};

pub use reach::{LimbReach, MAX_BODY_DROP, MAX_REACH_CORRECTION, MAX_REACHES};
