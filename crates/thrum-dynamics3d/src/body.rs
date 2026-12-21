//! A body: its kind, shape, mass, place, turn, velocities and material.
use std::fmt;

use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::{Shape, Vector3};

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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyShape {
    /// A ball of a radius.
    Sphere {
        /// Radius in metres.
        radius: N,
    },
    /// A box of half extents along the body's axes.
    Cuboid {
        /// Half extents in metres.
        half_extents: Vector3,
    },
}

impl BodyShape {
    /// The distance from the origin to the farthest point of the shape.
    pub(crate) fn reach(self) -> N {
        match self {
            Self::Sphere { radius } => radius,
            Self::Cuboid { half_extents } => half_extents.length(),
        }
    }

    /// `SIM-3D`'s shape at a place and turn, grown by a margin when it is a sphere.
    pub(crate) fn placed(self, origin: Vector3, turn: Turn, grow: N) -> Shape {
        match self {
            Self::Sphere { radius } => Shape::Sphere {
                center: origin,
                radius: radius + grow,
            },
            Self::Cuboid { half_extents } => Shape::Cuboid {
                center: origin,
                half_edges: [
                    turn.rotate(Vector3::new(half_extents.x, N::ZERO, N::ZERO)),
                    turn.rotate(Vector3::new(N::ZERO, half_extents.y, N::ZERO)),
                    turn.rotate(Vector3::new(N::ZERO, N::ZERO, half_extents.z)),
                ],
            },
        }
    }

    fn valid(self) -> bool {
        match self {
            Self::Sphere { radius } => radius.is_finite() && radius > N::ZERO,
            Self::Cuboid { half_extents } => [half_extents.x, half_extents.y, half_extents.z]
                .iter()
                .all(|edge| edge.is_finite() && *edge > N::ZERO),
        }
    }

    /// Volume in cubic metres, with the profile's literal for pi.
    fn volume(self) -> N {
        match self {
            Self::Sphere { radius } => {
                N::from_i32(4) * N::literal(std::f32::consts::PI) * radius * radius * radius
                    / N::from_i32(3)
            }
            Self::Cuboid { half_extents } => {
                N::from_i32(8) * half_extents.x * half_extents.y * half_extents.z
            }
        }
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

fn decode_vector(reader: &mut StateReader<'_>) -> Result<Vector3, StateDecodeError> {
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

/// Why a body was refused when it was made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BodyError {
    /// The mass is zero.
    ZeroMass,
    /// The mass is below zero.
    NegativeMass,
    /// The mass is not a finite number.
    NonFiniteMass,
    /// The density is zero, below zero or not finite.
    InvalidDensity,
    /// The inertia tensor is not finite or not positive definite.
    InvalidInertia,
    /// The centre of mass is not finite.
    InvalidCentre,
    /// A radius or half extent is zero, below zero or not finite.
    InvalidShape,
    /// The place or turn is not finite, or the turn has no direction.
    InvalidPose,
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
            Self::InvalidPose => "body place or turn is not finite",
        })
    }
}

impl std::error::Error for BodyError {}

/// A body: its kind, shape, mass, place, turn, velocities and material.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Body {
    kind: BodyKind,
    shape: BodyShape,
    inverse_mass: N,
    /// Centre of mass in the body's axes.
    centre: Vector3,
    /// Inverse inertia about the centre of mass in the body's axes.
    inverse_inertia: Inertia,
    /// The body's origin, the centre of its shape.
    pub position: Vector3,
    /// The body's turn.
    pub turn: Turn,
    /// Velocity of the centre of mass, in metres a second.
    pub linear: Vector3,
    /// Angular velocity in world axes, in radians a second.
    pub angular: Vector3,
    /// Bounce: 0 keeps none of the speed of approach, 1 keeps all of it.
    pub restitution: N,
    /// Friction coefficient; a pair uses the square root of the two products.
    pub friction: N,
    /// Share of the world's gravity the body falls under.
    pub gravity_scale: N,
    force: Vector3,
    torque: Vector3,
}

impl Body {
    fn new(kind: BodyKind, shape: BodyShape, position: Vector3, turn: Turn) -> Self {
        Self {
            kind,
            shape,
            inverse_mass: N::ZERO,
            centre: Vector3::ZERO,
            inverse_inertia: Inertia::default(),
            position,
            turn,
            linear: Vector3::ZERO,
            angular: Vector3::ZERO,
            restitution: N::ZERO,
            friction: N::literal(0.6),
            gravity_scale: N::ONE,
            force: Vector3::ZERO,
            torque: Vector3::ZERO,
        }
    }

    fn checked(shape: BodyShape, position: Vector3, turn: Turn) -> Result<Turn, BodyError> {
        if !shape.valid() {
            return Err(BodyError::InvalidShape);
        }
        if !vec_is_finite(position) {
            return Err(BodyError::InvalidPose);
        }
        Turn::new(turn.w, turn.x, turn.y, turn.z).ok_or(BodyError::InvalidPose)
    }

    /// A body that never moves.
    ///
    /// # Errors
    /// The shape, place or turn is invalid.
    pub fn fixed(shape: BodyShape, position: Vector3, turn: Turn) -> Result<Self, BodyError> {
        let turn = Self::checked(shape, position, turn)?;
        Ok(Self::new(BodyKind::Static, shape, position, turn))
    }

    /// A body moved by its velocity alone.
    ///
    /// # Errors
    /// The shape, place or turn is invalid.
    pub fn kinematic(shape: BodyShape, position: Vector3, turn: Turn) -> Result<Self, BodyError> {
        let turn = Self::checked(shape, position, turn)?;
        Ok(Self::new(BodyKind::Kinematic, shape, position, turn))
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
        let turn = Self::checked(shape, position, turn)?;
        let mut body = Self::new(BodyKind::Dynamic, shape, position, turn);
        body.inverse_mass = inverse_mass;
        body.centre = mass.centre;
        body.inverse_inertia = inverse_inertia;
        Ok(body)
    }

    /// A dynamic body of a uniform density, its centre of mass at its origin.
    ///
    /// # Errors
    /// The density is invalid, or the shape, place or turn is invalid.
    pub fn solid(
        shape: BodyShape,
        density: N,
        position: Vector3,
        turn: Turn,
    ) -> Result<Self, BodyError> {
        if !density.is_finite() || density <= N::ZERO {
            return Err(BodyError::InvalidDensity);
        }
        if !shape.valid() {
            return Err(BodyError::InvalidShape);
        }
        let mass = density * shape.volume();
        let inertia = match shape {
            BodyShape::Sphere { radius } => Inertia::sphere(mass, radius),
            BodyShape::Cuboid { half_extents } => Inertia::cuboid(mass, half_extents),
        };
        Self::dynamic(
            shape,
            Mass {
                kilograms: mass,
                centre: Vector3::ZERO,
                inertia,
            },
            position,
            turn,
        )
    }

    /// How the body moves.
    pub fn kind(&self) -> BodyKind {
        self.kind
    }

    /// The body's shape.
    pub fn shape(&self) -> BodyShape {
        self.shape
    }

    /// One over the mass, or zero for a body that is not dynamic.
    pub fn inverse_mass(&self) -> N {
        self.inverse_mass
    }

    /// The centre of mass in world coordinates.
    pub fn centre(&self) -> Vector3 {
        self.position + self.turn.rotate(self.centre)
    }

    /// The inverse inertia tensor in world axes, applied to a vector.
    #[must_use]
    pub fn apply_inverse_inertia(&self, v: Vector3) -> Vector3 {
        apply_inverse_inertia(self.turn, self.inverse_inertia, v)
    }

    pub(crate) fn local_centre(&self) -> Vector3 {
        self.centre
    }

    pub(crate) fn local_inverse_inertia(&self) -> Inertia {
        self.inverse_inertia
    }

    pub(crate) fn applied(&self) -> (Vector3, Vector3) {
        (self.force, self.torque)
    }

    pub(crate) fn clear_applied(&mut self) {
        self.force = Vector3::ZERO;
        self.torque = Vector3::ZERO;
    }

    /// Change the velocities at once by an impulse through the centre of mass, in
    /// newton seconds. Does nothing to a body that is not dynamic.
    pub fn apply_impulse(&mut self, impulse: Vector3) {
        self.linear = self.linear + impulse * self.inverse_mass;
    }

    /// Change the velocities at once by an impulse at a point in world coordinates:
    /// `Δv = J/m` and `Δω = I⁻¹(r × J)`, with `r` from the centre of mass.
    pub fn apply_impulse_at(&mut self, impulse: Vector3, point: Vector3) {
        if self.kind != BodyKind::Dynamic {
            return;
        }
        let arm = point - self.centre();
        self.linear = self.linear + impulse * self.inverse_mass;
        self.angular = self.angular + self.apply_inverse_inertia(arm.cross(impulse));
    }

    /// Push with a force at a point in world coordinates for the next step, in newtons.
    pub fn apply_force_at(&mut self, force: Vector3, point: Vector3) {
        if self.kind != BodyKind::Dynamic {
            return;
        }
        let arm = point - self.centre();
        self.force = self.force + force;
        self.torque = self.torque + arm.cross(force);
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.is_finite()
            && self.shape.valid()
            && Turn::new(self.turn.w, self.turn.x, self.turn.y, self.turn.z).is_some()
    }
}

pub(crate) fn apply_inverse_inertia(turn: Turn, inverse: Inertia, v: Vector3) -> Vector3 {
    turn.rotate(inverse.apply(turn.unrotate(v)))
}

impl StateEncode for Body {
    fn encode(&self, digest: &mut Digest<'_>) {
        let kind: u8 = match self.kind {
            BodyKind::Static => 0,
            BodyKind::Kinematic => 1,
            BodyKind::Dynamic => 2,
        };
        kind.encode(digest);
        self.shape.encode(digest);
        self.inverse_mass.encode(digest);
        encode_vector(self.centre, digest);
        self.inverse_inertia.encode(digest);
        encode_vector(self.position, digest);
        self.turn.encode(digest);
        encode_vector(self.linear, digest);
        encode_vector(self.angular, digest);
        self.restitution.encode(digest);
        self.friction.encode(digest);
        self.gravity_scale.encode(digest);
        encode_vector(self.force, digest);
        encode_vector(self.torque, digest);
    }
}

impl StateDecode for Body {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let kind = match u8::decode(reader)? {
            0 => BodyKind::Static,
            1 => BodyKind::Kinematic,
            2 => BodyKind::Dynamic,
            _ => return Err(StateDecodeError::Invalid),
        };
        let body = Self {
            kind,
            shape: BodyShape::decode(reader)?,
            inverse_mass: N::decode(reader)?,
            centre: decode_vector(reader)?,
            inverse_inertia: Inertia::decode(reader)?,
            position: decode_vector(reader)?,
            turn: Turn::decode(reader)?,
            linear: decode_vector(reader)?,
            angular: decode_vector(reader)?,
            restitution: N::decode(reader)?,
            friction: N::decode(reader)?,
            gravity_scale: N::decode(reader)?,
            force: decode_vector(reader)?,
            torque: decode_vector(reader)?,
        };
        let massless = body.kind != BodyKind::Dynamic && body.inverse_mass == N::ZERO;
        let massive = body.kind == BodyKind::Dynamic && body.inverse_mass > N::ZERO;
        if body.is_valid() && (massless || massive) {
            Ok(body)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }
}
