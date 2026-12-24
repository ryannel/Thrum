//! Everything that changes the world: the island, walking, the embers, the sea and the beacon.

use thrum::prelude::*;

use crate::art;

/// What a player can do.
#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    #[label("Walk")]
    pub go: Stick,
    #[bind(Key::Space, Pad::SOUTH, Touch::button("Jump"))]
    pub jump: Button,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -50.0..=30.0)]
    pub look: Aim,
}

/// How the hero moves. `thrum tools` changes these while the game runs, and `thrum playtest`
/// compares them.
#[derive(Settings)]
pub struct Feel {
    /// Metres a second. The run in `assets/person.py` covers five of them; much faster, and the legs hurry.
    #[slider(1.0..=6.0, default = 5.0, label = "Walking speed")]
    pub speed: Num,
    /// Metres a second, upward, as a jump begins.
    #[slider(4.0..=14.0, default = 8.0, label = "Jump")]
    pub jump: Num,
}

/// How quickly the hero picks up speed, in metres a second, each second.
const HASTE: Num = num(25.0);
/// Metres a second, each second.
const GRAVITY: Num = num(22.0);

/// What a walker stands on and walks into.
const GROUND: Layer = Layer::new("ground");

const SAND: Color = Color::hex(0xf0cf9a);
const CORAL: Color = Color::hex(0xe2694a);
const ROSE: Color = Color::hex(0xf2a488);
const CREAM: Color = Color::hex(0xfff0d8);
const LEAF: Color = Color::hex(0x2f7d62);
const TEAL: Color = Color::hex(0x1f9d95);
const FIRE: Color = Color::hex(0xff8a1f);

/// The island's blocks. Each rises out of the sea: the middle of its top in x and z, how wide and
/// deep it is, how high its top is, and its colour.
const BLOCKS: [(f32, f32, f32, f32, f32, Color); 12] = [
    // The beach, and the terrace over it.
    (0.0, 9.0, 9.0, 7.0, 0.6, SAND),
    (0.0, 0.0, 9.0, 6.0, 2.4, ROSE),
    // Over a gap to the right, then up behind.
    (8.5, -1.0, 5.0, 5.0, 3.2, CORAL),
    (8.5, -8.0, 5.0, 4.0, 5.0, ROSE),
    // Stepping stones back to the left, each a jump higher.
    (4.0, -9.5, 2.2, 2.2, 5.6, CREAM),
    (0.4, -11.0, 2.2, 2.2, 6.4, TEAL),
    // The beacon's terrace, and the pillars behind it.
    (-5.6, -12.0, 7.0, 7.0, 7.2, CORAL),
    (-8.2, -14.4, 1.2, 1.2, 11.4, CREAM),
    (-3.0, -14.4, 1.2, 1.2, 11.4, CREAM),
    // A garden for whoever looks around, and two rocks.
    (-8.0, 1.5, 4.0, 5.0, 1.5, TEAL),
    (-9.5, -4.0, 2.4, 2.4, 3.4, SAND),
    (12.5, 6.0, 2.0, 2.0, 1.2, CREAM),
];

/// Cypress trees: where each stands, and how tall it is.
const TREES: [(f32, f32, f32, f32); 6] = [
    (-3.4, 2.4, -1.8, 3.2),
    (-7.2, 1.5, 3.0, 2.6),
    (-9.2, 1.5, 0.4, 3.6),
    (10.2, 3.2, -2.6, 2.8),
    (3.4, 0.6, 11.4, 2.4),
    (-9.5, 3.4, -4.0, 2.2),
];

/// Where the embers hang, each over something to stand on.
pub const EMBERS: [[f32; 3]; 5] = [
    [3.2, 3.4, -1.6],
    [-8.0, 2.5, 1.5],
    [9.6, 4.2, -0.2],
    [8.5, 6.0, -8.6],
    [0.4, 7.4, -11.0],
];

/// How long the lit beacon is looked at before a jump climbs again.
pub const REST: Seconds = Seconds::lit(2.0);

const START: Vec3 = Vec3::lit(0.0, 0.6, 10.6);
/// Where the beacon's bowl stands.
pub const BEACON: Vec3 = Vec3::lit(-5.6, 7.2, -13.2);

/// The player's character.
#[derive(Component, Default)]
pub struct Hero {
    pub velocity: Vec3,
    /// Runs while a jump may start: on the ground, and a moment after its edge.
    footing: Timer,
    /// Where the sea gives the hero back.
    pub safe: Vec3,
}

#[derive(Component)]
pub struct Ember;

/// How the climb goes.
#[derive(Resource, Default)]
pub struct Climb {
    pub embers: u32,
    /// When the beacon was lit.
    pub lit: Option<Seconds>,
}

/// Something to hear.
#[derive(Event)]
pub enum Heard {
    Jump,
    Ember,
    Splash,
    Beacon,
}

prefabs! {
    const HERO: Prefab<Hero> = "hero";
}

/// The hero: a person that `assets/person.py` writes. The figure walks as the rules move it.
pub fn prefabs(game: Game) -> Game {
    let body = Collider3d::capsule(0.32, 1.7).standing();
    let hero = (Model::new(art::PERSON), Figure::new().on(GROUND), body);
    game.prefab(HERO, PrefabDef::new(hero))
}

/// The rules of the island.
pub fn island(scene: &mut Scene) {
    scene.resource(Climb::default());
    scene.on_enter((build, scatter));
    scene.players().spawn(hero).control(walk);
    scene.rules((take_embers, fall_in, light_the_beacon, again));
}

/// The level. What is added here is solid and drawn.
fn build(mut level: LevelMut3d) {
    let mut block = |x: Num, z: Num, width: Num, depth: Num, top: Num, color: Color| {
        let block = Model::cuboid(width, top + 2, depth)
            .standing()
            .material(color);
        level.add(block, vec3(x, -2, z), GROUND);
    };
    for (x, z, width, depth, top, color) in BLOCKS {
        block(num(x), num(z), num(width), num(depth), num(top), color);
    }
    // Two flights of stairs. A walk climbs steps of up to 0.3 m.
    for step in 1..=5 {
        let (back, up) = (num(0.5) * step, num(0.3) * step);
        block(
            num(0.0),
            num(5.75) - back,
            num(3.0),
            num(0.5),
            num(0.6) + up,
            CREAM,
        );
        block(
            num(8.5),
            num(-3.25) - back,
            num(2.4),
            num(0.5),
            num(3.2) + up,
            CREAM,
        );
    }
    for (x, y, z, height) in TREES {
        let tree = Model::cone(num(height) / 5, height)
            .standing()
            .material(LEAF);
        level.add(tree, vec3(x, y, z), GROUND);
    }
    let lintel = Model::cuboid(7.4, 1, 1.6).material(CREAM);
    level.add(lintel, vec3(-5.6, 11.9, -14.4), GROUND);
    let bowl = Model::cylinder(0.8, 0.9)
        .standing()
        .material(Material::metal(Color::GOLD));
    level.add(bowl, BEACON, GROUND);
    // Far away, and only to look at.
    for (x, z, size) in [
        (-60, -90, 14),
        (45, -120, 20),
        (90, -60, 9),
        (-110, -30, 16),
    ] {
        let rock = Model::cone(size, size)
            .standing()
            .material(Color::hex(0x6f8fa6));
        level.place(rock, vec3(x, -1, z));
    }
}

fn scatter(mut entities: Entities) {
    for [x, y, z] in EMBERS {
        let ember = Model::sphere(0.22).material(Material::glowing(FIRE).glow(0.5));
        entities.spawn((Transform3d::at(x, y, z), ember, Ember));
    }
}

fn hero() -> impl Spawn {
    HERO.with(Hero {
        safe: START,
        ..Hero::default()
    })
    .at_point(START)
}

/// Walk where the player looks, climb steps, jump and fall.
fn walk(
    hero: &mut Hero,
    at: &mut Transform3d,
    body: &Collider3d,
    walk: &Walk,
    feel: Res<Feel>,
    level: Level3d,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    let way = walk.look.walk(walk.go);
    if way != Vec3::ZERO {
        at.face(way);
    }
    // A body takes a moment to pick up speed and to lose it.
    let run = vec3(hero.velocity.x, 0, hero.velocity.z);
    let run = run + (way * feel.speed - run).clamp_length(HASTE * tick.dt());
    hero.velocity = vec3(run.x, hero.velocity.y - GRAVITY * tick.dt(), run.z);
    if walk.jump.pressed && hero.footing.running(tick) {
        hero.velocity.y = feel.jump;
        hero.footing.clear();
        heard.send(Heard::Jump);
    }

    let moved = level
        .move_shape(at.position, body, hero.velocity * tick.dt())
        .on(GROUND);
    at.follow(&moved);
    hero.velocity = moved.slide(hero.velocity);
    if moved.on_floor() {
        hero.footing.start(tick, seconds(0.1));
    }
}

fn take_embers(
    mut heroes: Query<(&mut Hero, &Transform3d)>,
    embers: Query<(Entity, &Transform3d), With<Ember>>,
    mut entities: Entities,
    mut climb: ResMut<Climb>,
    mut heard: Emit<Heard>,
) {
    for (hero, at) in &mut heroes {
        for (ember, place) in &embers {
            let chest = at.position + Vec3::UP * num(0.8);
            if chest.distance(place.position) < 1 && entities.despawn(ember) {
                climb.embers += 1;
                hero.safe = at.position;
                heard.send(Heard::Ember);
            }
        }
    }
}

/// The sea is not solid. It gives the hero back where the last ember was.
fn fall_in(mut heroes: Query<(&mut Hero, &mut Transform3d)>, mut heard: Emit<Heard>) {
    for (hero, at) in &mut heroes {
        if at.position.y < num(-0.8) {
            at.teleport(hero.safe);
            hero.velocity = Vec3::ZERO;
            heard.send(Heard::Splash);
        }
    }
}

/// With every ember in hand, a touch lights the beacon.
fn light_the_beacon(
    heroes: Query<&Transform3d, With<Hero>>,
    mut entities: Entities,
    mut climb: ResMut<Climb>,
    mut heard: Emit<Heard>,
    tick: Tick,
) {
    let near = heroes.iter().any(|at| at.position.distance(BEACON) < 2);
    if near && climb.embers == EMBERS.len() as u32 && climb.lit.is_none() {
        climb.lit = Some(tick.in_scene());
        heard.send(Heard::Beacon);
        let flame = Model::cone(0.55, 2.2)
            .standing()
            .material(Material::glowing(FIRE).glow(0.5));
        entities.spawn((Transform3d::from(BEACON + Vec3::UP * num(0.9)), flame));
    }
}

/// Once it burns, a jump starts the climb again.
fn again(input: Inputs<Walk>, climb: Res<Climb>, tick: Tick, mut scenes: Scenes) {
    let rested = climb.lit.is_some_and(|lit| tick.in_scene() > lit + REST);
    if rested && input.any(|walk| walk.jump.pressed) {
        scenes.go_to(());
    }
}
