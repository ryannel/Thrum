//! Joints: a door, a drawer, a chain, a rope's pull and a bond that breaks, each a component
//! beside a body, solved by [`step`](super::step).
//!
//! A joint's component keeps its settings, the pushes it starts the next tick from, and what it
//! read in the last one, as `Body3d` keeps its body. So a save, a rewind and a late joiner have
//! all of it. The solving is `thrum-dynamics3d`'s.
use thrum_core::{
    StableId,
    profile::{Number as N, StateDecode, StateEncode},
};
use thrum_dynamics3d::{
    Aim, Body, BodyEntry, Frame, Joint, JointBreak, JointEntry, JointId, JointKind, Motor, Spring,
    Turn, Vector3,
};

use super::{STEP3D_NAME, TAU, from_point, point, refused};
use crate::{
    Angle, Data, Emit, Entity, Event, Num, Query, Vec3,
    data::{DataReader, DataWriter, InvalidData},
};

/// What every kind of joint keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    joint: Joint,
    /// Where on its body it holds, and the axis it has there, as the game gave them.
    point: Vec3,
    axis: Vec3,
    /// The body it holds, if it is another entity's.
    of: Option<Entity>,
    /// The body it holds on to, or none for the world.
    to: Option<Entity>,
    /// Where it holds on to that, if not where its own point stands when it is made.
    end: Option<Vec3>,
    /// How soon a spring stops.
    damped: N,
    made: Made,
}

/// Whether a joint knows where its bodies stood when it took hold of them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Made {
    /// Not yet, and both its bodies have to be there.
    New,
    Yes,
    /// It broke, and takes hold again where things stand, if its bodies are still there.
    Mended,
}

impl Held {
    fn new(kind: JointKind, at: Vec3, axis: Vec3, friction: N) -> Self {
        let nobody = StableId(0);
        let mut joint = Joint::new(kind, None, nobody, [Frame::default(); 2]);
        joint.friction = friction;
        Self {
            joint,
            point: at,
            axis,
            of: None,
            to: None,
            end: None,
            damped: N::ONE,
            made: Made::New,
        }
    }

    fn springs_to(&mut self, rest: N, beats: Num) {
        self.joint.spring = Some(Spring {
            rest,
            hertz: beats.0,
            ratio: self.damped,
        });
    }

    fn damp(&mut self, ratio: Num) {
        self.damped = ratio.0;
        if let Some(spring) = &mut self.joint.spring {
            spring.ratio = ratio.0;
        }
    }

    /// A motor holds still until a rule tells it more, but leaves a spring to itself.
    fn motor(&mut self, most: Num) {
        let aim = match self.joint.motor {
            Some(motor) => motor.aim,
            None if self.joint.spring.is_some() => None,
            None => Some(Aim::Speed(N::ZERO)),
        };
        self.joint.motor = Some(Motor { most: most.0, aim });
    }

    /// Tell the motor something. A joint with no motor has nothing to tell.
    fn aim(&mut self, aim: Option<Aim>) {
        if let Some(motor) = &mut self.joint.motor {
            motor.aim = aim;
        }
    }

    fn mend(&mut self) {
        if self.joint.is_broken() {
            self.joint.mend();
            self.made = Made::Mended;
        }
    }

    /// Hold on to another body, or to another point of it, from where things stand in the next step.
    fn hold_on_to(&mut self, to: Option<Entity>, end: Option<Vec3>) {
        if (self.to, self.end) != (to, end) {
            (self.to, self.end) = (to, end);
            self.made = Made::New;
        }
    }

    /// Take hold of the bodies as they stand, unless the joint has them already. Says why when
    /// one of them is not there.
    fn take_hold(&mut self, owner: Entity, bodies: &Bodies<'_>) -> Result<(), String> {
        if self.made == Made::Yes {
            return Ok(());
        }
        let mut joint = self.joint;
        let id = |entity: Entity| StableId(entity.0);
        joint.b = id(self.of.unwrap_or(owner));
        joint.a = self.to.map(id);
        let own = bodies.get(joint.b);
        let other = joint.a.map(|a| bodies.get(a).ok_or(a)).transpose();
        let missing = match (own, other) {
            (None, _) => Some(joint.b),
            (_, Err(a)) => Some(a),
            _ => None,
        };
        if let Some(missing) = missing {
            if self.made == Made::Mended {
                self.joint.break_apart();
                return Ok(());
            }
            if (bodies.away)(Entity(missing.0)) {
                // It lets go of him as it would have when he fell, and the step says so and where.
                if let Some(own) = own {
                    joint.frames[1].at = point(self.point) * own.scale;
                }
                self.joint = joint;
                self.made = Made::Yes;
                return Ok(());
            }
            let whose = if missing == id(owner) {
                String::from("its own entity")
            } else {
                format!("entity {}", Entity(missing.0))
            };
            return Err(format!("it holds {whose}, which has no Body3d"));
        }
        let (own, other) = (own.expect("a body"), other.expect("a body, or the world"));
        joint.frames[1] = Frame {
            at: point(self.point) * own.scale,
            turn: facing(self.axis).ok_or("its axis has no direction")?,
        };
        let on = other.map(|other| &**other.body);
        joint.frames[0] = Joint::meeting(joint.frames[1], own.body, on);
        // A line that names no point of what it is tied to is tied to its middle.
        let middle = matches!(joint.kind, JointKind::Tether { .. }) && other.is_some();
        if let Some(end) = self.end.or(middle.then_some(Vec3::ZERO)) {
            joint.frames[0].at = point(end) * other.map_or(N::ONE, |other| other.scale);
        }
        self.joint = joint;
        self.made = Made::Yes;
        Ok(())
    }

    #[cfg(feature = "dev")]
    fn seen(&self, unit: Unit) -> crate::dev::FieldValue {
        let reading = self.joint.reading();
        let mut seen = serde_json::json!({
            "of": self.of.map(crate::physics::Resting::id),
            "to": self.to.map_or_else(|| "world".into(), crate::physics::Resting::id),
            "broken": self.joint.is_broken(),
            "load": Num(reading.load).dev_read(),
            "torque": Num(reading.torque).dev_read(),
            "breaks_at": self.joint.breaks_at.map(|most| Num(most).dev_read()),
        });
        let fields = seen.as_object_mut().expect("an object");
        let (name, size) = match unit {
            Unit::Degrees => ("degrees", DEGREES),
            Unit::Metres => ("metres", N::ONE),
            Unit::None => return seen,
        };
        fields.insert(name.into(), Num(reading.place * size).dev_read());
        let speed = match unit {
            Unit::Degrees => reading.speed / TAU,
            _ => reading.speed,
        };
        fields.insert("speed".into(), Num(speed).dev_read());
        let stops = self.joint.stops;
        let stops = stops.map(|stops| stops.map(|stop| Num(stop * size).dev_read()));
        fields.insert("stops".into(), serde_json::json!(stops));
        let motor = self.joint.motor.map(|motor| {
            serde_json::json!({
                "most": Num(motor.most).dev_read(),
                "gives": Num(reading.drive).dev_read(),
                "let_go": motor.aim.is_none(),
            })
        });
        fields.insert("motor".into(), serde_json::json!(motor));
        seen
    }
}

/// How a joint reads the way it leaves free.
#[cfg(feature = "dev")]
#[derive(Clone, Copy)]
enum Unit {
    Degrees,
    Metres,
    None,
}

/// Degrees in a radian.
const DEGREES: N = N::literal(360.0 / std::f32::consts::TAU);

/// The turn that takes X to a direction, or none for a direction with no length.
fn facing(axis: Vec3) -> Option<Turn> {
    let axis = point(axis);
    let length = axis.length();
    if !length.is_finite() || length <= N::ZERO {
        return None;
    }
    let axis = axis / length;
    let ahead = Vector3::AXES[0];
    let across = ahead.cross(axis);
    let near = N::ONE + ahead.dot(axis);
    if near > N::literal(1.0e-4) {
        Turn::new(near, across.x, across.y, across.z)
    } else {
        // Straight back: half a turn about Y.
        Turn::new(N::ZERO, N::ZERO, N::ONE, N::ZERO)
    }
}

/// The bodies of a step, by identity.
struct Bodies<'a> {
    entries: &'a [BodyEntry],
    /// Each body's identity, its place in `entries` and its scale, in the order of identities.
    order: &'a [(StableId, usize, N)],
    /// Whether an entity's body is out of the world for now, because he is down or gets up.
    away: &'a dyn Fn(Entity) -> bool,
}

#[derive(Clone, Copy)]
struct Stands<'a> {
    body: &'a Body,
    scale: N,
}

impl<'a> Bodies<'a> {
    fn get(&self, id: StableId) -> Option<Stands<'a>> {
        let at = self.order.binary_search_by_key(&id, |body| body.0).ok()?;
        let (_, entry, scale) = self.order[at];
        Some(Stands {
            body: &self.entries[entry].body,
            scale,
        })
    }
}

/// A joint's component, for the step.
trait Jointed: crate::data::WritableComponent + Copy {
    /// Which of its entity's joints it is.
    const SLOT: u8;
    const NAME: &'static str;
    fn held(&self) -> &Held;
    fn held_mut(&mut self) -> &mut Held;
}

/// What a scene's bodies are fitted with, for its one step: the joints between them and the wheels
/// under them.
///
/// ```
/// use thrum::prelude::*;
/// fn yard(scene: &mut Scene) { scene.rules(physics3d::step); }
/// ```
#[doc(hidden)]
#[derive(crate::Params)]
pub struct Joints<'t> {
    hinges: Query<'t, (Entity, &'t mut Hinge3d)>,
    slides: Query<'t, (Entity, &'t mut Slide3d)>,
    balls: Query<'t, (Entity, &'t mut Ball3d)>,
    welds: Query<'t, (Entity, &'t mut Weld3d)>,
    tethers: Query<'t, (Entity, &'t mut Tether3d)>,
    pub(super) cars: Query<'t, (Entity, &'t mut super::Car)>,
    pub(super) limp: Query<
        't,
        (
            Entity,
            &'t mut super::Ragdoll,
            &'t mut crate::Transform3d,
            Option<&'t crate::Model>,
        ),
        crate::Without<super::Body3d>,
    >,
    pub(super) bodied: Query<
        't,
        (Entity, &'t mut super::Ragdoll, Option<&'t crate::Model>),
        crate::With<super::Body3d>,
    >,
    broken: Emit<'t, Broke3d>,
}

/// What the step keeps of the joints between calls: work, and nothing a later tick depends on.
#[derive(Default)]
pub(super) struct Scratch {
    pub(super) entries: Vec<JointEntry>,
    held: Vec<Held>,
    order: Vec<(StableId, usize, N)>,
    moved: Vec<usize>,
}

/// What to do about a joint that cannot be.
const REMEDY: &str = "A joint needs a Body3d with a Collider3d on its own entity, or on the one that `of` names, and on the one that `to` names. Its axis is not zero, its stops go from the lower to the higher, and no length, strength or friction is below zero.";

/// The scale of the body at a place in the step, and whether an entity's body is out of the world.
type Of<'a> = (&'a dyn Fn(usize) -> N, &'a dyn Fn(Entity) -> bool);

impl Scratch {
    /// Take in every joint, in the order that `write` gives them back.
    pub(super) fn gather(
        &mut self,
        joints: &Joints<'_>,
        bodies: &[BodyEntry],
        scale: impl Fn(usize) -> N,
        away: impl Fn(Entity) -> bool,
    ) -> crate::Result {
        self.entries.clear();
        self.held.clear();
        self.order.clear();
        let of: Of<'_> = (&scale, &away);
        let gathered = self
            .gather_kind(&joints.hinges, bodies, of)
            .and_then(|()| self.gather_kind(&joints.slides, bodies, of))
            .and_then(|()| self.gather_kind(&joints.balls, bodies, of))
            .and_then(|()| self.gather_kind(&joints.welds, bodies, of))
            .and_then(|()| self.gather_kind(&joints.tethers, bodies, of));
        gathered.map_err(|(entity, why)| refused(STEP3D_NAME, Some(entity), &why, REMEDY))
    }

    /// Give back what the step changed, and say what broke.
    pub(super) fn write(&mut self, joints: &mut Joints<'_>, broken: &[JointBreak]) {
        let next = self.write_kind(&mut joints.hinges, 0);
        let next = self.write_kind(&mut joints.slides, next);
        let next = self.write_kind(&mut joints.balls, next);
        let next = self.write_kind(&mut joints.welds, next);
        self.write_kind(&mut joints.tethers, next);
        for broke in broken {
            joints.broken.send(report(broke));
        }
    }

    fn gather_kind<J: Jointed>(
        &mut self,
        joints: &Query<'_, (Entity, &mut J)>,
        bodies: &[BodyEntry],
        (scale, away): Of<'_>,
    ) -> Result<(), (Entity, String)> {
        for (entity, joint) in joints {
            if self.order.is_empty() {
                let places = bodies.iter().enumerate();
                self.order
                    .extend(places.map(|(at, entry)| (entry.id, at, scale(at))));
                self.order.sort_unstable_by_key(|body| body.0);
            }
            let bodies = Bodies {
                entries: bodies,
                order: &self.order,
                away,
            };
            let mut held = *joint.held();
            let refuse = |why: String| (entity, format!("its {}: {why}", J::NAME));
            held.take_hold(entity, &bodies).map_err(refuse)?;
            held.joint.check().map_err(|why| refuse(why.to_string()))?;
            self.held.push(held);
            self.entries.push(JointEntry {
                id: JointId {
                    owner: StableId(entity.0),
                    slot: J::SLOT,
                },
                joint: held.joint,
            });
        }
        Ok(())
    }

    /// Give back one kind of joint, `from` being the place of its first. Returns the next kind's.
    fn write_kind<J: Jointed>(
        &mut self,
        joints: &mut Query<'_, (Entity, &mut J)>,
        from: usize,
    ) -> usize {
        self.moved.clear();
        let mut at = from;
        for (_, joint) in &*joints {
            self.held[at].joint = self.entries[at].joint;
            if *joint.held() != self.held[at] {
                self.moved.push(at);
            }
            at += 1;
        }
        for &moved in &self.moved {
            let owner = Entity(self.entries[moved].id.owner.0);
            let (_, joint) = joints.get_mut(owner).expect("a joint the step was given");
            *joint.held_mut() = self.held[moved];
        }
        at
    }
}

fn report(broke: &JointBreak) -> Broke3d {
    Broke3d {
        entity: Entity(broke.id.owner.0),
        point: from_point(broke.point),
        load: Num(broke.load),
        torque: Num(broke.torque),
    }
}

/// What every kind of joint has: whom it holds, when it breaks and what it carries.
macro_rules! joint {
    ($(#[$about:meta])* $name:ident, $slot:literal, $unit:ident, $made:literal) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name(Held);

        impl $name {
            /// Hold on to another entity's body. Without this it holds on to the world.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("fn held(other: Entity) -> ", stringify!($name), " { ", $made, ".to(other) }")]
            /// ```
            #[must_use]
            pub fn to(mut self, other: impl Into<Option<Entity>>) -> Self {
                self.0.hold_on_to(other.into(), None);
                self
            }

            /// Hold another entity's body, and not the one of the entity that has the joint. An
            /// entity with no body carries a second joint of a kind this way.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("fn second(this: Entity, that: Entity) -> impl Spawn { (Transform3d::ORIGIN, ", $made, ".of(this).to(that)) }")]
            /// ```
            #[must_use]
            pub fn of(mut self, body: Entity) -> Self {
                if self.0.of != Some(body) {
                    self.0.of = Some(body);
                    self.0.made = Made::New;
                }
                self
            }

            /// Let the two bodies it joins touch each other, as others do.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".touching();")]
            /// ```
            #[must_use]
            pub fn touching(mut self) -> Self {
                self.0.joint.touching = true;
                self
            }

            /// Break when it carries more than this pull, in newtons.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".breaks_at(1_500);")]
            /// ```
            #[must_use]
            pub fn breaks_at(mut self, newtons: impl Into<Num>) -> Self {
                self.0.joint.breaks_at = Some(newtons.into().0);
                self
            }

            /// The pull it carried in the last step, in newtons.
            /// ```
            #[doc = concat!("fn strained(joint: &thrum::", stringify!($name), ") -> bool { joint.load() > 1_000 }")]
            /// ```
            pub fn load(&self) -> Num {
                Num(self.0.joint.reading().load)
            }

            /// Whether it broke or lost one of its bodies. It holds nothing then.
            /// ```
            #[doc = concat!("fn gone(joint: &thrum::", stringify!($name), ") -> bool { joint.broken() }")]
            /// ```
            pub fn broken(&self) -> bool {
                self.0.joint.is_broken()
            }

            /// Hold again after it broke, from where things stand in the next step.
            /// ```
            #[doc = concat!("fn repair(joint: &mut thrum::", stringify!($name), ") { joint.mend(); }")]
            /// ```
            pub fn mend(&mut self) {
                self.0.mend();
            }
        }

        impl Jointed for $name {
            const SLOT: u8 = $slot;
            const NAME: &'static str = stringify!($name);
            fn held(&self) -> &Held {
                &self.0
            }
            fn held_mut(&mut self) -> &mut Held {
                &mut self.0
            }
        }

        impl Data for $name {
            const SCHEMA: &'static str = concat!(
                "thrum::physics3d::", stringify!($name),
                "(thrum-dynamics3d joint, point, axis, of, to, end, damped, made)"
            );
            const MAX_ENCODED_BYTES: usize = 384;

            fn same_encoding(&self, other: &Self) -> bool {
                let digest = |held: &Held| {
                    let mut digest = thrum_core::profile::Digest::default();
                    held.write(&mut DataWriter::new(&mut digest));
                    digest.finish()
                };
                // Equal ones may still differ in a zero's sign.
                self == other && digest(&self.0) == digest(&other.0)
            }

            fn write(&self, writer: &mut DataWriter<'_, '_>) {
                self.0.write(writer);
            }

            fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
                Held::read(reader).map(Self)
            }

            #[cfg(feature = "dev")]
            fn dev_read(&self) -> crate::dev::FieldValue {
                self.0.seen(Unit::$unit)
            }
        }
        impl crate::Component for $name {}
        impl crate::data::WritableComponent for $name {}
        impl crate::data::FrameComponent for $name {}
    };
}

impl Held {
    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.joint.encode(writer.digest);
        self.point.write(writer);
        self.axis.write(writer);
        self.of.write(writer);
        self.to.write(writer);
        self.end.write(writer);
        Num(self.damped).write(writer);
        let made = match self.made {
            Made::New => 0_u8,
            Made::Yes => 1,
            Made::Mended => 2,
        };
        made.write(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(Self {
            joint: Joint::decode(reader.0).map_err(|_| InvalidData)?,
            point: reader.field("point")?,
            axis: reader.field("axis")?,
            of: reader.field("of")?,
            to: reader.field("to")?,
            end: reader.field("end")?,
            damped: reader.field::<Num>("damped")?.0,
            made: match reader.field::<u8>("made")? {
                0 => Made::New,
                1 => Made::Yes,
                2 => Made::Mended,
                _ => return Err(InvalidData),
            },
        })
    }
}

/// What bears against turning, for the joints that have an axis or are stiff.
macro_rules! turning {
    ($name:ident, $made:literal) => {
        impl $name {
            /// Break when it bears more than this against turning, in newton metres.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".breaks_at_torque(400);")]
            /// ```
            #[must_use]
            pub fn breaks_at_torque(mut self, newton_metres: impl Into<Num>) -> Self {
                self.0.joint.breaks_at_torque = Some(newton_metres.into().0);
                self
            }

            /// What it bore against turning in the last step, in newton metres.
            /// ```
            #[doc = concat!("fn bent(joint: &thrum::", stringify!($name), ") -> bool { joint.torque() > 100 }")]
            /// ```
            pub fn torque(&self) -> Num {
                Num(self.0.joint.reading().torque)
            }
        }
    };
}

/// The friction of a pin or a line.
macro_rules! rubbing {
    ($name:ident, $made:literal, $says:literal) => {
        impl $name {
            #[doc = $says]
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".friction(0.05);")]
            /// ```
            #[must_use]
            pub fn friction(mut self, share: impl Into<Num>) -> Self {
                self.0.joint.friction = share.into().0;
                self
            }
        }
    };
}

joint!(
    /// Holds a body so that it only turns about an axis: a door, a wheel, a lever, a drawbridge.
    ///
    /// The point and the axis are the body's own. Where things stand when the joint is made is
    /// zero, and [`degrees`](Self::degrees) counts from there.
    /// ```
    /// use thrum::prelude::*;
    /// fn door() -> impl Spawn {
    ///     let hinge = Hinge3d::new(vec3(-0.5, 0, 0), Vec3::UP).springs_to(Angle::ZERO, 0.5);
    ///     (Transform3d::at(0, 1.02, 0), Body3d::dynamic().mass(25), Collider3d::cuboid(1, 2, 0.05), hinge)
    /// }
    /// ```
    Hinge3d,
    0,
    Degrees,
    "Hinge3d::new(vec3(0, 1, 0), Vec3::UP)"
);
turning!(Hinge3d, "Hinge3d::new(vec3(0, 1, 0), Vec3::UP)");
rubbing!(
    Hinge3d,
    "Hinge3d::new(vec3(0, 1, 0), Vec3::UP)",
    "Set what its pin resists, in newton metres for each newton that it carries. It is 0.002 unless said, an oiled pin."
);

joint!(
    /// Holds a body so that it only moves along an axis: a lift, a drawer, a piston.
    /// ```
    /// use thrum::prelude::*;
    /// fn drawer(chest: Entity) -> impl Spawn {
    ///     let runner = Slide3d::new(Vec3::ZERO, vec3(0, 0, 1)).to(chest).stops(0, 0.4);
    ///     (Transform3d::at(0, 0.5, 0), Body3d::dynamic().mass(3), Collider3d::cuboid(0.5, 0.2, 0.45), runner)
    /// }
    /// ```
    Slide3d,
    1,
    Metres,
    "Slide3d::new(Vec3::ZERO, Vec3::UP)"
);
turning!(Slide3d, "Slide3d::new(Vec3::ZERO, Vec3::UP)");
rubbing!(
    Slide3d,
    "Slide3d::new(Vec3::ZERO, Vec3::UP)",
    "Set what its runner resists, as a share of the pull across it. It is 0.002 unless said, an oiled one."
);

joint!(
    /// Holds a point of a body and lets it turn every way: a link of a chain, a tow hitch, a lamp
    /// on its hook.
    /// ```
    /// use thrum::prelude::*;
    /// fn link(above: Entity, y: Num) -> impl Spawn {
    ///     let hold = Ball3d::new(vec3(0, 0.1, 0)).to(above);
    ///     (Transform3d::at(0, y, 0), Body3d::dynamic().mass(2), Collider3d::capsule(0.03, 0.2), hold)
    /// }
    /// ```
    Ball3d,
    2,
    None,
    "Ball3d::new(vec3(0, 1, 0))"
);
turning!(Ball3d, "Ball3d::new(vec3(0, 1, 0))");
rubbing!(
    Ball3d,
    "Ball3d::new(vec3(0, 1, 0))",
    "Set what it resists, in newton metres for each newton that it carries. It is 0.02 unless said, so that a chain comes to rest."
);

joint!(
    /// Holds a body fast to another until it breaks: a crate nailed to a wall, a wing on a hull.
    /// ```
    /// use thrum::prelude::*;
    /// fn plank(hull: Entity) -> impl Spawn {
    ///     let nails = Weld3d::new().to(hull).breaks_at(4_000);
    ///     (Transform3d::at(0, 1, 0), Body3d::dynamic().mass(8), Collider3d::cuboid(2, 0.1, 0.3), nails)
    /// }
    /// ```
    Weld3d,
    3,
    None,
    "Weld3d::new()"
);
turning!(Weld3d, "Weld3d::new()");

joint!(
    /// Lets a body go no farther from a point than its length: a crane's line, a leash, a swing.
    /// It weighs nothing and draws nothing. To show it, stretch a thin [`Model`](crate::Model) from
    /// end to end in a rule after the step: the chapter on joints has that rule.
    /// ```
    /// use thrum::prelude::*;
    /// fn hook(jib: Entity) -> impl Spawn {
    ///     let line = Tether3d::new(vec3(0, 0.25, 0), 4).to_point(jib, vec3(0, 0, -5));
    ///     (Transform3d::at(0, 3.75, -5), Body3d::dynamic().mass(80), Collider3d::sphere(0.25), line)
    /// }
    /// ```
    Tether3d,
    4,
    Metres,
    "Tether3d::new(Vec3::ZERO, 2)"
);

rubbing!(
    Tether3d,
    "Tether3d::new(Vec3::ZERO, 2)",
    "Set how soon a swing on it dies, as a share of its pull. It is 0.01 unless said, which stops a hook within a minute. At 0 it swings for ever."
);

/// The way that a hinge and a slide leave free.
macro_rules! free_way {
    ($name:ident, $most:literal, $place:ty, $size:expr, $between:expr, $speed:expr, $made:literal, $stops:literal, $rest:literal) => {
        impl $name {
            /// Stop it at both ends, counted from where it stands when it is made.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".stops(", $stops, ");")]
            /// ```
            #[must_use]
            pub fn stops(mut self, low: impl Into<$place>, high: impl Into<$place>) -> Self {
                self.0.joint.stops = Some($between(low.into(), high.into()));
                self
            }

            /// Pull it back to a place at so many swings a second, whatever it weighs. It stops
            /// there without swinging past, unless it is [`damped`](Self::damped) less.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".springs_to(", $rest, ", 0.5);")]
            /// ```
            #[must_use]
            pub fn springs_to(mut self, rest: impl Into<$place>, beats: impl Into<Num>) -> Self {
                self.0.springs_to($size(rest.into()), beats.into());
                self
            }

            /// Set how soon a spring stops: 1 does not swing past its rest, and 0.2 swings a while.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".springs_to(", $rest, ", 1).damped(0.2);")]
            /// ```
            #[must_use]
            pub fn damped(mut self, ratio: impl Into<Num>) -> Self {
                self.0.damp(ratio.into());
                self
            }

            #[doc = concat!("Give it a motor of at most this many ", $most, ". It holds still until a rule tells it")]
            /// what to do, and one with a spring too leaves the work to that until then.
            /// ```
            /// # use thrum::prelude::*;
            #[doc = concat!("let _ = ", $made, ".motor(200);")]
            /// ```
            #[must_use]
            pub fn motor(mut self, most: impl Into<Num>) -> Self {
                self.0.motor(most.into());
                self
            }

            /// Let the motor go: it swings freely, or its spring pulls it back.
            /// ```
            #[doc = concat!("fn release(joint: &mut thrum::", stringify!($name), ") { joint.let_go(); }")]
            /// ```
            pub fn let_go(&mut self) {
                self.0.aim(None);
            }

            /// How fast it moved in the last step, in the way that its place grows.
            /// ```
            #[doc = concat!("fn moves(joint: &thrum::", stringify!($name), ") -> bool { joint.speed().abs() > 0.1 }")]
            /// ```
            pub fn speed(&self) -> Num {
                Num(self.0.joint.reading().speed / $speed)
            }
        }
    };
}

/// An angle in radians, the short way round from none.
fn radians(angle: Angle) -> N {
    angle.signed_turns().0 * TAU
}

/// Two stops in radians, the second on from the first. An `Angle` does not know 270 degrees from
/// 90 back, so a lid may open from 0 to 270.
fn from_to(low: Angle, high: Angle) -> [N; 2] {
    let [low, high] = [low, high].map(radians);
    [low, if high < low { high + TAU } else { high }]
}

/// How far a ball may go, at most half a turn.
fn at_most(angle: Angle) -> N {
    (angle.turns_now().0 * TAU).min(N::literal(std::f32::consts::PI))
}

free_way!(
    Hinge3d,
    "newton metres",
    Angle,
    radians,
    from_to,
    TAU,
    "Hinge3d::new(vec3(0, 1, 0), Vec3::UP)",
    "Angle::degrees(-100), Angle::degrees(100)",
    "Angle::ZERO"
);
free_way!(
    Slide3d,
    "newtons",
    Num,
    |metres: Num| metres.0,
    |low: Num, high: Num| [low.0, high.0],
    N::ONE,
    "Slide3d::new(Vec3::ZERO, Vec3::UP)",
    "0, 3",
    "0"
);

impl Hinge3d {
    /// A hinge at a point of the body, about an axis of the body.
    /// ```
    /// use thrum::prelude::*;
    /// let _by_its_left_edge = Hinge3d::new(vec3(-0.5, 0, 0), Vec3::UP);
    /// ```
    pub fn new(point: Vec3, axis: Vec3) -> Self {
        Self(Held::new(JointKind::Hinge, point, axis, OILED))
    }

    /// Tell the motor to turn to an angle and stay there, at no more than so many turns a second.
    /// ```
    /// use thrum::prelude::*;
    /// fn raise(bridge: &mut Hinge3d) { bridge.turn_to(Angle::degrees(80), 0.02); }
    /// ```
    pub fn turn_to(&mut self, angle: Angle, speed: impl Into<Num>) {
        self.0.aim(Some(Aim::Place {
            at: radians(angle),
            speed: speed.into().0 * TAU,
        }));
    }

    /// Tell the motor to keep turning at so many turns a second. At 0 it holds still.
    /// ```
    /// fn swing(jib: &mut thrum::Hinge3d) { jib.turn_at(0.05); }
    /// ```
    pub fn turn_at(&mut self, speed: impl Into<Num>) {
        self.0.aim(Some(Aim::Speed(speed.into().0 * TAU)));
    }

    /// How far it is turned, in degrees from where it stood when it was made: from -180 to 180, or
    /// as far to each side of the middle of its stops.
    /// ```
    /// fn open(door: &thrum::Hinge3d) -> bool { door.degrees().abs() > 5 }
    /// ```
    pub fn degrees(&self) -> Num {
        Num(self.0.joint.reading().place * DEGREES)
    }
}

impl Slide3d {
    /// A slide at a point of the body, along an axis of the body.
    /// ```
    /// use thrum::prelude::*;
    /// let _lift = Slide3d::new(Vec3::ZERO, Vec3::UP);
    /// ```
    pub fn new(point: Vec3, axis: Vec3) -> Self {
        Self(Held::new(JointKind::Slide, point, axis, OILED))
    }

    /// Tell the motor to move to a place and stay there, at no more than so many metres a second.
    /// ```
    /// fn up(lift: &mut thrum::Slide3d) { lift.move_to(3, 1.5); }
    /// ```
    pub fn move_to(&mut self, metres: impl Into<Num>, speed: impl Into<Num>) {
        self.0.aim(Some(Aim::Place {
            at: metres.into().0,
            speed: speed.into().0,
        }));
    }

    /// Tell the motor to keep moving at so many metres a second. At 0 it holds still.
    /// ```
    /// fn feed(belt: &mut thrum::Slide3d) { belt.move_at(0.4); }
    /// ```
    pub fn move_at(&mut self, speed: impl Into<Num>) {
        self.0.aim(Some(Aim::Speed(speed.into().0)));
    }

    /// How far it is from where it stood when it was made, in metres along its axis.
    /// ```
    /// fn arrived(lift: &thrum::Slide3d) -> bool { lift.metres() > 2.95 }
    /// ```
    pub fn metres(&self) -> Num {
        Num(self.0.joint.reading().place)
    }
}

impl Ball3d {
    /// A ball joint at a point of the body.
    /// ```
    /// use thrum::prelude::*;
    /// let _top_of_a_link = Ball3d::new(vec3(0, 0.1, 0));
    /// ```
    pub fn new(point: Vec3) -> Self {
        Self(Held::new(JointKind::Ball, point, Vec3::UP, STIFF))
    }

    /// Say which way of the body [`leans`](Self::leans) and [`twists`](Self::twists) count from. It
    /// is up unless said.
    /// ```
    /// use thrum::prelude::*;
    /// let _hitch = Ball3d::new(vec3(0, 0, -2)).along(vec3(0, 0, 1)).leans(Angle::degrees(60));
    /// ```
    #[must_use]
    pub fn along(mut self, axis: Vec3) -> Self {
        self.0.axis = axis;
        self
    }

    /// Let it lean at most this far from how it stood when it was made.
    /// ```
    /// use thrum::prelude::*;
    /// let _ = Ball3d::new(Vec3::ZERO).leans(Angle::degrees(40));
    /// ```
    #[must_use]
    pub fn leans(mut self, most: Angle) -> Self {
        self.0.joint.lean = Some(at_most(most));
        self
    }

    /// Let it twist at most this far each way about its axis.
    /// ```
    /// use thrum::prelude::*;
    /// let _ = Ball3d::new(Vec3::ZERO).twists(Angle::degrees(20));
    /// ```
    #[must_use]
    pub fn twists(mut self, most: Angle) -> Self {
        let most = at_most(most);
        self.0.joint.stops = Some([-most, most]);
        self
    }
}

impl Weld3d {
    /// A weld, which holds two bodies as they stand when it is made.
    /// ```
    /// let _ = thrum::Weld3d::new();
    /// ```
    #[expect(
        clippy::new_without_default,
        reason = "every joint is made with `new`, and a default would be a second way"
    )]
    pub fn new() -> Self {
        Self(Held::new(
            JointKind::Weld,
            Vec3::ZERO,
            vec3_ahead(),
            N::ZERO,
        ))
    }
}

/// A weld has no axis to name.
fn vec3_ahead() -> Vec3 {
    crate::vec3(1, 0, 0)
}

impl Tether3d {
    /// A tether from a point of the body, of a length in metres. It holds on to where that point
    /// stands when it is made, or with [`to`](Self::to) to the middle of another entity.
    /// ```
    /// use thrum::prelude::*;
    /// let _leash = Tether3d::new(Vec3::ZERO, 3);
    /// ```
    pub fn new(point: Vec3, length: impl Into<Num>) -> Self {
        let length = length.into().0;
        Self(Held::new(
            JointKind::Tether { length },
            point,
            vec3_ahead(),
            SWAYING,
        ))
    }

    /// Hold on to a point of another entity's body, in that body's own axes.
    /// ```
    /// use thrum::prelude::*;
    /// fn line(jib: Entity) -> Tether3d { Tether3d::new(vec3(0, 0.25, 0), 4).to_point(jib, vec3(0, 0, -5)) }
    /// ```
    #[must_use]
    pub fn to_point(mut self, other: Entity, point: Vec3) -> Self {
        self.0.hold_on_to(Some(other), Some(point));
        self
    }

    /// Hold on to a point of the world.
    /// ```
    /// use thrum::prelude::*;
    /// let _from_the_ceiling = Tether3d::new(Vec3::ZERO, 2).to_world(vec3(0, 6, 0));
    /// ```
    #[must_use]
    pub fn to_world(mut self, point: Vec3) -> Self {
        self.0.hold_on_to(None, Some(point));
        self
    }

    /// The length it was given, in metres.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Tether3d::new(Vec3::ZERO, 4).length(), 4);
    /// ```
    pub fn length(&self) -> Num {
        match self.0.joint.kind {
            JointKind::Tether { length } => Num(length),
            _ => Num::ZERO,
        }
    }

    /// Let it out or pull it in. A line that is pulled in lifts what hangs on it.
    /// ```
    /// use thrum::prelude::*;
    /// fn wind(line: &mut Tether3d) { line.set_length((line.length() - 0.01).max(Num::ONE)); }
    /// ```
    pub fn set_length(&mut self, metres: impl Into<Num>) {
        self.0.joint.kind = JointKind::Tether {
            length: metres.into().0,
        };
    }

    /// Whether it pulled in the last step.
    /// ```
    /// fn hangs(line: &thrum::Tether3d) -> bool { line.taut() }
    /// ```
    pub fn taut(&self) -> bool {
        self.load() > Num::ZERO
    }
}

/// The friction of an oiled pin.
const OILED: N = N::literal(0.002);
/// The friction of a ball, which lets a chain come to rest.
const STIFF: N = N::literal(0.02);
/// The friction of a line, on which a swing of two metres dies within a minute.
const SWAYING: N = N::literal(0.01);

/// A joint that broke, read with `Events<Broke3d>` in a rule after the step.
/// ```
/// use thrum::prelude::*;
/// #[derive(Event)] struct Snap { at: Vec3 }
/// fn snap(broken: Events<Broke3d>, mut snaps: Emit<Snap>) {
///     for joint in broken.read() { snaps.send(Snap { at: joint.point }); }
/// }
/// ```
#[derive(Event, Copy)]
pub struct Broke3d {
    /// The entity that has the joint.
    /// ```
    /// fn whose(joint: &thrum::Broke3d) -> thrum::Entity { joint.entity }
    /// ```
    pub entity: Entity,
    /// Where it held its body, in the world.
    /// ```
    /// fn at(joint: &thrum::Broke3d) -> thrum::Vec3 { joint.point }
    /// ```
    pub point: Vec3,
    /// The pull that broke it, in newtons, or zero if one of its bodies was despawned.
    /// ```
    /// fn torn(joint: &thrum::Broke3d) -> bool { joint.load > 0 }
    /// ```
    pub load: Num,
    /// What it bore against turning, in newton metres.
    /// ```
    /// fn bent(joint: &thrum::Broke3d) -> bool { joint.torque > 0 }
    /// ```
    pub torque: Num,
}

/// The component that is this one of an entity's joints.
#[cfg(feature = "dev")]
pub(crate) fn name(slot: u8) -> &'static str {
    const NAMES: [&str; 5] = [
        Hinge3d::NAME,
        Slide3d::NAME,
        Ball3d::NAME,
        Weld3d::NAME,
        Tether3d::NAME,
    ];
    NAMES[usize::from(slot)]
}

/// The joints that hold, the most loaded first, for a person or an agent to read.
#[cfg(feature = "dev")]
pub(super) fn seen(entries: &[JointEntry]) -> crate::dev::FieldValue {
    /// The most joints that one read lists.
    const LISTED: usize = 32;
    let whole = entries.iter().filter(|entry| !entry.joint.is_broken());
    let load = |entry: &JointEntry| f32::from_bits(entry.joint.reading().load.to_bits());
    let mut whole: Vec<_> = whole.map(|entry| (load(entry), entry)).collect();
    whole.sort_by(|a, b| b.0.total_cmp(&a.0));
    let listed = whole.iter().take(LISTED).map(|(load, entry)| {
        let joint = &entry.joint;
        let id = |id: StableId| crate::physics::Resting::id(Entity(id.0));
        let to = joint.a.map_or_else(|| "world".into(), id);
        serde_json::json!({
            "joint": name(entry.id.slot),
            "entity": id(entry.id.owner),
            "holds": id(joint.b),
            "to": to,
            "load": load,
            "torque": Num(joint.reading().torque).dev_read(),
            "breaks_at": joint.breaks_at.map(|most| Num(most).dev_read()),
        })
    });
    serde_json::json!({"holding": whole.len(), "most_loaded": listed.collect::<Vec<_>>()})
}
