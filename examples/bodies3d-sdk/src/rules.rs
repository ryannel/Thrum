//! The yard's rules: what stands in it, what falls on it, and what the run has seen.

use thrum::prelude::*;

/// The player's walk across the yard.
#[derive(Actions)]
pub struct Walk {
    /// Left and right.
    #[bind(Keys::A_D)]
    pub x: Axis,
}

const GROUND: Layer = Layer::new("ground");
/// The tick a heavy ball is thrown at the tower.
const STRIKE_TICK: u32 = 180;
/// How often one more loose thing falls.
const RAIN_TICKS: u32 = 4;

const STONE: Color = Color::rgb(0.55, 0.53, 0.5);
const WOOD: Color = Color::rgb(0.72, 0.5, 0.28);
const STEEL: Color = Color::rgb(0.6, 0.65, 0.7);
const PAINT: Color = Color::rgb(0.75, 0.22, 0.16);

/// How many loose things fall.
#[derive(Resource)]
pub(crate) struct Rain(pub(crate) u32);

/// A crate of the tower or the pyramid, and whether it slept after the last step.
#[derive(Component)]
pub(crate) struct Stacked {
    slept: bool,
}

#[derive(Component)]
pub(crate) struct Lift;

#[derive(Component)]
pub(crate) struct Load;

/// A deck that goes to and fro.
#[derive(Component)]
pub(crate) struct Ferry;

/// The ball that rides it.
#[derive(Component)]
pub(crate) struct Rider;

#[derive(Component)]
pub(crate) struct Worker;

#[derive(Component)]
pub(crate) struct Doorway;

/// What the run has seen, kept in the world.
#[derive(Resource, Default)]
pub(crate) struct Run {
    pub(crate) begun: u32,
    pub(crate) pressed: u32,
    pub(crate) entered: u32,
    pub(crate) pushed: u32,
    pub(crate) carried: u32,
    pub(crate) rode: u32,
    pub(crate) slept: u32,
    pub(crate) woken: u32,
}

pub(crate) fn yard(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(35.0, 215.0));
    scene.ground(
        Ground::flat()
            .on(GROUND)
            .material(Color::rgb(0.36, 0.42, 0.28)),
    );
    scene.camera(Camera3d::looking_at([4.0, 9.0, 24.0], [4.0, 2.0, 0.0]));
    scene.physics3d(Physics3d::default().report_above(40));
    scene.resource(Run::default());
    scene.on_enter((furnish, stack, launch));
    scene.players().spawn(worker).control(walk);
    scene.rules((rain, strike, raise, sail, physics3d::step, tally, watch));
}

pub(crate) fn heap(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(columns);
    scene.rules(physics3d::step);
}

/// Crates in columns of ten, each turned and shifted a little from the one below.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn columns(mut entities: Entities<'_>, rain: Res<'_, Rain>, mut random: Random) {
    for index in 0..i32::try_from(rain.0).unwrap_or(0) {
        let (column, level) = (index / 10, index % 10);
        let mut within = |reach: f32| random.between(-num(reach), num(reach));
        let at = vec3(column % 10 * 3, level, column / 10 * 3) + vec3(within(0.1), 1, within(0.1));
        entities.spawn((
            Transform3d::at(at.x, at.y * num(1.2), at.z).facing(vec3(within(0.2), 0, -1)),
            Body3d::dynamic(),
            Collider3d::cuboid(1, 1, 1),
        ));
    }
}

/// Rolling ground behind, a table of the level, a lift with a load, crates to push and a
/// doorway.
fn furnish(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
    let rolling = [
        [0, 0, 0, 0, 0],
        [0, 1, 2, 1, 0],
        [0, 2, 0, 2, 0],
        [0, 1, 2, 1, 0],
        [0, 0, 0, 0, 0],
    ];
    level.load(&Terrain::from_heights(rolling, 3), GROUND);
    level.add(
        Model::cuboid(4, 1, 4).material(STONE),
        Transform3d::at(12, 0.5, -4),
        GROUND,
    );
    entities.spawn((
        Transform3d::at(18, 0.25, 0),
        Body3d::kinematic(),
        Collider3d::cuboid(3, 0.5, 3),
        Model::cuboid(3, 0.5, 3).material(STEEL),
        Lift,
    ));
    entities.spawn((
        Transform3d::at(18.8, 1, 0),
        Body3d::dynamic(),
        Collider3d::cuboid(1, 1, 1),
        Model::cuboid(1, 1, 1).material(WOOD),
        Load,
    ));
    for (x, y) in [(2, 0.5), (2, 1.5), (4, 0.5)] {
        entities.spawn((
            Transform3d::at(x, y, 8),
            Body3d::dynamic().density(20),
            Collider3d::cuboid(1, 1, 1),
            Model::cuboid(1, 1, 1).material(WOOD),
        ));
    }
    entities.spawn((
        Transform3d::at(0, 1, 8),
        Body3d::fixed(),
        Collider3d::cuboid(0.5, 2, 2).sensor(),
        Doorway,
    ));
}

/// A ferry with a ball on it, and a puck that slides over ice to a kerb of rubber.
fn launch(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
    entities.spawn((
        Transform3d::at(-16, 0.25, 0),
        Body3d::kinematic(),
        Collider3d::cuboid(4, 0.5, 4),
        Model::cuboid(4, 0.5, 4).material(STEEL),
        Ferry,
    ));
    entities.spawn((
        Transform3d::at(-15, 1, 0),
        Body3d::dynamic(),
        Collider3d::sphere(0.5),
        Model::sphere(0.5).material(PAINT),
        Rider,
    ));
    let ice = Model::cuboid(3, 0.2, 14).material(Color::WHITE);
    level.add(ice, vec3(-10, 0.1, 0), GROUND.friction(0.02));
    let kerb = Model::cuboid(3, 0.6, 0.5).material(PAINT);
    level.add(kerb, vec3(-10, 0.5, -6), GROUND.bounce(0.8));
    entities.spawn((
        Transform3d::at(-10, 0.4, 4),
        Body3d::dynamic().moving(vec3(0, 0, -6)),
        Collider3d::cuboid(0.8, 0.4, 0.8),
        Model::cuboid(0.8, 0.4, 0.8).material(WOOD),
    ));
}

/// A tower of ten and a pyramid of thirty: 16, 9, 4 and 1.
fn stack(mut entities: Entities<'_>) {
    for level in 0..10 {
        entities.spawn(stacked(vec3(10, Num::from(level) + num(0.5), 4)));
    }
    for level in 0..4 {
        let side = 4 - level;
        let across = |place: i32| Num::from(place) - Num::from(side - 1) / 2;
        for place in 0..side * side {
            let (x, z) = (across(place % side), across(place / side));
            entities.spawn(stacked(vec3(x + 15, Num::from(level) + num(0.5), z + 6)));
        }
    }
}

fn stacked(at: Vec3) -> impl Spawn {
    (
        Transform3d::at(at.x, at.y, at.z),
        Body3d::dynamic(),
        Collider3d::cuboid(1, 1, 1),
        Model::cuboid(1, 1, 1).material(WOOD),
        Stacked { slept: false },
    )
}

fn worker(_: Joined) -> impl Spawn {
    (
        Transform3d::at(-2, 0, 8),
        Body3d::dynamic().mass(70).upright(),
        Collider3d::capsule(0.4, 1.8).standing(),
        Model::capsule(0.4, 1.8).standing().material(PAINT),
        Worker,
    )
}

fn walk(body: &mut Body3d, walk: &Walk) {
    let fall = body.velocity().y;
    body.set_velocity(vec3(walk.x * 4, fall, 0));
}

/// Drop a ball, a capsule, a box or a hammer over the rolling ground, turning as it falls.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn rain(mut entities: Entities<'_>, rain: Res<'_, Rain>, mut random: Random, tick: Tick) {
    let now = tick.number();
    let due =
        (0..rain.0).find(|&thing| Tick::test(u64::from(thing * RAIN_TICKS) + 1).number() == now);
    let Some(thing) = due else { return };
    let mut within = |reach: f32| random.between(-num(reach), num(reach));
    let at = Transform3d::at(within(4.0), 7, within(4.0)).facing(vec3(within(1.0), within(1.0), 1));
    let body = Body3d::dynamic()
        .bounce(0.3)
        .spinning(vec3(within(1.5), within(1.5), within(1.5)));
    let (shape, model) = match thing % 4 {
        0 => (Collider3d::sphere(0.35), Model::sphere(0.35)),
        1 => (Collider3d::capsule(0.25, 1.2), Model::capsule(0.25, 1.2)),
        2 => (
            Collider3d::cuboid(0.8, 0.5, 0.6),
            Model::cuboid(0.8, 0.5, 0.6),
        ),
        _ => (
            Collider3d::compound(&[
                Collider3d::cuboid(0.15, 1.2, 0.15),
                Collider3d::cuboid(0.7, 0.35, 0.35).offset(0, 0.7, 0),
            ]),
            Model::cuboid(0.15, 1.2, 0.15),
        ),
    };
    entities.spawn((at, body, shape, model.material(STEEL)));
}

/// A heavy ball through the tower and on toward the pyramid.
fn strike(mut entities: Entities<'_>, tick: Tick) {
    if tick.number() == Tick::test(STRIKE_TICK.into()).number() {
        entities.spawn((
            Transform3d::at(4, 3, 4),
            Body3d::dynamic().density(8).moving(vec3(24, 2, 1)),
            Collider3d::sphere(0.7),
            Model::sphere(0.7).material(STEEL),
        ));
    }
}

/// The lift rises and turns with its load, by its written place.
fn raise(mut lifts: Query<'_, &mut Transform3d, With<Lift>>, tick: Tick) {
    for at in &mut lifts {
        if at.position.y < 4 {
            at.position.y += tick.dt() / 2;
            at.rotation = Rot3::about_y(Angle::degrees(20) * tick.dt()) * at.rotation;
        }
    }
}

/// The ferry goes three metres and back in eight seconds, by its written place.
fn sail(mut ferries: Query<'_, &mut Transform3d, With<Ferry>>, tick: Tick) {
    for at in &mut ferries {
        at.position.z = num(1.5) - Angle::turns(tick.in_scene() / seconds(8)).cos() * num(1.5);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn tally(
    contacts: Events<'_, Contact3d>,
    doors: Query<'_, Entity, With<Doorway>>,
    mut run: ResMut<'_, Run>,
) {
    for contact in contacts.read() {
        match contact.kind {
            ContactKind::Began if contact.sensor => {
                let door = doors.iter().any(|door| contact.involves(door));
                run.entered += u32::from(door);
            }
            ContactKind::Began => run.begun += 1,
            ContactKind::Pressed => run.pressed += 1,
            ContactKind::Ended => {}
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn watch(
    mut stacked: Query<'_, (&Body3d, &mut Stacked)>,
    loads: Query<'_, &Transform3d, With<Load>>,
    workers: Query<'_, &Transform3d, With<Worker>>,
    ferries: Query<'_, &Transform3d, With<Ferry>>,
    riders: Query<'_, &Transform3d, With<Rider>>,
    mut run: ResMut<'_, Run>,
) {
    for (body, stacked) in &mut stacked {
        let asleep = body.asleep();
        if asleep != stacked.slept {
            stacked.slept = asleep;
            let changed = if asleep {
                &mut run.slept
            } else {
                &mut run.woken
            };
            *changed += 1;
        }
    }
    let lifted = loads.iter().any(|at| at.position.y > 1.2);
    run.carried += u32::from(lifted);
    let mut pairs = ferries.iter().zip(riders.iter());
    let rides = pairs.any(|(ferry, rider)| (rider.position - ferry.position).z.abs() < num(0.1));
    run.rode += u32::from(rides);
    let pushing = workers.iter().any(|at| at.position.x > 1.2);
    run.pushed += u32::from(pushing);
}
