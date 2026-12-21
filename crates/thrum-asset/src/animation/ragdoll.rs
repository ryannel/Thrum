//! The cooked ragdoll rig: one skeleton's rigid shapes, masses, limited joints and
//! non-colliding pairs (ANIMATION mechanism 11).
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};

use super::{MAX_JOINTS, NAME_BYTES, Skeleton};
use crate::container::{Container, section, write};
use crate::{AssetError, ContentHash, ProductBytes};

/// Container magic for a ragdoll rig.
pub const RAGDOLL_MAGIC: [u8; 8] = *b"THRAG001";
/// Most mapped bones a ragdoll rig may hold.
pub const MAX_RAGDOLL_BODIES: usize = MAX_JOINTS;

/// A simple solid shape attached to a bone, matching SIM-3D's primitive kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RagdollShapeKind {
    /// Capsule along local +Y: `params = [radius, half_height, 0, 0]`.
    Capsule,
    /// Box centred on the shape origin: `params = [half_x, half_y, half_z, 0]`.
    Cuboid,
    /// Sphere centred on the shape origin: `params = [radius, 0, 0, 0]`.
    Sphere,
}

impl RagdollShapeKind {
    /// Wire code stored in [`RagdollBody::shape_kind`].
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Capsule => 0,
            Self::Cuboid => 1,
            Self::Sphere => 2,
        }
    }

    /// Decode a wire code.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Capsule),
            1 => Some(Self::Cuboid),
            2 => Some(Self::Sphere),
            _ => None,
        }
    }

    /// Parse a source name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "capsule" => Some(Self::Capsule),
            "cuboid" => Some(Self::Cuboid),
            "sphere" => Some(Self::Sphere),
            _ => None,
        }
    }

    /// Canonical source name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Capsule => "capsule",
            Self::Cuboid => "cuboid",
            Self::Sphere => "sphere",
        }
    }
}

/// Joint kind by DYNAMICS-3D's five names (`fixed`, `ball`, `hinge`, `slider`, `swing_twist`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RagdollJointKind {
    /// All relative rotation and translation locked.
    Fixed,
    /// Spherical joint with a single cone limit: `limits = [swing_max, 0, 0, 0]`.
    Ball,
    /// Revolute joint about local +X: `limits = [lower, upper, 0, 0]`.
    Hinge,
    /// Prismatic joint along local +X: `limits = [lower, upper, 0, 0]`.
    Slider,
    /// Twist about local +X with elliptical swing cone about +Y/+Z:
    /// `limits = [swing_y_max, swing_z_max, twist_lower, twist_upper]`.
    SwingTwist,
}

impl RagdollJointKind {
    /// Wire code stored in [`RagdollJoint::kind`].
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Fixed => 0,
            Self::Ball => 1,
            Self::Hinge => 2,
            Self::Slider => 3,
            Self::SwingTwist => 4,
        }
    }

    /// Decode a wire code.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Fixed),
            1 => Some(Self::Ball),
            2 => Some(Self::Hinge),
            3 => Some(Self::Slider),
            4 => Some(Self::SwingTwist),
            _ => None,
        }
    }

    /// Parse a DYNAMICS-3D joint kind name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "fixed" => Some(Self::Fixed),
            "ball" => Some(Self::Ball),
            "hinge" => Some(Self::Hinge),
            "slider" => Some(Self::Slider),
            "swing_twist" => Some(Self::SwingTwist),
            _ => None,
        }
    }

    /// Canonical DYNAMICS-3D joint kind name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Ball => "ball",
            Self::Hinge => "hinge",
            Self::Slider => "slider",
            Self::SwingTwist => "swing_twist",
        }
    }
}

/// Container header section (`HEAD`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RagdollHeader {
    /// BLAKE3 of the bound skeleton's joint table.
    pub binding: [u8; 32],
    /// Declared total mass in kilograms.
    pub total_mass: f32,
    /// Number of mapped bones in `BODY`.
    pub body_count: u32,
    /// Number of joints in `JONT`.
    pub joint_count: u32,
    /// Number of excluded shape pairs in `EXCL`.
    pub exclude_count: u32,
    /// Reserved for alignment; must be zero.
    pub reserved: u32,
}

/// One mapped bone's solid shape and mass (`BODY`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct RagdollBody {
    /// Authored bone name, zero padded.
    pub name: [u8; NAME_BYTES],
    /// Index into the bound skeleton's joint table.
    pub joint: u32,
    /// [`RagdollShapeKind::code`].
    pub shape_kind: u32,
    /// Mass in kilograms.
    pub mass: f32,
    /// Reserved; must be zero.
    pub reserved: u32,
    /// Shape centre in the bone's local frame, in metres.
    pub offset: [f32; 3],
    /// Reserved; must be zero.
    pub reserved2: u32,
    /// Shape orientation (unit quaternion XYZW) in the bone's local frame.
    pub rotation: [f32; 4],
    /// Shape dimensions in metres (layout depends on [`RagdollShapeKind`]).
    pub params: [f32; 4],
}

impl RagdollBody {
    /// The authored bone name.
    #[must_use]
    pub fn name(&self) -> &str {
        let len = self
            .name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.name.len());
        std::str::from_utf8(&self.name[..len]).unwrap_or("")
    }

    /// The solid shape kind.
    #[must_use]
    pub const fn shape_kind(&self) -> Option<RagdollShapeKind> {
        RagdollShapeKind::from_code(self.shape_kind)
    }

    /// Local offset as a vector.
    #[must_use]
    pub const fn offset_vec(&self) -> Vec3 {
        Vec3::from_array(self.offset)
    }

    /// Local orientation as a quaternion.
    #[must_use]
    pub fn rotation_quat(&self) -> Quat {
        Quat::from_array(self.rotation).normalize()
    }
}

/// One limited joint between two ragdoll bodies (`JONT`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct RagdollJoint {
    /// Index into `BODY` for the parent bone.
    pub parent_body: u32,
    /// Index into `BODY` for the child bone.
    pub child_body: u32,
    /// [`RagdollJointKind::code`].
    pub kind: u32,
    /// Reserved; must be zero.
    pub reserved: u32,
    /// Joint anchor in the parent bone's frame, in metres.
    pub parent_anchor: [f32; 3],
    /// Reserved; must be zero.
    pub reserved2: u32,
    /// Joint frame orientation (unit quaternion XYZW) in the parent bone's frame.
    /// Local +X is the primary axis (hinge, slider or twist).
    pub parent_frame: [f32; 4],
    /// Joint anchor in the child bone's frame, in metres.
    pub child_anchor: [f32; 3],
    /// Reserved; must be zero.
    pub reserved3: u32,
    /// Joint frame orientation (unit quaternion XYZW) in the child bone's frame.
    pub child_frame: [f32; 4],
    /// Joint limits in radians (metres for slider), interpreted by [`RagdollJointKind`].
    pub limits: [f32; 4],
}

impl RagdollJoint {
    /// The joint kind.
    #[must_use]
    pub const fn kind(&self) -> Option<RagdollJointKind> {
        RagdollJointKind::from_code(self.kind)
    }

    /// Parent anchor as a vector.
    #[must_use]
    pub const fn parent_anchor_vec(&self) -> Vec3 {
        Vec3::from_array(self.parent_anchor)
    }

    /// Parent joint frame orientation.
    #[must_use]
    pub fn parent_frame_quat(&self) -> Quat {
        Quat::from_array(self.parent_frame).normalize()
    }

    /// Child anchor as a vector.
    #[must_use]
    pub const fn child_anchor_vec(&self) -> Vec3 {
        Vec3::from_array(self.child_anchor)
    }

    /// Child joint frame orientation.
    #[must_use]
    pub fn child_frame_quat(&self) -> Quat {
        Quat::from_array(self.child_frame).normalize()
    }
}

/// One pair of body indices (`a < b`) that do not collide (`EXCL`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Pod, Zeroable)]
pub struct RagdollExclude {
    /// Smaller index into `BODY`.
    pub a: u32,
    /// Larger index into `BODY`.
    pub b: u32,
}

/// Sections written into a [`RagdollRig`] container.
#[derive(Clone, Debug, Default)]
pub struct RagdollParts {
    /// BLAKE3 of the bound skeleton's joint table.
    pub binding: [u8; 32],
    /// Declared total mass in kilograms.
    pub total_mass: f32,
    /// Mapped bones in ascending skeleton joint order.
    pub bodies: Vec<RagdollBody>,
    /// Joints in ascending `(parent_body, child_body)` order.
    pub joints: Vec<RagdollJoint>,
    /// Non-colliding body pairs in ascending `(a, b)` order with `a < b`.
    pub excludes: Vec<RagdollExclude>,
}

/// Validated zero-copy view over a cooked ragdoll rig.
#[derive(Clone)]
pub struct RagdollRig {
    bytes: ProductBytes,
    binding: ContentHash,
    total_mass: f32,
    bodies: Range<usize>,
    joints: Range<usize>,
    excludes: Range<usize>,
}

impl std::fmt::Debug for RagdollRig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RagdollRig")
            .field("binding", &self.binding)
            .field("total_mass", &self.total_mass)
            .field("bodies", &self.bodies().len())
            .field("joints", &self.joints().len())
            .field("excludes", &self.excludes().len())
            .finish_non_exhaustive()
    }
}

fn valid_unit_quat(q: [f32; 4]) -> bool {
    q.into_iter().all(f32::is_finite) && (Quat::from_array(q).length_squared() - 1.0).abs() <= 1e-3
}

fn valid_shape(kind: RagdollShapeKind, params: [f32; 4]) -> bool {
    if !params.into_iter().all(f32::is_finite) {
        return false;
    }
    match kind {
        RagdollShapeKind::Capsule => {
            params[0] > 0.0 && params[1] >= 0.0 && params[2] == 0.0 && params[3] == 0.0
        }
        RagdollShapeKind::Cuboid => {
            params[0] > 0.0 && params[1] > 0.0 && params[2] > 0.0 && params[3] == 0.0
        }
        RagdollShapeKind::Sphere => {
            params[0] > 0.0 && params[1] == 0.0 && params[2] == 0.0 && params[3] == 0.0
        }
    }
}

fn valid_limits(kind: RagdollJointKind, limits: [f32; 4]) -> bool {
    if !limits.into_iter().all(f32::is_finite) {
        return false;
    }
    match kind {
        RagdollJointKind::Fixed => limits.into_iter().all(|v| v == 0.0),
        RagdollJointKind::Ball => {
            limits[0] >= 0.0
                && limits[0] <= std::f32::consts::PI
                && limits[1] == 0.0
                && limits[2] == 0.0
                && limits[3] == 0.0
        }
        RagdollJointKind::Hinge => {
            limits[0] <= limits[1]
                && limits[0] >= -std::f32::consts::PI
                && limits[1] <= std::f32::consts::PI
                && limits[2] == 0.0
                && limits[3] == 0.0
        }
        RagdollJointKind::Slider => limits[0] <= limits[1] && limits[2] == 0.0 && limits[3] == 0.0,
        RagdollJointKind::SwingTwist => {
            limits[0] >= 0.0
                && limits[0] <= std::f32::consts::PI
                && limits[1] >= 0.0
                && limits[1] <= std::f32::consts::PI
                && limits[2] <= limits[3]
                && limits[2] >= -std::f32::consts::PI
                && limits[3] <= std::f32::consts::PI
        }
    }
}

impl RagdollRig {
    /// Open and validate a cooked ragdoll rig.
    ///
    /// # Errors
    /// Refuses malformed containers, invalid shapes or limits, non-canonical ordering, mass
    /// mismatch or missing jointed exclusion pairs.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let container = Container::parse(&bytes, RAGDOLL_MAGIC)?;
        let header = *container.one::<RagdollHeader>(*b"HEAD")?;
        if header.reserved != 0
            || !header.total_mass.is_finite()
            || header.total_mass <= 0.0
            || header.body_count == 0
            || header.body_count as usize > MAX_RAGDOLL_BODIES
        {
            return Err(AssetError::Malformed("ragdoll header"));
        }
        let bodies_range = container.range::<RagdollBody>(*b"BODY")?;
        let joints_range = container.range::<RagdollJoint>(*b"JONT")?;
        let excludes_range = container.range::<RagdollExclude>(*b"EXCL")?;
        let bodies = container.slice::<RagdollBody>(*b"BODY")?;
        let joints = container.slice::<RagdollJoint>(*b"JONT")?;
        let excludes = container.slice::<RagdollExclude>(*b"EXCL")?;
        if bodies.len() != header.body_count as usize
            || joints.len() != header.joint_count as usize
            || excludes.len() != header.exclude_count as usize
        {
            return Err(AssetError::Malformed("ragdoll counts"));
        }

        let mut mass_sum = 0.0_f64;
        let mut prev_joint: Option<u32> = None;
        for body in bodies {
            if body.reserved != 0
                || body.reserved2 != 0
                || body.name().is_empty()
                || !body.mass.is_finite()
                || body.mass <= 0.0
                || !body.offset.into_iter().all(f32::is_finite)
                || !valid_unit_quat(body.rotation)
            {
                return Err(AssetError::Malformed("ragdoll body"));
            }
            let kind = body
                .shape_kind()
                .ok_or(AssetError::Malformed("ragdoll shape kind"))?;
            if !valid_shape(kind, body.params) {
                return Err(AssetError::Malformed("ragdoll shape size"));
            }
            if prev_joint.is_some_and(|prev| body.joint <= prev) {
                return Err(AssetError::Malformed("ragdoll body order"));
            }
            prev_joint = Some(body.joint);
            mass_sum += f64::from(body.mass);
        }
        let total = f64::from(header.total_mass);
        if (mass_sum - total).abs() > total * 1e-4 {
            return Err(AssetError::Malformed("ragdoll mass sum"));
        }

        let mut prev_excl: Option<(u32, u32)> = None;
        for excl in excludes {
            if excl.a >= excl.b || excl.b as usize >= bodies.len() {
                return Err(AssetError::Malformed("ragdoll exclude pair"));
            }
            let key = (excl.a, excl.b);
            if prev_excl.is_some_and(|prev| key <= prev) {
                return Err(AssetError::Malformed("ragdoll exclude order"));
            }
            prev_excl = Some(key);
        }

        let mut prev_joint_pair: Option<(u32, u32)> = None;
        for joint in joints {
            if joint.reserved != 0
                || joint.reserved2 != 0
                || joint.reserved3 != 0
                || joint.parent_body == joint.child_body
                || joint.parent_body as usize >= bodies.len()
                || joint.child_body as usize >= bodies.len()
                || !joint.parent_anchor.into_iter().all(f32::is_finite)
                || !joint.child_anchor.into_iter().all(f32::is_finite)
                || !valid_unit_quat(joint.parent_frame)
                || !valid_unit_quat(joint.child_frame)
            {
                return Err(AssetError::Malformed("ragdoll joint"));
            }
            let kind = joint
                .kind()
                .ok_or(AssetError::Malformed("ragdoll joint kind"))?;
            if !valid_limits(kind, joint.limits) {
                return Err(AssetError::Malformed("ragdoll joint limits"));
            }
            let key = (joint.parent_body, joint.child_body);
            if prev_joint_pair.is_some_and(|prev| key <= prev) {
                return Err(AssetError::Malformed("ragdoll joint order"));
            }
            prev_joint_pair = Some(key);
            let pair = RagdollExclude {
                a: joint.parent_body.min(joint.child_body),
                b: joint.parent_body.max(joint.child_body),
            };
            if excludes.binary_search(&pair).is_err() {
                return Err(AssetError::Malformed("ragdoll jointed pair not excluded"));
            }
        }

        Ok(Self {
            bytes,
            binding: ContentHash::from_bytes(header.binding),
            total_mass: header.total_mass,
            bodies: bodies_range,
            joints: joints_range,
            excludes: excludes_range,
        })
    }

    /// Encode [`RagdollParts`] into container bytes.
    #[must_use]
    pub fn encode(parts: &RagdollParts) -> Vec<u8> {
        let header = RagdollHeader {
            binding: parts.binding,
            total_mass: parts.total_mass,
            body_count: u32::try_from(parts.bodies.len()).unwrap_or(u32::MAX),
            joint_count: u32::try_from(parts.joints.len()).unwrap_or(u32::MAX),
            exclude_count: u32::try_from(parts.excludes.len()).unwrap_or(u32::MAX),
            reserved: 0,
        };
        write(
            RAGDOLL_MAGIC,
            &[
                section(*b"HEAD", &[header]),
                section(*b"BODY", &parts.bodies),
                section(*b"JONT", &parts.joints),
                section(*b"EXCL", &parts.excludes),
            ],
        )
    }

    /// Skeleton binding hash.
    #[must_use]
    pub const fn binding(&self) -> ContentHash {
        self.binding
    }

    /// Whether this ragdoll rig is bound to `skeleton`.
    #[must_use]
    pub fn matches(&self, skeleton: &Skeleton) -> bool {
        self.binding == skeleton.binding()
    }

    /// Declared total mass in kilograms.
    #[must_use]
    pub const fn total_mass(&self) -> f32 {
        self.total_mass
    }

    /// Mapped bones in ascending skeleton joint order.
    #[must_use]
    pub fn bodies(&self) -> &[RagdollBody] {
        bytemuck::cast_slice(&self.bytes[self.bodies.clone()])
    }

    /// Limited joints in ascending `(parent_body, child_body)` order.
    #[must_use]
    pub fn joints(&self) -> &[RagdollJoint] {
        bytemuck::cast_slice(&self.bytes[self.joints.clone()])
    }

    /// Excluded non-colliding body pairs in ascending `(a, b)` order.
    #[must_use]
    pub fn excludes(&self) -> &[RagdollExclude] {
        bytemuck::cast_slice(&self.bytes[self.excludes.clone()])
    }

    /// Look up a body by authored bone name.
    #[must_use]
    pub fn body_by_name(&self, name: &str) -> Option<(usize, &RagdollBody)> {
        self.bodies()
            .iter()
            .enumerate()
            .find(|(_, b)| b.name() == name)
    }

    /// Look up a body by skeleton joint index.
    #[must_use]
    pub fn body_for_joint(&self, joint: u32) -> Option<(usize, &RagdollBody)> {
        self.bodies()
            .binary_search_by_key(&joint, |b| b.joint)
            .ok()
            .map(|i| (i, &self.bodies()[i]))
    }

    /// Whether bodies `a` and `b` are excluded from colliding with each other.
    #[must_use]
    pub fn excludes_pair(&self, a: u32, b: u32) -> bool {
        if a == b {
            return true;
        }
        let pair = RagdollExclude {
            a: a.min(b),
            b: a.max(b),
        };
        self.excludes().binary_search(&pair).is_ok()
    }
}
