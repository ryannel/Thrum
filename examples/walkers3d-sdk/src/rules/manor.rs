//! A house of nine rooms and fourteen doors, and six guards who walk rounds through it all night.

use thrum::prelude::*;

use super::{GROUND, PEOPLE, Shopper, person};

/// How far the middles of two rooms are apart, and how thick a wall is.
const ROOM: Num = num(5.0);
const THICK: Num = num(0.2);
/// How high a wall is, and how wide and high a doorway.
const HIGH: Num = num(2.8);
const WIDE: Num = num(0.95);
const TALL: Num = num(2.1);

const PLASTER: Color = Color::hex(0xd8_c7_ad);
const OAK: Color = Color::hex(0x6b_4a_33);
const STEEL: Color = Color::hex(0x7f_8a_94);

/// The rounds: two guards walk each.
const ROUNDS: [Mark; 3] = [
    Mark::new("round one"),
    Mark::new("round two"),
    Mark::new("round three"),
];
/// The rooms of each round, by their column and row, and a place outside before each outer door.
const ROOMS: [&[(i32, i32)]; 3] = [
    &[
        (-1, -1),
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
    ],
    &[(0, 0), (0, 1), (0, 2), (-1, 1), (0, 0), (1, 0)],
    &[(1, 1), (0, 0), (-1, -1), (0, -1), (0, -2), (1, -1)],
];

/// What hangs in a doorway.
#[derive(Clone, Copy, PartialEq)]
enum Hangs {
    Plain,
    /// It shuts by itself.
    Shuts,
    Slides,
    Locked,
    /// A double door, twice as wide.
    Double,
}

/// The doors: the middle of each, in halves of a room from the middle of the house, and what hangs there.
/// One whose column is odd is in a wall that runs from the north to the south.
const DOORS: [([i32; 2], Hangs); 14] = [
    ([-1, -2], Hangs::Plain),
    ([1, -2], Hangs::Shuts),
    ([-1, 0], Hangs::Slides),
    ([1, 0], Hangs::Double),
    ([-1, 2], Hangs::Plain),
    ([1, 2], Hangs::Shuts),
    ([-2, -1], Hangs::Plain),
    ([0, -1], Hangs::Locked),
    ([2, -1], Hangs::Slides),
    ([-2, 1], Hangs::Shuts),
    ([0, 1], Hangs::Plain),
    ([2, 1], Hangs::Plain),
    ([0, 3], Hangs::Shuts),
    ([0, -3], Hangs::Plain),
];

/// The house and its guards, as they stand at nightfall.
pub(crate) fn manor(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(48.0, 215.0));
    scene.ground(Ground::flat().on(GROUND).material(Color::hex(0x8c_86_78)));
    scene.camera(Camera3d::looking_at([0.0, 17.0, 11.0], [0.0, 0.0, 0.6]));
    scene.on_enter((build, hang, post));
    scene.rules((patrol, doors3d::step, walkers3d::step, count));
    scene.rules(physics3d::step);
}

fn build(mut level: LevelMut3d<'_>) {
    let half = ROOM / 2;
    let mut wall = |at: Vec3, along_x: bool, long: Num, high: Num| {
        let block = if along_x {
            Model::cuboid(long, high, THICK)
        } else {
            Model::cuboid(THICK, high, long)
        };
        level.add(block.standing().material(PLASTER), at, GROUND);
    };
    for line in [-3, -1, 1, 3] {
        for cell in [-2, 0, 2] {
            for along_x in [true, false] {
                let place = |off: Num| {
                    let (on, across) = (half * cell + off, half * line);
                    if along_x {
                        vec3(on, 0, across)
                    } else {
                        vec3(across, 0, on)
                    }
                };
                let spot = if along_x { [cell, line] } else { [line, cell] };
                let door = DOORS.iter().find(|(at, _)| *at == spot);
                let Some((_, hangs)) = door else {
                    wall(place(Num::ZERO), along_x, ROOM + THICK, HIGH);
                    continue;
                };
                let gap = if *hangs == Hangs::Double {
                    WIDE * 2
                } else {
                    WIDE
                };
                let long = (ROOM + THICK - gap) / 2;
                for side in [-1, 1] {
                    wall(place((gap + long) / 2 * side), along_x, long, HIGH);
                }
                wall(
                    place(Num::ZERO) + vec3(0, TALL, 0),
                    along_x,
                    gap,
                    HIGH - TALL,
                );
            }
        }
    }
    for (round, rooms) in ROUNDS.into_iter().zip(ROOMS) {
        for (index, &(column, row)) in rooms.iter().enumerate() {
            // A little off the middle, so that no two rounds have one place.
            let off = if index % 2 == 0 { num(0.7) } else { num(-0.8) };
            let at = vec3(ROOM * column + off, 0, ROOM * row - off);
            level.set_mark(round, at);
        }
    }
}

fn hang(mut entities: Entities<'_>) {
    for ([x, z], hangs) in DOORS {
        let half = ROOM / 2;
        let turn = if x % 2 == 0 { 0 } else { 90 };
        let at = Transform3d::at(half * x, 0, half * z).turned_y(Angle::degrees(turn));
        let mut leaf = |off: Num, door: Door3d| {
            let place = at.position + at.rotation.rotate(vec3(off, 0, 0));
            let steel = matches!(hangs, Hangs::Slides | Hangs::Locked);
            entities.spawn((
                Transform3d::from(place).rotated(at.rotation),
                Model::cuboid(WIDE, TALL, 0.05)
                    .standing()
                    .material(if steel { STEEL } else { OAK }),
                Collider3d::cuboid(WIDE, TALL, 0.05).standing().on(GROUND),
                door,
            ));
        };
        match hangs {
            Hangs::Plain => leaf(Num::ZERO, Door3d::swings()),
            Hangs::Shuts => leaf(Num::ZERO, Door3d::swings().shuts_after(seconds(1))),
            Hangs::Slides => leaf(Num::ZERO, Door3d::slides().shuts_after(seconds(2))),
            Hangs::Locked => leaf(Num::ZERO, Door3d::swings().shuts_after(seconds(1)).locked()),
            Hangs::Double => {
                leaf(WIDE / -2, Door3d::swings());
                leaf(WIDE / 2, Door3d::swings().on_the_right());
            }
        }
    }
}

/// Whose round it is.
#[derive(Component)]
struct Guard(Mark);

fn post(level: Level3d<'_>, mut entities: Entities<'_>) {
    const COATS: [u32; 6] = [
        0x33_4d_6e, 0x7a_3b_3b, 0x4f_6b_45, 0x8a_72_4a, 0x5b_4a_6e, 0x3a_3a_42,
    ];
    for (index, coat) in COATS.into_iter().enumerate() {
        let round = ROUNDS[index % ROUNDS.len()];
        let marks: Vec<Vec3> = level.marks(round).collect();
        // Two who walk one round begin at its opposite ends.
        let place = marks[if index < ROUNDS.len() {
            0
        } else {
            marks.len() / 2
        }];
        let walker = Walker3d::new().walks(1.4);
        let walker = match index % 3 {
            0 => walker,
            1 => walker.shuts_doors(),
            _ => walker.unlocks_doors().opens_doors(seconds(0.8)),
        };
        entities.spawn((
            Transform3d::from(place),
            Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE),
            Body3d::kinematic(),
            person(Color::hex(coat)),
            walker,
            Guard(round),
            Shopper::default(),
        ));
    }
}

fn patrol(mut guards: Query<'_, (&mut Walker3d, &Guard)>) {
    for (walker, guard) in &mut guards {
        walker.walk_round(guard.0, seconds(2));
    }
}

/// Count the doors each one has opened.
fn count(used: Events<'_, DoorUsed3d>, mut guards: Query<'_, &mut Shopper>) {
    for used in used.read() {
        if used.how == DoorUse::Opened
            && let Some(guard) = used.by.and_then(|by| guards.get_mut(by))
        {
            guard.trips += 1;
        }
    }
}
