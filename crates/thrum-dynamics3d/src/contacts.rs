//! Retained contact manifolds, active sensor overlaps and partner-grouped contact events.
use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
};
use thrum_sim3d::Vector3;

use crate::{
    Body, BodyEntry, BodyKind, Car, CarEntry, Joint, JointEntry, JointId,
    body::{decode_vector, encode_vector, vec_is_finite},
};

/// One contact point a manifold keeps between ticks: which features touch and the impulses
/// the solver left on it, which warm-start the next tick's solve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactPoint {
    /// Feature identity matching the point across ticks.
    pub feature: u32,
    /// The point in the axes of the dynamic body it presses, `a` if both are, from its centre
    /// of mass. It matches the point when the features swap, as they do on equal faces.
    pub anchor: Vector3,
    /// Accumulated normal impulse carried into the next tick.
    pub normal_impulse: N,
    /// Accumulated tangent impulses along the pair's two tangent axes.
    pub tangent_impulse: [N; 2],
}

/// The interacting partner of body `a` in a partner-level contact or sensor event.
///
/// Canonical order places [`Self::Body`] (ordered by `StableId`) before [`Self::LevelPiece`]
/// (ordered by `u64` piece identity).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ContactPartner {
    /// Another body (`a < b`).
    Body(StableId),
    /// One `FixedLevel` piece, identified by its `u64` piece identity.
    LevelPiece(u64),
}

/// The second sub-shape in a [`ContactKey`].
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ContactTarget {
    /// Part `part_a` of body `a` against part `part_b` of body `b` (`a < b`).
    BodyPart {
        /// Greater body identity.
        b: StableId,
        /// Part identity on body `a`.
        part_a: u32,
        /// Part identity on body `b`.
        part_b: u32,
    },
    /// Part `part` of body `a` against primitive `primitive` of `FixedLevel` piece `piece`.
    LevelPrimitive {
        /// `FixedLevel` piece identity.
        piece: u64,
        /// Part identity on body `a`.
        part: u32,
        /// Primitive identity within the piece (`u32::MAX` for a solid box).
        primitive: u32,
    },
}

/// Canonical sub-shape key for a contact manifold in [`Contacts`].
///
/// Ordered by `(a, partner, sub-shape)` so all entries for one partner are contiguous and
/// canonical regardless of body or part insertion order.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ContactKey {
    /// Primary body identity (lesser `StableId` for body-body pairs).
    pub a: StableId,
    /// Sub-shape target on the partner.
    pub target: ContactTarget,
}

impl ContactKey {
    /// Key for a body-part vs body-part pair (`a < b`).
    #[must_use]
    pub const fn body_part(a: StableId, part_a: u32, b: StableId, part_b: u32) -> Self {
        Self {
            a,
            target: ContactTarget::BodyPart { b, part_a, part_b },
        }
    }

    /// Key for a body-part vs `FixedLevel` primitive pair.
    #[must_use]
    pub const fn level_primitive(a: StableId, part: u32, piece: u64, primitive: u32) -> Self {
        Self {
            a,
            target: ContactTarget::LevelPrimitive {
                piece,
                part,
                primitive,
            },
        }
    }

    /// The partner-level `(a, partner)` identity that owns this sub-shape entry.
    #[must_use]
    pub const fn partner(self) -> (StableId, ContactPartner) {
        let partner = match self.target {
            ContactTarget::BodyPart { b, .. } => ContactPartner::Body(b),
            ContactTarget::LevelPrimitive { piece, .. } => ContactPartner::LevelPiece(piece),
        };
        (self.a, partner)
    }
}

/// One retained part-part or part-primitive contact manifold in [`Contacts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEntry {
    /// Canonical sub-shape key.
    pub key: ContactKey,
    /// Whether this sub-shape entry touched in the tick that left it.
    pub touching: bool,
    /// Total solved normal impulse for this sub-shape entry in the last tick.
    pub solved_impulse: N,
    /// Number of active contact points, up to four.
    pub count: u8,
    /// Active points occupy `..usize::from(self.count)`.
    pub points: [ContactPoint; 4],
}

impl ContactEntry {
    /// Whether this sub-shape entry touched in the last step.
    #[must_use]
    pub fn touching(&self) -> bool {
        self.touching
    }

    /// The active contact points for this entry.
    #[must_use]
    pub fn kept(&self) -> &[ContactPoint] {
        &self.points[..usize::from(self.count)]
    }
}

/// Where one thing pressed another in the last step, for tools that draw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// The body with the lesser identity.
    pub a: StableId,
    /// What it met.
    pub partner: ContactPartner,
    /// The place, in the world.
    pub point: Vector3,
    /// The way from `a` to its partner.
    pub normal: Vector3,
    /// How hard they pressed each other there over the tick, in newtons.
    pub load: N,
}

/// Active exact-overlap sensor pair `(a, b)` with `a < b`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SensorOverlap {
    /// Lesser body identity.
    pub a: StableId,
    /// Greater body identity.
    pub b: StableId,
}

/// What happened to an interacting partner pair in a tick.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ContactEventKind {
    /// The pair began touching (or overlapping for a sensor).
    Begin,
    /// A non-sensor pair's summed solved normal impulse exceeded `report_threshold`.
    Pressed,
    /// The pair stopped touching/overlapping, or an endpoint was removed.
    End,
}

/// One partner-level contact or sensor event emitted by a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEvent {
    /// Deterministic identity derived from `(tick, a, partner, kind)`.
    pub id: u64,
    /// What happened.
    pub kind: ContactEventKind,
    /// Whether this event came from a sensor overlap.
    pub sensor: bool,
    /// Primary body identity (lesser `StableId` for body-body pairs).
    pub a: StableId,
    /// Interacting partner: another body (`a < b`) or a `FixedLevel` piece.
    pub partner: ContactPartner,
    /// Representative world contact point (zero on `End` and sensor events).
    pub point: Vector3,
    /// Unit normal from `a` toward `partner` (zero on `End` and sensor events).
    pub normal: Vector3,
    /// Non-negative approach speed along `normal` (zero on `End` and sensor events).
    pub speed: N,
    /// Summed solved normal impulse across all touching entries of the pair (zero on `End` and sensor events).
    pub impulse: N,
}

/// Deterministic event identity derived from `(tick, a, partner, kind)`.
#[must_use]
pub fn event_id(tick: u64, a: StableId, partner: ContactPartner, kind: ContactEventKind) -> u64 {
    let mut digest = Digest::default();
    tick.encode(&mut digest);
    a.0.encode(&mut digest);
    match partner {
        ContactPartner::Body(b) => {
            0_u8.encode(&mut digest);
            b.0.encode(&mut digest);
        }
        ContactPartner::LevelPiece(piece) => {
            1_u8.encode(&mut digest);
            piece.encode(&mut digest);
        }
    }
    let kind_tag: u8 = match kind {
        ContactEventKind::Begin => 0,
        ContactEventKind::Pressed => 1,
        ContactEventKind::End => 2,
    };
    kind_tag.encode(&mut digest);
    digest.finish()
}

/// Every retained contact manifold and active sensor overlap, in canonical identity order, and
/// what the last step left at rest.
///
/// This is world state: the next tick's warm-starts, event transitions and sleepers depend on it.
/// Keep it in the game's authority resources so the world digest, the undo journal and a
/// baseline cover it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contacts {
    pub(crate) entries: Vec<ContactEntry>,
    pub(crate) sensors: Vec<SensorOverlap>,
    /// Each sleeping, static and kinematic body as the last step left it, in identity order. A
    /// body that differs from its entry here, or has none, was changed, replaced or put in since.
    pub(crate) left: Vec<BodyEntry>,
    /// What the sleeping bodies settled in. None while nothing sleeps.
    pub(crate) surroundings: Option<Surroundings>,
    /// Each joint that holds no moving body, as the last step left it, in identity order. A joint
    /// that differs from its entry here, or has none, wakes the bodies that it holds.
    pub(crate) joints: Vec<JointEntry>,
    /// Each car that sleeps, as the last step left it, in identity order. A car that differs from
    /// its entry here, or has none, wakes.
    pub(crate) cars: Vec<CarEntry>,
}

/// The gravity and fixed level a step ran under. A sleeping body wakes when they change.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Surroundings {
    pub(crate) gravity: Vector3,
    pub(crate) friction: N,
    pub(crate) restitution: N,
    pub(crate) layers: u64,
    pub(crate) pieces: Pieces,
}

/// What a level's caller says of which pieces it has.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pieces {
    /// How many there are. Which is which is not known once the number changes.
    Counted(u64),
    /// Their identities in ascending order.
    Named(Vec<u64>),
}

impl Default for Pieces {
    fn default() -> Self {
        Self::Counted(0)
    }
}

impl Pieces {
    pub(crate) fn has(&self, piece: u64) -> bool {
        match self {
            Self::Counted(count) => piece < *count,
            Self::Named(ids) => ids.binary_search(&piece).is_ok(),
        }
    }
}

impl StateEncode for Surroundings {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.gravity, digest);
        self.friction.encode(digest);
        self.restitution.encode(digest);
        self.layers.encode(digest);
        let (named, count) = match &self.pieces {
            Pieces::Counted(count) => (None, *count),
            Pieces::Named(ids) => (Some(ids), ids.len() as u64),
        };
        named.is_some().encode(digest);
        count.encode(digest);
        for piece in named.into_iter().flatten() {
            piece.encode(digest);
        }
    }
}

impl StateDecode for Surroundings {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut now = Self {
            gravity: decode_vector(reader)?,
            friction: N::decode(reader)?,
            restitution: N::decode(reader)?,
            layers: u64::decode(reader)?,
            pieces: Pieces::default(),
        };
        let named = bool::decode(reader)?;
        let count = u64::decode(reader)?;
        now.pieces = if named {
            let count = usize::try_from(count).map_err(|_| StateDecodeError::Invalid)?;
            reader.charge_allocation(
                count
                    .checked_mul(size_of::<u64>())
                    .ok_or(StateDecodeError::Limit)?,
            )?;
            let mut ids = Vec::with_capacity(count);
            for _ in 0..count {
                let piece = u64::decode(reader)?;
                if ids.last().is_some_and(|&last| last >= piece) {
                    return Err(StateDecodeError::Invalid);
                }
                ids.push(piece);
            }
            Pieces::Named(ids)
        } else {
            Pieces::Counted(count)
        };
        if now.is_finite() {
            Ok(now)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}

impl Contacts {
    /// No retained manifolds or active sensor overlaps.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of retained sub-shape contact manifolds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no manifolds and no active sensor overlaps are held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.sensors.is_empty()
    }

    /// Number of sub-shape manifolds that touched in the last step.
    #[must_use]
    pub fn touching(&self) -> usize {
        self.entries.iter().filter(|e| e.touching).count()
    }

    /// All retained sub-shape manifolds in canonical key order.
    #[must_use]
    pub fn entries(&self) -> &[ContactEntry] {
        &self.entries
    }

    /// Alias for [`Self::entries`], retained for existing callers.
    #[must_use]
    pub fn pairs(&self) -> &[ContactEntry] {
        &self.entries
    }

    /// Active sensor overlaps in canonical `(a, b)` order.
    #[must_use]
    pub fn sensors(&self) -> &[SensorOverlap] {
        &self.sensors
    }
}

/// The bits of the one byte that says which of the last three parts follow it.
const SURROUNDINGS: u8 = 1;
const JOINTS: u8 = 2;
const CARS: u8 = 4;

impl StateEncode for Contacts {
    fn encode(&self, digest: &mut Digest<'_>) {
        u64::try_from(self.entries.len())
            .expect("entry count fits")
            .encode(digest);
        for entry in &self.entries {
            entry.key.a.0.encode(digest);
            match entry.key.target {
                ContactTarget::BodyPart { b, part_a, part_b } => {
                    0_u8.encode(digest);
                    b.0.encode(digest);
                    part_a.encode(digest);
                    part_b.encode(digest);
                }
                ContactTarget::LevelPrimitive {
                    piece,
                    part,
                    primitive,
                } => {
                    1_u8.encode(digest);
                    piece.encode(digest);
                    part.encode(digest);
                    primitive.encode(digest);
                }
            }
            entry.touching.encode(digest);
            entry.solved_impulse.encode(digest);
            entry.count.encode(digest);
            for point in entry.kept() {
                point.feature.encode(digest);
                encode_vector(point.anchor, digest);
                point.normal_impulse.encode(digest);
                point.tangent_impulse[0].encode(digest);
                point.tangent_impulse[1].encode(digest);
            }
        }
        u64::try_from(self.sensors.len())
            .expect("sensor count fits")
            .encode(digest);
        for sensor in &self.sensors {
            sensor.a.0.encode(digest);
            sensor.b.0.encode(digest);
        }
        u64::try_from(self.left.len())
            .expect("body count fits")
            .encode(digest);
        for entry in &self.left {
            entry.id.0.encode(digest);
            entry.body.encode(digest);
        }
        let marks = (u8::from(self.surroundings.is_some()) * SURROUNDINGS)
            | (u8::from(!self.joints.is_empty()) * JOINTS)
            | (u8::from(!self.cars.is_empty()) * CARS);
        marks.encode(digest);
        if let Some(surroundings) = &self.surroundings {
            surroundings.encode(digest);
        }
        if !self.joints.is_empty() {
            u64::try_from(self.joints.len())
                .expect("joint count fits")
                .encode(digest);
            for entry in &self.joints {
                entry.id.owner.0.encode(digest);
                entry.id.slot.encode(digest);
                entry.joint.encode(digest);
            }
        }
        if !self.cars.is_empty() {
            u64::try_from(self.cars.len())
                .expect("car count fits")
                .encode(digest);
            for entry in &self.cars {
                entry.id.0.encode(digest);
                entry.car.encode(digest);
            }
        }
    }
}

impl StateDecode for Contacts {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut entries = Vec::with_capacity(count.min(1024));
        let mut prev_key: Option<ContactKey> = None;
        for _ in 0..count {
            let a = StableId(u128::decode(reader)?);
            let target = match u8::decode(reader)? {
                0 => {
                    let b = StableId(u128::decode(reader)?);
                    if a >= b {
                        return Err(StateDecodeError::Invalid);
                    }
                    let part_a = u32::decode(reader)?;
                    let part_b = u32::decode(reader)?;
                    ContactTarget::BodyPart { b, part_a, part_b }
                }
                1 => {
                    let piece = u64::decode(reader)?;
                    let part = u32::decode(reader)?;
                    let primitive = u32::decode(reader)?;
                    ContactTarget::LevelPrimitive {
                        piece,
                        part,
                        primitive,
                    }
                }
                _ => return Err(StateDecodeError::Invalid),
            };
            let key = ContactKey { a, target };
            if prev_key.is_some_and(|prior| prior >= key) {
                return Err(StateDecodeError::Invalid);
            }
            prev_key = Some(key);
            let touching = bool::decode(reader)?;
            let solved_impulse = N::decode(reader)?;
            if !solved_impulse.is_finite() || solved_impulse < N::ZERO {
                return Err(StateDecodeError::Invalid);
            }
            let point_count = u8::decode(reader)?;
            if point_count > 4 {
                return Err(StateDecodeError::Invalid);
            }
            let mut points = [ContactPoint::default(); 4];
            for point in &mut points[..usize::from(point_count)] {
                let feature = u32::decode(reader)?;
                let anchor = decode_vector(reader)?;
                let normal_impulse = N::decode(reader)?;
                let t0 = N::decode(reader)?;
                let t1 = N::decode(reader)?;
                if !vec_is_finite(anchor)
                    || !normal_impulse.is_finite()
                    || normal_impulse < N::ZERO
                    || !t0.is_finite()
                    || !t1.is_finite()
                {
                    return Err(StateDecodeError::Invalid);
                }
                *point = ContactPoint {
                    feature,
                    anchor,
                    normal_impulse,
                    tangent_impulse: [t0, t1],
                };
            }
            entries.push(ContactEntry {
                key,
                touching,
                solved_impulse,
                count: point_count,
                points,
            });
        }

        let sensor_count =
            usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut sensors = Vec::with_capacity(sensor_count.min(1024));
        let mut prev_sensor: Option<SensorOverlap> = None;
        for _ in 0..sensor_count {
            let a = StableId(u128::decode(reader)?);
            let b = StableId(u128::decode(reader)?);
            if a >= b {
                return Err(StateDecodeError::Invalid);
            }
            let overlap = SensorOverlap { a, b };
            if prev_sensor.is_some_and(|prior| prior >= overlap) {
                return Err(StateDecodeError::Invalid);
            }
            prev_sensor = Some(overlap);
            sensors.push(overlap);
        }
        let left_count =
            usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut left: Vec<BodyEntry> = Vec::with_capacity(left_count.min(1024));
        for _ in 0..left_count {
            let id = StableId(u128::decode(reader)?);
            let body = Body::decode(reader)?;
            let awake = body.kind() == BodyKind::Dynamic && !body.is_asleep();
            if awake || left.last().is_some_and(|prior| prior.id >= id) {
                return Err(StateDecodeError::Invalid);
            }
            left.push(BodyEntry { id, body });
        }
        let marks = u8::decode(reader)?;
        if marks > SURROUNDINGS | JOINTS | CARS {
            return Err(StateDecodeError::Invalid);
        }
        let surroundings = (marks & SURROUNDINGS != 0)
            .then(|| Surroundings::decode(reader))
            .transpose()?;
        let count_of = |mark: u8, reader: &mut StateReader<'_>| {
            if marks & mark == 0 {
                return Ok(0);
            }
            usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Invalid)
        };
        let joint_count = count_of(JOINTS, reader)?;
        let mut joints: Vec<JointEntry> = Vec::with_capacity(joint_count.min(1024));
        for _ in 0..joint_count {
            let id = JointId {
                owner: StableId(u128::decode(reader)?),
                slot: u8::decode(reader)?,
            };
            let joint = Joint::decode(reader)?;
            if joint.is_broken() || joints.last().is_some_and(|prior| prior.id >= id) {
                return Err(StateDecodeError::Invalid);
            }
            joints.push(JointEntry { id, joint });
        }
        let car_count = count_of(CARS, reader)?;
        let mut cars: Vec<CarEntry> = Vec::with_capacity(car_count.min(1024));
        for _ in 0..car_count {
            let id = StableId(u128::decode(reader)?);
            let car = Car::decode(reader)?;
            if cars.last().is_some_and(|prior| prior.id >= id) {
                return Err(StateDecodeError::Invalid);
            }
            cars.push(CarEntry { id, car });
        }
        Ok(Self {
            entries,
            sensors,
            left,
            surroundings,
            joints,
            cars,
        })
    }
}
