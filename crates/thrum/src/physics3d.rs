//! Rigid bodies in 3D: a body beside an entity's collider, the step a scene names, and the
//! contacts it reports. It is the twin of [`physics`](crate::physics), name for name.
//!
//! The SDK keeps no body state of its own. A body's place, turn, velocities and sleep are in
//! its [`Body3d`] component, its shape is the [`Collider3d`] beside it, and every pair's contact
//! is in a scene resource the step keeps. All are world state, so the digest, the undo journal,
//! a recording and a late joiner's world image cover them. The step is `thrum-dynamics3d`'s:
//! [`step`] gathers the bodies and the level, calls it, and writes back what moved.
//! ```
//! use thrum::prelude::*;
//! fn yard(scene: &mut Scene) {
//!     scene.physics3d(Physics3d::gravity(vec3(0, -9.8, 0)));
//!     scene.rules(physics3d::step);
//! }
//! let _ = Game::new("yard").scene(yard);
//! ```
mod cars;
mod joints;
mod ragdoll;

use std::cell::RefCell;

use thrum_core::{
    StableId,
    profile::{Number as N, StateDecode, StateEncode},
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyKind, BodyShape, BodyState, BodyStep, CompoundShape, ContactEvent,
    ContactEventKind, ContactPartner, Contacts, Joined, LevelInput, Mass, Material, PartShape,
    Riding, Settings, ShapePart, StepError, StepStats, Turn, Vector3, limbs::limb_owner,
};

#[cfg(feature = "play")]
pub(crate) use self::cars::Rolling;
pub use self::cars::{Axle, Car, Wheel};
#[cfg(all(feature = "dev", feature = "play"))]
pub(crate) use self::joints::name as joint_name;
pub use self::joints::{Ball3d, Broke3d, Hinge3d, Joints, Slide3d, Tether3d, Weld3d};
#[cfg(feature = "play")]
pub(crate) use self::ragdoll::{Lies, Shown};
pub use self::ragdoll::{Limbs, Ragdoll};
use crate::{
    Angle, Collider3d, ContactKind, Data, Emit, Entity, Family, Level3d, Num, Query, Res, ResMut,
    Rot3, Tick, Transform3d, Vec3,
    data::{DataReader, DataWriter, InvalidData, Stored},
    entity::family::Climb,
    physics::{Hooks, MOVED, Moved, Rigid, SETTINGS, STEP3D_NAME, Seat, refused},
    solid_layer::Feel,
    space3d::{Solid, from_point, point},
    transform::Transform as _,
    vec3,
};

/// Friction of the level's own pieces, as of a body that names none.
const GROUND_FRICTION: N = N::literal(0.6);

/// A rigid body: how the entity's [`Collider3d`] moves.
///
/// `Body3d::dynamic()` is moved by the step, under gravity, forces and contacts.
/// `Body3d::kinematic()` is moved by a rule, and pushes without being pushed.
/// `Body3d::fixed()` never moves (`static` is a Rust keyword). The collider on the same
/// entity is the body's shape, with its offset, its turn and its parts, and a collider that is
/// a sensor makes a body that reports what it overlaps and touches nothing.
///
/// A rule changes a body by calling it: each call wakes the body's island, and a mutable
/// borrow that calls nothing wakes nothing, so a settled pile sleeps.
/// ```
/// use thrum::prelude::*;
/// fn rock(at: Vec3) -> impl Spawn {
///     (Transform3d::at(at.x, at.y, at.z), Body3d::dynamic().density(2).bounce(0.4), Collider3d::sphere(0.5))
/// }
/// let _ = rock(vec3(0, 4, 0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body3d {
    /// The place and turn are the ones in the world after the last step, so the step sees a rule's
    /// write as a place that differs from it. Those of an attached entity are the solver's own,
    /// which its transform holds as near as its parents' turn and scale can say.
    state: BodyState,
    /// Which collider, at which scale, the mass comes from. Zero until the body has met one.
    shape: u64,
    density: Num,
    /// The mass the game gave, instead of one from the density.
    given_mass: Option<Num>,
    /// An acceleration a rule asked for, used and cleared by the next step.
    acceleration: Vec3,
    /// How the entity stood on what it is attached to when the step last placed the body.
    on: Option<Seat<Transform3d>>,
}

impl Body3d {
    fn of(kind: BodyKind) -> Self {
        let ball = BodyShape::Sphere { radius: N::ONE };
        let (origin, turn) = (Vector3::ZERO, Turn::IDENTITY);
        let made = match kind {
            BodyKind::Static => Body::fixed(ball, origin, turn),
            BodyKind::Kinematic => Body::kinematic(ball, origin, turn),
            BodyKind::Dynamic => Body::solid(ball, N::ONE, origin, turn),
        };
        Self {
            state: made.expect("a body before it has its shape").state(),
            shape: 0,
            density: Num::ONE,
            given_mass: None,
            acceleration: Vec3::ZERO,
            on: None,
        }
    }

    /// A body moved by the step, under gravity, forces and contacts.
    /// ```
    /// let _ = thrum::Body3d::dynamic();
    /// ```
    pub fn dynamic() -> Self {
        Self::of(BodyKind::Dynamic)
    }

    /// A body a rule moves, by its velocity or by writing its `Transform3d`. It pushes
    /// dynamic bodies and is not pushed or slowed by them.
    /// ```
    /// let _ = thrum::Body3d::kinematic();
    /// ```
    pub fn kinematic() -> Self {
        Self::of(BodyKind::Kinematic)
    }

    /// A static body, which never moves unless a rule writes its `Transform3d`.
    /// ```
    /// let _ = thrum::Body3d::fixed();
    /// ```
    pub fn fixed() -> Self {
        Self::of(BodyKind::Static)
    }

    /// Set the density, which with the collider gives a dynamic body its mass, its centre of
    /// mass and its inertia. It is 1 unless said.
    /// ```
    /// let _ = thrum::Body3d::dynamic().density(2);
    /// ```
    #[must_use]
    pub fn density(mut self, density: impl Into<Num>) -> Self {
        self.density = density.into();
        self.given_mass = None;
        self.shape = 0;
        self
    }

    /// Set the mass, by setting the density that gives it with the collider.
    /// ```
    /// let _ = thrum::Body3d::dynamic().mass(70);
    /// ```
    #[must_use]
    pub fn mass(mut self, mass: impl Into<Num>) -> Self {
        self.given_mass = Some(mass.into());
        self.shape = 0;
        self
    }

    /// Set the bounce: 0 keeps none of the speed of approach, 1 keeps all of it. What it touches
    /// has a bounce too, and the bouncier of the two decides.
    /// ```
    /// let _ = thrum::Body3d::dynamic().bounce(0.5);
    /// ```
    #[must_use]
    pub fn bounce(mut self, bounce: impl Into<Num>) -> Self {
        self.state.restitution = bounce.into().0;
        self
    }

    /// Set the friction, which is 0.6 unless said. A pair uses the square root of the product of
    /// the two, so one of zero slides on everything.
    /// ```
    /// let _ = thrum::Body3d::dynamic().friction(0.9);
    /// ```
    #[must_use]
    pub fn friction(mut self, friction: impl Into<Num>) -> Self {
        self.state.friction = friction.into().0;
        self
    }

    /// Set the damping of the linear and the angular velocity, per second.
    /// ```
    /// let _ = thrum::Body3d::dynamic().damping(0.1, 0.5);
    /// ```
    #[must_use]
    pub fn damping(mut self, linear: impl Into<Num>, angular: impl Into<Num>) -> Self {
        self.state.linear_damping = linear.into().0;
        self.state.angular_damping = angular.into().0;
        self
    }

    /// Set the body's share of gravity: 0 does not fall, 1 falls as the scene says.
    /// ```
    /// let _ = thrum::Body3d::dynamic().gravity_scale(0);
    /// ```
    #[must_use]
    pub fn gravity_scale(mut self, share: impl Into<Num>) -> Self {
        self.state.gravity_scale = share.into().0;
        self
    }

    /// A dynamic body that never turns, for a character: contacts and forces move it and
    /// do not tip it, and it keeps the rotation it was given.
    /// ```
    /// let _ = thrum::Body3d::dynamic().mass(70).upright();
    /// ```
    #[must_use]
    pub fn upright(mut self) -> Self {
        self.state = self.state.with_upright();
        self.shape = 0;
        self
    }

    /// Leave a ball to friction alone on a moving floor. Without this, what is round rides a
    /// kinematic body as it would roll on a floor that stands still: it stays where it rests on a
    /// deck that swings and goes round with a turntable. A real ball is left behind, with two
    /// sevenths of the speed that its floor gains.
    /// ```
    /// let _ = thrum::Body3d::dynamic().rolls_free();
    /// ```
    #[must_use]
    pub fn rolls_free(mut self) -> Self {
        self.state.riding = Riding::Free;
        self
    }

    /// Start with a velocity, in metres a second.
    /// ```
    /// let _ = thrum::Body3d::dynamic().moving(thrum::vec3(2, 0, 0));
    /// ```
    #[must_use]
    pub fn moving(mut self, velocity: Vec3) -> Self {
        self.state.linear = point(velocity);
        self.state.went = None;
        self
    }

    /// Start with a spin: the axis it turns about, as long as the turns a second.
    /// ```
    /// let _top = thrum::Body3d::dynamic().spinning(thrum::vec3(0, 0.5, 0));
    /// ```
    #[must_use]
    pub fn spinning(mut self, turns_a_second: Vec3) -> Self {
        if !self.state.is_upright() {
            self.state.angular = point(turns_a_second) * TAU;
            self.state.went = None;
        }
        self
    }

    /// The velocity of the body's centre of mass, in metres a second. That of a kinematic body
    /// which a rule moves by writing its `Transform3d` is how fast it went in the last step.
    /// ```
    /// assert_eq!(thrum::Body3d::dynamic().velocity(), thrum::Vec3::ZERO);
    /// ```
    pub fn velocity(&self) -> Vec3 {
        from_point(self.state.went.map_or(self.state.linear, |went| went[0]))
    }

    /// How fast the moving floor under a dynamic body took it along in the last step, where it stood:
    /// zero on a floor that stands still, in the air, and for a ball that a wall holds back. The
    /// body's own speed over its floor is its velocity less this.
    /// ```
    /// use thrum::prelude::*;
    /// fn steer(ball: &mut Body3d, want: Vec3) {
    ///     let rolls = ball.velocity() - ball.floor_velocity();
    ///     ball.accelerate((want - rolls) * 4);
    /// }
    /// ```
    pub fn floor_velocity(&self) -> Vec3 {
        from_point(self.state.rides)
    }

    /// The spin: the axis the body turns about, as long as the turns a second.
    /// ```
    /// assert_eq!(thrum::Body3d::dynamic().spin(), thrum::Vec3::ZERO);
    /// ```
    pub fn spin(&self) -> Vec3 {
        from_point(self.state.went.map_or(self.state.angular, |went| went[1])) / Num(TAU)
    }

    /// The mass of a dynamic body, from its collider and density or as given, or zero for
    /// a kinematic or fixed body. It is right from the spawn, before any step.
    /// ```
    /// fn heavy(body: &thrum::Body3d) -> bool { body.mass_now() > 10 }
    /// ```
    pub fn mass_now(&self) -> Num {
        if self.is_dynamic() {
            self.given_mass.unwrap_or(Num(self.state.mass()))
        } else {
            Num::ZERO
        }
    }

    /// Whether the body sleeps: its island has rested and the step skips it.
    /// ```
    /// assert!(!thrum::Body3d::dynamic().asleep());
    /// ```
    pub fn asleep(&self) -> bool {
        self.state.is_asleep()
    }

    /// Whether the body is dynamic.
    /// ```
    /// assert!(thrum::Body3d::dynamic().is_dynamic());
    /// ```
    pub fn is_dynamic(&self) -> bool {
        self.state.kind() == BodyKind::Dynamic
    }

    /// Whether the body is kinematic.
    /// ```
    /// assert!(thrum::Body3d::kinematic().is_kinematic());
    /// ```
    pub fn is_kinematic(&self) -> bool {
        self.state.kind() == BodyKind::Kinematic
    }

    /// Set the velocity, in metres a second, and wake the body's island. One of zero stops it, and
    /// what a moving floor gave it is gone too.
    /// ```
    /// fn hop(body: &mut thrum::Body3d) { body.set_velocity(thrum::vec3(0, 5, 0)); }
    /// ```
    pub fn set_velocity(&mut self, velocity: Vec3) {
        self.state.wake();
        if velocity == Vec3::ZERO {
            self.state.rides = Vector3::ZERO;
        }
        *self = self.moving(velocity);
    }

    /// Set the spin, about an axis as long as the turns a second, and wake the body's island.
    /// An upright body keeps no spin.
    /// ```
    /// fn twirl(body: &mut thrum::Body3d) { body.set_spin(thrum::vec3(0, 1, 0)); }
    /// ```
    pub fn set_spin(&mut self, turns_a_second: Vec3) {
        self.state.wake();
        *self = self.spinning(turns_a_second);
    }

    /// Push a dynamic body through its centre of mass for the next step, and wake its island.
    /// ```
    /// fn blow(body: &mut thrum::Body3d) { body.push(thrum::vec3(3, 0, 0)); }
    /// ```
    pub fn push(&mut self, force: Vec3) {
        self.state.wake();
        self.state.apply_force(point(force));
    }

    /// Push a dynamic body at a world point for the next step, which also turns it, and
    /// wake its island.
    /// ```
    /// fn shove(body: &mut thrum::Body3d, at: thrum::Vec3) { body.push_at(thrum::vec3(3, 0, 0), at); }
    /// ```
    pub fn push_at(&mut self, force: Vec3, at: Vec3) {
        self.state.wake();
        self.state.apply_force_at(point(force), point(at));
    }

    /// Change a dynamic body's velocity at once by an impulse through its centre of mass, and
    /// wake its island.
    /// ```
    /// fn kick(body: &mut thrum::Body3d) { body.impulse(thrum::vec3(0, 6, 0)); }
    /// ```
    pub fn impulse(&mut self, impulse: Vec3) {
        self.state.wake();
        self.state.apply_impulse(point(impulse));
    }

    /// Change a dynamic body's velocity at once by an impulse at a world point, which also
    /// turns it, and wake its island.
    /// ```
    /// fn strike(body: &mut thrum::Body3d, at: thrum::Vec3) { body.impulse_at(thrum::vec3(4, 0, 0), at); }
    /// ```
    pub fn impulse_at(&mut self, impulse: Vec3, at: Vec3) {
        self.state.wake();
        self.state.apply_impulse_at(point(impulse), point(at));
    }

    /// Accelerate a dynamic body in the next step, whatever its mass, as gravity does, and
    /// wake its island. A planet that pulls reads no mass.
    /// ```
    /// fn pull(body: &mut thrum::Body3d) { body.accelerate(thrum::vec3(-1, 0, 0)); }
    /// ```
    pub fn accelerate(&mut self, acceleration: Vec3) {
        self.state.wake();
        if self.is_dynamic() {
            self.acceleration += acceleration;
        }
    }

    /// Wake the body's island.
    /// ```
    /// fn rouse(body: &mut thrum::Body3d) { body.wake(); }
    /// ```
    pub fn wake(&mut self) {
        self.state.wake();
    }

    /// The body with the mass that a shape gives it, or why it cannot have one.
    fn with_shape(mut self, collider: &Collider3d, scale: Num) -> Result<Self, String> {
        let shape = body_shape(collider, scale)?;
        let (origin, turn) = (Vector3::ZERO, Turn::IDENTITY);
        let made = match self.state.kind() {
            BodyKind::Static => Body::fixed(shape, origin, turn),
            BodyKind::Kinematic => Body::kinematic(shape, origin, turn),
            BodyKind::Dynamic => {
                let density = match self.given_mass {
                    Some(mass) => {
                        Mass::from_shape(&shape, N::ONE).map(|unit| mass.0 / unit.kilograms)
                    }
                    None => Ok(self.density.0),
                };
                density.and_then(|density| Body::solid(shape, density, origin, turn))
            }
        };
        let made = made.and_then(|made| {
            let upright = self.state.is_upright();
            let made = if upright { made.with_upright() } else { made };
            // A shape can be too small for its inertia to have an inverse that numbers hold.
            made.check().map(|()| made)
        });
        let made = made.map_err(|error| error.to_string())?;
        self.state = self.state.with_mass_of(&made.state());
        self.state.sensor = collider.is_sensor();
        self.shape = shape_id(collider, scale);
        Ok(self)
    }
}

const TAU: N = N::literal(std::f32::consts::TAU);

/// A collider as a body's shape, at an entity's scale.
fn body_shape(collider: &Collider3d, scale: Num) -> Result<BodyShape, String> {
    let size = scale.abs();
    let solid = |solid: Solid| match solid {
        Solid::Capsule(radius, half) if half > Num::ZERO => PartShape::Capsule {
            half_height: (half * size).0,
            radius: (radius * size).0,
        },
        // A capsule no taller than it is wide is a ball.
        Solid::Sphere(radius) | Solid::Capsule(radius, _) => PartShape::Sphere {
            radius: (radius * size).0,
        },
        Solid::Cuboid(half) => PartShape::Cuboid {
            half_extents: point(half * size),
        },
        Solid::Hull(hull) => hull.scaled(size),
    };
    if let [part] = collider.parts()
        && !matches!(part.solid, Solid::Hull(_))
        && part.offset == Vec3::ZERO
        && part.turn == Rot3::IDENTITY
    {
        return Ok(match solid(part.solid) {
            PartShape::Sphere { radius } => BodyShape::Sphere { radius },
            PartShape::Capsule {
                half_height,
                radius,
            } => BodyShape::Capsule {
                half_height,
                radius,
            },
            PartShape::Cuboid { half_extents } => BodyShape::Cuboid { half_extents },
            PartShape::Hull { .. } => unreachable!("a hull is a part of a compound"),
        });
    }
    let parts: Vec<_> = (0..)
        .zip(collider.parts())
        .map(|(id, part)| ShapePart {
            id,
            shape: solid(part.solid),
            offset: point(part.offset * scale),
            turn: turn_of(part.turn).to_unit_turn(),
        })
        .collect();
    CompoundShape::new(&parts)
        .map(BodyShape::Compound)
        .map_err(|error| error.to_string())
}

/// A number for the shape a collider has at a scale, never zero.
fn shape_id(collider: &Collider3d, scale: Num) -> u64 {
    let mut digest = thrum_core::profile::Digest::default();
    let mut writer = DataWriter::new(&mut digest);
    for part in collider.parts() {
        part.write(&mut writer);
    }
    collider.is_sensor().write(&mut writer);
    scale.write(&mut writer);
    digest.finish().max(1)
}

pub(crate) fn turn_of(rotation: Rot3) -> Turn {
    let (vector, real) = rotation.to_quaternion();
    let turn = Turn {
        w: real.0,
        x: vector.x.0,
        y: vector.y.0,
        z: vector.z.0,
    };
    // A turn the step gave comes back as it was, bit for bit.
    if turn.is_unit() {
        turn
    } else {
        Turn::new(turn.w, turn.x, turn.y, turn.z).unwrap_or(turn)
    }
}

fn rotation_of(turn: Turn) -> Rot3 {
    Rot3::from_quaternion(vec3(Num(turn.x), Num(turn.y), Num(turn.z)), Num(turn.w))
}

impl Rigid for Body3d {
    type Collider = Collider3d;
    type Transform = Transform3d;
    const REMEDY: &'static str = "Give a Body3d a Collider3d of one to eight parts, each with a size, a Transform3d whose scale is not zero, and a density or mass above zero.";

    fn fault(body: Option<Self>, collider: Option<Collider3d>, at: Transform3d) -> Option<String> {
        let body = body?;
        let Some(collider) = collider else {
            return Some(String::from("a Body3d with no Collider3d"));
        };
        if let Some(why) = collider.fault() {
            return Some(format!("a Body3d whose Collider3d is refused: {why}"));
        }
        let shaped = body.with_shape(&collider, at.scale);
        let why = shaped.and_then(|body| body.state.check().map_err(|error| error.to_string()));
        why.err().map(|why| {
            if at.scale == Num::ONE {
                format!("a Body3d that is refused: {why}")
            } else {
                let scale = at.scale.f32();
                format!("a Body3d that is refused at a scale of {scale}: {why}")
            }
        })
    }

    fn shaped_by(self, collider: Collider3d, at: Transform3d) -> Self {
        let mut body = self.with_shape(&collider, at.scale).unwrap_or(self);
        body.state.position = point(at.position);
        body.state.turn = turn_of(at.rotation);
        body.on = None;
        body
    }

    fn reshaped_by(self, _: Option<Collider3d>, collider: Collider3d, at: Transform3d) -> Self {
        self.with_shape(&collider, at.scale).unwrap_or(self)
    }

    fn matches_collider(&self, collider: Collider3d, at: Transform3d) -> bool {
        self.shape == shape_id(&collider, at.scale)
    }

    fn needs_shaping(&self, old: &Self, _: Collider3d, _: Transform3d) -> bool {
        self.shape == 0
            || self.state.kind() != old.state.kind()
            || self.state.position != old.state.position
            || self.state.turn != old.state.turn
    }

    // The step sees that a body of any kind has another shape than it left there.
    fn mark_support_changed(&mut self) {}
}

impl Data for Body3d {
    fn rigid() -> Option<&'static Hooks> {
        const HOOKS: Hooks = Hooks::of::<Body3d>();
        Some(&HOOKS)
    }

    const SCHEMA: &'static str =
        "thrum::physics3d::Body3d(thrum-dynamics3d state, shape, density, mass, acceleration, on)";
    const MAX_ENCODED_BYTES: usize = 512;

    fn same_encoding(&self, other: &Self) -> bool {
        let digest = |body: &Self| {
            let mut digest = thrum_core::profile::Digest::default();
            body.write(&mut DataWriter::new(&mut digest));
            digest.finish()
        };
        // Bodies that differ need no digest to say so. Equal ones may still differ in a zero's sign.
        self == other && digest(self) == digest(other)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.state.encode(writer.digest);
        self.shape.write(writer);
        self.density.write(writer);
        self.given_mass.write(writer);
        self.acceleration.write(writer);
        self.on.write(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(Self {
            state: BodyState::decode(reader.0).map_err(|_| InvalidData)?,
            shape: reader.field("shape")?,
            density: reader.field("density")?,
            given_mass: reader.field("given_mass")?,
            acceleration: reader.field("acceleration")?,
            on: reader.field("on")?,
        })
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        serde_json::json!({
            "kind": match self.state.kind() {
                BodyKind::Static => "fixed",
                BodyKind::Kinematic => "kinematic",
                BodyKind::Dynamic => "dynamic",
            },
            "asleep": self.asleep(),
            "velocity": self.velocity().dev_read(),
            "spin": self.spin().dev_read(),
            "mass": self.mass_now().dev_read(),
            "upright": self.state.is_upright(),
            "sensor": self.state.sensor,
            "bounce": Num(self.state.restitution).dev_read(),
            "friction": Num(self.state.friction).dev_read(),
            "rolls_free": self.state.riding == Riding::Free,
            "floor_velocity": self.floor_velocity().dev_read(),
        })
    }
}
impl crate::Component for Body3d {}
impl crate::data::WritableComponent for Body3d {}
impl crate::data::FrameComponent for Body3d {}

/// What the step steps with: gravity and the report threshold, which a rule may change,
/// and the sub-steps, which the scene sets.
///
/// A scene sets it with one line, `scene.physics3d(..)`. A scene that names the step and
/// sets nothing gets gravity of 9.81 metres a second a second downward, four sub-steps and
/// no threshold, and with no threshold no press is reported.
/// ```
/// use thrum::prelude::*;
/// fn field(scene: &mut Scene) {
///     scene.physics3d(Physics3d::gravity(vec3(0, -2, 0)).report_above(6));
///     scene.rules(physics3d::step);
/// }
/// let _ = Game::new("Field").scene(field).test().unwrap();
/// ```
#[derive(crate::Resource, Copy)]
pub struct Physics3d {
    gravity: Vec3,
    report_above: Option<Num>,
    substeps: u8,
}

impl Default for Physics3d {
    fn default() -> Self {
        Self {
            gravity: vec3(0, -9.81, 0),
            report_above: None,
            substeps: 4,
        }
    }
}

impl Physics3d {
    /// Gravity in metres a second a second, four sub-steps and no report threshold.
    /// ```
    /// let _ = thrum::Physics3d::gravity(thrum::vec3(0, -9.81, 0));
    /// ```
    pub fn gravity(gravity: Vec3) -> Self {
        Self {
            gravity,
            ..Self::default()
        }
    }

    /// Report a pressed contact in each tick a pair's normal impulse is above this.
    /// ```
    /// let _ = thrum::Physics3d::default().report_above(20);
    /// ```
    #[must_use]
    pub fn report_above(mut self, impulse: impl Into<Num>) -> Self {
        self.report_above = Some(impulse.into());
        self
    }

    /// Set the sub-steps a tick, 1 to 64; part of the rule set, so no rule changes it.
    /// ```
    /// let _ = thrum::Physics3d::default().substeps(8);
    /// ```
    #[must_use]
    pub fn substeps(mut self, substeps: u8) -> Self {
        self.substeps = substeps.clamp(1, 64);
        self
    }

    /// The gravity the step uses.
    /// ```
    /// assert_eq!(thrum::Physics3d::default().gravity_now(), thrum::vec3(0, -9.81, 0));
    /// ```
    pub fn gravity_now(&self) -> Vec3 {
        self.gravity
    }

    /// Change the gravity from the next step.
    /// ```
    /// fn flip(mut physics: thrum::ResMut<'_, thrum::Physics3d>) { physics.set_gravity(thrum::vec3(0, 9.81, 0)); }
    /// ```
    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.gravity = gravity;
    }

    /// The report threshold, if the scene set one.
    /// ```
    /// assert_eq!(thrum::Physics3d::default().report_above_now(), None);
    /// ```
    pub fn report_above_now(&self) -> Option<Num> {
        self.report_above
    }

    /// Change the report threshold from the next step.
    /// ```
    /// fn louder(mut physics: thrum::ResMut<'_, thrum::Physics3d>) { physics.set_report_above(30); }
    /// ```
    pub fn set_report_above(&mut self, impulse: impl Into<Num>) {
        self.report_above = Some(impulse.into());
    }

    /// The sub-steps a tick.
    /// ```
    /// assert_eq!(thrum::Physics3d::default().substeps_now(), 4);
    /// ```
    pub fn substeps_now(&self) -> u8 {
        self.substeps
    }

    fn settings(&self, tick: N) -> Settings {
        let mut settings = Settings {
            tick,
            substeps: u32::from(self.substeps),
            gravity: point(self.gravity),
            ..Settings::default()
        };
        if let Some(threshold) = self.report_above {
            settings.report_threshold = threshold.0;
        }
        settings
    }

    /// Keep the scene's sub-step count when a rule replaces the whole resource.
    pub(crate) fn keep_substeps(&mut self, substeps: u8) {
        self.substeps = substeps;
    }
}

/// Every pair's contact, the level's included: the step's own world state. Beside it is what
/// the last step did, for a person or an agent to read, which is not part of the world.
/// ```
/// fn kept(contacts: &thrum::physics3d::PhysicsContacts3d) -> bool {
///     *contacts == thrum::physics3d::PhysicsContacts3d::default()
/// }
/// ```
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct PhysicsContacts3d {
    contacts: Contacts,
    last: StepStats,
    /// The joints as the last step left them.
    #[cfg(feature = "dev")]
    joints: Vec<thrum_dynamics3d::JointEntry>,
    /// The cars as the last step left them.
    #[cfg(feature = "dev")]
    cars: Vec<thrum_dynamics3d::CarEntry>,
    /// Where the bodies that the last step moved pressed something.
    #[cfg(feature = "dev")]
    presses: Vec<thrum_dynamics3d::Press>,
}

#[cfg(all(feature = "dev", feature = "play"))]
impl PhysicsContacts3d {
    pub(crate) fn joints(&self) -> &[thrum_dynamics3d::JointEntry] {
        &self.joints
    }

    pub(crate) fn cars(&self) -> &[thrum_dynamics3d::CarEntry] {
        &self.cars
    }

    pub(crate) fn presses(&self) -> &[thrum_dynamics3d::Press] {
        &self.presses
    }
}

impl PartialEq for PhysicsContacts3d {
    fn eq(&self, other: &Self) -> bool {
        self.contacts == other.contacts
    }
}

impl Data for PhysicsContacts3d {
    fn provided() -> Option<Self> {
        Some(Self::default())
    }

    const SCHEMA: &'static str = "thrum::physics3d::PhysicsContacts3d(thrum-dynamics3d contacts)";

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
        // A body at rest is kept with its shape.
        reader.0.give(crate::scenery::hulls());
        let contacts = Contacts::decode(reader.0).map_err(|_| InvalidData)?;
        Ok(Self {
            contacts,
            ..Self::default()
        })
    }

    /// What the last step did, each touching pair, the hardest pressed first, and each joint, the
    /// most loaded first.
    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let last = &self.last;
        let mut pairs: Vec<crate::physics::Resting> = Vec::new();
        for entry in self
            .contacts
            .entries()
            .iter()
            .filter(|entry| entry.touching())
        {
            let (a, partner) = entry.key.partner();
            let b = match partner {
                ContactPartner::Body(b) => Some(whose(b)),
                ContactPartner::LevelPiece(_) => None,
            };
            let impulse = f32::from_bits(entry.solved_impulse.to_bits());
            crate::physics::Resting::add(&mut pairs, (whose(a), b), entry.kept().len(), impulse);
        }
        let sensors = self.contacts.sensors().iter();
        let sensors: Vec<_> = sensors
            .map(|overlap| [overlap.a, overlap.b].map(|id| crate::physics::Resting::id(whose(id))))
            .collect();
        serde_json::json!({
            "last_step": {
                "awake": last.awake, "asleep": last.asleep, "woke": last.woke, "slept": last.slept,
                "pairs_tested": last.pairs, "contacts": last.active_constraints,
                "contact_points": last.solved, "events": last.events, "joints": last.joints,
                "deepest_overlap": Num(last.deepest).dev_read(),
            },
            "resting": crate::physics::Resting::read(pairs),
            "sensors": sensors,
            "joints": joints::seen(&self.joints),
            "cars": cars::seen(&self.cars),
        })
    }
}
impl crate::Resource for PhysicsContacts3d {}

/// A contact the step reported, read with `Events<Contact3d>` in a rule after the step.
///
/// `a` is the entity with the lower identity and `b` the other, or `None` where `a` met
/// the level. Each carries a point, the normal from `a`, the speed of approach and the
/// normal impulse of the tick, so `impulse` is how hard the two met on any kind. Where one of
/// the two is a sensor, `sensor` is true and nothing pushed.
/// ```
/// use thrum::prelude::*;
/// fn hard(contacts: Events<'_, Contact3d>) -> usize {
///     contacts.read().filter(|c| c.kind == ContactKind::Pressed && c.impulse > 6).count()
/// }
/// ```
#[derive(crate::Event, Copy)]
pub struct Contact3d {
    /// What happened.
    /// ```
    /// fn kind(contact: &thrum::Contact3d) -> thrum::ContactKind { contact.kind }
    /// ```
    pub kind: ContactKind,
    /// The entity with the lower identity.
    /// ```
    /// fn first(contact: &thrum::Contact3d) -> thrum::Entity { contact.a }
    /// ```
    pub a: Entity,
    /// The other entity, or `None` where `a` met the level.
    /// ```
    /// fn on_level(contact: &thrum::Contact3d) -> bool { contact.b.is_none() }
    /// ```
    pub b: Option<Entity>,
    /// The middle of the contact points, or zero for an end with no contact left.
    /// ```
    /// fn at(contact: &thrum::Contact3d) -> thrum::Vec3 { contact.point }
    /// ```
    pub point: Vec3,
    /// The normal from `a` toward `b`, or zero for an end with no contact left.
    /// ```
    /// fn from_a(contact: &thrum::Contact3d) -> thrum::Vec3 { contact.normal }
    /// ```
    pub normal: Vec3,
    /// The speed of approach along the normal. Never negative.
    /// ```
    /// fn struck(contact: &thrum::Contact3d) -> bool { contact.speed > 3 }
    /// ```
    pub speed: Num,
    /// The normal impulse the pair exchanged in the tick.
    /// ```
    /// fn hard(contact: &thrum::Contact3d) -> bool { contact.impulse > 6 }
    /// ```
    pub impulse: Num,
    /// Whether one of the pair is a sensor, which reports an overlap and is not touched.
    /// ```
    /// fn entered(contact: &thrum::Contact3d) -> bool {
    ///     contact.sensor && contact.kind == thrum::ContactKind::Began
    /// }
    /// ```
    pub sensor: bool,
}

impl Contact3d {
    /// The one or two entities.
    /// ```
    /// fn both(contact: &thrum::Contact3d) -> usize { contact.entities().count() }
    /// ```
    pub fn entities(&self) -> impl Iterator<Item = Entity> + use<> {
        std::iter::once(self.a).chain(self.b)
    }

    /// Whether an entity is one of the pair.
    /// ```
    /// fn mine(contact: &thrum::Contact3d, me: thrum::Entity) -> bool { contact.involves(me) }
    /// ```
    pub fn involves(&self, entity: Entity) -> bool {
        self.a == entity || self.b == Some(entity)
    }

    /// The entity `me` met, or `None` where it met the level or is not in the pair.
    /// ```
    /// fn partner(contact: &thrum::Contact3d, me: thrum::Entity) -> Option<thrum::Entity> { contact.other(me) }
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
    /// What each entry's shape was made from, so that a resting world makes none again.
    shapes: Vec<(Collider3d, Num, u64)>,
    events: Vec<ContactEvent>,
    pieces: Vec<u64>,
    materials: Vec<Material>,
    carried: Vec<Carried>,
    /// The dynamic bodies that a rule put somewhere else.
    placed: Vec<usize>,
    moved: Vec<usize>,
    /// The bodies whose entities are attached to others, in entity order.
    attached: Vec<Attached>,
    places: Climb<Transform3d>,
    joints: joints::Scratch,
    cars: cars::Scratch,
    ragdolls: ragdoll::Scratch,
}

/// A body whose entity is attached to another. The step moves it in the world, as it does every
/// body, and its transform is relative to its parent.
#[derive(Clone, Copy)]
struct Attached {
    entity: Entity,
    parent: Entity,
    /// Where its parent stood when the step began.
    onto: Transform3d,
    /// Its place among the step's entries. A body whose parents are too small to leave it a size
    /// has none: it is out of the world until they grow.
    rank: Option<usize>,
    /// Where its own transform had it when the step began.
    position: Vector3,
    turn: Turn,
}

impl Attached {
    /// Its own transform as the step leaves it, relative to its parent at `onto`.
    fn settle(
        &self,
        state: &mut BodyState,
        mut own: Transform3d,
        onto: Transform3d,
    ) -> Seat<Transform3d> {
        let carried = onto != self.onto;
        let (went, spun) = (state.position != self.position, state.turn != self.turn);
        if went || spun || carried {
            let mut local = onto.local(Transform3d {
                position: from_point(state.position),
                rotation: rotation_of(state.turn),
                ..onto.compose(own)
            });
            if state.kind() == BodyKind::Kinematic {
                // By the way it went, so that what the world's numbers round off far from the
                // origin does not add up on a parent that travels for an hour.
                let way = from_point(state.position - self.position);
                local.position = own.position + onto.rotation.inverse().rotate(way) / onto.scale;
            }
            if Stored(local).is_finite() {
                if went || carried {
                    own.position = local.position;
                }
                if (spun || carried) && !state.is_upright() {
                    own.rotation = local.rotation;
                }
            }
        }
        if carried && state.is_upright() {
            state.turn = turn_of(onto.compose(own).rotation);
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
        solved: Option<(&Body, u64)>,
        bodies: &mut Rows<'_, '_, '_, '_>,
        onto: Transform3d,
    ) -> Transform3d {
        let (_, body, at, _) = bodies.get(self.entity).expect("a body the step was given");
        let (was, own) = (*body, *at);
        let mut body = was;
        body.acceleration = Vec3::ZERO;
        if let Some((stepped, shape)) = solved {
            body.state = stepped.state();
            body.shape = shape;
            body.on = Some(self.settle(&mut body.state, own, onto));
        } else {
            body.state.clear_applied();
            body.on = None;
        }
        let now = body.on.map_or(own, |seat| seat.own);
        if body != was || now != own {
            let (_, row, at, _) = bodies.get_mut(self.entity).expect("the row just read");
            *row = body;
            if now != own {
                *at = now;
            }
        }
        now
    }
}

/// A kinematic body that a rule moved by writing its transform, or that went with its parent: the
/// step carries it across the tick and it ends exactly there.
#[derive(Clone, Copy)]
struct Carried {
    rank: usize,
    position: Vector3,
    turn: Turn,
    linear: Vector3,
    angular: Vector3,
}

/// The rigid-body step, named once in a scene's rules: `scene.rules((forces,
/// physics3d::step, contacts))`. Forces a rule applies before it act in the same tick, and
/// a rule after it reads that tick's [`Contact3d`]s. It moves every body a tick, meets
/// the level's solid pieces, and writes each body's place and turn to its entity's
/// `Transform3d`. The joints between the bodies, as a [`Hinge3d`], are solved in it too, and it
/// says with a [`Broke3d`] which of them broke. So are the wheels of a [`Car`], and the limbs of
/// a [`Ragdoll`] that is down.
///
/// A body that no step can move, as one that fell out of the world, stops the game with the
/// entity and the reason.
/// ```
/// use thrum::prelude::*;
/// fn fall(scene: &mut Scene) {
///     scene.on_enter(|mut entities: Entities<'_>| {
///         entities.spawn((Transform3d::at(0, 5, 0), Body3d::dynamic(), Collider3d::sphere(0.5)));
///     });
///     scene.rules(physics3d::step);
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
    mut bodies: Query<'_, (Entity, &mut Body3d, &mut Transform3d, &Collider3d)>,
    physics: Res<'_, Physics3d>,
    mut contacts: ResMut<'_, PhysicsContacts3d>,
    mut events: Emit<'_, Contact3d>,
    mut joints: Joints<'_>,
    level: Level3d<'_>,
    family: Family<'_>,
    tick: Tick,
) -> crate::Result {
    let settings = physics.settings(tick.dt().0);
    SCRATCH.with(|scratch| {
        let scratch = &mut *scratch.borrow_mut();
        scratch.hang(&bodies, &family);
        scratch
            .ragdolls
            .begin(&joints, &bodies, (&level, &family))?;
        scratch.gather(&bodies, &settings)?;
        let shapes = &scratch.shapes;
        let scale = |rank: usize| shapes[rank].1.0;
        let away = |entity| scratch.ragdolls.has(entity) && joints.bodied.get(entity).is_some();
        scratch
            .joints
            .gather(&joints, &scratch.entries, scale, away)?;
        let placed = &scratch.placed;
        scratch
            .cars
            .gather(&joints.cars, &scratch.entries, placed, scale)?;
        let (entries, held) = (&mut scratch.entries, &mut scratch.joints.entries);
        scratch.ragdolls.give(entries, held, settings.tick)?;
        scratch.run(&settings, &mut contacts, &level, tick)?;
        scratch.write(&mut bodies, &family);
        scratch.joints.write(&mut joints, scratch.step.breaks());
        scratch.cars.write(&mut joints.cars);
        let stepped = (&scratch.entries[..], &scratch.joints.entries[..]);
        let ragdolls = &mut scratch.ragdolls;
        ragdolls.write(&mut joints, &mut bodies, stepped, settings.tick);
        for event in &scratch.events {
            events.send(report(event));
        }
        Ok(())
    })
}

/// The step's own query, whose references each have a lifetime of their own.
type Rows<'t, 'a, 'b, 'c> =
    Query<'t, (Entity, &'a mut Body3d, &'b mut Transform3d, &'c Collider3d)>;

impl Scratch {
    /// Find the bodies that are attached to something, and where that stands.
    fn hang(&mut self, bodies: &Rows<'_, '_, '_, '_>, family: &Family<'_>) {
        self.attached.clear();
        let tree = family.tree();
        if !tree.attached() {
            return;
        }
        self.places.clear();
        for (entity, ..) in bodies.iter() {
            if let Some(parent) = tree.parent(entity) {
                let own = |entity| family.own3d(entity);
                self.attached.push(Attached {
                    entity,
                    parent,
                    onto: self.places.world(tree, parent, own),
                    rank: None,
                    position: Vector3::ZERO,
                    turn: Turn::IDENTITY,
                });
            }
        }
    }

    /// Join each body to its shape, with what the rules since the last step did to it.
    fn gather(&mut self, bodies: &Rows<'_, '_, '_, '_>, settings: &Settings) -> crate::Result {
        self.carried.clear();
        self.placed.clear();
        // The limbs that the last step had after them.
        self.entries.truncate(self.shapes.len());
        let mut rank = 0;
        let mut attached = self.attached.iter_mut().peekable();
        for (entity, body, own, collider) in bodies.iter() {
            let hung = attached.next_if(|hung| hung.entity == entity);
            if self.ragdolls.has(entity) {
                continue;
            }
            let seat = hung.as_ref().map(|hung| Seat {
                parent: hung.parent,
                onto: hung.onto,
                own: *own,
            });
            let at = seat.map_or(*own, Seat::place);
            let known = self.shapes.get(rank).filter(|(shape, scale, _)| {
                scale.same_encoding(&at.scale) && shape.same_encoding(collider)
            });
            let known = known.map(|&(_, _, id)| id);
            let id = known.unwrap_or_else(|| shape_id(collider, at.scale));
            let refuse = |why: String| {
                let why = format!("its collider at a scale of {}: {why}", at.scale.f32());
                refused(STEP3D_NAME, Some(entity), &why, RESIZED)
            };
            let mut state = body.state;
            if body.shape != id {
                state = match body.with_shape(collider, at.scale) {
                    Ok(shaped) => shaped.state,
                    // What its parents shrink to nothing is out of the world until they grow.
                    Err(_)
                        if at.scale.abs() < own.scale.abs()
                            && body.with_shape(collider, own.scale).is_ok() =>
                    {
                        continue;
                    }
                    Err(why) => return Err(refuse(why)),
                };
            }
            if let (Some(was), Some(now)) = (body.on, seat)
                && state.kind() == BodyKind::Kinematic
                && was.parent == now.parent
                && was.onto.rotation != now.onto.rotation
            {
                // Its own velocity and spin go round with what it is attached to.
                let round = now.onto.rotation * was.onto.rotation.inverse();
                state.linear = point(round.rotate(from_point(state.linear)));
                state.angular = point(round.rotate(from_point(state.angular)));
            }
            state.went = None;
            let mut stood = state;
            (stood.position, stood.turn) = (point(at.position), turn_of(at.rotation));
            let left = (stood.position, stood.turn) != (state.position, state.turn);
            match Seat::moved(body.on, seat, left).filter(|_| left) {
                None => stood = state,
                Some(moved) if state.kind() == BodyKind::Kinematic && moved != Moved::Rehung => {
                    let (position, turn) = if moved == Moved::WithParent {
                        stood.coasted(settings)
                    } else {
                        (stood.position, stood.turn)
                    };
                    self.carried.push(Carried {
                        rank,
                        position,
                        turn,
                        linear: state.linear,
                        angular: state.angular,
                    });
                    state.linear = (position - state.position) * (N::ONE / settings.tick);
                    state.angular = turned_in(state.turn, turn, settings.tick);
                    state.went = Some([state.linear, state.angular]);
                }
                Some(moved) => {
                    stood.wake();
                    state = stood;
                    if moved != Moved::WithParent {
                        self.placed.push(rank);
                    }
                }
            }
            if let Some(hung) = hung {
                hung.rank = Some(rank);
                (hung.position, hung.turn) = (stood.position, stood.turn);
            }
            state.apply_force(point(body.acceleration * Num(state.mass())));
            let id = StableId(entity.0);
            if known.is_some() {
                let entry = &mut self.entries[rank];
                entry.id = id;
                entry.body.set_state(state);
                rank += 1;
                continue;
            }
            let shape = body_shape(collider, at.scale).map_err(refuse)?;
            let entry = BodyEntry {
                id,
                body: Body::new(shape, state),
            };
            let shape = (*collider, at.scale, shape_id(collider, at.scale));
            if let Some(slot) = self.shapes.get_mut(rank) {
                *slot = shape;
                self.entries[rank] = entry;
            } else {
                self.shapes.push(shape);
                self.entries.push(entry);
            }
            rank += 1;
        }
        self.shapes.truncate(rank);
        self.entries.truncate(rank);
        Ok(())
    }

    fn run(
        &mut self,
        settings: &Settings,
        contacts: &mut PhysicsContacts3d,
        level: &Level3d<'_>,
        tick: Tick,
    ) -> crate::Result {
        let (fixed, pieces) = level.pieces();
        self.pieces.clear();
        self.pieces.extend(pieces);
        self.materials.clear();
        self.materials.extend(level.feels().map(Feel::material));
        let ground = LevelInput {
            level: fixed,
            layers: u64::MAX,
            friction: GROUND_FRICTION,
            restitution: N::ZERO,
            piece_ids: Some(&self.pieces),
            materials: Some(&self.materials),
        };
        self.events.clear();
        let world = Joined {
            bodies: &mut self.entries,
            joints: &mut self.joints.entries,
            cars: &mut self.cars.entries,
        };
        self.step
            .step_joined(
                tick.number().0,
                settings,
                world,
                Some(ground),
                &mut contacts.contacts,
                &mut self.events,
            )
            .map_err(|error| refusal(error, &self.entries))?;
        contacts.last = self.step.stats();
        #[cfg(feature = "dev")]
        {
            contacts.joints.clear();
            let own = self.joints.entries.iter();
            let own = own.filter(|entry| limb_owner(entry.joint.b) == entry.joint.b);
            contacts.joints.extend(own);
            contacts.cars.clone_from(&self.cars.entries);
            contacts.presses.clear();
            contacts.presses.extend(self.step.presses(settings.tick));
        }
        if let Some(lost) = self
            .entries
            .iter()
            .find(|entry| !entry.body.state().is_finite())
        {
            return Err(refusal(StepError::Body(lost.id), &self.entries));
        }
        for carried in &self.carried {
            let body = &mut self.entries[carried.rank].body;
            body.position = carried.position;
            body.turn = carried.turn;
            body.linear = carried.linear;
            body.angular = carried.angular;
        }
        Ok(())
    }

    /// Give back what the step changed. A body that sleeps is not written.
    fn write(&mut self, bodies: &mut Rows<'_, '_, '_, '_>, family: &Family<'_>) {
        self.moved.clear();
        let mut attached = self.attached.iter().peekable();
        let mut rank = 0;
        for (entity, body, _, _) in bodies.iter() {
            if let Some(hung) = attached.next_if(|hung| hung.entity == entity) {
                rank += usize::from(hung.rank.is_some());
                continue;
            }
            if self.ragdolls.has(entity) {
                continue;
            }
            let changed = body.state != self.entries[rank].body.state()
                || body.shape != self.shapes[rank].2
                || body.acceleration != Vec3::ZERO
                || body.on.is_some();
            if changed {
                self.moved.push(rank);
            }
            rank += 1;
        }
        for &rank in &self.moved {
            let entry = &self.entries[rank];
            let entity = Entity(entry.id.0);
            let (_, body, at, _) = bodies.get_mut(entity).expect("a body the step was given");
            let state = entry.body.state();
            // An upright body and one a rule moved keep the very values the rule wrote.
            if point(at.position) != state.position {
                at.position = from_point(state.position);
            }
            if turn_of(at.rotation) != state.turn {
                at.rotation = rotation_of(state.turn);
            }
            body.state = state;
            body.shape = self.shapes[rank].2;
            body.acceleration = Vec3::ZERO;
            body.on = None;
        }
        self.write_attached(bodies, family);
    }

    /// Give each attached body its place as a transform relative to its parent.
    fn write_attached(&mut self, bodies: &mut Rows<'_, '_, '_, '_>, family: &Family<'_>) {
        let Self {
            attached,
            entries,
            shapes,
            places,
            ..
        } = self;
        let solved = |hung: &Attached| hung.rank.map(|rank| (&entries[rank].body, shapes[rank].2));
        let dynamic = |hung: &Attached| {
            solved(hung).is_some_and(|(body, _)| body.kind() == BodyKind::Dynamic)
        };
        // A kinematic or a fixed body goes on with its parent, wherever the step has taken that,
        // and a kinematic one by its own velocity as well.
        for hung in attached.iter().filter(|hung| !dynamic(hung)) {
            hung.write(solved(hung), bodies, hung.onto);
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
                    hung.write(solved(hung), bodies, onto)
                } else {
                    let own = bodies.get(entity).map(|(_, _, at, _)| *at);
                    let own = own.or_else(|| family.own3d(entity));
                    own.unwrap_or(Transform3d::ORIGIN)
                };
                onto.map_or(own, |onto| onto.compose(own))
            });
        }
    }
}

/// The spin that takes one turn to another in a tick, the short way round.
fn turned_in(from: Turn, to: Turn, dt: N) -> Vector3 {
    let back = Turn {
        x: -from.x,
        y: -from.y,
        z: -from.z,
        ..from
    };
    let mut turn = to.then(back);
    if turn.w < N::ZERO {
        turn = Turn {
            w: -turn.w,
            x: -turn.x,
            y: -turn.y,
            z: -turn.z,
        };
    }
    let axis = Vector3::new(turn.x, turn.y, turn.z);
    let sine = axis.length();
    if sine <= N::ZERO {
        return Vector3::ZERO;
    }
    let half = Angle::of(crate::vec2(Num(turn.w), Num(sine))).turns_now().0;
    axis * (half * N::from_i32(2) * TAU / (sine * dt))
}

/// The entity whose body this is, or whose limb.
fn whose(id: StableId) -> Entity {
    Entity(limb_owner(id).0)
}

fn report(event: &ContactEvent) -> Contact3d {
    let a = whose(event.a);
    let b = match event.partner {
        ContactPartner::Body(b) => Some(whose(b)),
        ContactPartner::LevelPiece(_) => None,
    };
    let normal = from_point(event.normal);
    // The step has a limb after every body, and here whoever it is of keeps the place of its own.
    let (a, b, normal) = match b {
        Some(b) if b < a => (b, Some(a), -normal),
        _ => (a, b, normal),
    };
    Contact3d {
        kind: match event.kind {
            ContactEventKind::Begin => ContactKind::Began,
            ContactEventKind::Pressed => ContactKind::Pressed,
            ContactEventKind::End => ContactKind::Ended,
        },
        a,
        b,
        point: from_point(event.point),
        normal,
        speed: Num(event.speed),
        impulse: Num(event.impulse),
        sensor: event.sensor,
    }
}

/// What to do about a body whose collider has no size where the step finds it.
const RESIZED: &str = "Correct the rule that last wrote the scale of the entity's Transform3d, or of what it is attached to: a body needs one that is finite and not zero.";

/// Say which body the solver refused, and why.
fn refusal(error: StepError, entries: &[BodyEntry]) -> crate::Error {
    let (id, why, remedy) = match error {
        StepError::Body(id) => {
            let body = entries.iter().find(|entry| entry.id == id);
            let state = body.expect("a body the step was given").body.state();
            let why = match state.check() {
                Err(why) => why.to_string(),
                Ok(()) => format!(
                    "its body reaches outside the world, which ends {} m from the origin, from {:?}",
                    thrum_sim3d::DOMAIN_BOUND,
                    from_point(state.position)
                ),
            };
            (Some(whose(id)), why, MOVED)
        }
        StepError::Settings => (
            None,
            String::from(
                "the scene's Physics3d has a gravity that is not a finite number, or a report threshold below zero",
            ),
            SETTINGS,
        ),
        _ => (None, error.to_string(), MOVED),
    };
    refused(STEP3D_NAME, id, &why, remedy)
}
