//! The cooked cloth of a rig: one part of its skin that swings instead of following the bones.
//!
//! It is two nets of points, a coarse one and a full one whose first points are the coarse one's,
//! with the limbs they stay out of, how each drawn vertex follows them and the shapes the part
//! takes as its wearer stands and goes. Places and lengths are in the space the skin was bound in,
//! but for the limbs' ends and the held points, which are in their joints' own, and the shapes,
//! which are in the posed model's.
//!
//! A part whose name says cloth and that lies on the body all over, as a cap does, has no points:
//! it follows the bones.
use std::ops::Range;

use bytemuck::{Pod, Zeroable};

use super::{MAX_JOINTS, NAME_BYTES, Skeleton, Skin, locomotion::name};
use crate::container::{Container, section, write};
use crate::{AssetError, ContentHash, ProductBytes};

/// Container magic for a cloth.
pub const CLOTH_MAGIC: [u8; 8] = *b"THCLO001";
/// The most points a net has.
pub const MAX_CLOTH_POINTS: usize = 1_024;
/// The most limbs a cloth stays out of.
pub const MAX_CLOTH_LIMBS: usize = 64;

/// Which of a cloth's two nets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClothLevel {
    /// Few points, for a wearer far off and for the first moment of one that comes into view.
    Coarse,
    /// Every point.
    Full,
}

/// A part of the body, as a cone with round ends that goes with one joint.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ClothLimb {
    /// The joint's name in the file, zero padded.
    pub name: [u8; NAME_BYTES],
    /// Palette index.
    pub joint: u32,
    /// The middles of its ends in the joint's own space.
    pub ends: [[f32; 3]; 2],
    /// How thick it is at each.
    pub radii: [f32; 2],
}

impl ClothLimb {
    /// The joint's name in the file.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }
}

/// A point that goes where up to four joints take it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ClothHeld {
    /// Which point of the full net.
    pub point: u32,
    /// Palette indices. An unused one has no weight.
    pub joints: [u32; 4],
    /// Shares of one.
    pub weights: [f32; 4],
    /// Where the point is in each joint's own space.
    pub places: [[f32; 3]; 4],
}

/// How far apart two points are along the cloth.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ClothLength {
    /// The two points. In a leash the second is the held one.
    pub points: [u32; 2],
    /// The length.
    pub rest: f32,
}

/// Which points a drawn vertex follows, and how much.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct ClothShare {
    /// Points of the net.
    pub points: [u16; 4],
    /// Shares of 65,535, which they add up to.
    pub weights: [u16; 4],
}

/// One net of a cloth. Its points are the first `points` of [`ClothParts::rest`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClothNet {
    /// How many points it has.
    pub points: usize,
    /// Threads, which are pulled back to their length, in the order they are solved.
    pub threads: Vec<ClothLength>,
    /// Lengths across two faces, which give as the fabric bends.
    pub bends: Vec<ClothLength>,
    /// The way along the cloth from each point to the nearest held one.
    pub leashes: Vec<ClothLength>,
    /// Triangles, facing as the drawn ones do.
    pub faces: Vec<[u32; 3]>,
    /// How each drawn vertex follows it, in the order of [`ClothRig::drawn`].
    pub shares: Vec<ClothShare>,
}

/// What a cloth is made from. The cook fills it, and a test may.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClothParts {
    /// The skeleton's binding.
    pub binding: [u8; 32],
    /// The part's name in the file.
    pub name: String,
    /// The fabric's name.
    pub fabric: String,
    /// How far it keeps from the limbs.
    pub reach: f32,
    /// Units of the posed model in one unit of the space the skin was bound in, which every length
    /// here is in.
    pub scale: f32,
    /// Which submeshes of the skin it is.
    pub submeshes: Vec<u32>,
    /// The body's limbs.
    pub limbs: Vec<ClothLimb>,
    /// Where the full net's points are in the file.
    pub rest: Vec<[f32; 3]>,
    /// Which drawn vertex each of them is, by its place in [`ClothRig::drawn`].
    pub vertices: Vec<u32>,
    /// The points that go with the joints, in rising order.
    pub held: Vec<ClothHeld>,
    /// For each limb, and in it for each point of the full net, how much closer than `reach` the
    /// file has the point to that limb.
    pub room: Vec<f32>,
    /// The coarse net and the full one.
    pub nets: [ClothNet; 2],
    /// Where the coarse net's points hang as the wearer stands, and then as it goes at each gait:
    /// one set of points for the idle and each gait, by the names in `gaits`.
    pub shapes: Vec<[f32; 3]>,
    /// The clip of each shape, the idle first.
    pub gaits: Vec<String>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Meta {
    binding: [u8; 32],
    name: [u8; NAME_BYTES],
    fabric: [u8; NAME_BYTES],
    reach: f32,
    scale: f32,
    points: [u32; 2],
}

struct NetRanges {
    points: usize,
    threads: Range<usize>,
    bends: Range<usize>,
    leashes: Range<usize>,
    faces: Range<usize>,
    shares: Range<usize>,
}

/// A checked view of one cooked cloth.
pub struct ClothRig {
    bytes: ProductBytes,
    meta: Meta,
    submeshes: Range<usize>,
    limbs: Range<usize>,
    rest: Range<usize>,
    vertices: Range<usize>,
    held: Range<usize>,
    room: Range<usize>,
    shapes: Range<usize>,
    gaits: Range<usize>,
    nets: [NetRanges; 2],
}

impl std::fmt::Debug for ClothRig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClothRig")
            .field("name", &self.name())
            .field("points", &self.meta.points)
            .finish_non_exhaustive()
    }
}

/// The tags of a net's sections, by [`ClothLevel`].
const NET_TAGS: [[[u8; 4]; 5]; 2] = [
    [*b"THR0", *b"BND0", *b"LSH0", *b"FAC0", *b"SHR0"],
    [*b"THR1", *b"BND1", *b"LSH1", *b"FAC1", *b"SHR1"],
];

fn packed(text: &str) -> [u8; NAME_BYTES] {
    let mut end = text.len().min(NAME_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    super::pack_name(&text[..end]).unwrap_or([0; NAME_BYTES])
}

fn finite<const N: usize>(rows: &[[f32; N]]) -> bool {
    rows.as_flattened().iter().all(|x| x.is_finite())
}

impl ClothRig {
    /// Lay out a cloth. [`ClothRig::open`] checks the result.
    #[must_use]
    pub fn encode(parts: &ClothParts) -> Vec<u8> {
        let count = |net: &ClothNet| u32::try_from(net.points).unwrap_or(u32::MAX);
        let meta = Meta {
            binding: parts.binding,
            name: packed(&parts.name),
            fabric: packed(&parts.fabric),
            reach: parts.reach,
            scale: parts.scale,
            points: [count(&parts.nets[0]), count(&parts.nets[1])],
        };
        let gaits: Vec<_> = parts.gaits.iter().map(|name| packed(name)).collect();
        let mut sections = vec![
            section(*b"META", &[meta]),
            section(*b"SUBM", &parts.submeshes),
            section(*b"LIMB", &parts.limbs),
            section(*b"REST", &parts.rest),
            section(*b"PVTX", &parts.vertices),
            section(*b"HELD", &parts.held),
            section(*b"ROOM", &parts.room),
            section(*b"SHAP", &parts.shapes),
            section(*b"GAIT", &gaits),
        ];
        for (net, [threads, bends, leashes, faces, shares]) in parts.nets.iter().zip(NET_TAGS) {
            sections.extend([
                section(threads, &net.threads),
                section(bends, &net.bends),
                section(leashes, &net.leashes),
                section(faces, &net.faces),
                section(shares, &net.shares),
            ]);
        }
        write(CLOTH_MAGIC, &sections)
    }

    /// Open a cloth and check everything in it but what needs the skin.
    ///
    /// # Errors
    /// Refuses nets that name points they do not have, tables of the wrong size and numbers that
    /// are none.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let c = Container::parse(&bytes, CLOTH_MAGIC)?;
        let meta = *c.one::<Meta>(*b"META")?;
        let mut nets = Vec::with_capacity(2);
        for (points, [threads, bends, leashes, faces, shares]) in
            meta.points.into_iter().zip(NET_TAGS)
        {
            nets.push(NetRanges {
                points: points as usize,
                threads: c.range::<ClothLength>(threads)?,
                bends: c.range::<ClothLength>(bends)?,
                leashes: c.range::<ClothLength>(leashes)?,
                faces: c.range::<[u32; 3]>(faces)?,
                shares: c.range::<ClothShare>(shares)?,
            });
        }
        let nets = <[NetRanges; 2]>::try_from(nets)
            .map_err(|_| AssetError::Malformed("cloth net count"))?;
        let cloth = Self {
            submeshes: c.range::<u32>(*b"SUBM")?,
            limbs: c.range::<ClothLimb>(*b"LIMB")?,
            rest: c.range::<[f32; 3]>(*b"REST")?,
            vertices: c.range::<u32>(*b"PVTX")?,
            held: c.range::<ClothHeld>(*b"HELD")?,
            room: c.range::<f32>(*b"ROOM")?,
            shapes: c.range::<[f32; 3]>(*b"SHAP")?,
            gaits: c.range::<[u8; NAME_BYTES]>(*b"GAIT")?,
            nets,
            meta,
            bytes,
        };
        cloth.check()?;
        Ok(cloth)
    }

    fn check(&self) -> Result<(), AssetError> {
        let refuse = |why| Err(AssetError::Malformed(why));
        let [coarse, full] = self.meta.points.map(|points| points as usize);
        if full == 0 && self.rest().is_empty() {
            return Ok(());
        }
        if coarse == 0 || full < coarse || full > MAX_CLOTH_POINTS || self.rest().len() != full {
            return refuse("cloth points");
        }
        if self.limbs().len() > MAX_CLOTH_LIMBS || self.room().len() != self.limbs().len() * full {
            return refuse("cloth limbs");
        }
        let limbs = self.limbs().iter().all(|limb| {
            (limb.joint as usize) < MAX_JOINTS
                && finite(&limb.ends)
                && finite(&[limb.radii])
                && limb.radii.iter().all(|&radius| radius >= 0.0)
        });
        let sizes = [self.reach(), self.scale()];
        if !limbs || !sizes.iter().all(|size| size.is_finite() && *size > 0.0) {
            return refuse("cloth limbs");
        }
        let held = self.held();
        let shares = held.iter().all(|held| {
            (held.point as usize) < full
                && held
                    .joints
                    .iter()
                    .all(|&joint| (joint as usize) < MAX_JOINTS)
                && held.weights.iter().all(|&weight| weight >= 0.0)
                && (held.weights.iter().sum::<f32>() - 1.0).abs() < 1e-3
                && finite(&held.places)
        });
        if held.is_empty() || !shares || !held.is_sorted_by(|a, b| a.point < b.point) {
            return refuse("cloth held points");
        }
        if !finite(self.rest())
            || !finite(self.shapes())
            || !self.room().iter().all(|x| x.is_finite())
        {
            return refuse("cloth places");
        }
        if self.shapes().is_empty() || self.shapes().len() != self.gait_names().len() * coarse {
            return refuse("cloth shapes");
        }
        for level in [ClothLevel::Coarse, ClothLevel::Full] {
            let points = self.points(level);
            let lengths = [self.threads(level), self.bends(level), self.leashes(level)];
            let lengths = lengths.into_iter().flatten().all(|length| {
                length.points.iter().all(|&point| (point as usize) < points)
                    && length.rest.is_finite()
                    && length.rest > 0.0
            });
            let faces = self.faces(level).as_flattened().iter();
            let shares = self.shares(level).iter().all(|share| {
                share
                    .points
                    .iter()
                    .all(|&point| usize::from(point) < points)
                    && share.weights.iter().map(|&w| u32::from(w)).sum::<u32>() == 65_535
            });
            if !lengths || !faces.copied().all(|point| (point as usize) < points) || !shares {
                return refuse("cloth net");
            }
        }
        let drawn = self.shares(ClothLevel::Full).len();
        if self.shares(ClothLevel::Coarse).len() != drawn
            || self.vertices().len() != full
            || self
                .vertices()
                .iter()
                .any(|&vertex| vertex as usize >= drawn)
        {
            return refuse("cloth drawn vertices");
        }
        Ok(())
    }

    /// Check it against the skeleton and the skin it is drawn with.
    ///
    /// # Errors
    /// Refuses another skeleton, or a skin whose submeshes have other vertices.
    pub fn bind(&self, skeleton: &Skeleton, skin: &Skin) -> Result<(), AssetError> {
        let joints = skeleton.joints().len();
        let own = |joint: u32| (joint as usize) < joints;
        if ContentHash::from_bytes(self.meta.binding) != skeleton.binding()
            || !self.limbs().iter().all(|limb| own(limb.joint))
            || !self
                .held()
                .iter()
                .all(|held| held.joints.into_iter().all(own))
        {
            return Err(AssetError::Malformed("cloth skeleton binding"));
        }
        let drawn = Self::drawn(skin, self.submeshes());
        if self.swings()
            && drawn.is_none_or(|drawn| drawn.len() != self.shares(ClothLevel::Full).len())
        {
            return Err(AssetError::Malformed("cloth drawn vertices"));
        }
        Ok(())
    }

    /// The vertices of `skin` that these submeshes draw, in the order their triangles first name
    /// them. `None` when the skin has no such submesh.
    #[must_use]
    pub fn drawn(skin: &Skin, submeshes: &[u32]) -> Option<Vec<u32>> {
        let mut seen = vec![false; skin.vertices().len()];
        let mut drawn = Vec::new();
        for &submesh in submeshes {
            let part = skin.submeshes().get(submesh as usize)?;
            let first = part.index_offset as usize;
            for &vertex in &skin.indices()[first..first + part.index_count as usize] {
                if !std::mem::replace(&mut seen[vertex as usize], true) {
                    drawn.push(vertex);
                }
            }
        }
        Some(drawn)
    }

    /// The product itself.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn rows<T: Pod>(&self, range: &Range<usize>) -> &[T] {
        bytemuck::cast_slice(&self.bytes[range.clone()])
    }

    fn net(&self, level: ClothLevel) -> &NetRanges {
        &self.nets[usize::from(level == ClothLevel::Full)]
    }

    /// The part's name in the file.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.meta.name)
    }

    /// Whether it swings. A part that does not follows the bones.
    #[must_use]
    pub fn swings(&self) -> bool {
        self.points(ClothLevel::Full) > 0
    }

    /// The fabric's name.
    #[must_use]
    pub fn fabric(&self) -> &str {
        name(&self.meta.fabric)
    }

    /// How far it keeps from the limbs.
    #[must_use]
    pub fn reach(&self) -> f32 {
        self.meta.reach
    }

    /// Units of the posed model in one unit of the space the skin was bound in.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.meta.scale
    }

    /// Which submeshes of the skin it is.
    #[must_use]
    pub fn submeshes(&self) -> &[u32] {
        self.rows(&self.submeshes)
    }

    /// The body's limbs.
    #[must_use]
    pub fn limbs(&self) -> &[ClothLimb] {
        self.rows(&self.limbs)
    }

    /// How many points a net has: the first of [`ClothRig::rest`].
    #[must_use]
    pub fn points(&self, level: ClothLevel) -> usize {
        self.net(level).points
    }

    /// Where the full net's points are in the file.
    #[must_use]
    pub fn rest(&self) -> &[[f32; 3]] {
        self.rows(&self.rest)
    }

    /// Which drawn vertex each of the full net's points is, by its place in [`ClothRig::drawn`].
    #[must_use]
    pub fn vertices(&self) -> &[u32] {
        self.rows(&self.vertices)
    }

    /// The full net's held points. The coarse net's are those that are among its points.
    #[must_use]
    pub fn held(&self) -> &[ClothHeld] {
        self.rows(&self.held)
    }

    /// For each limb, and in it for each point of the full net, how much closer than the reach the
    /// file has the point to that limb.
    #[must_use]
    pub fn room(&self) -> &[f32] {
        self.rows(&self.room)
    }

    /// Where the coarse net's points hang in the idle and in each gait, one after another.
    #[must_use]
    pub fn shapes(&self) -> &[[f32; 3]] {
        self.rows(&self.shapes)
    }

    /// The clip of each shape, the idle first.
    pub fn gaits(&self) -> impl Iterator<Item = &str> {
        self.gait_names().iter().map(name)
    }

    fn gait_names(&self) -> &[[u8; NAME_BYTES]] {
        self.rows(&self.gaits)
    }

    /// A net's threads, in the order they are solved.
    #[must_use]
    pub fn threads(&self, level: ClothLevel) -> &[ClothLength] {
        self.rows(&self.net(level).threads)
    }

    /// A net's lengths across two faces.
    #[must_use]
    pub fn bends(&self, level: ClothLevel) -> &[ClothLength] {
        self.rows(&self.net(level).bends)
    }

    /// The way from each of a net's points to the nearest held one.
    #[must_use]
    pub fn leashes(&self, level: ClothLevel) -> &[ClothLength] {
        self.rows(&self.net(level).leashes)
    }

    /// A net's triangles.
    #[must_use]
    pub fn faces(&self, level: ClothLevel) -> &[[u32; 3]] {
        self.rows(&self.net(level).faces)
    }

    /// How each drawn vertex follows a net.
    #[must_use]
    pub fn shares(&self, level: ClothLevel) -> &[ClothShare] {
        self.rows(&self.net(level).shares)
    }
}
