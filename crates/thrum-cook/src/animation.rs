//! Authoring import for an explicit palette-order in-place rig.
use std::{f32::consts::FRAC_PI_2, path::Path};

use glam::{Mat4, Quat, Vec3};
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

/// Diagnostics recorded when cooking a `.thanim` rig source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationCookReport {
    /// Logical asset stem (e.g. `"human"`).
    pub asset: String,
    /// Skin influences dropped beyond the four-influence per-vertex limit.
    pub dropped_skin_influences: usize,
    /// Largest single skin weight dropped across all vertices (`0.0` when none were dropped).
    pub max_dropped_skin_weight: f32,
    /// Axis conversion applied to match the engine's Y-up right-handed frame, if any.
    pub axis_conversion: Option<String>,
}

/// Rotation from a source coordinate convention into the engine's Y-up right-handed frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisConversion {
    /// Already Y-up right-handed; no change.
    None,
    /// Right-handed Z-up rotated `-90°` about `+X` into right-handed Y-up (`(x, y, z) -> (x, z, -y)`).
    ZUpToYUp,
}

impl AxisConversion {
    /// Validate `up_axis` and `handedness` from a rig or locomotion source.
    pub(crate) fn parse(
        up_axis: Option<&str>,
        handedness: Option<&str>,
    ) -> Result<Self, CookError> {
        if let Some(hand) = handedness
            && !hand.eq_ignore_ascii_case("right")
        {
            return Err(CookError::Source(format!(
                "animation: unsupported handedness '{hand}'; engine requires right-handed"
            )));
        }
        match up_axis {
            None => Ok(Self::None),
            Some(axis) if axis.eq_ignore_ascii_case("y") || axis.eq_ignore_ascii_case("+y") => {
                Ok(Self::None)
            }
            Some(axis) if axis.eq_ignore_ascii_case("z") || axis.eq_ignore_ascii_case("+z") => {
                Ok(Self::ZUpToYUp)
            }
            Some(other) => Err(CookError::Source(format!(
                "animation: unsupported up axis '{other}'; engine requires Y-up or Z-up"
            ))),
        }
    }

    /// Human-readable name recorded in [`AnimationCookReport::axis_conversion`].
    pub(crate) fn label(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::ZUpToYUp => Some("Z-up to Y-up"),
        }
    }

    fn rotation(self) -> Quat {
        match self {
            Self::None => Quat::IDENTITY,
            Self::ZUpToYUp => Quat::from_rotation_x(-FRAC_PI_2),
        }
    }

    /// Convert a 3D point or vector into the engine's Y-up right-handed frame.
    pub(crate) fn vec3(self, v: [f32; 3]) -> [f32; 3] {
        match self {
            Self::None => v,
            Self::ZUpToYUp => (self.rotation() * Vec3::from(v)).to_array(),
        }
    }

    /// Convert a local joint transform by basis conjugation `R * M * R^-1`.
    pub(crate) fn transform(self, t: JointTransform) -> JointTransform {
        match self {
            Self::None => t,
            Self::ZUpToYUp => {
                let r = self.rotation();
                let q = Quat::from_array(t.rotation).normalize();
                let mut q_out = (r * q * r.inverse()).normalize();
                if q_out.w < 0.0 {
                    q_out = -q_out;
                }
                JointTransform {
                    translation: (r * Vec3::from(t.translation)).to_array(),
                    rotation: q_out.to_array(),
                    scale: [t.scale[0], t.scale[2], t.scale[1]],
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    #[serde(default)]
    up_axis: Option<String>,
    #[serde(default)]
    handedness: Option<String>,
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
    joints: Vec<u32>,
    weights: Vec<f32>,
}

pub(crate) struct Cooked {
    pub(crate) skeleton: Vec<u8>,
    pub(crate) skin: Vec<u8>,
    pub(crate) clip: Vec<u8>,
    pub(crate) report: AnimationCookReport,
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
    let axis = AxisConversion::parse(source.up_axis.as_deref(), source.handedness.as_deref())?;
    if source.convention != "in_place" {
        return Err(reject("unsupported root convention"));
    }
    let count = source.joints.len();
    if !(1..=MAX_JOINTS).contains(&count) || source.poses.iter().any(|frame| frame.len() != count) {
        return Err(reject("palette and clip frame lengths differ"));
    }
    let joints = joints(&source.joints, axis)?;
    let mut dropped_skin_influences = 0_usize;
    let mut max_dropped_skin_weight = 0.0_f32;
    let vertices = source
        .vertices
        .iter()
        .map(|vertex| {
            if vertex.joints.len() != vertex.weights.len() || vertex.weights.is_empty() {
                return Err(reject("vertex joint and weight counts differ or are empty"));
            }
            if vertex.weights.iter().any(|&w| !w.is_finite() || w < 0.0)
                || vertex
                    .weights
                    .iter()
                    .zip(&vertex.joints)
                    .any(|(&w, &j)| w > 0.0 && j as usize >= count)
            {
                return Err(reject("invalid weight or influence outside the palette"));
            }
            let (kept_joints, kept_weights) = if vertex.weights.len() <= 4 {
                let mut js = [0_u32; 4];
                let mut ws = [0.0_f32; 4];
                let n = vertex.weights.len();
                js[..n].copy_from_slice(&vertex.joints);
                ws[..n].copy_from_slice(&vertex.weights);
                (js, ws)
            } else {
                let mut pairs: Vec<(u32, f32)> = vertex
                    .joints
                    .iter()
                    .copied()
                    .zip(vertex.weights.iter().copied())
                    .filter(|&(_, w)| w > 0.0)
                    .collect();
                if pairs.len() > 4 {
                    pairs.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                    for &(_, w) in &pairs[4..] {
                        dropped_skin_influences += 1;
                        max_dropped_skin_weight = max_dropped_skin_weight.max(w);
                    }
                    pairs.truncate(4);
                }
                let mut js = [0_u32; 4];
                let mut ws = [0.0_f32; 4];
                for (i, (j, w)) in pairs.into_iter().enumerate() {
                    js[i] = j;
                    ws[i] = w;
                }
                (js, ws)
            };
            let sum = kept_weights.iter().sum::<f32>();
            if !sum.is_finite() || sum <= 0.0 {
                return Err(reject("invalid weight or influence outside the palette"));
            }
            let weights = kept_weights.map(|w| w / sum);
            Ok(SkinVertex {
                position: axis.vec3(vertex.position),
                normal: Vec3::from(axis.vec3(vertex.normal))
                    .normalize_or(Vec3::Y)
                    .to_array(),
                uv: vertex.uv,
                joints: std::array::from_fn(|i| if weights[i] > 0.0 { kept_joints[i] } else { 0 }),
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
        .map(|t| axis.transform(JointTransform::from(t)))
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
    let report = AnimationCookReport {
        asset: String::new(),
        dropped_skin_influences,
        max_dropped_skin_weight,
        axis_conversion: axis.label().map(str::to_owned),
    };
    Ok(Cooked {
        skeleton,
        skin,
        clip,
        report,
    })
}

/// The ordered joint records a `.thanim` source cooks to, from its joints alone.
pub(crate) fn skeleton_joints(bytes: &[u8]) -> Result<Vec<Joint>, CookError> {
    let (parsed, axis) = skeleton_header(bytes)?;
    joints(&parsed, axis)
}

/// The coordinate conversion declared by a `.thanim` source.
pub(crate) fn skeleton_axis(bytes: &[u8]) -> Result<AxisConversion, CookError> {
    let (_, axis) = skeleton_header(bytes)?;
    Ok(axis)
}

fn skeleton_header(bytes: &[u8]) -> Result<(Vec<SourceJoint>, AxisConversion), CookError> {
    #[derive(Deserialize)]
    struct RigHeader {
        #[serde(default)]
        up_axis: Option<String>,
        #[serde(default)]
        handedness: Option<String>,
        joints: Vec<SourceJoint>,
    }
    let source: RigHeader = serde_json::from_slice(bytes)
        .map_err(|error| CookError::Source(format!("animation: {error}")))?;
    let axis = AxisConversion::parse(source.up_axis.as_deref(), source.handedness.as_deref())?;
    Ok((source.joints, axis))
}

/// Inspect a `.thanim` rig and its clip without writing any files.
pub(crate) fn inspect(
    path: &Path,
) -> Result<crate::inspect::RigInspection, crate::inspect::InspectError> {
    use crate::inspect::{Bounds3, ClipSummary, InspectError, RigInspection};

    let bytes = std::fs::read(path).map_err(|source| InspectError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    // Run the cooker's own in-memory validation so inspection and cooking agree.
    cook(&bytes).map_err(|error| InspectError::InvalidSource {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    let source: Source =
        serde_json::from_slice(&bytes).map_err(|error| InspectError::InvalidSource {
            path: path.to_path_buf(),
            reason: format!("animation: {error}"),
        })?;
    let bounds =
        Bounds3::from_points(source.vertices.iter().map(|v| v.position)).ok_or_else(|| {
            InspectError::InvalidSource {
                path: path.to_path_buf(),
                reason: "animation: rig has no vertices".into(),
            }
        })?;
    let clip_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("clip")
        .to_owned();
    let clips = vec![ClipSummary {
        name: clip_name,
        duration_seconds: source.duration,
        frame_count: source.poses.len(),
    }];
    Ok(RigInspection {
        convention: source.convention,
        joint_count: source.joints.len(),
        joints: source.joints.into_iter().map(|joint| joint.name).collect(),
        vertex_count: source.vertices.len(),
        triangle_count: source.triangles.len(),
        bounds,
        clip_count: clips.len(),
        clips,
    })
}

fn joints(source: &[SourceJoint], axis: AxisConversion) -> Result<Vec<Joint>, CookError> {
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
            let rest = axis.transform(JointTransform::from(&joint.rest));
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
