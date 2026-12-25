//! The valley, its water and its trees, whoever walks there, and the lanterns.

use thrum::prelude::*;

use crate::art;

/// What a player can do.
#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    #[label("Walk")]
    pub go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -40.0..=25.0)]
    pub look: Aim,
}

/// The ground, and what else a walker stands on.
const GROUND: Layer = Layer::new("ground");
/// The trunks.
const TREES: Layer = Layer::new("trees");
const LAND: Noise = Noise::new(23);

/// The middle of the lake.
const LAKE: (i32, i32) = (0, -46);
/// Where the walk begins, on the south shore with the lake ahead.
pub const START: (i32, i32) = (5, 16);
const CABIN: (i32, i32) = (-17, 25);
/// The lanterns, in the order of a walk round the lake to the left.
pub const LANTERNS: [(i32, i32); 6] = [(-6, 10), (-52, -14), (-63, -66), (-22, -106), (40, -94), (60, -30)];

pub const LAMPLIGHT: Color = Color::hex(0xff_b45c);

#[derive(Component, Default)]
pub struct Walker {
    fall: Num,
}

#[derive(Component)]
pub struct Lantern {
    pub lit: bool,
}

/// How the evening goes.
#[derive(Resource, Default)]
pub struct Evening {
    pub lit: u32,
    /// When the last lantern was lit.
    pub done: Option<Seconds>,
}

#[derive(Event)]
pub enum Heard {
    Lit(Vec3),
    All,
}

prefabs! {
    const WALKER: Prefab<Walker> = "walker";
}

/// The walker is the person of the `3d` template, whom `assets/person.py` writes.
pub fn prefabs(game: Game) -> Game {
    let body = Collider3d::capsule(0.32, 1.7).standing();
    game.prefab(WALKER, PrefabDef::new((Model::new(art::PERSON), Figure::new().on(GROUND), body)))
}

/// A bowl with the lake in its bottom and hills all round it, which open to the north-east for the river.
fn height(x: Num, z: Num) -> Num {
    let from = vec3(x - LAKE.0, 0, z - LAKE.1).length();
    let hollow = (Num::ONE - from * from / 2_900).max(Num::ZERO) * 7;
    let away = ((from - 58) / 150).clamp(0, 1);
    let hills = LAND.hills(x, z, 130) * 9 + LAND.hills(z, x, 46) * 2;
    let (east, north) = (x - LAKE.0, LAKE.1 - z);
    let (along, across) = ((east + north) * num(0.7), ((east - north) * num(0.7)).abs());
    let open = (Num::ONE - across / 80).max(Num::ZERO) * (along / 40).clamp(0, 1);
    let rise = away * away * (3 - 2 * away) * (Num::ONE - open * num(0.8));
    LAND.hills(x, z, 34) * num(0.35) - hollow + rise * (30 + hills)
}

/// The ground before any water cuts it: grass with flowers in it, the wood's floor, and rock on the steep.
pub fn land() -> Terrain {
    Terrain::shaped(512, 1, height)
        .material(SoilAsset::GRASS)
        .soil(Soil::new(SoilAsset::GRASS).patchy(26, 0.35).grass(0.55).flowers(Color::hex(0xf2_e6_c8), 5))
        .soil(Soil::new(SoilAsset::GRASS).patchy(40, 0.3).grass(0.6).dry(0.6))
        .soil(Soil::new(SoilAsset::MUD).patchy(15, 0.12))
        .soil(Soil::new(SoilAsset::ROCK).steep(30, 40).repeats(4))
        .shore(SoilAsset::GRAVEL)
}

fn pine() -> Plants {
    let needles = |width: Num, tall: Num, green: u32| Model::cone(width, tall).standing().material(Color::hex(green));
    Plants::of(Model::cylinder(0.3, 4).material(Color::hex(0x4d_3a_2d)))
        .with(needles(num(2.1), num(4.6), 0x24_44_2c), vec3(0, num(1.7), 0))
        .with(needles(num(1.65), num(4.2), 0x2a_4e_31), vec3(0, num(4.4), 0))
        .with(needles(num(1.1), num(3.9), 0x31_58_36), vec3(0, num(7.0), 0))
}

fn birch() -> Plants {
    let round = |across: Num, green: u32| Model::sphere(across).material(Color::hex(green));
    Plants::of(Model::cylinder(0.24, 5).material(Color::hex(0xcf_c8_ba)))
        .with(round(num(2.1), 0x7c8a32), vec3(0, num(5.6), 0))
        .with(round(num(1.5), 0x939436), vec3(num(1.1), num(6.7), num(0.5)))
        .with(round(num(1.3), 0x6a7c2e), vec3(num(-1.0), num(6.3), num(-0.8)))
}

/// The rules of the walk.
pub fn lake(scene: &mut Scene) {
    scene.ground(land().on(GROUND));
    scene.weather(Weather::fair().cover(0.4).wind(vec3(-2, 0, num(1.5))));
    scene.resource(Evening::default());
    scene.on_enter((build, hang));
    scene.players().spawn(walker).control(walk);
    scene.rules(light);
}

/// Pour the lake and the river that feeds it, build the cabin, and plant round them.
fn build(mut level: LevelMut3d) {
    level.pour(Water::lake(LAKE).height(-0.9));
    level.pour(Water::river([(164, -206), (118, -166), (92, -122), (52, -88), (28, -66)]).width(7).depth(0.6));
    let foot = height(CABIN.0.into(), CABIN.1.into()) - num(0.5);
    let turned = |at: Vec3| Transform3d::from(at).turned_y(Angle::degrees(-28));
    let (x, z) = CABIN;
    let logs = Material::from(Color::hex(0x6b_4c_35));
    level.add(Model::cuboid(6, 3.4, 5).standing().material(logs), turned(vec3(x, foot, z)), GROUND);
    level.add(Model::cone(5, 2.8).standing().material(Color::hex(0x45_30_2a)), turned(vec3(x, foot + num(3.4), z)), GROUND);
    let clear = |plants: Plants| {
        LANTERNS.iter().fold(plants.keep_clear((2, 4), 20).keep_clear(CABIN, 9), |plants, place| plants.keep_clear(*place, 7))
    };
    level.plant(clear(pine().apart(9).solid(0.32, TREES)));
    level.plant(clear(birch().apart(13).solid(0.26, TREES).seed(4)));
}

/// Stand the lanterns round the lake.
fn hang(level: Level3d, mut entities: Entities) {
    for (x, z) in LANTERNS {
        let foot = level.ground_height(x, z).unwrap_or(Num::ZERO);
        let post = Model::cylinder(0.07, 2.1).standing().material(Color::hex(0x2c_2a_2a));
        entities.spawn((Transform3d::at(x, foot, z), post));
        let hood = Model::cone(0.26, 0.22).standing().material(Color::hex(0x2c_2a_2a));
        entities.spawn((Transform3d::at(x, foot + num(2.42), z), hood));
        entities.spawn((
            Transform3d::at(x, foot + num(2.26), z),
            Model::cuboid(0.24, 0.32, 0.24).material(Color::hex(0x3a_2c_22)),
            Lantern { lit: false },
        ));
    }
    let (x, z) = CABIN;
    let foot = level.ground_height(x, z - 5).unwrap_or(Num::ZERO);
    let window = Model::cuboid(1.1, 0.9, 0.06).material(Material::glowing(LAMPLIGHT).glow(3));
    let at = vec3(x, foot + num(1.5), z) + Rot3::about_y(Angle::degrees(-28)).rotate(vec3(0, 0, num(-2.54)));
    entities.spawn((Transform3d::from(at).turned_y(Angle::degrees(-28)), window, Light3d::glow(14).lumens(30_000)));
}

fn walker(level: Level3d) -> impl Spawn + use<> {
    let foot = level.ground_height(START.0, START.1).unwrap_or(Num::ZERO);
    WALKER.with(Walker::default()).at_point(vec3(START.0, foot, START.1))
}

/// Walk where the player looks. Water slows a wader and carries a swimmer.
fn walk(at: &mut Transform3d, walker: &mut Walker, body: &Collider3d, walk: &Walk, level: Level3d, tick: Tick) {
    let mut pace = walk.look.walk(walk.go) * num(5.0);
    if pace != Vec3::ZERO {
        at.face(pace);
    }
    walker.fall -= tick.dt() * 20;
    if let Some(water) = level.water(at.position) {
        let under = water.height - at.position.y;
        let drag = (under / 2).clamp(0, num(0.6));
        pace = pace * (Num::ONE - drag) + water.flow * drag;
        if under > num(1.2) {
            walker.fall = ((under - num(1.2)) * 3).min(num(1.5));
        }
    }
    let step = vec3(pace.x, walker.fall, pace.z) * tick.dt();
    let moved = level.move_shape(at.position, body, step).on((GROUND, TREES));
    if moved.on_floor() {
        walker.fall = Num::ZERO;
    }
    at.follow(&moved);
}

/// A lantern takes light from whoever comes near: one that burns takes the dark one's place.
fn light(
    walkers: Query<&Transform3d, With<Walker>>,
    lanterns: Query<(Entity, &Transform3d, &Lantern)>,
    mut entities: Entities,
    mut evening: ResMut<Evening>,
    mut heard: Emit<Heard>,
    tick: Tick,
) {
    for (dark, at, lantern) in &lanterns {
        if lantern.lit || !walkers.iter().any(|walker| walker.position.distance(at.position) < num(3.4)) {
            continue;
        }
        entities.despawn(dark);
        entities.spawn((
            *at,
            Model::cuboid(0.24, 0.32, 0.24).material(Material::glowing(LAMPLIGHT).glow(3)),
            Light3d::glow(30).lumens(90_000),
            Lantern { lit: true },
        ));
        evening.lit += 1;
        heard.send(Heard::Lit(at.position));
        if evening.lit == LANTERNS.len() as u32 {
            evening.done = Some(tick.in_scene());
            heard.send(Heard::All);
        }
    }
}
