//! What stands in the yard.

use thrum::prelude::*;

/// Everything a walker stands on or walks into.
pub(crate) const GROUND: Layer = Layer::new("ground");
/// A place walkers head for.
pub(crate) const STOP: Mark = Mark::new("stop");

/// Half the side of the yard, inside its outer wall.
pub(crate) const HALF: i32 = 30;
/// Where the rolling ground is, and half the length of its side.
const HILLS: Vec3 = Vec3::lit(16.0, 0.0, 16.0);
const HILLS_HALF: Num = num(12.0);

const STONE: Color = Color::rgb(0.6, 0.58, 0.54);
const TIMBER: Color = Color::rgb(0.55, 0.4, 0.25);

/// Blocks just too high to step on, as a middle and a height. Each is as long and as wide as
/// twice `BARRIER_HALF`.
const BARRIERS: [(Vec3, Num); 2] = [
    (Vec3::lit(20.0, 0.0, -14.0), num(0.35)),
    (Vec3::lit(-2.0, 0.0, -14.0), num(0.5)),
];
const BARRIER_HALF: Num = num(1.5);

/// The height of the barrier a point is over or within `margin` of, if it is.
pub(crate) fn barrier_near(at: Vec3, margin: Num) -> Option<Num> {
    let reach = BARRIER_HALF + margin;
    BARRIERS
        .into_iter()
        .find(|(middle, _)| (at.x - middle.x).abs() < reach && (at.z - middle.z).abs() < reach)
        .map(|(_, height)| height)
}

/// Whether a point is over the rolling ground, where nothing else stands.
pub(crate) fn in_the_hills(at: Vec3) -> bool {
    (at.x - HILLS.x).abs() < HILLS_HALF && (at.z - HILLS.z).abs() < HILLS_HALF
}

/// Flat ground, with rolling hills in one corner that come down to it at their edges.
fn ground() -> Terrain {
    const CELL: Num = num(0.75);
    const SIDE: i32 = 2 * HALF * 4 / 3 + 5;
    let place = |at: i32| CELL * (at - SIDE / 2);
    let wave = |at: Num| Angle::turns(at / 12).sin();
    let edge = |at: Num| ((HILLS_HALF - at.abs()) / 3).clamp(0, 1);
    Terrain::from_heights(
        (0..SIDE).map(|row| {
            (0..SIDE).map(move |column| {
                let (x, z) = (place(column) - HILLS.x, place(row) - HILLS.z);
                (wave(x) * wave(z) + 1) * num(1.1) * edge(x) * edge(z)
            })
        }),
        CELL,
    )
}

/// A straight slope that starts at `foot` and climbs `rise` metres toward `heading`.
fn slope(level: &mut LevelMut3d<'_>, foot: Vec3, heading: Vec3, steepness: Angle, rise: i32) {
    const THICK: Num = num(0.4);
    let (up, along) = (steepness.sin(), steepness.cos());
    let way = heading * along + Vec3::UP * up;
    let length = Num::from(rise) / up;
    let face = Vec3::UP * along - heading * up;
    let middle = foot + way * (length / 2) - face * (THICK / 2);
    let ramp = Model::cuboid(4, THICK, length).material(TIMBER);
    level.add(ramp, Transform3d::from(middle).facing(way), GROUND);
}

fn walls(level: &mut LevelMut3d<'_>) {
    let outer = 2 * HALF + 2;
    for side in [-1, 1] {
        let at = side * (HALF + 1);
        level.add_box(vec3(at, 2, 0), vec3(1, 5, outer), GROUND);
        level.add_box(vec3(0, 2, at), vec3(outer, 5, 1), GROUND);
    }
    // A room of corners, reached by a doorway a metre wide and 2.1 m high.
    for (at, size) in [
        (vec3(-26, 1.5, -18), vec3(0.4, 3, 16)),
        (vec3(-18, 1.5, -26), vec3(16, 3, 0.4)),
        (vec3(-10, 1.5, -21.25), vec3(0.4, 3, 9.5)),
        (vec3(-10, 1.5, -12.75), vec3(0.4, 3, 5.5)),
        (vec3(-10, 2.55, -16), vec3(0.4, 0.9, 1)),
        (vec3(-20, 1.5, -10), vec3(12, 3, 0.4)),
        (vec3(-18, 1.5, -18), vec3(0.4, 3, 8)),
        (vec3(-22, 1.5, -18), vec3(8, 3, 0.4)),
    ] {
        level.add_box(at, size, GROUND);
    }
}

/// Build the yard and say where its stops are.
pub(crate) fn build(mut level: LevelMut3d<'_>) {
    level.load(&ground(), GROUND);
    walls(&mut level);

    // Up 30 degrees, over a deck, and down a face of 60 degrees no one climbs.
    slope(
        &mut level,
        vec3(2, 0, -22),
        vec3(1, 0, 0),
        Angle::degrees(30),
        3,
    );
    level.add_box(vec3(9.2, 2.8, -22), vec3(4, 0.4, 4), GROUND);
    let far = vec3(num(11.2) + num(1.732), 0, -22);
    slope(&mut level, far, vec3(-1, 0, 0), Angle::degrees(60), 3);

    // Stairs up and down with a gap between their landings.
    for tread in 0..8 {
        let height = num(0.3) * (tread + 1);
        let in_from = num(0.4) * tread;
        for side in [-1, 1] {
            let at = vec3((num(5.6) - in_from) * side, height / 2, -8);
            level.add_box(at, vec3(0.4, height, 3), GROUND);
        }
    }
    level.add_box(vec3(-1.6, 1.2, -8), vec3(2, 2.4, 3), GROUND);
    level.add_box(vec3(1.6, 1.2, -8), vec3(2, 2.4, 3), GROUND);

    // A ceiling most walkers just clear, and one only the small pass under.
    level.add_box(vec3(-20, 2.15, 6), vec3(8, 0.5, 6), GROUND);
    level.add_box(vec3(-20, 1.75, 14), vec3(8, 0.5, 6), GROUND);

    for (middle, height) in BARRIERS {
        let size = vec3(BARRIER_HALF * 2, height, BARRIER_HALF * 2);
        level.add_box(middle + Vec3::UP * (height / 2), size, GROUND);
    }

    let column = Model::cylinder(0.6, 4).material(STONE);
    for (x, z) in [(-6, 4), (-3, 8), (0, 3), (-5, 12), (1, 10)] {
        level.add(column, Transform3d::at(x, 2, z), GROUND);
    }
    level.add(
        Model::sphere(3).material(STONE),
        Transform3d::at(-10, -1, 22),
        GROUND,
    );

    for (x, z) in [
        (-22, -22),
        (-14, -14),
        (-14, -22),
        (-22, -14),
        (-4, -20),
        (9, -22),
        (18, -24),
        (-8, -8),
        (8, -8),
        (0, -8),
        (-20, 6),
        (-20, 14),
        (-10, 22),
        (-2, 6),
        (16, 16),
        (8, 24),
        (25, 8),
        (24, 25),
        (-26, 26),
        (26, -10),
        (20, -4),
    ] {
        level.set_mark(STOP, vec3(x, 0, z));
    }
}
