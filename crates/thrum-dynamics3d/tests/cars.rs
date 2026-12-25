//! Cars: they reach, stop and turn as their settings say, over rough ground and jumps too, and
//! they stand, sleep and wake like any other body.
use std::rc::Rc;

use thrum_core::{
    StableId,
    profile::{
        Number as N, StateBytes, StateDecode, StateEncode, StateReader, Vector, direction_turn,
        normalize_turn, rotate_vector,
    },
};
use thrum_dynamics3d::{
    Axle, Body, BodyEntry, BodyKind, BodyShape, BodyStep, Car, CarEntry, CarError, Contacts,
    FixedLevel, Heightfield, Joined, LevelInput, Mass, PieceBuilder, Settings, StepError, Turn,
    Vector3, Wish,
};

fn n(x: f32) -> N {
    N::literal(x)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

fn whole(number: u32) -> N {
    N::from_i32(i32::try_from(number).expect("a small number"))
}

/// The larger of the two, for a fold.
fn most(a: N, b: N) -> N {
    a.max(b)
}

/// The sine and the cosine of so many degrees.
fn sine_and_cosine(degrees: N) -> (N, N) {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let turned = rotate_vector(normalize_turn(degrees / n(360.0)), ahead);
    (turned.y, turned.x)
}

/// The degrees to a way that goes so far across and so far ahead, from -180 to 180.
fn degrees(across: N, ahead: N) -> N {
    let way = Vector {
        x: ahead,
        y: across,
    };
    let turn = direction_turn(way);
    let turn = if turn > n(0.5) { turn - N::ONE } else { turn };
    turn * n(360.0)
}

/// The turn by so many degrees about an axis.
fn turned(axis: [f32; 3], degrees: f32) -> Turn {
    let (sine, cosine) = sine_and_cosine(n(degrees) / n(2.0));
    let [x, y, z] = axis.map(|part| n(part) * sine);
    Turn::new(cosine, x, y, z).expect("a turn")
}

fn cuboid(x: f32, y: f32, z: f32) -> BodyShape {
    BodyShape::Cuboid {
        half_extents: v(x, y, z) * n(0.5),
    }
}

fn weighing(kilograms: f32, shape: BodyShape, at: Vector3, turn: Turn) -> Body {
    let unit = Mass::from_shape(&shape, N::ONE).expect("a mass").kilograms;
    Body::solid(shape, n(kilograms) / unit, at, turn).expect("a body")
}

fn floor() -> FixedLevel {
    let half = [v(400.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 400.0)];
    let floor = PieceBuilder::default().solid_box(0, v(0.0, -0.5, 0.0), half);
    FixedLevel::assemble(&[floor.expect("a floor")])
}

/// Ground as a grid of triangles, 60 metres wide about the way that a car drives from the origin.
fn field(cell: N, long: N, height: &dyn Fn(N) -> N) -> FixedLevel {
    let across = |metres: N| (metres / cell).to_i32() + 1;
    let (columns, rows) = (across(n(60.0)), across(long + n(20.0)));
    let corner = Vector3::new(n(-30.0), N::ZERO, -long);
    let mut heights = Vec::new();
    for row in 0..rows {
        // Ahead is -Z.
        let ahead = long - N::from_i32(row) * cell;
        heights.extend((0..columns).map(|_| height(ahead)));
    }
    let field = Heightfield::new(columns, rows, cell, corner, heights).expect("a field");
    let piece = PieceBuilder::default().heightfield(0, field);
    FixedLevel::assemble(&[piece.expect("a piece")])
}

const GAS: Wish = Wish {
    gas: N::ONE,
    brake: N::ZERO,
    steer: N::ZERO,
    handbrake: false,
};
const BRAKE: Wish = Wish {
    gas: N::ZERO,
    brake: N::ONE,
    ..GAS
};
const NOTHING: Wish = Wish {
    gas: N::ZERO,
    ..GAS
};

struct World {
    bodies: Vec<BodyEntry>,
    cars: Vec<CarEntry>,
    contacts: Contacts,
    step: BodyStep,
    settings: Settings,
    level: Rc<FixedLevel>,
    pieces: Vec<u64>,
    tick: u64,
}

impl World {
    fn new(level: impl Into<Rc<FixedLevel>>) -> Self {
        let level = level.into();
        Self {
            bodies: Vec::new(),
            cars: Vec::new(),
            contacts: Contacts::new(),
            step: BodyStep::new(),
            settings: Settings::default(),
            pieces: (0..level.pieces().len() as u64).collect(),
            level,
            tick: 0,
        }
    }

    fn add(&mut self, body: Body) -> StableId {
        let id = StableId(self.bodies.len() as u128 + 1);
        self.bodies.push(BodyEntry { id, body });
        id
    }

    /// The car of the book: 1.2 tonnes on four wheels.
    fn drive(&mut self, car: &Car, mass: f32, at: Vector3, turn: Turn, speed: f32) -> usize {
        let mut body = weighing(mass, cuboid(1.7, 0.7, 4.0), at, turn);
        body.linear = turn.rotate(Vector3::new(N::ZERO, N::ZERO, -n(speed)));
        let id = self.add(body);
        let mut car = *car;
        car.roll(n(speed));
        self.cars.push(CarEntry { id, car });
        self.cars.len() - 1
    }

    fn body(&self, id: StableId) -> &Body {
        let entry = self.bodies.iter().find(|entry| entry.id == id);
        &entry.expect("a body").body
    }

    fn of(&self, car: usize) -> &Body {
        self.body(self.cars[car].id)
    }

    fn of_mut(&mut self, car: usize) -> &mut Body {
        let id = self.cars[car].id;
        let entry = self.bodies.iter_mut().find(|entry| entry.id == id);
        &mut entry.expect("a body").body
    }

    fn step(&mut self) {
        self.try_step().expect("a step");
        self.tick += 1;
    }

    fn try_step(&mut self) -> Result<(), StepError> {
        let level = LevelInput {
            level: &self.level,
            layers: u64::MAX,
            friction: n(0.6),
            restitution: N::ZERO,
            piece_ids: Some(&self.pieces),
            materials: None,
        };
        let world = Joined {
            bodies: &mut self.bodies,
            joints: &mut [],
            cars: &mut self.cars,
        };
        self.step.step_joined(
            self.tick,
            &self.settings,
            world,
            Some(level),
            &mut self.contacts,
            &mut Vec::new(),
        )
    }

    fn ask(&mut self, wish: Wish) {
        self.cars[0].car.wish = wish;
        self.step();
    }

    /// Metres a second, whichever way.
    fn speed(&self) -> N {
        self.of(0).linear.length()
    }

    /// Degrees between where the first car points and where it goes.
    fn slide(&self) -> N {
        let own = self.of(0).turn.unrotate(self.of(0).linear);
        let (ahead, right) = (-own.z, own.x);
        if ahead * ahead + right * right < n(4.0) {
            N::ZERO
        } else {
            degrees(right, ahead)
        }
    }

    /// How upright the first car is, from 1 to -1 on its roof.
    fn upright(&self) -> N {
        self.of(0).turn.rotate(v(0.0, 1.0, 0.0)).y
    }

    fn awake(&self) -> bool {
        self.bodies
            .iter()
            .any(|entry| entry.body.kind() == BodyKind::Dynamic && !entry.body.is_asleep())
    }

    fn save(&self) -> Vec<u8> {
        let mut bytes = StateBytes::new(1 << 20);
        bytes.record(|digest| {
            for entry in &self.bodies {
                entry.body.encode(digest);
            }
            for entry in &self.cars {
                entry.car.encode(digest);
            }
            self.contacts.encode(digest);
        });
        bytes.into_bytes().expect("a save")
    }

    /// Another world with this one's bodies, cars and contacts as they were saved.
    fn restored(&self, save: &[u8]) -> Self {
        let mut reader = StateReader::new(save, 1 << 20).expect("a reader");
        let mut world = Self::new(Rc::clone(&self.level));
        for entry in &self.bodies {
            let body = Body::decode(&mut reader).expect("a body");
            world.bodies.push(BodyEntry { id: entry.id, body });
        }
        for entry in &self.cars {
            let car = Car::decode(&mut reader).expect("a car");
            world.cars.push(CarEntry { id: entry.id, car });
        }
        world.contacts = Contacts::decode(&mut reader).expect("contacts");
        world.tick = self.tick;
        world
    }
}

fn four_wheels() -> Car {
    Car::new(n(1.5), n(2.6), n(0.34))
}

/// One car at a speed on a floor without end.
fn on_a_floor(car: &Car, mass: f32, speed: f32) -> World {
    let mut world = World::new(floor());
    world.drive(car, mass, v(0.0, 0.55, 0.0), Turn::IDENTITY, speed);
    world
}

/// Ask something of a car on the floor, and put it back when it nears the edge.
fn go(world: &mut World, wish: Wish) {
    let at = &mut world.of_mut(0).position;
    for part in [&mut at.x, &mut at.z] {
        if part.abs() > n(200.0) {
            *part = N::ZERO;
        }
    }
    world.ask(wish);
}

/// The gas that holds this speed.
fn keeping(world: &World, speed: N) -> N {
    ((speed - world.speed()) * n(0.5)).clamp(N::ZERO, N::ONE)
}

struct Kind {
    name: &'static str,
    mass: f32,
    car: Car,
}

/// The car at every setting that the book names.
fn kinds() -> Vec<Kind> {
    let with = |name, change: fn(&mut Car)| {
        let mut car = four_wheels();
        change(&mut car);
        Kind {
            name,
            mass: 1200.0,
            car,
        }
    };
    let mut kinds = vec![
        with("out of the box", |_| {}),
        with("on ice", |car| car.grip = n(0.2)),
        with("an old van", |car| car.grip = n(0.8)),
        with("grip of 1.2", |car| car.grip = n(1.2)),
        with("grip of 2.5", |car| car.grip = n(2.5)),
        with("keeps 0.7", |car| car.keeps = n(0.7)),
        with("keeps 0.95", |car| car.keeps = n(0.95)),
        with("a van that keeps 0.7", |car| {
            car.grip = n(0.8);
            car.keeps = n(0.7);
        }),
        with("to 100 in 2 s", |car| car.to_hundred = n(2.0)),
        with("in 2 s on four wheels", |car| {
            car.to_hundred = n(2.0);
            car.grip = n(2.2);
            car.driven = Axle::Both;
        }),
        with("to 100 in 8 s", |car| car.to_hundred = n(8.0)),
        with("top of 100", |car| car.top_speed = n(100.0)),
        with("top of 40", |car| car.top_speed = n(40.0)),
        with("driven in front", |car| car.driven = Axle::Front),
        with("driven on both", |car| car.driven = Axle::Both),
        with("half as steady", |car| car.steady = n(0.5)),
        with("not steady", |car| car.steady = N::ZERO),
    ];
    for (name, mass) in [("300 kg", 300.0), ("8 tonnes", 8000.0)] {
        kinds.push(Kind {
            name,
            mass,
            car: four_wheels(),
        });
    }
    kinds
}

/// The most that a car's nose leaves its way, in degrees, while it does what a plan says.
fn worst_slide(kind: &Kind, speed: f32, ticks: u32, plan: &dyn Fn(u32) -> Wish) -> N {
    let top = kind.car.top_speed;
    let mut world = on_a_floor(&kind.car, kind.mass, speed);
    if n(speed) > top {
        world.of_mut(0).linear = v(0.0, 0.0, -1.0) * top;
        world.cars[0].car.roll(top);
    }
    for _ in 0..20 {
        go(
            &mut world,
            Wish {
                gas: n(0.3),
                ..NOTHING
            },
        );
    }
    (0..ticks).fold(N::ZERO, |worst, tick| {
        go(&mut world, plan(tick));
        most(worst, world.slide().abs())
    })
}

fn steering(steer: f32) -> Wish {
    Wish {
        steer: n(steer),
        ..NOTHING
    }
}

fn kind(name: &str) -> Kind {
    let found = kinds().into_iter().find(|kind| kind.name == name);
    found.expect("a kind of car")
}

/// Ticks until the car goes this fast with its gas down, for at most a minute.
fn ticks_to(world: &mut World, speed: N) -> Option<u32> {
    (1..=3600).find(|_| {
        go(world, GAS);
        world.speed() >= speed
    })
}

/// Whether a number is this one, or as near it as this.
fn near(x: N, wanted: f32, within: f32) -> bool {
    (x - n(wanted)).abs() <= n(within)
}

#[test]
fn a_car_gets_as_fast_as_it_is_set_to() {
    // Ticks to 100 km/h, give or take 24, and to 95% of the top speed.
    for (name, hundred, most) in [
        ("out of the box", 240, 1110),
        ("in 2 s on four wheels", 120, 570),
        ("to 100 in 8 s", 480, 2220),
        ("top of 100", 240, 1680),
        ("8 tonnes", 240, 1110),
    ] {
        let Kind { car, mass, .. } = kind(name);
        let mut world = on_a_floor(&car, mass, 0.0);
        let took = ticks_to(&mut world, n(27.78)).expect("100 km/h");
        assert!(took.abs_diff(hundred) <= 24, "{name}: {took} ticks");
        let top = car.top_speed;
        let more = ticks_to(&mut world, top * n(0.95)).expect("its top speed");
        assert!(took + more < most, "{name}: {took} and {more} ticks");
        for _ in 0..1800 {
            go(&mut world, GAS);
        }
        let off = (world.speed() / top - N::ONE).abs();
        assert!(off < n(0.03), "{name}: {:?}", world.speed());
    }
}

#[test]
fn grip_says_how_soon_a_car_stops_and_how_tight_it_bends() {
    for (name, stops, bends) in [
        ("out of the box", 22.5, 25.0),
        ("an old van", 47.0, 49.0),
        ("grip of 2.5", 14.5, 16.0),
        ("8 tonnes", 22.5, 25.0),
    ] {
        let Kind { car, mass, .. } = kind(name);
        let mut world = on_a_floor(&car, mass, 27.78);
        let mut way = N::ZERO;
        while world.speed() > n(0.3) && way < n(200.0) {
            go(&mut world, BRAKE);
            way = way + world.speed() / n(60.0);
        }
        assert!(near(way, stops, stops * 0.08), "{name} stops in {way:?} m");

        let mut world = on_a_floor(&car, mass, 20.0);
        let mut turned = N::ZERO;
        for tick in 0..210 {
            let gas = keeping(&world, n(20.0));
            go(
                &mut world,
                Wish {
                    gas,
                    ..steering(1.0)
                },
            );
            if tick >= 150 {
                turned = turned - world.of(0).angular.y / n(60.0);
            }
        }
        let radius = world.speed() / turned;
        assert!(
            near(radius, bends, bends * 0.08),
            "{name} bends in {radius:?} m"
        );
    }
}

#[test]
fn the_handbrake_swings_the_back_out_and_it_comes_back() {
    for kind in &kinds() {
        let (name, helped) = (kind.name, kind.car.steady == N::ONE);
        for (held, most) in [(24, 37.0), (48, 92.0)] {
            let mut world = on_a_floor(&kind.car, kind.mass, 22.0);
            for _ in 0..20 {
                go(&mut world, GAS);
            }
            let mut worst = N::ZERO;
            for tick in 0..90 {
                go(
                    &mut world,
                    if tick < held {
                        Wish {
                            handbrake: true,
                            ..steering(1.0)
                        }
                    } else {
                        Wish {
                            gas: N::ONE,
                            ..steering(0.6)
                        }
                    },
                );
                worst = worst.max(world.slide().abs());
            }
            if name != "on ice" {
                assert!(worst > n(25.0), "{name} only slides {worst:?} degrees");
            }
            if helped {
                assert!(worst < n(most), "{name} slides {worst:?} degrees");
            }
            let back = (0..300).find(|_| {
                go(&mut world, GAS);
                world.slide().abs() < n(5.0)
            });
            assert!(back.is_some(), "{name} never comes straight");
        }
    }
    let kind = kind("not steady");
    let spins = worst_slide(&kind, 22.0, 360, &|tick| Wish {
        handbrake: tick < 24,
        gas: if tick < 24 { N::ZERO } else { N::ONE },
        ..steering(if tick < 90 { 1.0 } else { 0.0 })
    });
    assert!(
        spins > n(90.0),
        "with no help it only slides {spins:?} degrees"
    );
}

#[test]
fn no_way_of_driving_spins_a_steady_car() {
    let steady = |kind: &Kind| kind.car.steady == N::ONE;
    for kind in &kinds().into_iter().filter(steady).collect::<Vec<_>>() {
        let gas = |on: bool, much: f32| if on { n(much) } else { N::ZERO };
        let brakes_in_a_bend = |tick| Wish {
            gas: gas(tick < 90, 0.6),
            brake: gas((90..130).contains(&tick), 0.6),
            ..steering(1.0)
        };
        let lifts_off = |tick| Wish {
            gas: gas(tick < 90, 1.0),
            ..steering(1.0)
        };
        let swerves = |tick| Wish {
            gas: n(0.7),
            ..steering(match tick {
                0..12 => 1.0,
                12..24 => -1.0,
                _ => 0.0,
            })
        };
        let leaves_the_line_turned = |tick| Wish {
            gas: N::ONE,
            ..steering(if tick % 120 < 60 { 1.0 } else { -1.0 })
        };
        let slides = [
            worst_slide(kind, 25.0, 260, &brakes_in_a_bend),
            worst_slide(kind, 50.0, 260, &brakes_in_a_bend),
            worst_slide(kind, 40.0, 260, &lifts_off),
            worst_slide(kind, 65.0, 240, &swerves),
            worst_slide(kind, 0.0, 360, &leaves_the_line_turned),
        ];
        assert!(
            slides.iter().all(|&slide| slide < n(50.0)),
            "{} slides {slides:?}",
            kind.name
        );
    }
}

/// The furthest that a wheel is from rolling, as a share of the slide at which it grips best.
fn worst_slip(world: &World) -> N {
    let wheels = world.cars[0].car.wheels().iter();
    wheels.fold(N::ZERO, |worst, wheel| most(worst, wheel.slip))
}

/// The gas is down through a slide, and the brake through a bend. A wheel that spun up or locked
/// there would hold nothing to the side, and the slide would go on for as long as the pedal is down.
#[test]
fn no_pedal_spins_up_or_locks_the_wheels_of_a_steady_car() {
    for name in ["out of the box", "to 100 in 2 s", "an old van", "keeps 0.7"] {
        let Kind { car, mass, .. } = kind(name);
        let mut world = on_a_floor(&car, mass, 20.0);
        for _ in 0..18 {
            let wish = Wish {
                handbrake: true,
                ..steering(1.0)
            };
            go(&mut world, wish);
        }
        let mut straight = None;
        for tick in 0..180 {
            go(&mut world, GAS);
            if world.slide().abs() < n(5.0) && straight.is_none() {
                straight = Some(tick);
            }
            if straight.is_some_and(|since| tick > since + 6) {
                let slip = worst_slip(&world);
                assert!(slip < n(1.6), "{name}: a wheel slips {slip:?} under gas");
            }
        }
        let took = straight.expect("it comes straight");
        assert!(took < 60, "{name} slides for {took} ticks");

        let mut world = on_a_floor(&car, mass, 40.0);
        for tick in 0..60 {
            let wish = Wish {
                brake: N::ONE,
                ..steering(0.7)
            };
            go(&mut world, wish);
            let slip = worst_slip(&world);
            assert!(
                tick < 6 || slip < n(1.8),
                "{name}: a wheel slips {slip:?} as it brakes"
            );
        }
    }
    // With no help the engine spins them and the brake locks them.
    let Kind { car, mass, .. } = kind("not steady");
    let mut world = on_a_floor(&car, mass, 40.0);
    go(&mut world, BRAKE);
    (0..20).for_each(|_| go(&mut world, BRAKE));
    assert!(worst_slip(&world) > n(4.0), "{:?}", worst_slip(&world));
}

/// It gets past it down a cliff, off a boost, or as a rule lowers it. The air slows it then, and its
/// gas does not, and nothing presses it onto the ends of its springs.
#[test]
fn a_car_past_its_top_speed_comes_down_to_it_gently() {
    let mut car = four_wheels();
    car.top_speed = n(20.0);
    let mut world = on_a_floor(&car, 1200.0, 60.0);
    let mut heaviest = N::ZERO;
    for _ in 0..40 {
        go(&mut world, GAS);
        let loads = world.cars[0].car.wheels().iter().map(|wheel| wheel.load);
        heaviest = loads.fold(heaviest, most);
    }
    assert!(heaviest < n(9000.0), "{heaviest:?} N on a wheel");
    assert!(world.speed() > n(45.0), "{:?} m/s are left", world.speed());
}

/// It leans enough to see, and neither a tall van nor one on racing tyres falls over.
#[test]
fn a_car_leans_out_of_a_bend_and_a_tall_one_stays_up() {
    let leans = |tall: f32, grip: f32| {
        let mut world = World::new(floor());
        let mut car = four_wheels();
        car.grip = n(grip);
        car.roll(n(16.0));
        let at = v(0.0, 0.2 + tall / 2.0, 0.0);
        let mut body = weighing(1200.0, cuboid(1.7, tall, 4.0), at, Turn::IDENTITY);
        body.linear = v(0.0, 0.0, -16.0);
        let id = world.add(body);
        world.cars.push(CarEntry { id, car });
        let upright = (0..240).fold(N::ONE, |worst, _| {
            let wish = Wish {
                gas: n(0.4),
                ..steering(1.0)
            };
            go(&mut world, wish);
            worst.min(world.upright())
        });
        degrees((N::ONE - upright * upright).sqrt(), upright)
    };
    for (tall, grip) in [(0.7, 1.6), (2.0, 0.8), (2.0, 1.6), (0.7, 2.5)] {
        let lean = leans(tall, grip);
        assert!(
            lean > n(2.0) && lean < n(5.5),
            "{tall} m tall with a grip of {grip}, it leans {lean:?} degrees"
        );
    }
}

/// What a run over ground came to.
#[derive(Debug)]
struct Ride {
    /// The hardest the ground pushed the body up, in shares of gravity.
    peak: N,
    /// The share of the time that a wheel was off the ground.
    off: N,
    /// The longest that all four were, in seconds.
    flew: N,
    slide: N,
    /// The most its nose was off the straight, in degrees.
    nose: N,
    aside: N,
    /// The least that its lowest corner was above the ground.
    clears: N,
    upright: N,
    ends: N,
}

impl Ride {
    fn goes_straight(&self) -> bool {
        self.upright > n(0.97) && self.nose < n(2.0)
    }
}

/// Drive straight over a field at a speed, with a stick that a driver would hold the line with.
fn ride(height: &dyn Fn(N) -> N, cell: f32, speed: f32, ticks: u32, travel: f32) -> Ride {
    let mut car = four_wheels();
    car.top_speed = n(100.0);
    car.travel = n(travel);
    car.settle();
    let (long, second) = (n(speed) * whole(ticks) / n(60.0) + n(40.0), n(60.0));
    let mut world = World::new(field(n(cell), long, height));
    let at = v(0.0, 0.55, 0.0) + Vector3::AXES[1] * height(N::ZERO);
    world.drive(&car, 1200.0, at, Turn::IDENTITY, speed);
    let mut ride = Ride {
        peak: N::ZERO,
        off: N::ZERO,
        flew: N::ZERO,
        slide: N::ZERO,
        nose: N::ZERO,
        aside: N::ZERO,
        clears: n(9.0),
        upright: N::ONE,
        ends: N::ZERO,
    };
    let (mut rose, mut flown) = (N::ZERO, 0);
    for tick in 0..ticks {
        let ahead = world.of(0).turn.rotate(v(0.0, 0.0, -1.0));
        let nose = degrees(ahead.x, -ahead.z);
        let aside = world.of(0).position.x;
        let gas = keeping(&world, n(speed));
        let steer = (-(nose * n(0.05)) - aside * n(0.15)).clamp(-N::ONE, N::ONE);
        world.ask(Wish {
            gas,
            steer,
            ..NOTHING
        });
        let body = world.of(0);
        let rises = body.linear.y;
        if tick > 5 {
            ride.peak = most(ride.peak, ((rises - rose) * second / n(9.81)).abs());
        }
        rose = rises;
        let wheels = world.cars[0].car.wheels().iter();
        let off = wheels.filter(|wheel| wheel.on.is_none()).count();
        ride.off = ride.off + whole(u32::try_from(off).expect("four")) / n(4.0) / whole(ticks);
        flown = if off == 4 { flown + 1 } else { 0 };
        ride.flew = most(ride.flew, whole(flown) / second);
        ride.slide = most(ride.slide, world.slide().abs());
        ride.nose = most(ride.nose, nose.abs());
        ride.upright = ride.upright.min(world.upright());
        ride.aside = most(ride.aside, aside.abs());
        for (x, z) in [(0.85, 2.0), (0.85, -2.0), (-0.85, 2.0), (-0.85, -2.0)] {
            let corner = body.position + body.turn.rotate(v(x, -0.35, z));
            ride.clears = ride.clears.min(corner.y - height(-corner.z));
        }
    }
    ride.ends = world.speed();
    ride
}

/// Swells of 40 cm, one every thirty metres and one every fifty.
fn waves(ahead: N) -> N {
    let (long, _) = sine_and_cosine(ahead * n(12.0));
    let (_, longer) = sine_and_cosine(ahead * n(7.45));
    n(0.25) * long + n(0.15) * (longer - N::ONE)
}

/// A ramp that begins 40 metres on, bends up to this slope at this radius and goes on for 60.
fn ramp(degrees: f32, radius: f32) -> impl Fn(N) -> N {
    let (sine, cosine) = sine_and_cosine(n(degrees));
    let radius = n(radius);
    let (bend, rise) = (radius * sine, radius * (N::ONE - cosine));
    move |ahead| {
        let on = ahead - n(40.0);
        if on < N::ZERO {
            N::ZERO
        } else if on < bend {
            radius - (radius * radius - on * on).sqrt()
        } else {
            rise + (on - bend).min(n(60.0)) * sine / cosine
        }
    }
}

#[test]
fn a_car_that_lands_with_its_wheel_over_does_not_snap_round() {
    for (steer, slides, turns) in [(0.3, 5.0, 40.0), (0.6, 9.0, 65.0), (1.0, 32.0, 100.0)] {
        let mut world = World::new(floor());
        let at = v(0.0, 2.0, 0.0);
        world.drive(&four_wheels(), 1200.0, at, Turn::IDENTITY, 38.0);
        let (mut slide, mut turn) = (N::ZERO, N::ZERO);
        for _ in 0..150 {
            let steer = n(steer);
            go(&mut world, Wish { steer, ..GAS });
            slide = most(slide, world.slide().abs());
            turn = most(turn, world.of(0).angular.y.abs() * n(57.3));
        }
        assert!(
            slide < n(slides) && turn < n(turns),
            "{steer}: {slide:?} degrees, {turn:?} a second"
        );
        // Straight again, it comes back.
        for _ in 0..45 {
            go(&mut world, GAS);
        }
        assert!(world.slide().abs() < n(5.0), "{steer}: {:?}", world.slide());
    }
}

/// The floor with one box on it, across the way that a car drives.
fn floor_with(ahead: f32, high: f32, deep: f32) -> FixedLevel {
    let mut pieces = PieceBuilder::default();
    let half = [v(400.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 400.0)];
    let ground = pieces.solid_box(0, v(0.0, -0.5, 0.0), half);
    let (up, along) = (n(high) * n(0.5), n(deep) * n(0.5));
    let half = [
        v(20.0, 0.0, 0.0),
        Vector3::new(N::ZERO, up, N::ZERO),
        Vector3::new(N::ZERO, N::ZERO, along),
    ];
    let kerb = pieces.solid_box(0, Vector3::new(N::ZERO, up, -n(ahead)), half);
    FixedLevel::assemble(&[ground.expect("ground"), kerb.expect("a kerb")])
}

#[test]
fn a_kerb_shakes_a_car_and_does_not_throw_it() {
    // Metres a second, the ticks that it is watched for, and the hardest that it may be shaken.
    for (speed, ticks, hardest) in [
        (8.0, 300, 3.2),
        (14.0, 171, 3.2),
        (25.0, 96, 3.2),
        (40.0, 60, 3.2),
        (60.0, 40, 4.5),
    ] {
        // Where in a tick a wheel comes to the kerb decides how it takes it.
        for ahead in [20.0, 20.05, 20.1] {
            let mut world = World::new(floor_with(ahead, 0.12, 0.3));
            let at = v(0.0, 0.55, 0.0);
            world.drive(&four_wheels(), 1200.0, at, Turn::IDENTITY, speed);
            let (mut peak, mut rose) = (N::ZERO, N::ZERO);
            for tick in 0..ticks {
                let gas = keeping(&world, n(speed));
                world.ask(Wish { gas, ..NOTHING });
                let rises = world.of(0).linear.y;
                if tick > 5 {
                    peak = most(peak, (rises - rose).abs() * n(60.0) / n(9.81));
                }
                rose = rises;
            }
            assert!(peak > n(0.5) && peak < n(hardest), "{peak:?} g at {speed}");
            assert!(
                near(world.speed(), speed, 1.0),
                "{speed} becomes {:?}",
                world.speed()
            );
            assert!(world.of(0).position.x.abs() < n(0.2), "it leaves its way");
        }
    }
}

#[test]
fn rolling_ground_and_ramps_keep_a_car_straight_and_upright() {
    for speed in [25.0, 40.0, 83.0] {
        let ride = ride(&waves, 2.0, speed, 500, 0.25);
        assert!(ride.goes_straight(), "{speed}: {ride:?}");
    }
    // A bend whose radius is the speed squared over 17 is a ramp, and a sharp one is a wall that
    // a car still gets over.
    for (speed, radius, ticks, hardest) in [
        (40.0, 100.0, 165, 3.0),
        (83.0, 400.0, 122, 4.0),
        (83.0, 0.0, 65, 40.0),
    ] {
        let ride = ride(&ramp(10.0, radius), 1.0, speed, ticks, 0.25);
        assert!(ride.peak < n(hardest), "{speed} at {radius}: {ride:?}");
        assert!(ride.goes_straight(), "{speed} at {radius}: {ride:?}");
        assert!(
            ride.ends > n(speed) * n(0.9),
            "{speed} at {radius}: {ride:?}"
        );
    }
}

#[test]
fn a_jump_lands_on_four_wheels_and_goes_on() {
    for (speed, ticks) in [(30.0, 600), (60.0, 300), (83.0, 216)] {
        for (travel, hardest) in [(0.25, 25.0), (0.5, 9.0)] {
            let ledge = |ahead| {
                if ahead < n(40.0) { n(3.0) } else { N::ZERO }
            };
            let ride = ride(&ledge, 1.0, speed, ticks, travel);
            assert!(ride.flew > n(0.6), "{speed}: {ride:?}");
            assert!(ride.peak < n(hardest), "{speed}: {ride:?}");
            assert!(ride.goes_straight(), "{speed}: {ride:?}");
            assert!(ride.ends > n(speed) * n(0.95), "{speed}: {ride:?}");
        }
    }
}

#[test]
fn a_car_stands_still_on_a_hill_and_sleeps() {
    for axis in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
        for degrees in [-25.0, 25.0] {
            for grip in [1.6, 0.8] {
                let turn = turned(axis, degrees);
                let half = [v(50.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 50.0)];
                let middle = turn.rotate(v(0.0, -0.5, 0.0));
                let half = half.map(|half| turn.rotate(half));
                let slope = PieceBuilder::default().solid_box(0, middle, half);
                let level = FixedLevel::assemble(&[slope.expect("a slope")]);
                let mut world = World::new(level);
                let mut car = four_wheels();
                car.grip = n(grip);
                let at = turn.rotate(v(0.0, 0.55, 0.0));
                world.drive(&car, 1200.0, at, turn, 0.0);
                for _ in 0..60 {
                    world.step();
                }
                assert!(!world.awake(), "it is awake after a second");
                // It has come down on its springs, and there it stays.
                let stood = world.of(0).position;
                assert!((stood - at).length() < n(0.012), "it came to {stood:?}");
                for _ in 0..3600 {
                    world.step();
                }
                let moved = (world.of(0).position - stood).length();
                assert!(moved < n(0.001), "it moved {moved:?} m");
            }
        }
    }
}

#[test]
fn a_car_left_alone_rolls_out_and_its_brake_backs_it_up() {
    let mut world = on_a_floor(&four_wheels(), 1200.0, 20.0);
    while world.awake() && world.tick < 1800 {
        world.step();
    }
    assert!(!world.awake(), "it still rolls after half a minute");
    assert!(near(-world.of(0).position.z, 190.0, 20.0));

    // A pedal that is not down lets it sleep, and one that is wakes it.
    world.ask(NOTHING);
    assert!(!world.awake());
    for _ in 0..180 {
        world.ask(BRAKE);
    }
    let reading = world.cars[0].car.reading();
    assert!(reading.speed < n(-5.0), "it backs up at {reading:?}");
    assert_eq!(reading.gear, 0);
    for _ in 0..180 {
        world.ask(GAS);
    }
    let reading = world.cars[0].car.reading();
    assert!(reading.speed > n(10.0), "it goes on at {reading:?}");
    assert!(reading.gear >= 1);
}

#[test]
fn a_car_on_its_roof_is_put_back_on_its_wheels() {
    for (axis, degrees) in [
        ([0.0, 0.0, 1.0], 180.0),
        ([0.0, 0.0, 1.0], 90.0),
        ([0.0, 0.0, 1.0], -90.0),
        ([1.0, 0.0, 0.0], -80.0),
    ] {
        let mut world = World::new(floor());
        let turn = turned(axis, degrees);
        world.drive(&four_wheels(), 1200.0, v(0.0, 2.2, 0.0), turn, 0.0);
        for _ in 0..60 {
            world.step();
        }
        assert!(world.upright() < n(0.9), "it lands on its wheels");
        let back = (0..600).find(|_| {
            world.step();
            !world.awake()
        });
        assert!(
            back.is_some() && world.upright() > n(0.99),
            "from {degrees} about {axis:?}"
        );
    }
}

/// A flat bed of three tonnes that lies on the floor, or a platform that nothing pushes, with a
/// car standing on it.
fn on_a_bed(bed: Body) -> World {
    let mut world = World::new(floor());
    world.add(bed);
    world.drive(
        &four_wheels(),
        1200.0,
        v(0.0, 0.85, 0.0),
        Turn::IDENTITY,
        0.0,
    );
    world
}

#[test]
fn a_car_rides_on_what_moves_under_it() {
    let shape = cuboid(6.0, 0.3, 10.0);
    let mut platform = Body::kinematic(shape, v(0.0, 0.15, 0.0), Turn::IDENTITY).expect("a body");
    platform.linear = v(3.0, 0.0, -6.0);
    let moves = platform.linear;
    let mut world = on_a_bed(platform);
    world.of_mut(0).linear = moves;
    for _ in 0..120 {
        world.step();
    }
    let off = world.of(0).position - world.bodies[0].body.position;
    assert!(
        near(off.x, 0.0, 0.02) && near(off.z, 0.0, 0.02),
        "it slid by {off:?}"
    );
    assert!(world.awake(), "it sleeps on what moves");
    assert!(near(world.cars[0].car.reading().speed, 0.0, 0.05));
}

#[test]
fn a_car_pushes_back_on_what_it_drives_over() {
    let bed = || {
        weighing(
            3000.0,
            cuboid(4.0, 0.3, 10.0),
            v(0.0, 0.15, 0.0),
            Turn::IDENTITY,
        )
    };
    let mut world = on_a_bed(bed());
    let weight = |world: &World| {
        let entries = world.contacts.entries().iter();
        entries.fold(N::ZERO, |sum, entry| sum + entry.solved_impulse)
    };
    for _ in 0..30 {
        world.step();
    }
    // The floor carries both: the wheels press the bed down as hard as they hold the car up.
    // `solved_impulse` counts each sub-step's push twice over, four sub-steps a tick.
    let carried = weight(&world);
    let mut alone = World::new(floor());
    alone.add(bed());
    for _ in 0..30 {
        alone.step();
    }
    let share = carried / weight(&alone);
    assert!(
        near(share, 1.4, 0.03),
        "the floor carries {share:?} times the bed"
    );

    // Launched, it drives the bed out from under it.
    for _ in 0..60 {
        world.ask(GAS);
    }
    let bed = &world.bodies[0].body;
    assert!(bed.linear.z > N::ZERO || bed.position.z > n(0.01));
}

#[test]
fn a_sleeping_car_wakes_with_what_it_stands_on() {
    let bed = weighing(
        3000.0,
        cuboid(4.0, 0.3, 10.0),
        v(0.0, 0.15, 0.0),
        Turn::IDENTITY,
    );
    let asleep = || {
        let mut world = on_a_bed(bed.clone());
        for _ in 0..240 {
            world.step();
        }
        assert!(!world.awake(), "both sleep");
        world
    };
    // Pushed.
    let mut world = asleep();
    world.bodies[0].body.apply_impulse(v(3000.0, 0.0, 0.0));
    world.step();
    assert!(!world.of(0).is_asleep());
    // Gone.
    let mut world = asleep();
    world.bodies.remove(0);
    for _ in 0..60 {
        world.step();
    }
    assert!(world.of(0).position.y < n(0.7), "it stays in the air");
    // The level's own piece gone.
    let mut world = on_a_floor(&four_wheels(), 1200.0, 0.0);
    for _ in 0..120 {
        world.step();
    }
    assert!(!world.awake());
    world.pieces = vec![7];
    world.step();
    assert!(world.awake());
    // Set up otherwise.
    let mut world = asleep();
    world.cars[0].car.clearance = n(0.4);
    for _ in 0..120 {
        world.step();
    }
    assert!(world.of(0).position.y > N::ONE, "it does not rise");
}

#[test]
fn a_car_wakes_and_runs_over_what_lies_in_its_way() {
    let mut world = World::new(floor());
    let mut lying = Vec::new();
    for at in 0..6 {
        let place = v(-0.75, 0.06, -8.0) + v(0.3, 0.0, -2.0) * whole(at);
        lying.push(world.add(weighing(4.0, cuboid(0.5, 0.12, 0.5), place, Turn::IDENTITY)));
    }
    for _ in 0..90 {
        world.step();
    }
    assert!(!world.awake());
    world.drive(
        &four_wheels(),
        1200.0,
        v(0.0, 0.55, 0.0),
        Turn::IDENTITY,
        12.0,
    );
    for _ in 0..150 {
        world.ask(Wish {
            gas: n(0.4),
            ..NOTHING
        });
        assert!(world.upright() > n(0.9));
    }
    assert!(world.of(0).position.z < n(-25.0));
    for id in lying {
        let body = world.body(id);
        assert!(body.position.y > N::ZERO, "one was pressed into the floor");
        assert!(body.linear.length() < n(20.0), "one flew off");
    }
}

/// Two cars and a bed, driven hard over a kerb.
fn busy() -> World {
    let mut world = World::new(floor_with(30.0, 0.12, 0.3));
    world.add(weighing(
        3000.0,
        cuboid(4.0, 0.3, 10.0),
        v(9.0, 0.15, -20.0),
        Turn::IDENTITY,
    ));
    let mut both = four_wheels();
    both.driven = Axle::Both;
    world.drive(
        &four_wheels(),
        1200.0,
        v(0.0, 0.55, 0.0),
        Turn::IDENTITY,
        15.0,
    );
    world.drive(
        &both,
        900.0,
        v(9.0, 0.55, 0.0),
        turned([0.0, 1.0, 0.0], 5.0),
        10.0,
    );
    world
}

fn drive_both(world: &mut World) {
    let tick = world.tick;
    let wishes = [
        Wish {
            handbrake: (60..85).contains(&tick),
            ..steering(if tick % 80 < 40 { 1.0 } else { -0.4 })
        },
        Wish {
            brake: if tick % 100 > 70 { N::ONE } else { N::ZERO },
            ..steering(0.1)
        },
    ];
    for (entry, wish) in world.cars.iter_mut().zip(wishes) {
        entry.car.wish = Wish {
            gas: if wish.handbrake { N::ZERO } else { N::ONE },
            ..wish
        };
    }
    world.step();
}

#[test]
fn a_saved_or_shuffled_world_of_cars_goes_the_same_way() {
    let mut world = busy();
    let mut shuffled = busy();
    shuffled.cars.reverse();
    let mut again = None;
    for tick in 0..200 {
        if tick == 67 {
            again = Some(world.restored(&world.save()));
        }
        drive_both(&mut world);
        shuffled.cars.reverse();
        drive_both(&mut shuffled);
        shuffled.cars.reverse();
        if let Some(again) = &mut again {
            drive_both(again);
        }
    }
    shuffled.cars.reverse();
    let save = world.save();
    assert!(again.is_some_and(|again| again.save() == save));
    assert!(shuffled.save() == save);
}

#[test]
fn a_car_that_cannot_be_is_refused() {
    type Change = fn(&mut Car);
    let faults: [(CarError, Change); 5] = [
        (CarError::Number, |car| car.grip = N::ONE / N::ZERO),
        (CarError::Size, |car| car.radius = N::ZERO),
        (CarError::Below, |car| car.clearance = -N::ONE),
        (CarError::Share, |car| car.keeps = n(1.5)),
        (CarError::Gears, |car| car.gears = 0),
    ];
    for (fault, change) in faults {
        let mut world = on_a_floor(&four_wheels(), 1200.0, 10.0);
        change(&mut world.cars[0].car);
        assert_eq!(world.cars[0].car.check(), Err(fault));
        let was = world.save();
        let refused = world.try_step();
        assert_eq!(refused, Err(StepError::Car(world.cars[0].id)));
        assert!(world.save() == was, "{fault} changed the world");
    }
}
