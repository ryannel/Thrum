//! Cars: four wheels under a body, driven by [`step`](super::step).
//!
//! The component keeps the car's settings, what its driver asked of it and its wheels as the last
//! step left them, as `Body3d` keeps its body. So a save, a rewind and a late joiner have all of
//! it. The driving is `thrum-dynamics3d`'s.
use thrum_core::{
    StableId,
    profile::{Number as N, StateDecode, StateEncode},
};
use thrum_dynamics3d::{BodyEntry, BodyKind, CarEntry, ContactPartner, Wish};

use super::{STEP3D_NAME, from_point, refused};
use crate::{
    Data, Entity, Model, Num, Query, Seconds, Vec3,
    data::{DataReader, DataWriter, InvalidData},
};

/// Which wheels of a [`Car`] its engine turns.
/// ```
/// use thrum::prelude::*;
/// let _ = Car::four_wheels(1.5, 2.6, 0.34).driven(Axle::BOTH);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Axle(thrum_dynamics3d::Axle);

impl Axle {
    /// The two in front. It pulls the car straight, and its back never steps out under gas.
    /// ```
    /// assert_ne!(thrum::Axle::FRONT, thrum::Axle::REAR);
    /// ```
    pub const FRONT: Self = Self(thrum_dynamics3d::Axle::Front);
    /// The two behind, so that gas in a bend swings the back out.
    /// ```
    /// assert_ne!(thrum::Axle::REAR, thrum::Axle::BOTH);
    /// ```
    pub const REAR: Self = Self(thrum_dynamics3d::Axle::Rear);
    /// All four, for the quickest start.
    /// ```
    /// assert_ne!(thrum::Axle::BOTH, thrum::Axle::FRONT);
    /// ```
    pub const BOTH: Self = Self(thrum_dynamics3d::Axle::Both);
}

/// Four wheels under the entity's dynamic [`Body3d`](crate::Body3d), with an engine, brakes and
/// steering that knows how far the tyres hold.
///
/// Ahead is -Z, and the wheels stand about the entity's middle. A rule drives it each tick with
/// [`drive`](Self::drive) and [`handbrake`](Self::handbrake), and `physics3d::step` moves it.
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)] struct Drive {
///     #[bind(Key::W, Pad::RIGHT_TRIGGER)] gas: Pull,
///     #[bind(Key::S, Pad::LEFT_TRIGGER)] brake: Pull,
///     #[bind(Keys::A_D, Pad::LEFT_STICK_X)] steer: Axis,
///     #[bind(Key::Space, Pad::SOUTH)] slide: Button,
/// }
/// fn racer(_: Joined) -> impl Spawn {
///     let body = (Body3d::dynamic().mass(1200), Collider3d::cuboid(1.7, 0.7, 4));
///     let car = Car::four_wheels(1.5, 2.6, 0.34);
///     (Transform3d::at(0, 0.55, 0), body.0, body.1, Model::cuboid(1.7, 0.7, 4), car)
/// }
/// fn drive(car: &mut Car, drive: &Drive) {
///     car.drive(drive.gas, drive.brake, drive.steer);
///     car.handbrake(drive.slide.held);
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// At the size that the game gave it, whatever its entity's scale.
    given: thrum_dynamics3d::Car,
    /// What each wheel is drawn as, if not as the engine's own.
    wheel: Option<Model>,
    /// Whether a step has had it.
    known: bool,
    /// What the last step was asked, which used it up. A tool reads it.
    asked: Wish,
}

/// One wheel of a [`Car`], as the last step left it.
/// ```
/// fn squeals(car: &thrum::Car) -> bool { car.wheels().iter().any(|wheel| wheel.slip > 1) }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// Where it touches, or none while it is in the air.
    /// ```
    /// fn flies(car: &thrum::Car) -> bool { car.wheels().iter().all(|wheel| wheel.touches.is_none()) }
    /// ```
    pub touches: Option<Vec3>,
    /// The entity that it stands on, or none on the level and in the air.
    /// ```
    /// fn on(wheel: &thrum::Wheel, bridge: thrum::Entity) -> bool { wheel.on == Some(bridge) }
    /// ```
    pub on: Option<Entity>,
    /// What it carries, in newtons.
    /// ```
    /// fn heavy(wheel: &thrum::Wheel) -> bool { wheel.load > 5_000 }
    /// ```
    pub load: Num,
    /// How far its tyre slides over the ground. It grips best at 1, and past that it squeals.
    /// ```
    /// fn dust(wheel: &thrum::Wheel) -> bool { wheel.slip > 1.5 }
    /// ```
    pub slip: Num,
}

/// Degrees in a radian.
const DEGREES: N = N::literal(360.0 / std::f32::consts::TAU);

impl Car {
    /// A car with its wheels this many metres apart, this many from front to back, and of this
    /// radius.
    /// ```
    /// use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34);
    /// ```
    pub fn four_wheels(
        across: impl Into<Num>,
        along: impl Into<Num>,
        radius: impl Into<Num>,
    ) -> Self {
        let (across, along, radius) = (across.into().0, along.into().0, radius.into().0);
        Self {
            given: thrum_dynamics3d::Car::new(across, along, radius),
            wheel: None,
            known: false,
            asked: Wish::default(),
        }
    }

    /// Set the most it reaches on level ground, in metres a second. It is 70 unless said, which is
    /// 250 km/h.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).top_speed(50);
    /// ```
    #[must_use]
    pub fn top_speed(mut self, speed: impl Into<Num>) -> Self {
        self.given.top_speed = speed.into().0;
        self
    }

    /// Set how long it takes to 100 km/h, if its tyres can. It is four seconds unless said.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).to_hundred(seconds(8));
    /// ```
    #[must_use]
    pub fn to_hundred(mut self, time: Seconds) -> Self {
        self.given.to_hundred = time.num().0;
        self
    }

    /// Set how hard its tyres hold, as a share of the weight on them. It is 1.6 unless said; an old
    /// van has 0.8, and a car on ice 0.2. A rule can change it as the ground does.
    /// ```
    /// # use thrum::prelude::*;
    /// fn on_ice(car: &mut Car) { *car = car.grip(0.2); }
    /// ```
    #[must_use]
    pub fn grip(mut self, grip: impl Into<Num>) -> Self {
        self.given.grip = grip.into().0;
        self
    }

    /// Set the share of its grip that a sliding tyre keeps. It is 0.8 unless said. At 0.95 a slide
    /// comes straight sooner, and at 0.7 it holds.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).keeps(0.7);
    /// ```
    #[must_use]
    pub fn keeps(mut self, share: impl Into<Num>) -> Self {
        self.given.keeps = share.into().0;
        self
    }

    /// Set how much it helps its driver, from 0 to 1. At 1, as unless said, no wheel spins or locks
    /// for long and a slide past thirty degrees is caught. At 0 it spins round.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).steady(0.5);
    /// ```
    #[must_use]
    pub fn steady(mut self, share: impl Into<Num>) -> Self {
        self.given.steady = share.into().0;
        self
    }

    /// Set how far a wheel moves up and down, in metres. It is 0.25 unless said, and twice as much
    /// takes a jump more softly.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).travel(0.5);
    /// ```
    #[must_use]
    pub fn travel(mut self, metres: impl Into<Num>) -> Self {
        self.given.travel = metres.into().0;
        if !self.known {
            self.given.settle();
        }
        self
    }

    /// Set the gap under its collider as it stands, in metres. It is 0.2 unless said.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.7, 2.9, 0.45).clearance(0.4);
    /// ```
    #[must_use]
    pub fn clearance(mut self, metres: impl Into<Num>) -> Self {
        self.given.clearance = metres.into().0;
        self
    }

    /// Set which wheels the engine turns. It is the back ones unless said.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).driven(Axle::FRONT);
    /// ```
    #[must_use]
    pub fn driven(mut self, axle: Axle) -> Self {
        self.given.driven = axle.0;
        self
    }

    /// Set how many gears [`gear`](Self::gear) and [`revs`](Self::revs) count, for the engine's
    /// sound. It is six unless said, and changes nothing else.
    /// ```
    /// # use thrum::prelude::*;
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).gears(4);
    /// ```
    #[must_use]
    pub fn gears(mut self, gears: u8) -> Self {
        self.given.gears = gears;
        self
    }

    /// Draw this for each wheel, its middle on the hub. A model's axle lies along its X, with the
    /// side that faces out of the car toward +X. A plain cylinder is laid on its side.
    /// ```
    /// # use thrum::prelude::*;
    /// let red = Model::cylinder(0.34, 0.24).material(Color::RED);
    /// let _ = Car::four_wheels(1.5, 2.6, 0.34).wheel(red);
    /// ```
    #[must_use]
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "a maker writes the model where it goes"
    )]
    pub fn wheel(mut self, model: Model) -> Self {
        self.wheel = Some(model);
        self
    }

    /// Ask something of the car in the next step: how far the gas and the brake are down, from 0 to
    /// 1, and how hard to turn, from -1 for left to 1 for right.
    ///
    /// At a stand the brake backs up. A car that nobody asks for anything rolls out and stays put.
    /// ```
    /// # use thrum::prelude::*;
    /// fn chase(mut cars: Query<&mut Car>) { for car in &mut cars { car.drive(1, 0, 0.2); } }
    /// ```
    pub fn drive(&mut self, gas: impl Into<Num>, brake: impl Into<Num>, steer: impl Into<Num>) {
        self.given.wish = Wish {
            gas: gas.into().0,
            brake: brake.into().0,
            steer: steer.into().0,
            ..self.given.wish
        };
    }

    /// Hold the back wheels in the next step, or not. In a bend the back swings round, and let go
    /// it straightens.
    /// ```
    /// # use thrum::prelude::*;
    /// fn park(car: &mut Car) { car.handbrake(true); }
    /// ```
    pub fn handbrake(&mut self, held: bool) {
        self.given.wish.handbrake = held;
    }

    /// How fast it goes ahead over what it stands on, in metres a second, below zero as it backs
    /// up.
    /// ```
    /// fn km_h(car: &thrum::Car) -> thrum::Num { car.speed() * 3.6 }
    /// ```
    pub fn speed(&self) -> Num {
        Num(self.given.reading().speed)
    }

    /// The degrees between where it points and where it goes: above zero as it slides to its own
    /// right, and none at a stand.
    /// ```
    /// fn drifts(car: &thrum::Car) -> bool { car.drift().abs() > 15 && car.speed() > 10 }
    /// ```
    pub fn drift(&self) -> Num {
        Num(self.given.reading().drift * DEGREES)
    }

    /// The gear it is in, from 1, or 0 as it backs up.
    /// ```
    /// fn shows(car: &thrum::Car) -> String { car.gear().to_string() }
    /// ```
    pub fn gear(&self) -> u8 {
        self.given.reading().gear
    }

    /// How fast its engine turns, from 0 to 1, where it goes up a gear.
    /// ```
    /// fn pitch(car: &thrum::Car) -> thrum::Num { car.revs() * 0.8 + 0.6 }
    /// ```
    pub fn revs(&self) -> Num {
        Num(self.given.reading().revs)
    }

    /// The wheels as the last step left them: front left, front right, back left, back right.
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Event)] struct Dust { at: Vec3 }
    /// fn dust(cars: Query<&Car>, mut dust: Emit<Dust>) {
    ///     for wheel in cars.iter().flat_map(|car| car.wheels()) {
    ///         if let Some(at) = wheel.touches.filter(|_| wheel.slip > 1.5) { dust.send(Dust { at }); }
    ///     }
    /// }
    /// ```
    pub fn wheels(&self) -> [Wheel; 4] {
        self.given.wheels().map(|wheel| Wheel {
            touches: wheel.on.map(|_| from_point(wheel.point)),
            on: match wheel.on {
                Some(ContactPartner::Body(id)) => Some(super::whose(id)),
                Some(ContactPartner::LevelPiece(_)) | None => None,
            },
            load: Num(wheel.load),
            slip: Num(wheel.slip),
        })
    }

    /// The car that the step drives, at its entity's scale.
    fn sized(&self, scale: N) -> thrum_dynamics3d::Car {
        let mut car = self.given;
        for size in sizes(&mut car) {
            *size = *size * scale;
        }
        car
    }

    /// What the step made of it, in the settings that the game gave.
    fn stepped(&self, stepped: &thrum_dynamics3d::Car) -> Self {
        let (mut given, mut car) = (self.given, *stepped);
        for (size, given) in sizes(&mut car).into_iter().zip(sizes(&mut given)) {
            *size = *given;
        }
        Self {
            given: car,
            wheel: self.wheel,
            known: true,
            asked: self.given.wish,
        }
    }
}

/// The lengths of a car, which grow with its entity.
fn sizes(car: &mut thrum_dynamics3d::Car) -> [&mut N; 6] {
    [
        &mut car.track,
        &mut car.base,
        &mut car.radius,
        &mut car.width,
        &mut car.travel,
        &mut car.clearance,
    ]
}

/// How one wheel of a car stands under its body in one picture, in the body's own axes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rolling {
    /// The middle of the wheel.
    pub(crate) hub: [f32; 3],
    /// How far it is turned to the right, and how far round it has rolled ahead, in radians.
    pub(crate) turned: f32,
    pub(crate) rolled: f32,
}

impl Car {
    /// What each wheel is drawn as, if not as the engine's own.
    pub(crate) fn wheel_model(&self) -> Option<Model> {
        self.wheel
    }

    /// The radius and the width of a wheel.
    pub(crate) fn wheel_size(&self) -> [f32; 2] {
        [
            Num(self.given.radius).float(),
            Num(self.given.width).float(),
        ]
    }

    /// The wheels part of the way from the last tick to this one, under a body of this scale whose
    /// collider reaches this far down.
    pub(crate) fn rolling(
        &self,
        before: Option<&Self>,
        share: f32,
        (dt, scale, lowest): (f32, f32, Num),
    ) -> [Rolling; 4] {
        let float = |number: N| Num(number).float();
        let before = before.filter(|before| before.known).unwrap_or(self);
        let between = |from: f32, to: f32| from + (to - from) * share;
        let turned = between(float(before.given.steered()), float(self.given.steered()));
        std::array::from_fn(|at| {
            let (was, now) = (&before.given.wheels()[at], &self.given.wheels()[at]);
            let mount = self.given.mount(at, lowest.0);
            // What the step keeps of a wheel is at the size that it is in the world.
            let drop = between(float(was.drop), float(now.drop)) / scale.max(1.0e-6);
            // It may go round more than once in a tick, so its speed says which way and how often.
            let tau = std::f32::consts::TAU;
            let goes = float(now.spin) * dt;
            let apart = float(now.rolled) - float(was.rolled);
            let went = apart + ((goes - apart) / tau).round() * tau;
            Rolling {
                hub: [float(mount.x), float(mount.y) - drop, float(mount.z)],
                turned: if at < 2 { turned } else { 0.0 },
                rolled: float(was.rolled) + went * share,
            }
        })
    }
}

/// What to do about a car that cannot be.
const REMEDY: &str = "A Car needs a dynamic Body3d with a Collider3d on its own entity, for as long as it is there. Its sizes, its travel, its top speed and its time to 100 km/h are above zero, its grip is zero or more, and what it keeps and how steady it is are from 0 to 1.";

/// What the step keeps of the cars between calls: work, and nothing a later tick depends on.
#[derive(Default)]
pub(super) struct Scratch {
    pub(super) entries: Vec<CarEntry>,
    moved: Vec<(Entity, Car)>,
}

/// The place of a body among these. The cars come in the bodies' order, so it is looked for from
/// the last one's place on, and only then from the start.
fn place(bodies: &[BodyEntry], from: usize, id: StableId) -> Option<usize> {
    let (before, after) = bodies.split_at(from);
    let find = |bodies: &[BodyEntry]| bodies.iter().position(|body| body.id == id);
    find(after).map(|at| from + at).or_else(|| find(before))
}

impl Scratch {
    /// Take in every car, in the order that `write` gives them back. `placed` are the bodies, by
    /// their places in order, that a rule put somewhere else.
    pub(super) fn gather(
        &mut self,
        cars: &Query<'_, (Entity, &mut Car)>,
        bodies: &[BodyEntry],
        placed: &[usize],
        scale: impl Fn(usize) -> N,
    ) -> crate::Result {
        self.entries.clear();
        let mut from = 0;
        for (entity, car) in cars {
            let id = StableId(entity.0);
            let refuse = |why: String| {
                let why = format!("its Car: {why}");
                refused(STEP3D_NAME, Some(entity), &why, REMEDY)
            };
            let Some(at) = place(bodies, from, id) else {
                return Err(refuse("it has no Body3d".into()));
            };
            from = at;
            let body = &bodies[at].body;
            if body.kind() != BodyKind::Dynamic {
                return Err(refuse("its Body3d is not dynamic".into()));
            }
            let mut sized = car.sized(scale(at));
            if !car.known || placed.binary_search(&at).is_ok() {
                // One that is put into the world, or elsewhere in it, already rolls at its speed.
                sized.roll(-body.turn.unrotate(body.linear).z);
            }
            sized.check().map_err(|why| refuse(why.to_string()))?;
            self.entries.push(CarEntry { id, car: sized });
        }
        Ok(())
    }

    /// Give back what the step changed.
    pub(super) fn write(&mut self, cars: &mut Query<'_, (Entity, &mut Car)>) {
        self.moved.clear();
        for ((entity, car), entry) in cars.iter().zip(&self.entries) {
            let stepped = car.stepped(&entry.car);
            if stepped != *car {
                self.moved.push((entity, stepped));
            }
        }
        for &(entity, stepped) in &self.moved {
            let (_, car) = cars.get_mut(entity).expect("a car the step was given");
            *car = stepped;
        }
    }
}

impl Car {
    fn encode(&self, writer: &mut DataWriter<'_, '_>) {
        self.given.encode(writer.digest);
        self.wheel.write(writer);
        self.known.write(writer);
        let asked = &self.asked;
        for part in [asked.gas, asked.brake, asked.steer] {
            part.encode(writer.digest);
        }
        asked.handbrake.encode(writer.digest);
    }
}

impl Data for Car {
    const SCHEMA: &'static str = "thrum::physics3d::Car(thrum-dynamics3d car, wheel, known, asked)";
    const MAX_ENCODED_BYTES: usize = <Option<Model> as Data>::MAX_ENCODED_BYTES.saturating_add(512);

    fn same_encoding(&self, other: &Self) -> bool {
        let digest = |car: &Self| {
            let mut digest = thrum_core::profile::Digest::default();
            car.encode(&mut DataWriter::new(&mut digest));
            digest.finish()
        };
        // Equal ones may still differ in a zero's sign.
        self == other && digest(self) == digest(other)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.encode(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(Self {
            given: thrum_dynamics3d::Car::decode(reader.0).map_err(|_| InvalidData)?,
            wheel: reader.field("wheel")?,
            known: reader.field("known")?,
            asked: Wish {
                gas: reader.field::<Num>("gas")?.0,
                brake: reader.field::<Num>("brake")?.0,
                steer: reader.field::<Num>("steer")?.0,
                handbrake: reader.field("handbrake")?,
            },
        })
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let (car, asked) = (&self.given, &self.asked);
        let mut seen = serde_json::json!({
            "speed": self.speed().dev_read(),
            "drift": self.drift().dev_read(),
            "gear": self.gear(),
            "revs": self.revs().dev_read(),
            "steered_degrees": Num(car.steered() * DEGREES).dev_read(),
            "wheels": wheels_seen(car),
            "asked": {
                "gas": Num(asked.gas).dev_read(),
                "brake": Num(asked.brake).dev_read(),
                "steer": Num(asked.steer).dev_read(),
                "handbrake": asked.handbrake,
            },
            "driven": format!("{:?}", car.driven),
            "gears": car.gears,
        });
        let fields = seen.as_object_mut().expect("an object");
        for (name, value) in SETTINGS {
            fields.insert(name.into(), Num(*value(&mut { *car })).dev_read());
        }
        seen
    }

    /// Set one of the numbers that the game gave it, as `grip`.
    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        let [name] = field else {
            return Err(crate::dev::field_missing(field));
        };
        let setting = SETTINGS.iter().find(|(setting, _)| setting == name);
        let Some((_, setting)) = setting else {
            return Err(crate::dev::field_missing(field));
        };
        let mut car = self.given;
        *setting(&mut car) = Num::dev_decode(value)?.0;
        car.check()
            .map_err(|why| crate::Error::invalid(Self::SCHEMA, why.to_string()))?;
        self.given = car;
        Ok(())
    }
}
impl crate::Component for Car {}
impl crate::data::WritableComponent for Car {}
impl crate::data::FrameComponent for Car {}

/// One of a car's numbers.
#[cfg(feature = "dev")]
type Setting = fn(&mut thrum_dynamics3d::Car) -> &mut N;

/// The numbers that a tool can set in a running game, by the names of the methods that set them.
#[cfg(feature = "dev")]
const SETTINGS: [(&str, Setting); 7] = [
    ("top_speed", |car| &mut car.top_speed),
    ("to_hundred", |car| &mut car.to_hundred),
    ("grip", |car| &mut car.grip),
    ("keeps", |car| &mut car.keeps),
    ("steady", |car| &mut car.steady),
    ("travel", |car| &mut car.travel),
    ("clearance", |car| &mut car.clearance),
];

#[cfg(feature = "dev")]
fn wheels_seen(car: &thrum_dynamics3d::Car) -> crate::dev::FieldValue {
    let wheels = car.wheels().iter().zip(["fl", "fr", "bl", "br"]);
    let wheels = wheels.map(|(wheel, name)| {
        let on = match wheel.on {
            Some(ContactPartner::Body(id)) => crate::physics::Resting::id(super::whose(id)),
            Some(ContactPartner::LevelPiece(_)) => "level".into(),
            None => crate::dev::FieldValue::Null,
        };
        serde_json::json!({
            "wheel": name,
            "on": on,
            "load": Num(wheel.load).dev_read(),
            "slip": Num(wheel.slip).dev_read(),
        })
    });
    wheels.collect::<Vec<_>>().into()
}

/// The cars, for a person or an agent to read.
#[cfg(feature = "dev")]
pub(super) fn seen(entries: &[CarEntry]) -> crate::dev::FieldValue {
    /// The most cars that one read lists.
    const LISTED: usize = 16;
    let cars = entries.iter().take(LISTED).map(|CarEntry { id, car }| {
        serde_json::json!({
            "entity": crate::physics::Resting::id(Entity(id.0)),
            "speed": Num(car.reading().speed).dev_read(),
            "wheels": wheels_seen(car),
        })
    });
    serde_json::json!({"driven": entries.len(), "listed": cars.collect::<Vec<_>>()})
}
