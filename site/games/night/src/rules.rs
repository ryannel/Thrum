//! The world of The Long Corridor and everything that changes it.

pub mod house;
pub mod thing;

use house::{DOOR, GROUND};
use thrum::prelude::*;

pub const PEOPLE: Layer = Layer::new("people");
/// How high the eyes are over the floor.
pub const EYES: Num = num(1.58);
const REACH: Num = num(1.9);

// ---------------------------------------------------------------- the scenes

#[derive(Scene, Default)]
pub struct Title;

/// One attempt. Being caught begins the next.
#[derive(Scene)]
pub struct Night {
    pub number: u32,
    /// The time spent in the nights before it.
    pub before: Seconds,
}

#[derive(Scene)]
pub struct Morning {
    pub nights: u32,
    pub time: Seconds,
}

#[derive(Phase)]
pub enum Hours {
    Walking,
    Caught,
    Leaving,
}

pub fn title(scene: &mut Scene<Title>) {
    place(scene);
    scene.accepts::<Night>();
    scene.on_enter(thing::arrive_nearer);
    scene.rules((thing::pace, walkers3d::step, thing::tread));
}

pub fn night(scene: &mut Scene<Night>) {
    place(scene);
    scene.resource(Found::default());
    scene.on_enter((thing::arrive, light_the_lantern));
    scene.accepts::<Title>();
    scene.phases(Hours::Walking);
    scene.players().spawn(sleeper).control(walk).during(Hours::Walking);
    scene.rules((
        (carry, look_for, use_it, swing_doors),
        (thing::mind.during(Hours::Walking), thing::open_doors.during(Hours::Walking)),
        walkers3d::step,
        (thing::tread, thing::redden, thing::catch.during(Hours::Walking)),
    ));
    scene.phase(Hours::Caught).on_enter(thing::loom).lasts(seconds(2.8)).then_run(begin_again);
    scene.phase(Hours::Leaving).lasts(seconds(2.6)).then_run(come_out);
}

pub fn morning(scene: &mut Scene<Morning>) {
    place(scene);
    scene.accepts::<Night>();
    scene.accepts::<Title>();
    scene.on_enter((house::garden, thing::watch_from_the_door, open_the_front_door));
}

/// The same house behind every page.
fn place<S: thrum::SceneType>(scene: &mut Scene<S>) {
    scene.level_shapes(16_000);
    scene.on_enter((house::build, house::furnish));
}

fn begin_again(night: Res<Night>, tick: Tick, mut scenes: Scenes) {
    scenes.go_to(Night { number: night.number + 1, before: night.before + tick.in_scene() });
}

fn come_out(night: Res<Night>, tick: Tick, mut scenes: Scenes) {
    scenes.go_to(Morning { nights: night.number, time: night.before + tick.in_scene() });
}

fn open_the_front_door(mut doors: Query<(&mut Door, &mut Transform3d, &Usable)>) {
    for (door, at, usable) in &mut doors {
        if *usable == Usable::FrontDoor {
            door.swing = -Num::ONE;
            door.open = Num::ONE;
            *at = door.pose();
        }
    }
}

// ----------------------------------------------------------------- the player

#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    #[label("Walk")]
    pub go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -70.0..=70.0)]
    pub look: Aim,
    #[bind(Key::E, Mouse::LEFT, Pad::SOUTH, Touch::button("Use"))]
    #[label("Use")]
    pub reach: Button,
    #[bind(Key::F, Mouse::RIGHT, Pad::WEST, Touch::button("Lantern"))]
    #[label("Close the lantern")]
    pub shutter: Button,
    #[bind(Key::Shift, Pad::LEFT_TRIGGER)]
    #[label("Run")]
    #[hold]
    pub run: Button,
}

#[derive(Component)]
pub struct Sleeper {
    fall: Num,
    /// How far they have come since the last step was heard.
    stride: Num,
    /// Whether the lantern's shutter is open.
    pub lit: bool,
    /// What they could use from where they stand.
    pub sees: Option<Entity>,
}

/// Somebody has set a foot down.
#[derive(Event)]
pub struct Footfall {
    pub at: Vec3,
    pub running: bool,
}

/// What else can be heard or felt.
#[derive(Event)]
pub enum Happened {
    DoorOpened(Vec3),
    DoorClosed(Vec3),
    DoorPounded(Vec3),
    Locked(Vec3),
    Took(KeyKind),
    Unlocked(Vec3),
    Read,
    Shutter(bool),
    Noticed(Vec3),
    LostYou(Vec3),
    Caught,
}

fn sleeper() -> impl Spawn {
    let sleeper = Sleeper { fall: Num::ZERO, stride: Num::ZERO, lit: true, sees: None };
    (Transform3d::from(house::START), Collider3d::capsule(0.3, 1.75).standing().on(PEOPLE), sleeper)
}

/// The bed is behind you, and the door out is to the right: the camera turns with it too.
pub const FIRST_LOOK: Num = num(-72.0);

/// The look, turned to where a night begins.
pub fn looking(walk: &Walk) -> Aim {
    Aim::of(walk.look.yaw + Angle::degrees(FIRST_LOOK), walk.look.pitch)
}

#[derive(Params)]
struct Ground<'t> {
    space: Space3d<'t>,
    noises: ResMut<'t, Noises3d>,
    tick: Tick,
}

fn walk(
    me: Entity,
    at: &mut Transform3d,
    body: &Collider3d,
    sleeper: &mut Sleeper,
    walk: &Walk,
    mut ground: Ground,
    mut footfalls: Emit<Footfall>,
    mut happened: Emit<Happened>,
) {
    let dt = ground.tick.dt();
    let speed = if walk.run.held { num(3.7) } else { num(2.1) };
    sleeper.fall -= dt * 20;
    let velocity = looking(walk).walk(walk.go) * speed + Vec3::UP * sleeper.fall;
    let moved = ground.space.move_shape(at.position, body, velocity * dt).except(me).on((GROUND, DOOR));
    let before = at.position;
    at.follow(&moved);
    at.rotation = Rot3::about_y(looking(walk).yaw);
    sleeper.fall = moved.slide(velocity).y;

    sleeper.stride += before.distance(at.position);
    let step = if walk.run.held { num(1.25) } else { num(0.82) };
    if sleeper.stride > step {
        sleeper.stride = Num::ZERO;
        ground.noises.make(at.position, if walk.run.held { 9 } else { 2 });
        footfalls.send(Footfall { at: at.position, running: walk.run.held });
    }
    if walk.shutter.pressed {
        sleeper.lit = !sleeper.lit;
        happened.send(Happened::Shutter(sleeper.lit));
    }
}

// ---------------------------------------------------------------- the lantern

/// What you hold. A frame function shows it before the eye.
#[derive(Component)]
pub enum Held {
    /// It hangs from its ring and swings.
    Lantern,
    /// The hand that holds the ring, which does not.
    Hand,
    /// The metal sleeve that shuts the flame in. It shows while the lantern is shut.
    Shutter,
}
/// The light of the lantern, in two parts: most of it leaves the flame, and the rest falls from over your other shoulder, so
/// that a wall right before the lantern does not burn out and your hand is not black.
#[derive(Component)]
pub struct Flame {
    share: Num,
    pub burns: bool,
}

const LANTERN_LIGHT: Color = Color::rgb(1.0, 0.62, 0.28);

prefabs! {
    pub const LANTERN: Prefab = "lantern";
    pub const HAND: Prefab = "hand";
}

fn light_the_lantern(mut entities: Entities) {
    entities.spawn(LANTERN.at_point(house::START));
    entities.spawn(HAND.at_point(house::START));
}

/// A lantern hangs from its ring, which is where it turns, and its glass is a hand's length below.
fn lantern() -> PrefabDef {
    let iron = Material::metal(Color::hex(0x6b5f50)).roughness(0.4);
    let glass = num(-0.135);
    let mut lantern = PrefabDef::new((Transform3d::ORIGIN, Model::sphere(0.004).material(iron), Held::Lantern));
    for (model, up) in [
        (Model::cone(0.05, 0.045), -0.055),
        (Model::cylinder(0.052, 0.008), -0.08),
        (Model::cylinder(0.05, 0.022), -0.195),
        (Model::cylinder(0.014, 0.03), -0.025),
    ] {
        lantern = lantern.child((Transform3d::at(0, up, 0), model.material(iron)));
    }
    for quarter in 0..4 {
        let out = Angle::turns(Num::from(quarter) / 4 + num(0.125)).direction_xz() * num(0.043);
        let bar = Model::cylinder(0.0048, 0.11).material(iron);
        lantern = lantern.child((Transform3d::from(out + Vec3::UP * glass), bar));
    }
    for i in 0..18 {
        // Short links that overlap make a ring.
        let turn = Angle::turns(Num::from(i) / 18).direction() * num(0.024);
        let bead = Model::sphere(0.0048).material(iron);
        lantern = lantern.child((Transform3d::at(turn.x, turn.y + num(0.012), 0), bead));
    }
    let candle = Model::cylinder(0.012, 0.03).material(Color::hex(0xd8cba8));
    lantern = lantern.child((Transform3d::at(0, -0.172, 0), candle));
    let shutter = Model::cylinder(0.037, 0.105).material(iron);
    lantern = lantern.child((Transform3d::at(0, glass, 0), shutter, Held::Shutter));
    // The flame itself is drawn by a frame function; this is its hot middle.
    let flame = Model::sphere(0.01).size(0.011, 0.034, 0.011).material(Material::glowing(LANTERN_LIGHT));
    let burning = Flame { share: num(0.65), burns: true };
    let falling = Flame { share: num(0.35), burns: false };
    lantern
        .child((Transform3d::at(0, glass, 0), flame, Light3d::glow(LIT_REACH), burning))
        .child((Transform3d::at(-0.65, 0.42, 0.75), Light3d::point(LANTERN_LIGHT, LIT_REACH), falling))
}

const LIT: Num = num(1100.0);
const LIT_REACH: Num = num(13.0);
const SHUT: Num = num(9.0);
const SHUT_REACH: Num = num(3.0);

/// The lantern goes where you go, and its flame follows the shutter.
fn carry(
    sleepers: Query<(&Transform3d, &Sleeper)>,
    mut held: Query<(&mut Transform3d, &Held)>,
    mut flames: Query<(&mut Light3d, &Flame)>,
    tick: Tick,
) {
    for (at, sleeper) in &sleepers {
        for (lantern, held) in &mut held {
            if *held != Held::Lantern {
                continue;
            }
            lantern.position = at.position + Vec3::UP * num(1.3) + at.rotation.forward() * num(0.3);
            lantern.rotation = at.rotation;
        }
        for (light, flame) in &mut flames {
            let (lumens, reach) = if sleeper.lit { (LIT, LIT_REACH) } else { (SHUT, SHUT_REACH) };
            let most = tick.dt() * 9;
            light.lumens = light.lumens.lerp(lumens * flame.share, most);
            light.reach = light.reach.lerp(reach, most);
        }
    }
}

// ---------------------------------------------------------------- using things

#[derive(Component)]
pub enum Usable {
    Door,
    FrontDoor,
    Key(KeyKind),
    Letter,
}

#[derive(Data, Copy)]
pub enum KeyKind {
    Brass,
    Bone,
    Iron,
}

impl KeyKind {
    pub const ALL: [KeyKind; 3] = [KeyKind::Brass, KeyKind::Bone, KeyKind::Iron];

    pub fn name(self) -> &'static str {
        match self {
            KeyKind::Brass => "Brass key",
            KeyKind::Bone => "Bone key",
            KeyKind::Iron => "Iron key",
        }
    }

    pub fn colour(self) -> Color {
        match self {
            KeyKind::Brass => Color::hex(0xe0a63c),
            KeyKind::Bone => Color::hex(0xe9e0c8),
            KeyKind::Iron => Color::hex(0x8fa0b4),
        }
    }

    pub fn prefab(self) -> Prefab {
        match self {
            KeyKind::Brass => house::BRASS_KEY,
            KeyKind::Bone => house::BONE_KEY,
            KeyKind::Iron => house::IRON_KEY,
        }
    }
}

/// The keys in your pocket.
#[derive(Resource, Default, Copy)]
pub struct Found {
    pub brass: bool,
    pub bone: bool,
    pub iron: bool,
}

impl Found {
    pub fn has(&self, kind: KeyKind) -> bool {
        match kind {
            KeyKind::Brass => self.brass,
            KeyKind::Bone => self.bone,
            KeyKind::Iron => self.iron,
        }
    }

    pub fn count(&self) -> i32 {
        KeyKind::ALL.into_iter().filter(|&kind| self.has(kind)).count() as i32
    }

    fn take(&mut self, kind: KeyKind) {
        match kind {
            KeyKind::Brass => self.brass = true,
            KeyKind::Bone => self.bone = true,
            KeyKind::Iron => self.iron = true,
        }
    }
}

fn hand() -> PrefabDef {
    let skin = Material::matte(Color::hex(0x5a3a2a)).roughness(0.6);
    let sleeve = Material::matte(Color::hex(0x2e3542)).roughness(0.95);
    // From the wrist the arm goes down, out to the right and back to you.
    let along = Rot3::facing(vec3(0.5, -0.8, 0.5)) * Rot3::about(Vec3::X, Angle::degrees(-90));
    let mut hand = PrefabDef::new((Transform3d::ORIGIN, Model::sphere(0.026).size(0.05, 0.036, 0.07).material(skin), Held::Hand));
    for (x, z) in [(-0.021, -0.026), (-0.007, -0.031), (0.008, -0.03), (0.021, -0.024)] {
        // Fingers close round the ring from above.
        let finger = Model::capsule(0.0085, 0.05).material(skin);
        hand = hand.child((Transform3d::at(x, -0.014, z).rotated(Rot3::about(Vec3::X, Angle::degrees(24))), finger));
    }
    let wrist = Model::capsule(0.0145, 0.13).standing().material(skin);
    let sleeve = Model::capsule(0.023, 0.6).standing().material(sleeve);
    hand.child((Transform3d::at(0.004, 0, 0.018).rotated(along), wrist))
        .child((Transform3d::at(0.035, -0.05, 0.072).rotated(along), sleeve))
}

/// Finds what you mean: the thing within reach that is nearest to the middle of the view.
fn look_for(
    mut sleepers: Query<(Entity, &mut Sleeper, &Transform3d, &Player)>,
    usables: Query<(Entity, &Usable, &Transform3d, Option<&Door>)>,
    input: Inputs<Walk>,
    space: Space3d,
) {
    for (me, sleeper, at, player) in &mut sleepers {
        let eye = at.position + Vec3::UP * EYES;
        let look = looking(input.of(*player));
        let (ahead, level) = (look.direction(), look.direction_xz());
        let mut best = num(0.72);
        sleeper.sees = None;
        for (entity, _, place, door) in &usables {
            // A door is meant by its leaf and by its doorway, and as it is as tall as you are only the way to it
            // counts, not whether you look up or down.
            let (places, ahead) = match door {
                Some(door) => ([place.position, door.middle()], level),
                None => ([place.position, place.position], ahead),
            };
            let mut away = Vec3::ZERO;
            let mut toward = Num::ZERO;
            for place in places {
                let way = if door.is_some() { vec3(place.x - eye.x, 0, place.z - eye.z) } else { place - eye };
                let near = way.length() < if door.is_some() { REACH } else { REACH + num(0.2) };
                let how = way.normalized_or_zero().dot(ahead);
                if near && how > toward {
                    (away, toward) = (way, how);
                }
            }
            // A small thing wins over the door behind it.
            if door.is_some() {
                toward -= num(0.1);
            }
            let hidden = space.ray(eye, eye + away * num(0.9)).except(me).except(entity).on(DOOR).first_hit();
            if toward > best && hidden.is_none() {
                best = toward;
                sleeper.sees = Some(entity);
            }
        }
    }
}

#[derive(Params)]
struct Hands<'t> {
    entities: Entities<'t>,
    found: ResMut<'t, Found>,
    noises: ResMut<'t, Noises3d>,
    hours: PhaseMut<'t, Hours>,
    happened: Emit<'t, Happened>,
}

fn use_it(
    sleepers: Query<(&Sleeper, &Transform3d, &Player)>,
    usables: Query<&Usable>,
    mut doors: Query<&mut Door>,
    input: Inputs<Walk>,
    mut hands: Hands,
) {
    if !hands.hours.is(Hours::Walking) {
        return;
    }
    for (sleeper, at, player) in &sleepers {
        if !input.of(*player).reach.pressed {
            continue;
        }
        let Some(target) = sleeper.sees else { continue };
        match usables.get(target) {
            Some(Usable::Door) => {
                if let Some(door) = doors.get_mut(target) {
                    let place = door.middle();
                    if door.wanted {
                        door.wanted = false;
                        hands.happened.send(Happened::DoorClosed(place));
                    } else {
                        door.push_from(at.position);
                        hands.happened.send(Happened::DoorOpened(place));
                    }
                    hands.noises.make(at.position, 4);
                }
            }
            Some(Usable::FrontDoor) => {
                if hands.found.count() == 3 {
                    hands.happened.send(Happened::Unlocked(house::FRONT_DOOR));
                    hands.hours.go_to(Hours::Leaving);
                    if let Some(door) = doors.get_mut(target) {
                        door.push_from(at.position);
                    }
                } else {
                    hands.noises.make(at.position, 6);
                    hands.happened.send(Happened::Locked(house::FRONT_DOOR));
                }
            }
            Some(&Usable::Key(kind)) => {
                hands.found.take(kind);
                hands.entities.despawn(target);
                hands.happened.send(Happened::Took(kind));
            }
            Some(Usable::Letter) => hands.happened.send(Happened::Read),
            None => {}
        }
    }
}

// ------------------------------------------------------------------- the doors

/// A leaf on its hinge. Its `Transform3d` follows from this.
#[derive(Component)]
pub struct Door {
    hinge: Vec3,
    /// The way the leaf lies when it is shut.
    shut: Angle,
    /// The side it swings to: 1 or -1.
    swing: Num,
    /// How far it is open, from 0 to 1.
    pub open: Num,
    /// Whether somebody wants it open.
    pub wanted: bool,
}

impl Door {
    pub fn new(hinge: Vec3, shut: Angle) -> Self {
        Door { hinge, shut, swing: Num::ONE, open: Num::ZERO, wanted: false }
    }

    pub fn pose(&self) -> Transform3d {
        let eased = self.open * self.open * (3 - self.open * 2);
        let rotation = Rot3::about_y(self.shut + Angle::degrees(eased * self.swing * 98));
        Transform3d::from(self.hinge + rotation.rotate(vec3(0.5, 1.045, 0))).rotated(rotation)
    }

    /// The middle of the doorway, at the height of the handle.
    pub fn middle(&self) -> Vec3 {
        self.hinge + Rot3::about_y(self.shut).rotate(vec3(0.5, 1.05, 0))
    }

    /// The way one walks through it.
    pub fn through(&self) -> Vec3 {
        Rot3::about_y(self.shut).rotate(Vec3::Z)
    }

    /// Open it away from somebody.
    pub fn push_from(&mut self, from: Vec3) {
        if self.open < 0.05 {
            let side = self.through().dot(from - self.hinge);
            self.swing = if side > 0 { Num::ONE } else { -Num::ONE };
        }
        self.wanted = true;
    }
}

fn swing_doors(mut doors: Query<(&mut Door, &mut Transform3d, &mut Collider3d)>, space: Space3d, tick: Tick) {
    for (door, at, body) in &mut doors {
        let before = door.open;
        let step = tick.dt() / num(0.55);
        door.open = if door.wanted { (door.open + step).min(1) } else { (door.open - step).max(0) };
        if door.open == before {
            continue;
        }
        // A door waits for somebody who stands in the doorway. Anybody beside it is only brushed by the leaf.
        if !door.wanted && space.within(door.middle(), num(0.45)).on((PEOPLE, thing::BEASTS)).any() {
            door.open = before;
        }
        *at = door.pose();
        // An open leaf stands in nobody's way. A walker plans through doors, and would wait behind the leaf for ever.
        *body = house::leaf(door.open < 0.6);
    }
}

pub fn prefabs(game: Game) -> Game {
    house::prefabs(game.prefab(LANTERN, lantern()).prefab(HAND, hand()))
}
