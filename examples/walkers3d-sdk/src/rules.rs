//! The house, the square and the town: what stands in them, who walks there and what he is told.

mod manor;

pub(crate) use manor::manor;

use thrum::{SceneType, prelude::*};

/// What the player does.
#[derive(Actions)]
pub struct Walk {
    /// Across the ground.
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK)]
    pub go: Stick,
    /// Throws a crate the way he goes, or ahead.
    #[bind(Key::Space, Pad::SOUTH)]
    pub throw: Button,
}

pub(crate) const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");
const STALL: Mark = Mark::new("stall");
/// Where people stand in the shop.
const COUNTER: Mark = Mark::new("counter");

const SAND: Color = Color::hex(0xe0_b0_88);
const CLAY: Color = Color::hex(0xb8_60_4a);
const PLUM: Color = Color::hex(0x6d_50_78);
const STONE: Color = Color::hex(0xa8_a1_96);
const WOOD: Color = Color::rgb(0.72, 0.5, 0.28);

/// Walls, floors and beams of the house: the middle of the foot, and how wide, high and deep.
const BLOCKS: [([f32; 3], [f32; 3]); 18] = [
    // The outer walls, broken here and there.
    ([-13.0, 0.0, 0.0], [1.0, 4.5, 27.0]),
    ([13.0, 0.0, 4.0], [1.0, 5.5, 19.0]),
    ([13.0, 0.0, -9.5], [1.0, 3.2, 8.0]),
    ([-7.5, 0.0, 13.0], [10.0, 3.4, 1.0]),
    ([7.5, 0.0, 13.0], [10.0, 2.6, 1.0]),
    ([0.0, 0.0, 13.6], [5.0, 4.4, 1.0]),
    ([-8.5, 0.0, -13.0], [8.0, 6.0, 1.0]),
    ([8.5, 0.0, -13.0], [8.0, 4.2, 1.0]),
    // The gate tower at the far end: two legs, a beam and a back.
    ([-3.4, 0.0, -13.0], [2.2, 8.0, 3.0]),
    ([3.4, 0.0, -13.0], [2.2, 8.0, 3.0]),
    ([0.0, 6.2, -13.0], [4.6, 1.8, 2.6]),
    ([0.0, 0.0, -14.0], [4.6, 6.2, 0.6]),
    // The gallery on the left: its beam and its roof.
    ([-8.0, 3.4, -1.0], [0.9, 0.6, 17.0]),
    ([-10.4, 4.0, -1.0], [5.8, 0.3, 17.6]),
    // The terrace on the right, with a wall on it.
    ([9.5, 0.0, -3.0], [6.0, 1.5, 9.0]),
    ([8.6, 1.5, -5.6], [4.2, 2.6, 0.6]),
    // Two blocks to climb.
    ([-3.6, 0.0, 6.4], [1.4, 0.8, 1.4]),
    ([4.4, 0.0, 4.6], [1.2, 0.5, 1.2]),
];

/// Columns of the gallery and the court: where each stands, and how tall it is.
const COLUMNS: [([f32; 3], f32); 9] = [
    ([-8.0, 0.0, 7.0], 3.4),
    ([-8.0, 0.0, 3.0], 3.4),
    ([-8.0, 0.0, -1.0], 3.4),
    ([-8.0, 0.0, -5.0], 3.4),
    ([-8.0, 0.0, -9.0], 3.4),
    ([4.8, 0.0, 8.4], 2.2),
    ([4.8, 0.0, -9.4], 4.4),
    ([-3.6, 0.0, -8.4], 1.3),
    ([11.6, 1.5, 0.6], 3.0),
];

/// Where the visitor comes in.
const DOOR: Vec3 = Vec3::lit(0.0, 0.0, 10.5);
/// How long a wall stands across his way, and how long he then has peace.
const STANDS: u32 = 150;

/// The visitor's way through the house, kept in the world.
#[derive(Resource, Default)]
pub(crate) struct Tour {
    /// Places he has stood at.
    pub(crate) visited: u32,
    /// How many of them were up on the terrace.
    pub(crate) high: u32,
    /// Walls raised across his way.
    pub(crate) raised: u32,
    /// Ticks he had to wait, and ticks no way led where he was sent.
    pub(crate) waited: u32,
    pub(crate) shut_out: u32,
    wall: Option<LevelPiece>,
    turns: u32,
}

/// An upright body, broader across the shoulders than it is deep, so that it shows where it faces.
pub(crate) fn person(coat: Color) -> Model {
    Model::cylinder(0.25, 1.8)
        .size(num(0.5), num(1.8), num(0.28))
        .standing()
        .material(coat)
}

#[derive(Component)]
pub(crate) struct Visitor;

/// The house: a court with a gallery, a terrace up five steps, a fountain and a gate tower.
pub(crate) fn house(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(35.0, 215.0));
    scene.ground(Ground::flat().on(GROUND).material(STONE));
    scene.camera(Camera3d::looking_at([4.0, 22.0, 26.0], [0.0, 0.0, 0.0]));
    scene.on_enter((build_house, come_in));
    scene.rules((bar, visit, walkers3d::step, physics3d::step));
}

fn build_house(mut level: LevelMut3d<'_>) {
    for ([x, y, z], [width, height, depth]) in BLOCKS {
        let block = Model::cuboid(width, height, depth)
            .standing()
            .material(SAND);
        level.add(block, vec3(x, y, z), GROUND);
    }
    for step in 1..=5 {
        let tread = Model::cuboid(3, num(0.3) * step, 0.5)
            .standing()
            .material(CLAY);
        level.add(tread, vec3(9.5, 0, num(4.0) - num(0.5) * step), GROUND);
    }
    for ([x, y, z], height) in COLUMNS {
        let column = Model::cylinder(0.36, height).standing().material(SAND);
        level.add(column, vec3(x, y, z), GROUND);
    }
    let basin = Model::cylinder(2.4, 0.5).standing().material(CLAY);
    level.add(basin, Vec3::ZERO, GROUND);
}

fn come_in(mut entities: Entities<'_>) {
    entities.spawn((
        Transform3d::from(DOOR),
        Collider3d::capsule(0.35, 1.8).standing(),
        Body3d::kinematic(),
        person(PLUM),
        Walker3d::new().walks(1.4).runs(4),
        Visitor,
    ));
}

/// Raise a wall three metres before the visitor, and drop it again.
fn bar(
    mut level: LevelMut3d<'_>,
    visitors: Query<'_, (&Transform3d, &Walker3d), With<Visitor>>,
    mut tour: ResMut<'_, Tour>,
) {
    tour.turns += 1;
    if tour.turns < STANDS {
        return;
    }
    if let Some(wall) = tour.wall.take() {
        level.remove(wall);
        tour.turns = 0;
        return;
    }
    for (at, walker) in &visitors {
        let way = walker.velocity().normalized_or_zero();
        if way == Vec3::ZERO {
            continue;
        }
        // Nearly square to his way, so that its corners do not lie on whole centimetres.
        let place = at.position + way * 3 + vec3(0, 1, 0);
        let turned = Transform3d::from(place).facing(way);
        let wall = Model::cuboid(4, 2, 0.4).material(CLAY);
        tour.wall = Some(level.add(wall, turned, GROUND));
        tour.raised += 1;
        tour.turns = 0;
    }
}

/// Send the visitor somewhere else as soon as he has stood somewhere. He walks to every fifth place and
/// runs to the others.
fn visit(
    mut visitors: Query<'_, (&mut Walker3d, &Transform3d), With<Visitor>>,
    walkable: Walkable3d<'_>,
    mut random: Random,
    mut tour: ResMut<'_, Tour>,
) {
    for (walker, at) in &mut visitors {
        tour.waited += u32::from(walker.going() == Going::Waiting);
        tour.shut_out += u32::from(walker.going() == Going::NoWay);
        if walker.stood() > seconds(0.1) {
            if walker.arrived() {
                tour.visited += 1;
                tour.high += u32::from(at.position.y > 1.4);
            }
            let place = walkable.somewhere(DOOR, 40, &mut random);
            if tour.visited % 5 == 4 {
                walker.walk_to(place);
            } else {
                walker.run_to(place);
            }
        }
    }
}

/// How many people a scene has.
#[derive(Resource)]
pub(crate) struct People(pub(crate) u32);

/// Somebody who goes from stall to stall, or on his round through the manor.
#[derive(Component, Default)]
pub(crate) struct Shopper {
    /// Orders he has carried out, or doors he has opened.
    pub(crate) trips: u32,
}

/// The player's character.
#[derive(Component)]
pub(crate) struct Hero;

/// A thrown crate.
#[derive(Component)]
pub(crate) struct Crate;

/// Twelve stalls in a ring and a shop with one door of 1.2 m.
pub(crate) fn square(scene: &mut Scene) {
    lay_square(scene);
    scene.rules((shop, walkers3d::step, physics3d::step));
}

/// The square from the eyes of somebody who stands between two stalls.
#[derive(Scene)]
pub struct Street;

pub(crate) fn street(scene: &mut Scene<Street>) {
    lay_square(scene);
    scene.camera(Camera3d::looking_at([3.6, 1.7, 13.5], [-0.5, 1.2, 0.0]));
    scene.rules((shop, walkers3d::step, physics3d::step));
}

pub(crate) fn lay_square<S: SceneType>(scene: &mut Scene<S>) {
    scene.sky(Sky::clear().sun(35.0, 215.0));
    scene.ground(Ground::flat().on(GROUND).material(STONE));
    scene.camera(Camera3d::looking_at([0.0, 24.0, 26.0], [0.0, 0.0, 0.0]));
    scene.on_enter((build_square, fill));
    scene.players().spawn(hero).control(walk);
}

/// Where the shop's door is.
pub(crate) const SHOP_DOOR: Vec3 = Vec3::lit(0.0, 0.0, -24.0);

fn build_square(mut level: LevelMut3d<'_>) {
    for i in 0..12 {
        let out = Angle::turns(Num::from(i) / 12).direction_xz() * 14;
        let stall = Model::cuboid(3, 2.4, 2).standing().material(CLAY);
        level.add(stall, out, GROUND);
        level.set_mark(STALL, out * num(0.8));
    }
    let mut wall = |x: f32, z: f32, width: f32, depth: f32| {
        let wall = Model::cuboid(width, 2.8, depth).standing().material(SAND);
        level.add(wall, vec3(x, 0, z), GROUND);
    };
    wall(-3.8, -24.0, 6.4, 0.4);
    wall(3.8, -24.0, 6.4, 0.4);
    wall(-7.0, -30.0, 0.4, 12.4);
    wall(7.0, -30.0, 0.4, 12.4);
    wall(0.0, -36.2, 14.4, 0.4);
    level.set_mark(COUNTER, vec3(-4, 0, -31));
    level.set_mark(COUNTER, vec3(4, 0, -31));
}

fn fill(
    walkable: Walkable3d<'_>,
    people: Res<'_, People>,
    mut entities: Entities<'_>,
    mut random: Random,
) {
    const COATS: [u32; 6] = [
        0x33_4d_6e, 0x7a_3b_3b, 0x4f_6b_45, 0x8a_72_4a, 0x5b_4a_6e, 0x3a_3a_42,
    ];
    for _ in 0..people.0 {
        let place = walkable.somewhere(Vec3::ZERO, 20, &mut random);
        let toward = random.between(num(0.0), num(1.0));
        let coat = random.pick(&COATS).copied().unwrap_or(0);
        entities.spawn((
            Transform3d::from(place).facing(Angle::turns(toward).direction_xz()),
            Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE),
            Body3d::kinematic(),
            person(Color::hex(coat)),
            Walker3d::new().walks(random.between(num(1.1), num(1.6))),
            Shopper::default(),
        ));
    }
}

/// Send whoever has stood at a stall for four seconds to another one, or now and then to the shop.
pub(crate) fn shop(
    mut people: Query<'_, (Entity, &mut Walker3d, &mut Shopper)>,
    level: Level3d<'_>,
    random: Random,
) {
    let stalls: Vec<Vec3> = level.marks(STALL).collect();
    let counters: Vec<Vec3> = level.marks(COUNTER).collect();
    for (me, walker, shopper) in &mut people {
        if walker.stood() > seconds(4) {
            let mut random = random.for_entity(me);
            let shop = !counters.is_empty() && random.chance(num(0.025));
            if let Some(&place) = random.pick(if shop { &counters } else { &stalls }) {
                walker.walk_to(place);
                shopper.trips += 1;
            }
        }
    }
}

fn hero(_: Joined) -> impl Spawn {
    (
        Transform3d::at(0, 0, 18),
        Collider3d::capsule(0.35, 1.8).standing(),
        Body3d::kinematic(),
        person(Color::hex(0xff_9a_2e)),
        Hero,
    )
}

/// The player shoulders through whoever does not make way.
fn walk(
    at: &mut Transform3d,
    body: &Collider3d,
    walk: &Walk,
    me: Entity,
    space: Space3d<'_>,
    tick: Tick,
    mut entities: Entities<'_>,
) {
    let way = vec3(walk.go.x, 0, -walk.go.y) * 3;
    let step = (way + vec3(0, -4, 0)) * tick.dt();
    let moved = space
        .move_shape(at.position, body, step)
        .except(me)
        .on((GROUND, PEOPLE));
    at.follow(&moved);
    if way != Vec3::ZERO {
        *at = at.facing(way);
    }
    if walk.throw.pressed {
        let ahead = at.rotation.forward();
        let hand = at.position + ahead * num(0.9) + vec3(0, 1.3, 0);
        throw(&mut entities, hand, ahead * 11 + vec3(0, 2, 0));
    }
}

/// Eighty houses in a grid, and people who go from corner to corner.
pub(crate) fn town(scene: &mut Scene) {
    lay_town(scene);
    scene.rules((shop, walkers3d::step, physics3d::step));
}

pub(crate) fn lay_town(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(35.0, 215.0));
    scene.ground(Ground::flat().on(GROUND).material(STONE));
    scene.camera(Camera3d::looking_at([0.0, 60.0, 90.0], [0.0, 0.0, 0.0]));
    scene.level_shapes(512);
    scene.on_enter((build_town, settle));
    scene.players().spawn(hero).control(walk);
}

fn build_town(mut level: LevelMut3d<'_>) {
    // A piece at each corner says how far the town reaches.
    for (x, z) in [(-100, -100), (100, -100), (-100, 100), (100, 100)] {
        level.add_box(vec3(x, 0.5, z), vec3(1, 1, 1), GROUND);
    }
    for index in 0..80 {
        let (column, row) = (index % 10, index / 10);
        let at = vec3(column * 20 - 90, 0, row * 24 - 84);
        // Three walls and a door in the fourth.
        for (x, z, width, depth) in [
            (0.0, -5.0, 10.0, 0.4),
            (-5.0, 0.0, 0.4, 10.0),
            (5.0, 0.0, 0.4, 10.0),
            (-2.9, 5.0, 4.6, 0.4),
            (2.9, 5.0, 4.6, 0.4),
        ] {
            level.add_box(at + vec3(x, 1.5, z), vec3(width, 3, depth), GROUND);
        }
        level.set_mark(STALL, at);
        level.set_mark(STALL, at + vec3(8, 0, 10));
    }
}

fn settle(
    people: Res<'_, People>,
    level: Level3d<'_>,
    mut entities: Entities<'_>,
    mut random: Random,
) {
    let body = Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE);
    for _ in 0..people.0 {
        let mut along = || random.between(num(-95.0), num(95.0));
        // Nobody is put into a wall.
        let mut at = vec3(along(), 0, along());
        while level
            .touching(at + vec3(0, 0.35, 0), &body)
            .on(GROUND)
            .any()
        {
            at = vec3(along(), 0, along());
        }
        entities.spawn((
            Transform3d::from(at),
            body,
            person(PLUM),
            Walker3d::new(),
            Shopper::default(),
        ));
    }
}

/// Throw a crate at somebody, as a test or the filmed scene does.
pub(crate) fn throw(entities: &mut Entities<'_>, from: Vec3, velocity: Vec3) {
    entities.spawn((
        Transform3d::from(from),
        Collider3d::cuboid(0.6, 0.6, 0.6),
        Body3d::dynamic().density(200).moving(velocity),
        Model::cuboid(0.6, 0.6, 0.6).material(WOOD),
        Crate,
    ));
}
