//! Joints: what they hold stays together under great loads, comes to rest, breaks when it should
//! and wakes when something about it changes.
use thrum_core::{
    StableId,
    profile::{
        Number as N, StateBytes, StateDecode, StateEncode, StateReader, Vector, normalize_turn,
        rotate_vector,
    },
};
use thrum_dynamics3d::{
    Aim, Body, BodyEntry, BodyKind, BodyShape, BodyStep, Contacts, FixedLevel, Frame, Joined,
    Joint, JointBreak, JointEntry, JointError, JointId, JointKind, LevelInput, Mass, Motor,
    PieceBuilder, Settings, Spring, StepError, Turn, Vector3,
};

fn n(x: f32) -> N {
    N::literal(x)
}

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(n(x), n(y), n(z))
}

/// Whether a number is this one, or as near it as this.
fn near(x: N, wanted: f32, within: f32) -> bool {
    (x - n(wanted)).abs() < n(within)
}

/// The larger of the two, for a fold.
fn most(a: N, b: N) -> N {
    a.max(b)
}

fn cuboid(x: f32, y: f32, z: f32) -> BodyShape {
    BodyShape::Cuboid {
        half_extents: v(x, y, z) * n(0.5),
    }
}

fn link() -> BodyShape {
    BodyShape::Capsule {
        half_height: n(0.07),
        radius: n(0.03),
    }
}

fn weighing(kilograms: f32, shape: BodyShape, at: Vector3, turn: Turn) -> Body {
    let unit = Mass::from_shape(&shape, N::ONE).expect("a mass").kilograms;
    Body::solid(shape, n(kilograms) / unit, at, turn).expect("a body")
}

const DEGREE: f32 = std::f32::consts::PI / 180.0;

/// The turn by so many degrees about an axis.
fn turned(axis: Vector3, degrees: f32) -> Turn {
    let ahead = Vector {
        x: N::ONE,
        y: N::ZERO,
    };
    let half = rotate_vector(normalize_turn(n(degrees) / n(720.0)), ahead);
    let axis = axis * half.y;
    Turn::new(half.x, axis.x, axis.y, axis.z).expect("a turn")
}

/// Takes X to up.
fn up() -> Turn {
    turned(v(0.0, 0.0, 1.0), 90.0)
}

/// Takes X to the side, along Z.
fn aside() -> Turn {
    turned(v(0.0, 1.0, 0.0), -90.0)
}

struct World {
    bodies: Vec<BodyEntry>,
    joints: Vec<JointEntry>,
    contacts: Contacts,
    step: BodyStep,
    settings: Settings,
    level: Option<FixedLevel>,
    tick: u64,
    /// The widest that any joint has opened, in metres.
    opened: N,
    breaks: Vec<JointBreak>,
}

impl World {
    fn new() -> Self {
        Self {
            bodies: Vec::new(),
            joints: Vec::new(),
            contacts: Contacts::new(),
            step: BodyStep::new(),
            settings: Settings::default(),
            level: None,
            tick: 0,
            opened: N::ZERO,
            breaks: Vec::new(),
        }
    }

    fn on_a_floor() -> Self {
        let half = [v(50.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 50.0)];
        let floor = PieceBuilder::default().solid_box(0, v(0.0, -0.5, 0.0), half);
        Self {
            level: Some(FixedLevel::assemble(&[floor.expect("floor")])),
            ..Self::new()
        }
    }

    fn add(&mut self, body: Body) -> StableId {
        let id = StableId(self.bodies.len() as u128 + 1);
        self.bodies.push(BodyEntry { id, body });
        id
    }

    fn find(&self, id: StableId) -> Option<&Body> {
        let entry = self.bodies.iter().find(|entry| entry.id == id);
        entry.map(|entry| &entry.body)
    }

    fn body(&self, id: StableId) -> &Body {
        self.find(id).expect("a body")
    }

    fn body_mut(&mut self, id: StableId) -> &mut Body {
        let entry = self.bodies.iter_mut().find(|entry| entry.id == id);
        &mut entry.expect("a body").body
    }

    /// Join two bodies, or a body and the world, at a point of the world as they stand.
    fn join(
        &mut self,
        kind: JointKind,
        a: Option<StableId>,
        b: StableId,
        at: Vector3,
        faces: Turn,
    ) -> usize {
        let body = self.body(b);
        let away = body.turn.unrotate(at - body.position);
        let back = Turn {
            x: -body.turn.x,
            y: -body.turn.y,
            z: -body.turn.z,
            ..body.turn
        };
        let frame = Frame {
            at: away,
            turn: faces.then(back),
        };
        let other = a.map(|a| &**self.body(a));
        let meets = Joint::meeting(frame, body, other);
        let slot = u8::try_from(self.joints.iter().filter(|j| j.id.owner == b).count());
        self.joints.push(JointEntry {
            id: JointId {
                owner: b,
                slot: slot.expect("few joints"),
            },
            joint: Joint::new(kind, a, b, [meets, frame]),
        });
        self.joints.len() - 1
    }

    /// Hang a body by a ball with the friction that lets a chain come to rest.
    fn hang(&mut self, a: Option<StableId>, b: StableId, at: Vector3) {
        let hold = self.join(JointKind::Ball, a, b, at, Turn::IDENTITY);
        self.joint(hold).friction = n(0.02);
    }

    fn joint(&mut self, at: usize) -> &mut Joint {
        &mut self.joints[at].joint
    }

    fn load(&self, at: usize) -> N {
        self.joints[at].joint.reading().load
    }

    fn place(&self, at: usize) -> N {
        self.joints[at].joint.reading().place
    }

    /// How far a joint has opened: between its points, or past its length.
    fn gap(&self, joint: &Joint) -> N {
        let point = |body: Option<&Body>, frame: Frame| {
            body.map_or(frame.at, |body| body.position + body.turn.rotate(frame.at))
        };
        let Some(b) = self.find(joint.b) else {
            return N::ZERO;
        };
        let a = joint.a.and_then(|a| self.find(a));
        let apart = point(Some(b), joint.frames[1]) - point(a, joint.frames[0]);
        match joint.kind {
            _ if joint.is_broken() => N::ZERO,
            JointKind::Tether { length } => (apart.length() - length).max(N::ZERO),
            JointKind::Slide => {
                let faces = joint.frames[0].turn;
                let faces = a.map_or(faces, |a| faces.then(a.turn));
                let along = faces.rotate(Vector3::AXES[0]);
                (apart - along * apart.dot(along)).length()
            }
            _ => apart.length(),
        }
    }

    fn step(&mut self) {
        let level = self.level.as_ref().map(|level| LevelInput {
            level,
            layers: u64::MAX,
            friction: n(0.6),
            restitution: N::ZERO,
            piece_ids: None,
            materials: None,
        });
        let world = Joined {
            bodies: &mut self.bodies,
            joints: &mut self.joints,
            cars: &mut [],
        };
        let mut events = Vec::new();
        self.step
            .step_joined(
                self.tick,
                &self.settings,
                world,
                level,
                &mut self.contacts,
                &mut events,
            )
            .expect("a step");
        self.breaks.extend_from_slice(self.step.breaks());
        self.tick += 1;
        let gaps = self.joints.iter().map(|entry| self.gap(&entry.joint));
        self.opened = gaps.fold(self.opened, most);
    }

    /// Step until every body sleeps, for at most so many ticks, and say when they did.
    fn settle(&mut self, ticks: u32) -> Option<u32> {
        (1..=ticks).find(|_| {
            self.step();
            self.asleep()
        })
    }

    fn asleep(&self) -> bool {
        self.bodies
            .iter()
            .filter(|entry| entry.body.kind() == BodyKind::Dynamic)
            .all(|entry| entry.body.is_asleep())
    }

    fn save(&self) -> Vec<u8> {
        let mut bytes = StateBytes::new(1 << 20);
        bytes.record(|digest| {
            for entry in &self.bodies {
                entry.body.encode(digest);
            }
            for entry in &self.joints {
                entry.joint.encode(digest);
            }
            self.contacts.encode(digest);
        });
        bytes.into_bytes().expect("a save")
    }

    /// Another world with this one's bodies, joints and contacts as they were saved.
    fn restored(&self, save: &[u8]) -> Self {
        let mut reader = StateReader::new(save, 1 << 20).expect("a reader");
        let mut world = if self.level.is_some() {
            Self::on_a_floor()
        } else {
            Self::new()
        };
        for entry in &self.bodies {
            let body = Body::decode(&mut reader).expect("a body");
            world.bodies.push(BodyEntry { id: entry.id, body });
        }
        for entry in &self.joints {
            let joint = Joint::decode(&mut reader).expect("a joint");
            world.joints.push(JointEntry {
                id: entry.id,
                joint,
            });
        }
        world.contacts = Contacts::decode(&mut reader).expect("contacts");
        world
    }
}

const WEIGHS: f32 = 9.81;

/// Thirty links in a level row from a fixed point, with a load on the end.
fn chain(load: f32, side: f32) -> World {
    let mut world = World::new();
    let level = turned(v(0.0, 0.0, 1.0), -90.0);
    let mut last = None;
    for at in 0..30 {
        let from = v(0.0, 10.0, 0.0) + v(0.2, 0.0, 0.0) * N::from_i32(at);
        let next = world.add(weighing(1.0, link(), from + v(0.1, 0.0, 0.0), level));
        world.hang(last, next, from);
        last = Some(next);
    }
    let middle = v(6.0, 10.0, 0.0) + v(side, 0.0, 0.0) * n(0.5);
    let body = world.add(weighing(
        load,
        cuboid(side, side, side),
        middle,
        Turn::IDENTITY,
    ));
    world.hang(last, body, v(6.0, 10.0, 0.0));
    world
}

#[test]
fn a_chain_of_light_links_holds_a_great_load() {
    for load in [100.0_f32, 1_000.0, 50_000.0] {
        let mut world = chain(load, 1.0);
        for _ in 0..600 {
            world.step();
        }
        assert!(
            world.opened < n(0.0015),
            "{load} kg: opened by {:?} m",
            world.opened
        );
        // Air that would stop a parachute, so that the load soon hangs straight down.
        for entry in &mut world.bodies {
            entry.body.linear_damping = n(1.0);
            entry.body.angular_damping = n(1.0);
        }
        for _ in 0..900 {
            world.step();
        }
        let hangs = (load + 30.0) * WEIGHS;
        let top = world.load(0);
        assert!(near(top, hangs, hangs * 0.01), "{top:?} N of {hangs}");
    }
}

#[test]
fn a_crushed_chain_comes_together_again() {
    // Fifty tonnes swing back up over their own chain, which falls slack and snaps taut again. No
    // link of a kilogram holds them off.
    for side in [3.64, 3.68] {
        let mut world = chain(50_000.0, side);
        let mut fastest = N::ZERO;
        for _ in 0..900 {
            world.step();
            let speeds = world.bodies.iter().map(|entry| entry.body.linear.length());
            fastest = speeds.fold(fastest, most);
        }
        assert!(world.opened < n(0.5), "opened by {:?} m", world.opened);
        assert!(fastest < n(60.0), "thrown at {fastest:?} m/s");
        world.opened = N::ZERO;
        world.step();
        assert!(
            world.opened < n(0.002),
            "still open by {:?} m after it",
            world.opened
        );
    }
}

/// A door of 25 kg and a metre wide, hung by its left edge at the heights of its hinges.
fn door(heights: &[f32]) -> (World, StableId) {
    let mut world = World::new();
    let shape = cuboid(1.0, 2.0, 0.05);
    let door = world.add(weighing(25.0, shape, v(0.0, 1.02, 0.0), Turn::IDENTITY));
    for &y in heights {
        let hinge = world.join(JointKind::Hinge, None, door, v(-0.5, y, 0.0), up());
        world.joint(hinge).friction = n(0.002);
    }
    (world, door)
}

/// Stand the door open, still.
fn open(world: &mut World, door: StableId, degrees: f32) {
    let turn = turned(v(0.0, 1.0, 0.0), degrees);
    let body = world.body_mut(door);
    body.turn = turn;
    body.position = v(-0.5, 1.02, 0.0) + turn.rotate(v(0.5, 0.0, 0.0));
}

fn swings(hertz: f32, ratio: f32) -> Spring {
    Spring {
        rest: N::ZERO,
        hertz: n(hertz),
        ratio: n(ratio),
    }
}

#[test]
fn a_sprung_door_shuts_and_sleeps() {
    let (mut world, door) = door(&[1.02]);
    world.joint(0).spring = Some(swings(0.5, 1.0));
    open(&mut world, door, 60.0);
    let mut last = n(60.0);
    while !world.asleep() {
        world.step();
        let now = world.place(0) / n(DEGREE);
        assert!(
            now < last + n(1.0e-3) && now > n(-0.01),
            "from {last:?} to {now:?}"
        );
        last = now;
        assert!(world.tick < 300, "it is still awake at {now:?} degrees");
    }
    assert!(last < n(0.5), "it stands {last:?} degrees open");
    assert!(world.opened < n(1.0e-4), "opened by {:?} m", world.opened);
}

#[test]
fn a_spring_keeps_its_own_time_whatever_it_moves() {
    for heavy in [1.0_f32, 100.0] {
        let (mut world, door) = door(&[1.02]);
        world.joint(0).friction = N::ZERO;
        world.joint(0).spring = Some(swings(1.0, 0.0));
        let body = world.body(door).clone();
        let heavier = weighing(25.0 * heavy, body.shape().clone(), body.position, body.turn);
        *world.body_mut(door) = heavier;
        open(&mut world, door, 30.0);
        let mut crossings = Vec::new();
        let mut was = N::ONE;
        for tick in 0..240 {
            world.step();
            let now = world.place(0);
            if (now < N::ZERO) != (was < N::ZERO) {
                crossings.push(tick);
            }
            was = now;
        }
        let half: Vec<_> = crossings.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(half.len() > 4, "it swings on, {crossings:?}");
        assert!(half.iter().all(|half| (29..=31).contains(half)), "{half:?}");
    }
}

#[test]
fn two_hinges_share_the_weight_of_a_door() {
    let (mut world, door) = door(&[1.82, 0.22]);
    world.joint(0).spring = Some(swings(0.5, 1.0));
    world.body_mut(door).angular = v(0.0, 1.0, 0.0);
    world.body_mut(door).linear = v(0.0, 0.0, -0.5);
    let mut widest = N::ZERO;
    for _ in 0..3600 {
        world.step();
        widest = widest.max(world.place(0) / n(DEGREE));
        let most = world.load(0).max(world.load(1));
        assert!(most < n(300.0), "{most:?} N at tick {}", world.tick);
    }
    // Each takes half the weight, and the two hold the middle of the door out between them.
    let (up, across) = (25.0 * WEIGHS / 2.0, 25.0 * WEIGHS * 0.5 / 1.6);
    let by_hand = n(up * up + across * across).sqrt();
    for hinge in [0, 1] {
        let load = world.load(hinge);
        assert!((load - by_hand).abs() < N::ONE, "{load:?} N of {by_hand:?}");
    }
    assert!(widest > n(3.0) && near(world.place(0), 0.0, 0.5 * DEGREE));
}

#[test]
fn a_door_is_held_as_if_nothing_else_were_joined() {
    let pushed = || {
        let (mut world, door) = door(&[1.82, 0.22]);
        world.body_mut(door).angular = v(0.0, 1.0, 0.0);
        world.body_mut(door).linear = v(0.0, 0.0, -0.5);
        world
    };
    let mut alone = pushed();
    // Beside it stand a heavy gate that turns on two hinges of its own, and an arm whose motors
    // have too little.
    let mut beside = pushed();
    let gate = weighing(
        400.0,
        cuboid(1.0, 2.0, 0.05),
        v(20.0, 1.02, 0.0),
        Turn::IDENTITY,
    );
    let gate = beside.add(gate);
    for y in [1.82, 0.22] {
        let hinge = beside.join(JointKind::Hinge, None, gate, v(19.5, y, 0.0), up());
        beside.joint(hinge).friction = n(0.002);
    }
    beside.body_mut(gate).angular = v(0.0, 1.0, 0.0);
    beside.body_mut(gate).linear = v(0.0, 0.0, -0.5);
    let bar = weighing(
        500.0,
        cuboid(2.0, 0.2, 0.2),
        v(41.0, 0.0, 0.0),
        Turn::IDENTITY,
    );
    let bar = beside.add(bar);
    let held = beside.join(JointKind::Hinge, None, bar, v(40.0, 0.0, 0.0), aside());
    beside.joint(held).motor = Some(Motor {
        most: n(1_000.0),
        aim: Some(Aim::Speed(N::ZERO)),
    });
    for tick in 0..1200 {
        alone.step();
        beside.step();
        let same = alone.bodies[0] == beside.bodies[0] && alone.joints[..] == beside.joints[..2];
        assert!(same, "the door moves otherwise at tick {tick}");
    }
    let gate = [beside.load(2), beside.load(3)];
    for (load, heavy) in [([beside.load(0), beside.load(1)], 1.0), (gate, 16.0)] {
        for load in load {
            assert!(near(load, 144.4 * heavy, heavy), "{load:?} N");
        }
    }
}

#[test]
fn crates_on_a_hinged_platform_come_to_rest() {
    let mut world = World::new();
    let deck = weighing(
        200.0,
        cuboid(4.0, 0.2, 4.0),
        v(2.0, 0.0, 0.0),
        Turn::IDENTITY,
    );
    let deck = world.add(deck);
    let hinge = world.join(JointKind::Hinge, None, deck, Vector3::ZERO, aside());
    world.joint(hinge).stops = Some([N::ZERO, n(1.0)]);
    world.joint(hinge).friction = n(0.002);
    for at in 0..10_u8 {
        let place = v(2.5, 0.6 + f32::from(at), 0.0);
        world.add(weighing(
            1000.0,
            cuboid(1.0, 1.0, 1.0),
            place,
            Turn::IDENTITY,
        ));
    }
    let slept = world.settle(180);
    assert!(slept.is_some(), "still awake after three seconds");
    assert!(world.opened < n(1.0e-4), "opened by {:?} m", world.opened);
    assert!(near(world.place(0), 0.0, 1.0e-3), "it leans");
}

/// An arm of so many links of a metre and 50 kg, each with a motor that stands still, and half a
/// tonne at its end. Returns the load.
fn arm(count: i32, most: f32) -> (World, StableId) {
    let mut world = World::new();
    let mut last = None;
    for at in 0..count {
        let from = v(1.0, 0.0, 0.0) * N::from_i32(at);
        let middle = from + v(0.5, 0.0, 0.0);
        let next = world.add(weighing(
            50.0,
            cuboid(1.0, 0.2, 0.2),
            middle,
            Turn::IDENTITY,
        ));
        let hinge = world.join(JointKind::Hinge, last, next, from, aside());
        world.joint(hinge).motor = Some(Motor {
            most: n(most),
            aim: Some(Aim::Speed(N::ZERO)),
        });
        last = Some(next);
    }
    let end = v(1.0, 0.0, 0.0) * N::from_i32(count);
    let load = weighing(
        500.0,
        cuboid(0.5, 0.5, 0.5),
        end + v(0.25, 0.0, 0.0),
        Turn::IDENTITY,
    );
    let load = world.add(load);
    world.join(JointKind::Weld, last, load, end, Turn::IDENTITY);
    (world, load)
}

#[test]
fn motors_in_a_row_hold_without_a_sag() {
    let (mut world, load) = arm(4, 40_000.0);
    assert!(world.settle(120).is_some(), "still awake after two seconds");
    let height = world.body(load).position.y;
    assert!(near(height, 0.0, 1.0e-3), "the load sags to {height:?} m");
    let by_hand = WEIGHS * (200.0 * 2.0 + 500.0 * 4.25);
    let gives = world.joint(0).reading().drive.abs();
    assert!(
        near(gives, by_hand, by_hand * 0.01),
        "{gives:?} N m of {by_hand}"
    );
}

#[test]
fn a_motor_with_too_little_gives_all_it_has() {
    let (mut world, load) = arm(2, 3_000.0);
    for _ in 0..30 {
        world.step();
        let gives = world.joint(0).reading().drive.abs();
        assert!(gives < n(3_001.0), "{gives:?} N m");
    }
    assert!(world.body(load).position.y < n(-0.5), "it does not fall");
    assert!(world.opened < n(1.0e-3), "opened by {:?} m", world.opened);
}

#[test]
fn a_motor_goes_to_a_place_and_stays() {
    let mut world = World::new();
    let deck = weighing(
        2000.0,
        cuboid(6.0, 0.3, 4.0),
        v(3.0, 0.0, 0.0),
        Turn::IDENTITY,
    );
    let deck = world.add(deck);
    world.join(JointKind::Hinge, None, deck, Vector3::ZERO, aside());
    let up = 80.0 * DEGREE;
    let raise = |world: &mut World, at: f32| {
        world.joint(0).motor = Some(Motor {
            most: n(90_000.0),
            aim: Some(Aim::Place {
                at: n(at),
                speed: n(0.4),
            }),
        });
    };
    world.joint(0).stops = Some([N::ZERO, n(up)]);
    for goal in [up, 0.3, 0.0] {
        raise(&mut world, goal);
        let mut fastest = N::ZERO;
        for _ in 0..480 {
            world.step();
            fastest = fastest.max(world.joint(0).reading().speed.abs());
        }
        let stands = world.place(0);
        assert!(near(stands, goal, 0.002), "{stands:?} of {goal}");
        assert!(near(fastest, 0.4, 0.01), "{fastest:?} a second");
        assert!(world.asleep(), "awake at {goal}");
    }
}

#[test]
fn a_slow_motor_does_not_fall_asleep_at_its_work() {
    let (mut world, _) = door(&[1.02]);
    let speed = 0.004;
    world.joint(0).motor = Some(Motor {
        most: n(100.0),
        aim: Some(Aim::Speed(n(speed))),
    });
    for _ in 0..600 {
        world.step();
    }
    let turned = world.place(0);
    assert!(near(turned, speed * 10.0, 0.001), "turned {turned:?}");
}

#[test]
fn a_slide_moves_along_its_axis_alone() {
    let mut world = World::on_a_floor();
    let lift = world.add(weighing(
        100.0,
        cuboid(2.0, 0.2, 2.0),
        v(0.0, 1.0, 0.0),
        Turn::IDENTITY,
    ));
    world.join(JointKind::Slide, None, lift, v(0.0, 1.0, 0.0), up());
    world.joint(0).stops = Some([N::ZERO, n(3.0)]);
    world.joint(0).friction = n(0.002);
    world.joint(0).motor = Some(Motor {
        most: n(20_000.0),
        aim: Some(Aim::Speed(n(1.5))),
    });
    // The load stands at the edge.
    let crate_shape = cuboid(0.5, 0.5, 0.5);
    let load = world.add(weighing(
        200.0,
        crate_shape,
        v(0.7, 1.35, 0.0),
        Turn::IDENTITY,
    ));
    for _ in 0..240 {
        world.step();
    }
    assert!(near(world.place(0), 3.0, 0.002), "{:?}", world.place(0));
    assert!(world.opened < n(1.0e-3), "opened by {:?} m", world.opened);
    assert!(near(world.body(load).position.y, 4.35, 0.01));
    let lifted = world.body(lift);
    assert!(lifted.turn.w > n(0.999_999), "it leans: {:?}", lifted.turn);
}

#[test]
fn a_ball_leans_and_twists_as_far_as_it_may() {
    let mut world = World::new();
    let body = weighing(2.0, cuboid(0.2, 1.0, 0.2), v(0.0, 5.0, 0.0), Turn::IDENTITY);
    let body = world.add(body);
    world.join(JointKind::Ball, None, body, v(0.0, 4.5, 0.0), up());
    let (lean, twist) = (0.6_f32, 0.3_f32);
    world.joint(0).lean = Some(n(lean));
    world.joint(0).stops = Some([n(-twist), n(twist)]);
    world.joint(0).friction = n(0.02);
    // It stands on its point, and falls over and spins.
    world.body_mut(body).angular = v(1.0, 6.0, 2.0);
    let (mut least_up, mut most_twist) = (N::ONE, N::ZERO);
    for _ in 0..600 {
        world.step();
        let up = world.body(body).turn.rotate(v(0.0, 1.0, 0.0));
        least_up = least_up.min(up.y);
        most_twist = most_twist.max(world.place(0).abs());
    }
    // The cosines of 0.62 and of 0.6.
    assert!((n(0.8139)..n(0.8254)).contains(&least_up), "{least_up:?}");
    let farthest = n(twist)..n(twist + 0.05);
    assert!(farthest.contains(&most_twist), "{most_twist:?}");
    assert!(world.asleep(), "it does not rest on its stop");
}

/// A drawbridge of two tonnes, hinged at one end, that two tethers hold at the other.
fn drawbridge() -> (World, StableId) {
    let mut world = World::new();
    let deck = weighing(
        2000.0,
        cuboid(6.0, 0.3, 4.0),
        v(3.0, 0.0, 0.0),
        Turn::IDENTITY,
    );
    let deck = world.add(deck);
    world.join(JointKind::Hinge, None, deck, Vector3::ZERO, aside());
    for z in [-1.8, 1.8] {
        let kind = JointKind::Tether { length: n(7.3) };
        let line = world.join(kind, None, deck, v(6.0, 0.0, z), Turn::IDENTITY);
        world.joint(line).frames[0].at = v(0.0, 4.0, z);
    }
    (world, deck)
}

#[test]
fn a_bridge_hangs_on_two_tethers_and_sleeps() {
    let (mut world, deck) = drawbridge();
    assert!(world.settle(120).is_some(), "still awake after two seconds");
    let (left, right) = (world.load(1), world.load(2));
    assert!(
        (left - right).abs() < left * n(0.01),
        "{left:?} and {right:?} N"
    );
    assert!(world.opened < n(0.005), "over by {:?} m", world.opened);
    // Drawn in, they lift it, and it wakes for that.
    for line in [1, 2] {
        world.joint(line).kind = JointKind::Tether { length: n(6.5) };
    }
    for _ in 0..240 {
        world.step();
    }
    assert!(world.body(deck).position.y > n(0.5), "it does not rise");
    world.opened = N::ZERO;
    world.step();
    assert!(world.opened < n(0.001), "over by {:?} m", world.opened);
}

#[test]
fn a_winch_lets_its_load_down_without_a_jerk() {
    let mut world = World::new();
    let shape = cuboid(1.0, 1.0, 1.0);
    let load = world.add(weighing(500.0, shape, v(0.0, 6.0, 0.0), Turn::IDENTITY));
    let kind = JointKind::Tether { length: n(2.0) };
    world.join(kind, None, load, v(0.0, 6.5, 0.0), Turn::IDENTITY);
    world.joint(0).frames[0].at = v(0.0, 8.5, 0.0);
    // It speeds up for half a second and then winds half a metre a second.
    let (mut length, hangs) = (n(2.0), 500.0 * WEIGHS);
    for (way, ticks) in [(1.0, 300), (0.0, 60), (-1.0, 300)] {
        let mut speed = 0.0_f32;
        for tick in 0..ticks {
            speed = if tick < 30 {
                speed + way / 60.0
            } else {
                way / 2.0
            };
            length = length + n(speed / 60.0);
            world.joint(0).kind = JointKind::Tether { length };
            world.step();
            let pull = world.load(0);
            assert!(
                pull > n(hangs * 0.8) && pull < n(hangs * 1.2) || tick < 2,
                "{pull:?} N at tick {tick} of {way}"
            );
        }
    }
    assert!(world.opened < n(1.0e-3), "over by {:?} m", world.opened);
}

/// A jib of 900 kg that its motor holds still, and a hook of 80 kg on its line. Returns the line.
fn crane() -> (World, usize) {
    let mut world = World::new();
    let shape = cuboid(10.0, 0.4, 0.4);
    let jib = world.add(weighing(900.0, shape, v(0.0, 8.0, 0.0), Turn::IDENTITY));
    let turning = world.join(JointKind::Hinge, None, jib, v(-4.0, 8.0, 0.0), up());
    world.joint(turning).motor = Some(Motor {
        most: n(20_000.0),
        aim: Some(Aim::Speed(N::ZERO)),
    });
    let ball = BodyShape::Sphere { radius: n(0.25) };
    let hook = world.add(weighing(80.0, ball, v(5.0, 3.75, 0.0), Turn::IDENTITY));
    let kind = JointKind::Tether { length: n(4.0) };
    let line = world.join(kind, Some(jib), hook, v(5.0, 4.0, 0.0), Turn::IDENTITY);
    world.joint(line).frames[0].at = v(5.0, 0.0, 0.0);
    world.joint(line).friction = n(0.01);
    (world, line)
}

/// Wind a line by so much in each of so many ticks.
fn winch(world: &mut World, line: usize, by: f32, ticks: u32) {
    for _ in 0..ticks {
        let length = world.joint(line).kind;
        let JointKind::Tether { length } = length else {
            panic!("a line")
        };
        world.joint(line).kind = JointKind::Tether {
            length: length + n(by),
        };
        world.step();
    }
}

#[test]
fn a_hook_sleeps_wherever_the_winch_leaves_it() {
    // Out or in at a metre a second, or drawn in faster than a line closes.
    for by in [1.0 / 60.0, -1.0 / 60.0, -0.5] {
        for ticks in (1..60).step_by(if by < -0.1 { 60 } else { 1 }) {
            let (mut world, line) = crane();
            winch(&mut world, line, by, ticks);
            let slept = world.settle(300);
            assert!(slept.is_some(), "awake after {ticks} ticks of {by} m");
        }
    }
}

#[test]
fn a_slow_winch_does_not_let_its_load_sleep() {
    let (mut world, line) = crane();
    let hook = world.joints[line].id.owner;
    let was = world.body(hook).position.y;
    for tick in 0..300 {
        winch(&mut world, line, 0.002 / 60.0, 1);
        assert!(!world.body(hook).is_asleep(), "asleep at tick {tick}");
    }
    let sank = was - world.body(hook).position.y;
    assert!(near(sank, 0.01, 0.001), "it sank {sank:?} m");
}

#[test]
fn a_table_welded_twice_over_stands_still() {
    let mut world = World::on_a_floor();
    let board = |y: f32, kilograms: f32| {
        weighing(
            kilograms,
            cuboid(2.0, 0.05, 1.0),
            v(0.0, y, 0.0),
            Turn::IDENTITY,
        )
    };
    let (top, shelf) = (world.add(board(1.0, 20.0)), world.add(board(0.3, 5.0)));
    for (x, z) in [(-0.9, -0.4), (-0.9, 0.4), (0.9, -0.4), (0.9, 0.4)] {
        let shape = cuboid(0.08, 0.97, 0.08);
        let leg = world.add(weighing(3.0, shape, v(x, 0.487, z), Turn::IDENTITY));
        world.join(
            JointKind::Weld,
            Some(top),
            leg,
            v(x, 0.975, z),
            Turn::IDENTITY,
        );
        world.join(
            JointKind::Weld,
            Some(shelf),
            leg,
            v(x, 0.3, z),
            Turn::IDENTITY,
        );
    }
    let shape = cuboid(0.4, 0.4, 0.4);
    world.add(weighing(50.0, shape, v(0.3, 1.24, 0.0), Turn::IDENTITY));
    assert!(world.settle(120).is_some(), "still awake after two seconds");
    assert!(world.opened < n(1.0e-4), "opened by {:?} m", world.opened);
    let most = (0..8).map(|at| world.load(at)).fold(N::ZERO, most);
    assert!(
        most < n(87.0 * WEIGHS),
        "a weld reads {most:?} N, more than all of it weighs"
    );
}

/// A lamp of 12 kg on a hook of the world.
fn lamp() -> (World, StableId) {
    let mut world = World::new();
    let ball = BodyShape::Sphere { radius: n(0.4) };
    let lamp = world.add(weighing(12.0, ball, v(0.0, 4.0, 0.0), Turn::IDENTITY));
    world.hang(None, lamp, v(0.0, 4.4, 0.0));
    (world, lamp)
}

#[test]
fn a_joint_breaks_past_its_load_and_says_where() {
    let (mut world, lamp) = lamp();
    world.joint(0).breaks_at = Some(n(1_500.0));
    assert!(world.settle(60).is_some());
    let hangs = world.load(0);
    assert!(near(hangs, 12.0 * WEIGHS, 0.5), "{hangs:?} N");
    // A pull of 1,300 N holds, and one of 1,500 more than it weighs does not.
    for (pull, holds) in [(1_300.0, true), (1_500.0, false)] {
        world.body_mut(lamp).apply_force(v(0.0, -pull, 0.0));
        world.step();
        assert_eq!(world.breaks.is_empty(), holds, "pulled by {pull} N");
        assert_eq!(world.joint(0).is_broken(), !holds);
    }
    let broke = world.breaks[0];
    assert_eq!(broke.id, world.joints[0].id);
    assert!((broke.point - v(0.0, 4.4, 0.0)).length() < n(0.01));
    assert!(broke.load > n(1_500.0));
    let was = world.body(lamp).position.y;
    for _ in 0..30 {
        world.step();
    }
    assert!(world.body(lamp).position.y < was - N::ONE, "it hangs on");
    assert_eq!(world.breaks.len(), 1, "it breaks once");
    // Mended, it holds the lamp again where it is.
    let at = world.body(lamp).position;
    world.body_mut(lamp).linear = Vector3::ZERO;
    let frame = world.joint(0).frames[1];
    let meets = Joint::meeting(frame, world.body(lamp), None);
    world.joint(0).frames[0] = meets;
    world.joint(0).mend();
    for _ in 0..240 {
        world.step();
    }
    let fell = at.y - world.body(lamp).position.y;
    assert!(fell < n(0.01), "it fell {fell:?} m on");
}

#[test]
fn a_joint_that_bears_too_much_breaks_by_turning() {
    let (mut world, _) = arm(1, 40_000.0);
    world.joint(1).breaks_at_torque = Some(n(1_000.0));
    world.step();
    // The load hangs a quarter of a metre out: 1,226 newton metres.
    assert_eq!(world.breaks.len(), 1);
    let torque = world.breaks[0].torque;
    assert!(near(torque, 1_226.0, 20.0), "{torque:?} N m");
}

#[test]
fn a_joint_breaks_when_either_of_its_bodies_goes() {
    for gone in [0, 1] {
        for sleeps in [false, true] {
            let (mut world, lamp) = lamp();
            let shade = BodyShape::Sphere { radius: n(0.1) };
            let shade = world.add(weighing(1.0, shade, v(0.0, 3.4, 0.0), Turn::IDENTITY));
            world.hang(Some(lamp), shade, v(0.0, 3.5, 0.0));
            if sleeps {
                assert!(world.settle(120).is_some());
            } else {
                world.step();
            }
            let left = world.bodies.remove(1 - gone).id;
            world.bodies.retain(|entry| entry.id != left);
            let _ = world.bodies.len();
            world.step();
            assert_eq!(world.breaks.len(), if left == lamp { 2 } else { 1 });
            assert!(world.joints[1].joint.is_broken());
        }
    }
}

#[test]
fn what_a_joint_holds_wakes_when_the_joint_changes() {
    type Change = fn(&mut World);
    let changes: [(&str, Change); 5] = [
        ("gone", |world| {
            world.joints.clear();
        }),
        ("longer", |world| {
            world.joints[0].joint.frames[0].at.y = n(4.6);
        }),
        ("another in its place", |world| {
            world.joints[0].id.slot = 9;
        }),
        ("a motor", |world| {
            world.joints[0].joint.lean = Some(n(0.1));
        }),
        ("broken", |world| world.joints[0].joint.break_apart()),
    ];
    for (name, change) in changes {
        let (mut world, lamp) = lamp();
        assert!(world.settle(60).is_some());
        world.step();
        assert!(world.asleep() && world.step.stats().woke == 0);
        change(&mut world);
        world.step();
        assert!(!world.body(lamp).is_asleep(), "{name} does not wake it");
    }
    // A joint put between two sleepers wakes both.
    let mut world = World::on_a_floor();
    let shape = cuboid(1.0, 1.0, 1.0);
    let [a, b] = [0.0, 3.0].map(|x| {
        world.add(weighing(
            10.0,
            shape.clone(),
            v(x, 0.5, 0.0),
            Turn::IDENTITY,
        ))
    });
    assert!(world.settle(60).is_some());
    let line = JointKind::Tether { length: n(2.0) };
    let line = world.join(line, Some(a), b, v(3.0, 0.5, 0.0), Turn::IDENTITY);
    world.joint(line).frames[0].at = Vector3::ZERO;
    world.step();
    assert!(!world.body(a).is_asleep() && !world.body(b).is_asleep());
    // Then they are one group: they wake and sleep together.
    assert!(world.settle(240).is_some());
    let apart = (world.body(a).position - world.body(b).position).length();
    assert!(apart < n(2.01), "{apart:?} m apart");
    world.body_mut(a).apply_impulse(v(0.0, 0.1, 0.0));
    world.step();
    assert!(!world.body(b).is_asleep(), "it sleeps on");
}

#[test]
fn a_joint_holds_on_to_what_does_not_give_way() {
    let turn = turned(v(0.3, 1.0, -0.2), 50.0);
    let post = cuboid(0.2, 2.0, 0.2);
    let at = v(1.0, 3.0, 2.0);
    let posts = [
        Body::fixed(post.clone(), at, turn).expect("a post"),
        Body::kinematic(post, at, turn).expect("a post"),
    ];
    for post in posts {
        let moves = post.kind() == BodyKind::Kinematic;
        let mut world = World::new();
        let post = world.add(post);
        let ball = BodyShape::Sphere { radius: n(0.2) };
        // It overlaps the post, which it does not meet.
        let ball = world.add(weighing(3.0, ball, v(1.2, 3.2, 2.0), turn));
        world.hang(Some(post), ball, v(1.1, 3.4, 2.1));
        for _ in 0..240 {
            world.step();
        }
        assert!(world.opened < n(1.0e-4), "opened by {:?} m", world.opened);
        if moves {
            world.body_mut(post).linear = v(1.0, 0.5, 0.0);
            world.body_mut(post).angular = v(0.0, 2.0, 0.0);
            for _ in 0..240 {
                world.step();
            }
            assert!(world.opened < n(0.005), "opened by {:?} m", world.opened);
            assert!(!world.asleep(), "it sleeps while it is carried");
        }
    }
}

#[test]
fn joined_bodies_meet_only_if_the_joint_says_so() {
    for touching in [false, true] {
        let mut world = World::on_a_floor();
        let shape = cuboid(1.0, 1.0, 1.0);
        // Two crates, one a little into the other.
        let under = world.add(weighing(
            10.0,
            shape.clone(),
            v(0.0, 0.5, 0.0),
            Turn::IDENTITY,
        ));
        let over = world.add(weighing(10.0, shape, v(0.0, 1.4, 0.0), Turn::IDENTITY));
        let line = JointKind::Tether { length: n(5.0) };
        let line = world.join(line, Some(under), over, v(0.0, 1.4, 0.0), Turn::IDENTITY);
        world.joint(line).touching = touching;
        for _ in 0..120 {
            world.step();
        }
        let rests = world.body(over).position.y;
        let on = if touching { 1.5 } else { 0.5 };
        assert!(near(rests, on, 0.02), "it rests at {rests:?} m");
    }
}

#[test]
fn a_saved_chain_goes_on_as_it_would_have() {
    let mut world = chain(1_000.0, 1.0);
    for _ in 0..47 {
        world.step();
    }
    let mut again = world.restored(&world.save());
    // Joints given in another order are solved in the same one.
    again.joints.reverse();
    for _ in 0..60 {
        world.step();
        again.step();
    }
    again.joints.reverse();
    assert_eq!(world.save(), again.save());
}

#[test]
fn a_joint_that_cannot_be_is_refused() {
    type Change = fn(&mut Joint);
    let faults: [(JointError, Change); 6] = [
        (JointError::Number, |joint| {
            joint.friction = N::ONE / N::ZERO;
        }),
        (JointError::Itself, |joint| joint.a = Some(joint.b)),
        (JointError::Stops, |joint| {
            joint.stops = Some([N::ONE, N::ZERO]);
        }),
        (JointError::Turn, |joint| {
            joint.stops = Some([N::ZERO, n(6.5)]);
        }),
        (JointError::Below, |joint| joint.breaks_at = Some(-N::ONE)),
        (JointError::Spring, |joint| {
            joint.spring = Some(swings(0.0, 1.0));
        }),
    ];
    for (fault, change) in faults {
        let (mut world, _) = lamp();
        change(world.joint(0));
        assert_eq!(world.joint(0).check(), Err(fault));
        let was = world.save();
        let refused = world.step.step_joined(
            0,
            &world.settings,
            Joined {
                bodies: &mut world.bodies,
                joints: &mut world.joints,
                cars: &mut [],
            },
            None,
            &mut world.contacts,
            &mut Vec::new(),
        );
        assert_eq!(refused, Err(StepError::Joint(world.joints[0].id)));
        assert!(world.save() == was, "{fault} changed the world");
    }
}
