//! Multi-part compound shapes, deterministic world placement and part-mapped collider indexing.

use std::fmt;

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader},
};

use crate::{BuildError, Collider, ColliderIndex, ConvexHull, QueryError, Shape, Vector3, n};

/// Tolerance on `|norm - 1|` for accepting a unit quaternion in the rules profile.
const UNIT_TURN_TOLERANCE_DENOMINATOR: i32 = 1 << 16;

/// A unit quaternion `w + xi + yj + zk` in the rules profile.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use]
pub struct UnitTurn {
    /// Scalar part.
    pub w: Number,
    /// First vector part.
    pub x: Number,
    /// Second vector part.
    pub y: Number,
    /// Third vector part.
    pub z: Number,
}

impl Default for UnitTurn {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl UnitTurn {
    /// No rotation.
    pub const IDENTITY: Self = Self {
        w: Number::ONE,
        x: Number::ZERO,
        y: Number::ZERO,
        z: Number::ZERO,
    };

    /// Normalise four components into a unit turn, or return `None` when zero or non-finite.
    pub fn new(w: Number, x: Number, y: Number, z: Number) -> Option<Self> {
        let turn = Self { w, x, y, z };
        if !turn.components_finite() {
            return None;
        }
        let size = turn.norm();
        (size.is_finite() && size > Number::ZERO).then(|| Self {
            w: w / size,
            x: x / size,
            y: y / size,
            z: z / size,
        })
    }

    /// Whether every component is finite and the quaternion has unit length within tolerance.
    pub fn is_unit(self) -> bool {
        if !self.components_finite() {
            return false;
        }
        let size = self.norm();
        size.is_finite()
            && (size - Number::ONE).abs() <= Number::ONE / n(UNIT_TURN_TOLERANCE_DENOMINATOR)
    }

    /// Rotate a vector by this unit turn.
    #[must_use]
    pub fn rotate(self, v: Vector3) -> Vector3 {
        let two = n(2);
        let axis = Vector3::new(self.x, self.y, self.z);
        let t = axis.cross(v) * two;
        v + t * self.w + axis.cross(t)
    }

    /// Rotate a vector by the inverse of this unit turn.
    #[must_use]
    pub fn unrotate(self, v: Vector3) -> Vector3 {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
        .rotate(v)
    }

    /// Compose `self` followed by `other`, renormalised.
    pub fn then(self, other: Self) -> Self {
        let (a, b) = (other, self);
        let product = Self {
            w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
            x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        };
        let size = product.norm();
        if size.is_finite() && size > Number::ZERO {
            Self {
                w: product.w / size,
                x: product.x / size,
                y: product.y / size,
                z: product.z / size,
            }
        } else {
            Self::IDENTITY
        }
    }

    fn components_finite(self) -> bool {
        self.w.is_finite() && self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    fn norm(self) -> Number {
        (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
}

impl StateEncode for UnitTurn {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.w.encode(digest);
        self.x.encode(digest);
        self.y.encode(digest);
        self.z.encode(digest);
    }
}

impl StateDecode for UnitTurn {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let turn = Self {
            w: Number::decode(reader)?,
            x: Number::decode(reader)?,
            y: Number::decode(reader)?,
            z: Number::decode(reader)?,
        };
        if turn.is_unit() {
            Ok(turn)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}

/// Local geometry of one part of a [`CompoundShape`], centred on the part's local origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PartShape {
    /// A sphere of positive radius.
    Sphere {
        /// Radius in world units.
        radius: Number,
    },
    /// A capsule along the part's local Y axis (`-half_height..=+half_height`), thickened by `radius`.
    Capsule {
        /// Half the cylinder segment length along local Y, strictly positive.
        half_height: Number,
        /// End-cap and cylinder radius, strictly positive.
        radius: Number,
    },
    /// An axis-aligned box in the part's local frame with strictly positive half-extents.
    Cuboid {
        /// Half-extents along local X, Y and Z.
        half_extents: Vector3,
    },
    /// A hull about the middle of its mass.
    Hull {
        /// Its corners and faces.
        hull: &'static ConvexHull,
        /// How many times as large it is along local X, Y and Z, each strictly positive.
        size: Vector3,
    },
}

impl PartShape {
    /// Whether all dimensions are finite and strictly positive.
    pub fn is_valid(self) -> bool {
        match self {
            Self::Sphere { radius } => radius.is_finite() && radius > Number::ZERO,
            Self::Capsule {
                half_height,
                radius,
            } => {
                half_height.is_finite()
                    && half_height > Number::ZERO
                    && radius.is_finite()
                    && radius > Number::ZERO
            }
            Self::Cuboid {
                half_extents: sides,
            }
            | Self::Hull { size: sides, .. } => [sides.x, sides.y, sides.z]
                .iter()
                .all(|edge| edge.is_finite() && *edge > Number::ZERO),
        }
    }

    /// Distance from the part's local origin to its farthest surface point.
    pub fn reach(self) -> Number {
        match self {
            Self::Sphere { radius } => radius,
            Self::Capsule {
                half_height,
                radius,
            } => half_height + radius,
            Self::Cuboid { half_extents } => half_extents.length(),
            Self::Hull { hull, size } => hull.reach(size),
        }
    }

    /// Place this local shape at a world centre and world unit turn, validating both the
    /// local dimensions and the resulting world `Shape` against `SIM-3D`'s query domain.
    ///
    /// # Errors
    /// Refuses an invalid pose, invalid part size, or a placed shape that fails `SIM-3D`
    /// validation (such as leaving the query domain).
    pub fn place_validated(
        self,
        part_id: u32,
        world_center: Vector3,
        world_turn: UnitTurn,
    ) -> Result<Shape, CompoundError> {
        if !world_center.is_finite() || !world_turn.is_unit() {
            return Err(CompoundError::InvalidPose);
        }
        if !self.is_valid() {
            return Err(CompoundError::InvalidPartSize(part_id));
        }
        let shape = self.place(world_center, world_turn);
        shape
            .validate()
            .map_err(|error| CompoundError::InvalidPlacedPart(part_id, error))?;
        Ok(shape)
    }

    /// Place this local shape at a world centre and world unit turn.
    pub fn place(self, world_center: Vector3, world_turn: UnitTurn) -> Shape {
        match self {
            Self::Sphere { radius } => Shape::Sphere {
                center: world_center,
                radius,
            },
            Self::Capsule {
                half_height,
                radius,
            } => {
                let axis = world_turn.rotate(Vector3::new(Number::ZERO, half_height, Number::ZERO));
                Shape::Capsule {
                    ends: [world_center - axis, world_center + axis],
                    radius,
                }
            }
            Self::Cuboid { half_extents } => Shape::Cuboid {
                center: world_center,
                half_edges: [
                    world_turn.rotate(Vector3::new(half_extents.x, Number::ZERO, Number::ZERO)),
                    world_turn.rotate(Vector3::new(Number::ZERO, half_extents.y, Number::ZERO)),
                    world_turn.rotate(Vector3::new(Number::ZERO, Number::ZERO, half_extents.z)),
                ],
            },
            Self::Hull { hull, size } => Shape::Hull {
                hull,
                center: world_center,
                axes: [
                    world_turn.rotate(Vector3::new(size.x, Number::ZERO, Number::ZERO)),
                    world_turn.rotate(Vector3::new(Number::ZERO, size.y, Number::ZERO)),
                    world_turn.rotate(Vector3::new(Number::ZERO, Number::ZERO, size.z)),
                ],
            },
        }
    }
}

impl StateEncode for PartShape {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::Sphere { radius } => {
                0_u8.encode(digest);
                radius.encode(digest);
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                1_u8.encode(digest);
                half_height.encode(digest);
                radius.encode(digest);
            }
            Self::Cuboid { half_extents } => {
                2_u8.encode(digest);
                encode_vec(*half_extents, digest);
            }
            Self::Hull { hull, size } => {
                3_u8.encode(digest);
                hull.id().encode(digest);
                encode_vec(*size, digest);
            }
        }
    }
}

impl StateDecode for PartShape {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let shape = match u8::decode(reader)? {
            0 => Self::Sphere {
                radius: Number::decode(reader)?,
            },
            1 => Self::Capsule {
                half_height: Number::decode(reader)?,
                radius: Number::decode(reader)?,
            },
            2 => Self::Cuboid {
                half_extents: decode_vec(reader)?,
            },
            // Every program of a game keeps the hulls of its models before it reads a world.
            3 => Self::Hull {
                hull: ConvexHull::find(u64::decode(reader)?).ok_or(StateDecodeError::Invalid)?,
                size: decode_vec(reader)?,
            },
            _ => return Err(StateDecodeError::Invalid),
        };
        if shape.is_valid() {
            Ok(shape)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}

/// One part of a [`CompoundShape`], carrying a stable identity, local shape, offset and turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapePart {
    /// Stable part identity within the owning compound shape.
    pub id: u32,
    /// Local primitive shape.
    pub shape: PartShape,
    /// Offset from the body's origin in the body's local frame.
    pub offset: Vector3,
    /// Orientation of the part in the body's local frame.
    pub turn: UnitTurn,
}

/// One placed world [`Shape`] paired with its stable part identity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedPart {
    /// Stable part identity within the owning compound shape.
    pub part_id: u32,
    /// Exact world-space `SIM-3D` shape.
    pub shape: Shape,
}

/// Why a compound shape or placement was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompoundError {
    /// A compound shape must have at least one part.
    EmptyParts,
    /// Two parts share the same stable part identity.
    DuplicatePartId(u32),
    /// A part has a non-positive or non-finite size.
    InvalidPartSize(u32),
    /// A part has a non-finite local offset.
    NonFiniteOffset(u32),
    /// A part has a non-finite, zero or non-unit local turn.
    NonUnitTurn(u32),
    /// The body's placement origin is non-finite or its turn is not unit.
    InvalidPose,
    /// A placed part failed `SIM-3D` shape validation (such as leaving the query domain).
    InvalidPlacedPart(u32, QueryError),
}

impl fmt::Display for CompoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyParts => f.write_str("compound shape has no parts"),
            Self::DuplicatePartId(id) => write!(f, "duplicate compound part identity {id}"),
            Self::InvalidPartSize(id) => {
                write!(f, "compound part {id} has non-positive or non-finite size")
            }
            Self::NonFiniteOffset(id) => {
                write!(f, "compound part {id} has non-finite local offset")
            }
            Self::NonUnitTurn(id) => write!(f, "compound part {id} has non-unit local turn"),
            Self::InvalidPose => f.write_str("compound placement origin or turn is invalid"),
            Self::InvalidPlacedPart(id, error) => {
                write!(f, "placed compound part {id} is invalid: {error}")
            }
        }
    }
}

impl std::error::Error for CompoundError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidPlacedPart(_, error) => Some(error),
            _ => None,
        }
    }
}

/// A validated shape of one or more parts, stored in ascending part-identity order.
#[derive(Debug, Clone, PartialEq)]
pub struct CompoundShape {
    parts: Vec<ShapePart>,
}

impl CompoundShape {
    /// Build a compound shape from one or more parts, canonicalised in ascending `id` order.
    ///
    /// # Errors
    /// Refuses an empty slice, duplicate part identities, non-positive or non-finite sizes,
    /// non-finite offsets or non-unit part turns.
    pub fn new(parts: &[ShapePart]) -> Result<Self, CompoundError> {
        if parts.is_empty() {
            return Err(CompoundError::EmptyParts);
        }
        let mut sorted = Vec::with_capacity(parts.len());
        for &part in parts {
            if !part.shape.is_valid() {
                return Err(CompoundError::InvalidPartSize(part.id));
            }
            if !part.offset.is_finite() {
                return Err(CompoundError::NonFiniteOffset(part.id));
            }
            if !part.turn.is_unit() {
                return Err(CompoundError::NonUnitTurn(part.id));
            }
            sorted.push(part);
        }
        sorted.sort_unstable_by_key(|part| part.id);
        for pair in sorted.windows(2) {
            if pair[0].id == pair[1].id {
                return Err(CompoundError::DuplicatePartId(pair[0].id));
            }
        }
        Ok(Self { parts: sorted })
    }

    /// Build a single-part compound shape at the local origin with identity turn and part ID `0`.
    ///
    /// # Errors
    /// Refuses a non-positive or non-finite part size.
    pub fn single(shape: PartShape) -> Result<Self, CompoundError> {
        Self::new(&[ShapePart {
            id: 0,
            shape,
            offset: Vector3::ZERO,
            turn: UnitTurn::IDENTITY,
        }])
    }

    /// Parts in strictly ascending part-identity order.
    pub fn parts(&self) -> &[ShapePart] {
        &self.parts
    }

    /// Place every part into world `Shape`s in ascending part-identity order.
    ///
    /// On failure `out` is left unchanged.
    ///
    /// # Errors
    /// Refuses a non-finite origin, a non-unit turn, or any placed part whose world extent
    /// leaves the query domain or fails `SIM-3D` validation.
    pub fn place(
        &self,
        origin: Vector3,
        turn: UnitTurn,
        out: &mut Vec<PlacedPart>,
    ) -> Result<(), CompoundError> {
        if !origin.is_finite() || !turn.is_unit() {
            return Err(CompoundError::InvalidPose);
        }
        let start_len = out.len();
        for &part in &self.parts {
            let world_center = origin + turn.rotate(part.offset);
            let world_turn = part.turn.then(turn);
            let shape = part.shape.place(world_center, world_turn);
            if let Err(error) = shape.validate() {
                out.truncate(start_len);
                return Err(CompoundError::InvalidPlacedPart(part.id, error));
            }
            out.push(PlacedPart {
                part_id: part.id,
                shape,
            });
        }
        Ok(())
    }
}

impl StateEncode for CompoundShape {
    fn encode(&self, digest: &mut Digest<'_>) {
        u32::try_from(self.parts.len())
            .expect("compound part count fits u32")
            .encode(digest);
        for part in &self.parts {
            part.id.encode(digest);
            part.shape.encode(digest);
            encode_vec(part.offset, digest);
            part.turn.encode(digest);
        }
    }
}

impl StateDecode for CompoundShape {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = usize::try_from(u32::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        if count == 0 {
            return Err(StateDecodeError::Invalid);
        }
        let mut parts = Vec::with_capacity(count.min(256));
        let mut previous: Option<u32> = None;
        for _ in 0..count {
            let id = u32::decode(reader)?;
            if previous.is_some_and(|prior| prior >= id) {
                return Err(StateDecodeError::Invalid);
            }
            previous = Some(id);
            let shape = PartShape::decode(reader)?;
            let offset = decode_vec(reader)?;
            if !offset.is_finite() {
                return Err(StateDecodeError::Invalid);
            }
            let turn = UnitTurn::decode(reader)?;
            parts.push(ShapePart {
                id,
                shape,
                offset,
                turn,
            });
        }
        Ok(Self { parts })
    }
}

/// One compound body to place into a [`CompoundIndex`].
#[derive(Debug, Clone, Copy)]
pub struct CompoundPlacement<'a> {
    /// Stable identity of the owning body.
    pub body_id: StableId,
    /// World origin of the body.
    pub origin: Vector3,
    /// World unit turn of the body.
    pub turn: UnitTurn,
    /// Compound shape of the body.
    pub shape: &'a CompoundShape,
}

/// Owner of one slot inside a [`CompoundIndex`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PartSlot {
    /// Stable identity of the owning body.
    pub body_id: StableId,
    /// Stable part identity within that body's compound shape.
    pub part_id: u32,
}

/// Why building a [`CompoundIndex`] failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompoundBuildError {
    /// Two placements share a body identity.
    DuplicateBody(StableId),
    /// Placing one body's compound shape failed.
    Body(StableId, CompoundError),
    /// The underlying `ColliderIndex` refused the placed shapes.
    Index(BuildError),
}

impl fmt::Display for CompoundBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateBody(id) => write!(f, "duplicate body identity {}", id.0),
            Self::Body(id, error) => write!(f, "body {}: {error}", id.0),
            Self::Index(error) => write!(f, "collider index build failed: {error}"),
        }
    }
}

impl std::error::Error for CompoundBuildError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::DuplicateBody(_) => None,
            Self::Body(_, error) => Some(error),
            Self::Index(error) => Some(error),
        }
    }
}

/// A [`ColliderIndex`] populated from placed [`CompoundShape`] bodies in deterministic
/// `(body_id, part_id)` slot order.
#[derive(Default)]
pub struct CompoundIndex {
    order: Vec<usize>,
    placed: Vec<PlacedPart>,
    colliders: Vec<Collider>,
    slots: Vec<PartSlot>,
    next_colliders: Vec<Collider>,
    next_slots: Vec<PartSlot>,
    index: ColliderIndex,
}

impl CompoundIndex {
    /// Empty compound index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebuild the index from placed compound bodies, canonicalised by ascending
    /// `(body_id, part_id)`.
    ///
    /// On error, the previous index contents and slot mappings are preserved.
    ///
    /// # Errors
    /// Refuses duplicate body identities, invalid poses, or any part whose world extent
    /// leaves the query domain.
    ///
    /// # Panics
    /// If the total number of placed parts exceeds `u32::MAX`.
    pub fn build(&mut self, bodies: &[CompoundPlacement<'_>]) -> Result<(), CompoundBuildError> {
        self.order.clear();
        self.order.extend(0..bodies.len());
        self.order
            .sort_unstable_by_key(|&index| bodies[index].body_id);
        for pair in self.order.windows(2) {
            if bodies[pair[0]].body_id == bodies[pair[1]].body_id {
                return Err(CompoundBuildError::DuplicateBody(bodies[pair[0]].body_id));
            }
        }

        self.next_colliders.clear();
        self.next_slots.clear();
        for &index in &self.order {
            let placement = bodies[index];
            self.placed.clear();
            placement
                .shape
                .place(placement.origin, placement.turn, &mut self.placed)
                .map_err(|error| CompoundBuildError::Body(placement.body_id, error))?;
            for &part in &self.placed {
                let slot =
                    u32::try_from(self.next_colliders.len()).expect("compound part count fits u32");
                self.next_colliders.push(Collider {
                    slot,
                    shape: part.shape,
                });
                self.next_slots.push(PartSlot {
                    body_id: placement.body_id,
                    part_id: part.part_id,
                });
            }
        }

        self.index
            .build(&self.next_colliders)
            .map_err(CompoundBuildError::Index)?;
        std::mem::swap(&mut self.colliders, &mut self.next_colliders);
        std::mem::swap(&mut self.slots, &mut self.next_slots);
        Ok(())
    }

    /// The underlying `SIM-3D` [`ColliderIndex`] containing every exact placed part shape.
    pub fn index(&self) -> &ColliderIndex {
        &self.index
    }

    /// Map a `ColliderIndex` slot returned by overlap, nearest, ray or sweep back to
    /// `(body_id, part_id)`.
    pub fn resolve(&self, slot: u32) -> Option<PartSlot> {
        self.slots.get(slot as usize).copied()
    }

    /// All slot mappings in ascending slot order.
    pub fn slots(&self) -> &[PartSlot] {
        &self.slots
    }

    /// All placed colliders in ascending slot order.
    pub fn colliders(&self) -> &[Collider] {
        &self.colliders
    }

    /// Total number of indexed parts.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether no parts are indexed.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

fn encode_vec(v: Vector3, digest: &mut Digest<'_>) {
    v.x.encode(digest);
    v.y.encode(digest);
    v.z.encode(digest);
}

fn decode_vec(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    Ok(Vector3::new(
        Number::decode(reader)?,
        Number::decode(reader)?,
        Number::decode(reader)?,
    ))
}
