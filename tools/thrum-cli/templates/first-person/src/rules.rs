//! Everything that changes the world: the cloister, walking, throwing sparks and the lanterns.

use thrum::prelude::*;

/// What a player can do.
#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    #[label("Walk")]
    pub go: Stick,
    #[bind(Key::Space, Pad::SOUTH, Touch::button("Jump"))]
    pub jump: Button,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER, Touch::button("Throw"))]
    pub throw: Button,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -80.0..=80.0)]
    pub look: Aim,
}

/// Metres a second.
const SPEED: Num = num(5.0);
const JUMP: Num = num(6.5);
const THROW: Num = num(17.0);
/// Metres a second, each second.
const GRAVITY: Num = num(18.0);
/// How high the player's eyes are.
pub const EYES: Num = num(1.65);

/// What a walker stands on and a spark bounces off.
pub const STONE: Layer = Layer::new("stone");
const LANTERNS: Layer = Layer::new("lanterns");

const SAND: Color = Color::hex(0xe0b088);
const CLAY: Color = Color::hex(0xb8604a);
const PLUM: Color = Color::hex(0x6d5078);
const MOSS: Color = Color::hex(0x47705a);
const FIRE: Color = Color::hex(0xff9a2e);

/// Walls, floors and beams: the middle of the foot, and how wide, high and deep each is.
const BLOCKS: [([f32; 3], [f32; 3], Color); 19] = [
    // The outer walls, broken here and there.
    ([-13.0, 0.0, 0.0], [1.0, 4.5, 27.0], SAND),
    ([13.0, 0.0, 4.0], [1.0, 5.5, 19.0], SAND),
    ([13.0, 0.0, -9.5], [1.0, 3.2, 8.0], SAND),
    ([-7.5, 0.0, 13.0], [10.0, 3.4, 1.0], SAND),
    ([7.5, 0.0, 13.0], [10.0, 2.6, 1.0], SAND),
    ([0.0, 0.0, 13.6], [5.0, 4.4, 1.0], CLAY),
    ([-8.5, 0.0, -13.0], [8.0, 6.0, 1.0], SAND),
    ([8.5, 0.0, -13.0], [8.0, 4.2, 1.0], SAND),
    // The gate tower at the far end: two legs, a beam and a roof.
    ([-3.4, 0.0, -13.0], [2.2, 8.0, 3.0], CLAY),
    ([3.4, 0.0, -13.0], [2.2, 8.0, 3.0], CLAY),
    ([0.0, 6.2, -13.0], [4.6, 1.8, 2.6], CLAY),
    ([0.0, 0.0, -14.0], [4.6, 6.2, 0.6], PLUM),
    ([0.0, 8.0, -13.0], [10.0, 0.5, 4.0], PLUM),
    // The gallery on the left: its beam and its roof.
    ([-8.0, 3.4, -1.0], [0.9, 0.6, 17.0], CLAY),
    ([-10.4, 4.0, -1.0], [5.8, 0.3, 17.6], PLUM),
    // The terrace on the right, with a wall that hides something.
    ([9.5, 0.0, -3.0], [6.0, 1.5, 9.0], SAND),
    ([8.6, 1.5, -5.6], [4.2, 2.6, 0.6], CLAY),
    // Two blocks to climb.
    ([-3.6, 0.0, 6.4], [1.4, 0.8, 1.4], CLAY),
    ([4.4, 0.0, 4.6], [1.2, 0.5, 1.2], CLAY),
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

/// Cypress trees beyond the walls and in the corners.
const TREES: [([f32; 3], f32); 7] = [
    ([-17.0, 0.0, -9.0], 11.0),
    ([-16.5, 0.0, 2.0], 9.0),
    ([17.0, 0.0, -11.0], 12.0),
    ([17.5, 0.0, -3.0], 9.0),
    ([-7.5, 0.0, -18.0], 13.0),
    ([9.0, 0.0, -17.5], 10.0),
    ([10.8, 0.0, 10.6], 6.0),
];

/// Where the lanterns are, and how long the chain above each is.
pub const HANGING: [([f32; 3], f32); 8] = [
    ([-8.0, 2.5, 1.0], 0.9),
    ([-8.0, 2.5, -7.0], 0.9),
    ([-10.8, 2.7, -3.0], 1.3),
    ([0.0, 4.4, -12.4], 1.8),
    ([8.6, 3.0, -6.9], 1.4),
    ([11.6, 4.8, 0.6], 0.3),
    ([4.8, 4.7, -9.4], 0.3),
    ([4.8, 2.5, 8.4], 0.3),
];

/// How long the lit court is looked at before a jump begins another evening.
pub const REST: Seconds = Seconds::lit(2.0);

const START: Vec3 = Vec3::lit(0.0, 0.0, 10.5);

#[derive(Component, Default)]
pub struct Walker {
    pub velocity: Vec3,
    /// Runs while a jump may start: on the ground, and a moment after its edge.
    footing: Timer,
    throwing: Cooldown,
}

#[derive(Component, Default)]
pub struct Lantern {
    pub lit: bool,
}

/// What a player throws sparks with. Its own player sees it in the hand.
#[derive(Component)]
pub struct Lighter {
    pub owner: Player,
}

/// A thrown spark.
#[derive(Component)]
pub struct Spark {
    velocity: Vec3,
    dies: Timer,
}

/// How the evening goes.
#[derive(Resource, Default)]
pub struct Evening {
    pub lit: u32,
    /// When the last lantern was lit.
    pub done: Option<Seconds>,
}

/// Something to hear.
#[derive(Event)]
pub enum Heard {
    Throw { by: Player },
    Jump,
    Bounce,
    Light,
    Done,
}

prefabs! {
    const LANTERN: Prefab<Lantern> = "lantern";
    const LIGHTER: Prefab<Lighter> = "lighter";
}

/// A lantern: dark glass, with a metal cap and foot. A lighter: a brass pipe with an ember
/// at its mouth.
pub fn prefabs(game: Game) -> Game {
    let brass = Material::metal(Color::hex(0x8a6a3a));
    let glass = Model::sphere(0.24).material(Material::matte(Color::hex(0x2c3448)).roughness(0.2));
    game.prefab(
        LANTERN,
        // The collider is wider than the glass, so a near throw counts.
        PrefabDef::new((glass, Collider3d::sphere(0.55).on(LANTERNS)))
            .child((
                Transform3d::at(0, 0.2, 0),
                Model::lathe([[0.26, 0.0], [0.24, 0.03], [0.06, 0.16], [0.04, 0.24]])
                    .standing()
                    .material(brass),
            ))
            .child((
                Transform3d::at(0, -0.26, 0),
                Model::cylinder(0.14, 0.08).material(brass),
            )),
    )
    .prefab(
        LIGHTER,
        // The origin is where the hand is, and the pipe points ahead, along -z.
        PrefabDef::new((
            Model::cuboid(0.028, 0.11, 0.036)
                .rounded(0.008)
                .material(Material::wood(Color::hex(0x5a3423))),
            Light3d::point(FIRE, 3).lumens(30),
        ))
        .child((
            Transform3d::at(0, 0.065, -0.1),
            Model::lathe([[0.02, 0.0], [0.014, 0.05], [0.014, 0.27], [0.022, 0.3]])
                .hollow(0.004)
                .lying()
                .material(brass),
        ))
        .child((
            Transform3d::at(0, 0.065, -0.265),
            Model::sphere(0.032).material(Material::glowing(FIRE).glow(0.5)),
        )),
    )
}

/// The rules of the cloister.
pub fn cloister(scene: &mut Scene) {
    scene.resource(Evening::default());
    scene.on_enter((build, furnish));
    scene.players().spawn(walker).control(walk);
    scene.rules((throw, fly, count, again));
}

/// The level. What is added here is solid and drawn.
fn build(mut level: LevelMut3d) {
    for ([x, y, z], [width, height, depth], color) in BLOCKS {
        let block = Model::cuboid(width, height, depth)
            .standing()
            .material(Material::plaster(color).aged(0.4));
        level.add(block, vec3(x, y, z), STONE);
    }
    // Steps up to the terrace. A walk climbs steps of up to 0.3 m.
    let steps = Model::stairs(3, 1.5, 2.5, 6).standing();
    let clay = Material::stone(CLAY).aged(0.4);
    level.add(steps.material(clay), vec3(9.5, 0, 2.5), STONE);
    for ([x, y, z], height) in COLUMNS {
        let column = Model::cylinder(0.36, height).tapered(0.85).standing();
        let column = column.material(Material::plaster(SAND).aged(0.4));
        level.add(column, vec3(x, y, z), STONE);
    }
    for ([x, y, z], height) in TREES {
        let tree = Model::cone(num(height) / 6, height)
            .standing()
            .material(MOSS);
        level.add(tree, vec3(x, y, z), STONE);
    }
    for ([x, y, z], chain) in HANGING {
        level.place(
            Model::cylinder(0.02, chain).standing().material(PLUM),
            vec3(x, y, z),
        );
    }
    // The fountain in the middle.
    let basin = Model::cylinder(2.4, 0.5).hollow(0.3).rounded(0.08);
    level.add(basin.standing().material(clay), Vec3::ZERO, STONE);
    let water = Material::matte(Color::hex(0x2b8c96)).roughness(0.05);
    level.place(Model::cylinder(2.1, 0.02).material(water), vec3(0, 0.42, 0));
    let foot = Model::lathe([[0.7, 0.0], [0.35, 0.5], [0.3, 1.1], [0.55, 1.5]]).smooth();
    level.add(foot.standing().material(SAND), Vec3::ZERO, STONE);
    level.add(
        Model::sphere(0.55).material(Material::metal(Color::GOLD)),
        vec3(0, 2, 0),
        STONE,
    );
}

fn furnish(mut entities: Entities) {
    let owner = Player::FIRST;
    entities.spawn(LIGHTER.with(Lighter { owner }).at_point(START));
    for ([x, y, z], _) in HANGING {
        entities.spawn(LANTERN.with(Lantern::default()).at_point(vec3(x, y, z)));
    }
}

fn walker() -> impl Spawn {
    let body = Collider3d::capsule(0.35, 1.8).standing();
    (Transform3d::from(START), body, Walker::default())
}

/// Walk where the player looks, climb steps, jump and fall.
fn walk(
    walker: &mut Walker,
    at: &mut Transform3d,
    body: &Collider3d,
    walk: &Walk,
    level: Level3d,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    let run = walker.velocity.lerp(walk.look.walk(walk.go) * SPEED, 0.3);
    walker.velocity = vec3(run.x, walker.velocity.y - GRAVITY * tick.dt(), run.z);
    if walk.jump.pressed && walker.footing.running(tick) {
        walker.velocity.y = JUMP;
        walker.footing.clear();
        heard.send(Heard::Jump);
    }

    let moved = level
        .move_shape(at.position, body, walker.velocity * tick.dt())
        .on(STONE);
    at.follow(&moved);
    walker.velocity = moved.slide(walker.velocity);
    if moved.on_floor() {
        walker.footing.start(tick, seconds(0.1));
    }
}

/// Throw a spark where the player looks, a little up, and another while the button is down.
fn throw(
    mut walkers: Query<(&Player, &Transform3d, &mut Walker)>,
    input: Inputs<Walk>,
    tick: Tick,
    mut entities: Entities,
    mut heard: Emit<Heard>,
) {
    for (player, at, walker) in &mut walkers {
        let walk = input.of(*player);
        if walk.throw.held && walker.throwing.take(tick, seconds(0.3)) {
            let ahead = walk.look.direction();
            let right = walk.look.walk(Stick::RIGHT) * num(0.12);
            let hand = at.position + Vec3::UP * (EYES - num(0.1)) + right + ahead * num(0.3);
            let spark = Spark {
                velocity: ahead * THROW + Vec3::UP * 2,
                dies: Timer::after(tick, seconds(3)),
            };
            let glow = Model::sphere(0.09).material(Material::glowing(FIRE).glow(0.5));
            entities.spawn((Transform3d::from(hand).scaled(0.3), glow, spark));
            heard.send(Heard::Throw { by: *player });
        }
    }
}

/// Sparks fall, bounce off stone, and light the lantern they meet.
fn fly(
    mut sparks: Query<(Entity, &mut Transform3d, &mut Spark)>,
    mut lanterns: Query<(&mut Lantern, &mut Model)>,
    space: Space3d,
    mut entities: Entities,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    for (me, at, spark) in &mut sparks {
        spark.velocity.y -= GRAVITY / 2 * tick.dt();
        // It leaves the lighter as small as the ember and flares up on its way.
        at.scale = (at.scale + tick.dt() * 4).min(num(1.0));
        let to = at.position + spark.velocity * tick.dt();
        let path = space
            .sweep_sphere(at.position, to, 0.09)
            .on((STONE, LANTERNS));
        let Some(hit) = path.first_hit() else {
            at.position = to;
            if spark.dies.finished(tick) {
                entities.despawn(me);
            }
            continue;
        };
        if let Some((lantern, glass)) = hit.entity.and_then(|entity| lanterns.get_mut(entity)) {
            entities.despawn(me);
            if !lantern.lit {
                lantern.lit = true;
                *glass = glass.material(Material::glowing(FIRE).glow(0.5));
                heard.send(Heard::Light);
            }
        } else {
            let into = spark.velocity.dot(hit.normal);
            spark.velocity = (spark.velocity - hit.normal * into * 2) * num(0.6);
            heard.send(Heard::Bounce);
        }
    }
}

fn count(
    lanterns: Query<&Lantern>,
    mut evening: ResMut<Evening>,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    evening.lit = lanterns.iter().filter(|lantern| lantern.lit).count() as u32;
    if evening.lit == HANGING.len() as u32 && evening.done.is_none() {
        evening.done = Some(tick.in_scene());
        heard.send(Heard::Done);
    }
}

/// Once every lantern burns, a jump starts another evening.
fn again(input: Inputs<Walk>, evening: Res<Evening>, tick: Tick, mut scenes: Scenes) {
    let rested = evening
        .done
        .is_some_and(|done| tick.in_scene() > done + REST);
    if rested && input.any(|walk| walk.jump.pressed) {
        scenes.go_to(());
    }
}
