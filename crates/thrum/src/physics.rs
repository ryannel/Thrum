//! Rigid bodies in 2D: a body beside an entity's collider, the step a scene names, and
//! the contacts it reports.
//!
//! The SDK keeps no body state of its own. A body's place, turn, velocities and sleep are
//! in its [`Body2d`] component, and every pair's contact, a contact with the level
//! included, is in a scene resource the step keeps. Both are world state, so the digest,
//! the undo journal, a recording and a late joiner's world image cover them. The step is
//! `thrum-sim2d`'s: [`step`] gathers the bodies and the level, calls it, and writes back.
//! ```
//! use thrum::prelude::*;
//! fn yard(scene: &mut Scene) {
//!     scene.physics2d(Physics2d::gravity(vec2(0, -9.8)));
//!     scene.rules(physics::step);
//! }
//! let _ = Game::new("yard").scene(yard);
//! ```
use std::{any::TypeId, cell::RefCell, sync::Arc};

use thrum_core::{
    StableId,
    profile::{Number as N, StateDecode, StateEncode, Vector},
};
use thrum_sim2d::{
    Shape,
    bodies::{
        Body, BodyEntry, BodyKind, BodyShape, BodyStep, ContactEventKind, Contacts, FixedBodies,
        Rotation, Settings, StepError, StepStats,
    },
};

use crate::{
    Angle, Collider2d, Data, Emit, Entity, Family, Level2d, Num, Query, Res, ResMut, Tick,
    Transform2d, Vec2,
    data::{DataReader, DataWriter, InvalidData, Stored},
    entity::family::Climb,
    space::{Geometry, from_planar, planar},
    transform::Transform as _,
    vec2,
};

mod rigid;

#[doc(hidden)]
pub use rigid::Hooks;
pub(crate) use rigid::{
    MOVED, Moved, Rigid, SETTINGS, Seat, bodies, check_edited, refused, settle_written,
};

/// Stable identities at and above this are the level's pieces, so a body always comes
/// first in a pair it makes with the level.
const LEVEL_BASE: u128 = 1 << 127;

/// How thick a one-way piece is to a body: a thin solid shelf below its top.
const SHELF: N = N::literal(0.1);

/// How a body moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Fixed,
    Kinematic,
    Dynamic,
}

impl Kind {
    fn engine(self) -> BodyKind {
        match self {
            Self::Fixed => BodyKind::Static,
            Self::Kinematic => BodyKind::Kinematic,
            Self::Dynamic => BodyKind::Dynamic,
        }
    }
    fn code(self) -> u8 {
        match self {
            Self::Fixed => 0,
            Self::Kinematic => 1,
            Self::Dynamic => 2,
        }
    }
}

/// A rigid body: how the entity's [`Collider2d`] moves.
///
/// `Body2d::dynamic()` is moved by the step, under gravity, forces and contacts.
/// `Body2d::kinematic()` is moved by a rule, and pushes without being pushed.
/// `Body2d::fixed()` never moves (`static` is a Rust keyword). The collider on the same
/// entity is the body's one shape, centred on the entity.
///
/// A rule changes a body by calling it: each call wakes the body's island, and a mutable
/// borrow that calls nothing wakes nothing, so a settled pile sleeps.
/// ```
/// use thrum::prelude::*;
/// fn rock(at: Vec2) -> impl Spawn {
///     (Transform2d::at(at.x, at.y), Body2d::dynamic().density(2).bounce(0.4), Collider2d::circle(0.5))
/// }
/// let _ = rock(vec2(0, 4));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body2d {
    body: Body,
    kind: Kind,
    /// Whether the body has met its collider: its mass, shape, place and turn are set.
    shaped: bool,
    density: Num,
    /// The mass the game gave, instead of one from the density.
    given_mass: Option<Num>,
    upright: bool,
    /// An acceleration a rule asked for, used and cleared by the next step.
    acceleration: Vec2,
    /// The place and turn in the world that the step last gave the entity through its
    /// `Transform2d`, so the step sees a rule's write as a place that differs from it.
    placed: Vec2,
    turned: Angle,
    /// How the entity stood on what it is attached to when the step last placed the body.
    on: Option<Seat<Transform2d>>,
}

impl Body2d {
    fn of(kind: Kind) -> Self {
        let placeholder = BodyShape::Circle { radius: N::ONE };
        Self {
            body: Body::try_new(kind.engine(), placeholder, N::ONE).expect("a placeholder body"),
            kind,
            shaped: false,
            density: Num::ONE,
            given_mass: None,
            upright: false,
            acceleration: Vec2::ZERO,
            placed: Vec2::ZERO,
            turned: Angle::ZERO,
            on: None,
        }
    }

    /// A body moved by the step, under gravity, forces and contacts.
    /// ```
    /// let _ = thrum::Body2d::dynamic();
    /// ```
    pub fn dynamic() -> Self {
        Self::of(Kind::Dynamic)
    }

    /// A body a rule moves, by its velocity or by writing its `Transform2d`. It pushes
    /// dynamic bodies and is not pushed or slowed by them.
    /// ```
    /// let _ = thrum::Body2d::kinematic();
    /// ```
    pub fn kinematic() -> Self {
        Self::of(Kind::Kinematic)
    }

    /// A static body, which never moves unless a rule writes its `Transform2d`.
    /// ```
    /// let _ = thrum::Body2d::fixed();
    /// ```
    pub fn fixed() -> Self {
        Self::of(Kind::Fixed)
    }

    /// Set the density, which with the collider gives a dynamic body its mass and inertia.
    /// It is 1 unless said.
    /// ```
    /// let _ = thrum::Body2d::dynamic().density(2);
    /// ```
    #[must_use]
    pub fn density(mut self, density: impl Into<Num>) -> Self {
        self.density = density.into();
        self.given_mass = None;
        self.shaped = false;
        self
    }

    /// Set the mass, by setting the density that gives it with the collider.
    /// ```
    /// let _ = thrum::Body2d::dynamic().mass(70);
    /// ```
    #[must_use]
    pub fn mass(mut self, mass: impl Into<Num>) -> Self {
        self.given_mass = Some(mass.into());
        self.shaped = false;
        self
    }

    /// Set the bounce: 0 keeps none of the speed of approach, 1 keeps all of it. What it touches
    /// has a bounce too, and the bouncier of the two decides.
    /// ```
    /// let _ = thrum::Body2d::dynamic().bounce(0.5);
    /// ```
    #[must_use]
    pub fn bounce(mut self, bounce: impl Into<Num>) -> Self {
        self.body.restitution = bounce.into().0;
        self
    }

    /// Set the friction, which is 0.6 unless said. A pair uses the square root of the product of
    /// the two, so one of zero slides on everything.
    /// ```
    /// let _ = thrum::Body2d::dynamic().friction(0.9);
    /// ```
    #[must_use]
    pub fn friction(mut self, friction: impl Into<Num>) -> Self {
        self.body.friction = friction.into().0;
        self
    }

    /// Set the damping of the linear and the angular velocity, per second.
    /// ```
    /// let _ = thrum::Body2d::dynamic().damping(0.1, 0.5);
    /// ```
    #[must_use]
    pub fn damping(mut self, linear: impl Into<Num>, angular: impl Into<Num>) -> Self {
        self.body.linear_damping = linear.into().0;
        self.body.angular_damping = angular.into().0;
        self
    }

    /// Set the body's share of gravity: 0 does not fall, 1 falls as the scene says.
    /// ```
    /// let _ = thrum::Body2d::dynamic().gravity_scale(0);
    /// ```
    #[must_use]
    pub fn gravity_scale(mut self, share: impl Into<Num>) -> Self {
        self.body.gravity_scale = share.into().0;
        self
    }

    /// A dynamic body that never turns, for a character: contacts and forces move it and
    /// do not tip it, and it keeps the turn it was given.
    /// ```
    /// let _ = thrum::Body2d::dynamic().mass(70).upright();
    /// ```
    #[must_use]
    pub fn upright(mut self) -> Self {
        self.upright = true;
        self.shaped = false;
        self.body.angular = N::ZERO;
        self
    }

    /// Leave a ball to friction alone on a moving floor. Without this, what is round rides a
    /// kinematic body as it would roll on a floor that stands still: it stays where it rests on a
    /// platform that swings. A real ball is left behind, with a third of the speed that its
    /// floor gains.
    /// ```
    /// let _ = thrum::Body2d::dynamic().rolls_free();
    /// ```
    #[must_use]
    pub fn rolls_free(mut self) -> Self {
        self.body.rolls_free = true;
        self
    }

    /// Start with a velocity, in units a second.
    /// ```
    /// let _ = thrum::Body2d::dynamic().moving(thrum::vec2(2, 0));
    /// ```
    #[must_use]
    pub fn moving(mut self, velocity: Vec2) -> Self {
        self.body.linear = planar(velocity);
        self.body.went = None;
        self
    }

    /// Start with a spin, in turns a second, anticlockwise.
    /// ```
    /// let _ = thrum::Body2d::dynamic().spinning(0.5);
    /// ```
    #[must_use]
    pub fn spinning(mut self, turns_a_second: impl Into<Num>) -> Self {
        if !self.upright {
            self.body.angular = turns_to_radians(turns_a_second.into().0);
            self.body.went = None;
        }
        self
    }

    /// The velocity, in units a second. That of a kinematic body which a rule moves by writing its
    /// `Transform2d` is how fast it went in the last step.
    /// ```
    /// assert_eq!(thrum::Body2d::dynamic().velocity(), thrum::Vec2::ZERO);
    /// ```
    pub fn velocity(&self) -> Vec2 {
        from_planar(self.body.went.map_or(self.body.linear, |went| went.0))
    }

    /// How fast the moving floor under a dynamic body took it along in the last step, where it stood:
    /// zero on a floor that stands still, in the air, and for a ball that a wall holds back. The
    /// body's own speed over its floor is its velocity less this.
    /// ```
    /// use thrum::prelude::*;
    /// fn steer(ball: &mut Body2d, want: Vec2) {
    ///     let rolls = ball.velocity() - ball.floor_velocity();
    ///     ball.accelerate((want - rolls) * 4);
    /// }
    /// ```
    pub fn floor_velocity(&self) -> Vec2 {
        from_planar(self.body.rides)
    }

    /// The spin, in turns a second, anticlockwise.
    /// ```
    /// assert_eq!(thrum::Body2d::dynamic().spin(), thrum::Num::ZERO);
    /// ```
    pub fn spin(&self) -> Num {
        let went = self.body.went.map_or(self.body.angular, |went| went.1);
        Num(radians_to_turns(went))
    }

    /// The mass of a dynamic body, from its collider and density or as given, or zero for
    /// a kinematic or fixed body. It is right from the spawn, before any step.
    /// ```
    /// fn heavy(body: &thrum::Body2d) -> bool { body.mass_now() > 10 }
    /// ```
    pub fn mass_now(&self) -> Num {
        if self.is_dynamic() {
            self.given_mass.unwrap_or(Num(self.body.mass()))
        } else {
            Num::ZERO
        }
    }

    /// Whether the body sleeps: its island has rested and the step skips it.
    /// ```
    /// assert!(!thrum::Body2d::dynamic().asleep());
    /// ```
    pub fn asleep(&self) -> bool {
        self.body.is_asleep()
    }

    /// Whether the body is dynamic.
    /// ```
    /// assert!(thrum::Body2d::dynamic().is_dynamic());
    /// ```
    pub fn is_dynamic(&self) -> bool {
        self.kind == Kind::Dynamic
    }

    /// Whether the body is kinematic.
    /// ```
    /// assert!(thrum::Body2d::kinematic().is_kinematic());
    /// ```
    pub fn is_kinematic(&self) -> bool {
        self.kind == Kind::Kinematic
    }

    /// Set the velocity, in units a second, and wake the body's island. One of zero stops it, and
    /// what a moving floor gave it is gone too.
    /// ```
    /// fn hop(body: &mut thrum::Body2d) { body.set_velocity(thrum::vec2(0, 5)); }
    /// ```
    pub fn set_velocity(&mut self, velocity: Vec2) {
        self.body.wake();
        if velocity == Vec2::ZERO {
            self.body.rides = Vector::default();
        }
        self.body.linear = planar(velocity);
        self.body.went = None;
    }

    /// Set the spin, in turns a second, and wake the body's island. An upright body
    /// keeps no spin.
    /// ```
    /// fn twirl(body: &mut thrum::Body2d) { body.set_spin(1); }
    /// ```
    pub fn set_spin(&mut self, turns_a_second: impl Into<Num>) {
        self.body.wake();
        if !self.upright {
            self.body.angular = turns_to_radians(turns_a_second.into().0);
            self.body.went = None;
        }
    }

    /// Push a dynamic body through its centre for the next step, and wake its island.
    /// ```
    /// fn blow(body: &mut thrum::Body2d) { body.push(thrum::vec2(3, 0)); }
    /// ```
    pub fn push(&mut self, force: Vec2) {
        if self.kind == Kind::Dynamic {
            self.body.apply_force(planar(force));
        } else {
            self.body.wake();
        }
    }

    /// Push a dynamic body at a world point for the next step, which also turns it, and
    /// wake its island.
    /// ```
    /// fn shove(body: &mut thrum::Body2d, at: thrum::Vec2) { body.push_at(thrum::vec2(3, 0), at); }
    /// ```
    pub fn push_at(&mut self, force: Vec2, point: Vec2) {
        if self.kind == Kind::Dynamic {
            self.body.apply_force_at(planar(force), planar(point));
            self.body.torque = if self.upright {
                N::ZERO
            } else {
                self.body.torque
            };
        } else {
            self.body.wake();
        }
    }

    /// Change a dynamic body's velocity at once by an impulse through its centre, and wake
    /// its island.
    /// ```
    /// fn kick(body: &mut thrum::Body2d) { body.impulse(thrum::vec2(0, 6)); }
    /// ```
    pub fn impulse(&mut self, impulse: Vec2) {
        if self.kind == Kind::Dynamic {
            self.body.apply_impulse(planar(impulse));
        } else {
            self.body.wake();
        }
    }

    /// Change a dynamic body's velocity at once by an impulse at a world point, which also
    /// turns it, and wake its island.
    /// ```
    /// fn strike(body: &mut thrum::Body2d, at: thrum::Vec2) { body.impulse_at(thrum::vec2(4, 0), at); }
    /// ```
    pub fn impulse_at(&mut self, impulse: Vec2, point: Vec2) {
        if self.kind == Kind::Dynamic {
            self.body.apply_impulse_at(planar(impulse), planar(point));
        } else {
            self.body.wake();
        }
    }

    /// Accelerate a dynamic body in the next step, whatever its mass, as gravity does, and
    /// wake its island. A well that pulls reads no mass.
    /// ```
    /// fn pull(body: &mut thrum::Body2d) { body.accelerate(thrum::vec2(-1, 0)); }
    /// ```
    pub fn accelerate(&mut self, acceleration: Vec2) {
        self.body.wake();
        if self.kind == Kind::Dynamic {
            self.acceleration += acceleration;
        }
    }

    /// Wake the body's island.
    /// ```
    /// fn rouse(body: &mut thrum::Body2d) { body.wake(); }
    /// ```
    pub fn wake(&mut self) {
        self.body.wake();
    }
}

impl Body2d {
    /// The density that gives the body its mass in a shape.
    fn density_as(&self, shape: BodyShape) -> N {
        match self.given_mass {
            Some(mass) if self.is_dynamic() => {
                let unit = Body::try_new(BodyKind::Dynamic, shape, N::ONE)
                    .map_or(N::ONE, |body| body.mass());
                mass.0 / unit
            }
            _ => self.density.0,
        }
    }

    /// The body with the shape its entity has in this tick, where it stood.
    fn shaped_as(&self, shape: BodyShape) -> Body {
        let old = self.body;
        let Ok(made) = Body::try_new(self.kind.engine(), shape, self.density_as(shape)) else {
            return old;
        };
        let mut body = made
            .at(old.position)
            .turned(old.rotation)
            .bounce(old.restitution)
            .with_friction(old.friction)
            .moving(old.linear);
        body.angular = old.angular;
        body.force = old.force;
        body.torque = if self.upright { N::ZERO } else { old.torque };
        body.linear_damping = old.linear_damping;
        body.angular_damping = old.angular_damping;
        body.gravity_scale = old.gravity_scale;
        body.rolls_free = old.rolls_free;
        body.rides = old.rides;
        body.went = old.went;
        if self.upright { body.upright() } else { body }
    }

    /// Take a body of no size out of the world, at the place its entity has. Nothing that was asked
    /// of it is saved up for when it is back.
    fn leave(&mut self, at: Transform2d, geometry: Geometry) {
        self.body.position = planar(at.position);
        self.body.rotation = rotation_of(at.turn, geometry);
        self.body.force = Vector::default();
        self.body.torque = N::ZERO;
        if self.kind == Kind::Dynamic {
            self.body.linear = Vector::default();
            self.body.angular = N::ZERO;
            self.body.rides = Vector::default();
        }
        self.body.went = None;
        self.acceleration = Vec2::ZERO;
        self.placed = at.position;
        self.turned = at.turn;
        self.on = None;
    }

    /// Whether a fixed body's collider changed since the last step.
    pub(crate) fn support_changed(&self) -> bool {
        self.kind == Kind::Fixed && self.acceleration != Vec2::ZERO
    }
}

impl Rigid for Body2d {
    type Collider = Collider2d;
    type Transform = Transform2d;
    const REMEDY: &'static str =
        "Give a Body2d a Collider2d centred on its entity, and a polygon a Body2d.";

    fn fault(body: Option<Self>, collider: Option<Collider2d>, _: Transform2d) -> Option<String> {
        let mass = |body: Self| body.is_dynamic() && body.given_mass.unwrap_or(body.density) <= 0;
        fault(body.is_some(), collider).or_else(|| {
            let light = body.is_some_and(mass);
            light.then(|| String::from("a Body2d whose density or mass is not above zero"))
        })
    }

    fn shaped_by(mut self, collider: Collider2d, at: Transform2d) -> Self {
        // One of no size stays as it is until the step meets it with one.
        let Some(shape) = shape_at(collider.geometry(), at.scale) else {
            return self;
        };
        if Body::try_new(self.kind.engine(), shape, self.density_as(shape)).is_err() {
            return self;
        }
        let mut body = self.shaped_as(shape);
        body.position = planar(at.position);
        body.rotation = rotation_of(at.turn, collider.geometry());
        self.body = body;
        self.shaped = true;
        self.placed = at.position;
        self.turned = at.turn;
        self.on = None;
        self
    }

    /// The solver's place and the transform it was last seen at stay as they are, so the step
    /// still sees a transform edited in the same tick.
    fn reshaped_by(
        mut self,
        old_collider: Option<Collider2d>,
        collider: Collider2d,
        at: Transform2d,
    ) -> Self {
        let Some(shape) = shape_at(collider.geometry(), at.scale) else {
            return self;
        };
        if Body::try_new(self.kind.engine(), shape, self.density_as(shape)).is_err() {
            return self;
        }
        let mut body = self.shaped_as(shape);
        if let Some(prev) = old_collider
            && quarter(prev.geometry()) != quarter(collider.geometry())
        {
            let turn = angle_of(body.rotation, prev.geometry());
            body.rotation = rotation_of(turn, collider.geometry());
        }
        self.body = body;
        self.shaped = true;
        if self.kind == Kind::Fixed {
            self.mark_support_changed();
        }
        self
    }

    /// Mark a fixed body's shape as changed so the next step wakes sleeping islands
    /// previously resting on it or newly overlapped by it. Uses `acceleration`, which
    /// fixed bodies do not otherwise use and `physics::step` clears each tick.
    fn mark_support_changed(&mut self) {
        if self.kind == Kind::Fixed {
            self.acceleration = vec2(1, 0);
        }
    }

    fn needs_shaping(&self, old: &Self, _: Collider2d, _: Transform2d) -> bool {
        !self.shaped
            || self.kind != old.kind
            || !self.placed.same_encoding(&old.placed)
            || !self.turned.same_encoding(&old.turned)
    }

    fn matches_collider(&self, collider: Collider2d, at: Transform2d) -> bool {
        shape_at(collider.geometry(), at.scale).is_none_or(|shape| self.body.shape() == shape)
    }
}

fn turns_to_radians(turns: N) -> N {
    turns * N::from_i32(2) * N::literal(std::f32::consts::PI)
}

fn radians_to_turns(radians: N) -> N {
    radians / (N::from_i32(2) * N::literal(std::f32::consts::PI))
}

/// A collider's geometry as a body's shape. A capsule stands up the entity's y axis, and
/// the step's lies along a body's own x axis, so the body is turned a quarter more.
pub(crate) fn body_shape(geometry: Geometry) -> Result<BodyShape, String> {
    let shape = match geometry {
        Geometry::Circle(radius) => BodyShape::Circle { radius: radius.0 },
        Geometry::Rect(half) => BodyShape::Box { half: planar(half) },
        Geometry::Capsule(radius, half) => BodyShape::Capsule {
            half_length: half.0,
            radius: radius.0,
        },
        Geometry::Polygon(points, count) => {
            if usize::from(count) > points.len() {
                return Err(format!("a polygon of {count} points, more than eight"));
            }
            let points: Vec<Vector> = points[..usize::from(count)]
                .iter()
                .map(|&point| planar(point))
                .collect();
            BodyShape::polygon(&points).map_err(|error| format!("{error}"))?
        }
    };
    if let BodyShape::Capsule { half_length, .. } = shape
        && half_length <= N::ZERO
    {
        // A capsule no longer than it is wide is a circle.
        return Ok(BodyShape::Circle {
            radius: match geometry {
                Geometry::Capsule(radius, _) => radius.0,
                _ => unreachable!("matched a capsule"),
            },
        });
    }
    Ok(shape)
}

fn quarter(geometry: Geometry) -> bool {
    matches!(geometry, Geometry::Capsule(_, half) if half > Num::ZERO)
}

/// The body's turn for an entity's turn.
fn rotation_of(turn: Angle, geometry: Geometry) -> Rotation {
    let direction = turn.direction();
    let along = if quarter(geometry) {
        vec2(-direction.y, direction.x)
    } else {
        direction
    };
    Rotation::from_direction(planar(along)).unwrap_or(Rotation::IDENTITY)
}

/// The entity's turn for a body's turn.
fn angle_of(rotation: Rotation, geometry: Geometry) -> Angle {
    let (cos, sin) = (Num(rotation.cos), Num(rotation.sin));
    if quarter(geometry) {
        Angle::of(vec2(sin, -cos))
    } else {
        Angle::of(vec2(cos, sin))
    }
}

impl Data for Body2d {
    fn rigid() -> Option<&'static Hooks> {
        const HOOKS: Hooks = Hooks::of::<Body2d>();
        Some(&HOOKS)
    }

    const SCHEMA: &'static str = "thrum::physics::Body2d(thrum-sim2d body, kind, shaped, density, mass, upright, acceleration, placed, turned, on)";
    const MAX_ENCODED_BYTES: usize = 512;

    fn same_encoding(&self, other: &Self) -> bool {
        let digest = |body: &Self| {
            let mut digest = thrum_core::profile::Digest::default();
            body.write(&mut DataWriter::new(&mut digest));
            digest.finish()
        };
        digest(self) == digest(other)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.body.encode(writer.digest);
        self.kind.code().write(writer);
        self.shaped.write(writer);
        self.density.write(writer);
        // No dynamic body has a mass of zero, so zero says that none was given.
        self.given_mass.unwrap_or(Num::ZERO).write(writer);
        self.upright.write(writer);
        self.acceleration.write(writer);
        self.placed.write(writer);
        self.turned.write(writer);
        self.on.write(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let body = Body::decode(reader.0).map_err(|_| InvalidData)?;
        let kind = match u8::read(reader)? {
            0 => Kind::Fixed,
            1 => Kind::Kinematic,
            2 => Kind::Dynamic,
            _ => return Err(InvalidData),
        };
        if body.kind() != kind.engine() {
            return Err(InvalidData);
        }
        Ok(Self {
            body,
            kind,
            shaped: reader.field("shaped")?,
            density: reader.field("density")?,
            given_mass: Some(reader.field("given_mass")?).filter(|&mass| mass != Num::ZERO),
            upright: reader.field("upright")?,
            acceleration: reader.field("acceleration")?,
            placed: reader.field("placed")?,
            turned: reader.field("turned")?,
            on: reader.field("on")?,
        })
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::json!({
            "kind": match self.kind {
                Kind::Fixed => "fixed",
                Kind::Kinematic => "kinematic",
                Kind::Dynamic => "dynamic",
            },
            "asleep": self.asleep(),
            "velocity": self.velocity().dev_read(),
            "spin": self.spin().dev_read(),
            "mass": self.mass_now().dev_read(),
            "upright": self.upright,
            "bounce": Num(self.body.restitution).dev_read(),
            "friction": Num(self.body.friction).dev_read(),
            "rolls_free": self.body.rolls_free,
            "floor_velocity": self.floor_velocity().dev_read(),
        })
    }
}
impl crate::Component for Body2d {}
impl crate::data::WritableComponent for Body2d {}
impl crate::data::FrameComponent for Body2d {}

/// What the step steps with: gravity and the report threshold, which a rule may change,
/// and the sub-steps, which the scene sets.
///
/// A scene sets it with one line, `scene.physics2d(..)`. A scene that names the step and
/// sets nothing gets gravity of 9.81 units a second a second downward, four sub-steps and
/// no threshold, and with no threshold no press is reported.
/// ```
/// use thrum::prelude::*;
/// fn field(scene: &mut Scene) {
///     scene.physics2d(Physics2d::gravity(vec2(0, -2)).report_above(6));
///     scene.rules(physics::step);
/// }
/// let _ = Game::new("Field").scene(field).test().unwrap();
/// ```
#[derive(crate::Resource, Copy)]
pub struct Physics2d {
    gravity: Vec2,
    report_above: Option<Num>,
    substeps: u8,
}

impl Default for Physics2d {
    fn default() -> Self {
        Self {
            gravity: vec2(0, -9.81),
            report_above: None,
            substeps: 4,
        }
    }
}

impl Physics2d {
    /// Gravity in units a second a second, four sub-steps and no report threshold.
    /// ```
    /// let _ = thrum::Physics2d::gravity(thrum::vec2(0, -9.81));
    /// ```
    pub fn gravity(gravity: Vec2) -> Self {
        Self {
            gravity,
            ..Self::default()
        }
    }

    /// Report a pressed contact in each tick a pair's normal impulse is above this.
    /// ```
    /// let _ = thrum::Physics2d::default().report_above(20);
    /// ```
    #[must_use]
    pub fn report_above(mut self, impulse: impl Into<Num>) -> Self {
        self.report_above = Some(impulse.into());
        self
    }

    /// Set the sub-steps a tick, 1 to 64; part of the rule set, so no rule changes it.
    /// ```
    /// let _ = thrum::Physics2d::default().substeps(8);
    /// ```
    #[must_use]
    pub fn substeps(mut self, substeps: u8) -> Self {
        self.substeps = substeps.clamp(1, 64);
        self
    }

    /// The gravity the step uses.
    /// ```
    /// assert_eq!(thrum::Physics2d::default().gravity_now(), thrum::vec2(0, -9.81));
    /// ```
    pub fn gravity_now(&self) -> Vec2 {
        self.gravity
    }

    /// Change the gravity from the next step.
    /// ```
    /// fn flip(mut physics: thrum::ResMut<'_, thrum::Physics2d>) { physics.set_gravity(thrum::vec2(0, 9.81)); }
    /// ```
    pub fn set_gravity(&mut self, gravity: Vec2) {
        self.gravity = gravity;
    }

    /// The report threshold, if the scene set one.
    /// ```
    /// assert_eq!(thrum::Physics2d::default().report_above_now(), None);
    /// ```
    pub fn report_above_now(&self) -> Option<Num> {
        self.report_above
    }

    /// Change the report threshold from the next step.
    /// ```
    /// fn louder(mut physics: thrum::ResMut<'_, thrum::Physics2d>) { physics.set_report_above(30); }
    /// ```
    pub fn set_report_above(&mut self, impulse: impl Into<Num>) {
        self.report_above = Some(impulse.into());
    }

    /// The sub-steps a tick.
    /// ```
    /// assert_eq!(thrum::Physics2d::default().substeps_now(), 4);
    /// ```
    pub fn substeps_now(&self) -> u8 {
        self.substeps
    }

    /// Keep the scene's sub-step count when a rule replaces the whole resource.
    pub(crate) fn keep_substeps(&mut self, substeps: u8) {
        self.substeps = substeps;
    }
}

/// Every pair's contact, the level's included: the step's own world state. Beside it is what
/// the last step did, for a person or an agent to read, which is not part of the world.
/// ```
/// fn kept(contacts: &thrum::physics::PhysicsContacts) -> bool {
///     *contacts == thrum::physics::PhysicsContacts::default()
/// }
/// ```
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct PhysicsContacts {
    contacts: Contacts,
    last: StepStats,
}
impl PhysicsContacts {
    fn of(contacts: Contacts) -> Self {
        Self {
            contacts,
            last: StepStats::default(),
        }
    }
}
impl Default for PhysicsContacts {
    fn default() -> Self {
        Self::of(Contacts::editable())
    }
}
impl PartialEq for PhysicsContacts {
    fn eq(&self, other: &Self) -> bool {
        self.contacts == other.contacts
    }
}

impl Data for PhysicsContacts {
    fn provided() -> Option<Self> {
        Some(Self::default())
    }

    const SCHEMA: &'static str = "thrum::physics::PhysicsContacts(editable thrum-sim2d contacts)";

    fn same_encoding(&self, other: &Self) -> bool {
        let digest = |contacts: &Self| {
            let mut digest = thrum_core::profile::Digest::default();
            contacts.contacts.encode(&mut digest);
            digest.finish()
        };
        digest(self) == digest(other)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.contacts.encode(writer.digest);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Contacts::decode(reader.0)
            .map(Self::of)
            .map_err(|_| InvalidData)
    }

    /// What the last step did and each touching pair, the hardest pressed first.
    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let last = &self.last;
        let mut pairs: Vec<Resting> = Vec::new();
        let loads = self.contacts.touching_loads();
        for ((a, b), (points, impulse)) in self.contacts.touching_pairs().zip(loads) {
            let impulse = f32::from_bits(impulse.to_bits());
            Resting::add(&mut pairs, (Entity(a.0), entity_of(b)), points, impulse);
        }
        serde_json::json!({
            "last_step": {
                "awake": last.awake, "asleep": last.asleep, "woke": last.woke, "slept": last.slept,
                "contacts": last.solved,
                "deepest_overlap": Num(last.deepest).dev_read(),
            },
            "resting": Resting::read(pairs),
        })
    }
}
impl crate::Resource for PhysicsContacts {}

/// A touching pair as the dev link reads it.
#[cfg(feature = "dev")]
pub(crate) struct Resting {
    pair: (Entity, Option<Entity>),
    points: usize,
    impulse: f32,
}

#[cfg(feature = "dev")]
impl Resting {
    /// The most pairs one read lists.
    const LISTED: usize = 32;

    /// Add a contact to the pair it is part of, which is the last one if it is known.
    pub(crate) fn add(
        pairs: &mut Vec<Self>,
        pair: (Entity, Option<Entity>),
        points: usize,
        impulse: f32,
    ) {
        match pairs.last_mut() {
            Some(last) if last.pair == pair => {
                last.points += points;
                last.impulse += impulse;
            }
            _ => pairs.push(Self {
                pair,
                points,
                impulse,
            }),
        }
    }

    /// An entity by the name that the tools take.
    pub(crate) fn id(entity: Entity) -> crate::dev::FieldValue {
        format!("{:032x}", entity.0).into()
    }

    pub(crate) fn read(mut pairs: Vec<Self>) -> crate::dev::FieldValue {
        pairs.sort_by(|a, b| b.impulse.total_cmp(&a.impulse));
        let hardest = pairs.iter().take(Self::LISTED).map(|resting| {
            let (a, b) = resting.pair;
            let b = b.map_or_else(|| "level".into(), Self::id);
            serde_json::json!({
                "a": Self::id(a), "b": b, "points": resting.points, "impulse": resting.impulse,
            })
        });
        serde_json::json!({"pairs": pairs.len(), "hardest": hardest.collect::<Vec<_>>()})
    }
}

/// What happened to a pair in a tick.
/// ```
/// fn touching(kind: thrum::ContactKind) -> bool { kind != thrum::ContactKind::Ended }
/// ```
#[derive(Data, Copy, Eq)]
pub enum ContactKind {
    /// The pair began to touch.
    /// ```
    /// fn began(contact: &thrum::Contact2d) -> bool { contact.kind == thrum::ContactKind::Began }
    /// ```
    Began,
    /// The pair's normal impulse in the tick was above the scene's report threshold.
    /// ```
    /// fn pressed(contact: &thrum::Contact2d) -> bool { contact.kind == thrum::ContactKind::Pressed }
    /// ```
    Pressed,
    /// The pair stopped touching, or one of them is gone.
    /// ```
    /// fn ended(contact: &thrum::Contact2d) -> bool { contact.kind == thrum::ContactKind::Ended }
    /// ```
    Ended,
}

/// A contact the step reported, read with `Events<Contact2d>` in a rule after the step.
///
/// `a` is the entity with the lower identity and `b` the other, or `None` where `a` met
/// the level. Each carries a point, the normal from `a`, the speed of approach and the
/// normal impulse of the tick, so `impulse` is how hard the two met on any kind.
/// ```
/// use thrum::prelude::*;
/// fn hard(contacts: Events<'_, Contact2d>) -> usize {
///     contacts.read().filter(|c| c.kind == ContactKind::Pressed && c.impulse > 6).count()
/// }
/// ```
#[derive(crate::Event, Copy)]
pub struct Contact2d {
    /// What happened.
    /// ```
    /// fn kind(contact: &thrum::Contact2d) -> thrum::ContactKind { contact.kind }
    /// ```
    pub kind: ContactKind,
    /// The entity with the lower identity.
    /// ```
    /// fn first(contact: &thrum::Contact2d) -> thrum::Entity { contact.a }
    /// ```
    pub a: Entity,
    /// The other entity, or `None` where `a` met the level.
    /// ```
    /// fn on_level(contact: &thrum::Contact2d) -> bool { contact.b.is_none() }
    /// ```
    pub b: Option<Entity>,
    /// The middle of the contact points, or zero for an end with no contact left.
    /// ```
    /// fn at(contact: &thrum::Contact2d) -> thrum::Vec2 { contact.point }
    /// ```
    pub point: Vec2,
    /// The normal from `a` toward `b`, or zero for an end with no contact left.
    /// ```
    /// fn from_a(contact: &thrum::Contact2d) -> thrum::Vec2 { contact.normal }
    /// ```
    pub normal: Vec2,
    /// The speed of approach along the normal. Never negative.
    /// ```
    /// fn struck(contact: &thrum::Contact2d) -> bool { contact.speed > 3 }
    /// ```
    pub speed: Num,
    /// The normal impulse the pair exchanged in the tick.
    /// ```
    /// fn hard(contact: &thrum::Contact2d) -> bool { contact.impulse > 6 }
    /// ```
    pub impulse: Num,
}

impl Contact2d {
    /// The one or two entities.
    /// ```
    /// fn both(contact: &thrum::Contact2d) -> usize { contact.entities().count() }
    /// ```
    pub fn entities(&self) -> impl Iterator<Item = Entity> + use<> {
        std::iter::once(self.a).chain(self.b)
    }

    /// Whether an entity is one of the pair.
    /// ```
    /// fn mine(contact: &thrum::Contact2d, me: thrum::Entity) -> bool { contact.involves(me) }
    /// ```
    pub fn involves(&self, entity: Entity) -> bool {
        self.a == entity || self.b == Some(entity)
    }

    /// The entity `me` met, or `None` where it met the level or is not in the pair.
    /// ```
    /// fn partner(contact: &thrum::Contact2d, me: thrum::Entity) -> Option<thrum::Entity> { contact.other(me) }
    /// ```
    pub fn other(&self, me: Entity) -> Option<Entity> {
        if self.a == me {
            self.b
        } else if self.b == Some(me) {
            Some(self.a)
        } else {
            None
        }
    }
}

thread_local! {
    /// Reusable work buffers for the step. They hold nothing a later tick depends on.
    static SCRATCH: RefCell<Scratch> = RefCell::new(Scratch::default());
}

#[derive(Default)]
struct Scratch {
    step: BodyStep,
    entries: Vec<BodyEntry>,
    level: LevelBodies,
    events: Vec<thrum_sim2d::bodies::ContactEvent>,
    carried: Vec<Carried>,
    /// The bodies whose entities are attached to others, in entity order.
    attached: Vec<Attached>,
    /// Each body's shape by its place among the bodies, with the geometry and scale it came from.
    shapes: Vec<(Geometry, Num, Option<BodyShape>)>,
    /// The places among the bodies of those that have no size in this tick.
    gone: Vec<usize>,
    places: Climb<Transform2d>,
}

/// A body whose entity is attached to another. The step moves it in the world, as it does every
/// body, and its transform is relative to its parent.
#[derive(Clone, Copy)]
struct Attached {
    /// Its place among the bodies.
    row: usize,
    /// Its place among those in the step, or `None` for one of no size.
    rank: Option<usize>,
    entity: Entity,
    parent: Entity,
    /// Where its parent stood when the step began.
    onto: Transform2d,
    /// Where its own transform had it when the step began.
    position: Vector,
    rotation: Rotation,
}

impl Attached {
    /// Its own transform as the step leaves it, relative to its parent at `onto`.
    fn settle(
        &self,
        body: &mut Body,
        mut own: Transform2d,
        onto: Transform2d,
        geometry: Geometry,
    ) -> Seat<Transform2d> {
        let kinematic = body.kind() == BodyKind::Kinematic;
        let carried = onto != self.onto;
        let went = body.position != self.position;
        // The solver's rounding alone does not turn a body that has no spin.
        let spun = body.rotation != self.rotation && !(kinematic && body.angular == N::ZERO);
        if went || spun || carried {
            let mut local = onto.local(Transform2d {
                position: from_planar(body.position),
                turn: angle_of(body.rotation, geometry),
                ..onto.compose(own)
            });
            if kinematic {
                // By the way it went, so that what the world's numbers round off far from the
                // origin does not add up on a parent that travels for an hour.
                let way = from_planar(body.position) - from_planar(self.position);
                let way = (Angle::ZERO - onto.turn).rotate(way);
                local.position = own.position + vec2(way.x / onto.scale, way.y / onto.scale);
            }
            // Under a parent scaled to nothing a body has no place to write.
            if Stored(local).is_finite() {
                if went || carried {
                    own.position = local.position;
                }
                if (spun || carried) && !body.is_upright() {
                    own.turn = local.turn;
                }
            }
        }
        if carried && body.is_upright() {
            body.rotation = rotation_of(onto.compose(own).turn, geometry);
        }
        Seat {
            parent: self.parent,
            onto,
            own,
        }
    }

    /// Give the entity what the step made of its body, if it was in the step, with its parent at
    /// `onto`. Returns its own transform.
    fn write(
        &self,
        stepped: Option<Body>,
        bodies: &mut Query<'_, (Entity, &mut Body2d, &mut Transform2d, &Collider2d)>,
        onto: Transform2d,
    ) -> Transform2d {
        let row = bodies.get_mut(self.entity);
        let (_, body2d, at, collider) = row.expect("a body the step was given");
        let Some(stepped) = stepped else {
            body2d.leave(onto.compose(*at), collider.geometry());
            return *at;
        };
        body2d.body = stepped;
        let seat = self.settle(&mut body2d.body, *at, onto, collider.geometry());
        if seat.own != *at {
            *at = seat.own;
        }
        let stands = seat.place();
        body2d.placed = stands.position;
        body2d.turned = stands.turn;
        body2d.on = Some(seat);
        seat.own
    }
}

/// A kinematic body that a rule moved by writing its transform, or that went with its parent: the
/// step carries it across the tick and it ends exactly there.
#[derive(Clone, Copy)]
struct Carried {
    rank: usize,
    position: Vector,
    rotation: Rotation,
    linear: Vector,
    angular: N,
}

/// The static bodies of a level, for as long as the level stays as it is.
#[derive(Default)]
struct LevelBodies {
    /// Which level they are of, and its pieces.
    of: (u64, Vec<u64>),
    bodies: FixedBodies,
}

impl LevelBodies {
    fn follow(&mut self, level: &Level2d<'_>) {
        let (made, pieces) = level.fixed_from();
        if (self.of.0, self.of.1.as_slice()) != (made, pieces) {
            let mut entries = Vec::new();
            level_bodies(level, &mut entries);
            level.look_at(entries.len());
            self.bodies = FixedBodies::new(entries);
            self.of = (made, pieces.to_vec());
        }
    }
}

/// The level's fixed collision as static bodies: every solid piece on every layer.
fn level_bodies(level: &Level2d<'_>, entries: &mut Vec<BodyEntry>) {
    for (index, shape, feel, one_way) in level.fixed_shapes() {
        let id = StableId(LEVEL_BASE + index);
        let body = match shape {
            Shape::Box { minimum, maximum } => {
                let (bottom, top) = if one_way {
                    (maximum.y - SHELF, maximum.y)
                } else {
                    (minimum.y, maximum.y)
                };
                let half = Vector {
                    x: (maximum.x - minimum.x) / N::from_i32(2),
                    y: (top - bottom) / N::from_i32(2),
                };
                let centre = Vector {
                    x: minimum.x + half.x,
                    y: bottom + half.y,
                };
                Body::try_new(BodyKind::Static, BodyShape::Box { half }, N::ONE)
                    .map(|body| body.at(centre))
            }
            Shape::Capsule { start, end, radius } => {
                let along = Vector {
                    x: end.x - start.x,
                    y: end.y - start.y,
                };
                let length = (along.x * along.x + along.y * along.y).sqrt();
                let half_length = length / N::from_i32(2);
                let centre = Vector {
                    x: start.x + along.x / N::from_i32(2),
                    y: start.y + along.y / N::from_i32(2),
                };
                let radius = radius.max(SHELF / N::from_i32(2));
                let rotation = Rotation::from_direction(along).unwrap_or(Rotation::IDENTITY);
                let shape = if half_length > N::ZERO {
                    BodyShape::Capsule {
                        half_length,
                        radius,
                    }
                } else {
                    BodyShape::Circle { radius }
                };
                Body::try_new(BodyKind::Static, shape, N::ONE)
                    .map(|body| body.at(centre).turned(rotation))
            }
            Shape::Circle { centre, radius } => {
                Body::try_new(BodyKind::Static, BodyShape::Circle { radius }, N::ONE)
                    .map(|body| body.at(centre))
            }
        };
        if let Ok(body) = body {
            let body = body.with_friction(feel.friction.0).bounce(feel.bounce.0);
            entries.push(BodyEntry::new(id, body));
        }
    }
}

fn entity_of(id: StableId) -> Option<Entity> {
    (id.0 < LEVEL_BASE).then_some(Entity(id.0))
}

/// The rigid-body step, named once in a scene's rules: `scene.rules((forces,
/// physics::step, contacts))`. Forces a rule applies before it act in the same tick, and
/// a rule after it reads that tick's [`Contact2d`]s. It moves every body a tick, meets
/// the level's solid pieces, and writes each body's place and turn to its entity's
/// `Transform2d`.
/// ```
/// use thrum::prelude::*;
/// fn fall(scene: &mut Scene) {
///     scene.on_enter(|mut entities: Entities<'_>| {
///         entities.spawn((Transform2d::at(0, 5), Body2d::dynamic(), Collider2d::circle(0.5)));
///     });
///     scene.rules(physics::step);
/// }
/// let mut game = Game::new("Fall").scene(fall).test().unwrap();
/// game.step().unwrap();
/// ```
/// # Errors
/// A body is outside the world or is not a finite number.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn step(
    mut bodies: Query<'_, (Entity, &mut Body2d, &mut Transform2d, &Collider2d)>,
    physics: Res<'_, Physics2d>,
    mut contacts: ResMut<'_, PhysicsContacts>,
    mut events: Emit<'_, Contact2d>,
    around: Around<'_>,
    tick: Tick,
) -> crate::Result {
    SCRATCH.with(|scratch| {
        let scratch = &mut *scratch.borrow_mut();
        run(
            scratch,
            &mut bodies,
            &physics,
            &mut contacts,
            &mut events,
            &around.level,
            &around.family,
            tick,
        )
    })
}

fn run(
    scratch: &mut Scratch,
    bodies: &mut Query<'_, (Entity, &mut Body2d, &mut Transform2d, &Collider2d)>,
    physics: &Physics2d,
    contacts: &mut PhysicsContacts,
    events: &mut Emit<'_, Contact2d>,
    level: &Level2d<'_>,
    family: &Family<'_>,
    tick: Tick,
) -> crate::Result {
    let dt = tick.dt().0;
    let mut settings = Settings::new(dt);
    settings.substeps = u32::from(physics.substeps);
    settings.gravity = planar(physics.gravity);
    settings.report_threshold = physics.report_above.map_or(N::literal(f32::MAX), |n| n.0);
    scratch.entries.clear();
    scratch.carried.clear();
    scratch.events.clear();
    scratch.attached.clear();
    scratch.gone.clear();
    let tree = family.tree();
    if tree.attached() {
        scratch.places.clear();
        for (row, (entity, ..)) in bodies.iter().enumerate() {
            if let Some(parent) = tree.parent(entity) {
                let own = |entity| family.own2d(entity);
                scratch.attached.push(Attached {
                    row,
                    rank: None,
                    entity,
                    parent,
                    onto: scratch.places.world(tree, parent, own),
                    position: Vector::default(),
                    rotation: Rotation::IDENTITY,
                });
            }
        }
    }

    let mut attached = scratch.attached.iter_mut().peekable();
    for (row, (entity, body2d, own, collider)) in bodies.iter().enumerate() {
        let geometry = collider.geometry();
        let hung = attached.next_if(|hung| hung.row == row);
        let seat = hung.as_ref().map(|hung| Seat {
            parent: hung.parent,
            onto: hung.onto,
            own: *own,
        });
        let at = seat.map_or(*own, Seat::place);
        let shape = known_shape(&mut scratch.shapes, row, geometry, at.scale);
        let resized = shape.is_none_or(|shape| body2d.body.shape() != shape);
        let shaped = shape.map(|shape| {
            if resized {
                body2d.shaped_as(shape)
            } else {
                body2d.body
            }
        });
        let Some(mut body) = shaped else {
            scratch.gone.push(row);
            continue;
        };
        let rank = scratch.entries.len();
        if let (Some(was), Some(now)) = (body2d.on, seat)
            && body2d.kind == Kind::Kinematic
            && was.parent == now.parent
            && was.onto.turn != now.onto.turn
        {
            // Its own velocity goes round with what it is attached to.
            let round = now.onto.turn - was.onto.turn;
            body.linear = planar(round.rotate(from_planar(body.linear)));
        }
        body.went = None;
        let mut stood = body;
        let left =
            !(at.position.same_encoding(&body2d.placed) && at.turn.same_encoding(&body2d.turned));
        if let Some(moved) = Seat::moved(body2d.on, seat, left).filter(|_| left) {
            stood.position = planar(at.position);
            // The solver's own turn is nearer than one that has been through the transform.
            if body2d.kind != Kind::Dynamic || !at.turn.same_encoding(&body2d.turned) {
                stood.rotation = rotation_of(at.turn, geometry);
            }
            match body2d.kind {
                Kind::Kinematic if moved != Moved::Rehung => {
                    let (mut position, mut rotation) = (stood.position, stood.rotation);
                    let mut heading = at.turn;
                    if moved == Moved::WithParent {
                        (position, rotation) = stood.coasted(&settings);
                        heading = angle_of(rotation, geometry);
                    }
                    scratch.carried.push(Carried {
                        rank,
                        position,
                        rotation,
                        linear: body.linear,
                        angular: body.angular,
                    });
                    body.linear = Vector {
                        x: (position.x - body.position.x) / dt,
                        y: (position.y - body.position.y) / dt,
                    };
                    let turn = (heading - angle_of(body.rotation, geometry)).signed_turns();
                    body.angular = turns_to_radians(turn.0) / dt;
                    body.went = Some((body.linear, body.angular));
                }
                Kind::Kinematic => body = stood,
                Kind::Dynamic => {
                    stood.wake();
                    body = stood;
                }
                Kind::Fixed => {
                    body = stood;
                    contacts.contacts.moved_support(entity.stable());
                }
            }
        } else if body2d.support_changed() || resized && body2d.kind == Kind::Fixed {
            contacts.contacts.moved_support(entity.stable());
        }
        if let Some(hung) = hung {
            hung.rank = Some(rank);
            (hung.position, hung.rotation) = (stood.position, stood.rotation);
        }
        let mut entry = BodyEntry::new(entity.stable(), body);
        entry.acceleration = planar(body2d.acceleration);
        scratch.entries.push(entry);
    }
    let count = scratch.entries.len();
    scratch.level.follow(level);
    let stepped = scratch.step.step_among(
        &settings,
        &mut scratch.entries,
        &mut scratch.level.bodies,
        &mut contacts.contacts,
        &mut scratch.events,
    );
    level.look_at(scratch.level.bodies.given());
    stepped.map_err(|error| refusal(error, &scratch.entries))?;
    contacts.last = scratch.step.stats();
    if let Some(lost) = scratch.entries.iter().find(|entry| !entry.body.is_finite()) {
        return Err(refusal(StepError::Body(lost.id), &scratch.entries));
    }
    for carried in &scratch.carried {
        let body = &mut scratch.entries[carried.rank].body;
        body.position = carried.position;
        body.rotation = carried.rotation;
        body.linear = carried.linear;
        body.angular = carried.angular;
    }
    let mut carried = scratch.carried.iter().map(|c| c.rank).peekable();
    let mut attached = scratch.attached.iter().map(|a| a.row).peekable();
    let mut gone = scratch.gone.iter().peekable();
    let mut ranks = 0..count;
    for (row, (_, body2d, at, collider)) in bodies.iter_mut().enumerate() {
        let hung = attached.next_if_eq(&row).is_some();
        if gone.next_if_eq(&&row).is_some() {
            if !hung {
                body2d.leave(*at, collider.geometry());
            }
            continue;
        }
        let rank = ranks.next().expect("a body the step was given");
        let body = scratch.entries[rank].body;
        let was_carried = carried.next_if_eq(&rank).is_some();
        body2d.acceleration = Vec2::ZERO;
        if hung {
            continue;
        }
        body2d.body = body;
        body2d.on = None;
        if was_carried || body2d.kind == Kind::Fixed {
            body2d.placed = at.position;
            body2d.turned = at.turn;
            continue;
        }
        let position = from_planar(body.position);
        let turn = if body.is_upright() {
            // Keep the exact turn the rule wrote, including on a teleport.
            at.turn
        } else {
            angle_of(body.rotation, collider.geometry())
        };
        if !(at.position.same_encoding(&position) && at.turn.same_encoding(&turn)) {
            at.position = position;
            at.turn = turn;
        }
        body2d.placed = position;
        body2d.turned = turn;
    }
    write_attached(scratch, bodies, family);
    for event in &scratch.events {
        let Some(a) = entity_of(event.a) else {
            continue;
        };
        events.send(Contact2d {
            kind: match event.kind {
                ContactEventKind::Begin => ContactKind::Began,
                ContactEventKind::Pressed => ContactKind::Pressed,
                ContactEventKind::End => ContactKind::Ended,
            },
            a,
            b: entity_of(event.b),
            point: from_planar(event.point),
            normal: from_planar(event.normal),
            speed: Num(event.speed),
            impulse: Num(event.impulse),
        });
    }
    Ok(())
}

/// A body that its entity's scale leaves no larger than this, in units about its centre, has none.
/// It is less than the solver lets two bodies overlap, and the weight of a smaller one soon has no
/// inverse that a number holds.
const LEAST: Num = crate::num(0.004);

/// A collider's geometry as a body's shape at its entity's scale, or `None` when that is nothing.
fn shape_at(geometry: Geometry, scale: Num) -> Option<BodyShape> {
    let scaled = geometry.scaled(scale);
    if scale != Num::ONE && scaled.reach() <= LEAST {
        return None;
    }
    let shape = body_shape(scaled).ok()?;
    let made = Body::try_new(BodyKind::Dynamic, shape, N::ONE);
    made.is_ok().then_some(shape)
}

/// [`shape_at`] of the body in this row, worked out again when either changes.
fn known_shape(
    shapes: &mut Vec<(Geometry, Num, Option<BodyShape>)>,
    row: usize,
    geometry: Geometry,
    scale: Num,
) -> Option<BodyShape> {
    if let Some((known, at, shape)) = shapes.get(row)
        && (*known, *at) == (geometry, scale)
    {
        return *shape;
    }
    let shape = shape_at(geometry, scale);
    shapes.truncate(row);
    shapes.push((geometry, scale, shape));
    shape
}

/// Give each attached body its place as a transform relative to its parent.
fn write_attached(
    scratch: &mut Scratch,
    bodies: &mut Query<'_, (Entity, &mut Body2d, &mut Transform2d, &Collider2d)>,
    family: &Family<'_>,
) {
    let Scratch {
        attached,
        entries,
        places,
        ..
    } = scratch;
    let stepped = |hung: &Attached| hung.rank.map(|rank| entries[rank].body);
    let dynamic =
        |hung: &Attached| stepped(hung).is_some_and(|body| body.kind() == BodyKind::Dynamic);
    // A kinematic or a fixed body goes on with its parent, wherever the step has taken that, and a
    // kinematic one by its own velocity as well.
    for hung in attached.iter().filter(|hung| !dynamic(hung)) {
        hung.write(stepped(hung), bodies, hung.onto);
    }
    // The solver says where a dynamic body is, whatever its parent did in the step. The parent
    // comes first, since it may be a body too.
    places.clear();
    for hung in attached.iter().filter(|hung| dynamic(hung)) {
        places.answer(family.tree(), hung.entity, |entity, onto| {
            let hung = attached.binary_search_by_key(&entity, |attached| attached.entity);
            let hung = hung.ok().map(|hung| &attached[hung]);
            let hung = hung.filter(|hung| dynamic(hung));
            let own = if let (Some(onto), Some(hung)) = (onto, hung) {
                hung.write(stepped(hung), bodies, onto)
            } else {
                let own = bodies.get(entity).map(|(_, _, at, _)| *at);
                let own = own.or_else(|| family.own2d(entity));
                own.unwrap_or(Transform2d::ORIGIN)
            };
            onto.map_or(own, |onto| onto.compose(own))
        });
    }
}

/// What the step reads besides bodies: the solid level, and what is attached to what.
/// ```
/// fn standing(_: thrum::physics::Around<'_>) {}
/// ```
#[doc(hidden)]
#[derive(crate::Params)]
pub struct Around<'w> {
    level: Level2d<'w>,
    family: Family<'w>,
}

/// Say which body the solver refused, and why.
fn refusal(error: StepError, entries: &[BodyEntry]) -> crate::Error {
    match error {
        StepError::Body(id) => {
            let body = entries.iter().find(|entry| entry.id == id);
            let why = match body.map(|entry| entry.body) {
                Some(body) if body.is_finite() => format!(
                    "its body reaches outside the world a step covers, from {:?}",
                    from_planar(body.position)
                ),
                _ => String::from(
                    "a place, turn, velocity or push of its body is not a finite number",
                ),
            };
            refused(STEP_NAME, entity_of(id), &why, MOVED)
        }
        StepError::Settings => refused(
            STEP_NAME,
            None,
            "the scene's Physics2d has a gravity or a report threshold that is not a finite number",
            SETTINGS,
        ),
        StepError::Duplicate(_) => refused(STEP_NAME, None, &error.to_string(), MOVED),
    }
}

/// The names the rigid-body steps are registered by.
pub(crate) const STEP_NAME: &str = "thrum::physics::step";
pub(crate) const STEP3D_NAME: &str = "thrum::physics3d::step";
/// The name the walkers' step is registered by.
const WALKERS3D_NAME: &str = "thrum::walkers3d::step";

/// Whether a rule is one of the SDK's rigid-body steps.
pub(crate) fn is_step(rule: &str) -> bool {
    rule == STEP_NAME || rule == STEP3D_NAME
}

/// Whether a scene's rules name the step that reads these settings.
pub(crate) fn steps(scene: &crate::scene::Definition, settings: TypeId) -> bool {
    let step = if settings == TypeId::of::<crate::Physics3d>() {
        STEP3D_NAME
    } else {
        STEP_NAME
    };
    let mut rules = scene.main.iter();
    rules.any(|(_, rule)| rule.invoke.name == step)
}

/// Whether a rule is one of the SDK's own that a scene names.
pub(crate) fn is_own(rule: &str) -> bool {
    is_step(rule)
        || rule == WALKERS3D_NAME
        || rule == crate::doors3d::STEP_NAME
        || rule == BRING_NAME
}

/// The rule that brings in what a level file holds.
pub(crate) const BRING_NAME: &str = "thrum::level3d::bring_in";

/// Where a rigid-body step goes among a scene's rules.
const PLACE: &str =
    "Name the step once, between the rules that apply forces and the rules that read contacts.";

/// Give a scene that names a step what the step steps with: the scene's settings, or the
/// defaults, and the resource that holds every pair's contact. A scene names a step once.
pub(crate) fn complete_scene(definition: &mut crate::scene::Definition) -> crate::Result {
    let steps: [(&str, crate::runtime::ValueRef, &str); 4] = [
        (STEP_NAME, Arc::new(Physics2d::default()), PLACE),
        (STEP3D_NAME, Arc::new(crate::Physics3d::default()), PLACE),
        (
            WALKERS3D_NAME,
            Arc::new(crate::walkers3d::Walkers3d::default()),
            "Name the step once, after the rules that give orders and before physics3d::step.",
        ),
        (
            crate::doors3d::STEP_NAME,
            Arc::new(crate::doors3d::Hung),
            "Name the step once, after the rules that open doors and before walkers3d::step.",
        ),
    ];
    for (name, settings, place) in steps {
        let mut named = definition
            .main
            .iter()
            .filter(|(_, rule)| rule.invoke.name == name);
        let Some((_, step)) = named.next() else {
            continue;
        };
        if named.next().is_some() {
            let short = name.trim_start_matches("thrum::");
            return Err(crate::Error::refused(
                "T0250",
                definition.label,
                format!("{short} is named more than once in the scene's rules"),
                place,
            ));
        }
        // Only the step's own signature leads to its contacts, so that a game without it does
        // not carry the solver that reads them.
        let provided = step.invoke.signature.provided().chain([settings]);
        for value in provided.collect::<Vec<_>>() {
            let id = value.any().type_id();
            let known = &mut definition.resources;
            if !known.iter().any(|known| known.any().type_id() == id) {
                known.push(value);
            }
        }
    }
    Ok(())
}

/// What is wrong with an entity's body and collider, if anything: a body with no
/// collider, a body whose collider has an offset, a polygon of more than eight points or
/// that is not convex, or a polygon with no body.
fn fault(body: bool, collider: Option<Collider2d>) -> Option<String> {
    let Some(collider) = collider else {
        return body.then(|| String::from("a Body2d with no Collider2d"));
    };
    let geometry = collider.geometry();
    if let Geometry::Polygon(_, count) = geometry {
        if !body {
            return Some(String::from("a polygon Collider2d with no Body2d"));
        }
        if count > 8 {
            return Some(format!(
                "a polygon Collider2d of {count} points, more than eight"
            ));
        }
        if let Err(why) = body_shape(geometry) {
            return Some(format!("a polygon Collider2d that is refused: {why}"));
        }
    }
    if body && collider.offset_now() != Vec2::ZERO {
        return Some(String::from(
            "a Body2d whose Collider2d has an offset; a body's collider is centred on its entity",
        ));
    }
    if body {
        match body_shape(geometry) {
            Err(why) => return Some(format!("a Body2d whose collider is refused: {why}")),
            Ok(shape) => {
                if let Err(why) = Body::try_new(BodyKind::Dynamic, shape, N::ONE) {
                    return Some(format!("a Body2d whose collider is refused: {why:?}"));
                }
            }
        }
    }
    None
}
