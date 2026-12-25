//! The cooked locomotion set: one skeleton's idle, travelling gaits and turns on the spot, with
//! what the cooker derived from each loop, and the legs, bending joints and look chain its body
//! names. A rig's set may also hold further sets of gaits, each under a named stance, and clips
//! mapped to named activities, played as a loop or once (ANIMATION mechanism 8).
use std::ops::Range;

use bytemuck::{Pod, Zeroable};

use super::{JointTransform, MAX_JOINTS, Skeleton};
use crate::container::Container;
use crate::{AssetError, ContentHash, ProductBytes};

/// Container magic for a locomotion set.
pub const LOCOMOTION_MAGIC: [u8; 8] = *b"THLOC001";
/// Samples of a gait's cycle in each matching-phase table.
pub const MATCH_SAMPLES: usize = 64;
/// One RGBA32Float texture, four texels per joint and one row per authored frame.
/// The portable 8192-row limit bounds a full 256-joint texture to 128 MiB.
pub const MAX_POSE_ROWS: usize = 8192;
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
/// A stored loop index that names no loop.
pub const NO_LOOP: u32 = u32::MAX;

/// What a loop of the set is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopRole {
    /// Played by committed game time while the body stands.
    Idle,
    /// Advanced by achieved distance over its stride.
    Travel,
    /// Advanced by achieved heading over its turn angle.
    Turn,
    /// An activity's clip, played as a loop by committed game time from the tick it started.
    Activity,
    /// An activity's clip played once by committed game time from the tick it started: its last
    /// frame is its end, and it does not wrap.
    Once,
    /// Advanced by achieved distance over its stride, while the body goes backwards.
    Back,
    /// Advanced by achieved height over what one cycle climbs, backwards on the way down.
    Climb,
}

impl LoopRole {
    /// Whether this is a gait, forwards or backwards.
    #[must_use]
    pub fn goes(self) -> bool {
        matches!(self, Self::Travel | Self::Back)
    }

    /// Whether this is an activity's clip, played as a loop or once, or climbed by.
    #[must_use]
    pub fn is_activity(self) -> bool {
        matches!(self, Self::Activity | Self::Once | Self::Climb)
    }
}

/// One loop of the set and what the cooker found in it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LoopRecord {
    /// Name as authored, zero padded.
    pub name: [u8; NAME_BYTES],
    /// 0 idle, 1 travelling gait, 2 turn on the spot, 3 an activity's clip played as a loop, 4
    /// an activity's clip played once, 5 a gait that goes backwards, 6 an activity's clip that
    /// climbs.
    pub role: u32,
    /// Evenly spaced frames in the cycle. The cycle wraps from the last to the first.
    pub frames: u32,
    /// First frame's index into the set's pose records, in frames.
    pub first: u32,
    /// Cycle duration in seconds, at the gait's own speed.
    pub duration: f32,
    /// Ground covered in one cycle (travel and back), heading covered in one cycle in radians (turn),
    /// or height (climb).
    pub cover: f32,
    /// Turn side: +1 left (positive yaw about up), -1 right. A gait that goes backwards by playing
    /// its frames from the last to the first has -1. Zero otherwise.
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
            3 => LoopRole::Activity,
            4 => LoopRole::Once,
            5 => LoopRole::Back,
            6 => LoopRole::Climb,
            _ => LoopRole::Idle,
        }
    }

    /// The authored name.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }

    /// Whether the cycle runs through its frames from the last to the first.
    #[must_use]
    pub fn reversed(&self) -> bool {
        self.role() == LoopRole::Back && self.side < 0.0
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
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
    /// Fraction of full extension the solver allows before the knee is straight.
    pub const STRAIGHT_SHARE: f32 = 0.999;

    /// The two solved lengths and their safe target interval, in model space.
    /// A third segment rides with the lower bone, but must also work beside its neighbour.
    #[must_use]
    pub fn solve_lengths(&self, model: &[glam::Mat4]) -> Option<(f32, f32, Range<f32>)> {
        fn interval(a: f32, b: f32) -> Option<Range<f32>> {
            // Reserve ten micrometres at the folded end, including for equal lengths.
            const FLOOR: f32 = 1e-5;
            let near = (a - b).abs() * 1.001 + FLOOR;
            let far = (a + b) * Leg::STRAIGHT_SHARE;
            (a >= FLOOR && b >= FLOOR && near < far && far.is_finite()).then_some(near..far)
        }
        let position = |i: u32| model.get(i as usize).map(|m| m.w_axis.truncate());
        let [top, knee, third, fourth] = self.joints;
        let (a, b, c) = (position(top)?, position(knee)?, position(third)?);
        let upper = a.distance(b);
        let lower = match self.segments {
            2 => b.distance(c),
            3 => {
                let d = position(fourth)?;
                let middle = b.distance(c);
                interval(upper, middle)?;
                interval(middle, c.distance(d))?;
                b.distance(d)
            }
            _ => return None,
        };
        Some((upper, lower, interval(upper, lower)?))
    }

    /// First leg that does not follow the skeleton or cannot solve at rest.
    #[must_use]
    pub fn invalid_at_rest<'a>(legs: &'a [Self], joints: &[super::Joint]) -> Option<&'a Self> {
        if legs.is_empty() {
            return None;
        }
        let mut model = Vec::with_capacity(joints.len());
        for joint in joints {
            let parent = model
                .get(joint.parent as usize)
                .copied()
                .unwrap_or(glam::Mat4::IDENTITY);
            model.push(parent * joint.rest.matrix());
        }
        legs.iter().find(|leg| {
            leg.solve_lengths(&model).is_none()
                || leg
                    .chain()
                    .windows(2)
                    .any(|pair| joints[pair[1] as usize].parent != pair[0])
        })
    }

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

/// The two points a foot stands on, each in the space of the joint that carries it. A hoof has one
/// point twice.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Sole {
    /// The heel, in the foot joint's space.
    pub heel: [f32; 3],
    /// The ball of the foot, or the front of one without toes, in the space of `toe_joint`.
    pub ball: [f32; 3],
    /// Palette index of the joint that carries the ball: the toes', or the foot's own.
    pub toe_joint: u32,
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

/// A place on the body that carries a thing: a hand, the head or a joint its maker named.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SocketRecord {
    /// Name as a game's catalog has it, zero padded.
    pub name: [u8; NAME_BYTES],
    /// Palette index of the joint that carries it.
    pub joint: u32,
    /// Where it is in that joint's space.
    pub at: [f32; 3],
    /// How it is turned there.
    pub turn: [f32; 4],
    /// Where it is while the body stands, from the ground under it: `-z` the way the body faces.
    pub stands: [f32; 3],
    /// How it is turned while the body stands.
    pub stands_turn: [f32; 4],
}

impl SocketRecord {
    /// The authored name.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }
}

/// An arm: the upper arm, the forearm and the hand, and the joint that all of it hangs from.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct Arm {
    /// Palette indices of the upper arm, the forearm and the hand.
    pub joints: [u32; 3],
    /// The highest joint that carries this arm and nothing else, such as a collar bone.
    pub from: u32,
    /// 0 for the left arm and 1 for the right.
    pub side: u32,
}

/// What a limb of a body that falls is.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimbKind {
    /// What the hind legs hang from.
    Hips,
    /// Between the hips and the chest.
    Belly,
    /// What the arms or the front legs hang from.
    Chest,
    /// The neck and the head.
    Head,
    /// The upper bone of an arm.
    UpperArm,
    /// The forearm with its hand.
    Forearm,
    /// The upper bone of a leg.
    Thigh,
    /// The lower bone of a leg with its foot.
    Shin,
}

impl LimbKind {
    /// The kind stored as `value`.
    #[must_use]
    pub const fn stored(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::Hips,
            1 => Self::Belly,
            2 => Self::Chest,
            3 => Self::Head,
            4 => Self::UpperArm,
            5 => Self::Forearm,
            6 => Self::Thigh,
            7 => Self::Shin,
            _ => return None,
        })
    }
}

/// A limb that is a rigid body while the whole falls: a round bar between two points, as the body
/// stands, `-z` the way it faces.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LimbRecord {
    /// Palette index of the joint that it carries.
    pub joint: u32,
    /// Its [`LimbKind`].
    pub kind: u32,
    /// The limb it hangs from, which comes before it. The first hangs from none and says 0.
    pub above: u32,
    /// The end by which it hangs.
    pub from: [f32; 3],
    /// Its other end.
    pub to: [f32; 3],
    /// How thick it is.
    pub radius: f32,
}

/// The most limbs a body falls with.
pub const MAX_LIMBS: usize = 16;

/// Where one loop belongs in a rig: the locomotion set it is a gait of, and for a clip played
/// once, the clip that follows it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct LoopLink {
    /// The locomotion set: 0 the default, `n` the set of the `n`th stance. Zero for an
    /// activity's clip, which belongs to no set.
    pub set: u32,
    /// The loop that follows this clip played once, or [`NO_LOOP`].
    pub then: u32,
}

impl Default for LoopLink {
    fn default() -> Self {
        Self {
            set: 0,
            then: NO_LOOP,
        }
    }
}

/// A named stance and the idle of its locomotion set. Its set's gaits and turns are the loops
/// whose [`LoopLink::set`] names it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct StanceRecord {
    /// Name as authored, zero padded.
    pub name: [u8; NAME_BYTES],
    /// The set's idle loop, or [`NO_LOOP`].
    pub idle: u32,
}

impl StanceRecord {
    /// The authored name.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }
}

/// A named activity and the loop of the clip it plays.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ActivityRecord {
    /// Name as authored, zero padded.
    pub name: [u8; NAME_BYTES],
    /// The activity's clip: a loop whose role is [`LoopRole::Activity`] or [`LoopRole::Once`].
    pub clip: u32,
}

impl ActivityRecord {
    /// The authored name.
    #[must_use]
    pub fn name(&self) -> &str {
        name(&self.name)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Meta {
    joints: u32,
    loops: u32,
    feet: u32,
    idle: u32,
}

pub(super) fn name(bytes: &[u8; NAME_BYTES]) -> &str {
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
    /// Model times inverse bind in frame order, empty for CPU-only sets.
    pub matrices: Vec<[[f32; 4]; 4]>,
    /// For each loop, one contact for each leg in leg order.
    pub contacts: Vec<Contact>,
    /// For each ordered pair of travelling gaits of every set (in loop order, skipping equal
    /// pairs), the matching phase of the second for [`MATCH_SAMPLES`] evenly spaced phases of the
    /// first.
    pub matching: Vec<f32>,
    /// Named feet.
    pub legs: Vec<Leg>,
    /// Joints that bend into a turn.
    pub bends: Vec<Bend>,
    /// The look chain, a parent-to-child run from the neck to the head. Empty when the skeleton
    /// names none.
    pub look: Vec<LookJoint>,
    /// One link for each loop, or none when every loop is a gait of the default set.
    pub links: Vec<LoopLink>,
    /// The named stances, the `n`th naming set `n`.
    pub stances: Vec<StanceRecord>,
    /// The named activities.
    pub activities: Vec<ActivityRecord>,
    /// The way the body faces and its gaits travel, level and of unit length. Without one it is
    /// joint 0's rest turn of `+X`.
    pub forward: Option<[f32; 3]>,
    /// The points each leg's foot stands on, in leg order, or none when a foot is its joint.
    pub soles: Vec<Sole>,
    /// The joints that keep the chest facing ahead while the hips turn under it, from the lowest.
    pub torso: Vec<u32>,
    /// The places that carry things.
    pub sockets: Vec<SocketRecord>,
    /// The arms, the left one first.
    pub arms: Vec<Arm>,
    /// The limbs it falls with.
    pub limbs: Vec<LimbRecord>,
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
    texture: Option<Range<usize>>,
    contacts: Range<usize>,
    matching: Range<usize>,
    legs: Range<usize>,
    bends: Range<usize>,
    look: Option<Range<usize>>,
    links: Vec<LoopLink>,
    stances: Option<Range<usize>>,
    activities: Option<Range<usize>>,
    forward: Option<[f32; 3]>,
    soles: Vec<Sole>,
    torso: Vec<u32>,
    sockets: Vec<SocketRecord>,
    arms: Vec<Arm>,
    limbs: Vec<LimbRecord>,
    /// Each set's idle and travelling gaits, slowest first; the default set first.
    sets: Vec<SetLoops>,
    /// Every gait of every set, forwards and backwards, in loop order: the matching table's order.
    travel: Vec<usize>,
}

#[derive(Debug, Default)]
struct SetLoops {
    idle: Option<usize>,
    travel: Vec<usize>,
    back: Vec<usize>,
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
        let links = c.slice_or_empty::<LoopLink>(*b"LINK")?;
        let stances = c.slice_or_empty::<StanceRecord>(*b"STAN")?;
        let activities = c.slice_or_empty::<ActivityRecord>(*b"ACTV")?;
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
                || (!matches!(
                    l.role(),
                    LoopRole::Idle | LoopRole::Activity | LoopRole::Once
                ) && l.cover <= 0.0)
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
        let links: Vec<LoopLink> = if links.is_empty() {
            vec![LoopLink::default(); loops.len()]
        } else {
            links.to_vec()
        };
        let sets = Self::check_rig(meta.idle, loops, &links, stances, activities)?;
        let travel: Vec<usize> = loops
            .iter()
            .enumerate()
            .filter(|(_, l)| l.role().goes())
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
        let forward = c.slice_or_empty::<[f32; 3]>(*b"FRWD")?.first().copied();
        if forward.is_some_and(|[x, y, z]| y != 0.0 || !(0.999..=1.001).contains(&x.hypot(z))) {
            return Err(bad("locomotion forward"));
        }
        let soles = c.slice_or_empty::<Sole>(*b"SOLE")?.to_vec();
        let torso = c.slice_or_empty::<u32>(*b"TRSO")?.to_vec();
        let finite = |point: &[f32; 3]| point.iter().all(|axis| axis.is_finite());
        if !(soles.is_empty() || soles.len() == legs.len())
            || soles.iter().any(|sole| {
                sole.toe_joint as usize >= joints || !finite(&sole.heel) || !finite(&sole.ball)
            })
        {
            return Err(bad("locomotion soles"));
        }
        if torso.len() > joints || torso.iter().any(|&joint| joint as usize >= joints) {
            return Err(bad("locomotion torso"));
        }
        let sockets = c.slice_or_empty::<SocketRecord>(*b"SOCK")?.to_vec();
        let arms = c.slice_or_empty::<Arm>(*b"ARMS")?.to_vec();
        let limbs = c.slice_or_empty::<LimbRecord>(*b"LIMB")?.to_vec();
        check_body(joints, &sockets, &arms, &limbs)?;
        let texture = c
            .range_or_empty::<[[f32; 4]; 4]>(*b"PTEX")?
            .filter(|r| !r.is_empty());
        if texture.is_some() {
            let matrices = c.slice::<[[f32; 4]; 4]>(*b"PTEX")?;
            if matrices.len() != poses.len()
                || matrices.len() % joints != 0
                || matrices.len() / joints > MAX_POSE_ROWS
                || matrices.iter().flatten().flatten().any(|v| !v.is_finite())
            {
                return Err(bad("locomotion pose texture"));
            }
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
        let stances = c.range_or_empty::<StanceRecord>(*b"STAN")?;
        let activities = c.range_or_empty::<ActivityRecord>(*b"ACTV")?;
        Ok(Self {
            bytes,
            binding,
            joints,
            idle: (meta.idle != u32::MAX).then_some(meta.idle as usize),
            loops,
            poses,
            texture,
            contacts,
            matching,
            legs,
            bends,
            look,
            links,
            stances,
            activities,
            forward,
            soles,
            torso,
            sockets,
            arms,
            limbs,
            sets,
            travel,
        })
    }

    /// Check the rig's links, stances and activities against its loops, and list each set's
    /// idle and travelling gaits.
    fn check_rig(
        idle: u32,
        loops: &[LoopRecord],
        links: &[LoopLink],
        stances: &[StanceRecord],
        activities: &[ActivityRecord],
    ) -> Result<Vec<SetLoops>, AssetError> {
        let bad = AssetError::Malformed;
        if links.len() != loops.len() {
            return Err(bad("locomotion links"));
        }
        let mut sets: Vec<SetLoops> = (0..=stances.len()).map(|_| SetLoops::default()).collect();
        sets[0].idle = (idle != NO_LOOP).then_some(idle as usize);
        for (i, (l, link)) in loops.iter().zip(links).enumerate() {
            let set = sets
                .get_mut(link.set as usize)
                .ok_or(bad("locomotion link set"))?;
            if l.role().is_activity() && link.set != 0 {
                return Err(bad("locomotion link set"));
            }
            if link.then != NO_LOOP
                && (l.role() != LoopRole::Once
                    || loops
                        .get(link.then as usize)
                        .is_none_or(|t| !t.role().is_activity()))
            {
                return Err(bad("locomotion following clip"));
            }
            match l.role() {
                LoopRole::Travel => set.travel.push(i),
                LoopRole::Back => set.back.push(i),
                _ => {}
            }
        }
        for (n, stance) in stances.iter().enumerate() {
            if stance.idle != NO_LOOP {
                let index = stance.idle as usize;
                if loops.get(index).is_none_or(|l| l.role() != LoopRole::Idle)
                    || links[index].set as usize != n + 1
                {
                    return Err(bad("locomotion stance idle"));
                }
                sets[n + 1].idle = Some(index);
            }
        }
        if sets[0].idle.is_some_and(|i| links[i].set != 0) {
            return Err(bad("locomotion idle"));
        }
        if activities.iter().any(|a| {
            loops
                .get(a.clip as usize)
                .is_none_or(|l| !l.role().is_activity())
        }) {
            return Err(bad("locomotion activity clip"));
        }
        let mut names = std::collections::HashSet::new();
        if !stances.iter().all(|s| names.insert(s.name)) {
            return Err(bad("locomotion stance named twice"));
        }
        names.clear();
        if !activities.iter().all(|a| names.insert(a.name)) {
            return Err(bad("locomotion activity named twice"));
        }
        Ok(sets)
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
        let mut sections = vec![
            section(*b"BIND", &[parts.binding]),
            section(*b"META", &[meta]),
            section(*b"LOOP", &parts.loops),
            section(*b"POSE", &parts.poses),
            section(*b"CNTC", &parts.contacts),
            section(*b"MTCH", &parts.matching),
            section(*b"LEGS", &parts.legs),
            section(*b"BEND", &parts.bends),
            section(*b"LOOK", &parts.look),
            section(*b"LINK", &parts.links),
            section(*b"STAN", &parts.stances),
            section(*b"ACTV", &parts.activities),
            section(*b"PTEX", &parts.matrices),
        ];
        if !parts.soles.is_empty() {
            sections.push(section(*b"SOLE", &parts.soles));
            sections.push(section(*b"TRSO", &parts.torso));
        }
        if !parts.sockets.is_empty() {
            sections.push(section(*b"SOCK", &parts.sockets));
        }
        if !parts.arms.is_empty() {
            sections.push(section(*b"ARMS", &parts.arms));
        }
        if !parts.limbs.is_empty() {
            sections.push(section(*b"LIMB", &parts.limbs));
        }
        if let Some(forward) = &parts.forward {
            sections.push(section(*b"FRWD", std::slice::from_ref(forward)));
        }
        write(LOCOMOTION_MAGIC, &sections)
    }

    /// The way the body faces and its gaits travel, if the set says.
    #[must_use]
    pub fn forward(&self) -> Option<[f32; 3]> {
        self.forward
    }

    /// The points each leg's foot stands on, in leg order. Empty for a set whose feet are their
    /// joints alone.
    #[must_use]
    pub fn soles(&self) -> &[Sole] {
        &self.soles
    }

    /// The joints that keep the chest facing ahead while the hips turn under it, from the lowest.
    #[must_use]
    pub fn torso(&self) -> &[u32] {
        &self.torso
    }

    /// The places that carry things.
    #[must_use]
    pub fn sockets(&self) -> &[SocketRecord] {
        &self.sockets
    }

    /// The arms, the left one first. Empty for a body without two.
    #[must_use]
    pub fn arms(&self) -> &[Arm] {
        &self.arms
    }

    /// The limbs it falls with, each after the one it hangs from.
    #[must_use]
    pub fn limbs(&self) -> &[LimbRecord] {
        &self.limbs
    }

    /// Skin matrices in row order. Each loop starts at its first frame and wraps
    /// inside its own rows. Older sets have no baked texture.
    #[must_use]
    pub fn pose_texture(&self) -> Option<&[[[f32; 4]; 4]]> {
        self.texture
            .clone()
            .map(|range| bytemuck::cast_slice(&self.bytes[range]))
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

    /// The product itself.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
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

    /// Indices of the default set's travelling gaits, slowest first.
    #[must_use]
    pub fn travel(&self) -> &[usize] {
        &self.sets[0].travel
    }

    /// The turn on the spot to `side` (+1 left, -1 right) of the default set, if it has one.
    #[must_use]
    pub fn turn(&self, side: f32) -> Option<usize> {
        self.turn_in(0, side)
    }

    /// How many locomotion sets the rig has: the default and one for each stance.
    #[must_use]
    pub fn set_count(&self) -> usize {
        self.sets.len()
    }

    /// The idle of set `set`, if it has one.
    #[must_use]
    pub fn idle_in(&self, set: usize) -> Option<usize> {
        self.sets.get(set).and_then(|s| s.idle)
    }

    /// Indices of set `set`'s travelling gaits, slowest first.
    #[must_use]
    pub fn travel_in(&self, set: usize) -> &[usize] {
        self.sets.get(set).map_or(&[], |s| &s.travel)
    }

    /// Indices of set `set`'s gaits that go backwards, slowest first.
    #[must_use]
    pub fn back_in(&self, set: usize) -> &[usize] {
        self.sets.get(set).map_or(&[], |s| &s.back)
    }

    /// Set `set`'s turn on the spot to `side` (+1 left, -1 right), if it has one.
    #[must_use]
    pub fn turn_in(&self, set: usize, side: f32) -> Option<usize> {
        self.loops().iter().zip(&self.links).position(|(l, link)| {
            l.role() == LoopRole::Turn && link.set as usize == set && l.side * side > 0.0
        })
    }

    /// The set loop `index` is a gait of: 0 for the default set and for an activity's clip.
    #[must_use]
    pub fn set_of(&self, index: usize) -> usize {
        self.links.get(index).map_or(0, |l| l.set as usize)
    }

    /// The clip that follows loop `index`, played once, when it ends, if any.
    #[must_use]
    pub fn follows(&self, index: usize) -> Option<usize> {
        self.links
            .get(index)
            .and_then(|l| (l.then != NO_LOOP).then_some(l.then as usize))
    }

    /// The named stances; the `n`th names set `n + 1`.
    #[must_use]
    pub fn stances(&self) -> &[StanceRecord] {
        self.stances
            .clone()
            .map_or(&[], |range| bytemuck::cast_slice(&self.bytes[range]))
    }

    /// The set of the stance named `name`, if the rig names it.
    #[must_use]
    pub fn stance(&self, name: &str) -> Option<usize> {
        self.stances()
            .iter()
            .position(|s| s.name() == name)
            .map(|n| n + 1)
    }

    /// The named activities.
    #[must_use]
    pub fn activities(&self) -> &[ActivityRecord] {
        self.activities
            .clone()
            .map_or(&[], |range| bytemuck::cast_slice(&self.bytes[range]))
    }

    /// The activity named `name`, if the rig names it.
    #[must_use]
    pub fn activity(&self, name: &str) -> Option<usize> {
        self.activities().iter().position(|a| a.name() == name)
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

    /// The phase of travelling gait `to` matching `phase` of travelling gait `from`, of the same
    /// set or another, or `None` when either is not a travelling gait or they are the same.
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

/// Check the places, arms and limbs of a body of `joints` joints.
fn check_body(
    joints: usize,
    sockets: &[SocketRecord],
    arms: &[Arm],
    limbs: &[LimbRecord],
) -> Result<(), AssetError> {
    let bad = AssetError::Malformed;
    let known = |joint: u32| (joint as usize) < joints;
    let point = |point: &[f32; 3]| point.iter().all(|axis| axis.is_finite());
    let unit = |turn: &[f32; 4]| glam::Quat::from_array(*turn).is_normalized();
    if !sockets.iter().all(|socket| {
        known(socket.joint)
            && point(&socket.at)
            && point(&socket.stands)
            && unit(&socket.turn)
            && unit(&socket.stands_turn)
    }) {
        return Err(bad("locomotion sockets"));
    }
    if arms.len() > 2
        || !arms.iter().all(|arm| {
            arm.side < 2 && known(arm.from) && arm.joints.iter().all(|&joint| known(joint))
        })
    {
        return Err(bad("locomotion arms"));
    }
    let hangs = |(index, limb): (usize, &LimbRecord)| {
        known(limb.joint)
            && LimbKind::stored(limb.kind).is_some()
            && (limb.above as usize) < index.max(1)
            && point(&limb.from)
            && point(&limb.to)
            && limb.radius.is_finite()
            && limb.radius > 0.0
    };
    if limbs.len() > MAX_LIMBS || !limbs.iter().enumerate().all(hangs) {
        return Err(bad("locomotion limbs"));
    }
    Ok(())
}
