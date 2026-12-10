//! Authoring import for an explicit palette-order in-place rig.
use glam::Mat4;
use serde::Deserialize;
use thrum_asset::animation::{
    CLIP_MAGIC, Clip, Joint, JointTransform, MAX_JOINTS, ROOT_PARENT, SKELETON_MAGIC, SKIN_MAGIC,
    Skeleton, Skin, SkinVertex, SkinnedProduct,
};
use thrum_asset::{ContentHash, ProductBytes, ProductKind};

use crate::{CookError, write::ContainerWriter};

pub(crate) const KINDS: [(ProductKind, &str); 3] = [
    (ProductKind::Skeleton, "skeleton"),
    (ProductKind::Skin, "skin"),
    (ProductKind::AnimationClip, "clip"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    joints: Vec<SourceJoint>,
    vertices: Vec<SourceVertex>,
    triangles: Vec<[u32; 3]>,
    convention: String,
    duration: f32,
    poses: Vec<Vec<Transform>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceJoint {
    name: String,
    parent: Option<usize>,
    rest: Transform,
}

#[derive(Deserialize)]
struct Transform([f32; 3], [f32; 4], [f32; 3]);

impl From<&Transform> for JointTransform {
    fn from(value: &Transform) -> Self {
        Self {
            translation: value.0,
            rotation: value.1,
            scale: value.2,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceVertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    joints: [u32; 4],
    weights: [f32; 4],
}

pub(crate) struct Cooked {
    pub(crate) skeleton: Vec<u8>,
    pub(crate) skin: Vec<u8>,
    pub(crate) clip: Vec<u8>,
}

impl Cooked {
    pub(crate) fn product(&self, kind: ProductKind) -> &[u8] {
        match kind {
            ProductKind::Skeleton => &self.skeleton,
            ProductKind::Skin => &self.skin,
            ProductKind::AnimationClip => &self.clip,
            _ => unreachable!("an animation source produces only the rig triple"),
        }
    }
}

pub(crate) fn cook(bytes: &[u8]) -> Result<Cooked, CookError> {
    let source: Source = serde_json::from_slice(bytes)
        .map_err(|error| CookError::Source(format!("animation: {error}")))?;
    let reject = |reason: &str| CookError::Source(format!("animation: {reason}"));
    if source.convention != "in_place" {
        return Err(reject("unsupported root convention"));
    }
    let count = source.joints.len();
    if !(1..=MAX_JOINTS).contains(&count) || source.poses.iter().any(|frame| frame.len() != count) {
        return Err(reject("palette and clip frame lengths differ"));
    }
    let joints = joints(&source.joints)?;
    let vertices = source
        .vertices
        .iter()
        .map(|vertex| {
            let sum = vertex.weights.iter().sum::<f32>();
            if vertex.weights.iter().any(|&w| !w.is_finite() || w < 0.0)
                || !sum.is_finite()
                || sum <= 0.0
                || vertex
                    .weights
                    .iter()
                    .zip(vertex.joints)
                    .any(|(&w, j)| w > 0.0 && j as usize >= count)
            {
                return Err(reject("invalid weight or influence outside the palette"));
            }
            let weights = vertex.weights.map(|w| w / sum);
            Ok(SkinVertex {
                position: vertex.position,
                normal: vertex.normal,
                uv: vertex.uv,
                joints: std::array::from_fn(|i| {
                    if weights[i] > 0.0 {
                        vertex.joints[i]
                    } else {
                        0
                    }
                }),
                weights,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let skeleton = ContainerWriter::new(SKELETON_MAGIC)
        .section(*b"JNTS", &joints)
        .finish();
    let rig = Skeleton::open(ProductBytes::copy_from(&skeleton))?;
    let binding = [*rig.binding().as_bytes()];
    let skin = ContainerWriter::new(SKIN_MAGIC)
        .section(*b"BIND", &binding)
        .section(*b"VERT", &vertices)
        .section(*b"INDX", source.triangles.as_flattened())
        .finish();
    let poses: Vec<_> = source
        .poses
        .iter()
        .flatten()
        .map(JointTransform::from)
        .collect();
    let count = u32::try_from(count).map_err(|_| reject("joint count"))?;
    let clip = ContainerWriter::new(CLIP_MAGIC)
        .section(*b"BIND", &binding)
        .section(*b"META", &[[count, source.duration.to_bits(), 0]])
        .section(*b"POSE", &poses)
        .finish();
    SkinnedProduct::new(
        rig,
        Skin::open(ProductBytes::copy_from(&skin))?,
        Clip::open(ProductBytes::copy_from(&clip))?,
    )?;
    Ok(Cooked {
        skeleton,
        skin,
        clip,
    })
}

/// The ordered joint records a `.thanim` source cooks to, from its joints alone.
pub(crate) fn skeleton_joints(bytes: &[u8]) -> Result<Vec<Joint>, CookError> {
    #[derive(Deserialize)]
    struct Joints {
        joints: Vec<SourceJoint>,
    }
    let source: Joints = serde_json::from_slice(bytes)
        .map_err(|error| CookError::Source(format!("animation: {error}")))?;
    joints(&source.joints)
}

fn joints(source: &[SourceJoint]) -> Result<Vec<Joint>, CookError> {
    let mut globals = Vec::with_capacity(source.len());
    source
        .iter()
        .enumerate()
        .map(|(index, joint)| {
            let (parent, world) = match joint.parent {
                None if index == 0 => (ROOT_PARENT, Mat4::IDENTITY),
                Some(parent) if parent < index => (
                    u32::try_from(parent).map_err(|_| CookError::Source("joint parent".into()))?,
                    globals[parent],
                ),
                _ => {
                    return Err(CookError::Source(
                        "animation: hierarchy must be acyclic and parent-first".into(),
                    ));
                }
            };
            if joint.name.is_empty() {
                return Err(CookError::Source("animation: empty joint identity".into()));
            }
            let rest = JointTransform::from(&joint.rest);
            let world = world * rest.matrix();
            globals.push(world);
            Ok(Joint {
                identity: *ContentHash::of(joint.name.as_bytes()).as_bytes(),
                parent,
                rest,
                inverse_bind: world.inverse().to_cols_array_2d(),
            })
        })
        .collect()
}
