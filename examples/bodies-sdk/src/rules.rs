//! The field's rules: the wells and the shatter around the step, and the yard's lift, waking
//! and tallies.

use thrum::prelude::*;

/// The player's walk along the yard.
#[derive(Actions)]
pub struct Walk {
    /// Left and right.
    #[bind(Keys::A_D)]
    pub x: Axis,
}

pub(crate) const GROUND: Layer = Layer::new("ground");
pub(crate) const ROCKS: Layer = Layer::new("rocks");
pub(crate) const WELLS: Layer = Layer::new("wells");
pub(crate) const CRATES: Layer = Layer::new("crates");
pub(crate) const WORKERS: Layer = Layer::new("workers");

/// The impulse above which a contact is reported, and a large rock breaks when it was also
/// struck, not only pressed by the weight on it.
pub(crate) const SHATTER: Num = num(6.0);
/// The speed of approach that makes a press a strike.
const STRIKE: Num = num(3.0);
/// The tick a ball is thrown at the stack of crates.
const STRIKE_TICK: u32 = 720;
/// The tick the camera leaves the yard for the field.
const FIELD_TICK: u32 = 1200;
/// The tick the rocks are let go above the wells.
const RELEASE_TICK: u32 = 1230;

const ROCK_COLORS: [Color; 3] = [
    Color::rgb(0.62, 0.56, 0.48),
    Color::rgb(0.52, 0.47, 0.42),
    Color::rgb(0.43, 0.39, 0.36),
];
const MARK_COLOR: Color = Color::rgb(0.95, 0.86, 0.62);
const CRATE_COLOR: Color = Color::rgb(0.78, 0.5, 0.24);
const PILE_COLOR: Color = Color::rgb(0.66, 0.36, 0.2);
const GROUND_COLOR: Color = Color::rgb(0.24, 0.26, 0.3);

#[derive(Resource)]
pub(crate) struct Count(pub(crate) u32);

#[derive(Component)]
pub(crate) struct Rock {
    tier: u8,
    radius: Num,
    fragment: bool,
}

/// The bar that shows a rock turn: its own entity, placed on its rock after the step, since
/// a child's shape is drawn at its local place.
#[derive(Component)]
pub(crate) struct Mark {
    rock: Entity,
}

#[derive(Component)]
pub(crate) struct Well {
    pull: Num,
}

#[derive(Component)]
pub(crate) struct Crate;

#[derive(Component)]
pub(crate) struct Worker;

#[derive(Component)]
pub(crate) struct Lift {
    low: Num,
    high: Num,
    rising: bool,
}

/// A crate of the pile, and whether it was asleep after the last step.
#[derive(Component)]
pub(crate) struct Sleeper {
    was: bool,
}

/// What the run has seen, kept in the world.
#[derive(Resource, Default)]
pub(crate) struct Run {
    pub(crate) contacts_begun: u32,
    pub(crate) contacts_pressed: u32,
    pub(crate) shattered: u32,
    pub(crate) shattered_by_tier: [u32; 3],
    pub(crate) push_ticks: u32,
    pub(crate) lift_ticks: u32,
    pub(crate) slept: u32,
    pub(crate) woken: u32,
    pub(crate) rocks: u32,
    pub(crate) hardest: Num,
    elapsed: u32,
    worker_crates: i32,
    lift_crates: i32,
}

fn rock(at: Vec2, velocity: Vec2, radius: Num, fragment: bool) -> impl Spawn {
    let tier = if radius >= num(1.0) {
        3
    } else if radius >= num(0.6) {
        2
    } else {
        1
    };
    (
        Transform2d::at(at.x, at.y),
        Body2d::dynamic()
            .density(2)
            .bounce(0.3)
            .friction(0.4)
            .moving(velocity),
        Collider2d::circle(radius).on(ROCKS),
        Shape2d::circle(radius).color(ROCK_COLORS[usize::from(tier - 1)]),
        Rock {
            tier,
            radius,
            fragment,
        },
    )
}

/// Spawn a rock with a diameter bar across it that turns with it. Placed 0.001 units below
/// the rock's centre so y-sorting always keeps the bar in front of its disc at every angle.
fn spawn_rock(entities: &mut Entities<'_>, at: Vec2, velocity: Vec2, radius: Num, fragment: bool) {
    let rock = entities.spawn(rock(at, velocity, radius, fragment));
    entities.spawn((
        Transform2d::at(at.x, at.y - num(0.001)),
        Shape2d::rect(radius * num(1.75), radius * num(0.24)).color(MARK_COLOR),
        Mark { rock },
    ));
}

fn well(x: i32, radius: Num, pull: Num) -> impl Spawn {
    (
        Transform2d::at(x, 8),
        Body2d::fixed(),
        Collider2d::circle(radius).on(WELLS),
        Shape2d::circle(radius).color(Color::rgb(0.36, 0.3, 0.62)),
        Well { pull },
    )
}

fn crate_at(x: Num, y: Num) -> (Transform2d, Body2d, Collider2d, Shape2d, Crate) {
    (
        Transform2d::at(x, y),
        Body2d::dynamic().friction(0.7).bounce(0.05),
        Collider2d::rect(1, 1).on(CRATES),
        Shape2d::rect(0.96, 0.96).color(CRATE_COLOR),
        Crate,
    )
}

fn worker(joined: Joined) -> impl Spawn + use<> {
    (
        Transform2d::at(Num::from(joined.player.index()) * 2 + 8, 0.9),
        Body2d::dynamic().mass(70).friction(0.9).upright(),
        Collider2d::capsule(0.4, 1.8).on(WORKERS),
        Shape2d::rect(0.8, 1.8).color(Color::rgb(0.3, 0.62, 0.9)),
        Worker,
    )
}

pub(crate) fn field(scene: &mut Scene) {
    populate(scene);
    scene.each_frame(view);
}

/// Start close to the worker before looking along the loading bay.
#[derive(Scene, Default)]
pub(crate) struct Bay {
    pub(crate) follow_ticks: u32,
}

pub(crate) fn bay(scene: &mut Scene<Bay>) {
    populate(scene);
    scene.camera(
        Camera2d::fit(16.0, 9.0)
            .following_my_character()
            .offset(2.5, 1.94)
            .damping(seconds(0.13)),
    );
    scene.each_frame(visit);
}

fn populate<T: thrum::SceneType>(scene: &mut Scene<T>) {
    scene.physics2d(Physics2d::gravity(vec2(0, -4)).report_above(SHATTER));
    scene.resource(Run::default());
    scene.on_enter(build);
    scene.players().spawn(worker).control(walk);
    scene.rules(release);
    scene.rules((pull_to_wells, run_lift, wake_pile, physics::step));
    scene.rules((shatter, follow_marks, listen, watch));
}

/// Follow the same run in close-up. The rules own the strike and release times.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn visit(bay: Res<'_, Bay>, run: Res<'_, Run>, mut camera: Screen<'_, Camera2d>) {
    let tick = run.elapsed;
    if tick >= FIELD_TICK - 90 {
        camera.ease_to(
            Camera2d::fit(84.0, 47.25).centered_on(vec2(-36, 22)),
            seconds(2),
        );
    } else if tick >= STRIKE_TICK - 162 {
        camera.ease_to(
            Camera2d::fit(23.0, 12.9375).centered_on(vec2(23.6, 4.7)),
            seconds(2.1),
        );
    } else if tick >= 390 {
        camera.ease_to(
            Camera2d::fit(17.6, 9.9).centered_on(vec2(37.1, 3.5)),
            seconds(1.7),
        );
    } else if tick >= bay.follow_ticks {
        camera.ease_to(
            Camera2d::fit(36., 20.25).centered_on(vec2(25, 8.3)),
            seconds(2.3),
        );
    }
}

fn build(mut level: LevelMut2d<'_>, mut entities: Entities<'_>) {
    // A floor across both halves, walls at the ends and one between the field and the yard.
    level.add_rect(Rect::new(vec2(-72, -2), vec2(72, 0)), GROUND);
    level.add_rect(Rect::new(vec2(-72, 0), vec2(-70, 60)), GROUND);
    level.add_rect(Rect::new(vec2(70, 0), vec2(72, 60)), GROUND);
    level.add_rect(Rect::new(vec2(-1, 0), vec2(1, 60)), GROUND);
    // The level has no picture of its own; a shape is drawn over each of its rects.
    for (x, y, width, height) in [
        (0, -1, 144, 2),
        (-71, 30, 2, 60),
        (71, 30, 2, 60),
        (0, 30, 2, 60),
    ] {
        entities.spawn((
            Transform2d::at(x, y),
            Shape2d::rect(width, height).color(GROUND_COLOR),
        ));
    }
    entities.spawn(well(-46, num(3.0), num(240.0)));
    entities.spawn(well(-20, num(2.5), num(180.0)));
    for level in 0..6 {
        entities.spawn(crate_at(num(24.0), Num::from(level) + num(0.5)));
    }
    entities.spawn(crate_at(num(14.0), num(0.5)));
    entities.spawn((
        Transform2d::at(40, 0.25),
        Body2d::kinematic().friction(0.9),
        Collider2d::rect(3, 0.5).on(GROUND),
        Shape2d::rect(3, 0.5).color(Color::rgb(0.36, 0.66, 0.4)),
        Lift {
            // Begin braking a little before each end of the ride.
            low: num(0.65),
            high: num(5.6),
            rising: true,
        },
    ));
    entities.spawn(crate_at(num(40.0), num(1.0)));
    for level in 0..3 {
        let (at, body, collider, _, marker) = crate_at(num(58.0), Num::from(level) + num(0.5));
        let shape = Shape2d::rect(0.96, 0.96).color(PILE_COLOR);
        entities.spawn((at, body, collider, shape, marker, Sleeper { was: false }));
    }
}

/// The yard first, then the field once the rocks are let go.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
pub(crate) fn view(run: Res<'_, Run>, mut camera: Screen<'_, Camera2d>) {
    if run.elapsed < FIELD_TICK {
        *camera = Camera2d::fit(40.0, 22.5).centered_on(vec2(26, 9.5));
    } else {
        camera.ease_to(
            Camera2d::fit(84.0, 47.25).centered_on(vec2(-36, 22)),
            seconds(1),
        );
    }
}

/// Keep the run's time; throw a ball at the stack, then let the rocks go above the wells.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub(crate) fn release(count: Res<'_, Count>, mut run: ResMut<'_, Run>, mut entities: Entities<'_>) {
    run.elapsed += 1;
    if run.elapsed == STRIKE_TICK {
        entities.spawn((
            Transform2d::at(33, 3.2),
            Body2d::dynamic()
                .density(6)
                .bounce(0.1)
                .moving(vec2(-16, 2)),
            Collider2d::circle(0.5).on(ROCKS),
            Shape2d::circle(0.5).color(Color::rgb(0.86, 0.3, 0.26)),
        ));
    }
    if run.elapsed != RELEASE_TICK {
        return;
    }
    for k in 0..count.0 {
        let column = Num::from(i32::try_from(k % 20).unwrap_or(0));
        let row = Num::from(i32::try_from(k / 20).unwrap_or(0));
        let radius = match k % 3 {
            0 => num(1.1),
            1 => num(0.7),
            _ => num(0.45),
        };
        spawn_rock(
            &mut entities,
            vec2(column * num(2.4) - num(58.0), row * num(2.4) + num(16.0)),
            Vec2::ZERO,
            radius,
            false,
        );
    }
}

/// The player's control: walk by setting the body's velocity along the ground, keeping its
/// fall.
pub(crate) fn walk(body: &mut Body2d, input: &Walk) {
    let fall = body.velocity().y;
    body.set_velocity(vec2(*input.x * num(4.0), fall));
}

/// Each well pulls a rock as gravity does, by an acceleration, whatever the rock weighs.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub(crate) fn pull_to_wells(
    wells: Query<'_, (&Transform2d, &Well)>,
    mut rocks: Query<'_, (&mut Body2d, &Transform2d), With<Rock>>,
) {
    for (body, at) in &mut rocks {
        if body.asleep() {
            continue;
        }
        let mut pull = Vec2::ZERO;
        for (well_at, well) in &wells {
            let to = well_at.position - at.position;
            let far = to.length_squared().max(num(16.0));
            pull += to.normalized_or_zero() * (well.pull / far);
        }
        body.accelerate(pull);
    }
}

/// The lift rises and falls by the velocity a rule sets before the step.
pub(crate) fn run_lift(mut lifts: Query<'_, (&mut Body2d, &Transform2d, &mut Lift)>) {
    for (body, at, lift) in &mut lifts {
        if lift.rising && at.position.y >= lift.high {
            lift.rising = false;
        } else if !lift.rising && at.position.y <= lift.low {
            lift.rising = true;
        }
        // At 60 Hz this limits acceleration to 3 units/s². Gravity can keep
        // the crate on the platform as the lift slows and starts descending.
        let speed = body.velocity().y;
        let next = if lift.rising {
            (speed + num(0.05)).min(num(1.5))
        } else {
            (speed - num(0.05)).max(num(-1.5))
        };
        body.set_velocity(vec2(0, next));
    }
}

/// Every four seconds, a sleeping pile is kicked; the kick wakes its whole island.
pub(crate) fn wake_pile(mut pile: Query<'_, &mut Body2d, With<Sleeper>>, tick: Tick) {
    if !tick.every(seconds(4)) {
        return;
    }
    if let Some(body) = pile.iter_mut().next()
        && body.asleep()
    {
        body.impulse(vec2(3, 4));
    }
}

/// After the step: a hard contact breaks any original rock into fragments that keep its
/// velocity and do not break again.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub(crate) fn shatter(
    contacts: Events<'_, Contact2d>,
    rocks: Query<'_, (&Body2d, &Transform2d, &Rock)>,
    mut entities: Entities<'_>,
    mut run: ResMut<'_, Run>,
    mut random: Random,
) {
    run.rocks = u32::try_from(rocks.iter().count()).unwrap_or(u32::MAX);
    for contact in contacts.read() {
        if contact.kind != ContactKind::Pressed
            || contact.impulse <= SHATTER
            || contact.speed < STRIKE
        {
            continue;
        }
        for me in contact.entities() {
            let Some((body, at, kind)) = rocks.get(me) else {
                continue;
            };
            if kind.fragment || !entities.despawn(me) {
                continue;
            }
            run.shattered += 1;
            run.shattered_by_tier[usize::from(kind.tier - 1)] += 1;
            let parts: u8 = if kind.tier >= 3 { 3 } else { 2 };
            let radius = (kind.radius * num(0.55)).max(num(0.25));
            let side = Angle::degrees(90).rotate(contact.normal);
            for k in 0..parts {
                let turn = Angle::turns(
                    Num::from(k) / Num::from(parts) + random.between(num(-0.08), num(0.08)),
                );
                let out = turn.rotate(side);
                let place = at.position + out * (kind.radius * num(0.7));
                let kick = out * random.between(num(1.0), num(2.5));
                spawn_rock(&mut entities, place, body.velocity() + kick, radius, true);
            }
            run.rocks += u32::from(parts) - 1;
        }
    }
}

/// After the step: each mark lies across its rock, turned with it, and goes with it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub(crate) fn follow_marks(
    rocks: Query<'_, &Transform2d, With<Rock>>,
    mut marks: Query<'_, (Entity, &mut Transform2d, &Mark), Without<Rock>>,
    mut entities: Entities<'_>,
) {
    for (me, at, mark) in &mut marks {
        let Some(rock_at) = rocks.get(mark.rock) else {
            entities.despawn(me);
            continue;
        };
        let place = vec2(rock_at.position.x, rock_at.position.y - num(0.001));
        if at.position != place || at.turn != rock_at.turn {
            at.position = place;
            at.turn = rock_at.turn;
        }
    }
}

/// After the step: count contacts and keep which pairs of the yard touch.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub(crate) fn listen(
    contacts: Events<'_, Contact2d>,
    crates: Query<'_, (), With<Crate>>,
    workers: Query<'_, (), With<Worker>>,
    lifts: Query<'_, (), With<Lift>>,
    mut run: ResMut<'_, Run>,
) {
    for contact in contacts.read() {
        let step = match contact.kind {
            ContactKind::Began => {
                run.contacts_begun += 1;
                1
            }
            ContactKind::Pressed => {
                run.contacts_pressed += 1;
                run.hardest = run.hardest.max(contact.impulse);
                0
            }
            ContactKind::Ended => -1,
        };
        let Some(b) = contact.b else { continue };
        let pair = |one: Entity, other: Entity| [(one, other), (other, one)];
        for (first, second) in pair(contact.a, b) {
            if crates.get(second).is_some() {
                if workers.get(first).is_some() {
                    run.worker_crates += step;
                } else if lifts.get(first).is_some() {
                    run.lift_crates += step;
                }
            }
        }
    }
}

/// After the step: the ticks the worker pushed a crate and the lift carried one, and the
/// pile's falls asleep and wakings.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub(crate) fn watch(
    workers: Query<'_, &Body2d, With<Worker>>,
    lifts: Query<'_, &Body2d, With<Lift>>,
    mut pile: Query<'_, (&Body2d, &mut Sleeper)>,
    mut run: ResMut<'_, Run>,
) {
    if run.worker_crates > 0
        && workers
            .iter()
            .any(|body| body.velocity().x.abs() > num(0.1))
    {
        run.push_ticks += 1;
    }
    if run.lift_crates > 0 && lifts.iter().any(|body| body.velocity().y != Num::ZERO) {
        run.lift_ticks += 1;
    }
    for (body, sleeper) in &mut pile {
        let asleep = body.asleep();
        if asleep != sleeper.was {
            if asleep {
                run.slept += 1;
            } else {
                run.woken += 1;
            }
            sleeper.was = asleep;
        }
    }
}
