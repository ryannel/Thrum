//! Rigid bodies in 2D: circles and boxes that fall, bounce, slide, roll and rest.
//!
//! [`BodyStep::step`] advances every body one tick with a soft-constraint solver after
//! Box2D 3's soft step. Every operation on a body's state is the profile's, so the step
//! gives one result on every device. A body's turn is a unit pair, a [`Rotation`],
//! advanced by multiplication and renormalised with a square root: the step calls no
//! sine or cosine.
//!
//! A body is world state, registered by the game as a component. A touching pair's
//! contact points and impulses are world state too, held in [`Contacts`], which the game
//! keeps in its authority resources so that the digest, the undo journal and a baseline
//! cover it. The index the step builds is derived and is rebuilt every tick.
//!
//! The constants assume units near a metre: a contact is allowed 0.005 units of overlap,
//! and the solver pushes an overlap apart at no more than 3 units a second.
use thrum_core::{
    StableId,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
    },
};

mod collide;
mod contacts;
mod math;
mod solver;
pub use contacts::{ContactEvent, ContactEventKind, Contacts};
pub use solver::{BodyStep, StepError};

use math::{add, cross, dot, length, scale, sub, vector};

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

/// A body's one shape, centred on its position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyShape {
    /// A circle of a positive radius.
    Circle {
        /// Radius.
        radius: N,
    },
    /// A box with positive half extents along the body's own axes.
    Box {
        /// Half width and half height.
        half: Vector,
    },
}

impl BodyShape {
    /// The radius of the circle about the centre that holds the shape.
    pub fn bound(self) -> N {
        match self {
            Self::Circle { radius } => radius,
            Self::Box { half } => length(half),
        }
    }
    fn valid(self) -> bool {
        let fine = |n: N| n.is_finite() && n > N::ZERO && n <= N::from_i32(1 << 20);
        match self {
            Self::Circle { radius } => fine(radius),
            Self::Box { half } => fine(half.x) && fine(half.y),
        }
    }
    /// Mass and rotational inertia about the centre for a density.
    fn mass(self, density: N) -> (N, N) {
        match self {
            Self::Circle { radius } => {
                let mass = density * N::literal(std::f32::consts::PI) * radius * radius;
                (mass, mass * radius * radius * math::half())
            }
            Self::Box { half } => {
                let mass = density * N::from_i32(4) * half.x * half.y;
                (
                    mass,
                    mass * (half.x * half.x + half.y * half.y) / N::from_i32(3),
                )
            }
        }
    }
}

/// A body's turn as a unit pair: the cosine and sine of its angle.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Rotation {
    /// Cosine of the angle.
    pub cos: N,
    /// Sine of the angle.
    pub sin: N,
}

impl Default for Rotation {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Rotation {
    /// No turn.
    pub const IDENTITY: Self = Self {
        cos: N::ONE,
        sin: N::ZERO,
    };

    /// The turn that takes the x axis to a direction, or `None` for a zero or invalid direction.
    pub fn from_direction(direction: Vector) -> Option<Self> {
        let size = length(direction);
        (size.is_finite() && size > N::ZERO).then(|| Self {
            cos: direction.x / size,
            sin: direction.y / size,
        })
    }
    /// Turn a vector by this rotation.
    pub fn rotate(self, v: Vector) -> Vector {
        vector(
            self.cos * v.x - self.sin * v.y,
            self.sin * v.x + self.cos * v.y,
        )
    }
    /// Turn a vector back by this rotation.
    pub fn unrotate(self, v: Vector) -> Vector {
        vector(
            self.cos * v.x + self.sin * v.y,
            self.cos * v.y - self.sin * v.x,
        )
    }
    /// This turn followed by `other`.
    pub fn then(self, other: Self) -> Self {
        Self {
            cos: other.cos * self.cos - other.sin * self.sin,
            sin: other.sin * self.cos + other.cos * self.sin,
        }
        .normalised()
    }
    /// Advance by a small angle in radians, renormalised with a square root.
    pub(crate) fn advance(self, angle: N) -> Self {
        Self {
            cos: self.cos - angle * self.sin,
            sin: self.sin + angle * self.cos,
        }
        .normalised()
    }
    fn normalised(self) -> Self {
        let size = (self.cos * self.cos + self.sin * self.sin).sqrt();
        if size > N::ZERO {
            Self {
                cos: self.cos / size,
                sin: self.sin / size,
            }
        } else {
            Self::IDENTITY
        }
    }
}

/// A body: its kind, shape, place, turn, velocities and material.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Body {
    kind: BodyKind,
    shape: BodyShape,
    inverse_mass: N,
    inverse_inertia: N,
    /// Centre.
    pub position: Vector,
    /// Turn.
    pub rotation: Rotation,
    /// Linear velocity, in units a second.
    pub linear: Vector,
    /// Angular velocity, in radians a second, anticlockwise.
    pub angular: N,
    /// Bounce: 0 keeps none of the speed of approach, 1 keeps all of it.
    pub restitution: N,
    /// Friction coefficient; a pair uses the square root of the two products.
    pub friction: N,
    /// Linear damping, per second.
    pub linear_damping: N,
    /// Angular damping, per second.
    pub angular_damping: N,
    /// Share of gravity.
    pub gravity_scale: N,
    /// Force to apply in the next step, cleared by it.
    pub force: Vector,
    /// Torque to apply in the next step, cleared by it.
    pub torque: N,
}

impl Body {
    fn new(kind: BodyKind, shape: BodyShape, density: N) -> Self {
        let (inverse_mass, inverse_inertia) = if kind == BodyKind::Dynamic {
            let (mass, inertia) = shape.mass(density);
            (N::ONE / mass, N::ONE / inertia)
        } else {
            (N::ZERO, N::ZERO)
        };
        Self {
            kind,
            shape,
            inverse_mass,
            inverse_inertia,
            position: Vector::default(),
            rotation: Rotation::IDENTITY,
            linear: Vector::default(),
            angular: N::ZERO,
            restitution: N::ZERO,
            friction: N::literal(0.6),
            linear_damping: N::ZERO,
            angular_damping: N::ZERO,
            gravity_scale: N::ONE,
            force: Vector::default(),
            torque: N::ZERO,
        }
    }
    /// A dynamic body whose mass and inertia follow from its shape and a positive density.
    ///
    /// # Panics
    /// The shape or the density is not positive and finite.
    pub fn dynamic(shape: BodyShape, density: N) -> Self {
        assert!(shape.valid(), "body shape must be positive and finite");
        assert!(
            density.is_finite() && density > N::ZERO,
            "density must be positive"
        );
        Self::new(BodyKind::Dynamic, shape, density)
    }
    /// A body that never moves.
    ///
    /// # Panics
    /// The shape is not positive and finite.
    pub fn fixed(shape: BodyShape) -> Self {
        assert!(shape.valid(), "body shape must be positive and finite");
        Self::new(BodyKind::Static, shape, N::ONE)
    }
    /// A body a rule moves by its velocity, which pushes and is never pushed.
    ///
    /// # Panics
    /// The shape is not positive and finite.
    pub fn kinematic(shape: BodyShape) -> Self {
        assert!(shape.valid(), "body shape must be positive and finite");
        Self::new(BodyKind::Kinematic, shape, N::ONE)
    }
    /// Place the body.
    pub fn at(mut self, position: Vector) -> Self {
        self.position = position;
        self
    }
    /// Turn the body.
    pub fn turned(mut self, rotation: Rotation) -> Self {
        self.rotation = rotation;
        self
    }
    /// Set the bounce.
    pub fn bounce(mut self, restitution: N) -> Self {
        self.restitution = restitution;
        self
    }
    /// Set the friction.
    pub fn with_friction(mut self, friction: N) -> Self {
        self.friction = friction;
        self
    }
    /// Set the linear velocity.
    pub fn moving(mut self, linear: Vector) -> Self {
        self.linear = linear;
        self
    }
    /// The body's kind.
    pub fn kind(&self) -> BodyKind {
        self.kind
    }
    /// The body's shape.
    pub fn shape(&self) -> BodyShape {
        self.shape
    }
    /// Mass, or zero for a static or kinematic body.
    pub fn mass(&self) -> N {
        if self.inverse_mass > N::ZERO {
            N::ONE / self.inverse_mass
        } else {
            N::ZERO
        }
    }
    /// Rotational inertia about the centre, or zero for a static or kinematic body.
    pub fn inertia(&self) -> N {
        if self.inverse_inertia > N::ZERO {
            N::ONE / self.inverse_inertia
        } else {
            N::ZERO
        }
    }
    pub(crate) fn inverse_mass(&self) -> N {
        self.inverse_mass
    }
    pub(crate) fn inverse_inertia(&self) -> N {
        self.inverse_inertia
    }
    /// Change velocity at once by an impulse through the centre. A dynamic body only.
    pub fn apply_impulse(&mut self, impulse: Vector) {
        self.linear = add(self.linear, scale(impulse, self.inverse_mass));
    }
    /// Change velocity at once by an impulse at a world point, which also turns the body.
    pub fn apply_impulse_at(&mut self, impulse: Vector, point: Vector) {
        self.apply_impulse(impulse);
        self.angular =
            self.angular + self.inverse_inertia * cross(sub(point, self.position), impulse);
    }
    /// Add a force through the centre for the next step.
    pub fn apply_force(&mut self, force: Vector) {
        self.force = add(self.force, force);
    }
    /// Add a force at a world point for the next step.
    pub fn apply_force_at(&mut self, force: Vector, point: Vector) {
        self.apply_force(force);
        self.torque = self.torque + cross(sub(point, self.position), force);
    }
    /// The speed of a world point fixed to the body.
    pub fn velocity_at(&self, point: Vector) -> Vector {
        add(
            self.linear,
            math::spin(self.angular, sub(point, self.position)),
        )
    }
    /// Kinetic energy, for tests and witnesses.
    pub fn kinetic_energy(&self) -> N {
        let half = math::half();
        half * self.mass() * dot(self.linear, self.linear)
            + half * self.inertia() * self.angular * self.angular
    }
}

/// One body for a step, with the stable identity that orders it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyEntry {
    /// The entity's stable identity.
    pub id: StableId,
    /// The body.
    pub body: Body,
}

/// The tick and the world's constants for a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Seconds a tick covers.
    pub tick: N,
    /// Sub-steps a tick, part of the rule-set identity.
    pub substeps: u32,
    /// Gravity, in units a second a second.
    pub gravity: Vector,
    /// A pair reports a press in each tick its normal impulse is above this.
    pub report_threshold: N,
    /// Cell size of the derived index.
    pub cell: N,
}

impl Settings {
    /// Four sub-steps, gravity of 10 units a second a second downward, and a report threshold of zero.
    pub fn new(tick: N) -> Self {
        Self {
            tick,
            substeps: 4,
            gravity: vector(N::ZERO, N::from_i32(-10)),
            report_threshold: N::ZERO,
            cell: N::from_i32(2),
        }
    }
}

fn kind_code(kind: BodyKind) -> u8 {
    match kind {
        BodyKind::Static => 0,
        BodyKind::Kinematic => 1,
        BodyKind::Dynamic => 2,
    }
}

impl StateEncode for Body {
    fn encode(&self, digest: &mut Digest<'_>) {
        kind_code(self.kind).encode(digest);
        match self.shape {
            BodyShape::Circle { radius } => {
                0_u8.encode(digest);
                radius.encode(digest);
            }
            BodyShape::Box { half } => {
                1_u8.encode(digest);
                half.encode(digest);
            }
        }
        self.inverse_mass.encode(digest);
        self.inverse_inertia.encode(digest);
        self.position.encode(digest);
        self.rotation.cos.encode(digest);
        self.rotation.sin.encode(digest);
        self.linear.encode(digest);
        self.angular.encode(digest);
        self.restitution.encode(digest);
        self.friction.encode(digest);
        self.linear_damping.encode(digest);
        self.angular_damping.encode(digest);
        self.gravity_scale.encode(digest);
        self.force.encode(digest);
        self.torque.encode(digest);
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
        let shape = match u8::decode(reader)? {
            0 => BodyShape::Circle {
                radius: N::decode(reader)?,
            },
            1 => BodyShape::Box {
                half: Vector::decode(reader)?,
            },
            _ => return Err(StateDecodeError::Invalid),
        };
        let body = Self {
            kind,
            shape,
            inverse_mass: N::decode(reader)?,
            inverse_inertia: N::decode(reader)?,
            position: Vector::decode(reader)?,
            rotation: Rotation {
                cos: N::decode(reader)?,
                sin: N::decode(reader)?,
            },
            linear: Vector::decode(reader)?,
            angular: N::decode(reader)?,
            restitution: N::decode(reader)?,
            friction: N::decode(reader)?,
            linear_damping: N::decode(reader)?,
            angular_damping: N::decode(reader)?,
            gravity_scale: N::decode(reader)?,
            force: Vector::decode(reader)?,
            torque: N::decode(reader)?,
        };
        let turn = body.rotation.cos * body.rotation.cos + body.rotation.sin * body.rotation.sin;
        let moving = kind == BodyKind::Dynamic;
        if !shape.valid()
            || !body.is_finite()
            || (turn - N::ONE).abs() > N::ONE / N::from_i32(1024)
            || (moving != (body.inverse_mass > N::ZERO))
            || body.inverse_mass < N::ZERO
            || body.inverse_inertia < N::ZERO
        {
            return Err(StateDecodeError::Invalid);
        }
        Ok(body)
    }
}
