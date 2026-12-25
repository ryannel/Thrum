//! What stands in each place, and who walks there. Places and sizes are in centimetres.

use thrum::prelude::*;

/// A yard at noon.
#[derive(Scene, Default)]
pub struct Yard {
    /// Hold the camera at the start of its path.
    pub still: bool,
}

/// A street at dusk, lit by its lamps.
#[derive(Scene, Default)]
pub struct Street {
    /// Hold the camera at the start of its path.
    pub still: bool,
}

/// A room at night, with a fire, a table lamp and a ceiling lamp. The room beside it is lit
/// brighter, and none of that light may come through the wall.
#[derive(Scene, Default)]
pub struct Room {
    /// Hold the camera at the start of its path.
    pub still: bool,
}

/// A room by day with no window and no lamp. The daylight that comes in at its door fills it, and it
/// is dark while the door is shut.
#[derive(Scene, Default)]
pub struct Doorway {
    /// Hold the camera at the start of its path. The door swings all the same.
    pub still: bool,
}

/// Somebody who walks to and fro along a line.
#[derive(Component)]
pub struct Walker {
    /// The middle of the line.
    pub home: Vec3,
    /// From the middle to one end.
    pub reach: Vec3,
    /// Seconds for the whole way there and back.
    pub seconds: Num,
}

/// Something that rises and sinks on the spot.
#[derive(Component)]
pub struct Lift;

/// A light that wavers as a fire does.
#[derive(Component)]
pub struct Flame;

/// A lamp that cuts out now and then.
#[derive(Component)]
pub struct Worn;

/// A door that swings open and shut by itself.
#[derive(Component)]
pub struct Door {
    /// The foot of the edge that it turns on.
    pub hinge: Vec3,
    /// From that edge to the other.
    pub wide: Num,
}

impl Door {
    /// As far as it goes.
    const WIDEST: i32 = 100;

    /// Where the door is when it stands open by an angle.
    fn open(&self, by: Angle) -> Transform3d {
        let middle = self.hinge + vec3(by.cos(), 0, -by.sin()) * (self.wide / 2);
        Transform3d::at(middle.x, middle.y, middle.z).turned_y(by)
    }
}

const WARM: Color = Color::rgb(1.0, 0.72, 0.42);
const FIRE: Color = Color::rgb(1.0, 0.45, 0.16);
const PLASTER: Color = Color::rgb(0.72, 0.68, 0.6);
const BRICK: Color = Color::rgb(0.42, 0.16, 0.1);
const WOOD: Color = Color::rgb(0.32, 0.19, 0.1);

/// Walk to and fro, facing the way.
pub fn walk(mut walkers: Query<'_, (&mut Transform3d, &Walker)>, tick: Tick) {
    for (at, walker) in &mut walkers {
        let turn = Angle::turns(tick.in_scene().num() / walker.seconds);
        at.position = walker.home + walker.reach * turn.sin();
        let way = if turn.cos() < Num::ZERO { -1 } else { 1 };
        at.face(walker.reach * way);
    }
}

/// Rise and sink a hand's width.
pub fn lift(mut lifts: Query<'_, &mut Transform3d, With<Lift>>, tick: Tick) {
    for at in &mut lifts {
        at.position.y = num(1.2) + Angle::turns(tick.in_scene().num() / 3).sin() * num(0.35);
    }
}

/// Swing each door shut and open again, once in ten seconds.
pub fn swing(mut doors: Query<'_, (&mut Transform3d, &Door)>, tick: Tick) {
    let time = tick.in_scene().num();
    let into = time - (time / 10).floor() * 10;
    let moved = |from: i32| ((into - from) * num(0.8)).clamp(0, 1);
    let open = Angle::degrees(Door::WIDEST) * (moved(6) + 1 - moved(2));
    for (at, door) in &mut doors {
        *at = door.open(open);
    }
}

/// A length in centimetres.
fn cm(length: i32) -> Num {
    Num::from(length) / 100
}

fn at([x, y, z]: [i32; 3]) -> Transform3d {
    Transform3d::at(cm(x), cm(y), cm(z))
}

fn slab(
    entities: &mut Entities<'_>,
    foot: [i32; 3],
    [w, h, d]: [i32; 3],
    material: impl Into<Material>,
) {
    entities.spawn((
        at(foot),
        Model::cuboid(cm(w), cm(h), cm(d))
            .standing()
            .material(material),
    ));
}

fn person(entities: &mut Entities<'_>, coat: Color, home: [i32; 3], reach: [i32; 3], seconds: i32) {
    entities.spawn((
        at(home),
        Model::capsule(0.24, 1.75).standing().material(coat),
        Walker {
            home: at(home).position,
            reach: at(reach).position,
            seconds: Num::from(seconds),
        },
    ));
}

/// Walls, a shed, crates, barrels, trees and a polished ball.
pub fn build_yard(mut entities: Entities<'_>) {
    let all = &mut entities;
    let stone = Color::hex(0x9a_94_8a);
    slab(all, [0, 0, -600], [1600, 260, 40], stone);
    // A red wall beside a white one: each colours the ground at its foot.
    slab(all, [-600, 0, -100], [30, 260, 600], Color::hex(0xa1_2a_1e));
    slab(all, [-300, 0, -400], [300, 220, 30], Color::hex(0xe6_e2_d8));
    // The shed: a roof on posts, with shade under it.
    for (x, z) in [(160, -460), (540, -460), (160, -180), (540, -180)] {
        slab(all, [x, 0, z], [16, 230, 16], WOOD);
    }
    slab(all, [350, 230, -320], [460, 14, 360], WOOD);
    slab(all, [350, 0, -490], [400, 230, 10], Color::hex(0x6b_52_37));
    for (foot, size) in [
        ([260, 0, -390], 80),
        ([350, 0, -380], 80),
        ([300, 80, -390], 70),
        ([60, 0, 120], 60),
    ] {
        slab(all, foot, [size; 3], Color::hex(0x9c_74_43));
    }
    for (x, z) in [(470, -240), (530, -300)] {
        all.spawn((
            at([x, 0, z]),
            Model::cylinder(0.32, 0.95)
                .standing()
                .material(Material::metal(Color::hex(0x55_70_7a)).roughness(0.5)),
        ));
    }
    all.spawn((
        at([-140, 50, 80]),
        Model::sphere(0.5).material(Material::metal(Color::hex(0xd9_d9_d9)).roughness(0.08)),
    ));
    all.spawn((
        at([-290, 120, 180]),
        Model::sphere(0.35).material(Material::matte(Color::BLUE).roughness(0.25)),
        Lift,
    ));
    for ([x, z], size) in [([-850, 250], 100), ([850, -650], 130), ([-450, -950], 150)] {
        let share = |length: i32| cm(length * size / 100);
        all.spawn((
            at([x, 0, z]),
            Model::cylinder(share(16), share(160))
                .standing()
                .material(WOOD),
        ));
        for (up, wide) in [(100, 125), (190, 100), (280, 70)] {
            all.spawn((
                at([x, up * size / 100, z]),
                Model::cone(share(wide), share(160))
                    .standing()
                    .material(Color::hex(0x2f_5e_2b)),
            ));
        }
    }
    // Thin rails, which shimmer first when edges are poor.
    for post in 0..14 {
        slab(all, [50 * post - 100, 0, 440], [5, 90, 5], stone);
    }
    for height in [45, 85] {
        slab(all, [225, height, 440], [660, 4, 3], stone);
    }
    person(all, Color::hex(0x3c_4f_7a), [0, 0, -100], [300, 0, 100], 7);
}

/// Houses with lit windows on both sides, lamp posts, a parked car and people.
pub fn build_street(mut entities: Entities<'_>) {
    let all = &mut entities;
    for side in [-1, 1] {
        slab(
            all,
            [side * 500, 0, -1200],
            [300, 14, 6000],
            Color::hex(0x6d_6a_66),
        );
        for house in 0..7 {
            let z = 1000 - 800 * house;
            let tall = 560 + 90 * ((house * 5 + side + 1) % 4);
            let wall = if (house + side) % 2 == 0 {
                PLASTER
            } else {
                BRICK
            };
            slab(all, [side * 900, 0, z], [500, tall, 760], wall);
            for pane in 0..6 {
                let lit = (house * 7 + pane * 5 + side) % 3 == 0;
                let glass = if lit {
                    Material::glowing(WARM)
                } else {
                    Material::matte(Color::hex(0x10_14_18)).roughness(0.1)
                };
                let (across, up) = (220 * (pane % 3 - 1), 100 + 270 * (pane / 3));
                slab(all, [side * 649, up, z + across], [6, 130, 100], glass);
            }
        }
        for post in 0..5 {
            let z = 800 - 1000 * post + side * 250;
            lamp_post(all, side, z, side > 0 && post == 1);
        }
    }
    car(all);
    person(all, Color::hex(0x7a_2f_2f), [-440, 14, 0], [0, 0, 700], 15);
    person(all, Color::hex(0x2f_3d_4c), [60, 0, -400], [300, 0, 0], 10);
}

fn lamp_post(entities: &mut Entities<'_>, side: i32, z: i32, worn: bool) {
    let iron = Material::metal(Color::hex(0x2b_2f_33)).roughness(0.6);
    let x = side * 390;
    slab(entities, [x, 14, z], [10, 420, 10], iron);
    slab(entities, [x - side * 35, 430, z], [80, 8, 10], iron);
    slab(entities, [x - side * 70, 420, z], [40, 10, 24], iron);
    let place = at([x - side * 70, 412, z]).facing(vec3(0, -1, 0));
    let bulb = Model::sphere(0.09).material(Material::glowing(WARM));
    let light = Light3d::cone(WARM, 11, Angle::degrees(150)).lumens(2600);
    if worn {
        entities.spawn((place, bulb, light, Worn));
    } else {
        entities.spawn((place, bulb, light));
    }
}

fn car(entities: &mut Entities<'_>) {
    let paint = Material::metal(Color::hex(0x7e_14_18)).roughness(0.25);
    let glass = Material::matte(Color::hex(0x0c_10_14)).roughness(0.05);
    slab(entities, [240, 30, -200], [170, 60, 420], paint);
    slab(entities, [240, 90, -180], [145, 50, 220], glass);
    slab(entities, [240, 140, -180], [135, 5, 200], paint);
    for (x, z) in [(160, -330), (320, -330), (160, -60), (320, -60)] {
        entities.spawn((
            at([x, 34, z]),
            Model::sphere(0.34).material(Color::hex(0x14_14_14)),
        ));
    }
    for x in [185, 295] {
        entities.spawn((
            at([x, 62, -413]).facing(vec3(0, cm(-8), -1)),
            Model::sphere(0.09).material(Material::glowing(Color::WHITE)),
            Light3d::cone(Color::rgb(0.95, 0.97, 1.0), 25, Angle::degrees(36)).lumens(900),
        ));
    }
}

/// A room, its furniture and its lights, with a window on the night and a bright room next door.
pub fn build_room(mut entities: Entities<'_>) {
    let all = &mut entities;
    let boards = Material::matte(WOOD).roughness(0.35);
    slab(all, [200, 0, 0], [1300, 5, 700], boards);
    slab(all, [200, 280, 0], [1320, 15, 720], PLASTER);
    // The back wall, with a window in it.
    slab(all, [-290, 0, -350], [300, 280, 15], PLASTER);
    slab(all, [360, 0, -350], [760, 280, 15], PLASTER);
    slab(all, [-80, 0, -350], [130, 100, 15], PLASTER);
    slab(all, [-80, 220, -350], [130, 60, 15], PLASTER);
    slab(all, [200, 0, 350], [1300, 280, 15], PLASTER);
    slab(all, [-440, 0, 0], [15, 280, 700], Color::hex(0x7a_3b_2e));
    slab(all, [840, 0, 0], [15, 280, 700], PLASTER);
    // The wall to the room next door has no opening.
    slab(all, [440, 0, 0], [15, 280, 700], PLASTER);
    all.spawn((
        at([640, 160, 0]),
        Model::sphere(0.12).material(Material::glowing(Color::WHITE)),
        Light3d::glow(9).lumens(6000),
    ));
    hearth(all);
    furniture(all, boards);
    shelves(all);
    let ceiling = Color::rgb(1.0, 0.86, 0.68);
    slab(all, [360, 5, -120], [70, 55, 110], WOOD);
    all.spawn((
        at([260, 262, -100]).facing(vec3(0, -1, 0)),
        Model::sphere(0.07).material(Material::glowing(ceiling)),
        Light3d::cone(ceiling, 5, Angle::degrees(90)).lumens(350),
    ));
    person(
        all,
        Color::rgb(0.62, 0.4, 0.3),
        [120, 5, 90],
        [100, 0, 0],
        8,
    );
}

/// A closed room of plaster with a door on the Sun's side, shelves, a crate, a ball and somebody
/// who walks about.
pub fn build_doorway(mut entities: Entities<'_>) {
    let all = &mut entities;
    let boards = Material::matte(WOOD).roughness(0.35);
    slab(all, [0, 0, 0], [900, 5, 715], boards);
    slab(all, [0, 270, 0], [900, 15, 715], PLASTER);
    // The back wall, with a doorway in it.
    slab(all, [-290, 0, -350], [310, 270, 15], PLASTER);
    slab(all, [210, 0, -350], [470, 270, 15], PLASTER);
    slab(all, [-80, 210, -350], [110, 60, 15], PLASTER);
    slab(all, [0, 0, 350], [900, 270, 15], PLASTER);
    slab(all, [-440, 0, 0], [15, 270, 715], PLASTER);
    slab(all, [440, 0, 0], [15, 270, 715], PLASTER);
    // The door shuts against the wall's outer face and is a hand wider than its opening. It stands
    // open from the first picture on.
    let door = Door {
        hinge: at([-140, 2, -360]).position,
        wide: cm(120),
    };
    all.spawn((
        door.open(Angle::degrees(Door::WIDEST)),
        Model::cuboid(cm(120), cm(212), cm(5))
            .standing()
            .material(WOOD),
        door,
    ));
    shelves(all);
    slab(all, [-300, 5, -60], [80; 3], Color::hex(0xa1_2a_1e));
    all.spawn((
        at([-190, 40, 60]),
        Model::sphere(0.35).material(Material::matte(Color::hex(0xe6_e2_d8)).roughness(0.4)),
    ));
    person(all, Color::hex(0x3c_4f_7a), [90, 5, -60], [110, 0, 0], 8);
}

fn hearth(entities: &mut Entities<'_>) {
    let stone = Color::hex(0x4a_46_42);
    slab(entities, [-410, 0, -100], [60, 120, 30], stone);
    slab(entities, [-410, 0, 100], [60, 120, 30], stone);
    slab(entities, [-410, 120, 0], [70, 20, 240], stone);
    slab(
        entities,
        [-405, 5, 0],
        [40, 10, 110],
        Color::hex(0x1c_14_10),
    );
    entities.spawn((
        at([-405, 28, 0]),
        Model::sphere(0.17).material(Material::glowing(FIRE)),
        Light3d::glow(7).lumens(900),
        Flame,
    ));
}

/// A rug, a table with a lamp and a cup, and two chairs.
fn furniture(entities: &mut Entities<'_>, boards: Material) {
    slab(entities, [-80, 5, 0], [300, 2, 200], Color::hex(0x6e_1f_28));
    slab(entities, [-60, 74, -100], [170, 6, 90], boards);
    for (x, z) in [(-135, -135), (15, -135), (-135, -65), (15, -65)] {
        slab(entities, [x, 5, z], [7, 69, 7], WOOD);
    }
    for x in [-100, -10] {
        slab(entities, [x, 42, -20], [42, 5, 42], WOOD);
        slab(entities, [x, 47, -1], [42, 50, 4], WOOD);
        for (dx, dz) in [(-18, -18), (18, -18), (-18, 18), (18, 18)] {
            slab(entities, [x + dx, 5, dz - 20], [4, 37, 4], WOOD);
        }
    }
    slab(
        entities,
        [-20, 80, -115],
        [5, 22, 5],
        Material::metal(Color::GOLD),
    );
    entities.spawn((
        at([-20, 110, -115]),
        Model::sphere(0.09).material(Material::glowing(WARM)),
        Light3d::glow(6).lumens(450),
    ));
    entities.spawn((
        at([-100, 80, -95]),
        Model::cylinder(0.045, 0.1)
            .standing()
            .material(Material::matte(Color::WHITE).roughness(0.15)),
    ));
}

fn shelves(entities: &mut Entities<'_>) {
    const COVERS: [u32; 5] = [0x7a_2e_22, 0x2e_4a_66, 0x4d_5e_2f, 0x8a_6b_34, 0x3d_2f_4a];
    slab(entities, [240, 5, -339], [160, 200, 5], WOOD);
    for shelf in 0..4 {
        let up = 30 + 50 * shelf;
        slab(entities, [240, up, -325], [160, 4, 40], WOOD);
        for book in 0..9 {
            let high = 24 + (book * 7 + shelf * 5) % 9;
            let cover = COVERS[(book * 3 + shelf).unsigned_abs() as usize % COVERS.len()];
            let cover = Color::hex(cover);
            slab(
                entities,
                [172 + 16 * book, up + 4, -320],
                [10, high, 18],
                cover,
            );
        }
    }
}
