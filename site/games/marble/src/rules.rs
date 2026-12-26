//! The world of Rollaway: the course, the ball, and every rule that changes them.

use crate::art;
use thrum::prelude::*;

pub const TRACK: Layer = Layer::new("track");
pub const THINGS: Layer = Layer::new("things");
pub const CHECKPOINTS: usize = 3;
pub const BEST: Slot = Slot::new("best");

const RADIUS: Num = num(0.5);
const GRAVITY: Num = num(-18.0);
/// What the hand can do: the push at rest, and the speed at which a push on the flat gives no more.
const PUSH: Num = num(17.0);
const TOP_SPEED: Num = num(13.0);
const HEAVY: Num = num(12.0);

const CREAM: Color = Color::hex(0xf3e9d8);
const SAND: Color = Color::hex(0xdcc9ab);
const TEAL: Color = Color::hex(0x2aa198);
const DEEP_TEAL: Color = Color::hex(0x1f7f7b);
const CORAL: Color = Color::hex(0xe5604a);
const ROCK: Color = Color::hex(0x8a6a5c);
const SUNNY: Color = Color::hex(0xf5b83d);

/// Where the ball stands at the start and after each checkpoint, on the floor.
pub const STARTS: [Vec3; CHECKPOINTS + 1] = [
    Vec3::lit(0.0, 0.0, 1.0),
    Vec3::lit(0.0, -5.0, -44.0),
    Vec3::lit(-26.0, -5.0, -44.0),
    Vec3::lit(-26.0, -5.0, -66.0),
];
pub const FINISH: Vec3 = Vec3::lit(-23.0, -13.0, -115.0);
const PLATE: Vec3 = Vec3::lit(-29.0, -5.0, -74.4);
const GATE: Vec3 = Vec3::lit(-23.0, -5.0, -76.0);

#[derive(Actions)]
pub struct Roll {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    pub push: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -35.0..=15.0)]
    pub look: Aim,
    #[bind(Key::R, Pad::WEST, Touch::button("Back"))]
    pub back: Button,
}

#[derive(Phase)]
pub enum Stage {
    Ready,
    Rolling,
    Done,
}

#[derive(Component)]
pub struct Ball {
    /// The way the course goes here, in degrees to the left of -z. The camera and the push share it.
    pub heading: Num,
    pub grounded: bool,
    /// The fall has been told, and the ball is on its way down.
    pub lost: bool,
}

#[derive(Component)]
pub struct Deck;

#[derive(Component)]
pub struct Crate;

/// The air, heard as the ball goes fast.
#[derive(Component)]
pub struct Wind;

#[derive(Component)]
pub struct Confetti;

/// A rubber post on the last slope.
#[derive(Component)]
pub struct Post;

#[derive(Component, Default)]
pub struct Plate {
    pub pressed: bool,
}

#[derive(Component, Default)]
pub struct Gate {
    pub open: Num,
}

/// A part of the wire that joins the plate to the gate.
#[derive(Component)]
pub struct Wire;

/// A disc or a post of a checkpoint, from 1.
#[derive(Component)]
pub struct Marker(pub u32);

#[derive(Resource, Default)]
pub struct Run {
    pub ticks: u32,
    pub reached: u32,
    pub falls: u32,
    pub record: bool,
    // The phase again, because a frame function cannot read a `Phase`.
    pub started: bool,
    pub done: bool,
}

/// The best time in ticks, or zero before the first finish.
#[derive(Save, Default)]
pub struct Best {
    pub ticks: u32,
}

#[derive(Data, Copy)]
pub enum Stuff {
    Stone,
    Wood,
    Iron,
    Rubber,
}

#[derive(Event)]
pub struct Bump {
    pub what: Stuff,
    pub post: Option<Entity>,
    pub at: Vec3,
    pub speed: Num,
}

#[derive(Event)]
pub struct Fell;

#[derive(Event)]
pub struct Reached(pub u32);

#[derive(Event)]
pub struct Finished;

#[derive(Event)]
pub struct PlateMoved(pub bool);

pub fn course(scene: &mut Scene) {
    scene.resource(Run::default());
    scene.physics3d(Physics3d::gravity(vec3(0, GRAVITY, 0)));
    scene.phases(Stage::Ready);
    scene.on_enter((build_track, build_gate_room, build_rock, place_things, place_posts));
    scene.players().spawn(ball).control(roll);
    scene.rules((sail, press, slide_gate, physics3d::step, listen));
    scene.rules((first_push.during(Stage::Ready), clock.during(Stage::Rolling)));
    scene.rules((checkpoints.during(Stage::Rolling), finish.during(Stage::Rolling), fall, tidy));
    scene.phase(Stage::Rolling);
    scene.phase(Stage::Done).on_enter(celebrate);
}

// ---------------------------------------------------------------------------------------------- the ball

fn ball(_: Joined) -> impl Spawn {
    (
        Transform3d::from(STARTS[0] + Vec3::UP * RADIUS),
        Model::new(art::models::BALL),
        Body3d::dynamic().mass(20).friction(0.9).bounce(0.45),
        Collider3d::sphere(RADIUS).on(THINGS),
        Ball { heading: Num::ZERO, grounded: true, lost: false },
        Sound::looping(art::sounds::ROLL).radius(60.0),
    )
}

#[derive(Params)]
struct Around<'t> {
    space: Space3d<'t>,
    stage: Phase<'t, Stage>,
    tick: Tick,
}

fn roll(me: Entity, at: &Transform3d, ball: &mut Ball, body: &mut Body3d, input: &Roll, around: Around) {
    let dt = around.tick.dt();
    let under = around.space.sweep_sphere(at.position, at.position - Vec3::UP * num(0.12), num(0.46));
    let under = under.on((TRACK, THINGS)).except(me).first_hit();
    ball.grounded = under.is_some();

    // In the air the view holds still, so a fall does not swing it round.
    if ball.grounded {
        let wanted = heading_at(at.position);
        ball.heading += (wanted - ball.heading) * (dt * num(2.6)).min(1);
    }

    let mut push = Rot3::about_y(Angle::degrees(ball.heading)).rotate(input.look.walk(input.push));
    if around.stage.is(Stage::Done) {
        push = Vec3::ZERO;
    }
    let flat = body.velocity() - body.floor_velocity();
    let flat = vec3(flat.x, 0, flat.z);
    let along = flat.dot(push);
    // The push fades as the ball nears its top speed that way, and bites harder against the way it goes.
    let strength = if along > 0 { (Num::ONE - along / TOP_SPEED).max(0) } else { num(1.35) };
    let grip = if ball.grounded { Num::ONE } else { num(0.3) };
    body.accelerate(push * (PUSH * strength * grip));
    if ball.grounded {
        // Hands off on the deck, the ball settles, so that a ride is a rest.
        let on_deck = under.is_some_and(|hit| hit.entity.is_some());
        let settle = around.stage.is(Stage::Done) || (on_deck && push == Vec3::ZERO);
        // A slow ball with no hand on it comes to rest instead of creeping off an edge.
        let slow = push == Vec3::ZERO && flat.length() < num(1.5);
        let drag = if settle { num(2.5) } else if slow { num(1.6) } else { num(0.35) };
        body.accelerate(flat * -drag);
    }
}

/// The way the course goes at a place, in degrees to the left.
fn heading_at(at: Vec3) -> Num {
    let bridge = at.z < -40 && at.z > -50 && at.x > -21;
    if bridge { num(90.0) } else { Num::ZERO }
}

// ---------------------------------------------------------------------------------------------- the machinery

/// The deck rests at one end, crosses in two, and rests at the other.
fn sail(mut decks: Query<&mut Transform3d, With<Deck>>, tick: Tick) {
    for at in &mut decks {
        let swing = (Angle::turns(tick.in_scene() / seconds(10)).cos() * num(1.6)).clamp(-1, 1);
        let eased = swing * (Num::from(3) - swing * swing) / 2;
        at.position = vec3(-26, num(-5.25), num(-56.5) + eased * num(5.0));
    }
}

fn press(
    mut plates: Query<(Entity, &mut Plate, &mut Transform3d)>,
    bodies: Query<&Body3d>,
    space: Space3d,
    mut moved: Emit<PlateMoved>,
) {
    for (me, plate, at) in &mut plates {
        let weight = space.touching(me).iter().filter_map(|found| bodies.get(found.entity));
        let weight = weight.fold(Num::ZERO, |sum, body| sum + body.mass_now());
        let pressed = weight > HEAVY;
        if pressed != plate.pressed {
            plate.pressed = pressed;
            moved.send(PlateMoved(pressed));
        }
        let height = PLATE.y + if pressed { num(-0.05) } else { num(0.03) };
        at.position.y = at.position.y.lerp(height, num(0.2));
    }
}

fn slide_gate(plates: Query<&Plate>, mut gates: Query<(&mut Transform3d, &mut Gate)>, tick: Tick) {
    let open = plates.iter().any(|plate| plate.pressed);
    for (at, gate) in &mut gates {
        let step = if open { tick.dt() } else { -tick.dt() };
        gate.open = (gate.open + step * num(1.1)).clamp(0, 1);
        at.position.y = GATE.y + num(1.0) - gate.open * num(2.3);
    }
}

fn listen(
    contacts: Events<Contact3d>,
    balls: Query<(), With<Ball>>,
    crates: Query<(), With<Crate>>,
    confetti: Query<(), With<Confetti>>,
    posts: Query<(), With<Post>>,
    mut bumps: Emit<Bump>,
) {
    for contact in contacts.read() {
        if contact.kind != ContactKind::Began || contact.sensor || contact.speed < num(0.8) {
            continue;
        }
        if contact.entities().any(|it| confetti.get(it).is_some()) {
            continue;
        }
        let wood = contact.entities().any(|it| crates.get(it).is_some());
        let ball = contact.entities().any(|it| balls.get(it).is_some());
        let post = contact.entities().find(|it| posts.get(*it).is_some());
        let what = if wood {
            Stuff::Wood
        } else if post.is_some() {
            Stuff::Rubber
        } else if contact.b.is_some() {
            Stuff::Iron
        } else {
            Stuff::Stone
        };
        if wood || ball {
            bumps.send(Bump { what, post, at: contact.point, speed: contact.speed });
        }
    }
}

// ---------------------------------------------------------------------------------------------- the run

fn first_push(input: Inputs<Roll>, mut stage: PhaseMut<Stage>, mut run: ResMut<Run>) {
    if input.any(|map| map.push != Stick::ZERO) {
        run.started = true;
        stage.go_to(Stage::Rolling);
    }
}

fn clock(mut run: ResMut<Run>) {
    run.ticks += 1;
}

fn checkpoints(balls: Query<(&Transform3d, &Ball)>, mut run: ResMut<Run>, mut reached: Emit<Reached>) {
    let next = run.reached + 1;
    let Some(place) = STARTS.get(next as usize) else { return };
    for (at, ball) in &balls {
        let away = at.position - *place;
        if ball.grounded && away.x.abs() < 3 && away.z.abs() < 3 && away.y.abs() < 2 {
            run.reached = next;
            reached.send(Reached(next));
        }
    }
}

fn finish(
    balls: Query<&Transform3d, With<Ball>>,
    mut run: ResMut<Run>,
    mut best: ResMut<Best>,
    mut stage: PhaseMut<Stage>,
    mut finished: Emit<Finished>,
) {
    if balls.iter().any(|at| at.position.z < FINISH.z && at.position.y > FINISH.y - 1) {
        run.record = best.ticks == 0 || run.ticks < best.ticks;
        if run.record {
            best.ticks = run.ticks;
        }
        finished.send(Finished);
        run.done = true;
        stage.go_to(Stage::Done);
    }
}

fn fall(
    mut balls: Query<(&mut Transform3d, &mut Body3d, &mut Ball)>,
    input: Inputs<Roll>,
    mut run: ResMut<Run>,
    mut fell: Emit<Fell>,
) {
    let start = STARTS[run.reached as usize];
    for (at, body, ball) in &mut balls {
        // The course only goes down, so what is below the next stretch is off it.
        let floor = if run.reached as usize == CHECKPOINTS { FINISH.y } else { STARTS[run.reached as usize + 1].y };
        if at.position.y < floor - 2 && !ball.lost {
            ball.lost = true;
            fell.send(Fell);
        }
        if at.position.y < floor - 14 || input.any(|map| map.back.pressed) {
            at.teleport(start + Vec3::UP * num(1.2));
            body.set_velocity(Vec3::ZERO);
            body.set_spin(Vec3::ZERO);
            ball.heading = heading_at(start);
            run.falls += u32::from(ball.lost);
            ball.lost = false;
        }
    }
}

fn tidy(bodies: Query<(Entity, &Transform3d), Without<Ball>>, mut entities: Entities) {
    for (entity, at) in &bodies {
        if at.position.y < -45 {
            entities.despawn(entity);
        }
    }
}

fn celebrate(mut entities: Entities, mut random: Random) {
    let colors = [CORAL, SUNNY, TEAL, Color::hex(0xffffff), Color::hex(0x5b7be0)];
    for i in 0..60 {
        let color = colors[i % colors.len()];
        let side = if i % 2 == 0 { num(-3.4) } else { num(3.4) };
        let at = FINISH + vec3(side, num(2.2), 0);
        let up = vec3(-side * random.between(num(0.1), num(1.3)), random.between(num(4.0), num(11.0)), random.between(num(-5.0), num(2.0)));
        entities.spawn((
            Transform3d::from(at + vec3(0, Num::from(i as i32) * num(0.05), 0)),
            Model::cuboid(0.18, 0.05, 0.12).material(color),
            Body3d::dynamic().density(0.2).moving(up).damping(0.9, 0.4).spinning(vec3(1, 2, 1)),
            Collider3d::cuboid(0.18, 0.05, 0.12).on(THINGS),
            Confetti,
        ));
    }
}

// ---------------------------------------------------------------------------------------------- the course

/// A stretch of striped floor from one point of its top to another, with a rock-coloured slab beneath it.
fn floor(level: &mut LevelMut3d, from: Vec3, to: Vec3, width: i32, colors: [Color; 2]) {
    let way = (to - from).normalized_or_zero();
    let up = way.right().cross(way);
    let length = from.distance(to);
    let stripes = (length / 2).round().max(1).to_i32();
    let depth = length / stripes;
    for stripe in 0..stripes {
        let middle = from + way * (depth * (Num::from(stripe) + num(0.5))) - up * num(0.2);
        let tile = Model::cuboid(width, 0.4, depth).material(colors[(stripe % 2) as usize]);
        level.add(tile, Transform3d::from(middle).facing(way), TRACK);
    }
    let middle = from.lerp(to, num(0.5)) - up * num(0.7);
    let slab = Model::cuboid(Num::from(width) - num(0.8), 0.6, length - num(0.8)).material(ROCK);
    level.place(slab, Transform3d::from(middle).facing(way));
}

fn wall(level: &mut LevelMut3d, from: Vec3, to: Vec3, height: Num, color: Color) {
    let way = (to - from).normalized_or_zero();
    let up = way.right().cross(way);
    let at = Transform3d::from(from.lerp(to, num(0.5)) + up * (height / 2 - num(0.2))).facing(way);
    let model = Model::cuboid(0.35, height + num(0.4), from.distance(to) + num(0.35));
    level.add(model.material(color), at, TRACK);
}

fn kerb(level: &mut LevelMut3d, from: Vec3, to: Vec3) {
    wall(level, from, to, num(0.55), CORAL);
}

/// A floor with a kerb along each side.
fn lane(level: &mut LevelMut3d, from: Vec3, to: Vec3, width: i32) {
    floor(level, from, to, width, [CREAM, SAND]);
    let side = (to - from).normalized_or_zero().right() * (Num::from(width) / 2 - num(0.17));
    kerb(level, from - side, to - side);
    kerb(level, from + side, to + side);
}

fn build_track(mut level: LevelMut3d) {
    let level = &mut level;
    // The start and the slope.
    lane(level, vec3(0, 0, 5), vec3(0, 0, -5), 7);
    kerb(level, vec3(-3, 0, 4.8), vec3(3, 0, 4.8));
    lane(level, vec3(0, 0, -5), vec3(0, -5, -24), 7);
    // The crates stand on this flat.
    lane(level, vec3(0, -5, -24), vec3(0, -5, -39), 7);
    // The first turn: a wall ahead and one to the right.
    floor(level, vec3(0, -5, -39), vec3(0, -5, -49), 10, [CREAM, SAND]);
    kerb(level, vec3(-4.8, -5, -48.8), vec3(4.8, -5, -48.8));
    kerb(level, vec3(4.8, -5, -39.2), vec3(4.8, -5, -48.8));
    kerb(level, vec3(3.4, -5, -39.2), vec3(4.8, -5, -39.2));
    kerb(level, vec3(-3.4, -5, -39.2), vec3(-4.8, -5, -39.2));
    kerb(level, vec3(-4.8, -5, -39.2), vec3(-4.8, -5, -42.2));
    kerb(level, vec3(-4.8, -5, -45.8), vec3(-4.8, -5, -48.8));
    // The bridge has no kerbs.
    floor(level, vec3(-5, -5, -44), vec3(-20, -5, -44), 2, [TEAL, DEEP_TEAL]);
    // The second turn, open to the north.
    floor(level, vec3(-26, -5, -39), vec3(-26, -5, -49), 12, [CREAM, SAND]);
    kerb(level, vec3(-31.8, -5, -39.2), vec3(-31.8, -5, -48.8));
    kerb(level, vec3(-31.8, -5, -39.2), vec3(-20.2, -5, -39.2));
    kerb(level, vec3(-20.2, -5, -39.2), vec3(-20.2, -5, -42.2));
    kerb(level, vec3(-20.2, -5, -45.8), vec3(-20.2, -5, -48.8));
    kerb(level, vec3(-31.8, -5, -48.8), vec3(-28.4, -5, -48.8));
    kerb(level, vec3(-23.6, -5, -48.8), vec3(-20.2, -5, -48.8));
    // The last run, behind the gate.
    lane(level, vec3(-23, -5, -76), vec3(-23, -5, -82), 7);
    lane(level, vec3(-23, -5, -82), vec3(-23, -13, -110), 7);
    lane(level, vec3(-23, -13, -110), vec3(-23, -13, -122), 7);
    wall(level, vec3(-26.2, -13, -121.8), vec3(-19.8, -13, -121.8), num(1.2), CORAL);
    // The frame of the game's name, over the start.
    for side in [num(-3.33), num(3.33)] {
        level.place(Model::cylinder(0.12, 4.6).standing().material(SUNNY), vec3(side, -1.1, -9));
    }
    level.place(Model::cuboid(6.9, 0.16, 0.16).material(SUNNY), vec3(0, 2.75, -9));
}

fn build_gate_room(mut level: LevelMut3d) {
    let level = &mut level;
    let high = num(1.5);
    floor(level, vec3(-26, -5, -64), vec3(-26, -5, -76), 13, [CREAM, SAND]);
    for (from, to) in [
        (vec3(-32.3, -5, -64.2), vec3(-32.3, -5, -75.8)),
        (vec3(-19.7, -5, -64.2), vec3(-19.7, -5, -75.8)),
        (vec3(-32.3, -5, -75.8), vec3(-24.8, -5, -75.8)),
        (vec3(-21.2, -5, -75.8), vec3(-19.7, -5, -75.8)),
        // The lane that keeps the weight on its way to the plate.
        (vec3(-30.4, -5, -69), vec3(-30.4, -5, -75.8)),
        (vec3(-27.6, -5, -69), vec3(-27.6, -5, -75.8)),
    ] {
        wall(level, from, to, high, CORAL);
    }
    // Low on this side, so the camera sees over it.
    kerb(level, vec3(-32.3, -5, -64.2), vec3(-28.4, -5, -64.2));
    kerb(level, vec3(-23.6, -5, -64.2), vec3(-19.7, -5, -64.2));
}

/// Hanging rock under each landing.
fn build_rock(mut level: LevelMut3d) {
    let upside_down = Rot3::about(Vec3::X, Angle::degrees(180));
    for (at, radius, height) in [
        (vec3(0, 0, 0), 3, 7), (vec3(0, -5, -32), 3, 8), (vec3(0, -5, -44), 4, 11), (vec3(-26, -5, -44), 5, 12),
        (vec3(-26, -5, -70), 6, 14), (vec3(-23, -13, -116), 3, 9),
    ] {
        let place = at - Vec3::UP * (num(0.95) + Num::from(height) / 2);
        level.place(Model::cone(radius, height).material(ROCK), Transform3d::from(place).rotated(upside_down));
    }
}

fn place_things(mut entities: Entities) {
    // Light crates, five wide at the foot.
    for row in 0..3 {
        for column in 0..5 - row {
            let x = Num::from(column) * num(0.96) - Num::from(4 - row) * num(0.48);
            entities.spawn((
                Transform3d::at(x, num(-4.55) + Num::from(row) * num(0.9), -33),
                Model::new(art::models::CRATE),
                Body3d::dynamic().mass(1.1).friction(0.5).bounce(0.1),
                Collider3d::cuboid(0.9, 0.9, 0.9).on(THINGS),
                Crate,
            ));
        }
    }
    entities.spawn((
        Transform3d::at(-26, -5.25, -51.5),
        Model::cuboid(4.6, 0.5, 4.6).material(SUNNY),
        Body3d::kinematic().friction(0.9),
        Collider3d::cuboid(4.6, 0.5, 4.6).on(THINGS),
        Deck,
    ));
    // The weight never turns, so it cannot jam in its lane.
    entities.spawn((
        Transform3d::at(-29, -4.1, -69.6),
        Model::new(art::models::BLOCK),
        Body3d::dynamic().mass(40).friction(0.05).upright(),
        Collider3d::cuboid(1.8, 1.8, 1.8).on(THINGS),
    ));
    entities.spawn((Wind, Sound::looping(art::sounds::WIND)));
    entities.spawn((
        Transform3d::from(PLATE),
        Model::new(art::models::PLATE),
        Collider3d::cuboid(1.7, 0.8, 1.7).sensor(),
        Plate::default(),
    ));
    entities.spawn((
        Transform3d::from(GATE + Vec3::UP),
        Model::new(art::models::GATE),
        Body3d::kinematic(),
        Collider3d::cuboid(3.4, 2.0, 0.4).on(THINGS),
        Gate::default(),
    ));
    // From the plate, round the lane's end and along the wall to the gate.
    for (at, wide, long) in [((-29.0, -72.0), 0.3, 2.6), ((-25.9, -75.45), 3.0, 0.3)] {
        entities.spawn((
            Transform3d::at(num(at.0), num(-4.99), num(at.1)),
            Model::cuboid(num(wide), 0.04, num(long)).material(Color::GREY),
            Wire,
        ));
    }
    // A disc on the floor, and a pair of posts at the way on from it.
    let ways = [((-4.8, -42.0), (-4.8, -46.0)), ((-28.5, -48.8), (-23.5, -48.8)), ((-28.5, -64.2), (-23.5, -64.2))];
    for (index, (one, two)) in (1..).zip(ways) {
        entities.spawn((Transform3d::from(STARTS[index as usize]), Model::cylinder(1.3, 0.05), Marker(index)));
        for (x, z) in [one, two] {
            let foot = vec3(num(x), -5, num(z));
            entities.spawn((Transform3d::from(foot), Model::cylinder(0.1, 1.5).standing().material(CREAM)));
            entities.spawn((Transform3d::from(foot + Vec3::UP * num(1.65)), Model::sphere(0.27), Marker(index)));
        }
    }
    for side in [num(-3.33), num(3.33)] {
        entities.spawn((
            Transform3d::from(FINISH + vec3(side, 0, 0)),
            Model::cylinder(0.16, 5).standing().material(SUNNY),
        ));
    }
    entities.spawn((Transform3d::from(FINISH + vec3(0, num(4.6), 0)), Model::new(art::models::BANNER)));
    // A chequered line under it. A level does not draw a model from a file, so these are entities.
    let line = Transform3d { rotation: Rot3::facing(Vec3::UP), ..Transform3d::from(FINISH - Vec3::UP * num(0.05)) };
    entities.spawn((line, Model::new(art::models::BANNER).size(6.3, 1.0, 0.12)));
    entities.spawn((Transform3d::at(0, num(3.6), -9), Model::new(art::models::TITLE)));
}

/// Rubber posts, staggered down the last slope.
fn place_posts(mut entities: Entities) {
    for (x, z) in [(-1.5, -89.0), (1.5, -89.0), (0.0, -95.0), (-2.4, -100.0), (2.4, -100.0), (0.0, -104.5)] {
        let z = num(z);
        let y = num(-5.0) + (z + 82) * num(0.2857);
        entities.spawn((
            Transform3d::at(num(-23.0) + num(x), y, z),
            Model::capsule(0.45, 1.25).standing().material(Material::matte(SUNNY).roughness(0.35)),
            Body3d::fixed().bounce(1).friction(0.2),
            Collider3d::capsule(0.45, 1.25).standing().on(THINGS),
            Post,
        ));
    }
}

// What survey.rs looks at. No part of the game.
#[derive(Resource, Default)]
pub struct Survey {
    pub view: u32,
    pub light: u32,
    pub below: u32,
    pub weather: u32,
    pub applied: u32,
}

pub fn survey_weather(mut survey: ResMut<Survey>, mut weather: ResMut<Weather>) {
    if survey.applied != survey.weather {
        survey.applied = survey.weather;
        *weather = match survey.weather {
            1 => Weather::fair(),
            2 => Weather::overcast(),
            _ => Weather::clear(),
        };
    }
}
