//! The cooked locomotion set: one skeleton's idle, travelling gaits and turns on the spot, with
//! what the cooker derived from each loop, and the legs, bending joints and look chain its body
//! names.
use std::ops::Range;

use bytemuck::{Pod, Zeroable};

use super::{JointTransform, MAX_JOINTS, Skeleton};
use crate::container::Container;
use crate::{AssetError, ContentHash, ProductBytes};

/// Container magic for a locomotion set.
pub const LOCOMOTION_MAGIC: [u8; 8] = *b"THLOC001";
/// Samples of a gait's cycle in each matching-phase table.
pub const MATCH_SAMPLES: usize = 64;
/// Most feet a set may name.
pub const MAX_FEET: usize = 8;
/// Bytes of a stored clip or foot name.
pub const NAME_BYTES: usize = 32;
/// Largest limit a bending joint may name, in radians.
pub const MAX_BEND_LIMIT: f32 = std::f32::consts::FRAC_PI_2;
/// Largest limit a joint of the look chain may name, in radians.
pub const MAX_LOOK_LIMIT: f32 = std::f32::consts::FRAC_PI_2;
/// Most joints a look chain may name.
pub const MAX_LOOK_JOINTS: usize = 8;

/// What a loop of the set is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopRole {
    /// Played by committed game time while the body stands.
    Idle,
    /// Advanced by achieved distance over its stride.
    Travel,
    /// Advanced by achieved heading over its turn angle.
    Turn,
}

/// One loop of the set and what the cooker found in it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LoopRecord {
    /// Name as authored, zero padded.
    pub name: [u8; NAME_BYTES],
    /// 0 idle, 1 travelling gait, 2 turn on the spot.
    pub role: u32,
    /// Evenly spaced frames in the cycle. The cycle wraps from the last to the first.
    pub frames: u32,
    /// First frame's index into the set's pose records, in frames.
    pub first: u32,
    /// Cycle duration in seconds, at the gait's own speed.
    pub duration: f32,
    /// Ground covered in one cycle (travel), or heading covered in one cycle in radians (turn).
    pub cover: f32,
    /// Turn side: +1 left (positive yaw about up), -1 right. Zero otherwise.
    pub side: f32,
    /// Slowest speed of a travelling gait's band, in metres per second at unit scale.
    pub band_low: f32,
    /// Fastest speed of a travelling gait's band.
    pub band_high: f32,
}

impl LoopRecord {
    /// The loop's role.
    #[must_use]
    pub fn role(&self) -> LoopRole {
        match self.role {
            1 => LoopRole::Travel,
            2 => LoopRole::Turn,
            _ => LoopRole::Idle,
        }
    }

    /// The authored name.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }

    /// A travelling gait's own speed: stride over cycle duration.
    #[must_use]
    pub fn own_speed(&self) -> f32 {
        self.cover / self.duration
    }
}

/// The part of a loop's cycle one named foot is on the ground, as cycle fractions. The contact
/// runs from `start` to `end`, wrapping past one when `end < start`. A foot that is down through
/// the whole cycle has `start == 0` and `end == 1`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Contact {
    /// Cycle fraction at landing.
    pub start: f32,
    /// Cycle fraction at lift.
    pub end: f32,
}

impl Contact {
    /// Whether the foot is down at cycle fraction `phase`.
    #[must_use]
    pub fn down(self, phase: f32) -> bool {
        let p = phase.rem_euclid(1.0);
        if self.end - self.start >= 1.0 {
            true
        } else if self.start <= self.end {
            (self.start..self.end).contains(&p)
        } else {
            p >= self.start || p < self.end
        }
    }

    /// Fraction of the cycle this foot is down.
    #[must_use]
    pub fn duty(self) -> f32 {
        if self.end - self.start >= 1.0 {
            1.0
        } else {
            (self.end - self.start).rem_euclid(1.0)
        }
    }

    /// How far through its contact the foot is at `phase`, from 0 at landing to 1 at lift.
    #[must_use]
    pub fn progress(self, phase: f32) -> f32 {
        let duty = self.duty();
        if duty <= 0.0 {
            return 0.0;
        }
        ((phase - self.start).rem_euclid(1.0) / duty).min(1.0)
    }
}

/// A named foot's leg: two or three segments, parent to child, ending at the foot joint.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Leg {
    /// Name as authored, zero padded.
    pub name: [u8; NAME_BYTES],
    /// Palette indices from the leg's top joint to the foot. Unused trailing slots are zero.
    pub joints: [u32; 4],
    /// Segments: 2 or 3.
    pub segments: u32,
}

impl Leg {
    /// The authored name.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }

    /// Palette indices of the chain, top joint first, foot last.
    #[must_use]
    pub fn chain(&self) -> &[u32] {
        &self.joints[..=(self.segments as usize)]
    }

    /// The foot's palette index.
    #[must_use]
    pub fn foot(&self) -> u32 {
        self.joints[self.segments as usize]
    }
}

/// A joint that bends into a turn: its share of the body's bend and its limit in radians.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Bend {
    /// Palette index.
    pub joint: u32,
    /// Share of the bend, from 0 to 1.
    pub share: f32,
    /// Largest rotation, in radians, above zero and at most [`MAX_BEND_LIMIT`].
    pub limit: f32,
}

/// A joint of the look chain: its share of the turn towards a look target and its limit in
/// radians, about each of the turn's two axes (side to side and up and down).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LookJoint {
    /// Palette index.
    pub joint: u32,
    /// Share of the turn, above zero and at most 1.
    pub share: f32,
    /// Largest rotation, in radians, above zero and at most [`MAX_LOOK_LIMIT`].
    pub limit: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Meta {
    joints: u32,
    loops: u32,
    feet: u32,
    idle: u32,
}

fn name(bytes: &[u8; NAME_BYTES]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(NAME_BYTES);
    std::str::from_utf8(&bytes[..end]).unwrap_or("")
}

/// Pack `text` into a stored name, or `None` when it is empty or longer than [`NAME_BYTES`].
#[must_use]
pub fn pack_name(text: &str) -> Option<[u8; NAME_BYTES]> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > NAME_BYTES || bytes.contains(&0) {
        return None;
    }
    let mut out = [0; NAME_BYTES];
    out[..bytes.len()].copy_from_slice(bytes);
    Some(out)
}

/// The sections a locomotion set is written from, in the order [`LocomotionSet::encode_parts`]
/// lays them out. The cooker fills these.
#[derive(Clone, Debug, Default)]
pub struct LocomotionParts {
    /// Skeleton binding.
    pub binding: [u8; 32],
    /// Palette length.
    pub joints: u32,
    /// Idle loop index, if the set has one.
    pub idle: Option<u32>,
    /// Loops.
    pub loops: Vec<LoopRecord>,
    /// Every loop's frames, each a full palette.
    pub poses: Vec<JointTransform>,
    /// For each loop, one contact for each leg in leg order.
    pub contacts: Vec<Contact>,
    /// For each ordered pair of travelling gaits (in loop order, skipping equal pairs), the
    /// matching phase of the second for [`MATCH_SAMPLES`] evenly spaced phases of the first.
    pub matching: Vec<f32>,
    /// Named feet.
    pub legs: Vec<Leg>,
    /// Joints that bend into a turn.
    pub bends: Vec<Bend>,
    /// The look chain, a parent-to-child run from the neck to the head. Empty when the skeleton
    /// names none.
    pub look: Vec<LookJoint>,
}

/// An admitted locomotion set.
#[derive(Debug)]
pub struct LocomotionSet {
    bytes: ProductBytes,
    binding: ContentHash,
    joints: usize,
    idle: Option<usize>,
    loops: Range<usize>,
    poses: Range<usize>,
    contacts: Range<usize>,
    matching: Range<usize>,
    legs: Range<usize>,
    bends: Range<usize>,
    look: Option<Range<usize>>,
    travel: Vec<usize>,
}

impl LocomotionSet {
    /// Open a set, checking every record against the others.
    ///
    /// # Errors
    /// Refuses inconsistent counts, ranges, contacts, legs, bends or look chain.
    pub fn open(bytes: ProductBytes) -> Result<Self, AssetError> {
        let bad = AssetError::Malformed;
        let c = Container::parse(&bytes, LOCOMOTION_MAGIC)?;
        let binding = ContentHash::from_bytes(*c.one::<[u8; 32]>(*b"BIND")?);
        let meta = *c.one::<Meta>(*b"META")?;
        let joints = meta.joints as usize;
        let loops = c.slice::<LoopRecord>(*b"LOOP")?;
        let poses = c.slice::<JointTransform>(*b"POSE")?;
        let contacts = c.slice::<Contact>(*b"CNTC")?;
        let matching = c.slice::<f32>(*b"MTCH")?;
        let legs = c.slice::<Leg>(*b"LEGS")?;
        let bends = c.slice::<Bend>(*b"BEND")?;
        let look = c.slice_or_empty::<LookJoint>(*b"LOOK")?;
        if !(1..=MAX_JOINTS).contains(&joints)
            || loops.is_empty()
            || loops.len() != meta.loops as usize
            || legs.len() != meta.feet as usize
            || legs.len() > MAX_FEET
            || contacts.len() != loops.len() * legs.len()
        {
            return Err(bad("locomotion set counts"));
        }
        if meta.idle != u32::MAX
            && loops
                .get(meta.idle as usize)
                .is_none_or(|l| l.role() != LoopRole::Idle)
        {
            return Err(bad("locomotion idle"));
        }
        for l in loops {
            let end = (l.first as usize + l.frames as usize) * joints;
            if l.frames == 0
                || end > poses.len()
                || !(l.duration.is_finite() && l.duration > 0.0)
                || !l.cover.is_finite()
                || (l.role() != LoopRole::Idle && l.cover <= 0.0)
                || !(l.band_low.is_finite() && l.band_high.is_finite() && l.band_low <= l.band_high)
            {
                return Err(bad("locomotion loop"));
            }
        }
        if poses.len() % joints != 0 || poses.iter().any(|p| !p.valid()) {
            return Err(bad("locomotion poses"));
        }
        if contacts
            .iter()
            .any(|c| !(0.0..=1.0).contains(&c.start) || !(0.0..=1.0).contains(&c.end))
        {
            return Err(bad("locomotion contacts"));
        }
        let travel: Vec<usize> = loops
            .iter()
            .enumerate()
            .filter(|(_, l)| l.role() == LoopRole::Travel)
            .map(|(i, _)| i)
            .collect();
        let pairs = travel.len() * travel.len().saturating_sub(1);
        if matching.len() != pairs * MATCH_SAMPLES
            || matching.iter().any(|p| !(0.0..1.0).contains(p))
        {
            return Err(bad("locomotion matching phases"));
        }
        for leg in legs {
            if !(2..=3).contains(&leg.segments) || leg.chain().iter().any(|&j| j as usize >= joints)
            {
                return Err(bad("locomotion leg"));
            }
        }
        if bends.iter().any(|b| {
            b.joint as usize >= joints
                || !(0.0..=1.0).contains(&b.share)
                || !(b.limit > 0.0 && b.limit <= MAX_BEND_LIMIT)
        }) {
            return Err(bad("locomotion bend"));
        }
        if look.len() > MAX_LOOK_JOINTS
            || look.iter().any(|l| {
                l.joint as usize >= joints
                    || !(l.share > 0.0 && l.share <= 1.0)
                    || !(l.limit > 0.0 && l.limit <= MAX_LOOK_LIMIT)
            })
        {
            return Err(bad("locomotion look chain"));
        }
        let ranges = [
            c.range::<LoopRecord>(*b"LOOP")?,
            c.range::<JointTransform>(*b"POSE")?,
            c.range::<Contact>(*b"CNTC")?,
            c.range::<f32>(*b"MTCH")?,
            c.range::<Leg>(*b"LEGS")?,
            c.range::<Bend>(*b"BEND")?,
        ];
        let [loops, poses, contacts, matching, legs, bends] = ranges;
        let look = c.range_or_empty::<LookJoint>(*b"LOOK")?;
        Ok(Self {
            bytes,
            binding,
            joints,
            idle: (meta.idle != u32::MAX).then_some(meta.idle as usize),
            loops,
            poses,
            contacts,
            matching,
            legs,
            bends,
            look,
            travel,
        })
    }

    /// Lay `parts` out as a locomotion set container. The cooker writes sets this way, and a
    /// test may build one without it. [`LocomotionSet::open`] checks the result.
    #[must_use]
    pub fn encode(parts: &LocomotionParts) -> Vec<u8> {
        use crate::container::{section, write};
        let meta = Meta {
            joints: parts.joints,
            loops: u32::try_from(parts.loops.len()).unwrap_or(u32::MAX),
            feet: u32::try_from(parts.legs.len()).unwrap_or(u32::MAX),
            idle: parts.idle.unwrap_or(u32::MAX),
        };
        write(
            LOCOMOTION_MAGIC,
            &[
                section(*b"BIND", &[parts.binding]),
                section(*b"META", &[meta]),
                section(*b"LOOP", &parts.loops),
                section(*b"POSE", &parts.poses),
                section(*b"CNTC", &parts.contacts),
                section(*b"MTCH", &parts.matching),
                section(*b"LEGS", &parts.legs),
                section(*b"BEND", &parts.bends),
                section(*b"LOOK", &parts.look),
            ],
        )
    }

    /// Admit this set for `skeleton`.
    ///
    /// # Errors
    /// Refuses a set cooked for another skeleton.
    pub fn bind(&self, skeleton: &Skeleton) -> Result<(), AssetError> {
        if self.binding != skeleton.binding() || self.joints != skeleton.joints().len() {
            return Err(AssetError::Malformed("locomotion set skeleton binding"));
        }
        Ok(())
    }

    /// Skeleton binding.
    #[must_use]
    pub fn binding(&self) -> ContentHash {
        self.binding
    }

    /// Palette length.
    #[must_use]
    pub fn joint_count(&self) -> usize {
        self.joints
    }

    /// Every loop.
    #[must_use]
    pub fn loops(&self) -> &[LoopRecord] {
        bytemuck::cast_slice(&self.bytes[self.loops.clone()])
    }

    /// The idle loop's index.
    #[must_use]
    pub fn idle(&self) -> Option<usize> {
        self.idle
    }

    /// Indices of the travelling gaits, in authored order, slowest first.
    #[must_use]
    pub fn travel(&self) -> &[usize] {
        &self.travel
    }

    /// The turn on the spot to `side` (+1 left, -1 right), if the set has one.
    #[must_use]
    pub fn turn(&self, side: f32) -> Option<usize> {
        self.loops()
            .iter()
            .position(|l| l.role() == LoopRole::Turn && l.side * side > 0.0)
    }

    /// Frames of loop `index`, each a full palette of local transforms.
    #[must_use]
    pub fn frames(&self, index: usize) -> &[JointTransform] {
        let l = self.loops()[index];
        let all: &[JointTransform] = bytemuck::cast_slice(&self.bytes[self.poses.clone()]);
        let start = l.first as usize * self.joints;
        &all[start..start + l.frames as usize * self.joints]
    }

    /// Contact of `leg` in loop `index`.
    #[must_use]
    pub fn contact(&self, index: usize, leg: usize) -> Contact {
        let all: &[Contact] = bytemuck::cast_slice(&self.bytes[self.contacts.clone()]);
        all[index * self.legs().len() + leg]
    }

    /// Named feet.
    #[must_use]
    pub fn legs(&self) -> &[Leg] {
        bytemuck::cast_slice(&self.bytes[self.legs.clone()])
    }

    /// Joints that bend into a turn.
    #[must_use]
    pub fn bends(&self) -> &[Bend] {
        bytemuck::cast_slice(&self.bytes[self.bends.clone()])
    }

    /// The look chain, from the neck to the head, or none.
    #[must_use]
    pub fn look(&self) -> &[LookJoint] {
        self.look
            .clone()
            .map_or(&[], |range| bytemuck::cast_slice(&self.bytes[range]))
    }

    /// The phase of travelling gait `to` matching `phase` of travelling gait `from`, or `None`
    /// when either is not a travelling gait or they are the same.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a phase in [0, 1) indexes a table of MATCH_SAMPLES entries"
    )]
    pub fn matching_phase(&self, from: usize, to: usize, phase: f32) -> Option<f32> {
        let a = self.travel.iter().position(|&i| i == from)?;
        let b = self.travel.iter().position(|&i| i == to)?;
        if a == b {
            return None;
        }
        let n = self.travel.len();
        let pair = a * (n - 1) + if b > a { b - 1 } else { b };
        let table: &[f32] = bytemuck::cast_slice(&self.bytes[self.matching.clone()]);
        let row = &table[pair * MATCH_SAMPLES..(pair + 1) * MATCH_SAMPLES];
        let slot = (phase.rem_euclid(1.0) * MATCH_SAMPLES as f32).round() as usize % MATCH_SAMPLES;
        Some(row[slot])
    }
}
