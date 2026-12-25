//! Worlds that every device must step alike: each runs 600 ticks straight, from saves in the
//! middle of the action and over a rewind, and says what it costs.

mod decks;
mod driven;
mod fallen;
mod joined;

use std::fmt::Write;
use std::hint::black_box;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde_json::{Value, json};
use thrum_core::{
    StableId,
    profile::{
        Digest, Number as N, StateBytes, StateDecode, StateEncode, StateReader, Vector,
        normalize_turn, rotate_vector,
    },
};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, Car, CarEntry, ContactEvent, Contacts, FixedLevel,
    Heightfield, Joined, Joint, JointEntry, LevelInput, Mass, Material, PieceBuilder, Settings,
    Turn, Vector3, limbs::LimbState,
};
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use crate::{WORLD_BYTES, read_world, v, wp4::encode_events_digest, write_world};

const TICKS: u32 = 600;
const REWIND: u32 = 8;
/// How often a cost is measured. Each tick keeps its fastest, which is what its work takes.
const REPEATS: usize = 7;

/// A world with what a player or a rule does to it.
#[derive(Clone, Copy)]
struct Scene {
    name: &'static str,
    level: fn() -> FixedLevel,
    /// What each piece of the level is made of, or none if it is all of the usual sort.
    materials: &'static [Material],
    build: fn(&mut World),
    /// What happens before a tick, from 1.
    act: fn(u32, &mut World),
    /// Whether the world is still as it should be after a tick.
    holds: fn(&World) -> bool,
    /// Ticks that a save is taken before.
    saves: [u32; 3],
}

const SCENES: [Scene; 8] = [
    Scene {
        name: "land",
        level: land_level,
        materials: &[],
        build: |world| land_bodies().into_iter().for_each(|body| world.add(body)),
        act: land_act,
        holds: |world| world.bodies.iter().all(|car| car.body.position.y > n(-1.0)),
        saves: [2, 107, 301],
    },
    Scene {
        name: "room",
        level: room_level,
        materials: &[],
        build: |world| room_bodies().into_iter().for_each(|body| world.add(body)),
        act: |_, _| {},
        holds: room_holds,
        saves: [2, 107, 301],
    },
    joined::DOOR,
    joined::CHAINS,
    joined::CRANE,
    driven::CARS,
    decks::DECKS,
    fallen::FALLS,
];

#[derive(Default)]
struct World {
    bodies: Vec<BodyEntry>,
    joints: Vec<JointEntry>,
    cars: Vec<CarEntry>,
    people: Vec<fallen::Person>,
    /// How far a limb was from its socket at most in the last tick, in metres.
    gap: N,
    contacts: Contacts,
}

impl World {
    fn body(&mut self, place: usize) -> &mut Body {
        &mut self.bodies[place].body
    }

    fn add(&mut self, body: Body) {
        let id = StableId(self.bodies.len() as u128 + 1);
        self.bodies.push(BodyEntry { id, body });
    }

    fn write(&self, digest: &mut Digest<'_>) {
        write_world(&self.bodies, &self.contacts, digest);
        for entry in &self.joints {
            entry.joint.encode(digest);
        }
        for entry in &self.cars {
            entry.car.encode(digest);
        }
        for person in &self.people {
            person.age.encode(digest);
            person.states.iter().for_each(|limb| limb.encode(digest));
        }
    }

    fn digest(&self) -> u64 {
        let mut digest = Digest::default();
        self.write(&mut digest);
        digest.finish()
    }

    fn save(&self) -> Vec<u8> {
        let mut bytes = StateBytes::new(WORLD_BYTES);
        bytes.record(|digest| self.write(digest));
        bytes.into_bytes().expect("world fits")
    }

    /// This world again, with every body, joint, car and contact as it was saved.
    fn restored(&self, save: &[u8]) -> Self {
        let mut reader = StateReader::new(save, WORLD_BYTES).expect("reader");
        let (bodies, contacts) = read_world(&mut reader);
        let joint = |entry: &JointEntry| JointEntry {
            joint: Joint::decode(&mut reader).expect("joint"),
            ..*entry
        };
        let joints = self.joints.iter().map(joint).collect();
        let car = |entry: &CarEntry| CarEntry {
            car: Car::decode(&mut reader).expect("car"),
            ..*entry
        };
        let cars = self.cars.iter().map(car).collect();
        let person = |was: &fallen::Person| fallen::Person {
            age: u32::decode(&mut reader).expect("an age"),
            states: std::array::from_fn(|_| LimbState::decode(&mut reader).expect("a limb")),
            ..*was
        };
        let people = self.people.iter().map(person).collect();
        Self {
            bodies,
            joints,
            cars,
            people,
            gap: self.gap,
            contacts,
        }
    }
}

struct Run<'a> {
    scene: Scene,
    level: &'a FixedLevel,
    settings: Settings,
    step: BodyStep,
    events: Vec<ContactEvent>,
    world: World,
}

impl<'a> Run<'a> {
    fn new(scene: Scene, level: &'a FixedLevel, world: World) -> Self {
        Self {
            scene,
            level,
            settings: Settings {
                report_threshold: n(2.0),
                ..Settings::default()
            },
            step: BodyStep::new(),
            events: Vec::new(),
            world,
        }
    }

    fn from_start(scene: Scene, level: &'a FixedLevel) -> Self {
        let mut world = World::default();
        (scene.build)(&mut world);
        Self::new(scene, level, world)
    }

    fn advance(&mut self, tick: u32) {
        (self.scene.act)(tick, &mut self.world);
        self.events.clear();
        let level = LevelInput {
            level: self.level,
            layers: u64::MAX,
            friction: n(0.6),
            restitution: N::ZERO,
            piece_ids: None,
            materials: (!self.scene.materials.is_empty()).then_some(self.scene.materials),
        };
        let own = self.world.give(&self.settings);
        let world = Joined {
            bodies: &mut self.world.bodies,
            joints: &mut self.world.joints,
            cars: &mut self.world.cars,
        };
        self.step
            .step_joined(
                tick.into(),
                &self.settings,
                world,
                Some(level),
                &mut self.world.contacts,
                &mut self.events,
            )
            .expect("a scene's step");
        self.world.take(own);
    }

    /// Advance one tick and return the digests of the world and of its events.
    fn tick(&mut self, tick: u32) -> (u64, u64) {
        self.advance(tick);
        (self.world.digest(), encode_events_digest(&self.events))
    }
}

fn scene(name: &str) -> Scene {
    *SCENES
        .iter()
        .find(|scene| scene.name == name)
        .unwrap_or_else(|| panic!("no scene is called {name}"))
}

/// Run a scene for 600 ticks and emit one digest row a tick.
///
/// # Panics
/// If there is no such scene, a step fails, the scene does not hold, or a rewind or a restored
/// save parts from the straight run.
#[must_use]
pub fn run_scene_digests(name: &str) -> String {
    let scene = scene(name);
    let level = (scene.level)();
    let mut run = Run::from_start(scene, &level);
    let (mut digests, mut saves) = (Vec::new(), Vec::new());
    let (mut awake, mut slept) = (0, 0);
    for tick in 1..=TICKS {
        if scene.saves.contains(&tick) {
            saves.push((tick, run.world.save()));
        }
        digests.push(run.tick(tick));
        assert!((scene.holds)(&run.world), "{name} at tick {tick}");
        awake += run.step.stats().awake;
        slept += run.step.stats().slept;
    }
    for (from, save) in &saves {
        let mut again = Run::new(scene, &level, run.world.restored(save));
        for tick in *from..=TICKS {
            let want = digests[(tick - 1) as usize];
            assert_eq!(again.tick(tick), want, "{name} from {from}: tick {tick}");
        }
    }
    // A rewind on the step that has already run on.
    let (from, save) = &saves[1];
    run.world = run.world.restored(save);
    for tick in *from..from + REWIND {
        let want = digests[(tick - 1) as usize];
        assert_eq!(run.tick(tick), want, "{name} rewound: tick {tick}");
    }
    let mut out = String::with_capacity(32 * 1024);
    for (at, (world, events)) in digests.iter().enumerate() {
        writeln!(out, "{name} {} {world:016x} {events:016x}", at + 1).expect("write a digest");
    }
    let restores = saves.len();
    writeln!(
        out,
        "{name}_witness awake={awake} slept={slept} restores={restores}"
    )
    .expect("write a witness");
    out
}

fn measure(scene: Scene) -> Value {
    let level = (scene.level)();
    let mut fastest = vec![f64::MAX; TICKS as usize];
    let (mut bodies, mut joints, mut cars) = (0, 0, 0);
    for _ in 0..REPEATS {
        let mut run = Run::from_start(scene, &level);
        for (tick, fastest) in (1..).zip(&mut fastest) {
            let start = Instant::now();
            run.advance(tick);
            *fastest = fastest.min(start.elapsed().as_secs_f64() * 1000.0);
            black_box(&run.world.bodies);
        }
        let world = &run.world;
        let limbs = world.people.len() * fallen::COUNT;
        bodies = world.bodies.len() + limbs;
        joints = world.joints.len() + limbs - world.people.len();
        cars = world.cars.len();
    }
    let worst = (1..)
        .zip(&fastest)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .expect("a tick");
    let worst = (worst.0, *worst.1);
    fastest.sort_by(f64::total_cmp);
    json!({
        "scenario": scene.name,
        "bodies": bodies,
        "joints": joints,
        "cars": cars,
        "timed_ticks": TICKS,
        "repeats": REPEATS,
        "median_ms": fastest[fastest.len() / 2],
        "worst_ms": worst.1,
        "worst_tick": worst.0,
    })
}

/// What a tick of a scene costs.
///
/// # Panics
/// If there is no such scene, a step fails or the JSON serialization fails.
#[must_use]
pub fn run_scene_costs(name: &str) -> String {
    serde_json::to_string(&[measure(scene(name))]).expect("serialize cost rows")
}

fn n(x: f32) -> N {
    N::literal(x)
}

/// The sine of a share of a turn, in portable arithmetic.
fn sine(turns: N) -> N {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    rotate_vector(normalize_turn(turns), ahead).y
}

fn cuboid(x: f32, y: f32, z: f32) -> BodyShape {
    BodyShape::Cuboid {
        half_extents: v(x / 2.0, y / 2.0, z / 2.0),
    }
}

fn weighing(kilograms: f32, shape: BodyShape, at: Vector3, turn: Turn) -> Body {
    let unit = Mass::from_shape(&shape, N::ONE).expect("a mass").kilograms;
    Body::solid(shape, n(kilograms) / unit, at, turn).expect("a body")
}

/// Long rolling ground, two metres between its points.
fn land_level() -> FixedLevel {
    let wide = 401;
    let heights = (0..wide * wide)
        .map(|at| {
            let (x, z) = (N::from_i32(at % wide), N::from_i32(at / wide));
            n(0.25) * (sine(x * n(0.022)) + sine(z * n(0.016))) - n(0.25)
        })
        .collect();
    let corner = v(-400.0, 0.0, -400.0);
    let land = Heightfield::new(wide, wide, n(2.0), corner, heights).expect("land");
    let land = PieceBuilder::default().heightfield(0, land);
    FixedLevel::assemble(&[land.expect("land")])
}

/// Sixteen things of the size and weight of a car.
fn land_bodies() -> Vec<Body> {
    let car = |_| {
        let shape = cuboid(4.0, 0.7, 1.7);
        let car = weighing(1200.0, shape, Vector3::ZERO, Turn::IDENTITY);
        car.with_material(n(0.01), N::ZERO).expect("smooth")
    };
    (0..16).map(car).collect()
}

/// Every four seconds they set off again at 80 metres a second, before they run out of land.
fn land_act(tick: u32, world: &mut World) {
    if tick % 240 != 1 {
        return;
    }
    for at in 0..16_u8 {
        let car = world.body(at.into());
        let (lane, row) = (f32::from(at % 4), f32::from(at / 4));
        car.position = v(-380.0 + lane * 9.0, 0.7, -30.0 + row * 6.0);
        car.turn = Turn::IDENTITY;
        car.linear = v(80.0, 0.0, 0.0);
        car.angular = Vector3::ZERO;
        car.wake();
    }
}

/// Half the width of the closed room about the origin.
const ROOM: f32 = 6.0;

/// A closed room whose walls are four centimetres thick.
fn room_level() -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let mut pieces = Vec::new();
    for axis in 0..3 {
        for side in [-1.0, 1.0] {
            let half = |along: usize| if along == axis { 0.02 } else { ROOM + 0.04 };
            let mut at = [0.0; 3];
            at[axis] = side * (ROOM + 0.02);
            let edges = [
                v(half(0), 0.0, 0.0),
                v(0.0, half(1), 0.0),
                v(0.0, 0.0, half(2)),
            ];
            let wall = builder.solid_box(0, v(at[0], at[1], at[2]), edges);
            pieces.push(wall.expect("wall"));
        }
    }
    FixedLevel::assemble(&pieces)
}

/// Balls and boxes that bounce about at 200 metres a second.
fn room_bodies() -> Vec<Body> {
    let loose = |at: u8| {
        let shape = if at.is_multiple_of(2) {
            BodyShape::Sphere { radius: n(0.15) }
        } else {
            cuboid(0.3, 0.3, 0.3)
        };
        let place = v(0.5 * f32::from(at) - 3.0, 0.0, 0.0);
        let body = Body::solid(shape, N::ONE, place, Turn::IDENTITY).expect("a body");
        let mut body = body.with_material(n(0.2), N::ONE).expect("bouncy");
        let way = N::from_i32(at.into()) / n(12.0);
        let (x, z) = (sine(way + n(0.25)), sine(way));
        body.linear = Vector3::new(x * n(160.0), n(120.0), z * n(160.0));
        body
    };
    (0..12).map(loose).collect()
}

/// Nothing leaves the room.
fn room_holds(world: &World) -> bool {
    world.bodies.iter().all(|entry| {
        let at = entry.body.position;
        at.x.abs().max(at.y.abs()).max(at.z.abs()) < n(ROOM)
    })
}
