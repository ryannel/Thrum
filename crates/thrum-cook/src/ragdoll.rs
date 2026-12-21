//! Ragdoll rigs: one skeleton's rigid shapes, masses, limited joints and non-colliding pairs.
//! A `name.thragdoll` source binds the skeleton of `name.thanim` (ANIMATION mechanism 11).
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use glam::{Mat3, Mat4, Quat, Vec3};
use serde::Deserialize;
use thrum_asset::animation::{
    Joint, MAX_RAGDOLL_BODIES, RagdollBody, RagdollExclude, RagdollJoint, RagdollJointKind,
    RagdollParts, RagdollRig, RagdollShapeKind, pack_name,
};
use thrum_asset::{ContentHash, ProductBytes};

use crate::CookError;

/// Largest bind-pose anchor separation allowed between a joint's two frames, in metres.
const ANCHOR_TOLERANCE: f32 = 1e-4;
/// Smallest length accepted for a joint axis or normal vector.
const MIN_AXIS_LEN: f32 = 1e-6;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    total_mass: f32,
    bodies: Vec<SourceBody>,
    #[serde(default)]
    joints: Vec<SourceJoint>,
    #[serde(default)]
    exclude: Vec<[String; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceBody {
    bone: String,
    mass_share: f32,
    shape: SourceShape,
    #[serde(default)]
    offset: [f32; 3],
    #[serde(default = "identity_quat")]
    rotation: [f32; 4],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceShape {
    kind: String,
    #[serde(default)]
    radius: Option<f32>,
    #[serde(default)]
    half_height: Option<f32>,
    #[serde(default)]
    half: Option<[f32; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceJoint {
    parent: String,
    child: String,
    kind: String,
    #[serde(default)]
    anchor: Option<[f32; 3]>,
    #[serde(default)]
    parent_anchor: Option<[f32; 3]>,
    #[serde(default)]
    axis: Option<[f32; 3]>,
    #[serde(default)]
    normal: Option<[f32; 3]>,
    #[serde(default)]
    limits: Option<[f32; 2]>,
    #[serde(default)]
    swing: Option<[f32; 2]>,
    #[serde(default)]
    twist: Option<[f32; 2]>,
    #[serde(default)]
    swing_limit: Option<f32>,
}

#[derive(Deserialize)]
struct Rig {
    joints: Vec<RigJoint>,
}

#[derive(Deserialize)]
struct RigJoint {
    name: String,
}

const fn identity_quat() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn reject(reason: impl std::fmt::Display) -> CookError {
    CookError::Source(format!("ragdoll: {reason}"))
}

/// Cook a `.thragdoll` source against its sibling `.thanim` rig.
pub(crate) fn cook(source: &[u8], rig: &[u8]) -> Result<Vec<u8>, CookError> {
    let parts = analyse(source, rig)?;
    let bytes = RagdollRig::encode(&parts);
    RagdollRig::open(ProductBytes::copy_from(&bytes))
        .map_err(|error| reject(format!("cooked ragdoll rig does not open: {error}")))?;
    Ok(bytes)
}

fn bind_transforms(joints: &[Joint]) -> Vec<Mat4> {
    let mut world = Vec::with_capacity(joints.len());
    for joint in joints {
        let local = joint.rest.matrix();
        let parent = if joint.parent == thrum_asset::animation::ROOT_PARENT {
            Mat4::IDENTITY
        } else {
            world[joint.parent as usize]
        };
        world.push(parent * local);
    }
    world
}

fn parse_shape(bone: &str, shape: &SourceShape) -> Result<(RagdollShapeKind, [f32; 4]), CookError> {
    let kind = RagdollShapeKind::parse(&shape.kind).ok_or_else(|| {
        reject(format!(
            "bone '{bone}' has unknown shape kind '{}'",
            shape.kind
        ))
    })?;
    let params = match kind {
        RagdollShapeKind::Capsule => {
            let radius = shape
                .radius
                .ok_or_else(|| reject(format!("bone '{bone}' capsule is missing radius")))?;
            let half_height = shape
                .half_height
                .ok_or_else(|| reject(format!("bone '{bone}' capsule is missing half_height")))?;
            if !radius.is_finite() || !half_height.is_finite() || radius <= 0.0 || half_height < 0.0
            {
                return Err(reject(format!(
                    "bone '{bone}' has a capsule shape of no size (radius={radius}, half_height={half_height})"
                )));
            }
            [radius, half_height, 0.0, 0.0]
        }
        RagdollShapeKind::Cuboid => {
            let half = shape
                .half
                .ok_or_else(|| reject(format!("bone '{bone}' cuboid is missing half extents")))?;
            if !half.into_iter().all(|v| v.is_finite() && v > 0.0) {
                return Err(reject(format!(
                    "bone '{bone}' has a cuboid shape of no size ({half:?})"
                )));
            }
            [half[0], half[1], half[2], 0.0]
        }
        RagdollShapeKind::Sphere => {
            let radius = shape
                .radius
                .ok_or_else(|| reject(format!("bone '{bone}' sphere is missing radius")))?;
            if !radius.is_finite() || radius <= 0.0 {
                return Err(reject(format!(
                    "bone '{bone}' has a sphere shape of no size (radius={radius})"
                )));
            }
            [radius, 0.0, 0.0, 0.0]
        }
    };
    Ok((kind, params))
}

fn joint_basis(bone: &str, axis: [f32; 3], normal: Option<[f32; 3]>) -> Result<Quat, CookError> {
    let a = Vec3::from_array(axis);
    if !a.is_finite() || a.length() <= MIN_AXIS_LEN {
        return Err(reject(format!(
            "joint on bone '{bone}' has an axis of no length"
        )));
    }
    let x = a.normalize();
    let z = if let Some(n) = normal {
        let nv = Vec3::from_array(n);
        if !nv.is_finite() || nv.length() <= MIN_AXIS_LEN {
            return Err(reject(format!(
                "joint on bone '{bone}' has a normal of no length"
            )));
        }
        let cross = x.cross(nv);
        if cross.length() <= MIN_AXIS_LEN {
            return Err(reject(format!(
                "joint on bone '{bone}' has a normal parallel to its axis"
            )));
        }
        cross.normalize()
    } else {
        let reference = if x.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        x.cross(reference).normalize()
    };
    let y = z.cross(x).normalize();
    Ok(Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize())
}

fn parse_limits(
    bone: &str,
    kind: RagdollJointKind,
    joint: &SourceJoint,
) -> Result<[f32; 4], CookError> {
    match kind {
        RagdollJointKind::Fixed => {
            if let Some([lo, hi]) = joint.limits
                && (lo != 0.0 || hi != 0.0)
            {
                return Err(reject(format!(
                    "fixed joint on bone '{bone}' cannot have non-zero limits"
                )));
            }
            Ok([0.0; 4])
        }
        RagdollJointKind::Ball => {
            let max = if let Some(limit) = joint.swing_limit {
                limit
            } else if let Some([lo, hi]) = joint.limits {
                if !lo.is_finite() || !hi.is_finite() || lo > hi {
                    return Err(reject(format!(
                        "joint on bone '{bone}' has lower limit {lo} above upper limit {hi}"
                    )));
                }
                hi
            } else {
                std::f32::consts::PI
            };
            if !max.is_finite() || max < 0.0 || max > std::f32::consts::PI {
                return Err(reject(format!(
                    "ball joint on bone '{bone}' has swing limit {max} outside 0 to pi"
                )));
            }
            Ok([max, 0.0, 0.0, 0.0])
        }
        RagdollJointKind::Hinge => {
            let [lo, hi] = joint
                .limits
                .ok_or_else(|| reject(format!("hinge joint on bone '{bone}' is missing limits")))?;
            if !lo.is_finite() || !hi.is_finite() || lo > hi {
                return Err(reject(format!(
                    "hinge joint on bone '{bone}' has lower limit {lo} above upper limit {hi}"
                )));
            }
            if lo < -std::f32::consts::PI || hi > std::f32::consts::PI {
                return Err(reject(format!(
                    "hinge joint on bone '{bone}' has limits [{lo}, {hi}] outside -pi to pi"
                )));
            }
            Ok([lo, hi, 0.0, 0.0])
        }
        RagdollJointKind::Slider => {
            let [lo, hi] = joint.limits.ok_or_else(|| {
                reject(format!("slider joint on bone '{bone}' is missing limits"))
            })?;
            if !lo.is_finite() || !hi.is_finite() || lo > hi {
                return Err(reject(format!(
                    "slider joint on bone '{bone}' has lower limit {lo} above upper limit {hi}"
                )));
            }
            Ok([lo, hi, 0.0, 0.0])
        }
        RagdollJointKind::SwingTwist => {
            let [sy, sz] = joint.swing.ok_or_else(|| {
                reject(format!(
                    "swing_twist joint on bone '{bone}' is missing swing limits"
                ))
            })?;
            let [t_lo, t_hi] = joint.twist.ok_or_else(|| {
                reject(format!(
                    "swing_twist joint on bone '{bone}' is missing twist limits"
                ))
            })?;
            if !sy.is_finite() || !sz.is_finite() || sy < 0.0 || sz < 0.0 {
                return Err(reject(format!(
                    "swing_twist joint on bone '{bone}' has negative swing limits [{sy}, {sz}]"
                )));
            }
            if sy > std::f32::consts::PI || sz > std::f32::consts::PI {
                return Err(reject(format!(
                    "swing_twist joint on bone '{bone}' has swing limits [{sy}, {sz}] above pi"
                )));
            }
            if !t_lo.is_finite() || !t_hi.is_finite() || t_lo > t_hi {
                return Err(reject(format!(
                    "swing_twist joint on bone '{bone}' has twist lower limit {t_lo} above upper limit {t_hi}"
                )));
            }
            if t_lo < -std::f32::consts::PI || t_hi > std::f32::consts::PI {
                return Err(reject(format!(
                    "swing_twist joint on bone '{bone}' has twist limits [{t_lo}, {t_hi}] outside -pi to pi"
                )));
            }
            Ok([sy, sz, t_lo, t_hi])
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one sequential validation pass over bodies, joints and exclusions"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "joint and body counts are bounded by MAX_RAGDOLL_BODIES"
)]
fn analyse(source: &[u8], rig: &[u8]) -> Result<RagdollParts, CookError> {
    let source: Source =
        serde_json::from_slice(source).map_err(|error| reject(format!("source: {error}")))?;
    let rig_names: Rig =
        serde_json::from_slice(rig).map_err(|error| reject(format!("skeleton source: {error}")))?;
    let skeleton_joints = crate::animation::skeleton_joints(rig)?;
    if skeleton_joints.is_empty() {
        return Err(reject("skeleton has no joints"));
    }
    if !source.total_mass.is_finite() || source.total_mass <= 0.0 {
        return Err(reject(format!(
            "total_mass {} must be finite and positive",
            source.total_mass
        )));
    }
    if source.bodies.is_empty() {
        return Err(reject("ragdoll rig has no mapped bodies"));
    }
    if source.bodies.len() > MAX_RAGDOLL_BODIES {
        return Err(reject(format!(
            "ragdoll rig has {} bodies, limit {MAX_RAGDOLL_BODIES}",
            source.bodies.len()
        )));
    }

    let joint_index: HashMap<&str, u32> = rig_names
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| (j.name.as_str(), i as u32))
        .collect();
    let binding = *ContentHash::of(bytemuck::cast_slice(&skeleton_joints)).as_bytes();
    let bind = bind_transforms(&skeleton_joints);

    // Validate bodies and collect by skeleton joint index for canonical ordering.
    let mut share_sum = 0.0_f64;
    let mut staged_bodies: BTreeMap<u32, (RagdollBody, f64)> = BTreeMap::new();
    for body in &source.bodies {
        let &joint = joint_index
            .get(body.bone.as_str())
            .ok_or_else(|| reject(format!("bone '{}' is not in the skeleton", body.bone)))?;
        if staged_bodies.contains_key(&joint) {
            return Err(reject(format!("bone '{}' is mapped twice", body.bone)));
        }
        if !body.mass_share.is_finite() || body.mass_share <= 0.0 {
            return Err(reject(format!(
                "bone '{}' has non-positive mass_share {}",
                body.bone, body.mass_share
            )));
        }
        if !body.offset.into_iter().all(f32::is_finite) {
            return Err(reject(format!(
                "bone '{}' has non-finite offset",
                body.bone
            )));
        }
        let rot = Quat::from_array(body.rotation);
        if !rot.is_finite() || rot.length_squared() <= MIN_AXIS_LEN {
            return Err(reject(format!(
                "bone '{}' has invalid shape rotation",
                body.bone
            )));
        }
        let rot = rot.normalize();
        let (shape_kind, params) = parse_shape(&body.bone, &body.shape)?;
        let name = pack_name(&body.bone)
            .ok_or_else(|| reject(format!("bone name '{}' is empty or too long", body.bone)))?;
        share_sum += f64::from(body.mass_share);
        staged_bodies.insert(
            joint,
            (
                RagdollBody {
                    name,
                    joint,
                    shape_kind: shape_kind.code(),
                    mass: 0.0,
                    reserved: 0,
                    offset: body.offset,
                    reserved2: 0,
                    rotation: rot.to_array(),
                    params,
                },
                f64::from(body.mass_share),
            ),
        );
    }

    // Build canonical body slice sorted by skeleton joint index, normalising masses to total_mass.
    let mut bodies = Vec::with_capacity(staged_bodies.len());
    let mut bone_to_body: HashMap<&str, u32> = HashMap::with_capacity(staged_bodies.len());
    for (mut body, share) in staged_bodies.into_values() {
        body.mass = (f64::from(source.total_mass) * (share / share_sum)) as f32;
        if !body.mass.is_finite() || body.mass <= 0.0 {
            return Err(reject(format!(
                "bone '{}' normalised mass is non-positive",
                body.name()
            )));
        }
        let idx = bodies.len() as u32;
        let bone_name = rig_names.joints[body.joint as usize].name.as_str();
        bone_to_body.insert(bone_name, idx);
        bodies.push(body);
    }

    // Validate joints and compute matching parent/child frames in bind pose.
    let mut joints = Vec::with_capacity(source.joints.len());
    let mut seen_joint_pairs: HashSet<(u32, u32)> = HashSet::new();
    let mut excludes: BTreeSet<RagdollExclude> = BTreeSet::new();

    for joint in &source.joints {
        if !joint_index.contains_key(joint.parent.as_str()) {
            return Err(reject(format!(
                "joint parent bone '{}' is not in the skeleton",
                joint.parent
            )));
        }
        if !joint_index.contains_key(joint.child.as_str()) {
            return Err(reject(format!(
                "joint child bone '{}' is not in the skeleton",
                joint.child
            )));
        }
        let &parent_body = bone_to_body.get(joint.parent.as_str()).ok_or_else(|| {
            reject(format!(
                "joint parent bone '{}' has no ragdoll body",
                joint.parent
            ))
        })?;
        let &child_body = bone_to_body.get(joint.child.as_str()).ok_or_else(|| {
            reject(format!(
                "joint child bone '{}' has no ragdoll body",
                joint.child
            ))
        })?;
        if parent_body == child_body {
            return Err(reject(format!(
                "joint on bone '{}' connects a bone to itself",
                joint.child
            )));
        }
        let pair_key = (parent_body.min(child_body), parent_body.max(child_body));
        if !seen_joint_pairs.insert(pair_key) {
            return Err(reject(format!(
                "duplicate joint between '{}' and '{}'",
                joint.parent, joint.child
            )));
        }
        let kind = RagdollJointKind::parse(&joint.kind).ok_or_else(|| {
            reject(format!(
                "joint on bone '{}' has unknown kind '{}'",
                joint.child, joint.kind
            ))
        })?;
        let limits = parse_limits(&joint.child, kind, joint)?;

        let child_anchor = joint.anchor.unwrap_or([0.0, 0.0, 0.0]);
        if !child_anchor.into_iter().all(f32::is_finite) {
            return Err(reject(format!(
                "joint on bone '{}' has non-finite anchor",
                joint.child
            )));
        }
        let axis = match joint.axis {
            Some(a) => a,
            None if kind == RagdollJointKind::Fixed => [1.0, 0.0, 0.0],
            None => {
                return Err(reject(format!(
                    "joint on bone '{}' is missing axis",
                    joint.child
                )));
            }
        };
        let child_frame = joint_basis(&joint.child, axis, joint.normal)?;

        let parent_j = bodies[parent_body as usize].joint as usize;
        let child_j = bodies[child_body as usize].joint as usize;
        let world_anchor = bind[child_j].transform_point3(Vec3::from_array(child_anchor));
        let parent_anchor = if let Some(explicit) = joint.parent_anchor {
            if !explicit.into_iter().all(f32::is_finite) {
                return Err(reject(format!(
                    "joint on bone '{}' has non-finite parent_anchor",
                    joint.child
                )));
            }
            let world_parent = bind[parent_j].transform_point3(Vec3::from_array(explicit));
            let gap = (world_parent - world_anchor).length();
            if gap > ANCHOR_TOLERANCE {
                return Err(reject(format!(
                    "joint on bone '{}' has parent and child anchors {gap:.6} units apart in bind pose",
                    joint.child
                )));
            }
            explicit
        } else {
            bind[parent_j]
                .inverse()
                .transform_point3(world_anchor)
                .to_array()
        };

        let (_, q_parent_bind, _) = bind[parent_j].to_scale_rotation_translation();
        let (_, q_child_bind, _) = bind[child_j].to_scale_rotation_translation();
        let world_frame = (q_child_bind * child_frame).normalize();
        let parent_frame = (q_parent_bind.conjugate() * world_frame).normalize();

        joints.push(RagdollJoint {
            parent_body,
            child_body,
            kind: kind.code(),
            reserved: 0,
            parent_anchor,
            reserved2: 0,
            parent_frame: parent_frame.to_array(),
            child_anchor,
            reserved3: 0,
            child_frame: child_frame.to_array(),
            limits,
        });
        excludes.insert(RagdollExclude {
            a: pair_key.0,
            b: pair_key.1,
        });
    }
    joints.sort_by_key(|j| (j.parent_body, j.child_body));

    // Validate explicit excluded pairs.
    for [a_name, b_name] in &source.exclude {
        let &a = bone_to_body
            .get(a_name.as_str())
            .ok_or_else(|| reject(format!("excluded pair names unknown bone '{a_name}'")))?;
        let &b = bone_to_body
            .get(b_name.as_str())
            .ok_or_else(|| reject(format!("excluded pair names unknown bone '{b_name}'")))?;
        if a == b {
            return Err(reject(format!(
                "excluded pair names bone '{a_name}' with itself"
            )));
        }
        excludes.insert(RagdollExclude {
            a: a.min(b),
            b: a.max(b),
        });
    }

    Ok(RagdollParts {
        binding,
        total_mass: source.total_mass,
        bodies,
        joints,
        excludes: excludes.into_iter().collect(),
    })
}
