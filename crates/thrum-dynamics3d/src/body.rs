//! A body: its kind, shape, mass, place, turn, velocities and material.
use std::{
    fmt,
    ops::{Deref, DerefMut},
};

use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::{CompoundError, CompoundShape, PartShape, PlacedPart, Vector3};

use crate::{Inertia, Turn};

/// How a body moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BodyKind {
    /// Never moves.
    Static,
    /// Moved by a rule's velocity; pushes without being pushed.
    Kinematic,
    /// Has mass and moves under gravity, forces and contacts.
    Dynamic,
}

/// A body's shape, centred on the body's origin and turned with it.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyShape {
    /// A ball of a radius.
    Sphere {
        /// Radius in metres.
        radius: N,
    },
    /// A capsule along local Y (`-half_height..=+half_height`), thickened by `radius`.
    Capsule {
        /// Half the cylinder segment length along local Y, in metres.
        half_height: N,
        /// End-cap and cylinder radius, in metres.
        radius: N,
    },
    /// A box of half extents along the body's axes.
    Cuboid {
        /// Half extents in metres.
        half_extents: Vector3,
    },
    /// A validated compound of one or more placed primitive parts.
    Compound(CompoundShape),
}

impl BodyShape {
    /// Farthest surface distance from `centre` (in the body's local frame).
    pub(crate) fn max_reach_from(&self, centre: Vector3) -> N {
        match self {
            Self::Sphere { radius } => centre.length() + *radius,
            Self::Capsule {
                half_height,
                radius,
            } => centre.length() + *half_height + *radius,
            Self::Cuboid { half_extents } => centre.length() + half_extents.length(),
            Self::Compound(compound) => compound.parts().iter().fold(N::ZERO, |furthest, part| {
                furthest.max((part.offset - centre).length() + part.shape.reach())
            }),
        }
    }

    /// Place every part of this shape into exact world `SIM-3D` `Shape`s in ascending
    /// part-identity order.
    ///
    /// On failure `out` is left unchanged.
    ///
    /// # Errors
    /// Refuses an invalid pose, invalid part size or any placed part outside the query domain.
    pub fn place_parts(
        &self,
        origin: Vector3,
        turn: Turn,
        out: &mut Vec<PlacedPart>,
    ) -> Result<(), CompoundError> {
        let unit_turn = turn.to_unit_turn();
        if !vec_is_finite(origin) || !unit_turn.is_unit() {
            return Err(CompoundError::InvalidPose);
        }
        if let Self::Compound(compound) = self {
            compound.place(origin, unit_turn, out)
        } else {
            let part_shape = match *self {
                Self::Sphere { radius } => PartShape::Sphere { radius },
                Self::Capsule {
                    half_height,
                    radius,
                } => PartShape::Capsule {
                    half_height,
                    radius,
                },
                Self::Cuboid { half_extents } => PartShape::Cuboid { half_extents },
                Self::Compound(_) => unreachable!("handled above"),
            };
            let placed = part_shape.place_validated(0, origin, unit_turn)?;
            out.push(PlacedPart {
                part_id: 0,
                shape: placed,
            });
            Ok(())
        }
    }

    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Sphere { radius } => radius.is_finite() && *radius > N::ZERO,
            Self::Capsule {
                half_height,
                radius,
            } => {
                half_height.is_finite()
                    && *half_height > N::ZERO
                    && radius.is_finite()
                    && *radius > N::ZERO
            }
            Self::Cuboid { half_extents } => [half_extents.x, half_extents.y, half_extents.z]
                .iter()
                .all(|edge| edge.is_finite() && *edge > N::ZERO),
            Self::Compound(compound) => !compound.parts().is_empty(),
        }
    }
}

fn part_volume(shape: PartShape) -> N {
    let pi = N::literal(std::f32::consts::PI);
    match shape {
        PartShape::Sphere { radius } => {
            N::from_i32(4) * pi * radius * radius * radius / N::from_i32(3)
        }
        PartShape::Capsule {
            half_height,
            radius,
        } => {
            let r2 = radius * radius;
            let cyl = N::from_i32(2) * pi * r2 * half_height;
            let sph = N::from_i32(4) * pi * r2 * radius / N::from_i32(3);
            cyl + sph
        }
        PartShape::Cuboid { half_extents } => {
            N::from_i32(8) * half_extents.x * half_extents.y * half_extents.z
        }
    }
}

fn part_inertia(shape: PartShape, mass: N) -> Inertia {
    match shape {
        PartShape::Sphere { radius } => Inertia::sphere(mass, radius),
        PartShape::Capsule {
            half_height,
            radius,
        } => Inertia::capsule(mass, half_height, radius),
        PartShape::Cuboid { half_extents } => Inertia::cuboid(mass, half_extents),
    }
}

impl StateEncode for BodyShape {
    fn encode(&self, digest: &mut Digest<'_>) {
        match self {
            Self::Sphere { radius } => {
                0_u8.encode(digest);
                radius.encode(digest);
            }
            Self::Cuboid { half_extents } => {
                1_u8.encode(digest);
                encode_vector(*half_extents, digest);
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                2_u8.encode(digest);
                half_height.encode(digest);
                radius.encode(digest);
            }
            Self::Compound(compound) => {
                3_u8.encode(digest);
                compound.encode(digest);
            }
        }
    }
}

impl StateDecode for BodyShape {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let shape = match u8::decode(reader)? {
            0 => Self::Sphere {
                radius: N::decode(reader)?,
            },
            1 => Self::Cuboid {
                half_extents: decode_vector(reader)?,
            },
            2 => Self::Capsule {
                half_height: N::decode(reader)?,
                radius: N::decode(reader)?,
            },
            3 => Self::Compound(CompoundShape::decode(reader)?),
            _ => return Err(StateDecodeError::Invalid),
        };
        if shape.valid() {
            Ok(shape)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}

pub(crate) fn vec_is_finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

pub(crate) fn encode_vector(v: Vector3, digest: &mut Digest<'_>) {
    v.x.encode(digest);
    v.y.encode(digest);
    v.z.encode(digest);
}

pub(crate) fn decode_vector(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
    Ok(Vector3::new(
        N::decode(reader)?,
        N::decode(reader)?,
        N::decode(reader)?,
    ))
}

/// A dynamic body's mass, given rather than worked out from a density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    /// Mass in kilograms. Must be finite and above zero.
    pub kilograms: N,
    /// Centre of mass in the body's own axes, from its origin.
    pub centre: Vector3,
    /// Inertia tensor about the centre of mass, in the body's own axes.
    pub inertia: Inertia,
}

impl Mass {
    /// Compute mass, composite centre of mass and symmetric 3×3 inertia tensor about that
    /// centre of mass from a shape and a positive uniform density.
    ///
    /// For a [`BodyShape::Compound`], parts are accumulated in ascending part-identity order,
    /// so reversing input part order produces bit-identical mass properties.
    ///
    /// # Errors
    /// Refuses a non-positive, non-finite or reciprocal-overflowing density, an invalid shape,
    /// or non-finite / non-positive-definite resulting inertia.
    pub fn from_shape(shape: &BodyShape, density: N) -> Result<Self, BodyError> {
        if !density.is_finite() || density <= N::ZERO {
            return Err(BodyError::InvalidDensity);
        }
        if !shape.valid() {
            return Err(BodyError::InvalidShape);
        }
        let mass = match shape {
            BodyShape::Sphere { radius } => {
                let part = PartShape::Sphere { radius: *radius };
                let kilograms = density * part_volume(part);
                Self {
                    kilograms,
                    centre: Vector3::ZERO,
                    inertia: part_inertia(part, kilograms),
                }
            }
            BodyShape::Capsule {
                half_height,
                radius,
            } => {
                let part = PartShape::Capsule {
                    half_height: *half_height,
                    radius: *radius,
                };
                let kilograms = density * part_volume(part);
                Self {
                    kilograms,
                    centre: Vector3::ZERO,
                    inertia: part_inertia(part, kilograms),
                }
            }
            BodyShape::Cuboid { half_extents } => {
                let part = PartShape::Cuboid {
                    half_extents: *half_extents,
                };
                let kilograms = density * part_volume(part);
                Self {
                    kilograms,
                    centre: Vector3::ZERO,
                    inertia: part_inertia(part, kilograms),
                }
            }
            BodyShape::Compound(compound) => {
                let mut total_mass = N::ZERO;
                let mut weighted_centre = Vector3::ZERO;
                for part in compound.parts() {
                    let m = density * part_volume(part.shape);
                    total_mass = total_mass + m;
                    weighted_centre = weighted_centre + part.offset * m;
                }
                if !total_mass.is_finite() || total_mass <= N::ZERO {
                    return Err(BodyError::NonFiniteMass);
                }
                let inv_total = N::ONE / total_mass;
                if !inv_total.is_finite() || inv_total <= N::ZERO {
                    return Err(BodyError::NonFiniteMass);
                }
                let centre = weighted_centre * inv_total;
                if !vec_is_finite(centre) {
                    return Err(BodyError::InvalidCentre);
                }
                let mut inertia = Inertia::default();
                for part in compound.parts() {
                    let m = density * part_volume(part.shape);
                    let local_i = part_inertia(part.shape, m);
                    let rotated_i = local_i.rotated(Turn::from(part.turn));
                    let shifted_i = rotated_i.shifted(m, part.offset - centre);
                    inertia = inertia.combined(shifted_i);
                }
                Self {
                    kilograms: total_mass,
                    centre,
                    inertia,
                }
            }
        };
        if !mass.kilograms.is_finite() || mass.kilograms <= N::ZERO {
            return Err(BodyError::NonFiniteMass);
        }
        let inv = N::ONE / mass.kilograms;
        if !inv.is_finite() || inv <= N::ZERO {
            return Err(BodyError::NonFiniteMass);
        }
        if !vec_is_finite(mass.centre) {
            return Err(BodyError::InvalidCentre);
        }
        if mass.inertia.inverse().is_none() {
            return Err(BodyError::InvalidInertia);
        }
        Ok(mass)
    }
}

/// Why a body was refused when it was made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BodyError {
    /// The mass is zero.
    ZeroMass,
    /// The mass is below zero.
    NegativeMass,
    /// The mass is not a finite number or its reciprocal overflows.
    NonFiniteMass,
    /// The density is zero, below zero or not finite.
    InvalidDensity,
    /// The inertia tensor is not finite or not positive definite.
    InvalidInertia,
    /// The centre of mass is not finite.
    InvalidCentre,
    /// A radius or half extent is zero, below zero or not finite.
    InvalidShape,
    /// The place or turn is not finite, or the turn is not unit.
    InvalidPose,
    /// A velocity, force or torque is not finite.
    InvalidMotion,
    /// Linear or angular damping is negative or not finite.
    InvalidDamping,
    /// Friction is negative or not finite.
    InvalidFriction,
    /// Restitution is outside `[0, 1]` or not finite.
    InvalidRestitution,
}

impl fmt::Display for BodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroMass => "body mass is zero",
            Self::NegativeMass => "body mass is negative",
            Self::NonFiniteMass => "body mass is not finite",
            Self::InvalidDensity => "body density must be finite and above zero",
            Self::InvalidInertia => "body inertia must be finite and positive definite",
            Self::InvalidCentre => "body centre of mass is not finite",
            Self::InvalidShape => "body shape must have finite sizes above zero",
            Self::InvalidPose => "body place or turn is not finite or turn is not unit",
            Self::InvalidMotion => "body velocity, force or torque is not finite",
            Self::InvalidDamping => "body damping must be finite and nonnegative",
            Self::InvalidFriction => "body friction must be finite and nonnegative",
            Self::InvalidRestitution => "body restitution must be finite and within [0, 1]",
        })
    }
}

impl std::error::Error for BodyError {}

/// What a rule may set on a body beside its velocities. The rest of a body, its kind, shape and
/// mass, only changes by putting another body in its place.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    position: Vector3,
    turn: Turn,
    linear_damping: N,
    angular_damping: N,
    friction: N,
    restitution: N,
    gravity_scale: N,
    sensor: bool,
}

/// How long an awake body has kept near one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stillness {
    pub(crate) seconds: N,
    /// Centre of mass and turn of the body when the time began.
    pub(crate) centre: Vector3,
    pub(crate) turn: Turn,
}

/// A body: its [`BodyShape`] and, reached through it, its [`BodyState`].
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Body {
    shape: BodyShape,
    state: BodyState,
}

impl Deref for Body {
    type Target = BodyState;
    fn deref(&self) -> &BodyState {
        &self.state
    }
}

impl DerefMut for Body {
    fn deref_mut(&mut self) -> &mut BodyState {
        &mut self.state
    }
}

/// Everything about a body but its shape: its kind, mass, place, turn, velocities and material.
///
/// It is plain data, so a world that keeps each shape elsewhere keeps this beside it and joins
/// the two with [`Body::new`].
///
/// A dynamic body that rests long enough falls asleep with everything it touches: it stays in
/// the world and in every query, and the step skips it. Striking it, giving it a force, impulse
/// or velocity, changing its place or material, or moving, changing or removing something it
/// rests on wakes it. Reading it, or borrowing it mutably, does not.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct BodyState {
    kind: BodyKind,
    inverse_mass: N,
    /// Centre of mass in the body's axes.
    centre: Vector3,
    /// Inverse inertia about the centre of mass in the body's axes.
    inverse_inertia: Inertia,
    /// Whether nothing turns the body, as a character on its feet.
    upright: bool,
    /// The body's origin, the centre of its shape.
    pub position: Vector3,
    /// The body's turn.
    pub turn: Turn,
    /// Velocity of the centre of mass, in metres a second.
    pub linear: Vector3,
    /// Angular velocity in world axes, in radians a second.
    pub angular: Vector3,
    /// Non-negative linear damping in inverse seconds.
    pub linear_damping: N,
    /// Non-negative angular damping in inverse seconds.
    pub angular_damping: N,
    /// Bounce: 0 keeps none of the speed of approach, 1 keeps all of it.
    pub restitution: N,
    /// Friction coefficient; a pair uses the square root of the two products.
    pub friction: N,
    /// Share of the world's gravity the body falls under.
    pub gravity_scale: N,
    /// When true, this body is a sensor: tests exact overlap, adds no solver constraint.
    pub sensor: bool,
    force: Vector3,
    torque: Vector3,
    /// How the step left a sleeping, static or kinematic body. A difference from it means that a
    /// rule touched the body since. None in a body that is awake or that no step has seen.
    settled: Option<Placed>,
    /// None in a body that has just moved, sleeps or is not dynamic.
    stillness: Option<Stillness>,
}

impl BodyState {
    fn new(kind: BodyKind, position: Vector3, turn: Turn) -> Self {
        Self {
            kind,
            inverse_mass: N::ZERO,
            centre: Vector3::ZERO,
            inverse_inertia: Inertia::default(),
            upright: false,
            position,
            turn,
            linear: Vector3::ZERO,
            angular: Vector3::ZERO,
            linear_damping: N::ZERO,
            angular_damping: N::ZERO,
            restitution: N::ZERO,
            friction: N::literal(0.6),
            gravity_scale: N::ONE,
            sensor: false,
            force: Vector3::ZERO,
            torque: Vector3::ZERO,
            settled: None,
            stillness: None,
        }
    }

    /// How the body moves.
    pub fn kind(&self) -> BodyKind {
        self.kind
    }

    /// Mass in kilograms, or zero for a static or kinematic body.
    pub fn mass(&self) -> N {
        if self.inverse_mass > N::ZERO {
            N::ONE / self.inverse_mass
        } else {
            N::ZERO
        }
    }

    /// One over the mass, or zero for a body that is not dynamic.
    pub fn inverse_mass(&self) -> N {
        self.inverse_mass
    }

    /// The centre of mass in world coordinates.
    pub fn centre(&self) -> Vector3 {
        self.position + self.turn.rotate(self.centre)
    }

    /// The centre of mass in the body's own local axes.
    pub fn local_centre(&self) -> Vector3 {
        self.centre
    }

    /// The inverse inertia tensor in the body's own local axes.
    pub fn local_inverse_inertia(&self) -> Inertia {
        self.inverse_inertia
    }

    /// The inverse inertia tensor in world axes, applied to a vector.
    #[must_use]
    pub fn apply_inverse_inertia(&self, v: Vector3) -> Vector3 {
        apply_inverse_inertia(self.turn, self.inverse_inertia, v)
    }

    /// Whether the body sleeps. A sleeping body has no velocity and the step skips it.
    pub fn is_asleep(&self) -> bool {
        self.kind == BodyKind::Dynamic && self.settled.is_some()
    }

    /// Wake a dynamic body, and in the next step every body asleep in contact with it. Changing
    /// the body or anything it rests on wakes it without this call.
    pub fn wake(&mut self) {
        if self.kind == BodyKind::Dynamic {
            self.settled = None;
            self.stillness = None;
        }
    }

    /// Say that something about a body of any kind changed that its state does not show, as its
    /// shape: it wakes, and in the next step so does what sleeps on it or is newly touched by it.
    pub fn disturb(&mut self) {
        self.settled = None;
        self.stillness = None;
    }

    /// Whether the body is upright.
    pub fn is_upright(&self) -> bool {
        self.upright
    }

    fn placed(&self) -> Placed {
        Placed {
            position: self.position,
            turn: self.turn,
            linear_damping: self.linear_damping,
            angular_damping: self.angular_damping,
            friction: self.friction,
            restitution: self.restitution,
            gravity_scale: self.gravity_scale,
            sensor: self.sensor,
        }
    }

    /// Record how the step leaves the body, so that the next can tell whether a rule changed it.
    pub(crate) fn settle(&mut self) {
        self.settled = Some(self.placed());
    }

    /// Whether the body stands exactly as a step left it, with nothing to move it.
    pub(crate) fn is_undisturbed(&self) -> bool {
        self.settled.is_some_and(|settled| settled == self.placed())
            && (self.kind == BodyKind::Static
                || [self.linear, self.angular, self.force, self.torque] == [Vector3::ZERO; 4])
    }

    /// Leave the body asleep where it is.
    pub(crate) fn fall_asleep(&mut self) {
        self.linear = Vector3::ZERO;
        self.angular = Vector3::ZERO;
        self.stillness = None;
        self.settle();
    }

    pub(crate) fn stillness(&self) -> Option<Stillness> {
        self.stillness
    }

    pub(crate) fn set_stillness(&mut self, stillness: Option<Stillness>) {
        self.stillness = stillness;
    }

    pub(crate) fn applied(&self) -> (Vector3, Vector3) {
        (self.force, self.torque)
    }

    pub(crate) fn clear_applied(&mut self) {
        self.force = Vector3::ZERO;
        self.torque = Vector3::ZERO;
    }

    /// Whether a push does anything to this body, waking it if so. A rule that pushes with zero
    /// every tick lets the body sleep.
    fn takes(&mut self, push: Vector3) -> bool {
        let takes = self.kind == BodyKind::Dynamic && push != Vector3::ZERO;
        if takes {
            self.wake();
        }
        takes
    }

    /// Change the velocities at once by an impulse through the centre of mass, in
    /// newton seconds. Does nothing to a body that is not dynamic.
    pub fn apply_impulse(&mut self, impulse: Vector3) {
        if !self.takes(impulse) {
            return;
        }
        self.linear = self.linear + impulse * self.inverse_mass;
    }

    /// Change the velocities at once by an impulse at a point in world coordinates:
    /// `Δv = J/m` and `Δω = I⁻¹(r × J)`, with `r` from the centre of mass.
    pub fn apply_impulse_at(&mut self, impulse: Vector3, point: Vector3) {
        if !self.takes(impulse) {
            return;
        }
        let arm = point - self.centre();
        self.linear = self.linear + impulse * self.inverse_mass;
        self.angular = self.angular + self.apply_inverse_inertia(arm.cross(impulse));
    }

    /// Push with a force through the centre of mass for the next step, in newtons.
    pub fn apply_force(&mut self, force: Vector3) {
        if !self.takes(force) {
            return;
        }
        self.force = self.force + force;
    }

    /// Push with a force at a point in world coordinates for the next step, in newtons.
    pub fn apply_force_at(&mut self, force: Vector3, point: Vector3) {
        if !self.takes(force) {
            return;
        }
        let arm = point - self.centre();
        self.force = self.force + force;
        self.torque = self.torque + arm.cross(force);
    }

    /// Twist with a pure torque in world coordinates for the next step, in newton metres.
    pub fn apply_torque(&mut self, torque: Vector3) {
        if !self.takes(torque) {
            return;
        }
        self.torque = self.torque + torque;
    }

    /// Take the kind, mass, centre of mass and inertia of another body, as when this one gets
    /// another shape, and keep everything else. An upright body still does not turn.
    pub fn with_mass_of(mut self, made: &Self) -> Self {
        self.kind = made.kind;
        self.inverse_mass = made.inverse_mass;
        self.centre = made.centre;
        self.inverse_inertia = if self.upright {
            Inertia::ZERO
        } else {
            made.inverse_inertia
        };
        self.disturb();
        self
    }

    /// Keep the turn the body has: contacts and pushes move it and never tip it over.
    pub fn with_upright(mut self) -> Self {
        self.upright = true;
        self.inverse_inertia = Inertia::ZERO;
        self.angular = Vector3::ZERO;
        self.torque = Vector3::ZERO;
        self
    }

    /// Say what is wrong with the state, for a step that refused it.
    ///
    /// # Errors
    /// The first of its values that no step takes.
    pub fn check(&self) -> Result<(), BodyError> {
        let positive = |value: N| value.is_finite() && value >= N::ZERO;
        let wrong = if !vec_is_finite(self.position) || !self.turn.is_unit() {
            BodyError::InvalidPose
        } else if !(positive(self.linear_damping) && positive(self.angular_damping)) {
            BodyError::InvalidDamping
        } else if !positive(self.friction) {
            BodyError::InvalidFriction
        } else if !positive(self.restitution) || self.restitution > N::ONE {
            BodyError::InvalidRestitution
        } else if !self.is_finite() {
            BodyError::InvalidMotion
        } else if self.kind != BodyKind::Dynamic {
            return Ok(());
        } else if self.inverse_mass <= N::ZERO {
            BodyError::NonFiniteMass
        } else if if self.upright {
            self.inverse_inertia != Inertia::ZERO
        } else {
            self.inverse_inertia.inverse().is_none()
        } {
            BodyError::InvalidInertia
        } else {
            return Ok(());
        };
        Err(wrong)
    }

    fn is_valid(&self) -> bool {
        self.check().is_ok()
    }
}

impl Body {
    /// Join a shape and a state. The step refuses the pair if either is invalid.
    pub fn new(shape: BodyShape, state: BodyState) -> Self {
        Self { shape, state }
    }

    fn checked(shape: &BodyShape, position: Vector3, turn: Turn) -> Result<Turn, BodyError> {
        if !shape.valid() {
            return Err(BodyError::InvalidShape);
        }
        if !vec_is_finite(position) || !turn.is_unit() {
            return Err(BodyError::InvalidPose);
        }
        Ok(turn)
    }

    /// A body that never moves.
    ///
    /// # Errors
    /// The shape, place or turn is invalid.
    pub fn fixed(shape: BodyShape, position: Vector3, turn: Turn) -> Result<Self, BodyError> {
        let turn = Self::checked(&shape, position, turn)?;
        Ok(Self::new(
            shape,
            BodyState::new(BodyKind::Static, position, turn),
        ))
    }

    /// A body moved by its velocity alone.
    ///
    /// # Errors
    /// The shape, place or turn is invalid.
    pub fn kinematic(shape: BodyShape, position: Vector3, turn: Turn) -> Result<Self, BodyError> {
        let turn = Self::checked(&shape, position, turn)?;
        Ok(Self::new(
            shape,
            BodyState::new(BodyKind::Kinematic, position, turn),
        ))
    }

    /// A dynamic body with a given mass, centre of mass and inertia.
    ///
    /// # Errors
    /// The mass is zero, negative or not finite; the centre or inertia is invalid; or the
    /// shape, place or turn is invalid.
    pub fn dynamic(
        shape: BodyShape,
        mass: Mass,
        position: Vector3,
        turn: Turn,
    ) -> Result<Self, BodyError> {
        if !mass.kilograms.is_finite() {
            return Err(BodyError::NonFiniteMass);
        }
        if mass.kilograms == N::ZERO {
            return Err(BodyError::ZeroMass);
        }
        if mass.kilograms < N::ZERO {
            return Err(BodyError::NegativeMass);
        }
        let inverse_mass = N::ONE / mass.kilograms;
        if !inverse_mass.is_finite() || inverse_mass <= N::ZERO {
            return Err(BodyError::NonFiniteMass);
        }
        if !vec_is_finite(mass.centre) {
            return Err(BodyError::InvalidCentre);
        }
        let inverse_inertia = mass.inertia.inverse().ok_or(BodyError::InvalidInertia)?;
        let turn = Self::checked(&shape, position, turn)?;
        let mut state = BodyState::new(BodyKind::Dynamic, position, turn);
        state.inverse_mass = inverse_mass;
        state.centre = mass.centre;
        state.inverse_inertia = inverse_inertia;
        Ok(Self::new(shape, state))
    }

    /// A dynamic body of a uniform density, its mass, centre of mass and inertia worked out
    /// from its shape.
    ///
    /// # Errors
    /// The density is invalid, or the shape, place or turn is invalid.
    pub fn solid(
        shape: BodyShape,
        density: N,
        position: Vector3,
        turn: Turn,
    ) -> Result<Self, BodyError> {
        let mass = Mass::from_shape(&shape, density)?;
        Self::dynamic(shape, mass, position, turn)
    }

    /// Keep the turn the body has: contacts and pushes move it and never tip it over.
    pub fn with_upright(mut self) -> Self {
        self.state = self.state.with_upright();
        self
    }

    /// Set linear and angular damping, validating that both are finite and non-negative.
    ///
    /// # Errors
    /// Either damping coefficient is negative or not finite.
    pub fn with_damping(mut self, linear: N, angular: N) -> Result<Self, BodyError> {
        if !linear.is_finite() || linear < N::ZERO || !angular.is_finite() || angular < N::ZERO {
            return Err(BodyError::InvalidDamping);
        }
        self.linear_damping = linear;
        self.angular_damping = angular;
        Ok(self)
    }

    /// Set friction and restitution, validating that friction is finite and non-negative
    /// and restitution is finite and within `[0, 1]`.
    ///
    /// # Errors
    /// Friction is negative or not finite, or restitution is outside `[0, 1]` or not finite.
    pub fn with_material(mut self, friction: N, restitution: N) -> Result<Self, BodyError> {
        if !friction.is_finite() || friction < N::ZERO {
            return Err(BodyError::InvalidFriction);
        }
        if !restitution.is_finite() || restitution < N::ZERO || restitution > N::ONE {
            return Err(BodyError::InvalidRestitution);
        }
        self.friction = friction;
        self.restitution = restitution;
        Ok(self)
    }

    /// Mark this body as a sensor (exact overlap reporting only, no solver response).
    pub fn with_sensor(mut self) -> Self {
        self.sensor = true;
        self
    }

    /// The body's shape.
    pub fn shape(&self) -> &BodyShape {
        &self.shape
    }

    /// Everything about the body but its shape.
    pub fn state(&self) -> BodyState {
        self.state
    }

    /// Put another state on the body's shape.
    pub fn set_state(&mut self, state: BodyState) {
        self.state = state;
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.shape.valid() && self.state.is_valid()
    }
}

pub(crate) fn apply_inverse_inertia(turn: Turn, inverse: Inertia, v: Vector3) -> Vector3 {
    turn.rotate(inverse.apply(turn.unrotate(v)))
}

impl StateEncode for Body {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.kind.encode(digest);
        self.shape.encode(digest);
        self.state.encode_rest(digest);
    }
}

impl StateDecode for Body {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let kind = BodyKind::decode(reader)?;
        let shape = BodyShape::decode(reader)?;
        BodyState::decode_rest(kind, reader).map(|state| Self { shape, state })
    }
}

impl StateEncode for BodyKind {
    fn encode(&self, digest: &mut Digest<'_>) {
        let kind: u8 = match self {
            Self::Static => 0,
            Self::Kinematic => 1,
            Self::Dynamic => 2,
        };
        kind.encode(digest);
    }
}

impl StateDecode for BodyKind {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        match u8::decode(reader)? {
            0 => Ok(Self::Static),
            1 => Ok(Self::Kinematic),
            2 => Ok(Self::Dynamic),
            _ => Err(StateDecodeError::Invalid),
        }
    }
}

impl StateEncode for BodyState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.kind.encode(digest);
        self.encode_rest(digest);
    }

    // The step asks this of every body it moves, and a digest is a slow way to ask it.
    fn is_finite(&self) -> bool {
        let vectors = [
            self.centre,
            self.position,
            self.linear,
            self.angular,
            self.force,
            self.torque,
        ];
        let numbers = [
            self.inverse_mass,
            self.linear_damping,
            self.angular_damping,
            self.restitution,
            self.friction,
            self.gravity_scale,
        ];
        let turn = self.turn;
        vectors.into_iter().all(vec_is_finite)
            && numbers.iter().all(N::is_finite)
            && [turn.w, turn.x, turn.y, turn.z].iter().all(N::is_finite)
            && self.inverse_inertia.is_finite()
            && self.settled.is_none_or(|settled| settled.is_finite())
            && self.stillness.is_none_or(|still| {
                still.seconds.is_finite() && vec_is_finite(still.centre) && still.turn.is_finite()
            })
    }
}

impl StateDecode for BodyState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let kind = BodyKind::decode(reader)?;
        Self::decode_rest(kind, reader)
    }
}

/// The bits of a body's one byte of marks.
const SENSOR: u8 = 1;
const UPRIGHT: u8 = 2;

impl BodyState {
    /// Write all but the kind, which goes first and before a body's shape.
    fn encode_rest(&self, digest: &mut Digest<'_>) {
        self.inverse_mass.encode(digest);
        encode_vector(self.centre, digest);
        self.inverse_inertia.encode(digest);
        encode_vector(self.position, digest);
        self.turn.encode(digest);
        encode_vector(self.linear, digest);
        encode_vector(self.angular, digest);
        self.linear_damping.encode(digest);
        self.angular_damping.encode(digest);
        self.restitution.encode(digest);
        self.friction.encode(digest);
        self.gravity_scale.encode(digest);
        let marks = (u8::from(self.sensor) * SENSOR) | (u8::from(self.upright) * UPRIGHT);
        marks.encode(digest);
        encode_vector(self.force, digest);
        encode_vector(self.torque, digest);
        // A settled body nearly always stands as it was left, and then one byte says so.
        match self.settled {
            None => 0_u8.encode(digest),
            Some(settled) if settled == self.placed() => 1_u8.encode(digest),
            Some(settled) => {
                2_u8.encode(digest);
                settled.encode(digest);
            }
        }
        self.stillness.is_some().encode(digest);
        if let Some(stillness) = self.stillness {
            stillness.seconds.encode(digest);
            encode_vector(stillness.centre, digest);
            stillness.turn.encode(digest);
        }
    }
}

impl StateEncode for Placed {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.position, digest);
        self.turn.encode(digest);
        self.linear_damping.encode(digest);
        self.angular_damping.encode(digest);
        self.friction.encode(digest);
        self.restitution.encode(digest);
        self.gravity_scale.encode(digest);
        self.sensor.encode(digest);
    }
}

impl StateDecode for Placed {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let placed = Self {
            position: decode_vector(reader)?,
            turn: Turn::decode(reader)?,
            linear_damping: N::decode(reader)?,
            angular_damping: N::decode(reader)?,
            friction: N::decode(reader)?,
            restitution: N::decode(reader)?,
            gravity_scale: N::decode(reader)?,
            sensor: bool::decode(reader)?,
        };
        if placed.is_finite() {
            Ok(placed)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}

impl BodyState {
    fn decode_rest(kind: BodyKind, reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut body = Self {
            kind,
            inverse_mass: N::decode(reader)?,
            centre: decode_vector(reader)?,
            inverse_inertia: Inertia::decode(reader)?,
            upright: false,
            position: decode_vector(reader)?,
            turn: Turn::decode(reader)?,
            linear: decode_vector(reader)?,
            angular: decode_vector(reader)?,
            linear_damping: N::decode(reader)?,
            angular_damping: N::decode(reader)?,
            restitution: N::decode(reader)?,
            friction: N::decode(reader)?,
            gravity_scale: N::decode(reader)?,
            sensor: false,
            force: Vector3::ZERO,
            torque: Vector3::ZERO,
            settled: None,
            stillness: None,
        };
        let marks = u8::decode(reader)?;
        if marks > SENSOR | UPRIGHT {
            return Err(StateDecodeError::Invalid);
        }
        body.sensor = marks & SENSOR != 0;
        body.upright = marks & UPRIGHT != 0;
        body.force = decode_vector(reader)?;
        body.torque = decode_vector(reader)?;
        body.settled = match u8::decode(reader)? {
            0 => None,
            1 => Some(body.placed()),
            2 => Some(Placed::decode(reader)?),
            _ => return Err(StateDecodeError::Invalid),
        };
        if bool::decode(reader)? {
            let stillness = Stillness {
                seconds: N::decode(reader)?,
                centre: decode_vector(reader)?,
                turn: Turn::decode(reader)?,
            };
            if stillness.seconds < N::ZERO || kind != BodyKind::Dynamic || body.settled.is_some() {
                return Err(StateDecodeError::Invalid);
            }
            body.stillness = Some(stillness);
        }
        let massless = body.kind != BodyKind::Dynamic && body.inverse_mass == N::ZERO;
        let massive = body.kind == BodyKind::Dynamic && body.inverse_mass > N::ZERO;
        if body.is_valid() && (massless || massive) {
            Ok(body)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}
