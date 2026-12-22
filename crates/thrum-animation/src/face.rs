//! A head's surface from its shape weights and joints (ANIMATION mechanism 12).
//!
//! Each frame a clip gives the weights and the joints' local transforms, a caller's override
//! replaces any weight it names, each corrective takes the product of its drivers' weights, the
//! shapes' offsets are added to the bind surface and then the skin is applied, in glTF's order.
use std::fmt;
use std::sync::Arc;

use glam::{Mat3, Mat4, Quat, Vec3};
use thrum_asset::AssetError;
use thrum_asset::animation::{
    Channel, ChannelTarget, FaceRig, Interpolation, JointTransform, Skeleton, Skin,
};

/// Why a [`Face`] refused a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FaceError {
    /// The head has no shape weight of this name.
    UnknownWeight(String),
    /// The weight belongs to a corrective, which its drivers alone decide.
    Corrective(String),
    /// The value given for this weight is not finite.
    NotFinite(String),
    /// The head has no clip at this index.
    UnknownClip(usize),
}

impl fmt::Display for FaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownWeight(name) => write!(f, "the head has no shape weight '{name}'"),
            Self::Corrective(name) => write!(
                f,
                "'{name}' is a corrective: set the weights that drive it instead"
            ),
            Self::NotFinite(name) => write!(f, "the value for weight '{name}' is not finite"),
            Self::UnknownClip(clip) => write!(f, "the head has no clip {clip}"),
        }
    }
}

impl std::error::Error for FaceError {}

/// A cooked head: its skeleton, skin and face rig, checked to belong together.
#[derive(Clone, Debug)]
pub struct Face {
    skeleton: Arc<Skeleton>,
    skin: Arc<Skin>,
    rig: Arc<FaceRig>,
}

/// One head's joints and weights at a moment, with the weights its caller holds.
#[derive(Clone, Debug)]
pub struct FacePose {
    joints: Vec<JointTransform>,
    weights: Vec<f32>,
    overrides: Vec<Option<f32>>,
}

impl FacePose {
    /// Each joint's local transform in palette order.
    #[must_use]
    pub fn joints(&self) -> &[JointTransform] {
        &self.joints
    }

    /// Each joint's local transform, for a caller to turn one until the next sample.
    pub fn joints_mut(&mut self) -> &mut [JointTransform] {
        &mut self.joints
    }
}

/// A head's deformed surface in the skeleton's space. Its storage is reused between frames.
#[derive(Clone, Debug, Default)]
pub struct FaceSurface {
    /// The weight each shape was applied at, in shape order.
    pub weights: Vec<f32>,
    /// Vertex positions in the skin's order.
    pub positions: Vec<Vec3>,
    /// Unit vertex normals in the skin's order.
    pub normals: Vec<Vec3>,
    globals: Vec<Mat4>,
    palette: Vec<Mat4>,
}

impl Face {
    /// Take a cooked head's three products.
    ///
    /// # Errors
    /// Refuses products that were not cooked together.
    pub fn new(
        skeleton: Arc<Skeleton>,
        skin: Arc<Skin>,
        rig: Arc<FaceRig>,
    ) -> Result<Self, AssetError> {
        rig.bind(&skeleton, &skin)?;
        Ok(Self {
            skeleton,
            skin,
            rig,
        })
    }

    /// The head's names, shapes and clips.
    #[must_use]
    pub fn rig(&self) -> &FaceRig {
        &self.rig
    }

    /// The head's joints.
    #[must_use]
    pub fn skeleton(&self) -> &Skeleton {
        &self.skeleton
    }

    /// The head's bind surface.
    #[must_use]
    pub fn skin(&self) -> &Skin {
        &self.skin
    }

    /// The head at rest, with no weight overridden.
    #[must_use]
    pub fn pose(&self) -> FacePose {
        let mut pose = FacePose {
            joints: Vec::new(),
            weights: Vec::new(),
            overrides: vec![None; self.rig.shapes().len()],
        };
        self.rest(&mut pose);
        pose
    }

    /// Return the joints and weights to rest. Overrides stay.
    pub fn rest(&self, pose: &mut FacePose) {
        pose.joints.clear();
        pose.joints
            .extend(self.skeleton.joints().iter().map(|joint| joint.rest));
        pose.weights.clear();
        pose.weights
            .extend(self.rig.shapes().map(|shape| shape.rest_weight));
    }

    /// Take the joints and weights from clip `clip` at `seconds`. What the clip has no channel
    /// for is at rest, and a time outside a channel's keys gives its nearest key. Overrides
    /// stay.
    ///
    /// # Errors
    /// Refuses a clip the head does not have, and leaves the pose as it was.
    pub fn sample(&self, pose: &mut FacePose, clip: usize, seconds: f32) -> Result<(), FaceError> {
        let source = self
            .rig
            .clips()
            .nth(clip)
            .ok_or(FaceError::UnknownClip(clip))?;
        self.rest(pose);
        for channel in source.channels() {
            let keys = Keys::at(&channel, seconds);
            match channel.target {
                ChannelTarget::Translation(joint) => {
                    pose.joints[joint as usize].translation = keys.vector();
                }
                ChannelTarget::Scale(joint) => pose.joints[joint as usize].scale = keys.vector(),
                ChannelTarget::Rotation(joint) => {
                    pose.joints[joint as usize].rotation = Quat::from_slice(keys.from)
                        .slerp(Quat::from_slice(keys.to), keys.fraction)
                        .normalize()
                        .to_array();
                }
                ChannelTarget::Weights => {
                    for (index, weight) in pose.weights.iter_mut().enumerate() {
                        *weight = keys.value(index);
                    }
                }
            }
        }
        Ok(())
    }

    /// Hold the weight called `name` at `value`, whatever a clip gives it, until
    /// [`Face::release`].
    ///
    /// # Errors
    /// Refuses a name the head does not have, a corrective and a value that is not finite.
    pub fn hold(&self, pose: &mut FacePose, name: &str, value: f32) -> Result<(), FaceError> {
        let index = self.settable(name)?;
        if !value.is_finite() {
            return Err(FaceError::NotFinite(name.to_owned()));
        }
        pose.overrides[index] = Some(value);
        Ok(())
    }

    /// Give the weight called `name` back to the clip.
    ///
    /// # Errors
    /// Refuses a name the head does not have and a corrective.
    pub fn release(&self, pose: &mut FacePose, name: &str) -> Result<(), FaceError> {
        pose.overrides[self.settable(name)?] = None;
        Ok(())
    }

    fn settable(&self, name: &str) -> Result<usize, FaceError> {
        let (index, shape) = self
            .rig
            .shapes()
            .enumerate()
            .find(|(_, shape)| shape.name == name)
            .ok_or_else(|| FaceError::UnknownWeight(name.to_owned()))?;
        if shape.drivers.is_empty() {
            Ok(index)
        } else {
            Err(FaceError::Corrective(name.to_owned()))
        }
    }

    /// Work out the surface `pose` gives: weights, then shapes, then the skin.
    pub fn deform(&self, pose: &FacePose, surface: &mut FaceSurface) {
        self.resolve(pose, &mut surface.weights);
        self.palette(pose, surface);
        let vertices = self.skin.vertices();
        surface.positions.clear();
        surface.normals.clear();
        for vertex in vertices {
            surface.positions.push(vertex.position.into());
            surface.normals.push(vertex.normal.into());
        }
        for (shape, &weight) in self.rig.shapes().zip(&surface.weights) {
            if weight == 0.0 {
                continue;
            }
            for offset in shape.offsets {
                let index = offset.vertex as usize;
                surface.positions[index] += weight * Vec3::from(offset.position);
                surface.normals[index] += weight * Vec3::from(offset.normal);
            }
        }
        for (index, vertex) in vertices.iter().enumerate() {
            let mut skin = Mat4::ZERO;
            for (&joint, &weight) in vertex.joints.iter().zip(&vertex.weights) {
                if weight > 0.0 {
                    skin += surface.palette[joint as usize] * weight;
                }
            }
            surface.positions[index] = skin.transform_point3(surface.positions[index]);
            surface.normals[index] =
                (cofactor(Mat3::from_mat4(skin)) * surface.normals[index]).normalize_or(Vec3::Y);
        }
    }

    fn resolve(&self, pose: &FacePose, weights: &mut Vec<f32>) {
        weights.clear();
        weights.extend(
            pose.weights
                .iter()
                .zip(&pose.overrides)
                .map(|(&weight, held)| held.unwrap_or(weight)),
        );
        // No corrective drives another, so their order does not matter.
        for (index, shape) in self.rig.shapes().enumerate() {
            if !shape.drivers.is_empty() {
                weights[index] = shape
                    .drivers
                    .iter()
                    .map(|&driver| weights[driver as usize])
                    .product();
            }
        }
    }

    fn palette(&self, pose: &FacePose, surface: &mut FaceSurface) {
        surface.globals.clear();
        surface.palette.clear();
        for (joint, local) in self.skeleton.joints().iter().zip(&pose.joints) {
            let parent = surface.globals.get(joint.parent as usize).copied();
            let global = parent.unwrap_or(Mat4::IDENTITY) * local.matrix();
            surface.globals.push(global);
            surface
                .palette
                .push(global * Mat4::from_cols_array_2d(&joint.inverse_bind));
        }
    }
}

/// The matrix that turns normals as `m` turns a surface, up to length.
fn cofactor(m: Mat3) -> Mat3 {
    Mat3::from_cols(
        m.y_axis.cross(m.z_axis),
        m.z_axis.cross(m.x_axis),
        m.x_axis.cross(m.y_axis),
    )
}

/// The two keys around a time and how far it is from the first to the second.
struct Keys<'a> {
    from: &'a [f32],
    to: &'a [f32],
    fraction: f32,
}

impl<'a> Keys<'a> {
    fn at(channel: &Channel<'a>, seconds: f32) -> Self {
        let width = channel.values.len() / channel.times.len();
        let key = |index: usize| &channel.values[index * width..(index + 1) * width];
        // The product holds at least one key.
        let last = channel.times.len() - 1;
        let next = channel.times.partition_point(|&time| time <= seconds);
        let first = next.saturating_sub(1);
        let next = next.min(last);
        let span = channel.times[next] - channel.times[first];
        let fraction = if span > 0.0 && channel.interpolation == Interpolation::Linear {
            (seconds - channel.times[first]) / span
        } else {
            0.0
        };
        Self {
            from: key(first),
            to: key(next),
            fraction,
        }
    }

    fn value(&self, index: usize) -> f32 {
        self.from[index] + (self.to[index] - self.from[index]) * self.fraction
    }

    fn vector(&self) -> [f32; 3] {
        std::array::from_fn(|index| self.value(index))
    }
}
