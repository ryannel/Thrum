//! The cooked face rig: one head's joint names, named shape weights, correctives and clip
//! channels (ANIMATION mechanism 12).
use std::collections::HashSet;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};

use super::{MAX_JOINTS, Skeleton, Skin};
use crate::container::{Container, section, write};
use crate::{AssetError, ContentHash, ProductBytes};

/// Container magic for a face rig.
pub const FACE_MAGIC: [u8; 8] = *b"THFAC001";
/// Most shapes a face rig may hold.
pub const MAX_SHAPES: usize = 1024;
/// Smallest scale a joint channel may hold, as a joint's own rest scale.
pub const MIN_JOINT_SCALE: f32 = 0.0001;

/// [`ChannelRecord::joint`] of a channel that drives the shape weights.
const WEIGHTS_TARGET: u32 = u32::MAX;

/// How far a shape moves one vertex at a weight of one. Vertices a shape leaves alone have none.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ShapeOffset {
    /// Index into the skin's vertices, ascending within a shape.
    pub vertex: u32,
    /// Offset of the bind position.
    pub position: [f32; 3],
    /// Offset of the bind normal.
    pub normal: [f32; 3],
}

/// How a channel's value runs between two keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    /// The earlier key's value holds until the next key.
    Step,
    /// A straight line, or the shorter arc for a rotation.
    Linear,
}

/// What a clip channel drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelTarget {
    /// A joint's translation, three values a key.
    Translation(u32),
    /// A joint's unit rotation in XYZW order, four values a key.
    Rotation(u32),
    /// A joint's scale, three values a key.
    Scale(u32),
    /// Every shape's weight in shape order, one value a shape a key.
    Weights,
}

impl ChannelTarget {
    fn encode(self) -> (u32, u32) {
        match self {
            Self::Translation(joint) => (joint, 0),
            Self::Rotation(joint) => (joint, 1),
            Self::Scale(joint) => (joint, 2),
            Self::Weights => (WEIGHTS_TARGET, 3),
        }
    }

    fn decode(joint: u32, path: u32) -> Option<Self> {
        match (joint, path) {
            (WEIGHTS_TARGET, 3) => Some(Self::Weights),
            (WEIGHTS_TARGET, _) => None,
            (joint, 0) => Some(Self::Translation(joint)),
            (joint, 1) => Some(Self::Rotation(joint)),
            (joint, 2) => Some(Self::Scale(joint)),
            _ => None,
        }
    }

    fn width(self, shapes: usize) -> usize {
        match self {
            Self::Translation(_) | Self::Scale(_) => 3,
            Self::Rotation(_) => 4,
            Self::Weights => shapes,
        }
    }
}

/// One shape to encode.
#[derive(Clone, Debug, Default)]
pub struct ShapeParts {
    /// Authored name.
    pub name: String,
    /// Weight when nothing drives it.
    pub rest_weight: f32,
    /// Vertices the shape moves, in ascending vertex order.
    pub offsets: Vec<ShapeOffset>,
    /// Shapes whose weights multiply to give this one's. Empty unless it is a corrective.
    pub drivers: Vec<u32>,
}

/// One clip channel to encode.
#[derive(Clone, Debug)]
pub struct ChannelParts {
    /// What the channel drives.
    pub target: ChannelTarget,
    /// How it runs between keys.
    pub interpolation: Interpolation,
    /// Key times in seconds, ascending.
    pub times: Vec<f32>,
    /// Every key's values in turn.
    pub values: Vec<f32>,
}

/// One clip to encode.
#[derive(Clone, Debug, Default)]
pub struct ClipParts {
    /// Authored name.
    pub name: String,
    /// The clip's channels.
    pub channels: Vec<ChannelParts>,
}

/// What a [`FaceRig`] container holds.
#[derive(Clone, Debug)]
pub struct FaceParts {
    /// The bound skeleton's [`Skeleton::binding`].
    pub binding: ContentHash,
    /// Vertices of the bound skin.
    pub vertex_count: u32,
    /// Joint names in palette order.
    pub joints: Vec<String>,
    /// Shapes in the source's order.
    pub shapes: Vec<ShapeParts>,
    /// Clips in the source's order.
    pub clips: Vec<ClipParts>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Header {
    binding: [u8; 32],
    vertex_count: u32,
}

/// A run of records or bytes in another section.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Run {
    start: u32,
    count: u32,
}

impl Run {
    fn of<T: Clone>(all: &mut Vec<T>, added: &[T]) -> Self {
        let run = Self {
            start: small(all.len()),
            count: small(added.len()),
        };
        all.extend_from_slice(added);
        run
    }

    fn slice<T>(self, all: &[T]) -> Option<&[T]> {
        let start = self.start as usize;
        all.get(start..start.checked_add(self.count as usize)?)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShapeRecord {
    name: Run,
    offsets: Run,
    drivers: Run,
    rest_weight: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ClipRecord {
    name: Run,
    channels: Run,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ChannelRecord {
    joint: u32,
    path: u32,
    linear: u32,
    times: Run,
    values: Run,
}

/// Counts saturate, so a product too large for its records fails [`FaceRig::open`].
fn small(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// A named shape weight.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
    /// Authored name.
    pub name: &'a str,
    /// Weight when nothing drives it.
    pub rest_weight: f32,
    /// Vertices the shape moves.
    pub offsets: &'a [ShapeOffset],
    /// Shapes whose weights multiply to give this one's. Empty unless it is a corrective.
    pub drivers: &'a [u32],
}

/// One channel of a clip.
#[derive(Clone, Copy, Debug)]
pub struct Channel<'a> {
    /// What the channel drives.
    pub target: ChannelTarget,
    /// How it runs between keys.
    pub interpolation: Interpolation,
    /// Key times in seconds, ascending.
    pub times: &'a [f32],
    /// Every key's values in turn.
    pub values: &'a [f32],
}

/// One clip of a face rig.
#[derive(Clone, Copy, Debug)]
pub struct FaceClip<'a> {
    rig: &'a FaceRig,
    record: &'a ClipRecord,
}

impl<'a> FaceClip<'a> {
    /// Authored name.
    #[must_use]
    pub fn name(&self) -> &'a str {
        self.rig.text(self.record.name)
    }

    /// The clip's channels.
    pub fn channels(&self) -> impl ExactSizeIterator<Item = Channel<'a>> + use<'a> {
        let rig = self.rig;
        self.record
            .channels
            .slice(rig.view::<ChannelRecord>(&rig.channels))
            .unwrap_or_default()
            .iter()
            .map(move |record| Channel {
                target: ChannelTarget::decode(record.joint, record.path)
                    .unwrap_or(ChannelTarget::Weights),
                interpolation: if record.linear == 0 {
                    Interpolation::Step
                } else {
                    Interpolation::Linear
                },
                times: record.times.slice(rig.view(&rig.times)).unwrap_or_default(),
                values: record
                    .values
                    .slice(rig.view(&rig.values))
                    .unwrap_or_default(),
            })
    }

    /// Time of the clip's last key, in seconds.
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.channels()
            .filter_map(|channel| channel.times.last().copied())
            .fold(0.0, f32::max)
    }
}

/// Validated zero-copy view over a cooked face rig.
#[derive(Debug)]
pub struct FaceRig {
    bytes: ProductBytes,
    binding: ContentHash,
    vertex_count: u32,
    joints: Range<usize>,
    shapes: Range<usize>,
    offsets: Range<usize>,
    drivers: Range<usize>,
    clips: Range<usize>,
    channels: Range<usize>,
    times: Range<usize>,
    values: Range<usize>,
    text: Range<usize>,
}

impl FaceRig {
    /// Lay out a face rig product. [`FaceRig::open`] checks the result.
    #[must_use]
    pub fn encode(parts: &FaceParts) -> Vec<u8> {
        let mut text = Vec::new();
        let (mut offsets, mut drivers) = (Vec::new(), Vec::new());
        let (mut channels, mut times, mut values) = (Vec::new(), Vec::new(), Vec::new());
        let joints: Vec<Run> = parts
            .joints
            .iter()
            .map(|name| Run::of(&mut text, name.as_bytes()))
            .collect();
        let shapes: Vec<ShapeRecord> = parts
            .shapes
            .iter()
            .map(|shape| ShapeRecord {
                name: Run::of(&mut text, shape.name.as_bytes()),
                offsets: Run::of(&mut offsets, &shape.offsets),
                drivers: Run::of(&mut drivers, &shape.drivers),
                rest_weight: shape.rest_weight,
            })
            .collect();
        let clips: Vec<ClipRecord> = parts
            .clips
            .iter()
            .map(|clip| {
                let records: Vec<ChannelRecord> = clip
                    .channels
                    .iter()
                    .map(|channel| {
                        let (joint, path) = channel.target.encode();
                        ChannelRecord {
                            joint,
                            path,
                            linear: u32::from(channel.interpolation == Interpolation::Linear),
                            times: Run::of(&mut times, &channel.times),
                            values: Run::of(&mut values, &channel.values),
                        }
                    })
                    .collect();
                ClipRecord {
                    name: Run::of(&mut text, clip.name.as_bytes()),
                    channels: Run::of(&mut channels, &records),
                }
            })
            .collect();
        let header = Header {
            binding: *parts.binding.as_bytes(),
            vertex_count: parts.vertex_count,
        };
        write(
            FACE_MAGIC,
            &[
                section(*b"HEAD", &[header]),
                section(*b"JNTS", &joints),
                section(*b"SHAP", &shapes),
                section(*b"OFFS", &offsets),
                section(*b"DRIV", &drivers),
                section(*b"CLIP", &clips),
                section(*b"CHAN", &channels),
                section(*b"TIME", &times),
                section(*b"VALU", &values),
                section(*b"TEXT", &text),
            ],
        )
    }

    /// Open and validate a cooked face rig.
    ///
    /// # Errors
    /// Refuses a malformed container, a missing or repeated name, an offset or key that is not
    /// finite, a corrective driven by itself or another corrective, and a channel whose keys do
    /// not fit what it drives.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let c = Container::parse(&bytes, FACE_MAGIC)?;
        let header = *c.one::<Header>(*b"HEAD")?;
        let rig = Self {
            binding: ContentHash::from_bytes(header.binding),
            vertex_count: header.vertex_count,
            joints: c.range::<Run>(*b"JNTS")?,
            shapes: c.range::<ShapeRecord>(*b"SHAP")?,
            offsets: c.range::<ShapeOffset>(*b"OFFS")?,
            drivers: c.range::<u32>(*b"DRIV")?,
            clips: c.range::<ClipRecord>(*b"CLIP")?,
            channels: c.range::<ChannelRecord>(*b"CHAN")?,
            times: c.range::<f32>(*b"TIME")?,
            values: c.range::<f32>(*b"VALU")?,
            text: c.range::<u8>(*b"TEXT")?,
            bytes,
        };
        rig.validate()?;
        Ok(rig)
    }

    fn validate(&self) -> Result<(), AssetError> {
        let joints = self.view::<Run>(&self.joints);
        let shapes = self.view::<ShapeRecord>(&self.shapes);
        if !(1..=MAX_JOINTS).contains(&joints.len()) || !(1..=MAX_SHAPES).contains(&shapes.len()) {
            return Err(AssetError::Malformed("face joint or shape count"));
        }
        self.unique_names(joints.iter().copied())?;
        self.unique_names(shapes.iter().map(|shape| shape.name))?;
        for shape in shapes {
            let offsets = shape.offsets.slice(self.view::<ShapeOffset>(&self.offsets));
            let drivers = shape.drivers.slice(self.view::<u32>(&self.drivers));
            let (Some(offsets), Some(drivers)) = (offsets, drivers) else {
                return Err(AssetError::Malformed("face shape records"));
            };
            if !shape.rest_weight.is_finite()
                || !offsets.is_sorted_by(|a, b| a.vertex < b.vertex)
                || offsets.iter().any(|offset| {
                    offset.vertex >= self.vertex_count
                        || !Vec3::from(offset.position).is_finite()
                        || !Vec3::from(offset.normal).is_finite()
                })
            {
                return Err(AssetError::Malformed("face shape weight or offsets"));
            }
            // A driver has no drivers of its own, so correctives need no order.
            if drivers.iter().any(|&driver| {
                shapes
                    .get(driver as usize)
                    .is_none_or(|driver| driver.drivers.count != 0)
            }) {
                return Err(AssetError::Malformed("face corrective drivers"));
            }
        }
        let clips = self.view::<ClipRecord>(&self.clips);
        self.unique_names(clips.iter().map(|clip| clip.name))?;
        for clip in clips {
            let channels = clip
                .channels
                .slice(self.view::<ChannelRecord>(&self.channels))
                .ok_or(AssetError::Malformed("face clip channels"))?;
            let mut driven = HashSet::with_capacity(channels.len());
            for channel in channels {
                if !driven.insert((channel.joint, channel.path))
                    || !self.valid_channel(channel, joints.len(), shapes.len())
                {
                    return Err(AssetError::Malformed("face clip channel"));
                }
            }
        }
        Ok(())
    }

    fn valid_channel(&self, channel: &ChannelRecord, joints: usize, shapes: usize) -> bool {
        let Some(target) = ChannelTarget::decode(channel.joint, channel.path) else {
            return false;
        };
        let (Some(times), Some(values)) = (
            channel.times.slice(self.view::<f32>(&self.times)),
            channel.values.slice(self.view::<f32>(&self.values)),
        ) else {
            return false;
        };
        let in_range = match target {
            ChannelTarget::Weights => true,
            ChannelTarget::Translation(joint)
            | ChannelTarget::Rotation(joint)
            | ChannelTarget::Scale(joint) => (joint as usize) < joints,
        };
        let width = target.width(shapes);
        in_range
            && channel.linear <= 1
            && !times.is_empty()
            && times[0] >= 0.0
            && times.iter().all(|time| time.is_finite())
            && times.is_sorted_by(|a, b| a < b)
            && Some(values.len()) == times.len().checked_mul(width)
            && values.iter().all(|value| value.is_finite())
            && values.chunks_exact(width).all(|key| match target {
                ChannelTarget::Rotation(_) => {
                    (Quat::from_slice(key).length_squared() - 1.0).abs() <= 0.0001
                }
                ChannelTarget::Scale(_) => key.iter().all(|&s| s >= MIN_JOINT_SCALE),
                ChannelTarget::Translation(_) | ChannelTarget::Weights => true,
            })
    }

    fn unique_names(&self, names: impl Iterator<Item = Run>) -> Result<(), AssetError> {
        let mut seen = HashSet::new();
        for name in names {
            let known = name
                .slice(self.view::<u8>(&self.text))
                .is_some_and(|bytes| !bytes.is_empty() && std::str::from_utf8(bytes).is_ok());
            if !known || !seen.insert(self.text(name)) {
                return Err(AssetError::Malformed("face names"));
            }
        }
        Ok(())
    }

    fn view<T: Pod>(&self, range: &Range<usize>) -> &[T] {
        bytemuck::cast_slice(&self.bytes[range.clone()])
    }

    fn text(&self, run: Run) -> &str {
        run.slice(&self.bytes[self.text.clone()])
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    /// Require the skeleton and skin this rig was cooked with.
    ///
    /// # Errors
    /// Refuses a different skeleton or joint name, a skin of another vertex count, and a skin
    /// that does not bind the skeleton.
    pub fn bind(&self, skeleton: &Skeleton, skin: &Skin) -> Result<(), AssetError> {
        let joints = skeleton.joints();
        if self.binding != skeleton.binding()
            || self.joints().len() != joints.len()
            || self
                .joints()
                .zip(joints)
                .any(|(name, joint)| *ContentHash::of(name.as_bytes()).as_bytes() != joint.identity)
        {
            return Err(AssetError::Malformed("face skeleton binding"));
        }
        if skin.vertices().len() != self.vertex_count as usize {
            return Err(AssetError::Malformed("face skin vertex count"));
        }
        skin.bind(skeleton)
    }

    /// Joint names in palette order.
    pub fn joints(&self) -> impl ExactSizeIterator<Item = &str> {
        self.view::<Run>(&self.joints)
            .iter()
            .map(|&name| self.text(name))
    }

    /// Every named shape weight, correctives included, in the source's order. A weight's index
    /// is its place here.
    pub fn shapes(&self) -> impl ExactSizeIterator<Item = Shape<'_>> {
        self.view::<ShapeRecord>(&self.shapes)
            .iter()
            .map(|record| Shape {
                name: self.text(record.name),
                rest_weight: record.rest_weight,
                offsets: record
                    .offsets
                    .slice(self.view(&self.offsets))
                    .unwrap_or_default(),
                drivers: record
                    .drivers
                    .slice(self.view(&self.drivers))
                    .unwrap_or_default(),
            })
    }

    /// Index of the shape called `name`.
    #[must_use]
    pub fn shape(&self, name: &str) -> Option<usize> {
        self.shapes().position(|shape| shape.name == name)
    }

    /// Every clip, in the source's order.
    pub fn clips(&self) -> impl ExactSizeIterator<Item = FaceClip<'_>> {
        self.view::<ClipRecord>(&self.clips)
            .iter()
            .map(|record| FaceClip { rig: self, record })
    }
}
