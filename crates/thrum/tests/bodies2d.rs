//! SIM-2D WP13.1: rigid bodies through the SDK's public names, with no window. Each test
//! names the claim of WP13.1 it proves.
#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::prelude::*;
use thrum::{NewGame, RulesModule, TestGame};

fn tick_no(number: u64) -> TickNumber {
    Tick::test(number).number()
}

const RATE: u32 = 60;
const RATE_I: i32 = 60;

/// A game with the tests' marker components registered.
fn marked(name: &str) -> NewGame {
    Game::new(name)
        .component::<Probe>()
        .component::<Other>()
        .component::<Lift>()
        .component::<Pile>()
        .component::<Score>()
}

#[derive(Component)]
struct Probe;

#[derive(Component)]
struct Other;

#[derive(Component)]
struct Lift;

#[derive(Component)]
struct Pile;

/// What a rule did to the probe before the step, chosen by the test.
#[derive(Resource, Default)]
struct Poke(u8);

/// What rules after the step saw.
#[derive(Resource, Default)]
struct Seen {
    masses: List<Num, 8>,
    began: u32,
    pressed: u32,
    ended: u32,
    level: u32,
    bad_press: u32,
    presses_this_tick: u32,
    most_presses_a_tick: u32,
    written: Vec2,
    written_turn: Angle,
    found: u32,
}

fn floor() -> impl Spawn {
    (
        Transform2d::at(0, -0.5),
        Body2d::fixed(),
        Collider2d::rect(60, 1),
    )
}

fn ball(x: impl Into<Num>, y: impl Into<Num>) -> impl Spawn {
    (
        Transform2d::at(x, y),
        Body2d::dynamic(),
        Collider2d::circle(0.5),
        Probe,
    )
}

fn start(scene: impl Fn(&mut Scene) + Send + Sync + 'static) -> TestGame {
    marked("Bodies")
        .tick_rate(RATE)
        .resource(Seen::default())
        .resource(Poke::default())
        .scene(move |s: &mut Scene| scene(s))
        .test()
        .expect("the game starts")
}

fn steps(game: &mut TestGame, ticks: u32) {
    for _ in 0..ticks {
        game.step().expect("a tick");
    }
}

fn probe(game: &TestGame) -> Entity {
    game.single::<With<Probe>>().expect("one probe")
}

fn at(game: &TestGame, entity: Entity) -> Transform2d {
    game.get::<Transform2d>(entity).expect("a transform")
}

fn body(game: &TestGame, entity: Entity) -> Body2d {
    game.get::<Body2d>(entity).expect("a body")
}

fn near(a: Num, b: Num, within: f32) -> bool {
    (a - b).abs() <= num(within)
}

/// The velocity and place the fixture printed after a second of a ball prefab's fall.
fn fallen(case: &str) -> [f32; 4] {
    let output = crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-body-prefabs"), &[case]);
    let text = String::from_utf8_lossy(&output.stdout)
        .replace("Num(Number(", "")
        .replace("))", "");
    let words: Vec<f32> = text
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect();
    words
        .try_into()
        .unwrap_or_else(|_| panic!("{case}: {text}"))
}

// (1) A prefab with a dynamic body and a circle falls under 9.81 downward by default, falls
// as scene.physics2d says, and stays where it was spawned when the scene does not name the
// step. The prefab lives in its own fixture, because a prefabs! block binds every game of
// the binary it is in.
#[test]
fn a_body_falls_by_the_default_by_the_scene_and_not_without_the_step() {
    let [vx, vy, _, y] = fallen("fall-default");
    assert!(vx == 0.0 && (vy + 9.81).abs() < 0.01, "{vx} {vy}");
    assert!(y < 6.0, "{y}");
    let [vx, vy, _, _] = fallen("fall-scene");
    assert!(
        (vx - 1.0).abs() < 0.01 && (vy + 2.0).abs() < 0.01,
        "{vx} {vy}"
    );
    assert_eq!(fallen("no-step"), [0.0, 0.0, 0.0, 10.0]);
}

fn poke(mut bodies: Query<'_, (&mut Body2d, &Transform2d), With<Probe>>, poke: Res<'_, Poke>) {
    for (body, at) in &mut bodies {
        let top = at.position + vec2(0, 0.5);
        match poke.0 {
            1 => body.set_velocity(vec2(3, 0)),
            2 => body.set_spin(1),
            3 => body.push(vec2(60, 0)),
            4 => body.push_at(vec2(60, 0), top),
            5 => body.impulse(vec2(1, 0)),
            6 => body.impulse_at(vec2(1, 0), top),
            7 => body.accelerate(vec2(60, 0)),
            _ => {}
        }
    }
}

fn accelerate_all(mut bodies: Query<'_, &mut Body2d>) {
    for body in &mut bodies {
        body.accelerate(vec2(5, 0));
    }
}

fn listen(contacts: Events<'_, Contact2d>, mut seen: ResMut<'_, Seen>) {
    seen.presses_this_tick = 0;
    for contact in contacts.read() {
        if contact.b.is_none() {
            seen.level += 1;
        }
        match contact.kind {
            ContactKind::Began => seen.began += 1,
            ContactKind::Pressed => {
                seen.pressed += 1;
                seen.presses_this_tick += 1;
                if contact.impulse <= num(0.5) {
                    seen.bad_press += 1;
                }
            }
            ContactKind::Ended => seen.ended += 1,
        }
    }
    seen.most_presses_a_tick = seen.most_presses_a_tick.max(seen.presses_this_tick);
}

// (2) Each change a rule makes before the step acts in that tick's step; one acceleration
// gives two masses one velocity; a rule after the step reads that tick's contacts.
#[test]
fn a_rule_before_the_step_moves_the_body_in_that_tick() {
    let run = |choice: u8| {
        let mut game = marked("Pokes")
            .tick_rate(RATE)
            .resource(Poke(choice))
            .scene(|scene: &mut Scene| {
                scene.physics2d(Physics2d::gravity(Vec2::ZERO));
                scene.on_enter(|mut entities: Entities<'_>| {
                    entities.spawn(ball(0, 10));
                });
                scene.rules((poke, physics::step));
            })
            .test()
            .expect("starts");
        game.step().expect("a tick");
        at(&game, probe(&game))
    };
    let still = run(0);
    assert_eq!(still.position, vec2(0, 10));
    for choice in 1..=7 {
        let moved = run(choice);
        assert!(
            !(moved.position == still.position && moved.turn == still.turn),
            "change {choice} did not act in its tick"
        );
    }
    let spun = run(2);
    assert_ne!(spun.turn, still.turn, "a set spin turns the body");
    let off = run(4);
    assert_ne!(off.turn, still.turn, "a force at a point turns the body");

    let mut game = marked("Masses")
        .tick_rate(RATE)
        .scene(|scene: &mut Scene| {
            scene.physics2d(Physics2d::gravity(Vec2::ZERO));
            scene.on_enter(|mut entities: Entities<'_>| {
                entities.spawn((
                    Transform2d::at(0, 0),
                    Body2d::dynamic().density(1),
                    Collider2d::circle(0.3),
                    Probe,
                ));
                entities.spawn((
                    Transform2d::at(5, 0),
                    Body2d::dynamic().density(7),
                    Collider2d::rect(2, 1),
                    Other,
                ));
            });
            scene.rules((accelerate_all, physics::step));
        })
        .test()
        .expect("starts");
    steps(&mut game, 10);
    let light = body(&game, probe(&game));
    let heavy = body(&game, game.single::<With<Other>>().expect("other"));
    assert!(heavy.mass_now() > light.mass_now() * 10);
    assert_eq!(light.velocity(), heavy.velocity());
    assert!(light.velocity().x > 0);

    let mut game = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn(floor());
            entities.spawn(ball(0, 2));
        });
        scene.rules((physics::step, listen));
    });
    let mut landed = false;
    for _ in 0..120 {
        let before = at(&game, probe(&game)).position.y;
        game.step().expect("a tick");
        let after: Seen = game.resource().expect("seen");
        if !landed && after.began >= 1 {
            // The rule after the step read the contact in the tick the ball reached the floor.
            landed = true;
            assert!(before > num(0.5) && at(&game, probe(&game)).position.y < num(0.6));
        }
    }
    assert!(landed, "the ball landed and a rule read it");
}

fn spawn_mixed(mut entities: Entities<'_>, tick: Tick) {
    if tick.number() == tick_no(1) {
        entities.spawn((
            Transform2d::at(0, 0),
            Body2d::dynamic().density(2),
            Collider2d::circle(0.5),
            Probe,
        ));
        entities.spawn((
            Transform2d::at(3, 0),
            Body2d::dynamic().mass(70),
            Collider2d::capsule(0.4, 1.8),
            Other,
        ));
    }
}

fn read_masses(bodies: Query<'_, &Body2d>, mut seen: ResMut<'_, Seen>) {
    if seen.masses.is_empty() {
        for body in &bodies {
            let _ = seen.masses.push(body.mass_now());
        }
    }
}

// (3) A body's mass is known in the tick it was spawned, before any step.
#[test]
fn a_body_knows_its_mass_in_the_tick_it_was_spawned() {
    let mut game = start(|scene| scene.rules((spawn_mixed, read_masses, physics::step)));
    game.step().expect("a tick");
    let seen: Seen = game.resource().expect("seen");
    let masses: Vec<Num> = seen.masses.iter().copied().collect();
    assert_eq!(masses.len(), 2, "{masses:?}");
    let disc = num(std::f32::consts::PI) * num(0.25) * 2;
    assert!(masses.iter().any(|&m| near(m, disc, 0.001)), "{masses:?}");
    assert!(masses.contains(&Num::from(70)), "{masses:?}");
}

const STONE: Layer = Layer::new("stone");

#[derive(Content)]
struct Map(Tilemap);

fn shapes() -> [Collider2d; 4] {
    [
        Collider2d::circle(0.5),
        Collider2d::rect(1, 0.8),
        Collider2d::capsule(0.3, 1.2),
        Collider2d::polygon(&[
            vec2(-0.6, -0.3),
            vec2(0.6, -0.3),
            vec2(0.7, 0.1),
            vec2(0, 0.5),
            vec2(-0.7, 0.1),
        ]),
    ]
}

/// One body of each shape over a solid piece (x = -10), a one-way piece (x = 0) and a
/// fixed body (x = 10), every top at y = 0.
fn grounds(mut entities: Entities<'_>, mut level: LevelMut2d<'_>, maps: Content<'_, Map>) {
    level.add_rect(Rect::new(vec2(-14, -1), vec2(-6, 0)), STONE);
    level.add_tiles(&maps.get(test_id("ledge")).0, vec2(-4, -1));
    entities.spawn((
        Transform2d::at(10, -0.5),
        Body2d::fixed(),
        Collider2d::rect(8, 1),
    ));
    for (ground, x) in (0_u32..).zip([-10, 0, 10]) {
        for (index, shape) in (0_i32..).zip(shapes()) {
            let place = Num::from(x) + Num::from(index * 2 - 3);
            entities.spawn((
                Transform2d::at(place, 1.5),
                Body2d::dynamic(),
                shape,
                Probe,
                Score(ground * 4 + index.unsigned_abs()),
            ));
        }
    }
}

#[derive(Component)]
struct Score(u32);

// (4) Every shape comes to rest on a solid piece, a one-way piece and a fixed body,
// neither passing through nor rising again.
#[test]
fn each_shape_rests_on_the_level_a_ledge_and_a_fixed_body() {
    let mut game = marked("Grounds")
        .tick_rate(RATE)
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("ledge").one_way('=', STONE));
            scene.on_enter(grounds);
            scene.rules(physics::step);
        })
        .test_setup()
        .with_content("ledge", Map(Tilemap::from_rows(["========"])))
        .start()
        .expect("starts");
    let probes: Vec<Entity> = game
        .run(|query: Query<'_, Entity, With<Probe>>| query.iter().collect::<Vec<_>>())
        .expect("probes");
    assert_eq!(probes.len(), 12);
    let mut lowest = vec![num(10.0); probes.len()];
    let mut late = vec![Num::ZERO; probes.len()];
    for tick in 0..240 {
        game.step().expect("a tick");
        for (index, &entity) in probes.iter().enumerate() {
            let y = at(&game, entity).position.y;
            lowest[index] = lowest[index].min(y);
            if tick == 179 {
                late[index] = y;
            }
        }
    }
    for (index, &entity) in probes.iter().enumerate() {
        let end = at(&game, entity).position.y;
        let moving = body(&game, entity).velocity().length();
        assert!(
            lowest[index] > num(0.2),
            "body {index} passed through: {lowest:?}"
        );
        assert!(
            end > num(0.2) && end < num(1.0),
            "body {index} rests at {end:?}"
        );
        assert!(moving < num(0.05), "body {index} still moves {moving:?}");
        assert!(
            (end - late[index]).abs() < num(0.005),
            "body {index} rose or crept: {:?} then {end:?}",
            late[index]
        );
    }
}

fn run_lift(mut lifts: Query<'_, &mut Body2d, With<Lift>>) {
    for body in &mut lifts {
        body.set_velocity(vec2(2, 0));
    }
}

fn write_lift(mut lifts: Query<'_, &mut Transform2d, With<Lift>>, mut seen: ResMut<'_, Seen>) {
    for at in &mut lifts {
        at.position += vec2(num(2.0) / Num::from(RATE_I), 0);
        at.turn += Angle::degrees(0.25);
        seen.written = at.position;
        seen.written_turn = at.turn;
    }
}

fn pushers(mut entities: Entities<'_>) {
    entities.spawn(floor());
    entities.spawn((
        Transform2d::at(-3, 0.5),
        Body2d::kinematic(),
        Collider2d::rect(1, 1),
        Lift,
    ));
    entities.spawn((
        Transform2d::at(0, 0.5),
        Body2d::dynamic().density(3),
        Collider2d::rect(1, 1),
        Probe,
    ));
}

// (5) A kinematic body moved by its velocity, and one moved by writing its transform, each
// push a dynamic body and are not slowed; the second ends where the rule wrote it.
#[test]
fn kinematic_bodies_push_and_a_written_one_ends_where_it_was_put() {
    for written in [false, true] {
        let mut game = start(move |scene| {
            scene.on_enter(pushers);
            if written {
                scene.rules((write_lift, physics::step));
            } else {
                scene.rules((run_lift, physics::step));
            }
        });
        let lift = game.single::<With<Lift>>().expect("lift");
        for tick in 1..=180_i32 {
            game.step().expect("a tick");
            let place = at(&game, lift);
            if written {
                let seen: Seen = game.resource().expect("seen");
                assert!(place.position == seen.written, "tick {tick}");
                assert_eq!(place.turn, seen.written_turn, "tick {tick}");
            } else {
                let expected = num(-3.0) + num(2.0) * Num::from(tick) / Num::from(RATE_I);
                assert!(
                    near(place.position.x, expected, 0.001),
                    "the lift was slowed: {:?} at tick {tick}",
                    place.position
                );
            }
        }
        let crate_at = at(&game, probe(&game)).position;
        let lift_at = at(&game, lift).position;
        assert!(crate_at.x > num(2.0), "the crate was pushed: {crate_at:?}");
        assert!(
            crate_at.x - lift_at.x > num(0.9),
            "the crate is not inside the lift"
        );
    }
}

fn shove(mut bodies: Query<'_, (&mut Body2d, &Transform2d), With<Probe>>, tick: Tick) {
    for (body, at) in &mut bodies {
        if tick.number() < tick_no(30) {
            body.push_at(vec2(1500, 0), at.position + vec2(0, 0.8));
        }
    }
}

fn striker(mut entities: Entities<'_>, tick: Tick, bodies: Query<'_, &Transform2d, With<Probe>>) {
    if tick.number() == tick_no(40) {
        for at in &bodies {
            entities.spawn((
                Transform2d::at(at.position.x - 2, at.position.y + 0.6),
                Body2d::dynamic().density(4).moving(vec2(25, 0)),
                Collider2d::circle(0.2),
            ));
        }
    }
}

// (6) An upright capsule pushed at its top and struck off its centre keeps its turn; the
// same capsule without upright turns.
#[test]
fn an_upright_character_keeps_its_turn() {
    for upright in [true, false] {
        let mut game = start(move |scene| {
            scene.on_enter(move |mut entities: Entities<'_>| {
                entities.spawn(floor());
                let body = Body2d::dynamic().mass(70).friction(0.9);
                let body = if upright { body.upright() } else { body };
                entities.spawn((
                    Transform2d::at(0, 0.9),
                    body,
                    Collider2d::capsule(0.4, 1.8),
                    Probe,
                ));
            });
            scene.rules((shove, striker, physics::step));
        });
        steps(&mut game, 150);
        let worker = at(&game, probe(&game));
        assert!(worker.position.x > num(0.3), "{worker:?}");
        if upright {
            assert_eq!(worker.turn, Angle::ZERO, "an upright body keeps its turn");
            assert_eq!(body(&game, probe(&game)).spin(), Num::ZERO);
        } else {
            assert_ne!(worker.turn, Angle::ZERO, "a free capsule turns");
        }
    }
}

fn lift_ball(mut bodies: Query<'_, &mut Body2d, With<Probe>>, tick: Tick) {
    if tick.number() == tick_no(100) {
        for body in &mut bodies {
            body.set_velocity(vec2(0, 8));
        }
    }
}

// (7) A pair gives one Began, one Pressed each tick its impulse is above the threshold,
// and one Ended; a contact with the level names one entity; no threshold, no Pressed.
#[test]
fn contacts_begin_press_and_end_and_name_their_entities() {
    for threshold in [true, false] {
        let mut game = start(move |scene| {
            if threshold {
                scene.physics2d(Physics2d::default().report_above(0.5));
            }
            scene.on_enter(|mut entities: Entities<'_>, mut level: LevelMut2d<'_>| {
                entities.spawn(floor());
                entities.spawn(ball(0, 2));
                entities.spawn(ball(10, 2));
                level.add_rect(Rect::new(vec2(8, -1), vec2(12, 0.2)), STONE);
            });
            scene.rules((lift_ball, physics::step, listen));
        });
        let ground = game
            .run(|q: Query<'_, Entity, Without<Probe>>| q.iter().next())
            .expect("query")
            .expect("floor");
        let mut events = Vec::new();
        for _ in 0..200 {
            game.step().expect("a tick");
            events.extend(game.events::<Contact2d>());
        }
        let seen: Seen = game.resource().expect("seen");
        assert!(seen.began >= 2, "{}", seen.began);
        assert!(seen.level >= 1, "a level contact names one entity");
        assert_eq!(seen.bad_press, 0, "every press is above the threshold");
        assert!(
            seen.most_presses_a_tick <= 2,
            "one press a pair a tick: {}",
            seen.most_presses_a_tick
        );
        if threshold {
            assert!(seen.pressed > 0);
        } else {
            assert_eq!(seen.pressed, 0, "no threshold, no press");
        }
        assert!(seen.ended >= 2, "the lifted balls end their contacts");
        let first = events
            .iter()
            .find(|c| c.kind == ContactKind::Began && c.involves(ground))
            .expect("a ball met the floor");
        assert!(first.b.is_some());
        assert!(first.speed > 0 && first.normal.length() > num(0.99));
        assert!(first.other(ground).is_some());
        let level = events
            .iter()
            .find(|c| c.kind == ContactKind::Began && c.b.is_none())
            .expect("a ball met the level");
        assert_eq!(level.entities().count(), 1);
        assert!(level.point.x > num(9.0));
    }
}

fn roll(mut entities: Entities<'_>) {
    entities.spawn(floor());
    entities.spawn((
        Transform2d::at(0, 0.5),
        Body2d::dynamic().friction(0.8).moving(vec2(3, 0)),
        Collider2d::circle(0.5),
        Sprite::named("ball"),
        Probe,
    ));
}

// (8) After the step the entity's transform holds the body's place and turn: a rolling ball
// turns the way it rolls, and the test screen shows its sprite there.
#[test]
fn a_rolling_ball_turns_the_way_it_rolls_on_screen() {
    let mut game = marked("Roll")
        .tick_rate(RATE)
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(40.0, 20.0));
            scene.on_enter(roll);
            scene.rules(physics::step);
        })
        .test()
        .expect("starts");
    steps(&mut game, 19);
    let ball = probe(&game);
    let place = at(&game, ball);
    let spin = body(&game, ball).spin();
    assert!(spin < 0, "rolling right turns clockwise: {spin:?}");
    assert!(place.position.x > num(0.5));
    assert!(place.turn != Angle::ZERO);
    // Step to tick 20 so the published page's previous pose (drawn at alpha = 0) is tick 19,
    // then step to tick 21 and verify the picture's sprite pose advances to tick 20.
    game.step().expect("tick 20");
    let next_place = at(&game, ball);
    assert!(next_place.position.x > place.position.x);
    game.screen().picture(true).expect("a picture");
    let look = game.screen().sprite_look(ball).expect("the ball's sprite");
    assert_eq!(look.turn, 0.0);
    let pose = game
        .screen()
        .sprite_pose(ball)
        .expect("the ball's drawn sprite pose");
    assert!(
        (num(pose.position[0]) - place.position.x).abs() < num(1e-4)
            && (num(pose.position[1]) - place.position.y).abs() < num(1e-4),
        "sprite position {:?} against {:?}",
        pose.position,
        place.position
    );
    let direction = place.turn.direction();
    assert!(
        (num(pose.turn.cos()) - direction.x).abs() < num(1e-3)
            && (num(pose.turn.sin()) - direction.y).abs() < num(1e-3)
            && pose.turn.abs() > 0.1,
        "sprite turn {} against {:?}",
        pose.turn,
        direction
    );
    game.step().expect("tick 21");
    game.screen().picture(true).expect("next picture");
    let next_pose = game
        .screen()
        .sprite_pose(ball)
        .expect("the ball's next drawn sprite pose");
    assert!(
        (num(next_pose.position[0]) - next_place.position.x).abs() < num(1e-4)
            && (num(next_pose.position[1]) - next_place.position.y).abs() < num(1e-4),
        "next sprite position {:?} against {:?}",
        next_pose.position,
        next_place.position
    );
    let next_dir = next_place.turn.direction();
    assert!(
        (num(next_pose.turn.cos()) - next_dir.x).abs() < num(1e-3)
            && (num(next_pose.turn.sin()) - next_dir.y).abs() < num(1e-3)
            && (next_pose.turn - pose.turn).abs() > 1e-3,
        "next sprite turn {} against {:?} (was {})",
        next_pose.turn,
        next_dir,
        pose.turn
    );
}

fn teleport(mut bodies: Query<'_, &mut Transform2d, With<Probe>>, tick: Tick) {
    if tick.number() == tick_no(10) {
        for at in &mut bodies {
            at.position = vec2(20, 5);
            at.turn = Angle::degrees(37);
        }
    }
}

// (9) A rule's write to a dynamic body's transform puts the body there with its velocity.
#[test]
fn writing_a_dynamic_body_transform_teleports_it_with_its_velocity() {
    let mut game = start(|scene| {
        scene.physics2d(Physics2d::gravity(Vec2::ZERO));
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(0, 0),
                Body2d::dynamic().upright().moving(vec2(3, 1)),
                Collider2d::circle(0.5),
                Probe,
            ));
        });
        scene.rules((teleport, physics::step));
    });
    steps(&mut game, 10);
    let ball = probe(&game);
    let place = at(&game, ball).position;
    let expected = vec2(20, 5) + vec2(3, 1) / Num::from(RATE_I);
    assert!(
        (place - expected).length() < num(0.0001),
        "{place:?} against {expected:?}"
    );
    assert_eq!(body(&game, ball).velocity(), vec2(3, 1));
    steps(&mut game, 1);
    assert_eq!(at(&game, ball).turn, Angle::degrees(37));
}

fn flip(mut physics: ResMut<'_, Physics2d>, tick: Tick) {
    if tick.number() == tick_no(30) {
        physics.set_gravity(vec2(0, 9.81));
    }
}

// (10) A rule changes gravity through the one Physics2d; a body with no share of gravity
// does not fall.
#[test]
fn a_rule_changes_gravity_and_a_body_without_a_share_floats() {
    let mut game = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn(ball(0, 10));
            entities.spawn((
                Transform2d::at(5, 10),
                Body2d::dynamic().gravity_scale(0),
                Collider2d::circle(0.5),
                Other,
            ));
        });
        scene.rules((flip, physics::step));
    });
    steps(&mut game, 90);
    assert!(body(&game, probe(&game)).velocity().y > num(2.0));
    let floater = game.single::<With<Other>>().expect("floater");
    assert_eq!(at(&game, floater).position, vec2(5, 10));
    let gravity: Physics2d = game.resource().expect("physics");
    assert_eq!(gravity.gravity_now(), vec2(0, 9.81));
}

fn pile(mut entities: Entities<'_>) {
    entities.spawn(floor());
    for level in 0..3 {
        entities.spawn((
            Transform2d::at(0, Num::from(level) + num(0.5)),
            Body2d::dynamic(),
            Collider2d::rect(1, 1),
            Pile,
        ));
    }
}

fn borrow_all(mut bodies: Query<'_, &mut Body2d>, mut seen: ResMut<'_, Seen>) {
    for body in &mut bodies {
        if body.asleep() {
            seen.found += 0;
        }
    }
}

fn stir(
    mut bodies: Query<'_, (&mut Body2d, &mut Transform2d), With<Pile>>,
    poke: Res<'_, Poke>,
    mut seen: ResMut<'_, Seen>,
) {
    if poke.0 == 0 || seen.found == 1 {
        return;
    }
    if let Some((body, at)) = bodies.iter_mut().last() {
        if !body.asleep() {
            return;
        }
        seen.found = 1;
        match poke.0 {
            1 => body.set_velocity(vec2(0.1, 0)),
            2 => body.set_spin(0.05),
            3 => body.push(vec2(1, 0)),
            4 => body.impulse(vec2(0.1, 0)),
            5 => body.accelerate(vec2(1, 0)),
            6 => body.wake(),
            _ => at.position += vec2(0.01, 0),
        }
    }
}

// (11) A sleeping pile stays asleep under a rule that borrows every body mutably, and each
// call, and a write to a transform, wakes the whole island.
#[test]
fn a_borrow_leaves_a_pile_asleep_and_a_call_wakes_it_whole() {
    let asleep = |game: &mut TestGame| {
        game.run(|q: Query<'_, &Body2d, With<Pile>>| {
            q.iter().map(Body2d::asleep).collect::<Vec<_>>()
        })
        .expect("query")
    };
    let mut game = start(|scene| {
        scene.on_enter(pile);
        scene.rules((borrow_all, physics::step));
    });
    steps(&mut game, 240);
    assert_eq!(asleep(&mut game), [true; 3], "the pile slept");
    let digest_tick = game.digest();
    let _ = digest_tick;
    steps(&mut game, 120);
    assert_eq!(asleep(&mut game), [true; 3], "a borrow wakes nothing");

    for call in 1..=7_u8 {
        let mut game = marked("Stir")
            .tick_rate(RATE)
            .resource(Seen::default())
            .resource(Poke(call))
            .scene(|scene: &mut Scene| {
                scene.on_enter(pile);
                scene.rules((stir, physics::step));
            })
            .test()
            .expect("starts");
        let mut woke = false;
        for _ in 0..400 {
            let seen: Seen = game.resource().expect("seen");
            let before = seen.found;
            game.step().expect("a tick");
            let seen: Seen = game.resource().expect("seen");
            if before == 0 && seen.found == 1 {
                assert_eq!(
                    asleep(&mut game),
                    [false; 3],
                    "call {call} woke the whole island"
                );
                woke = true;
                break;
            }
        }
        assert!(woke, "call {call}: the pile never slept");
    }
}

fn find(space: Space2d<'_>, mut seen: ResMut<'_, Seen>) {
    seen.found = u32::try_from(space.within(vec2(0, 0), 0.1).count()).expect("few");
}

// (12) A collider with no body is found by Space2d, is not moved and stops no body.
#[test]
fn a_collider_without_a_body_detects_and_never_pushes() {
    let mut game = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((Transform2d::at(0, 0), Collider2d::rect(4, 1), Other));
            entities.spawn(ball(0, 3));
        });
        scene.rules((physics::step, find));
    });
    steps(&mut game, 90);
    let seen: Seen = game.resource().expect("seen");
    assert!(seen.found >= 1, "Space2d finds the sensor");
    let sensor = game.single::<With<Other>>().expect("sensor");
    assert_eq!(at(&game, sensor).position, Vec2::ZERO);
    assert!(
        at(&game, probe(&game)).position.y < num(-3.0),
        "the ball fell through"
    );
}

fn spawn_loose(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(0, 0), Body2d::dynamic()));
}

// (13) A body that cannot be made is refused at startup by its prefab's name, and a rule's
// spawn of a body with no collider refuses the tick and names the rule.
#[test]
fn a_body_that_cannot_be_made_is_refused_by_name() {
    let binary = env!("CARGO_BIN_EXE_sdk-fixture-body-prefabs");
    let sound = crate::fixture(binary, &["sound"]);
    assert!(String::from_utf8_lossy(&sound.stdout).contains("started"));
    for (case, prefab, fault) in [
        ("no-collider", "loose", "no Collider2d"),
        ("offset", "shifted", "offset"),
        ("nine", "nonagon", "9 points"),
        ("concave", "dented", "polygon"),
        ("polygon-alone", "bodiless", "no Body2d"),
    ] {
        let output = crate::fixture(binary, &[case]);
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("T0251"), "{case}: {text}");
        assert!(text.contains(prefab), "{case} names its prefab: {text}");
        assert!(text.contains(fault), "{case}: {text}");
    }
    let mut game = start(|scene| scene.rules((spawn_loose, physics::step)));
    let error = game.step().expect_err("the spawn is refused").to_string();
    assert!(error.contains("T0251"), "{error}");
    assert!(error.contains("spawn_loose"), "names the rule: {error}");

    let mut game = start(|scene| scene.rules(physics::step));
    let ball = |body: Body2d| (Transform2d::at(0, 0), body, Collider2d::circle(1));
    let body = Body2d::dynamic;
    for light in [
        body().mass(0),
        body().mass(-1),
        body().density(0),
        body().density(-1),
    ] {
        let error = game.spawn(ball(light)).expect_err("refused").to_string();
        assert!(
            error.contains("T0251") && error.contains("not above zero"),
            "{error}"
        );
    }
    game.spawn(ball(Body2d::kinematic().mass(0)))
        .expect("only a dynamic body has a mass");
}

/// The recorded game's rules, in the rules module a recording needs.
mod recorded {
    use super::*;

    pub(super) fn pile(mut entities: Entities<'_>) {
        entities.spawn(floor());
        for level in 0..3 {
            entities.spawn((
                Transform2d::at(0, Num::from(level) + num(0.5)),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
            ));
        }
    }

    pub(super) fn hit_pile(mut entities: Entities<'_>, tick: Tick) {
        if tick.number() == Tick::test(60).number() {
            entities.spawn((
                Transform2d::at(-6, 1.5),
                Body2d::dynamic().density(3).moving(vec2(12, 2)),
                Collider2d::circle(0.4),
            ));
        }
    }
}

fn bodies_game() -> Game {
    Game::new("Recorded bodies")
        .tick_rate(RATE)
        .add(RulesModule::declared(
            module_path!(),
            "crate::bodies2d::recorded",
            Some("bodies"),
            None,
            (None, None, "it", None),
        ))
        .scene(|scene: &mut Scene| {
            scene.physics2d(Physics2d::default().report_above(1));
            scene.on_enter(recorded::pile);
            scene.rules((recorded::hit_pile, physics::step));
        })
}

// (14) A recorded run of a game of bodies replays to the same world at every tick.
#[test]
fn a_recorded_run_of_bodies_replays_tick_for_tick() {
    let mut game = bodies_game().test().expect("starts");
    game.start_recording().expect("records");
    let mut digests = Vec::new();
    for _ in 0..240 {
        game.step().expect("a tick");
        digests.push(game.digest());
    }
    let run = game.finish_recording().expect("a recording");
    let recorded: Vec<u64> = run.digests().map(|(_, digest)| digest).collect();
    assert!(recorded.len() >= 240);
    let replayed = bodies_game()
        .play_run(run)
        .expect("replays without diverging");
    assert_eq!(replayed.digest(), *digests.last().expect("ticks"));
    assert!(
        recorded.ends_with(&digests),
        "the recording holds every tick's digest"
    );
}

#[derive(Component)]
struct Support;

#[derive(Component)]
struct Upper;

#[derive(Component)]
struct SecondPile;

#[derive(Resource, Default)]
struct FloorHandle(Option<LevelPiece>);

#[derive(Data, Copy)]
struct LoggedContact {
    kind: ContactKind,
    a: Entity,
    b: Option<Entity>,
    point: Vec2,
    normal: Vec2,
}

#[derive(Resource, Default)]
struct PairLog {
    entries: [Option<LoggedContact>; 16],
    len: u32,
}

fn log_pair_contacts(contacts: Events<'_, Contact2d>, mut log: ResMut<'_, PairLog>) {
    for c in contacts.read() {
        let idx = log.len as usize;
        if idx < log.entries.len() {
            log.entries[idx] = Some(LoggedContact {
                kind: c.kind,
                a: c.a,
                b: c.b,
                point: c.point,
                normal: c.normal,
            });
            log.len += 1;
        }
    }
}

fn start_marked(scene: impl FnOnce(&mut Scene)) -> TestGame {
    marked("Bodies")
        .component::<Support>()
        .component::<Upper>()
        .component::<SecondPile>()
        .tick_rate(RATE)
        .scene(scene)
        .test()
        .expect("the game starts")
}

// Review findings 1 & 9: teleporting a sleeping support far away wakes its previous island
// on the same tick, and the Ended event preserves the last contact point and normal.
#[test]
fn teleporting_support_far_away_wakes_upper_crate_and_ended_keeps_geometry() {
    let mut game = start_marked(|scene| {
        scene.resource(PairLog::default());
        scene.on_enter(|mut level: LevelMut2d<'_>, mut entities: Entities<'_>| {
            level.add_rect(Rect::new(vec2(-10, -1), vec2(10, 0)), Layer::new("ground"));
            entities.spawn((
                Transform2d::at(0, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Support,
            ));
            entities.spawn((
                Transform2d::at(0, 1.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Upper,
            ));
        });
        scene.rules((physics::step, log_pair_contacts));
    });
    steps(&mut game, 120);
    let support = game
        .run(|q: Query<'_, Entity, With<Support>>| q.iter().next().expect("support"))
        .expect("support");
    let upper = game
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("upper"))
        .expect("upper");
    assert!(body(&game, support).asleep() && body(&game, upper).asleep());
    game.run(|mut log: ResMut<'_, PairLog>| *log = PairLog::default())
        .expect("clear log");
    game.run(|mut q: Query<'_, &mut Transform2d, With<Support>>| {
        for at in &mut q {
            at.position.x = num(4.0);
        }
    })
    .expect("teleport support");
    game.step().expect("step after teleport");
    assert!(
        !body(&game, upper).asleep(),
        "upper crate must wake on the same tick"
    );
    let log: PairLog = game.resource().expect("log");
    let ended = log.entries[..log.len as usize]
        .iter()
        .flatten()
        .find(|c| {
            c.kind == ContactKind::Ended
                && ((c.a == support && c.b == Some(upper))
                    || (c.a == upper && c.b == Some(support)))
        })
        .expect("pair Ended event");
    assert!(
        ended.point != Vec2::ZERO && ended.normal != Vec2::ZERO,
        "Ended must keep meaningful contact point and normal: {ended:?}"
    );
    steps(&mut game, 60);
    assert!(
        at(&game, upper).position.y < num(0.6),
        "upper crate fell to the floor: {:?}",
        at(&game, upper).position
    );
}

// Review finding 2: removing a level floor with another distant level rect present preserves
// the surviving piece's identity, wakes sleeping crates, and emits Ended once with geometry.
#[test]
fn removing_level_floor_with_distant_solid_wakes_and_ends_contact_once() {
    let mut game = start_marked(|scene| {
        scene.resource(FloorHandle::default());
        scene.resource(PairLog::default());
        scene.on_enter(
            |mut level: LevelMut2d<'_>,
             mut entities: Entities<'_>,
             mut floor_handle: ResMut<'_, FloorHandle>| {
                let piece =
                    level.add_rect(Rect::new(vec2(-4, -1), vec2(4, 0)), Layer::new("ground"));
                level.add_rect(Rect::new(vec2(12, -1), vec2(14, 0)), Layer::new("ground"));
                floor_handle.0 = Some(piece);
                entities.spawn((
                    Transform2d::at(0, 0.5),
                    Body2d::dynamic(),
                    Collider2d::rect(1, 1),
                    Support,
                ));
                entities.spawn((
                    Transform2d::at(0, 1.5),
                    Body2d::dynamic(),
                    Collider2d::rect(1, 1),
                    Upper,
                ));
            },
        );
        scene.rules((physics::step, log_pair_contacts));
    });
    steps(&mut game, 120);
    let support = game
        .run(|q: Query<'_, Entity, With<Support>>| q.iter().next().expect("support"))
        .expect("support");
    let upper = game
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("upper"))
        .expect("upper");
    assert!(body(&game, support).asleep() && body(&game, upper).asleep());
    game.run(|mut log: ResMut<'_, PairLog>| *log = PairLog::default())
        .expect("clear");
    game.run(
        |mut level: LevelMut2d<'_>, floor_handle: Res<'_, FloorHandle>| {
            level.remove(floor_handle.0.expect("floor piece"));
        },
    )
    .expect("remove floor");
    game.step().expect("step after floor removal");
    assert!(
        !body(&game, support).asleep() && !body(&game, upper).asleep(),
        "both crates must wake when their floor is removed"
    );
    let log: PairLog = game.resource().expect("log");
    let level_ends: Vec<_> = log.entries[..log.len as usize]
        .iter()
        .flatten()
        .filter(|c| c.kind == ContactKind::Ended && c.a == support && c.b.is_none())
        .collect();
    assert_eq!(
        level_ends.len(),
        1,
        "exactly one level Ended: {level_ends:?}"
    );
    assert!(
        level_ends[0].normal != Vec2::ZERO,
        "level Ended keeps normal: {:?}",
        level_ends[0]
    );
    steps(&mut game, 30);
    assert!(at(&game, support).position.y < num(-0.5));
}

// Review finding 3: adding a level solid overlapping one of two sleeping piles wakes only
// that pile and resolves contact on the same tick.
#[test]
fn adding_level_solid_wakes_only_the_touched_sleeping_pile() {
    let mut game = start_marked(|scene| {
        scene.on_enter(|mut level: LevelMut2d<'_>, mut entities: Entities<'_>| {
            level.add_rect(Rect::new(vec2(-20, -1), vec2(20, 0)), Layer::new("ground"));
            entities.spawn((
                Transform2d::at(0, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Support,
            ));
            entities.spawn((
                Transform2d::at(0, 1.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Upper,
            ));
            entities.spawn((
                Transform2d::at(10, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                SecondPile,
            ));
        });
        scene.rules(physics::step);
    });
    steps(&mut game, 120);
    let support = game
        .run(|q: Query<'_, Entity, With<Support>>| q.iter().next().expect("support"))
        .expect("support");
    let upper = game
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("upper"))
        .expect("upper");
    let other = game
        .run(|q: Query<'_, Entity, With<SecondPile>>| q.iter().next().expect("other"))
        .expect("other");
    assert!(
        body(&game, support).asleep() && body(&game, upper).asleep() && body(&game, other).asleep()
    );
    game.run(|mut level: LevelMut2d<'_>| {
        level.add_rect(Rect::new(vec2(-1, 0), vec2(1, 0.3)), Layer::new("ground"));
    })
    .expect("add solid");
    game.step().expect("step after adding solid");
    assert!(
        !body(&game, support).asleep() && !body(&game, upper).asleep(),
        "touched pile must wake"
    );
    assert!(
        body(&game, other).asleep(),
        "untouched pile must stay asleep"
    );
    steps(&mut game, 30);
    assert!(
        at(&game, support).position.y > num(0.75),
        "support pushed out of new solid: {:?}",
        at(&game, support).position
    );
}

fn remove_collider_rule(mut entities: Entities<'_>, q: Query<'_, Entity, With<Support>>) {
    if let Some(e) = q.iter().next() {
        entities.remove::<Collider2d>(e);
    }
}

// Review findings 4 & 8: component edits preserve the body/collider invariant (or refuse the
// tick naming the rule), and spawning with a copied shaped body binds to the new collider.
#[test]
fn component_edits_and_copied_body_spawns_keep_shape_and_mass_invariant() {
    // Removing a collider from a body refuses the tick naming the rule without committing.
    let mut bad = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(0, 1),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Support,
            ));
        });
        scene.rules((remove_collider_rule, physics::step));
    });
    let err = bad
        .step()
        .expect_err("removing Collider2d from Body2d must be refused");
    assert!(
        err.to_string().contains("remove_collider_rule"),
        "refusal names the rule: {err}"
    );
    assert!(
        bad.run(|q: Query<'_, &Collider2d, With<Support>>| q.iter().count())
            .expect("query")
            == 1,
        "refused removal left collider intact"
    );

    // Replacing collider or body via Entities::insert and via Query<&mut _>, plus spawning
    // with a copy of an already-shaped body on a 2x2 rect.
    let mut game = start_marked(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(0, 2),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Support,
            ));
        });
        scene.rules(physics::step);
    });
    let e = game
        .run(|q: Query<'_, Entity, With<Support>>| q.iter().next().expect("support"))
        .expect("support");
    assert!((body(&game, e).mass_now() - num(1.0)).abs() < num(1e-4));

    // Copy shaped 1x1 body onto a new 2x2 rect entity (finding 8): mass must be 4 immediately.
    let copied_body = body(&game, e);
    let spawned = game
        .run(move |mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(5, 2),
                copied_body,
                Collider2d::rect(2, 2),
                Upper,
            ))
        })
        .expect("spawn copied");
    assert!(
        (body(&game, spawned).mass_now() - num(4.0)).abs() < num(1e-4),
        "copied body on 2x2 rect must have mass 4, got {:?}",
        body(&game, spawned).mass_now()
    );

    // Replace collider via Entities::insert -> mass updates from 1 to 3 before next step.
    game.run(move |mut entities: Entities<'_>| {
        entities.insert(e, Collider2d::rect(1, 3));
    })
    .expect("replace collider");
    assert!(
        (body(&game, e).mass_now() - num(3.0)).abs() < num(1e-4),
        "replaced collider mass must be 3, got {:?}",
        body(&game, e).mass_now()
    );

    // Replace body via direct Query<&mut Body2d> assignment with density 2 -> mass 6 (not pi!).
    game.run(|mut q: Query<'_, &mut Body2d, With<Support>>| {
        for b in &mut q {
            *b = Body2d::dynamic().density(2);
        }
    })
    .expect("replace body");
    assert!(
        (body(&game, e).mass_now() - num(6.0)).abs() < num(1e-4),
        "replaced body with density 2 on 1x3 rect must have mass 6, got {:?}",
        body(&game, e).mass_now()
    );

    // Replace collider via Query<&mut Collider2d> back to 1x1 -> mass updates to 2.
    game.run(|mut q: Query<'_, &mut Collider2d, With<Support>>| {
        for c in &mut q {
            *c = Collider2d::rect(1, 1);
        }
    })
    .expect("mutate collider");
    assert!(
        (body(&game, e).mass_now() - num(2.0)).abs() < num(1e-4),
        "mutated collider back to 1x1 with density 2 must have mass 2, got {:?}",
        body(&game, e).mass_now()
    );
}

// Review finding 5: whole-resource replacement of Physics2d in a rule preserves the scene's
// sub-step count while gravity and report_above changes take effect.
#[test]
fn whole_resource_replacement_preserves_scene_substeps() {
    let mut game = start(|scene| {
        scene.physics2d(Physics2d::default().substeps(6));
        scene.rules(physics::step);
    });
    game.run(|mut physics: ResMut<'_, Physics2d>| {
        *physics = Physics2d::gravity(vec2(0, -2)).report_above(10).substeps(1);
    })
    .expect("replace Physics2d");
    let p: Physics2d = game.resource().expect("Physics2d");
    assert_eq!(p.substeps_now(), 6, "scene substeps must be preserved");
    assert_eq!(p.gravity_now(), vec2(0, -2));
    assert_eq!(p.report_above_now(), Some(num(10.0)));
}

#[derive(Actions)]
struct EditCtrl {
    #[bind(Key::Space)]
    trigger: Button,
}

fn ctrl_offset_collider(collider: &mut Collider2d, input: &EditCtrl) {
    if input.trigger.held {
        *collider = Collider2d::rect(1, 1).offset(0, 1);
    }
}

fn ctrl_resize_collider(collider: &mut Collider2d, input: &EditCtrl) {
    if input.trigger.held {
        *collider = Collider2d::rect(2, 2);
    }
}

fn ctrl_replace_body(body: &mut Body2d, input: &EditCtrl) {
    if input.trigger.held {
        *body = Body2d::dynamic().density(2).upright();
    }
}

// Review Must Fix 2 (E4a, E4b, E4c): character control function &mut Collider2d and
// &mut Body2d parameters enforce the body/collider invariant and reshape immediately.
#[test]
fn control_function_body_and_collider_edits_keep_invariant() {
    // E4a: offset collider in control function refuses with T0251.
    let mut bad = Game::new("CtrlOffset")
        .tick_rate(RATE)
        .scene(|scene: &mut Scene| {
            scene
                .players()
                .spawn(|_: Joined| {
                    (
                        Transform2d::at(0, 2),
                        Body2d::dynamic().upright(),
                        Collider2d::rect(1, 1),
                    )
                })
                .control(ctrl_offset_collider);
            scene.rules(physics::step);
        })
        .test()
        .expect("starts");
    bad.player(Player::FIRST).hold(EditCtrl::TRIGGER);
    let err = bad
        .step()
        .expect_err("control function offset collider must be refused");
    assert!(err.to_string().contains("T0251"), "expected T0251: {err}");

    // E4b: resizing collider in control function updates mass from 1 to 4.
    let mut resize = Game::new("CtrlResize")
        .tick_rate(RATE)
        .scene(|scene: &mut Scene| {
            scene
                .players()
                .spawn(|_: Joined| {
                    (
                        Transform2d::at(0, 2),
                        Body2d::dynamic().density(1).upright(),
                        Collider2d::rect(1, 1),
                    )
                })
                .control(ctrl_resize_collider);
            scene.rules(physics::step);
        })
        .test()
        .expect("starts");
    let hero = resize.character(Player::FIRST).expect("hero");
    assert!((body(&resize, hero).mass_now() - num(1.0)).abs() < num(1e-4));
    resize.player(Player::FIRST).hold(EditCtrl::TRIGGER);
    resize.step().expect("resize step");
    assert!(
        (body(&resize, hero).mass_now() - num(4.0)).abs() < num(1e-4),
        "control resize must give mass 4, got {:?}",
        body(&resize, hero).mass_now()
    );

    // E4c: assigning a fresh Body2d in control function on a 2x2 character gives mass 8 (not pi).
    let mut replace = Game::new("CtrlReplace")
        .tick_rate(RATE)
        .scene(|scene: &mut Scene| {
            scene
                .players()
                .spawn(|_: Joined| {
                    (
                        Transform2d::at(5, 3),
                        Body2d::dynamic().density(1).upright(),
                        Collider2d::rect(2, 2),
                    )
                })
                .control(ctrl_replace_body);
            scene.rules(physics::step);
        })
        .test()
        .expect("starts");
    let hero = replace.character(Player::FIRST).expect("hero");
    replace.player(Player::FIRST).hold(EditCtrl::TRIGGER);
    replace.step().expect("replace step");
    assert!(
        (body(&replace, hero).mass_now() - num(8.0)).abs() < num(1e-4),
        "control body replace with density 2 on 2x2 must give mass 8, got {:?}",
        body(&replace, hero).mass_now()
    );
}

// Review Must Fix 2 (E2a, E2b, E3a): fixed-body collider edits wake sleeping islands that
// lost support or became overlapped, and combined Transform2d + Collider2d edits preserve
// placed so physics::step still sees the move.
#[test]
fn fixed_body_collider_and_combined_transform_edits_wake_sleeping_islands() {
    // E2a: shrinking a Body2d::fixed() floor wakes the sleeping crate that lost support.
    let mut shrink = start_marked(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(0, -0.5),
                Body2d::fixed(),
                Collider2d::rect(8, 1),
                Support,
            ));
            entities.spawn((
                Transform2d::at(2, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Upper,
            ));
        });
        scene.rules(physics::step);
    });
    steps(&mut shrink, 120);
    let floor_e = shrink
        .run(|q: Query<'_, Entity, With<Support>>| q.iter().next().expect("floor"))
        .expect("floor");
    let crate_e = shrink
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("crate"))
        .expect("crate");
    assert!(body(&shrink, crate_e).asleep());
    shrink
        .run(move |mut entities: Entities<'_>| {
            entities.insert(floor_e, Collider2d::rect(1, 1));
        })
        .expect("shrink floor");
    steps(&mut shrink, 30);
    assert!(
        !body(&shrink, crate_e).asleep() && at(&shrink, crate_e).position.y < num(0.0),
        "crate must wake and fall after fixed floor shrinks: {:?}, asleep={}",
        at(&shrink, crate_e).position,
        body(&shrink, crate_e).asleep()
    );

    // E2b: expanding a Body2d::fixed() post into one of two sleeping piles wakes only that pile.
    let mut expand = start_marked(|scene| {
        scene.on_enter(|mut level: LevelMut2d<'_>, mut entities: Entities<'_>| {
            level.add_rect(Rect::new(vec2(-20, -1), vec2(20, 0)), Layer::new("ground"));
            entities.spawn((
                Transform2d::at(-2, 0.5),
                Body2d::fixed(),
                Collider2d::rect(1, 1),
                Support,
            ));
            entities.spawn((
                Transform2d::at(0, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Upper,
            ));
            entities.spawn((
                Transform2d::at(10, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                SecondPile,
            ));
        });
        scene.rules(physics::step);
    });
    steps(&mut expand, 120);
    let upper_e = expand
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("upper"))
        .expect("upper");
    let other_e = expand
        .run(|q: Query<'_, Entity, With<SecondPile>>| q.iter().next().expect("other"))
        .expect("other");
    assert!(body(&expand, upper_e).asleep() && body(&expand, other_e).asleep());
    expand
        .run(|mut q: Query<'_, &mut Collider2d, With<Support>>| {
            for c in &mut q {
                *c = Collider2d::rect(3.6, 1);
            }
        })
        .expect("expand post");
    expand.step().expect("step after expand");
    assert!(
        !body(&expand, upper_e).asleep(),
        "overlapped crate must wake"
    );
    assert!(
        body(&expand, other_e).asleep(),
        "untouched pile must stay asleep"
    );

    // E3a: moving a Body2d::fixed() support and resizing its Collider2d in the same query
    // still wakes the upper sleeping crate.
    let mut combined = start_marked(|scene| {
        scene.on_enter(|mut level: LevelMut2d<'_>, mut entities: Entities<'_>| {
            level.add_rect(Rect::new(vec2(-20, -1), vec2(20, 0)), Layer::new("ground"));
            entities.spawn((
                Transform2d::at(0, 0.5),
                Body2d::fixed(),
                Collider2d::rect(2, 1),
                Support,
            ));
            entities.spawn((
                Transform2d::at(0, 1.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Upper,
            ));
        });
        scene.rules(physics::step);
    });
    steps(&mut combined, 120);
    let upper_e = combined
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("upper"))
        .expect("upper");
    assert!(body(&combined, upper_e).asleep());
    combined
        .run(
            |mut q: Query<'_, (&mut Transform2d, &mut Collider2d), With<Support>>| {
                for (at, c) in &mut q {
                    at.position.x = num(5.0);
                    *c = Collider2d::rect(1, 1);
                }
            },
        )
        .expect("move and resize support");
    steps(&mut combined, 40);
    assert!(
        !body(&combined, upper_e).asleep() && at(&combined, upper_e).position.y < num(0.6),
        "upper crate must wake and fall after combined move+resize: {:?}",
        at(&combined, upper_e).position
    );
}

// Review Must Fix 2 (E5a, E6): copying a shaped Body2d onto another same-shape entity via
// Query<&mut Body2d> binds to the target's pose (no phantom sweep), and pushing + resizing
// in the same query preserves the pending force.
#[test]
fn copied_body_query_write_and_same_tick_push_resize_keep_pose_and_force() {
    // E5a: copying a shaped kinematic body at x=0 onto a same-shape kinematic body at x=10
    // must not sweep across the untouched crate at x=5.
    let mut copy_game = start_marked(|scene| {
        scene.physics2d(Physics2d::gravity(Vec2::ZERO));
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(0, 0.5),
                Body2d::kinematic(),
                Collider2d::rect(1, 1),
                Support,
            ));
            entities.spawn((
                Transform2d::at(5, 0.5),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Upper,
            ));
            entities.spawn((
                Transform2d::at(10, 0.5),
                Body2d::kinematic(),
                Collider2d::rect(1, 1),
                SecondPile,
            ));
        });
        scene.rules(physics::step);
    });
    copy_game.step().expect("initial step");
    let src_body = copy_game
        .run(|q: Query<'_, &Body2d, With<Support>>| *q.iter().next().expect("src"))
        .expect("src");
    copy_game
        .run(move |mut q: Query<'_, &mut Body2d, With<SecondPile>>| {
            for b in &mut q {
                *b = src_body;
            }
        })
        .expect("copy body");
    copy_game.step().expect("step after copy");
    let middle = copy_game
        .run(|q: Query<'_, Entity, With<Upper>>| q.iter().next().expect("middle"))
        .expect("middle");
    assert_eq!(
        body(&copy_game, middle).velocity(),
        Vec2::ZERO,
        "untouched crate at x=5 must not be swept by copied body"
    );

    // E6: calling push() and resizing Collider2d in the same query preserves the force.
    let mut push_game = start_marked(|scene| {
        scene.physics2d(Physics2d::gravity(Vec2::ZERO));
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((
                Transform2d::at(0, 1),
                Body2d::dynamic(),
                Collider2d::rect(1, 1),
                Support,
            ));
        });
        scene.rules(physics::step);
    });
    let e = push_game
        .run(|q: Query<'_, Entity, With<Support>>| q.iter().next().expect("e"))
        .expect("e");
    push_game
        .run(
            |mut q: Query<'_, (&mut Body2d, &mut Collider2d), With<Support>>| {
                for (b, c) in &mut q {
                    b.push(vec2(120, 0));
                    *c = Collider2d::rect(1, 2);
                }
            },
        )
        .expect("push and resize");
    push_game.step().expect("step after push+resize");
    assert!(
        (body(&push_game, e).mass_now() - num(2.0)).abs() < num(1e-4)
            && body(&push_game, e).velocity().x > num(0.5),
        "push+resize must update mass to 2 and keep force: mass={:?}, vel={:?}",
        body(&push_game, e).mass_now(),
        body(&push_game, e).velocity()
    );
}

/// Where an entity stands in the world, through everything it is attached to.
fn stands(game: &mut TestGame, entity: Entity) -> Transform2d {
    game.run(move |family: Family<'_>| family.world2d(entity))
        .expect("a place")
}

fn attached(game: &mut TestGame, child: Entity, parent: Entity, local: Transform2d) {
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(child).to(parent).keep_local(local);
    })
    .expect("attached");
}

#[derive(Component)]
struct Arm;

fn swing(mut arms: Query<'_, &mut Transform2d, With<Arm>>) {
    for at in &mut arms {
        at.position.x += num(0.05);
    }
}

// (11) A body attached to another entity is stepped where it stands in the world, and its
// transform stays relative to its parent. A shield carried by an arm shoves the crate in its
// way, one born on a far arm sweeps nothing on its way there, and a rock hung on a turned and
// scaled arm falls straight down in the world.
#[test]
fn an_attached_body_is_stepped_where_it_stands() {
    let mut game = start(|scene| {
        scene.physics2d(Physics2d::gravity(Vec2::ZERO));
        scene.rules((swing, physics::step));
    });
    let arm = game.spawn((Transform2d::at(20, 0), Arm)).expect("an arm");
    let left_alone = game.spawn(ball(10, 0)).expect("a ball on the way");
    let pushed = game.spawn(ball(24, 0)).expect("a ball ahead");
    let shield = game
        .spawn((
            Transform2d::ORIGIN,
            Body2d::kinematic(),
            Collider2d::rect(1, 1),
        ))
        .expect("a shield");
    attached(&mut game, shield, arm, Transform2d::at(2, 0));
    steps(&mut game, 60);
    assert_eq!(at(&game, shield), Transform2d::at(2, 0));
    assert!(near(stands(&mut game, shield).position.x, num(25.0), 0.01));
    assert_eq!(at(&game, left_alone), Transform2d::at(10, 0));
    let ahead = at(&game, pushed).position.x;
    assert!(ahead > num(25.9), "{ahead:?}");

    let mut game = start(|scene| scene.rules(physics::step));
    let arm = game
        .spawn((Transform2d::at(5, 10).turned(Angle::degrees(90)).scaled(2),))
        .expect("an arm");
    let rock = game.spawn(ball(0, 0)).expect("a rock");
    attached(&mut game, rock, arm, Transform2d::at(1, 0));
    let free = game.spawn(ball(-5, 12)).expect("a free rock");
    steps(&mut game, 60);
    let (hung, fell) = (stands(&mut game, rock), at(&game, free));
    assert!(near(hung.position.x, num(5.0), 0.001), "{hung:?}");
    assert!(
        near(hung.position.y, fell.position.y, 0.001),
        "{hung:?} {fell:?}"
    );
    assert!(fell.position.y < num(8.0));
}

// (12) A body on a body goes where the step puts it, not there and its parent's way as well,
// and an attached body still falls asleep.
#[test]
fn a_body_on_a_moving_body_is_carried_once() {
    let mut game = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn(floor());
        });
        scene.rules(physics::step);
    });
    let below = game.spawn(ball(0, 3)).expect("a carrier");
    let above = game.spawn(ball(0, 0)).expect("a rider");
    attached(&mut game, above, below, Transform2d::at(3, 0));
    let free = game.spawn(ball(6, 3)).expect("a free ball");
    steps(&mut game, 20);
    let (rides, falls) = (stands(&mut game, above), at(&game, free));
    assert!(falls.position.y < num(2.9));
    assert!(
        near(rides.position.y, falls.position.y, 0.001),
        "{rides:?} {falls:?}"
    );
    steps(&mut game, 240);
    let rests = stands(&mut game, above);
    assert!(near(rests.position.y, num(0.5), 0.02), "{rests:?}");
    // It stays asleep, even once what it is on drives away by its own velocity.
    for tick in 0..120 {
        assert!(body(&game, above).asleep(), "awake at {tick}");
        if tick == 60 {
            game.run(move |mut bodies: Query<'_, &mut Body2d>| {
                let below = bodies.get_mut(below).expect("the carrier");
                below.set_velocity(vec2(-3, 0));
            })
            .expect("a push");
        }
        steps(&mut game, 1);
    }
    let left = stands(&mut game, above);
    assert!(near(left.position.x, rests.position.x, 0.001), "{left:?}");
    assert!(at(&game, below).position.x < num(-0.5));
}

/// Sails and turns from the second tick.
fn sail(mut arms: Query<'_, &mut Transform2d, With<Arm>>, tick: Tick) {
    let sails = tick.number() > tick_no(1);
    for at in arms.iter_mut().filter(|_| sails) {
        at.position.x += num(0.05);
        at.turn += Angle::degrees(3);
    }
}

// (13) A kinematic body on something that moves goes by its own velocity and spin as well, at the
// rate it does on something still: while a rule carries it and while the step does. A rule's write
// to it is where it ends the tick, and it goes on from there.
#[test]
fn a_kinematic_child_goes_by_its_own_velocity_on_what_carries_it() {
    let mut game = start(|scene| {
        scene.physics2d(Physics2d::gravity(Vec2::ZERO));
        scene.rules((sail, physics::step));
    });
    let flying = |y: i32, body: Body2d| {
        let body = body.moving(vec2(3, 1)).spinning(0.5);
        (Transform2d::at(0, y), body, Collider2d::circle(0.5))
    };
    let mounted = Transform2d::at(2, 1);
    let ships = [
        game.spawn((Transform2d::ORIGIN,)),
        game.spawn((Transform2d::at(0, 40), Arm)),
        game.spawn(flying(80, Body2d::kinematic())),
        game.spawn(flying(120, Body2d::dynamic())),
    ];
    let lifts = ships.map(|ship| {
        let lift = Body2d::kinematic().moving(vec2(0.5, 1)).spinning(1);
        let lift = game.spawn((mounted, lift, Collider2d::rect(1, 0.2)));
        let lift = lift.expect("a lift");
        attached(&mut game, lift, ship.expect("a ship"), mounted);
        lift
    });
    // One with no velocity keeps its very transform.
    let braced = Transform2d::at(1, -1).turned(Angle::degrees(37));
    let brace = game.spawn((braced, Body2d::kinematic(), Collider2d::rect(1, 0.2)));
    let brace = brace.expect("a brace");
    let ship = game.find::<With<Arm>>();
    attached(&mut game, brace, ship[0], braced);
    steps(&mut game, 40);
    assert_eq!(at(&game, brace), braced);
    let still = at(&game, lifts[0]);
    let gone = still.position - mounted.position;
    let expected = vec2(num(0.5), 1) * num(40.0 / 60.0);
    assert!(gone.distance(expected) < num(0.001), "{gone:?}");
    assert!(near(still.turn.direction().x, num(-0.5), 0.001));
    for lift in lifts {
        let on = at(&game, lift);
        let apart = on.position.distance(still.position);
        assert!(apart < num(0.0005), "{on:?} {still:?}");
        let turned = on.turn.direction().distance(still.turn.direction());
        assert!(turned < num(0.0005), "{on:?} {still:?}");
    }

    let put = Transform2d::at(-1, 2);
    game.set(lifts[1], put).expect("a write");
    steps(&mut game, 1);
    assert_eq!(at(&game, lifts[1]), put);
    steps(&mut game, 1);
    let gone = at(&game, lifts[1]).position - put.position;
    assert!(near(gone.length(), num(1.118 / 60.0), 0.001), "{gone:?}");
}

/// A hatch, which shrinks by a step a tick to an exact zero or by a share of what is left.
#[derive(Component)]
struct Hatch {
    exact: bool,
}

fn open_and_close(mut hatches: Query<'_, (&mut Transform2d, &Hatch)>, tick: Tick) {
    let step = num(1.0 / 30.0);
    for (at, hatch) in &mut hatches {
        at.scale = if tick.number() > tick_no(150) {
            (at.scale + step).min(1)
        } else if hatch.exact {
            (at.scale - step).max(0)
        } else {
            at.scale * num(0.7)
        };
    }
}

/// Pushes the blocks hard upward for as long as they are gone.
fn heave(mut blocks: Query<'_, &mut Body2d, With<Probe>>, tick: Tick) {
    if (tick_no(60)..tick_no(140)).contains(&tick.number()) {
        for body in &mut blocks {
            body.push(vec2(0, 5000));
        }
    }
}

// (14) A body is as large to the step as it looks. One whose parent shrinks to nothing leaves the
// world, so what stood on it falls and no push is saved up for it, and it is back as that grows.
#[test]
fn a_body_goes_and_comes_back_with_the_size_of_its_parent() {
    let mut game = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            let floor = Collider2d::rect(200, 1);
            entities.spawn((Transform2d::at(0, -0.5), Body2d::fixed(), floor));
        });
        scene.rules((open_and_close, heave, physics::step));
    });
    let mount = Transform2d::at(0, 0.5);
    let crate_at = |x: i32| {
        let body = Body2d::dynamic();
        (Transform2d::at(x, 1.5), body, Collider2d::rect(1, 1))
    };
    let mut columns = Vec::new();
    for (column, kind) in (0..).zip([
        Body2d::kinematic(),
        Body2d::fixed(),
        Body2d::dynamic(),
        Body2d::dynamic().upright(),
    ]) {
        for exact in [false, true] {
            let x = 8 * column + 4 * i32::from(exact);
            let hatch = game.spawn((Transform2d::at(x, 0), Hatch { exact }));
            let block = game.spawn((mount, kind, Collider2d::rect(1, 1), Probe));
            let block = block.expect("a block");
            attached(&mut game, block, hatch.expect("a hatch"), mount);
            columns.push((block, game.spawn(crate_at(x)).expect("a crate")));
        }
    }
    steps(&mut game, 145);
    for &(_, above) in &columns {
        let fell = at(&game, above).position.y;
        assert!(near(fell, num(0.5), 0.02), "{fell:?}");
    }
    steps(&mut game, 120);
    for (block, above) in columns {
        let (stood, lifted) = (stands(&mut game, block), at(&game, above));
        assert_eq!(stood.scale, Num::ONE);
        // Two crates that are pushed apart may end side by side, but neither was flung.
        assert!(stood.position.y < num(1.6), "{stood:?}");
        assert!(stood.position.distance(lifted.position) > num(0.9));
    }
}

// (15) A body takes the scale of its entity: one twice as large rests twice as high and has four
// times the mass, and it is resized while it lies.
#[test]
fn a_body_is_as_large_as_its_entity() {
    let mut game = start(|scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn(floor());
        });
        scene.rules(physics::step);
    });
    let crate_of = |x: i32, scale: i32| {
        let at = Transform2d::at(x, 2).scaled(scale);
        (at, Body2d::dynamic(), Collider2d::rect(1, 1))
    };
    let small = game.spawn(crate_of(-3, 1)).expect("a crate");
    let large = game.spawn(crate_of(3, 2)).expect("a large crate");
    let mass = |game: &TestGame, crate_: Entity| body(game, crate_).mass_now();
    assert_eq!(mass(&game, large), mass(&game, small) * 4);
    steps(&mut game, 90);
    let high = |game: &TestGame, crate_: Entity| at(game, crate_).position.y;
    assert!(near(high(&game, small), num(0.5), 0.02));
    assert!(near(high(&game, large), num(1.0), 0.02));
    let grown = at(&game, small).scaled(2);
    game.set(small, grown).expect("a write");
    steps(&mut game, 90);
    let stands = high(&game, small);
    assert!(near(stands, num(1.0), 0.02), "{stands:?}");
}
