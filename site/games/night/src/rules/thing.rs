//! What walks the corridor.

use super::house::{DOOR, GROUND, PACE, ROOMS, ROUND};
use super::{Door, Found, Happened, Hours, PEOPLE, Sleeper};
use thrum::prelude::*;

pub const BEASTS: Layer = Layer::new("beasts");
/// It stoops under a lintel, so it is no taller to the walls than a doorway lets through.
const TALL: Num = num(1.95);

const COLD: Color = Color::rgb(0.42, 0.95, 0.72);
const ANGRY: Color = Color::rgb(1.0, 0.16, 0.08);

#[derive(Data, Copy)]
pub enum Mood {
    /// On its round.
    Walking,
    /// It heard something and goes to see.
    Curious,
    /// It has seen you, and stands for a moment before it comes.
    Rising,
    Hunting,
    /// It lost you and looks for you.
    Searching,
    /// It has you.
    Stooping,
}

impl Mood {
    /// Whether its lamp and its eyes burn red.
    pub fn is_red(self) -> bool {
        matches!(self, Mood::Rising | Mood::Hunting | Mood::Stooping)
    }
}

#[derive(Component)]
pub struct Thing {
    pub mood: Mood,
    /// How long until it comes, once it has seen you.
    rising: Timer,
    /// The door it stands before, and when that gives way.
    door: Option<Entity>,
    gives: Timer,
    pounded: bool,
    stride: Num,
    /// Which foot is next, for the legs that nobody sees.
    pub left: bool,
}

/// Its foot comes down.
#[derive(Event)]
pub struct Tread {
    pub at: Vec3,
    pub running: bool,
}

/// What glows on it: the lamp it carries, and its eyes.
#[derive(Component)]
pub struct Lamp;
/// An arm: 1 is the left, -1 the right.
#[derive(Component)]
pub struct Arm(pub Num);
#[derive(Component)]
pub struct Head;

prefabs! {
    pub const THING: Prefab = "thing";
    const HEAD: Prefab = "thing-head";
    const LEFT_ARM: Prefab = "thing-left-arm";
    const RIGHT_ARM: Prefab = "thing-right-arm";
}


pub fn prefabs(mut game: Game) -> Game {
    let cloth = Material::matte(Color::hex(0x0d0c10)).roughness(0.95);
    let rag = Material::matte(Color::hex(0x161418)).roughness(0.9);
    let skin = Material::matte(Color::hex(0x8f8a7a)).roughness(0.55);
    let thing = Thing {
        mood: Mood::Walking,
        rising: Timer::IDLE,
        door: None,
        gives: Timer::IDLE,
        pounded: false,
        stride: Num::ZERO,
        left: false,
    };
    let hang = Rot3::about(Vec3::X, Angle::degrees(180));
    let mut def = PrefabDef::new((
        Collider3d::capsule(0.33, TALL).standing().on(BEASTS),
        Model::cone(0.2, 1.8).standing().material(cloth),
        Walker3d::new().walks(1.25).runs(3.4).on(GROUND),
        Senses3d::of(PEOPLE).sight(15, Angle::degrees(100)).remembers(seconds(8)),
        Sound::looping(crate::art::sounds::BREATH).radius(9.0).volume(0.8),
        thing,
    ))
    // Shoulders that stoop, and a neck that reaches forward.
    .child((Transform3d::at(0, 1.6, -0.02), Model::sphere(0.2).size(0.5, 0.3, 0.3).material(cloth)))
    .child((Transform3d::at(0, 1.72, 0.03), Model::sphere(0.2).size(0.34, 0.26, 0.34).material(cloth)))
    .child((
        Transform3d::at(0, 1.66, -0.06).rotated(Rot3::about(Vec3::X, Angle::degrees(-58))),
        Model::capsule(0.045, 0.36).standing().material(skin),
    ));
    // Rags hang from the shoulders almost to the floor, no two as long.
    for i in 0..17 {
        let around = Angle::turns(Num::from(i) / 17).direction_xz();
        let long = num(1.12) + num(0.09) * ((i * 5) % 6);
        let flare = Rot3::about(vec3(-around.z, 0, around.x), Angle::degrees(6 + (i * 3) % 4));
        let top = vec3(around.x * num(0.2), 1.62, around.z * num(0.12));
        let strip = Model::capsule(num(0.034) + num(0.008) * (i % 3), long).standing();
        let colour = if i % 3 == 0 { rag } else { cloth };
        def = def.child((Transform3d::from(top).rotated(flare * hang), strip.material(colour)));
    }
    for side in [1, -1] {
        let shoulder = Transform3d::at(num(-0.24) * side, 1.6, -0.03).rotated(hang);
        let arm = PrefabDef::new((shoulder, Model::capsule(0.03, 1.02).standing().material(rag), Arm(Num::from(side))));
        // Fingers as long as a hand should be.
        let arm = (-1..=2).fold(arm, |arm, i| {
            let spread = Rot3::about(Vec3::Z, Angle::degrees(i * 7 - 3));
            let finger = Model::capsule(0.0085, 0.24).standing().material(skin);
            arm.child((Transform3d::at(num(0.014) * i - num(0.007), 0.98, 0).rotated(spread), finger))
        });
        game = game.prefab(if side == 1 { LEFT_ARM } else { RIGHT_ARM }, arm);
    }
    def = def.child(LEFT_ARM.at_point(vec3(-0.24, 1.6, -0.03))).child(RIGHT_ARM.at_point(vec3(0.24, 1.6, -0.03)));
    let lamp = (
        Transform3d::at(0.24, 0.86, -0.46),
        Model::sphere(0.05).size(0.075, 0.12, 0.075).material(Material::glowing(COLD)),
        Light3d::glow(9).lumens(170),
        Lamp,
    );
    def = def
        .child(lamp)
        .child(HEAD.at_point(vec3(0, 1.88, -0.33)));
    game.prefab(HEAD, head(skin, cloth)).prefab(THING, def)
}

/// A long pale face with holes for eyes and a mouth that hangs open.
fn head(skin: Material, cloth: Material) -> PrefabDef {
    let hollow = Material::matte(Color::hex(0x010101)).roughness(1.0);
    let skull = Model::sphere(0.14).size(0.2, 0.34, 0.23).material(skin);
    let mut head = PrefabDef::new((Transform3d::ORIGIN, skull, Head));
    for (at, size, material) in [
        (vec3(0.045, 0.03, -0.085), [0.066, 0.085, 0.066], hollow),
        (vec3(-0.045, 0.03, -0.085), [0.066, 0.085, 0.066], hollow),
        // The mouth, and a jaw that has come down with it.
        (vec3(0, -0.115, -0.07), [0.075, 0.19, 0.08], hollow),
        (vec3(0, -0.175, -0.035), [0.12, 0.1, 0.13], skin),
        // A hood.
        (vec3(0, 0.03, 0.065), [0.29, 0.45, 0.27], cloth),
    ] {
        let [wide, high, deep] = size;
        let bit = Model::sphere(0.03).size(wide, high, deep).material(material);
        head = head.child((Transform3d::from(at), bit));
    }
    for x in [0.045, -0.045] {
        let eye = Model::sphere(0.0055).material(Material::glowing(COLD));
        head = head.child((Transform3d::at(x, 0.03, -0.122), eye, Lamp));
    }
    head
}

/// It stands at the far end when the night begins.
pub fn arrive(mut entities: Entities) {
    entities.spawn(THING.at_point(vec3(0, 0, -24.2)));
}

/// Behind the title it is nearer.
pub fn arrive_nearer(mut entities: Entities) {
    entities.spawn(THING.with(Transform3d::at(0, 0, -11)));
}

/// Behind the title it only walks up and down.
pub fn pace(mut things: Query<&mut Walker3d, With<Thing>>) {
    for walker in &mut things {
        walker.walk_round(PACE, seconds(2.5));
    }
}

/// What it wants. The first question with an answer wins.
pub fn mind(
    mut things: Query<(&mut Thing, &mut Walker3d, &mut Senses3d, &Transform3d)>,
    sleepers: Query<&Sleeper>,
    found: Res<Found>,
    mut happened: Emit<Happened>,
    tick: Tick,
) {
    let lit = sleepers.iter().any(|sleeper| sleeper.lit);
    let keys = found.count();
    for (thing, walker, senses, at) in &mut things {
        // It is drawn to the light: with the lantern shut it sees only what is near.
        *senses = senses.sight(if lit { num(11.0) + keys } else { num(3.5) }, Angle::degrees(100));
        *walker = walker.walks(num(1.2) + num(0.15) * keys).runs(num(3.15) + num(0.15) * keys);
        if thing.door.is_some() {
            continue;
        }
        let was = thing.mood;
        if let Some(you) = senses.sees() {
            if !matches!(was, Mood::Rising | Mood::Hunting) && you.since > seconds(0.3) {
                thing.mood = Mood::Rising;
                thing.rising.start(tick, seconds(if was == Mood::Searching { 0.35 } else { 0.9 }));
                happened.send(Happened::Noticed(at.position));
            }
            if thing.mood == Mood::Rising && thing.rising.running(tick) {
                walker.stop();
                walker.face(you.place);
            } else if matches!(thing.mood, Mood::Rising | Mood::Hunting) {
                thing.mood = Mood::Hunting;
                // To the place: sent to somebody, a walker stops a metre short of him.
                walker.run_to(you.place);
            }
        } else if let Some(you) = senses.lost() {
            if was == Mood::Hunting {
                happened.send(Happened::LostYou(at.position));
            }
            thing.mood = Mood::Searching;
            walker.running().search(you, 5);
        } else if let Some(noise) = senses.heard() {
            thing.mood = Mood::Curious;
            walker.search(noise, 2);
        } else {
            thing.mood = Mood::Walking;
            walker.walk_round(if keys >= 2 { ROOMS } else { ROUND }, seconds(1.6));
        }
    }
}

/// It walks up to a shut door and opens it, or breaks in.
pub fn open_doors(
    mut things: Query<(&mut Thing, &mut Walker3d, &Transform3d)>,
    mut doors: Query<(Entity, &mut Door)>,
    mut noises: Emit<Happened>,
    tick: Tick,
) {
    for (thing, walker, at) in &mut things {
        if let Some(door) = thing.door.and_then(|door| doors.get_mut(door)).map(|(_, door)| door) {
            walker.stop();
            let hard = matches!(thing.mood, Mood::Hunting | Mood::Searching);
            if hard && !thing.pounded && thing.gives.left(tick) < seconds(0.7) {
                thing.pounded = true;
                noises.send(Happened::DoorPounded(door.middle()));
            }
            if thing.gives.finished(tick) && !door.wanted {
                door.push_from(at.position);
                noises.send(Happened::DoorOpened(door.middle()));
            }
            if door.open > 0.7 {
                thing.door = None;
            }
            continue;
        }
        let ahead = walker.velocity().normalized_or_zero();
        for (entity, door) in &mut doors {
            let away = door.middle() - at.position;
            let away = vec3(away.x, 0, away.z);
            // It has to be going through the door, and not past it.
            let through = door.through();
            let aside = (away - through * away.dot(through)).length();
            let into = ahead.dot(through) * away.dot(through).sign();
            if door.open < 0.7 && away.length() < 1.1 && aside < 0.7 && into > 0.5 {
                let hard = matches!(thing.mood, Mood::Hunting | Mood::Searching);
                thing.door = Some(entity);
                thing.pounded = false;
                thing.gives.start(tick, seconds(if hard { 1.5 } else { 0.5 }));
                if hard {
                    noises.send(Happened::DoorPounded(door.middle()));
                }
            }
        }
    }
}

/// Its steps, which are heard before it is seen.
pub fn tread(mut things: Query<(&mut Thing, &Walker3d, &Transform3d)>, mut treads: Emit<Tread>, tick: Tick) {
    for (thing, walker, at) in &mut things {
        let velocity = walker.velocity();
        thing.stride += vec3(velocity.x, 0, velocity.z).length() * tick.dt();
        let running = walker.is_running();
        if thing.stride > if running { num(1.25) } else { num(0.85) } {
            thing.stride = Num::ZERO;
            thing.left = !thing.left;
            treads.send(Tread { at: at.position, running });
        }
    }
}

pub fn catch(
    things: Query<(&Transform3d, &Thing)>,
    sleepers: Query<(Entity, &Transform3d), With<Sleeper>>,
    space: Space3d,
    mut hours: PhaseMut<Hours>,
    mut happened: Emit<Happened>,
) {
    for (at, thing) in &things {
        for (me, you) in &sleepers {
            let near = at.position.distance(you.position) < if thing.mood == Mood::Hunting { num(1.05) } else { num(0.8) };
            let chest = Vec3::UP * num(1.2);
            let between = space.ray(at.position + chest, you.position + chest).except(me).on((GROUND, DOOR)).first_hit();
            if near && between.is_none() {
                happened.send(Happened::Caught);
                hours.go_to(Hours::Caught);
                return;
            }
        }
    }
}

/// It bends over you.
pub fn loom(
    mut things: Query<(&mut Transform3d, &mut Walker3d, &mut Thing)>,
    mut sleepers: Query<(&Transform3d, &mut Sleeper)>,
) {
    for (at, walker, thing) in &mut things {
        thing.mood = Mood::Stooping;
        walker.stop();
        for (you, sleeper) in &mut sleepers {
            sleeper.lit = false;
            let ahead = you.rotation.forward();
            at.teleport(you.position + ahead * num(1.08));
            at.face(-ahead);
        }
    }
}

/// At dawn it stands in the open door and comes no farther.
pub fn watch_from_the_door(mut entities: Entities) {
    entities.spawn(THING.with(Transform3d::at(0.05, 0, -0.55).turned_y(Angle::degrees(180))));
}

/// The lamp and the eyes burn red while it hunts.
pub fn redden(
    things: Query<&Thing>,
    mut glows: Query<&mut Model, With<Lamp>>,
    mut lights: Query<&mut Light3d, With<Lamp>>,
) {
    let angry = things.iter().any(|thing| thing.mood.is_red());
    for model in &mut glows {
        *model = model.material(Material::glowing(if angry { ANGRY } else { COLD }));
    }
    for light in &mut lights {
        light.lumens = if angry { num(260.0) } else { num(170.0) };
    }
}
