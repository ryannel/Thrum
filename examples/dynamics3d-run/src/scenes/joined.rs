//! Worlds of joined bodies: doors, chains, a crane and a bridge.

use std::f32::consts::FRAC_1_SQRT_2;

use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Aim, BodyShape, FixedLevel, Frame, Joint, JointEntry, JointId, JointKind, Motor, PieceBuilder,
    Spring, Turn, Vector3,
};

use super::{Scene, World, cuboid, n, weighing};
use crate::v;

/// A door on a sprung hinge that is pushed open, one on two hinges, ten crates on a hinged
/// platform and a lamp that is torn off and hung again.
pub(super) const DOOR: Scene = Scene {
    name: "door",
    level: floor,
    materials: &[],
    build: door_build,
    act: door_act,
    holds: |world| hold(world, 0.004),
    saves: [40, 203, 321],
};

/// Eight chains of thirty links with a tonne on each, let go level.
pub(super) const CHAINS: Scene = Scene {
    name: "chains",
    level: floor,
    materials: &[],
    build: chains_build,
    act: |_, _| {},
    holds: |world| hold(world, 0.004),
    saves: [2, 107, 301],
};

/// A crane that turns and winds with a crate on its hook, a drawbridge at work, a deck on two
/// tethers, a lift, an arm of four motors and a table welded twice over.
pub(super) const CRANE: Scene = Scene {
    name: "crane",
    level: floor,
    materials: &[],
    build: crane_build,
    act: crane_act,
    holds: |world| hold(world, 0.004),
    saves: [45, 213, 420],
};

fn floor() -> FixedLevel {
    let half = [v(60.0, 0.0, 0.0), v(0.0, 0.5, 0.0), v(0.0, 0.0, 60.0)];
    let floor = PieceBuilder::default().solid_box(0, v(0.0, -0.5, 0.0), half);
    FixedLevel::assemble(&[floor.expect("floor")])
}

/// Takes X to up.
const UP: Turn = Turn {
    w: N::literal(FRAC_1_SQRT_2),
    x: N::ZERO,
    y: N::ZERO,
    z: N::literal(FRAC_1_SQRT_2),
};
/// Takes X to the side, along Z.
const ASIDE: Turn = Turn {
    w: N::literal(FRAC_1_SQRT_2),
    x: N::ZERO,
    y: N::literal(-FRAC_1_SQRT_2),
    z: N::ZERO,
};
/// Lays what stands along Y along X.
const LEVEL: Turn = Turn {
    w: N::literal(FRAC_1_SQRT_2),
    x: N::ZERO,
    y: N::ZERO,
    z: N::literal(-FRAC_1_SQRT_2),
};

/// Put a body in and return its place.
fn put(world: &mut World, kilograms: f32, shape: BodyShape, at: Vector3) -> usize {
    world.add(weighing(kilograms, shape, at, Turn::IDENTITY));
    world.bodies.len() - 1
}

/// Join two bodies that stand unturned, or one and the world, at a point of the world.
fn join(world: &mut World, kind: JointKind, a: Option<usize>, b: usize, at: Vector3) -> usize {
    facing(world, kind, a, b, at, Turn::IDENTITY)
}

/// The same, with the joint's own X turned.
fn facing(
    world: &mut World,
    kind: JointKind,
    a: Option<usize>,
    b: usize,
    at: Vector3,
    turn: Turn,
) -> usize {
    let on = a.map(|a| &world.bodies[a]);
    let body = &world.bodies[b];
    let back = Turn {
        x: -body.body.turn.x,
        y: -body.body.turn.y,
        z: -body.body.turn.z,
        ..body.body.turn
    };
    let frame = Frame {
        at: body.body.turn.unrotate(at - body.body.position),
        turn: turn.then(back),
    };
    let meets = Joint::meeting(frame, &body.body, on.map(|on| &*on.body));
    let mut joint = Joint::new(kind, on.map(|on| on.id), body.id, [meets, frame]);
    joint.friction = match kind {
        JointKind::Ball => n(0.02),
        JointKind::Hinge | JointKind::Slide => n(0.002),
        _ => N::ZERO,
    };
    let slot = world
        .joints
        .iter()
        .filter(|j| j.id.owner == body.id)
        .count();
    let id = JointId {
        owner: body.id,
        slot: u8::try_from(slot).expect("few joints"),
    };
    world.joints.push(JointEntry { id, joint });
    world.joints.len() - 1
}

fn joint(world: &mut World, at: usize) -> &mut Joint {
    &mut world.joints[at].joint
}

/// Whether no joint that holds has opened farther than this.
fn hold(world: &World, most: f32) -> bool {
    let point = |id: Option<StableId>, frame: Frame| {
        let entry = id.and_then(|id| world.bodies.iter().find(|entry| entry.id == id));
        entry.map_or(frame.at, |entry| {
            entry.body.position + entry.body.turn.rotate(frame.at)
        })
    };
    world.joints.iter().all(|entry| {
        let joint = &entry.joint;
        let apart = point(Some(joint.b), joint.frames[1]) - point(joint.a, joint.frames[0]);
        match joint.kind {
            _ if joint.is_broken() => true,
            JointKind::Slide => true,
            JointKind::Tether { length } => apart.length() < length + n(most),
            _ => apart.length() < n(most),
        }
    })
}

fn door_build(world: &mut World) {
    let shape = || cuboid(1.0, 2.0, 0.05);
    let first = put(world, 25.0, shape(), v(0.0, 1.02, 0.0));
    let hinge = facing(world, JointKind::Hinge, None, first, v(-0.5, 1.02, 0.0), UP);
    joint(world, hinge).stops = Some([n(-1.75), n(1.75)]);
    joint(world, hinge).spring = Some(Spring {
        rest: N::ZERO,
        hertz: n(0.5),
        ratio: N::ONE,
    });
    let second = put(world, 25.0, shape(), v(3.0, 1.02, 0.0));
    for y in [1.82, 0.22] {
        facing(world, JointKind::Hinge, None, second, v(2.5, y, 0.0), UP);
    }
    let deck = put(world, 200.0, cuboid(4.0, 0.2, 4.0), v(-6.0, 1.0, 0.0));
    let hinge = facing(
        world,
        JointKind::Hinge,
        None,
        deck,
        v(-8.0, 1.0, 0.0),
        ASIDE,
    );
    joint(world, hinge).stops = Some([N::ZERO, N::ONE]);
    for at in 0..10_u8 {
        let place = v(-5.5, 1.6 + f32::from(at), 0.0);
        put(world, 1000.0, cuboid(1.0, 1.0, 1.0), place);
    }
    let ball = BodyShape::Sphere { radius: n(0.4) };
    let lamp = put(world, 12.0, ball, v(6.0, 4.0, 0.0));
    let hook = join(world, JointKind::Ball, None, lamp, v(6.0, 4.4, 0.0));
    joint(world, hook).breaks_at = Some(n(1500.0));
}

fn door_act(tick: u32, world: &mut World) {
    // Both doors stand first, before the deck and its crates and the lamp.
    let lamp = world.bodies.len() - 1;
    let hook = world.joints.len() - 1;
    match tick {
        30 | 330 => {
            for door in [0, 1] {
                let door = world.body(door);
                door.angular = v(0.0, 3.0, 0.0);
                door.linear = v(0.0, 0.0, -1.5);
                door.wake();
            }
        }
        200 => {
            world.body(lamp).linear = v(0.0, -6.0, 0.0);
            world.body(lamp).wake();
        }
        320 => {
            let lamp = world.body(lamp);
            lamp.position = v(6.0, 4.0, 1.0);
            lamp.turn = Turn::IDENTITY;
            lamp.linear = v(1.0, 0.0, 0.0);
            lamp.angular = Vector3::ZERO;
            lamp.wake();
            let frame = joint(world, hook).frames[1];
            let meets = Joint::meeting(frame, world.body(world.bodies.len() - 1), None);
            joint(world, hook).frames[0] = meets;
            assert!(joint(world, hook).is_broken(), "the lamp was not torn off");
            joint(world, hook).mend();
        }
        _ => {}
    }
}

fn chains_build(world: &mut World) {
    for chain in 0..8_u8 {
        let z = 2.0 * f32::from(chain);
        let mut last = None;
        for link in 0..30_u8 {
            let x = 0.2 * f32::from(link);
            let shape = BodyShape::Capsule {
                half_height: n(0.07),
                radius: n(0.03),
            };
            world.add(weighing(1.0, shape, v(x + 0.1, 12.0, z), LEVEL));
            let next = world.bodies.len() - 1;
            join(world, JointKind::Ball, last, next, v(x, 12.0, z));
            last = Some(next);
        }
        let load = put(world, 1000.0, cuboid(1.0, 1.0, 1.0), v(6.5, 12.0, z));
        join(world, JointKind::Ball, last, load, v(6.0, 12.0, z));
    }
}

/// The joints of the crane's scene that are worked.
const JIB: usize = 0;
const LINE: usize = 1;
const BRIDGE: usize = 3;
const LIFT: usize = 4;

fn drive(world: &mut World, at: usize, most: f32, aim: Aim) {
    joint(world, at).motor = Some(Motor {
        most: n(most),
        aim: Some(aim),
    });
}

fn crane_build(world: &mut World) {
    let jib = put(world, 900.0, cuboid(0.4, 0.4, 10.0), v(-10.0, 8.0, 0.0));
    let turning = facing(world, JointKind::Hinge, None, jib, v(-10.0, 8.0, 4.0), UP);
    let hook = BodyShape::Sphere { radius: n(0.25) };
    let hook = put(world, 80.0, hook, v(-10.0, 3.75, -5.0));
    let kind = JointKind::Tether { length: n(4.0) };
    let line = join(world, kind, Some(jib), hook, v(-10.0, 4.0, -5.0));
    joint(world, line).frames[0].at = v(0.0, 0.0, -5.0);
    let load = put(world, 500.0, cuboid(1.0, 1.0, 1.0), v(-10.0, 2.9, -5.0));
    join(
        world,
        JointKind::Weld,
        Some(hook),
        load,
        v(-10.0, 3.45, -5.0),
    );

    let deck = put(world, 2000.0, cuboid(4.0, 0.3, 6.0), v(0.0, 1.0, -3.0));
    let bridge = facing(
        world,
        JointKind::Hinge,
        None,
        deck,
        v(0.0, 1.0, 0.0),
        Turn::IDENTITY,
    );
    joint(world, bridge).stops = Some([N::ZERO, n(1.4)]);

    let floor = put(world, 100.0, cuboid(2.0, 0.2, 2.0), v(6.0, 0.6, 0.0));
    let lift = facing(world, JointKind::Slide, None, floor, v(6.0, 0.6, 0.0), UP);
    joint(world, lift).stops = Some([N::ZERO, n(3.0)]);
    put(world, 200.0, cuboid(0.5, 0.5, 0.5), v(6.5, 0.95, 0.0));
    assert_eq!([turning, line, bridge, lift], [JIB, LINE, BRIDGE, LIFT]);

    let hung = put(world, 2000.0, cuboid(6.0, 0.3, 4.0), v(13.0, 2.0, 0.0));
    facing(
        world,
        JointKind::Hinge,
        None,
        hung,
        v(10.0, 2.0, 0.0),
        ASIDE,
    );
    for z in [-1.8, 1.8] {
        let kind = JointKind::Tether { length: n(7.3) };
        let line = join(world, kind, None, hung, v(16.0, 2.0, z));
        joint(world, line).frames[0].at = v(10.0, 6.0, z);
    }

    let mut last = None;
    for at in 0..4_u8 {
        let x = 10.0 + f32::from(at);
        let next = put(world, 50.0, cuboid(1.0, 0.2, 0.2), v(x + 0.5, 3.0, 8.0));
        let hinge = facing(world, JointKind::Hinge, last, next, v(x, 3.0, 8.0), ASIDE);
        drive(world, hinge, 40_000.0, Aim::Speed(N::ZERO));
        last = Some(next);
    }
    let held = put(world, 500.0, cuboid(0.5, 0.5, 0.5), v(14.25, 3.0, 8.0));
    join(world, JointKind::Weld, last, held, v(14.0, 3.0, 8.0));

    let top = put(world, 20.0, cuboid(2.0, 0.05, 1.0), v(0.0, 1.0, 8.0));
    let shelf = put(world, 5.0, cuboid(2.0, 0.05, 1.0), v(0.0, 0.3, 8.0));
    for (x, z) in [(-0.9, 7.6), (-0.9, 8.4), (0.9, 7.6), (0.9, 8.4)] {
        let leg = put(world, 3.0, cuboid(0.08, 0.97, 0.08), v(x, 0.487, z));
        join(world, JointKind::Weld, Some(top), leg, v(x, 0.975, z));
        join(world, JointKind::Weld, Some(shelf), leg, v(x, 0.3, z));
    }
    put(world, 50.0, cuboid(0.4, 0.4, 0.4), v(0.3, 1.24, 8.0));
}

fn crane_act(tick: u32, world: &mut World) {
    // The jib turns one way and back, and the line is wound in and let out as it does.
    let swing = [0.3, -0.3, 0.0, 0.3][(tick / 150 % 4) as usize];
    drive(world, JIB, 20_000.0, Aim::Speed(n(swing)));
    if let JointKind::Tether { length } = &mut joint(world, LINE).kind {
        let winds = if (tick / 200).is_multiple_of(2) {
            -0.5
        } else {
            0.5
        };
        *length = (*length + n(winds / 60.0)).clamp(n(1.5), n(4.0));
    }
    let raised = (60..330).contains(&tick);
    let place = |at: f32, speed: f32| Aim::Place {
        at: n(at),
        speed: n(speed),
    };
    let (up, high) = if raised { (1.4, 3.0) } else { (0.0, 0.0) };
    drive(world, BRIDGE, 90_000.0, place(up, 0.4));
    drive(world, LIFT, 20_000.0, place(high, 1.0));
}
