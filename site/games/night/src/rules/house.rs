//! The house: walls, floors, furniture, doors and keys, built when the night begins.

use super::{Door, KeyKind, Usable, thing};
use thrum::prelude::*;

pub const GROUND: Layer = Layer::new("ground");
pub const DOOR: Layer = Layer::new("door");
pub const USABLE: Layer = Layer::new("usable");
/// Where the thing walks, in the order it goes.
pub const ROUND: Mark = Mark::new("round");
/// Where it goes up and down behind the title.
pub const PACE: Mark = Mark::new("pace");
/// The rooms it looks into once two keys are gone.
pub const ROOMS: Mark = Mark::new("rooms");

pub const START: Vec3 = Vec3::lit(-5.0, 0.0, -2.4);
pub const FRONT_DOOR: Vec3 = Vec3::lit(0.0, 1.05, 0.0);

const THICK: Num = num(0.2);
const TALL: Num = num(3.0);
const LEAF: Num = num(1.0);
const LINTEL: Num = num(2.1);

const DARK_WOOD: Color = Color::hex(0x3b2417);
const WOOD: Color = Color::hex(0x6b4328);
const PALE_WOOD: Color = Color::hex(0x94714a);
const PLASTER: Color = Color::hex(0xb9ad98);
const IRON: Color = Color::hex(0x3a3d42);
const BRASS: Color = Color::hex(0xc79a45);

/// The way a wall runs, seen from above.
#[derive(Clone, Copy)]
enum Run {
    /// Along z, at one x.
    North,
    /// Along x, at one z.
    East,
}

/// An opening in a wall: its middle along the wall, its width, and from where to where it is open.
#[derive(Clone, Copy)]
struct Hole {
    at: Num,
    wide: Num,
    low: Num,
    high: Num,
}

const fn doorway(at: f32) -> Hole {
    Hole { at: num(at), wide: LEAF, low: Num::ZERO, high: LINTEL }
}

const fn window(at: f32) -> Hole {
    Hole { at: num(at), wide: num(1.3), low: num(0.9), high: num(2.4) }
}

const fn alcove(at: f32) -> Hole {
    Hole { at: num(at), wide: num(1.9), low: Num::ZERO, high: num(2.5) }
}

/// The wallpaper and the panelling of one side of a wall.
#[derive(Clone, Copy)]
struct Paint {
    paper: Color,
    stripe: Color,
    panel: Color,
}

const CORRIDOR: Paint = Paint { paper: Color::hex(0x5a2f33), stripe: Color::hex(0x6f3a36), panel: DARK_WOOD };
const BEDROOM: Paint = Paint { paper: Color::hex(0x5c6b78), stripe: Color::hex(0x6e7d88), panel: Color::hex(0x8a8577) };
const LIBRARY: Paint = Paint { paper: Color::hex(0x2f4a3a), stripe: Color::hex(0x3c5a45), panel: DARK_WOOD };
const DINING: Paint = Paint { paper: Color::hex(0x7a5a2c), stripe: Color::hex(0x8f6d38), panel: WOOD };
const KITCHEN: Paint = Paint { paper: Color::hex(0x9aa389), stripe: Color::hex(0xa8b098), panel: Color::hex(0x6e7f78) };
const NURSERY: Paint = Paint { paper: Color::hex(0xa9808a), stripe: Color::hex(0xb8929a), panel: Color::hex(0xb8ab98) };
const OUTSIDE: Paint = Paint { paper: Color::hex(0x5d5a55), stripe: Color::hex(0x5d5a55), panel: Color::hex(0x4a4743) };

struct Wall {
    run: Run,
    /// The x of a wall that runs north, the z of one that runs east.
    line: Num,
    from: Num,
    to: Num,
    /// The side toward smaller x or z, and the other.
    paint: [Paint; 2],
}

impl Run {
    fn place(self, along: Num, up: Num, across: Num) -> Vec3 {
        match self {
            Run::North => vec3(across, up, along),
            Run::East => vec3(along, up, across),
        }
    }

    fn block(self, long: Num, high: Num, deep: Num) -> Model {
        match self {
            Run::North => Model::cuboid(deep, high, long),
            Run::East => Model::cuboid(long, high, deep),
        }
    }
}

fn wall(level: &mut LevelMut3d, wall: &Wall, holes: &[Hole]) {
    let mut from = wall.from;
    for hole in holes {
        let (left, right) = (hole.at - hole.wide / 2, hole.at + hole.wide / 2);
        stretch(level, wall, [from, left], [Num::ZERO, TALL]);
        stretch(level, wall, [left, right], [hole.high, TALL]);
        stretch(level, wall, [left, right], [Num::ZERO, hole.low]);
        frame(level, wall, hole);
        from = right;
    }
    stretch(level, wall, [from, wall.to], [Num::ZERO, TALL]);
}

/// A solid piece of wall with, on both sides, its paper, panelling, rail and skirting.
fn stretch(level: &mut LevelMut3d, wall: &Wall, along: [Num; 2], up: [Num; 2]) {
    let (long, high) = (along[1] - along[0], up[1] - up[0]);
    if long <= 0 || high <= 0 {
        return;
    }
    let (middle, height) = ((along[0] + along[1]) / 2, (up[0] + up[1]) / 2);
    for (side, paint) in [(-1, wall.paint[0]), (1, wall.paint[1])] {
        let half = wall.run.block(long, high, THICK / 2).material(Material::matte(paint.paper));
        let across = wall.line + THICK / 4 * side;
        level.add(half, wall.run.place(middle, height, across), GROUND);
        // Trims stand proud of the wall: how high, from where, how far out, and in what.
        let trims = [
            (num(0.0), num(0.92), num(0.02), paint.panel),
            (num(0.92), num(0.98), num(0.05), paint.panel),
            (num(0.0), num(0.14), num(0.035), paint.panel),
            (num(2.86), num(3.0), num(0.06), PLASTER),
        ];
        for (low, top, out, colour) in trims {
            let (low, top) = (low.max(up[0]), top.min(up[1]));
            if top <= low {
                continue;
            }
            let trim = wall.run.block(long, top - low, out).material(Material::matte(colour).roughness(0.55));
            let across = wall.line + (THICK / 2 + out / 2) * side;
            level.place(trim, wall.run.place(middle, (low + top) / 2, across));
        }
        if up[0] == 0 && high > 1 {
            panels(level, wall, along, side, paint);
        }
        if up[1] == TALL && high > 0.3 {
            stripes(level, wall, along, up[0].max(num(0.98)), side, paint);
        }
    }
}

/// Stripes in the wallpaper, a little silkier than the rest of it.
fn stripes(level: &mut LevelMut3d, wall: &Wall, along: [Num; 2], low: Num, side: i32, paint: Paint) {
    let (every, wide) = (num(0.24), num(0.1));
    let first = (along[0] / every).ceil().to_i32();
    let last = (along[1] / every).floor().to_i32();
    let (high, middle) = (num(2.86) - low, (num(2.86) + low) / 2);
    let across = wall.line + THICK / 2 * side;
    for at in (first..=last).map(|i| every * i) {
        if at - wide / 2 > along[0] && at + wide / 2 < along[1] {
            let stripe = wall.run.block(wide, high, num(0.006)).material(Material::matte(paint.stripe).roughness(0.7));
            level.place(stripe, wall.run.place(at, middle, across));
        }
    }
}

/// Raised panels in the panelling, so that a lamp that goes by has edges to catch.
fn panels(level: &mut LevelMut3d, wall: &Wall, along: [Num; 2], side: i32, paint: Paint) {
    let long = along[1] - along[0];
    let count = (long / num(0.8)).round().to_i32();
    for i in 0..count {
        let at = along[0] + long * (Num::from(i) + num(0.5)) / count;
        let panel = wall.run.block(long / count - num(0.16), num(0.56), num(0.03));
        let across = wall.line + (THICK / 2 + num(0.02)) * side;
        let panel = panel.material(Material::matte(paint.panel).roughness(0.45));
        level.place(panel, wall.run.place(at, num(0.53), across));
    }
}

/// The wood round an opening, and the bars of a window.
fn frame(level: &mut LevelMut3d, wall: &Wall, hole: &Hole) {
    let wood = Material::matte(DARK_WOOD).roughness(0.5);
    let deep = THICK + num(0.12);
    let high = hole.high - hole.low;
    let middle = (hole.high + hole.low) / 2;
    for side in [-1, 1] {
        let post = wall.run.block(num(0.09), high + num(0.09), deep).material(wood);
        let at = hole.at + (hole.wide / 2 + num(0.045)) * side;
        level.place(post, wall.run.place(at, middle + num(0.045), wall.line));
    }
    let lintel = wall.run.block(hole.wide + num(0.28), num(0.1), deep + num(0.04)).material(wood);
    level.place(lintel, wall.run.place(hole.at, hole.high + num(0.05), wall.line));
    if hole.low > 0 {
        level.place(lintel, wall.run.place(hole.at, hole.low - num(0.05), wall.line));
        let post = wall.run.block(num(0.05), high, num(0.05)).material(wood);
        level.place(post, wall.run.place(hole.at, middle, wall.line));
        for up in [0.33, 0.66] {
            let bar = wall.run.block(hole.wide, num(0.04), num(0.04)).material(wood);
            level.place(bar, wall.run.place(hole.at, hole.low + high * up, wall.line));
        }
        level.add_box(wall.run.place(hole.at, middle, wall.line), wall.run.place(hole.wide, high, THICK), GROUND);
    }
}

pub fn build(mut level: LevelMut3d) {
    let level = &mut level;
    walls(level);
    floors(level);
    corridor(level);
    bedroom(level);
    library(level);
    dining(level);
    kitchen(level);
    nursery(level);
    for z in [-24.2, -13.0, -2.6, -13.4] {
        level.set_mark(ROUND, vec3(0, 0, z));
    }
    for z in [-7.0, -17.0] {
        level.set_mark(PACE, vec3(0, 0, z));
    }
    let rooms = [(0.0, -24.2), (-3.0, -16.6), (0.0, -13.0), (2.6, -13.2), (0.0, -2.6), (3.0, -4.0), (0.0, -10.0), (-2.4, -11.0)];
    for (x, z) in rooms {
        level.set_mark(ROOMS, vec3(x, 0, z));
    }
}

fn walls(level: &mut LevelMut3d) {
    let north = |line: f32, from: f32, to: f32, paint| Wall { run: Run::North, line: num(line), from: num(from), to: num(to), paint };
    let east = |line: f32, from: f32, to: f32, paint| Wall { run: Run::East, line: num(line), from: num(from), to: num(to), paint };

    // Both sides of the corridor, from the far end to the front door.
    wall(level, &north(-1.3, -26.0, -15.0, [DINING, CORRIDOR]), &[doorway(-21.0)]);
    wall(level, &north(-1.3, -15.0, -7.0, [LIBRARY, CORRIDOR]), &[doorway(-11.0)]);
    wall(level, &north(-1.3, -7.0, 0.0, [BEDROOM, CORRIDOR]), &[doorway(-3.5)]);
    wall(level, &north(1.3, -26.0, -20.0, [CORRIDOR, CORRIDOR]), &[alcove(-22.6)]);
    wall(level, &north(1.3, -20.0, -10.0, [CORRIDOR, NURSERY]), &[doorway(-16.0)]);
    wall(level, &north(1.3, -10.0, -2.6, [CORRIDOR, KITCHEN]), &[doorway(-6.0)]);
    wall(level, &north(1.3, -2.6, 0.0, [CORRIDOR, CORRIDOR]), &[alcove(-1.4)]);
    // The two ends.
    wall(level, &east(0.0, -7.3, -1.3, [BEDROOM, OUTSIDE]), &[]);
    wall(level, &east(0.0, -1.3, 7.3, [CORRIDOR, OUTSIDE]), &[doorway(0.0)]);
    wall(level, &east(-26.0, -7.3, -1.3, [OUTSIDE, DINING]), &[]);
    wall(level, &east(-26.0, -1.3, 7.3, [OUTSIDE, CORRIDOR]), &[window(0.0)]);
    // Between the rooms.
    wall(level, &east(-7.0, -7.3, -1.4, [LIBRARY, BEDROOM]), &[]);
    wall(level, &east(-15.0, -7.3, -1.4, [DINING, LIBRARY]), &[doorway(-5.5)]);
    wall(level, &east(-2.6, 1.4, 7.3, [KITCHEN, CORRIDOR]), &[]);
    wall(level, &east(-10.0, 1.4, 7.3, [NURSERY, KITCHEN]), &[doorway(5.5)]);
    wall(level, &east(-20.0, 1.4, 7.3, [CORRIDOR, NURSERY]), &[]);
    // The backs of the alcoves.
    wall(level, &north(2.7, -26.0, -20.0, [CORRIDOR, CORRIDOR]), &[]);
    wall(level, &north(2.7, -2.6, 0.0, [CORRIDOR, CORRIDOR]), &[]);
    // The outside of the house.
    wall(level, &north(-7.3, -26.0, -15.0, [OUTSIDE, DINING]), &[window(-23.4), window(-17.6)]);
    wall(level, &north(-7.3, -15.0, -7.0, [OUTSIDE, LIBRARY]), &[window(-11.0)]);
    wall(level, &north(-7.3, -7.0, 0.0, [OUTSIDE, BEDROOM]), &[window(-3.0)]);
    wall(level, &north(7.3, -20.0, -10.0, [NURSERY, OUTSIDE]), &[window(-17.0), window(-13.0)]);
    wall(level, &north(7.3, -10.0, -2.6, [KITCHEN, OUTSIDE]), &[window(-6.0)]);

    let ceiling = Model::cuboid(15, 0.2, 26.6).material(Material::matte(PLASTER));
    level.add(ceiling, vec3(0, TALL + num(0.1), -13), GROUND);
}

fn floors(level: &mut LevelMut3d) {
    let under = Model::cuboid(15, 0.3, 26.6).material(Material::matte(Color::hex(0x1c120b)));
    level.add(under, vec3(0, num(-0.15) - num(0.012), -13), GROUND);
    // Boards of a few browns lie over it: the corner nearest the far end, the size, the board's width and its colour.
    let oak = [Color::hex(0x5a3a22), Color::hex(0x4d301c), Color::hex(0x654228), Color::hex(0x523420)];
    let pine = [Color::hex(0x7a5c3c), Color::hex(0x6d5134), Color::hex(0x856543), Color::hex(0x735638)];
    boards(level, [-1.2, -25.9], [2.4, 25.8], 2.6, oak);
    boards(level, [1.4, -25.9], [1.2, 5.8], 2.6, oak);
    boards(level, [1.4, -2.5], [1.2, 2.4], 2.6, oak);
    boards(level, [-7.2, -6.9], [5.8, 6.8], 3.4, pine);
    boards(level, [-7.2, -14.9], [5.8, 7.8], 3.9, oak);
    boards(level, [-7.2, -25.9], [5.8, 10.8], 3.6, oak);
    boards(level, [1.4, -19.9], [5.8, 9.8], 3.3, pine);
    // The kitchen has tiles.
    let (light, dark) = (Color::hex(0x9b988c), Color::hex(0x3d4442));
    for x in 0..9 {
        for z in 0..11 {
            let colour = if (x + z) % 2 == 0 { light } else { dark };
            let tile = Model::cuboid(0.634, 0.02, 0.654).material(Material::matte(colour).roughness(0.3));
            level.place(tile, vec3(num(1.72) + x * num(0.644), -0.01, num(-9.58) + z * num(0.664)));
        }
    }
}

fn boards(level: &mut LevelMut3d, corner: [f32; 2], size: [f32; 2], long: f32, browns: [Color; 4]) {
    let (corner, size, long) = (corner.map(num), size.map(num), num(long));
    let across = (size[0] / num(0.24)).round().to_i32();
    let wide = size[0] / across;
    for i in 0..across {
        // Each row begins elsewhere, so that no two joints lie side by side.
        let mut from = num(0.0) - long * ((i * 5) % 7) / 7;
        let mut j = 0;
        while from < size[1] {
            let (start, end) = (from.max(0), (from + long).min(size[1]));
            if end - start > num(0.05) {
                let colour = browns[((i * 7 + j * 3 + i / 3) % 4) as usize];
                let board = Model::cuboid(wide - num(0.008), 0.02, end - start - num(0.008));
                let at = vec3(corner[0] + wide * (Num::from(i) + num(0.5)), -0.01, corner[1] + (start + end) / 2);
                level.place(board.material(Material::matte(colour).roughness(0.42)), at);
            }
            from += long;
            j += 1;
        }
    }
}

/// A box that is drawn and solid, by the middle of its foot.
fn solid(level: &mut LevelMut3d, size: [f32; 3], at: [f32; 3], material: impl Into<Material>) {
    level.add(cuboid(size).material(material.into()), vec3(at[0], at[1], at[2]), GROUND);
}

/// A box that is only drawn, by the middle of its foot.
fn dress(level: &mut LevelMut3d, size: [f32; 3], at: [f32; 3], material: impl Into<Material>) {
    level.place(cuboid(size).material(material.into()), vec3(at[0], at[1], at[2]));
}

fn cuboid([wide, high, deep]: [f32; 3]) -> Model {
    Model::cuboid(wide, high, deep).standing()
}

fn varnished(colour: Color) -> Material {
    Material::matte(colour).roughness(0.35)
}

/// Four legs and a top.
fn table(level: &mut LevelMut3d, [wide, high, deep]: [f32; 3], [x, z]: [f32; 2], colour: Color) {
    let (x, z, wide, high, deep) = (num(x), num(z), num(wide), num(high), num(deep));
    let top = Model::cuboid(wide, 0.05, deep).material(varnished(colour));
    level.add(top, vec3(x, high - num(0.025), z), GROUND);
    for (i, k) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let leg = Model::cuboid(0.07, high - num(0.05), 0.07).standing().material(varnished(colour));
        let out = vec3((wide / 2 - num(0.08)) * i, 0, (deep / 2 - num(0.08)) * k);
        level.add(leg, vec3(x, 0, z) + out, GROUND);
    }
    // Nobody crawls under it.
    level.add_box(vec3(x, high / 2, z), vec3(wide, high, deep), GROUND);
}

/// A chair by its middle, with its back to the given side.
fn chair(level: &mut LevelMut3d, [x, z]: [f32; 2], back: [i32; 2], colour: Color) {
    let at = vec3(x, 0, z);
    let back = vec3(back[0], 0, back[1]) * num(0.2);
    let seat = Model::cuboid(0.44, 0.05, 0.44).material(varnished(colour));
    level.add(seat, at + vec3(0, 0.45, 0), GROUND);
    for (i, k) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let leg = Model::cuboid(0.045, 0.44, 0.045).standing().material(varnished(colour));
        level.place(leg, at + vec3(num(0.19) * i, 0, num(0.19) * k));
    }
    let (wide, deep) = if back.x == 0 { (num(0.4), num(0.04)) } else { (num(0.04), num(0.4)) };
    for up in [0.62, 0.8, 0.98] {
        level.place(Model::cuboid(wide, 0.09, deep).material(varnished(colour)), at + back + vec3(0, up, 0));
    }
    let side = if back.x == 0 { vec3(0.19, 0, 0) } else { vec3(0, 0, 0.19) };
    for post in [back + side, back - side] {
        let post_model = Model::cuboid(0.045, 0.6, 0.045).standing().material(varnished(colour));
        level.place(post_model, at + post + vec3(0, 0.46, 0));
    }
    level.add_box(at + vec3(0, 0.25, 0), vec3(0.44, 0.5, 0.44), GROUND);
}

/// A picture in a frame on a wall, by its middle; `side` is the way it faces along x.
fn picture(level: &mut LevelMut3d, x: f32, z: f32, side: i32, size: [f32; 2], colour: Color) {
    let (x, z, wide, high) = (num(x), num(z), num(size[0]), num(size[1]));
    let up = num(1.75);
    level.place(Model::cuboid(0.05, high, wide).material(Material::metal(BRASS).roughness(0.5)), vec3(x, up, z));
    let canvas = Model::cuboid(0.02, high - num(0.14), wide - num(0.14)).material(Material::matte(Color::hex(0x1d1714)));
    level.place(canvas, vec3(x + num(0.02) * side, up, z));
    // Somebody stands in it, with no face.
    let coat = Model::cuboid(0.02, high * num(0.4), wide * num(0.42)).material(Material::matte(colour));
    level.place(coat, vec3(x + num(0.026) * side, up - high * num(0.2), z));
    let head = Model::sphere(high * num(0.115)).size(num(0.03), high * num(0.25), high * num(0.19));
    level.place(head.material(Material::matte(Color::hex(0xb8a48c))), vec3(x + num(0.032) * side, up + high * num(0.13), z));
}

fn corridor(level: &mut LevelMut3d) {
    // A runner with a border, all the way to the front door.
    dress(level, [1.24, 0.012, 23.6], [0.0, 0.0, -12.6], Color::hex(0x6e1f22));
    for x in [-0.54, 0.54] {
        dress(level, [0.05, 0.016, 23.6], [x, 0.0, -12.6], Color::hex(0xa98545));
    }
    let faces = [
        (-1.17, -6.2, 1, [0.6, 0.8], 0x41506a),
        (-1.17, -13.6, 1, [0.8, 1.0], 0x5a4a30),
        (-1.17, -17.8, 1, [0.6, 0.8], 0x6a3a3a),
        (1.17, -4.0, -1, [0.6, 0.8], 0x3a5a4a),
        (1.17, -8.4, -1, [0.8, 1.0], 0x584466),
        (1.17, -12.6, -1, [0.6, 0.8], 0x46423c),
        (1.17, -18.4, -1, [0.8, 1.0], 0x35435c),
    ];
    for (x, z, side, size, colour) in faces {
        picture(level, x, z, side, size, Color::hex(colour));
    }
    // The clock.
    solid(level, [0.34, 2.15, 0.5], [-1.03, 0.0, -9.0], varnished(DARK_WOOD));
    dress(level, [0.38, 0.12, 0.58], [-1.03, 2.15, -9.0], varnished(DARK_WOOD));
    let dial = Model::cylinder(0.17, 0.03).material(Material::matte(Color::hex(0xe4dcc4)));
    level.place(dial, Transform3d::at(-0.855, 1.83, -9.0).rotated(Rot3::about(Vec3::Z, Angle::degrees(90))));
    for (size, up, z) in [([0.012, 0.11, 0.014], 1.83, -9.0), ([0.012, 0.014, 0.08], 1.82, -8.96)] {
        dress(level, size, [-0.836, up, z], Color::hex(0x14100c));
    }
    dress(level, [0.02, 0.9, 0.26], [-0.86, 0.45, -9.0], varnished(Color::hex(0x1a100a)));
    dress(level, [0.03, 0.1, 0.1], [-0.85, 0.62, -9.0], Material::metal(BRASS));
    // Coats by the front door, and a table at the far end.
    for (z, colour) in [(-0.75, 0x2b3038), (-1.35, 0x47372a), (-1.95, 0x2e3a2e)] {
        dress(level, [0.16, 1.15, 0.4], [2.48, 0.55, z], Color::hex(colour));
    }
    dress(level, [0.06, 0.08, 2.0], [2.55, 1.7, -1.35], varnished(WOOD));
    solid(level, [0.4, 0.82, 1.1], [2.35, 0.0, -24.4], varnished(WOOD));
    let vase = Model::sphere(0.14).size(0.24, 0.34, 0.24).material(varnished(Color::hex(0x3d5a78)));
    level.place(vase, vec3(2.35, 0.98, -24.4));
}

fn bedroom(level: &mut LevelMut3d) {
    solid(level, [2.1, 0.34, 1.5], [-6.1, 0.0, -5.6], varnished(WOOD));
    solid(level, [0.1, 1.2, 1.6], [-7.12, 0.0, -5.6], varnished(WOOD));
    solid(level, [1.98, 0.2, 1.4], [-6.08, 0.34, -5.6], Color::hex(0xcfc8b8));
    dress(level, [1.35, 0.07, 1.48], [-5.74, 0.5, -5.6], Color::hex(0x51343c));
    dress(level, [0.4, 0.14, 1.0], [-6.8, 0.54, -5.6], Color::hex(0xe2dccd));
    table(level, [0.5, 0.6, 0.5], [-6.85, -4.45], WOOD);
    dress(level, [0.045, 0.14, 0.045], [-6.85, 0.6, -4.45], Color::hex(0xe8dfc6));
    solid(level, [1.5, 2.1, 0.6], [-2.6, 0.0, -6.55], varnished(DARK_WOOD));
    for x in [-2.97, -2.23] {
        dress(level, [0.66, 1.8, 0.03], [x, 0.15, -6.24], varnished(WOOD));
    }
    dress(level, [2.6, 0.012, 1.9], [-4.2, 0.0, -3.2], Color::hex(0x7b5a4a));
    dress(level, [2.3, 0.016, 1.6], [-4.2, 0.0, -3.2], Color::hex(0x47343a));
    chair(level, [-3.0, -0.7], [0, 1], WOOD);
    table(level, [1.1, 0.76, 0.5], [-5.9, -0.42], WOOD);
    dress(level, [0.7, 0.9, 0.04], [-5.9, 0.95, -0.14], Material::metal(Color::hex(0xc9d2d6)).roughness(0.05));
}

/// Shelves with books on both faces, along x.
fn shelves(level: &mut LevelMut3d, x: f32, z: f32, wide: f32, seed: i32) {
    let (x, z, wide) = (num(x), num(z), num(wide));
    let wood = varnished(DARK_WOOD);
    level.add(Model::cuboid(wide, 2.2, 0.05).standing().material(wood), vec3(x, 0, z), GROUND);
    level.add_box(vec3(x, 1.1, z), vec3(wide, 2.2, 0.42), GROUND);
    for side in [-1, 1] {
        level.place(Model::cuboid(0.05, 2.24, 0.44).standing().material(wood), vec3(x + wide / 2 * side, 0, z));
    }
    let spines = [0x6a2a24, 0x2c4a3e, 0x3b3f5e, 0x7a5a2a, 0x4a2c44, 0x5a5348, 0x243a4a, 0x80694a];
    for shelf in 0..6 {
        let up = num(0.06) + num(0.42) * shelf;
        level.place(Model::cuboid(wide, 0.035, 0.42).material(wood), vec3(x, up, z));
        if shelf == 5 {
            continue;
        }
        for side in [-1, 1] {
            let (mut at, mut i) = (wide / -2 + num(0.05), seed + shelf * 5 + side);
            while at < wide / 2 - num(0.12) {
                // Books stand in sets of one binding, and now and then there is a gap.
                let run = num(0.036) + num(0.011) * ((i * 7).rem_euclid(5));
                if (i * 3).rem_euclid(23) != 0 {
                    let high = num(0.21) + num(0.028) * ((i * 5).rem_euclid(6));
                    let colour = Color::hex(spines[(i / 4 * 5 + i % 3 / 2).rem_euclid(8) as usize]);
                    let books = Model::cuboid(run - num(0.003), high, 0.14).standing().material(varnished(colour));
                    level.place(books, vec3(x + at + run / 2, up + num(0.018), z + num(0.12) * side));
                }
                at += run;
                i += 1;
            }
        }
    }
}

fn library(level: &mut LevelMut3d) {
    shelves(level, -4.5, -7.38, 5.0, 1);
    shelves(level, -4.3, -9.3, 3.0, 4);
    shelves(level, -4.3, -12.7, 3.0, 9);
    table(level, [0.7, 0.78, 1.5], [-6.75, -11.0], WOOD);
    chair(level, [-6.15, -11.0], [1, 0], DARK_WOOD);
    dress(level, [2.6, 0.014, 1.5], [-4.2, 0.0, -11.0], Color::hex(0x5c2a26));
    // The letter.
    dress(level, [0.21, 0.006, 0.3], [-6.65, 0.78, -11.05], Color::hex(0xeee3c8));
}

fn dining(level: &mut LevelMut3d) {
    table(level, [1.3, 0.78, 4.4], [-4.3, -20.8], DARK_WOOD);
    dress(level, [0.5, 0.008, 4.0], [-4.3, 0.78, -20.8], Color::hex(0x6d1e24));
    for (i, z) in [-19.2, -20.3, -21.4, -22.5].into_iter().enumerate() {
        chair(level, [-3.35, z], [1, 0], DARK_WOOD);
        // One has been pulled out.
        chair(level, [if i == 2 { -5.75 } else { -5.25 }, z], [-1, 0], DARK_WOOD);
        for x in [-3.85, -4.75] {
            let plate = Model::cylinder(0.12, 0.012).material(varnished(Color::hex(0xd8d4c8)));
            level.place(plate, vec3(x, 0.79, z));
        }
    }
    // The hearth, with something still alight in it.
    solid(level, [0.5, 1.15, 0.3], [-6.95, 0.0, -19.65], Color::hex(0x4e4a47));
    solid(level, [0.5, 1.15, 0.3], [-6.95, 0.0, -21.35], Color::hex(0x4e4a47));
    solid(level, [0.56, 0.18, 2.1], [-6.92, 1.15, -20.5], Color::hex(0x625d58));
    solid(level, [0.5, 1.67, 1.5], [-6.98, 1.33, -20.5], Color::hex(0x4a4643));
    dress(level, [0.06, 1.15, 1.4], [-7.15, 0.0, -20.5], Color::hex(0x120f0d));
    for (x, z) in [(-6.95, -20.3), (-6.85, -20.6)] {
        let log = Model::cylinder(0.06, 0.7).material(Material::matte(Color::hex(0x1a100a)));
        level.place(log, Transform3d::at(x, 0.09, z).rotated(Rot3::about(Vec3::X, Angle::degrees(84))));
    }
    // The sideboard at the far end.
    solid(level, [2.0, 0.9, 0.45], [-4.3, 0.0, -25.6], varnished(WOOD));
    for x in [-4.95, -4.3, -3.65] {
        dress(level, [0.58, 0.66, 0.02], [x, 0.14, -25.365], varnished(DARK_WOOD));
    }
    dress(level, [0.05, 0.3, 0.05], [-5.1, 0.9, -25.6], Material::metal(BRASS));
    dress(level, [0.05, 0.3, 0.05], [-3.5, 0.9, -25.6], Material::metal(BRASS));
}

fn kitchen(level: &mut LevelMut3d) {
    table(level, [1.8, 0.8, 1.0], [4.4, -6.4], PALE_WOOD);
    dress(level, [0.34, 0.03, 0.5], [4.9, 0.8, -6.3], PALE_WOOD);
    chair(level, [3.9, -5.6], [0, 1], PALE_WOOD);
    chair(level, [4.8, -7.25], [0, -1], PALE_WOOD);
    // Counters, a sink under the window, and the stove.
    solid(level, [0.6, 0.86, 3.4], [6.88, 0.0, -6.0], KITCHEN.panel);
    dress(level, [0.66, 0.05, 3.44], [6.86, 0.86, -6.0], Color::hex(0xb9b4a6));
    solid(level, [1.1, 0.95, 0.7], [3.4, 0.0, -3.05], Material::metal(IRON).roughness(0.5));
    for x in [3.15, 3.65] {
        let plate = Model::cylinder(0.14, 0.02).material(Material::metal(Color::hex(0x16181a)).roughness(0.4));
        level.place(plate, vec3(x, 0.96, -3.05));
    }
    level.add(Model::cylinder(0.08, 2.05).standing().material(Material::metal(IRON)), vec3(3.4, 0.95, -2.85), GROUND);
    // Pans on a rail.
    dress(level, [2.0, 0.03, 0.03], [5.6, 1.95, -2.76], Material::metal(IRON));
    for (i, x) in [4.8, 5.2, 5.65, 6.15].into_iter().enumerate() {
        let wide = num(0.11) + num(0.025) * i;
        let pan = Model::cylinder(wide, 0.05).material(Material::metal(Color::hex(0xb06a3c)).roughness(0.35));
        level.place(pan, Transform3d::from(vec3(x, num(1.62), -2.8)).rotated(Rot3::about(Vec3::X, Angle::degrees(90))));
        dress(level, [0.025, 0.24, 0.02], [x, 1.7, -2.79], Material::metal(IRON));
    }
    solid(level, [1.0, 1.95, 0.5], [2.3, 0.0, -9.6], varnished(PALE_WOOD));
    for up in [0.5, 0.95, 1.4] {
        for (i, x) in [2.0, 2.2, 2.45].into_iter().enumerate() {
            let jar = Model::cylinder(0.07, 0.16).standing();
            let colour = [0x8a4a2c, 0x5c6b4a, 0xb0a27c][i];
            level.place(jar.material(varnished(Color::hex(colour))), vec3(x, up, -9.32));
        }
    }
}

fn nursery(level: &mut LevelMut3d) {
    // The cot.
    solid(level, [0.8, 0.3, 1.4], [6.3, 0.15, -11.4], Color::hex(0xd8d0c0));
    for z in 0..8 {
        for x in [5.9, 6.7] {
            let bar = cuboid([0.03, 0.7, 0.03]).material(Color::hex(0xcfc6b4));
            level.place(bar, vec3(x, 0.15, num(-12.1) + z * num(0.2)));
        }
    }
    for x in [5.9, 6.7] {
        dress(level, [0.05, 0.05, 1.5], [x, 0.85, -11.4], Color::hex(0xcfc6b4));
    }
    level.add_box(vec3(6.3, 0.5, -11.4), vec3(0.9, 1.0, 1.5), GROUND);
    // A house like this one, a chest, and blocks.
    solid(level, [1.1, 0.75, 0.6], [2.2, 0.0, -11.2], Color::hex(0x8c5a50));
    dress(level, [1.0, 0.65, 0.5], [2.2, 0.75, -11.2], Color::hex(0xb7ab96));
    for (x, up) in [(1.9, 0.86), (2.2, 0.86), (2.5, 0.86), (1.9, 1.14), (2.5, 1.14)] {
        dress(level, [0.12, 0.16, 0.02], [x, up, -11.46], Color::hex(0x2a221c));
    }
    level.place(
        Model::cuboid(0.78, 0.78, 0.54).material(Color::hex(0x5a3a34)),
        Transform3d::at(2.2, 1.36, -11.2).rotated(Rot3::about(Vec3::Z, Angle::degrees(45))).scaled(num(0.92)),
    );
    dress(level, [3.0, 0.014, 2.6], [4.2, 0.0, -15.2], Color::hex(0x6b7f8c));
    let blocks = [(3.9, -14.8, 0xb04a3a), (4.15, -14.75, 0xc79a45), (4.0, -14.78, 0x4a7a6a), (4.9, -15.9, 0x4a5f8c)];
    for (i, (x, z, colour)) in blocks.into_iter().enumerate() {
        dress(level, [0.16, 0.16, 0.16], [x, if i == 2 { 0.174 } else { 0.014 }, z], Color::hex(colour));
    }
    solid(level, [1.6, 0.55, 0.6], [2.5, 0.0, -19.5], varnished(Color::hex(0x7a4c3a)));
    // A rocking horse, seen from its side.
    let horse = Color::hex(0xc8b9a0);
    for (size, at) in [
        ([0.24, 0.3, 0.75], [4.4, 0.5, -18.2]),
        ([0.16, 0.5, 0.2], [4.4, 0.7, -17.85]),
        ([0.15, 0.18, 0.4], [4.4, 1.12, -17.72]),
        ([0.05, 0.42, 0.06], [4.32, 0.1, -17.95]),
        ([0.05, 0.42, 0.06], [4.48, 0.1, -17.95]),
        ([0.05, 0.42, 0.06], [4.32, 0.1, -18.45]),
        ([0.05, 0.42, 0.06], [4.48, 0.1, -18.45]),
        ([0.05, 0.06, 1.2], [4.28, 0.05, -18.2]),
        ([0.05, 0.06, 1.2], [4.52, 0.05, -18.2]),
    ] {
        dress(level, size, at, horse);
    }
    level.add_box(vec3(4.4, 0.6, -18.1), vec3(0.4, 1.2, 1.1), GROUND);
    // The music box stands here, and a key beside it.
    table(level, [0.6, 0.62, 0.6], [6.7, -19.4], PALE_WOOD);
}

/// Grass round the house, and none under its floor.
pub fn meadow() -> Terrain {
    Terrain::shaped(256, 1, |x, z| {
        let inside = x.abs() < 7 && z < -1 && z > -25;
        if inside { num(-1.0) } else { Num::ZERO }
    })
    .material(SoilAsset::GRASS)
    .soil(Soil::new(SoilAsset::GRASS).grass(0.42).dry(0.35).flowers(Color::hex(0xe8e2cf), 3))
    .soil(Soil::new(SoilAsset::GRASS).patchy(9, 0.4).grass(0.75).dry(0.6))
}

/// The front of the house as it is seen from the garden: a roof, a chimney, windows, steps and a few firs.
pub fn garden(mut level: LevelMut3d) {
    let level = &mut level;
    let slate = Material::matte(Color::hex(0x2f343b)).roughness(0.7);
    let trim = Material::matte(Color::hex(0xb7b0a0));
    let boards = Color::hex(0x5d5a55);
    // The gable, in courses, and two slopes of slate over it.
    let (half, high) = (num(7.4), num(5.2));
    for i in 0..26 {
        let wide = half * 2 * (1 - (Num::from(i) + num(0.5)) / 26);
        let course = Model::cuboid(wide, high / 26, 0.2).material(boards);
        level.place(course, vec3(0, TALL + num(0.2) + high * (Num::from(i) + num(0.5)) / 26, 0));
    }
    let long = (half * half + high * high).sqrt() + num(0.7);
    for side in [-1, 1] {
        let slope = Rot3::about(Vec3::Z, Angle::degrees(num(-35.1) * side));
        let middle = vec3((half / 2 + num(0.22)) * side, TALL + num(0.2) + high / 2 - num(0.05), num(-12.9));
        level.place(Model::cuboid(long, 0.16, 27.4).material(slate), Transform3d::from(middle).rotated(slope));
        let edge = middle + vec3(0, 0, 13.75);
        level.place(Model::cuboid(long, 0.24, 0.08).material(trim), Transform3d::from(edge).rotated(slope));
    }
    dress(level, [1.0, 3.6, 1.0], [-3.4, 5.6, -6.0], Color::hex(0x6a3f34));
    dress(level, [1.2, 0.2, 1.2], [-3.4, 9.2, -6.0], Color::hex(0x55504a));
    let glass = varnished(Color::hex(0x10151c));
    for (x, up) in [(-5.4, 0.95), (-3.0, 0.95), (3.0, 0.95), (5.4, 0.95), (0.0, 4.3)] {
        dress(level, [1.24, 1.64, 0.1], [x, up, 0.12], trim);
        dress(level, [1.06, 1.46, 0.12], [x, up, 0.125], glass);
        level.place(cuboid([0.05, 1.46, 0.14]).material(trim), vec3(x, up, 0.125));
        level.place(cuboid([1.06, 0.05, 0.14]).material(trim), vec3(x, num(up) + num(0.8), 0.125));
    }
    // Corner boards, a hood over the door on two posts, the steps and the path.
    for x in [-7.3, 7.3] {
        dress(level, [0.3, 3.2, 0.3], [x, 0.0, 0.02], trim);
    }
    dress(level, [2.6, 0.12, 1.5], [0.0, 2.62, 0.8], slate);
    for x in [-1.15, 1.15] {
        dress(level, [0.12, 2.62, 0.12], [x, 0.0, 1.4], trim);
    }
    dress(level, [2.6, 0.1, 1.6], [0.0, -0.06, 0.85], Color::hex(0x7d786e));
    for i in 0..16 {
        let stone = Model::cylinder(num(0.36) + num(0.05) * (i * 7 % 4), 0.06).material(Color::hex(0x8a857a));
        let aside = Angle::turns(Num::from(i) / 9).sin() * num(0.25);
        level.place(stone, vec3(aside, 0.02, num(2.1) + num(0.95) * i));
    }
    for (x, z, tall) in [(-12.0, -4.0, 9.0), (-15.5, 2.0, 7.0), (12.5, -7.0, 10.0), (16.0, -1.0, 8.0), (-10.5, -16.0, 11.0), (21.0, -12.0, 12.0)] {
        let (tall, needles) = (num(tall), Material::matte(Color::hex(0x223626)).roughness(0.95));
        level.place(Model::cylinder(0.18, tall).standing().material(Color::hex(0x3a2a20)), vec3(x, 0, z));
        for tier in 0..5 {
            let share = 1 - Num::from(tier) / 6;
            let cone = Model::cone(tall * num(0.2) * share, tall * num(0.34)).standing().material(needles);
            level.place(cone, vec3(x, tall * (num(0.12) + num(0.155) * tier), z));
        }
    }
}

/// The doors, what can be picked up or read, and the house's own small lights and sounds.
pub fn furnish(mut entities: Entities) {
    let along_corridor = |x: f32, z: f32| Door::new(vec3(x, 0, num(z) - LEAF / 2), Angle::degrees(-90));
    let across = |x: f32, z: f32| Door::new(vec3(num(x) - LEAF / 2, 0, z), Angle::ZERO);
    let doors = [
        along_corridor(-1.3, -3.5),
        along_corridor(-1.3, -11.0),
        along_corridor(-1.3, -21.0),
        along_corridor(1.3, -6.0),
        along_corridor(1.3, -16.0),
        across(-5.5, -15.0),
        across(5.5, -10.0),
    ];
    for door in doors {
        entities.spawn(DOOR_LEAF.with(door).with(door.pose()).with(Usable::Door));
    }
    let front = Door::new(vec3(LEAF / -2, 0, 0), Angle::ZERO);
    let front_leaf = entities.spawn(DOOR_LEAF.with(front).with(front.pose()).with(Usable::FrontDoor));
    for (kind, up) in KeyKind::ALL.into_iter().zip([1.5, 1.3, 1.1]) {
        let lock = (
            Transform3d::at(0.36, num(up) - LINTEL / 2, -0.05),
            Model::cuboid(0.1, 0.13, 0.05).material(Material::metal(kind.colour()).roughness(0.3)),
            Lock(kind),
        );
        let lock = entities.spawn(lock);
        entities.attach(lock).to(front_leaf).keep_local(Transform3d::at(0.36, num(up) - LINTEL / 2, -0.05));
    }

    for (kind, at) in [
        (KeyKind::Brass, vec3(4.0, 0.83, -6.35)),
        (KeyKind::Bone, vec3(6.5, 0.65, -19.2)),
        (KeyKind::Iron, vec3(-4.3, 0.93, -25.5)),
    ] {
        entities.spawn(kind.prefab().at_point(at));
    }
    let paper = Collider3d::sphere(0.25).on(USABLE).sensor();
    entities.spawn((Transform3d::at(-6.65, 0.85, -11.05), paper, Usable::Letter));

    let music_box = Model::cuboid(0.2, 0.12, 0.14).material(varnished(Color::hex(0x7a2f3a)));
    let tune = Sound::looping(crate::art::sounds::MUSIC_BOX).radius(9.0).volume(0.5);
    entities.spawn((Transform3d::at(6.85, 0.68, -19.45), music_box, tune));
    let clock = Sound::looping(crate::art::sounds::CLOCK).radius(8.0).volume(0.5);
    entities.spawn((Transform3d::at(-0.9, 1.4, -9), clock));

    // Three small fires: by the bed, over the front door and in the hearth.
    let flame = Color::rgb(1.0, 0.55, 0.2);
    let candle = Model::sphere(0.016).size(0.022, 0.05, 0.022).material(Material::glowing(flame));
    entities.spawn((Transform3d::at(-6.85, 0.77, -4.45), candle, Light3d::glow(3.5).lumens(16), Flicker));
    entities.spawn((Transform3d::at(0, 2.4, -0.22), candle, Light3d::glow(4).lumens(14), Flicker));
    let ember = Model::cuboid(0.3, 0.04, 0.5).material(Material::glowing(Color::rgb(1.0, 0.2, 0.04)));
    entities.spawn((Transform3d::at(-6.88, 0.05, -20.45), ember, Light3d::glow(4.5).lumens(30), Flicker));
}

/// A flame, which a frame function has waver.
#[derive(Component)]
pub struct Flicker;

/// One of the three locks of the front door.
#[derive(Component)]
pub struct Lock(pub KeyKind);

prefabs! {
    pub const DOOR_LEAF: Prefab<Door> = "door";
    pub const BRASS_KEY: Prefab = "brass-key";
    pub const BONE_KEY: Prefab = "bone-key";
    pub const IRON_KEY: Prefab = "iron-key";
}

fn leaf_size() -> (Num, Num) {
    (LEAF - num(0.03), LINTEL - num(0.05))
}

/// The shape of a door. Hands find it always, and only a solid one stops somebody.
pub fn leaf(solid: bool) -> Collider3d {
    let (wide, high) = leaf_size();
    let shape = Collider3d::cuboid(wide, high, 0.06).on(DOOR);
    if solid { shape } else { shape.sensor() }
}

pub fn prefabs(game: Game) -> Game {
    let (wide, high) = leaf_size();
    let panel_wood = Model::cuboid(wide, high, 0.05).material(varnished(Color::hex(0x4a2e1c)));
    let mut door = PrefabDef::new((panel_wood, leaf(true)));
    for (up, tall) in [(num(-0.55), num(0.7)), (num(0.42), num(0.95))] {
        for x in [-0.23, 0.23] {
            let panel = Model::cuboid(0.34, tall, 0.075).material(varnished(Color::hex(0x5a3a24)));
            door = door.child((Transform3d::at(x, up, 0), panel));
        }
    }
    for z in [-0.065, 0.065] {
        let knob = Model::sphere(0.032).material(Material::metal(BRASS).roughness(0.25));
        door = door.child((Transform3d::at(0.41, -0.05, z), knob));
    }
    let game = game.prefab(DOOR_LEAF, door);

    let game = KeyKind::ALL.into_iter().fold(game, |game, kind| game.prefab(kind.prefab(), key(kind)));
    thing::prefabs(game)
}

/// A key lies on its side: a bow of small beads, a shaft and two teeth.
fn key(kind: KeyKind) -> PrefabDef {
    let metal = Material::metal(kind.colour()).roughness(0.3);
    let mut key = PrefabDef::new((
        Transform3d::ORIGIN,
        Model::cuboid(0.13, 0.014, 0.014).material(metal),
        Collider3d::sphere(0.3).on(USABLE).sensor(),
        // It catches what light there is.
        Light3d::point(kind.colour(), num(1.1)).lumens(5),
        Usable::Key(kind),
    ));
    for i in 0..10 {
        let out = Angle::turns(Num::from(i) / 10).direction_xz() * num(0.03);
        key = key.child((Transform3d::from(out + vec3(-0.09, 0, 0)), Model::sphere(0.0105).material(metal)));
    }
    for x in [0.035, 0.057] {
        key = key.child((Transform3d::at(x, 0, 0.018), Model::cuboid(0.012, 0.012, 0.03).material(metal)));
    }
    key
}
