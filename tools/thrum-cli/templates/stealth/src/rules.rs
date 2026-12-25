//! Everything that changes the world: the court and its house, the thief, the guards and the bell.

use thrum::prelude::*;

use crate::art;

/// What a player can do.
#[derive(Actions)]
pub struct Sneak {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    pub go: Stick,
    #[bind(Key::Shift, Pad::LEFT_TRIGGER, Touch::button("Run"))]
    pub run: Button,
    #[bind(Key::Space, Mouse::LEFT, Pad::RIGHT_TRIGGER, Touch::button("Throw"))]
    pub throw: Button,
    #[bind(Key::E, Pad::WEST, Touch::button("Door"))]
    pub hand: Button,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -50.0..=30.0)]
    pub look: Aim,
}

/// How fast the thief goes, in metres a second. A walk makes no noise, and a run does.
const WALKS: Num = num(2.2);
const RUNS: Num = num(4.8);
/// How far the steps of a run are heard, in metres, and with a bell in the hand.
const STEPS: Num = num(9.0);
const RINGS: Num = num(16.0);
/// How far a pebble is heard where it lands, and how fast it is thrown.
const CLATTER: Num = num(14.0);
const THROW: Num = num(9.0);
/// Metres a second, each second.
const GRAVITY: Num = num(18.0);

/// How far a guard sees and how wide. His lantern shines on just that.
const SIGHT: (Num, f32) = (num(14.0), 100.0);
/// How long a guard looks at somebody before he is sure.
const SURE: Seconds = Seconds::lit(0.5);
/// How near he has to be to catch somebody.
const REACH: Num = num(1.4);

/// What people stand on and walk into, and the people whom guards look for.
pub const STONE: Layer = Layer::new("stone");
const THIEVES: Layer = Layer::new("thieves");

/// The guards' rounds: one in the court, one through the house.
const COURT: Mark = Mark::new("court");
const HOUSE: Mark = Mark::new("house");
const ROUNDS: [(Mark, [f32; 3]); 10] = [
    (COURT, [-8.0, 0.0, -11.0]),
    (COURT, [0.5, 0.0, -5.0]),
    (COURT, [4.5, 0.0, 6.5]),
    (COURT, [12.0, 0.0, 11.5]),
    (COURT, [-5.5, 0.0, 11.0]),
    (COURT, [-14.5, 0.0, 2.0]),
    (HOUSE, [12.2, 0.0, -8.4]),
    (HOUSE, [6.4, 0.0, -8.6]),
    (HOUSE, [0.8, 0.0, -8.4]),
    (HOUSE, [5.8, 0.0, -0.8]),
];

/// Where the way out of the court is, where the bell stands and where the thief begins.
pub const GATE: Vec3 = Vec3::lit(-10.5, 0.0, 14.0);
pub const BELL: Vec3 = Vec3::lit(13.4, 0.95, -10.6);
const START: Vec3 = Vec3::lit(-10.5, 0.0, 19.0);

/// What a thing is made of, and its colour.
type Made = (fn(Color) -> Material, Color);
const WALL: Made = (Material::stone, Color::hex(0xa39a94));
const HOUSE_WALL: Made = (Material::plaster, Color::hex(0xc9b8a0));
const TILE: Made = (Material::tiles, Color::hex(0x8a4a3a));
const WOOD: Made = (Material::planks, Color::hex(0x6b4a33));
const LEAF: Made = (Material::matte, Color::hex(0x2f5a46));
const WARM: Color = Color::hex(0xffb765);

/// Walls and what stands in the court: the middle of the foot, how wide, high and deep each is, and
/// what it is made of. Everything here is solid and drawn, so it hides whoever is behind it.
const BLOCKS: [([f32; 3], [f32; 3], Made); 34] = [
    // The court's walls, and the gate in the south one.
    ([0.0, 0.0, -14.0], [36.5, 3.0, 0.5], WALL),
    ([-18.0, 0.0, 0.0], [0.5, 3.0, 28.0], WALL),
    ([18.0, 0.0, 0.0], [0.5, 3.0, 28.0], WALL),
    ([-15.1, 0.0, 14.0], [6.2, 3.0, 0.5], WALL),
    ([4.6, 0.0, 14.0], [27.2, 3.0, 0.5], WALL),
    ([-12.3, 0.0, 14.0], [0.9, 3.9, 0.9], HOUSE_WALL),
    ([-8.7, 0.0, 14.0], [0.9, 3.9, 0.9], HOUSE_WALL),
    ([-10.5, 3.3, 14.0], [2.8, 0.5, 0.7], WOOD),
    // The house: its walls, with a doorway to the west and one to the south, and a beam over each.
    ([9.0, 0.0, -12.0], [12.4, 3.2, 0.4], HOUSE_WALL),
    ([15.0, 0.0, -7.5], [0.4, 3.2, 8.6], HOUSE_WALL),
    ([3.0, 0.0, -10.5], [0.4, 3.2, 2.6], HOUSE_WALL),
    ([3.0, 0.0, -5.4], [0.4, 3.2, 4.4], HOUSE_WALL),
    ([3.0, 2.3, -8.4], [0.4, 0.9, 1.6], WOOD),
    ([3.9, 0.0, -3.0], [2.2, 3.2, 0.4], HOUSE_WALL),
    ([10.9, 0.0, -3.0], [8.6, 3.2, 0.4], HOUSE_WALL),
    ([5.8, 2.3, -3.0], [1.6, 0.9, 0.4], WOOD),
    // Inside it, the room to the west, the passage to the east, and the bell's room behind that.
    ([9.5, 0.0, -9.0], [0.3, 3.2, 5.6], HOUSE_WALL),
    ([13.0, 0.0, -6.2], [3.7, 3.2, 0.3], HOUSE_WALL),
    ([9.0, 3.2, -7.5], [13.2, 0.25, 10.2], TILE),
    // A cupboard and a table in the west room.
    ([7.7, 0.0, -6.4], [0.7, 2.1, 1.8], WOOD),
    ([6.4, 0.0, -10.8], [2.0, 0.8, 0.9], WOOD),
    // Hedges as high as a man.
    ([-5.0, 0.0, -6.0], [0.9, 2.0, 7.0], LEAF),
    ([-0.5, 0.0, 3.5], [7.0, 2.0, 0.9], LEAF),
    ([8.0, 0.0, 4.0], [0.9, 2.0, 7.0], LEAF),
    ([-12.0, 0.0, -1.0], [5.0, 2.0, 0.9], LEAF),
    // Crates and a cart's load.
    ([2.5, 0.0, 10.5], [1.8, 1.9, 1.4], WOOD),
    ([13.5, 0.0, 8.0], [2.4, 1.9, 1.4], WOOD),
    ([-3.0, 0.0, 8.0], [1.5, 1.9, 1.5], WOOD),
    ([-14.8, 0.0, 8.5], [1.5, 1.9, 1.5], WOOD),
    ([-14.6, 0.0, 9.9], [1.0, 1.0, 1.0], WOOD),
    // The roof of the well, on two posts.
    ([-10.9, 0.0, 5.0], [0.2, 2.3, 0.2], WOOD),
    ([-8.1, 0.0, 5.0], [0.2, 2.3, 0.2], WOOD),
    ([-9.5, 2.3, 5.0], [3.4, 0.2, 2.2], TILE),
    // The plinth of the bell.
    ([13.4, 0.0, -10.6], [0.8, 0.95, 0.8], WALL),
];

/// The house's two double doors: the middle of each doorway, and how far it is turned.
const DOORS: [([f32; 3], i32); 2] = [([3.0, 0.0, -8.4], 90), ([5.8, 0.0, -3.0], 0)];
/// How wide and high one leaf is.
const DOOR: [f32; 2] = [0.8, 2.3];
/// How far a hand reaches.
const ARM: Num = num(1.7);

/// Cypress trees in the court and beyond its walls: where each stands, and how tall it is.
const TREES: [([f32; 2], f32); 11] = [
    ([-16.4, -12.4], 6.5),
    ([-16.4, -4.0], 5.0),
    ([-4.5, 12.6], 4.5),
    ([16.4, 0.5], 6.0),
    ([16.2, 12.4], 5.5),
    ([-1.5, -12.5], 6.0),
    ([-15.0, 17.5], 7.0),
    ([-5.5, 17.0], 6.0),
    ([-22.0, 6.0], 8.0),
    ([22.0, -9.0], 9.0),
    ([6.0, -18.0], 8.5),
];

/// Lamps: at the gate, over the south door, in the west room and in the bell's.
const LAMPS: [([f32; 3], f32); 4] = [
    ([-8.7, 4.05, 14.0], 9.0),
    ([5.8, 2.9, -2.6], 8.0),
    ([6.2, 2.9, -8.0], 7.0),
    ([13.4, 2.9, -9.0], 7.0),
];

/// How long the end of a night is looked at before the next one.
pub const REST: Seconds = Seconds::lit(2.5);

/// The player's character.
#[derive(Component, Default)]
pub struct Thief {
    velocity: Vec3,
    stepped: Cooldown,
    threw: Cooldown,
    /// The door he could open or shut from here.
    pub reaches: Option<Entity>,
}

/// A guard: the marks of his round, and what he thinks.
#[derive(Component)]
pub struct Guard {
    round: Mark,
    pub mood: Mood,
}

/// What a guard thinks, which the light of his lantern tells.
#[derive(Data, Copy, Default, Eq)]
pub enum Mood {
    /// He walks his round.
    #[default]
    Calm,
    /// He looks into something.
    Wary,
    /// He is after somebody.
    After,
}

/// What a guard holds before him.
#[derive(Component)]
pub struct Lantern;

#[derive(Component)]
pub struct Bell;

/// A thrown pebble, which makes a noise where it lands.
#[derive(Component)]
pub struct Pebble {
    velocity: Vec3,
    lies: Option<Timer>,
}

/// How the night goes: when each of these happened.
#[derive(Resource, Default)]
pub struct Night {
    pub carried: Option<Seconds>,
    pub caught: Option<Seconds>,
    pub away: Option<Seconds>,
}

impl Night {
    /// When it ended, well or badly.
    pub fn over(&self) -> Option<Seconds> {
        self.caught.or(self.away)
    }
}

/// Something to hear.
#[derive(Event)]
pub enum Heard {
    Step { loud: bool },
    Throw,
    Clatter,
    Door(Vec3, DoorUse),
    Bell,
    Caught,
    Away,
}

prefabs! {
    const GUARD: Prefab<Guard> = "guard";
    const LEAF_OF_A_DOOR: Prefab<Door3d> = "leaf";
    const BELL_ON_ITS_PLINTH: Prefab<Bell> = "bell";
}

/// A guard: a person who walks by himself, looks, listens, and holds a lantern before him.
pub fn prefabs(game: Game) -> Game {
    let (far, wide) = SIGHT;
    let guard = (
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::new(art::PERSON),
        Figure::new().on(STONE),
        Walker3d::new().walks(1.3).runs(4.2),
        Senses3d::of(THIEVES)
            .sight(far, Angle::degrees(wide))
            .remembers(seconds(10)),
    );
    let [wide, high] = DOOR;
    let leaf = (
        Model::cuboid(wide, high, 0.06)
            .standing()
            .material(Material::planks(WOOD.1)),
        Collider3d::cuboid(wide, high, 0.06).standing().on(STONE),
    );
    let lantern = (
        Transform3d::at(0.24, 1.15, -0.42).facing(vec3(0, -0.12, -1)),
        shine(Mood::Calm),
        Lantern,
    );
    let flame = (
        Transform3d::at(0.24, 1.15, -0.34),
        Model::sphere(0.07).material(Material::glowing(WARM).glow(0.5)),
    );
    let gold = Material::metal(Color::GOLD);
    let bell = Model::lathe([[0.21, 0.0], [0.15, 0.08], [0.12, 0.25], [0.03, 0.34]]).smooth();
    let ring = Model::ring(0.05, 0.02).lying().material(gold);
    game.prefab(GUARD, PrefabDef::new(guard).child(lantern).child(flame))
        .prefab(LEAF_OF_A_DOOR, PrefabDef::new(leaf))
        .prefab(
            BELL_ON_ITS_PLINTH,
            PrefabDef::new((bell.standing().material(gold),))
                .child((Transform3d::at(0, 0.37, 0), ring)),
        )
}

/// The rules of the court.
pub fn court(scene: &mut Scene) {
    scene.resource(Night::default());
    scene.on_enter((build, furnish));
    scene.players().spawn(thief).control(sneak);
    scene.rules((footsteps, throw, fly, carry, hand, guard, glare));
    scene.rules((doors3d::step, walkers3d::step, hear_doors));
    scene.rules((catch, away, again));
}

/// The level. What is added here is solid and drawn.
fn build(mut level: LevelMut3d) {
    for ([x, y, z], [width, height, depth], (made, color)) in BLOCKS {
        let block = Model::cuboid(width, height, depth)
            .standing()
            .material(made(color).aged(0.4));
        level.add(block, vec3(x, y, z), STONE);
    }
    for ([x, z], height) in TREES {
        let tree = Model::cone(num(height) / 6, height)
            .standing()
            .material(LEAF.1);
        level.add(tree, vec3(x, 0, z), STONE);
    }
    let well = Model::cylinder(1.1, 0.9).hollow(0.25).standing();
    level.add(
        well.material(Material::stone(WALL.1)),
        vec3(-9.5, 0, 5),
        STONE,
    );
    for (mark, [x, y, z]) in ROUNDS {
        level.set_mark(mark, vec3(x, y, z));
    }
}

fn furnish(mut entities: Entities) {
    entities.spawn(BELL_ON_ITS_PLINTH.with(Bell).at_point(BELL));
    for ([x, y, z], reach) in LAMPS {
        let lamp = Model::sphere(0.13).material(Material::glowing(WARM));
        entities.spawn((Transform3d::at(x, y, z), lamp, Light3d::glow(reach)));
    }
    hang(&mut entities);
    let [court, house] = [vec3(-8, 0, -11), vec3(12.2, 0, -8.4)];
    for (round, at) in [(COURT, court), (HOUSE, house)] {
        let mood = Mood::Calm;
        entities.spawn(GUARD.with(Guard { round, mood }).at_point(at));
    }
}

/// Two leaves in each doorway, which are one door.
fn hang(entities: &mut Entities) {
    for ([x, y, z], turned) in DOORS {
        let doorway = Transform3d::at(x, y, z).turned_y(Angle::degrees(turned));
        let leaves = [(-1, Door3d::swings()), (1, Door3d::swings().on_the_right())];
        for (side, door) in leaves {
            let mut place = doorway;
            place.position += doorway.rotation.rotate(vec3(num(DOOR[0]) / 2 * side, 0, 0));
            entities.spawn(LEAF_OF_A_DOOR.with(door).with(place));
        }
    }
}

fn thief() -> impl Spawn {
    (
        Transform3d::from(START),
        Collider3d::capsule(0.32, 1.7).standing().on(THIEVES),
        Model::new(art::PERSON),
        Figure::new().on(STONE),
        Thief::default(),
    )
}

/// Walk where the player looks, or run there.
fn sneak(
    thief: &mut Thief,
    me: Entity,
    at: &mut Transform3d,
    body: &Collider3d,
    sneak: &Sneak,
    night: Res<Night>,
    space: Space3d,
    tick: Tick,
) {
    let way = match night.caught {
        Some(_) => Vec3::ZERO,
        None => sneak.look.walk(sneak.go),
    };
    if way != Vec3::ZERO {
        at.face(way);
    }
    let speed = if sneak.run.held { RUNS } else { WALKS };
    // A body takes a moment to pick up speed and to lose it.
    let run = vec3(thief.velocity.x, 0, thief.velocity.z);
    let run = run + (way * speed - run).clamp_length(tick.dt() * 20);
    thief.velocity = vec3(run.x, thief.velocity.y - GRAVITY * tick.dt(), run.z);
    let moved = space
        .move_shape(at.position, body, thief.velocity * tick.dt())
        .except(me)
        .on(STONE);
    at.follow(&moved);
    thief.velocity = moved.slide(thief.velocity);
}

/// The steps of a run are heard, and more so when the bell rings with them.
fn footsteps(
    mut thieves: Query<(&Transform3d, &mut Thief)>,
    night: Res<Night>,
    tick: Tick,
    mut noises: ResMut<Noises3d>,
    mut heard: Emit<Heard>,
) {
    for (at, thief) in &mut thieves {
        let pace = vec3(thief.velocity.x, 0, thief.velocity.z).length();
        let loud = pace > WALKS + 1;
        let every = if loud { seconds(0.31) } else { seconds(0.5) };
        if pace > 1 && thief.stepped.take(tick, every) {
            heard.send(Heard::Step { loud });
            if loud {
                let carries = if night.carried.is_some() {
                    RINGS
                } else {
                    STEPS
                };
                noises.make(at.position, carries);
            }
        }
    }
}

/// Throw a pebble where the player looks, a little up.
fn throw(
    mut thieves: Query<(&Player, &Transform3d, &mut Thief)>,
    input: Inputs<Sneak>,
    night: Res<Night>,
    tick: Tick,
    mut entities: Entities,
    mut heard: Emit<Heard>,
) {
    for (player, at, thief) in &mut thieves {
        let sneak = input.of(*player);
        if sneak.throw.pressed && night.over().is_none() && thief.threw.take(tick, seconds(1)) {
            let ahead = sneak.look.walk(Stick::UP);
            let pebble = Pebble {
                velocity: ahead * THROW + Vec3::UP * 5,
                lies: None,
            };
            let hand = at.position + Vec3::UP * num(1.4) + ahead * num(0.4);
            let stone = Model::sphere(0.06).material(WALL.1);
            entities.spawn((Transform3d::from(hand), stone, pebble));
            heard.send(Heard::Throw);
        }
    }
}

/// A pebble falls, clatters where it lands and is gone a little later.
fn fly(
    mut pebbles: Query<(Entity, &mut Transform3d, &mut Pebble)>,
    level: Level3d,
    tick: Tick,
    mut entities: Entities,
    mut noises: ResMut<Noises3d>,
    mut heard: Emit<Heard>,
) {
    for (me, at, pebble) in &mut pebbles {
        if let Some(lies) = pebble.lies {
            if lies.finished(tick) {
                entities.despawn(me);
            }
            continue;
        }
        pebble.velocity.y -= GRAVITY * tick.dt();
        let to = at.position + pebble.velocity * tick.dt();
        let path = level.sweep_sphere(at.position, to, 0.06).on(STONE);
        let Some(hit) = path.first_hit() else {
            at.position = to;
            continue;
        };
        at.position = hit.mover_position + hit.normal * num(0.01);
        if hit.normal.y > num(0.5) {
            pebble.lies = Some(Timer::after(tick, seconds(4)));
        }
        let into = pebble.velocity.dot(hit.normal);
        pebble.velocity = (pebble.velocity - hit.normal * into * 2) * num(0.3);
        noises.make(at.position, CLATTER);
        heard.send(Heard::Clatter);
    }
}

/// The hand opens the door that the thief walks up to, and shuts an open one.
fn hand(
    mut thieves: Query<(&Player, &Transform3d, &mut Thief)>,
    input: Inputs<Sneak>,
    mut doors: Doors3d,
) {
    for (player, at, thief) in &mut thieves {
        let eyes = at.position + Vec3::UP * num(1.5);
        let door = doors.ahead(eyes, at.rotation.forward(), ARM);
        thief.reaches = door.as_ref().map(|(entity, _)| *entity);
        if input.of(*player).hand.pressed
            && let Some((_, door)) = door
        {
            door.toggle(at.position);
        }
    }
}

/// A door that is beaten on or flies open is heard by everybody but the one who does it.
fn hear_doors(used: Events<DoorUsed3d>, mut noises: ResMut<Noises3d>, mut heard: Emit<Heard>) {
    for used in used.read() {
        if matches!(used.how, DoorUse::Struck | DoorUse::Burst)
            && let Some(who) = used.by
        {
            noises.make_by(who, used.place, CLATTER);
        }
        heard.send(Heard::Door(used.place, used.how));
    }
}

/// Whoever reaches the bell takes it, and it hangs at his side from then on.
fn carry(
    thieves: Query<(Entity, &Transform3d), With<Thief>>,
    bells: Query<(Entity, &Transform3d), With<Bell>>,
    mut night: ResMut<Night>,
    mut entities: Entities,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    if night.carried.is_some() {
        return;
    }
    for (thief, at) in &thieves {
        for (bell, place) in &bells {
            let to = place.position - at.position;
            if vec3(to.x, 0, to.z).length() < num(1.3) {
                night.carried = Some(tick.in_scene());
                let side = Transform3d::at(-0.42, 0.55, -0.1);
                entities.attach(bell).to(thief).keep_local(side);
                heard.send(Heard::Bell);
                return;
            }
        }
    }
}

/// What a guard asks himself at every tick. The first question with an answer wins. On his round he shuts
/// doors behind him, and one who is after somebody kicks them in.
fn guard(mut guards: Query<(&mut Guard, &mut Walker3d, &Senses3d)>, night: Res<Night>) {
    for (guard, walker, senses) in &mut guards {
        guard.mood = if night.caught.is_some() {
            walker.stop();
            Mood::After
        } else if let Some(thief) = senses.sees() {
            if thief.since > SURE || thief.distance < 4 {
                walker.run_to(thief);
                Mood::After
            } else {
                walker.stop();
                walker.face(thief.place);
                Mood::Wary
            }
        } else if let Some(thief) = senses.lost() {
            walker.running().search(thief, 8);
            Mood::After
        } else if let Some(noise) = senses.heard() {
            walker.search(noise, 4);
            Mood::Wary
        } else {
            walker.walk_round(guard.round, seconds(2));
            Mood::Calm
        };
        *walker = match guard.mood {
            Mood::After => walker.forces_doors(seconds(1)),
            _ => walker.opens_doors(seconds(0.5)).shuts_doors(),
        };
    }
}

/// A lantern shines as far and as wide as its guard sees, amber when he is wary and red when he is
/// after somebody.
fn glare(
    guards: Query<&Guard>,
    mut lanterns: Query<(Entity, &mut Light3d), With<Lantern>>,
    family: Family,
) {
    for (lantern, light) in &mut lanterns {
        let guard = family.parent(lantern).and_then(|guard| guards.get(guard));
        *light = shine(guard.map_or(Mood::Calm, |guard| guard.mood));
    }
}

fn shine(mood: Mood) -> Light3d {
    let color = match mood {
        Mood::Calm => WARM,
        Mood::Wary => Color::hex(0xff8a1f),
        Mood::After => Color::hex(0xff2a14),
    };
    let (far, wide) = SIGHT;
    Light3d::cone(color, far, Angle::degrees(wide)).lumens(350)
}

/// A guard who sees somebody within his reach has caught him.
fn catch(
    guards: Query<&Senses3d, With<Guard>>,
    mut night: ResMut<Night>,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    let mut seen = guards.iter().filter_map(Senses3d::sees);
    if night.over().is_none() && seen.any(|thief| thief.distance < REACH) {
        night.caught = Some(tick.in_scene());
        heard.send(Heard::Caught);
    }
}

/// With the bell through the gate, the night is won.
fn away(
    thieves: Query<&Transform3d, With<Thief>>,
    mut night: ResMut<Night>,
    tick: Tick,
    mut heard: Emit<Heard>,
) {
    let out = thieves.iter().any(|at| at.position.z > GATE.z + 2);
    if out && night.carried.is_some() && night.over().is_none() {
        night.away = Some(tick.in_scene());
        heard.send(Heard::Away);
    }
}

/// Whoever is caught begins again by himself, and whoever got away when he throws.
fn again(input: Inputs<Sneak>, night: Res<Night>, tick: Tick, mut scenes: Scenes) {
    let rested = |since: Seconds| tick.in_scene() > since + REST;
    let asked = input.any(|sneak| sneak.throw.pressed);
    if night.caught.is_some_and(rested) || night.away.is_some_and(rested) && asked {
        scenes.go_to(());
    }
}
