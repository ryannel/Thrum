//! A body that falls: its limbs are round bars on joints that go as far as a person's do, with
//! muscles that let go.
//!
//! Whoever has such a body keeps a [`LimbState`] for each limb. Before a step [`give`] makes bodies
//! and joints of them, and after it [`take`] reads them back, so the step knows nothing of limbs but
//! that two of one body never touch. The bodies are named after their owner by [`limb_id`].
use thrum_core::{
    StableId,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
        normalize_turn, rotate_vector,
    },
};
use thrum_sim3d::Vector3;

use crate::{
    Body, BodyEntry, BodyError, BodyShape, BodyState, Frame, Joint, JointEntry, JointId, JointKind,
    Turn,
    body::{Stillness, decode_vector, encode_vector, vec_is_finite},
    joint::Kept,
};

/// The most limbs that a body falls with.
pub const MOST_LIMBS: usize = 16;

/// Limbs are numbered over the bits that an entity's identity leaves free.
const LIMB_SHIFT: u32 = 96;
const LIMB_BITS: u128 = 0xff << LIMB_SHIFT;
/// Joints of limbs come after the ones that an entity has itself.
const FIRST_SLOT: u8 = 64;
/// As heavy as water, in kilograms for a cubic metre.
const DENSITY: N = N::literal(1000.0);
/// How soon a muscle takes a joint where it wants it, in radians a second.
const PULLS: N = N::literal(16.0);
/// The most that a muscle has, in newton metres for each kilogram that hangs on it.
const STRENGTH: N = N::literal(5.5);
/// What a joint resists, in newton metres for each newton that it carries, so that a heap lies still.
const STIFF: N = N::literal(0.008);
/// Skin and cloth on a floor: while they slide, so that one goes down a stair, and once they hardly
/// do and the muscles are done, so that nobody creeps off what he lies on.
const FRICTION: [N; 2] = [N::literal(0.25), N::literal(1.2)];
/// How fast a limb goes that has the first and the second of these, in metres a second.
const SLIDES: [N; 2] = [N::literal(1.0), N::literal(0.3)];
/// How soon a limb loses its spin by itself, in inverse seconds.
const SPIN_DAMPING: N = N::literal(1.2);
const DAMPING: N = N::literal(0.05);

/// What a limb is, which says how far it goes and what its muscles do.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LimbKind {
    /// What the hind legs hang from. The others hang from it.
    #[default]
    Hips,
    /// The lower back.
    Belly,
    /// The ribs.
    Chest,
    /// The neck with the head.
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
    /// The kind numbered `value`.
    #[must_use]
    pub const fn numbered(value: u8) -> Option<Self> {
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

/// A limb as the body stands on its origin: a round bar, with `-Z` the way the body faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    /// What it is.
    pub kind: LimbKind,
    /// The limb it hangs from, which comes before it. The first hangs from none.
    pub above: u8,
    /// The end by which it hangs, in metres.
    pub from: Vector3,
    /// Its other end.
    pub to: Vector3,
    /// How thick it is.
    pub radius: N,
}

impl Limb {
    /// Nothing, to fill room with.
    pub const NONE: Self = Self {
        kind: LimbKind::Hips,
        above: 0,
        from: Vector3::ZERO,
        to: Vector3::ZERO,
        radius: N::ZERO,
    };

    fn middle(&self) -> Vector3 {
        (self.from + self.to) * N::literal(0.5)
    }

    /// The way from the end by which it hangs to the other.
    fn way(&self) -> Vector3 {
        let way = self.to - self.from;
        let long = way.length();
        if long > N::ZERO {
            way / long
        } else {
            Vector3::new(N::ZERO, N::ONE, N::ZERO)
        }
    }

    /// The turn of its bar, which lies along Y.
    fn turn(&self) -> Turn {
        between(Vector3::new(N::ZERO, N::ONE, N::ZERO), self.way())
    }
}

/// Where a limb is and how it moves: all that one step hands to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimbState {
    /// The middle of its bar.
    pub position: Vector3,
    /// The turn of its bar, which lies along Y.
    pub turn: Turn,
    /// Its velocity, in metres a second.
    pub linear: Vector3,
    /// Its spin about the world's axes, in radians a second.
    pub angular: Vector3,
    rides: Vector3,
    asleep: bool,
    stillness: Option<Stillness>,
    joint: Kept,
}

impl Default for LimbState {
    fn default() -> Self {
        Self {
            position: Vector3::ZERO,
            turn: Turn::IDENTITY,
            linear: Vector3::ZERO,
            angular: Vector3::ZERO,
            rides: Vector3::ZERO,
            asleep: false,
            stillness: None,
            joint: Kept::default(),
        }
    }
}

impl LimbState {
    /// Whether the last step left it at rest.
    #[must_use]
    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    /// Push it at a point of the world, in newton seconds.
    pub fn strike(&mut self, limb: &Limb, scale: N, impulse: Vector3, point: Vector3) {
        if let Ok(mut body) = self.body(limb, scale, false) {
            body.apply_impulse_at(impulse, point);
            self.read(&body.state());
        }
    }

    /// Set it moving again.
    pub fn wake(&mut self) {
        self.asleep = false;
        self.stillness = None;
    }

    /// How much it rubs, `limp` once its muscles have let go.
    fn friction(&self, limp: bool) -> N {
        let [slides, holds] = SLIDES;
        let speed = self.linear.length();
        if !limp || speed >= slides {
            return FRICTION[0];
        }
        let over = (speed - holds) / (slides - holds);
        FRICTION[1] + (FRICTION[0] - FRICTION[1]) * over.max(N::ZERO)
    }

    fn body(&self, limb: &Limb, scale: N, limp: bool) -> Result<Body, BodyError> {
        let least = N::literal(0.005);
        let half = (limb.to - limb.from).length() * scale * N::literal(0.5);
        let shape = BodyShape::Capsule {
            half_height: half.max(least),
            radius: (limb.radius * scale).max(least),
        };
        let mut body = Body::solid(shape, DENSITY, self.position, self.turn)?
            .with_damping(DAMPING, SPIN_DAMPING)?
            .with_material(self.friction(limp), N::ZERO)?;
        body.linear = self.linear;
        body.angular = self.angular;
        body.rides = self.rides;
        body.resume(self.asleep, self.stillness);
        Ok(body)
    }

    fn read(&mut self, state: &BodyState) {
        self.position = state.position;
        self.turn = state.turn;
        self.linear = state.linear;
        self.angular = state.angular;
        self.rides = state.rides;
        self.asleep = state.is_asleep();
        self.stillness = state.stillness();
    }
}

/// The identity of limb `limb` of `owner`.
#[must_use]
pub const fn limb_id(owner: StableId, limb: usize) -> StableId {
    StableId(owner.0 | (limb as u128 + 1) << LIMB_SHIFT)
}

/// The owner of a limb, or what `id` names when that is no limb.
#[must_use]
pub const fn limb_owner(id: StableId) -> StableId {
    StableId(id.0 & !LIMB_BITS)
}

/// The number of the limb that `id` names, if it names one.
#[must_use]
pub const fn limb_number(id: StableId) -> Option<usize> {
    match (id.0 & LIMB_BITS) >> LIMB_SHIFT {
        0 => None,
        limb => Some(limb as usize - 1),
    }
}

/// Whether two bodies are limbs of one.
pub(crate) fn kin(a: StableId, b: StableId) -> bool {
    limb_owner(a) == limb_owner(b) && limb_number(a).is_some() && limb_number(b).is_some()
}

/// The turn by an angle in degrees about an axis of unit length.
fn about(axis: Vector3, degrees: N) -> Turn {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let half = rotate_vector(normalize_turn(degrees / N::from_i32(720)), ahead);
    // Over half a turn round, the same turn comes out with every sign changed.
    let axis = axis * half.y;
    Turn::new(half.x, axis.x, axis.y, axis.z).unwrap_or(Turn::IDENTITY)
}

/// The shortest turn from one direction to another.
fn between(from: Vector3, to: Vector3) -> Turn {
    let across = from.cross(to);
    let near = N::ONE + from.dot(to);
    if near > N::literal(1.0e-4) {
        return Turn::new(near, across.x, across.y, across.z).unwrap_or(Turn::IDENTITY);
    }
    // Half a turn about anything square to it.
    let side = if from.x.abs() < N::literal(0.9) {
        Vector3::new(N::ONE, N::ZERO, N::ZERO)
    } else {
        Vector3::new(N::ZERO, N::ZERO, N::ONE)
    };
    let axis = from.cross(side);
    Turn::new(N::ZERO, axis.x, axis.y, axis.z).unwrap_or(Turn::IDENTITY)
}

const RIGHT: Vector3 = Vector3::new(N::ONE, N::ZERO, N::ZERO);
const AHEAD: Vector3 = Vector3::new(N::ZERO, N::ZERO, N::literal(-1.0));

fn radians(degrees: f32) -> N {
    N::literal(degrees) * N::literal(std::f32::consts::PI) / N::from_i32(180)
}

/// How far a limb goes on what it hangs from.
struct Range {
    /// Degrees that the middle of a ball's cone is ahead of how the limb stands, and to its side.
    ahead: f32,
    aside: f32,
    /// How far it leans from there, and twists.
    leans: f32,
    twists: f32,
    /// Degrees by which its muscles curl it as it falls.
    curls: f32,
}

impl LimbKind {
    const fn range(self) -> Range {
        let [ahead, aside, leans, twists, curls] = match self {
            Self::Hips => [0.0, 0.0, 180.0, 180.0, 0.0],
            Self::Belly => [12.0, 0.0, 30.0, 20.0, 14.0],
            Self::Chest => [10.0, 0.0, 26.0, 25.0, 12.0],
            Self::Head => [5.0, 0.0, 45.0, 45.0, 22.0],
            Self::UpperArm => [35.0, 40.0, 85.0, 60.0, 38.0],
            Self::Thigh => [42.0, 12.0, 62.0, 30.0, 48.0],
            Self::Forearm => [0.0, 0.0, 0.0, 0.0, 62.0],
            Self::Shin => [0.0, 0.0, 0.0, 0.0, 78.0],
        };
        Range {
            ahead,
            aside,
            leans,
            twists,
            curls,
        }
    }

    /// The way that a limb of this kind bends about the axis to the right, seen from the right: up
    /// and ahead for one that hangs down, and down and ahead for one that stands up.
    const fn bends(self) -> f32 {
        match self {
            Self::Belly | Self::Chest | Self::Head | Self::Shin => -1.0,
            _ => 1.0,
        }
    }
}

/// The frame at a limb's joint as the body stands, on what it hangs from and on itself.
fn frames(limb: &Limb) -> [Turn; 2] {
    let way = limb.way();
    if matches!(limb.kind, LimbKind::Forearm | LimbKind::Shin) {
        // The axis of an elbow or a knee lies across the way it faces and across the bone.
        let axis = RIGHT * N::literal(limb.kind.bends());
        let level = axis - way * axis.dot(way);
        let long = level.length();
        let axis = if long > N::literal(0.1) {
            level / long
        } else {
            axis
        };
        return [between(RIGHT, axis); 2];
    }
    let own = between(RIGHT, way);
    let range = limb.kind.range();
    let aside = N::literal(range.aside);
    let out = if limb.from.x < N::ZERO { aside } else { -aside };
    let ahead = about(
        RIGHT,
        N::literal(limb.kind.bends()) * N::literal(range.ahead),
    );
    let aside = about(AHEAD, out);
    let cone = aside.then(ahead);
    [own.then(cone), own]
}

fn joint(limbs: &[Limb], at: usize, owner: StableId, scale: N) -> Joint {
    let limb = &limbs[at];
    let above = &limbs[usize::from(limb.above)];
    let turns = frames(limb);
    let frame = |on: &Limb, turn: Turn| Frame {
        at: on.turn().unrotate(limb.from - on.middle()) * scale,
        turn: turn.then(on.turn().conjugate()),
    };
    let hinge = matches!(limb.kind, LimbKind::Forearm | LimbKind::Shin);
    let kind = if hinge {
        JointKind::Hinge
    } else {
        JointKind::Ball
    };
    let ids = [usize::from(limb.above), at].map(|limb| limb_id(owner, limb));
    let mut joint = Joint::new(
        kind,
        Some(ids[0]),
        ids[1],
        [frame(above, turns[0]), frame(limb, turns[1])],
    );
    joint.friction = STIFF * scale;
    if hinge {
        joint.stops = Some([radians(-4.0), radians(140.0)]);
    } else {
        let range = limb.kind.range();
        joint.lean = Some(radians(range.leans));
        joint.stops = Some([-radians(range.twists), radians(range.twists)]);
    }
    joint
}

/// The limbs of a body that stands at `at`, turned so and so many times as large, all of it going at
/// `linear`.
#[must_use]
pub fn stood(
    limbs: &[Limb],
    (at, turn, scale): (Vector3, Turn, N),
    linear: Vector3,
) -> [LimbState; MOST_LIMBS] {
    let mut states = [LimbState::default(); MOST_LIMBS];
    for (state, limb) in states.iter_mut().zip(limbs) {
        (state.position, state.turn) = stands(limb, (at, turn, scale));
        state.linear = linear;
    }
    states
}

/// Where a limb is on a body that stands at `at`, turned so and so many times as large.
#[must_use = "it moves nothing"]
pub fn stands(limb: &Limb, (at, turn, scale): (Vector3, Turn, N)) -> (Vector3, Turn) {
    (
        at + turn.rotate(limb.middle() * scale),
        limb.turn().then(turn),
    )
}

/// Make bodies and joints of a body's limbs for one step. Its muscles curl it up with `tone` of their
/// strength, and nothing at none.
///
/// # Errors
/// A limb that no step takes.
pub fn give(
    owner: StableId,
    limbs: &[Limb],
    states: &[LimbState],
    (scale, tone, tick): (N, N, N),
    (bodies, joints): (&mut Vec<BodyEntry>, &mut Vec<JointEntry>),
) -> Result<(), BodyError> {
    let first = bodies.len();
    for (at, (limb, state)) in limbs.iter().zip(states).enumerate() {
        bodies.push(BodyEntry {
            id: limb_id(owner, at),
            body: state.body(limb, scale, tone <= N::ZERO)?,
        });
        if at > 0 {
            let mut joint = joint(limbs, at, owner, scale);
            joint.resume(state.joint);
            joints.push(JointEntry {
                id: slot(owner, at),
                joint,
            });
        }
    }
    if tone > N::ZERO {
        for at in (1..limbs.len()).rev() {
            pull(owner, limbs, at, &mut bodies[first..], [tone, tick]);
        }
    }
    Ok(())
}

fn slot(owner: StableId, limb: usize) -> JointId {
    JointId {
        owner,
        slot: FIRST_SLOT + u8::try_from(limb).unwrap_or(0),
    }
}

/// Turn a limb towards where its muscles want it on what it hangs from.
fn pull(
    owner: StableId,
    limbs: &[Limb],
    at: usize,
    bodies: &mut [BodyEntry],
    [tone, tick]: [N; 2],
) {
    let limb = &limbs[at];
    let above = usize::from(limb.above);
    let range = limb.kind.range();
    // One side of the body gives way before the other, so that it falls to a side.
    let first = (owner.0 & 1 == 0) == (limb.from.x < N::ZERO);
    let curl = N::literal(if first { 1.15 } else { 0.75 });
    let curls = N::literal(limb.kind.bends()) * N::literal(range.curls) * curl;
    let curled = limb.turn().then(about(RIGHT, curls));
    let own = bodies[at].body.state();
    let on = bodies[above].body.state();
    let wanted = curled.then(limbs[above].turn().conjugate()).then(on.turn);
    let off = own.turn.conjugate().then(wanted);
    let sign = if off.w < N::ZERO {
        N::literal(-2.0)
    } else {
        N::from_i32(2)
    };
    let off = Vector3::new(off.x, off.y, off.z) * sign;
    let spin = own.angular - on.angular;
    // As stiff as it is soon there whatever hangs on it, and solved for the end of the tick.
    let (rate, damping) = (PULLS * PULLS, N::from_i32(2) * PULLS);
    let wants = (off * rate - spin * damping) / (N::ONE + (damping + rate * tick) * tick);
    let size = wants.length();
    if size <= N::literal(1.0e-3) {
        return;
    }
    let axis = wants / size;
    let gives = |body: &BodyState| axis.dot(body.apply_inverse_inertia(axis));
    let turns = gives(&own) + gives(&on);
    if turns <= N::ZERO {
        return;
    }
    let mass: N = hanging(limbs, at).fold(N::ZERO, |mass, limb| {
        mass + bodies[limb].body.state().mass()
    });
    let most = STRENGTH * mass * tone;
    let torque = axis * (size / turns).min(most);
    bodies[at].body.apply_torque(torque);
    bodies[above].body.apply_torque(-torque);
}

/// A limb and every one that hangs from it.
fn hanging(limbs: &[Limb], top: usize) -> impl Iterator<Item = usize> + '_ {
    (top..limbs.len()).filter(move |&limb| {
        let mut here = limb;
        while here > top {
            here = usize::from(limbs[here].above);
        }
        here == top
    })
}

/// Read a body's limbs back from the bodies and joints that [`give`] put at the ends of these lists.
pub fn take(
    owner: StableId,
    states: &mut [LimbState],
    bodies: &[BodyEntry],
    joints: &[JointEntry],
) {
    for (at, state) in states.iter_mut().enumerate() {
        debug_assert_eq!(bodies[at].id, limb_id(owner, at));
        state.read(&bodies[at].body.state());
        if at > 0 {
            debug_assert_eq!(joints[at - 1].id, slot(owner, at));
            state.joint = joints[at - 1].joint.kept();
        }
    }
}

const RIDES: u8 = 1;
const ASLEEP: u8 = 2;
const STILL: u8 = 4;

impl StateEncode for LimbState {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.position, digest);
        self.turn.encode(digest);
        encode_vector(self.linear, digest);
        encode_vector(self.angular, digest);
        let marks = (u8::from(self.rides != Vector3::ZERO) * RIDES)
            | (u8::from(self.asleep) * ASLEEP)
            | (u8::from(self.stillness.is_some()) * STILL);
        marks.encode(digest);
        if marks & RIDES != 0 {
            encode_vector(self.rides, digest);
        }
        if let Some(still) = &self.stillness {
            still.seconds.encode(digest);
            encode_vector(still.centre, digest);
            still.turn.encode(digest);
        }
        self.joint.encode(digest);
    }

    fn is_finite(&self) -> bool {
        [self.position, self.linear, self.angular, self.rides]
            .into_iter()
            .all(vec_is_finite)
            && self.turn.is_unit()
    }
}

impl StateDecode for LimbState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut state = Self {
            position: decode_vector(reader)?,
            turn: Turn::decode(reader)?,
            linear: decode_vector(reader)?,
            angular: decode_vector(reader)?,
            ..Self::default()
        };
        let marks = u8::decode(reader)?;
        if marks & !(RIDES | ASLEEP | STILL) != 0 {
            return Err(StateDecodeError::Invalid);
        }
        if marks & RIDES != 0 {
            state.rides = decode_vector(reader)?;
        }
        state.asleep = marks & ASLEEP != 0;
        if marks & STILL != 0 {
            state.stillness = Some(Stillness {
                seconds: N::decode(reader)?,
                centre: decode_vector(reader)?,
                turn: Turn::decode(reader)?,
            });
        }
        state.joint = Kept::decode(reader)?;
        if state.is_finite() {
            Ok(state)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}
