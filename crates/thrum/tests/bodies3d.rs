//! Rigid bodies in a 3D game through the SDK's public names, with no window.

#![expect(
    clippy::needless_pass_by_value,
    reason = "rules take their parameters by value"
)]
use thrum::prelude::*;
use thrum::{RulesModule, TestGame};

const STONE: Layer = Layer::new("stone");

#[derive(Component)]
struct Probe;

#[derive(Component)]
struct Hero;

/// The contacts of each tick since the test last looked.
#[derive(Resource, Default)]
struct Seen(List<Contact3d, 64>);

fn listen(contacts: Events<'_, Contact3d>, mut seen: ResMut<'_, Seen>) {
    for &contact in contacts.read() {
        if seen.0.len() < 64 {
            seen.0.push(contact);
        }
    }
}

fn started(scene: impl Fn(&mut Scene) + Send + Sync + 'static) -> TestGame {
    Game::new("Bodies in 3D")
        .component::<Probe>()
        .component::<Hero>()
        .resource(Seen::default())
        .scene(move |s: &mut Scene| scene(s))
        .test()
        .expect("the game starts")
}

/// A scene with ground and the step, and nothing else.
fn yard() -> TestGame {
    started(|scene| {
        scene.ground(Ground::flat().on(STONE));
        scene.rules((physics3d::step, listen));
    })
}

fn at(game: &TestGame, entity: Entity) -> Transform3d {
    game.get(entity).expect("a transform")
}

fn body(game: &TestGame, entity: Entity) -> Body3d {
    game.get(entity).expect("a body")
}

fn crate_at(x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> impl Spawn {
    (
        Transform3d::at(x, y, z),
        Body3d::dynamic(),
        Collider3d::cuboid(1, 1, 1),
    )
}

fn sleepers(game: &mut TestGame) -> (usize, usize) {
    game.run(|bodies: Query<'_, &Body3d>| {
        let dynamic = || bodies.iter().filter(|body| body.is_dynamic());
        (
            dynamic().filter(|body| body.asleep()).count(),
            dynamic().count(),
        )
    })
    .expect("a count")
}

mod pile {
    use super::Probe;
    use thrum::prelude::*;

    /// Ten crates one on another, and a pyramid of thirty: 16, 9, 4 and 1.
    pub(super) fn build(mut entities: Entities<'_>) {
        for level in 0..10 {
            entities.spawn((
                Transform3d::at(0, Num::from(level) + num(0.5), 0),
                Body3d::dynamic(),
                Collider3d::cuboid(1, 1, 1),
                Probe,
            ));
        }
        for level in 0..4 {
            let side = 4 - level;
            for place in 0..side * side {
                let across = |index: i32| Num::from(index) - Num::from(side - 1) / 2;
                entities.spawn((
                    Transform3d::at(
                        Num::from(8) + across(place % side),
                        Num::from(level) + num(0.5),
                        across(place / side),
                    ),
                    Body3d::dynamic(),
                    Collider3d::cuboid(1, 1, 1),
                ));
            }
        }
    }

    /// Two seconds in, a heavy ball through the tower and on into the pyramid.
    pub(super) fn strike(mut entities: Entities<'_>, tick: Tick) {
        if tick.number() == Tick::test(120).number() {
            entities.spawn((
                Transform3d::at(-6, 3, 0),
                Body3d::dynamic()
                    .density(8)
                    .damping(0.2, 1)
                    .moving(vec3(24, 2, 0)),
                Collider3d::sphere(0.7),
            ));
        }
    }
}

fn pile_game() -> Game {
    Game::new("Pile")
        .add(RulesModule::declared(
            module_path!(),
            "crate::bodies3d::pile",
            Some("pile"),
            None,
            (None, None, "it", None),
        ))
        .component::<Probe>()
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(STONE));
            scene.on_enter(pile::build);
            scene.rules((pile::strike, physics3d::step));
        })
}

/// The tower and the pyramid stand and sleep, a ball knocks them over, and the run goes the
/// same way again from a rewind and from a recording that begins in the middle of the fall.
#[test]
fn a_ten_high_stack_and_a_pyramid_sleep_fall_and_replay() -> Result {
    let mut game = pile_game().test()?;
    game.step_ticks(110)?;
    assert_eq!(sleepers(&mut game), (40, 40));
    let tower = game.find::<With<Probe>>();
    for (level, &entity) in (0_i32..).zip(&tower) {
        let place = at(&game, entity).position;
        let stood = vec3(0, Num::from(level) + num(0.5), 0);
        assert!(place.distance(stood) < 0.05, "crate {level} at {place:?}");
    }
    let still = game.resource::<physics3d::PhysicsContacts3d>()?;
    game.step_ticks(5)?;
    assert_eq!(still, game.resource::<physics3d::PhysicsContacts3d>()?);

    // The strike, and into the fall.
    game.step_ticks(30)?;
    assert_eq!(sleepers(&mut game), (30, 41));
    game.start_recording()?;
    let mut digests = Vec::new();
    for _ in 0..60 {
        game.step()?;
        digests.push(game.digest());
    }
    let run = game.finish_recording().expect("a recording");
    game.rewind(40)?;
    assert_eq!(game.digest(), digests[19]);
    for &digest in &digests[20..] {
        game.step()?;
        assert_eq!(game.digest(), digest);
    }
    // A recording begun here starts from an image of the world, touching pairs and all.
    let replayed = pile_game().play_run(run)?;
    assert_eq!(replayed.digest(), digests[59]);

    // The ball rolls along a crate for a while before the two come to rest.
    game.step_ticks(720)?;
    let (asleep, all) = sleepers(&mut game);
    assert_eq!((asleep, all), (41, 41));
    let top = tower.iter().map(|&entity| at(&game, entity).position.y);
    assert!(top.reduce(Num::max) < Some(num(4.0)));
    Ok(())
}

#[test]
fn a_hit_wakes_what_sleeps_and_a_look_does_not() -> Result {
    let mut game = yard();
    let below = game.spawn(crate_at(0, 0.5, 0))?;
    let above = game.spawn(crate_at(0, 1.5, 0))?;
    let far = game.spawn(crate_at(9, 0.5, 0))?;
    game.step_ticks(90)?;
    assert_eq!(sleepers(&mut game), (3, 3));
    game.run(|mut bodies: Query<'_, &mut Body3d>| bodies.iter_mut().count())?;
    game.step()?;
    assert_eq!(sleepers(&mut game), (3, 3));
    game.spawn((
        Transform3d::at(-3, 1.5, 0),
        Body3d::dynamic().density(4).moving(vec3(12, 0, 0)),
        Collider3d::sphere(0.3),
    ))?;
    game.step_ticks(20)?;
    assert!(!body(&game, above).asleep() && !body(&game, below).asleep());
    assert!(body(&game, far).asleep());
    assert!(at(&game, above).position.x > 0.1);
    // One call to a sleeping body wakes it, and an impulse moves it by its mass.
    let mut kicked = body(&game, far);
    kicked.impulse(vec3(0, 3, 0));
    game.set(far, kicked)?;
    assert_eq!(body(&game, far).velocity(), vec3(0, 3, 0));
    game.step()?;
    assert!(at(&game, far).position.y > 0.52);
    Ok(())
}

/// A doorway that is a sensor reports who is in it and stops nobody.
#[test]
fn a_sensor_reports_what_passes_and_touches_nothing() -> Result {
    let mut game = yard();
    let door = game.spawn((
        Transform3d::at(0, 1, 0),
        Body3d::fixed(),
        Collider3d::cuboid(1, 2, 2).sensor(),
    ))?;
    let ball = game.spawn((
        Transform3d::at(-3, 1, 0),
        Body3d::dynamic().gravity_scale(0).moving(vec3(6, 0, 0)),
        Collider3d::sphere(0.25),
    ))?;
    game.step_ticks(60)?;
    assert_eq!(body(&game, ball).velocity(), vec3(6, 0, 0));
    let seen = game.resource::<Seen>()?.0;
    let kinds: Vec<_> = seen.iter().map(|contact| contact.kind).collect();
    assert_eq!(kinds, [ContactKind::Began, ContactKind::Ended]);
    for contact in seen.iter() {
        assert!(contact.sensor && contact.involves(door) && contact.impulse == 0);
        assert_eq!(contact.other(door), Some(ball));
    }
    Ok(())
}

/// The scene's ground, a box of the level, a hill and a fixed body each hold up a ball, a
/// capsule and a crate.
#[test]
fn ground_level_terrain_and_fixed_bodies_hold_bodies_up() -> Result {
    let mut game = started(|scene| {
        scene.ground(Ground::flat().on(STONE));
        scene.on_enter(|mut level: LevelMut3d<'_>, mut entities: Entities<'_>| {
            let table = Terrain::from_heights([[3; 5]; 5], 2);
            level.load(&table, STONE);
            level.add_box(vec3(20, 1, 0), vec3(8, 2, 8), STONE);
            entities.spawn((
                Transform3d::at(40, 2, 0),
                Body3d::fixed(),
                Collider3d::cuboid(8, 4, 8),
            ));
        });
        scene.rules((physics3d::step, listen));
    });
    game.step()?;
    let shapes = [
        (Collider3d::sphere(0.5), 0.5),
        (Collider3d::capsule(0.4, 2), 1.0),
        (Collider3d::cuboid(1, 0.6, 1), 0.3),
    ];
    let mut placed = Vec::new();
    for (x, top) in [(0, 3), (20, 2), (40, 4), (60, 0)] {
        for (z, (shape, half)) in (-1_i32..).zip(shapes) {
            let height = Num::from(top) + num(half);
            let bundle = (
                Transform3d::at(x, height + num(0.3), z * 2),
                Body3d::dynamic().upright(),
                shape,
            );
            placed.push((game.spawn(bundle)?, height));
        }
    }
    game.step_ticks(120)?;
    for (entity, height) in placed {
        let y = at(&game, entity).position.y;
        assert!((y - height).abs() < 0.01, "{y:?} and not {height:?}");
        assert!(body(&game, entity).asleep());
    }
    let seen = game.resource::<Seen>()?.0;
    let met: Vec<_> = seen
        .iter()
        .filter(|contact| contact.kind == ContactKind::Began)
        .collect();
    assert_eq!(met.len(), 12);
    // The level is nobody: a contact with it names one entity.
    assert_eq!(met.iter().filter(|contact| contact.b.is_none()).count(), 9);
    Ok(())
}

/// Walk by a body's velocity, and by moving a kinematic body through the level.
fn walk(
    mut bodies: Query<'_, &mut Body3d, With<Hero>>,
    mut others: Query<'_, (&mut Transform3d, &Body3d, &Collider3d), With<Probe>>,
    level: Level3d<'_>,
    tick: Tick,
) {
    for body in &mut bodies {
        let fall = body.velocity().y;
        body.set_velocity(vec3(3, fall, 0));
    }
    for (at, body, shape) in &mut others {
        assert!(body.is_kinematic());
        let step = vec3(3, 0, 0) * tick.dt();
        at.follow(&level.move_shape(at.position, shape, step).on(STONE));
    }
}

#[test]
fn a_character_walks_through_crates_by_velocity_and_by_place() -> Result {
    let mut game = started(|scene| {
        scene.ground(Ground::flat().on(STONE));
        scene.rules((walk, physics3d::step));
    });
    let steered = game.spawn((
        Transform3d::at(-3, 0, 0).facing(vec3(1, 0, 0)),
        Body3d::dynamic().mass(70).upright(),
        Collider3d::capsule(0.4, 1.8).standing(),
        Hero,
    ))?;
    let moved = game.spawn((
        Transform3d::at(-3, 0, 6),
        Body3d::kinematic(),
        Collider3d::capsule(0.4, 1.8).standing(),
        Probe,
    ))?;
    let mut crates = Vec::new();
    for z in [0, 6] {
        for (x, y) in [(0, 0.5), (0, 1.5), (2, 0.5)] {
            crates.push(game.spawn((
                Transform3d::at(x, y, z),
                Body3d::dynamic().density(20),
                Collider3d::cuboid(1, 1, 1),
            ))?);
        }
    }
    let facing = at(&game, steered).rotation;
    game.step_ticks(180)?;
    let place = at(&game, steered);
    assert!(
        place.position.x > 3 && place.position.y.abs() < 0.02,
        "{place:?}"
    );
    assert_eq!(place.rotation, facing);
    // A kinematic body ends each tick exactly where the rule put it.
    let place = at(&game, moved).position;
    assert!(
        (place.x - 6).abs() < 0.01 && place.y.abs() < 0.02,
        "{place:?}"
    );
    for entity in crates {
        let crate_at = at(&game, entity).position;
        assert!(crate_at.y > 0.4, "{crate_at:?} is under the ground");
        let hero = if crate_at.z > 3 { moved } else { steered };
        let apart = crate_at - at(&game, hero).position;
        let apart = vec2(apart.x, apart.z).length();
        assert!(
            crate_at.y > 1 || apart > 0.8,
            "a crate stands in the character"
        );
    }
    Ok(())
}

/// A lift carries a load up by its written place, and the load rests on it as it goes.
#[test]
fn a_written_lift_carries_a_load_and_a_written_crate_is_put_there() -> Result {
    let mut game = started(|scene| {
        scene.ground(Ground::flat().on(STONE));
        scene.rules((
            |mut lifts: Query<'_, (&mut Transform3d, &Body3d), With<Probe>>, tick: Tick| {
                for (at, _) in &mut lifts {
                    at.position.y += tick.dt();
                    at.rotation = Rot3::about_y(Angle::degrees(30) * tick.dt()) * at.rotation;
                }
            },
            physics3d::step,
        ));
    });
    let lift = game.spawn((
        Transform3d::at(0, 0.25, 0),
        Body3d::kinematic(),
        Collider3d::cuboid(4, 0.5, 4),
        Probe,
    ))?;
    let load = game.spawn(crate_at(1, 1, 0))?;
    game.step_ticks(120)?;
    let (lift_at, load_at) = (at(&game, lift), at(&game, load));
    assert!((lift_at.position.y - 2.25).abs() < 0.001);
    assert!(
        (load_at.position.y - lift_at.position.y - 0.75).abs() < 0.02,
        "{load_at:?}"
    );
    // It turned with the lift.
    let carried = Rot3::about_y(Angle::degrees(60)).rotate(vec3(1, 0, 0));
    let apart = load_at.position - vec3(carried.x, load_at.position.y, carried.z);
    assert!(apart.length() < 0.05, "{load_at:?}");
    // The lift says how it went, though its rule wrote only its place.
    let rises = body(&game, lift).velocity();
    assert!((rises - vec3(0, 1, 0)).length() < 0.001, "{rises:?}");

    let mut put = load_at;
    put.position = vec3(9, 5, 9);
    game.set(load, put)?;
    game.step()?;
    let now = at(&game, load).position;
    assert!(now.distance(put.position) < 0.05, "{now:?}");
    Ok(())
}

/// A body has its collider's mass from its first tick, whatever its offset, its parts and its
/// entity's scale, and another when a rule changes any of them.
#[test]
fn a_body_takes_its_mass_and_shape_from_the_collider_beside_it() -> Result {
    let mut game = yard();
    let hammer = Collider3d::compound(&[
        Collider3d::cuboid(0.2, 2, 0.2),
        Collider3d::cuboid(1, 0.5, 0.5).offset(0, 1.25, 0),
    ]);
    let hammer = game.spawn((
        Transform3d::at(0, 3, 0),
        Body3d::dynamic().density(100),
        hammer,
    ))?;
    let mass = body(&game, hammer).mass_now();
    assert!((mass - 33).abs() < 0.01, "{mass:?}");
    let big = game.spawn((
        Transform3d::at(5, 1, 0).scaled(2),
        Body3d::dynamic(),
        Collider3d::cuboid(1, 1, 1),
    ))?;
    assert_eq!(body(&game, big).mass_now(), num(8.0));
    let feet = game.spawn((
        Transform3d::at(9, 0, 0),
        Body3d::dynamic().mass(70),
        Collider3d::cuboid(1, 2, 1).standing(),
    ))?;
    assert_eq!(body(&game, feet).mass_now(), num(70.0));
    game.step_ticks(300)?;
    // The head is the heavy end, so the hammer comes to lie with it on the ground.
    let hammer_at = at(&game, hammer);
    let head = hammer_at.position + hammer_at.rotation.rotate(vec3(0, 1.25, 0));
    assert!(head.y < 0.6 && head.y > 0.2, "{head:?}");
    assert!((at(&game, big).position.y - 1).abs() < 0.01);
    assert!(at(&game, feet).position.y.abs() < 0.01);
    assert_eq!(sleepers(&mut game), (3, 3));

    // Shrunk where it stands, it wakes and drops.
    let mut small = at(&game, big);
    small.scale = Num::ONE;
    game.set(big, small)?;
    game.step_ticks(60)?;
    assert_eq!(body(&game, big).mass_now(), num(1.0));
    assert!((at(&game, big).position.y - 0.5).abs() < 0.01);
    game.set(big, Collider3d::sphere(2))?;
    let mass = body(&game, big).mass_now();
    assert!((mass - 33.51).abs() < 0.01, "{mass:?}");
    let heavier = body(&game, big).density(2);
    game.set(big, heavier)?;
    let mass = body(&game, big).mass_now();
    assert!((mass - 67.02).abs() < 0.02, "{mass:?}");
    Ok(())
}

#[test]
fn a_scene_sets_gravity_and_a_rule_changes_all_but_the_sub_steps() -> Result {
    let mut game = started(|scene| {
        scene.physics3d(
            Physics3d::gravity(vec3(2, 0, 0))
                .substeps(8)
                .report_above(1),
        );
        scene.rules(physics3d::step);
    });
    let ball = game.spawn((
        Transform3d::at(0, 5, 0),
        Body3d::dynamic(),
        Collider3d::sphere(0.5),
    ))?;
    game.step_ticks(60)?;
    let velocity = body(&game, ball).velocity();
    assert!(
        (velocity.x - 2).abs() < 0.001 && velocity.y == 0,
        "{velocity:?}"
    );
    game.run(|mut physics: ResMut<'_, Physics3d>| {
        *physics = Physics3d::gravity(vec3(0, 1, 0)).substeps(1);
    })?;
    let physics = game.resource::<Physics3d>()?;
    assert_eq!(
        (physics.substeps_now(), physics.gravity_now()),
        (8, vec3(0, 1, 0))
    );
    Ok(())
}

fn refusal(result: Result<Entity>) -> String {
    result.expect_err("refused").to_string()
}

#[test]
fn a_body_that_cannot_be_made_is_refused_by_name() {
    let mut game = yard();
    let here = || Transform3d::at(0, 5, 0);
    let ball = || Collider3d::sphere(1);
    let cases = [
        (
            refusal(game.spawn((here(), Body3d::dynamic()))),
            "a Body3d with no Collider3d",
        ),
        (
            refusal(game.spawn((
                here(),
                Body3d::dynamic(),
                Collider3d::compound(&[ball(); 9]),
            ))),
            "9 parts where 8 fit",
        ),
        (
            refusal(game.spawn((here(), Body3d::fixed(), Collider3d::cuboid(1, 0, 1)))),
            "sizes above zero",
        ),
        (
            refusal(game.spawn((here(), Body3d::dynamic().density(0), ball()))),
            "density must be finite and above zero",
        ),
        (
            refusal(game.spawn((here(), Body3d::dynamic().mass(0), ball()))),
            "density must be finite and above zero",
        ),
        (
            refusal(game.spawn((here().scaled(0), Body3d::dynamic(), ball()))),
            "at a scale of 0",
        ),
        (
            refusal(game.spawn((here(), Body3d::dynamic().bounce(2), ball()))),
            "restitution must be",
        ),
    ];
    for (text, why) in cases {
        assert!(
            text.contains("T0251") && text.contains(why),
            "{why}: {text}"
        );
    }
    let twice = Game::new("Twice")
        .scene(|scene: &mut Scene| scene.rules((physics3d::step, physics3d::step)))
        .test()
        .err()
        .expect("refused")
        .to_string();
    assert!(
        twice.contains("T0250") && twice.contains("physics3d::step"),
        "{twice}"
    );
}

/// A step the solver refuses stops the game with a code, the entity and the reason.
#[test]
fn a_step_that_is_refused_stops_the_game_in_3d_and_in_2d() -> Result {
    let mut game = started(|scene| scene.rules(physics3d::step));
    game.spawn(crate_at(3, 0, 0))?;
    let lost = game.spawn((
        Transform3d::at(0, -32_766, 0),
        Body3d::dynamic().moving(vec3(0, -60, 0)),
        Collider3d::sphere(0.5),
    ))?;
    let error = game.step_ticks(5).expect_err("refused").to_string();
    for word in [
        "T0252",
        "physics3d::step",
        &format!("entity {lost}"),
        "outside the world",
        "32768",
    ] {
        assert!(error.contains(word), "{word}: {error}");
    }
    assert!(error.contains("despawn a body that leaves"), "{error}");
    // The tick that is refused leaves the world as it was.
    let before = game.digest();
    assert!(game.step().is_err());
    assert_eq!(game.digest(), before);

    // What to do about it depends on what the step could not take.
    let mut game = yard();
    let shrunk = game.spawn(crate_at(0, 0.5, 0))?;
    game.set(shrunk, Transform3d::at(0, 0.5, 0).scaled(0))?;
    let error = game.step().expect_err("refused").to_string();
    for word in ["T0252", &format!("entity {shrunk}"), "scale of the entity"] {
        assert!(error.contains(word), "{word}: {error}");
    }
    let mut game = started(|scene| {
        scene.physics3d(Physics3d::default().report_above(-1));
        scene.rules(physics3d::step);
    });
    game.spawn(crate_at(0, 0.5, 0))?;
    let error = game.step().expect_err("refused").to_string();
    for word in ["T0252", "Physics3d", "Give the scene's physics"] {
        assert!(error.contains(word), "{word}: {error}");
    }

    let mut game = started(|scene| scene.rules(physics::step));
    let lost = game.spawn((
        Transform2d::at(0, 0),
        Body2d::dynamic().moving(vec2(1.0e30, 0)),
        Collider2d::circle(0.5),
    ))?;
    let error = game.step_ticks(5).expect_err("refused").to_string();
    for word in [
        "T0252",
        "physics::step",
        &format!("entity {lost}"),
        "outside the world",
    ] {
        assert!(error.contains(word), "{word}: {error}");
    }
    Ok(())
}

/// What `thrum mcp`'s resource and entity tools show of a pile, asked for as they ask.
#[cfg(feature = "dev")]
#[test]
fn a_pile_is_read_through_the_dev_link() -> Result {
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use thrum::Data;

    let mut game = yard();
    game.spawn(crate_at(0, 0.5, 0))?;
    game.spawn((
        Transform3d::at(0, 1.5, 0),
        Body3d::dynamic().density(3),
        Collider3d::cuboid(1, 1, 1),
    ))?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    game.__dev_connect(listener.local_addr().expect("its address"))?;
    let (tool, _) = listener.accept().expect("the game connects");
    tool.set_read_timeout(Some(std::time::Duration::from_millis(5)))
        .expect("a read timeout");
    let mut tool = BufReader::new(tool);
    let mut ask = |game: &mut TestGame, request: Value| -> Value {
        writeln!(tool.get_mut(), "{request}").expect("the request is sent");
        let mut line = String::new();
        for _ in 0..400 {
            assert!(game.__dev_pump());
            if tool.read_line(&mut line).is_ok_and(|read| read > 0) {
                let mut reply: Value = serde_json::from_str(&line).expect("a reply");
                assert_eq!(reply["id"], request["id"], "{reply}");
                assert!(reply["error"].is_null(), "{reply}");
                return reply["result"].take();
            }
        }
        panic!("no reply to {request}");
    };
    let pile = json!({"id": 1, "request": "resource", "name": "PhysicsContacts3d"});

    game.step_ticks(20)?;
    let awake = ask(&mut game, pile.clone());
    assert_eq!(awake["last_step"]["awake"], 2);
    assert_eq!(awake["last_step"]["contact_points"], 8);
    let resting = &awake["resting"];
    assert_eq!(resting["pairs"], 2);
    // The ground bears both and is the hardest pressed.
    assert_eq!(resting["hardest"][0]["b"], "level");
    let above = &resting["hardest"][1]["b"];
    assert_eq!(resting["hardest"][0]["a"], resting["hardest"][1]["a"]);
    game.step_ticks(80)?;
    let asleep = ask(&mut game, pile);
    assert_eq!(asleep["last_step"]["asleep"], 2);
    assert_eq!(asleep["resting"]["pairs"], 2);
    // A pair names its bodies as the entity tool takes them.
    let entity = json!({"id": 2, "request": "entity", "entity": above, "components": ["Body3d"]});
    let seen = ask(&mut game, entity)["components"]["Body3d"].take();
    assert_eq!(
        (&seen["kind"], &seen["asleep"], &seen["mass"]),
        (&"dynamic".into(), &true.into(), &num(3.0).dev_read())
    );
    Ok(())
}

#[derive(Component)]
struct Arm;

fn swing(mut arms: Query<'_, &mut Transform3d, With<Arm>>) {
    for at in &mut arms {
        at.position.x += num(0.05);
    }
}

fn ball_at(x: impl Into<Num>, y: impl Into<Num>, z: impl Into<Num>) -> impl Spawn {
    (
        Transform3d::at(x, y, z),
        Body3d::dynamic(),
        Collider3d::sphere(0.5),
    )
}

fn hang(game: &mut TestGame, child: Entity, parent: Entity, local: Transform3d) {
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(child).to(parent).keep_local(local);
    })
    .expect("attached");
}

/// Where a body is in the world, through what it is attached to.
fn stands(game: &mut TestGame, entity: Entity) -> Transform3d {
    game.run(move |family: Family<'_>| family.world3d(entity))
        .expect("a place")
}

fn close(a: Num, b: impl Into<Num>, within: f32) -> bool {
    (a - b.into()).abs() < num(within)
}

/// A shield on an arm shoves the ball in its way, and one put on a far arm, or let go of it,
/// sweeps nothing on its way there.
#[test]
fn an_attached_shield_is_stepped_where_the_arm_has_it() -> Result {
    let mut game = started(|scene| {
        scene.physics3d(Physics3d::gravity(Vec3::ZERO));
        scene.rules((swing, physics3d::step));
    });
    let arm = game.spawn((Transform3d::at(20, 0, 0), Arm))?;
    let left_alone = game.spawn(ball_at(10, 0, 0))?;
    let pushed = game.spawn(ball_at(24, 0, 0))?;
    let shield = game.spawn((
        Transform3d::ORIGIN,
        Body3d::kinematic(),
        Collider3d::cuboid(1, 1, 1),
    ))?;
    game.step()?;
    hang(&mut game, shield, arm, Transform3d::at(2, 0, 0));
    game.step_ticks(60)?;
    assert_eq!(at(&game, shield), Transform3d::at(2, 0, 0));
    let reached = stands(&mut game, shield).position.x;
    assert!(close(reached, 25.05, 0.01), "{reached:?}");
    assert_eq!(at(&game, left_alone), Transform3d::at(10, 0, 0));
    let ahead = at(&game, pushed).position;
    assert!(ahead.x > num(25.9), "{ahead:?}");
    // Its own transform is its place in the world again, which is 23 m from where it was.
    game.run(move |mut entities: Entities<'_>| entities.detach(shield).keep_local())?;
    game.step_ticks(10)?;
    assert_eq!(at(&game, left_alone), Transform3d::at(10, 0, 0));
    assert_eq!(at(&game, shield), Transform3d::at(2, 0, 0));
    Ok(())
}

/// A rock hung on a turned and grown arm falls straight down in the world as a free one of its
/// size does, and an upright body on a turned arm keeps the turn a rule gave it.
#[test]
fn a_body_on_a_turned_and_grown_arm_falls_straight_down() -> Result {
    let mut game = started(|scene| scene.rules(physics3d::step));
    let leaning = Transform3d::at(5, 10, 0).facing(vec3(1, 1, 0)).scaled(2);
    let arm = game.spawn((leaning,))?;
    let rock = game.spawn(ball_at(0, 0, 0))?;
    hang(&mut game, rock, arm, Transform3d::at(0, 0, -1));
    let walker = game.spawn((
        Transform3d::ORIGIN,
        Body3d::dynamic().upright(),
        Collider3d::capsule(0.3, 1.8).standing(),
    ))?;
    let turned = Transform3d::at(3, 0, 0).turned_y(Angle::degrees(40));
    hang(&mut game, walker, arm, turned);
    let from = stands(&mut game, rock).position;
    let free = game.spawn((
        Transform3d::at(-5, from.y, 0),
        Body3d::dynamic(),
        Collider3d::sphere(1),
    ))?;
    game.step_ticks(60)?;
    let (hung, fell) = (stands(&mut game, rock), at(&game, free));
    assert!(close(hung.position.x, from.x, 0.001), "{hung:?}");
    assert!(close(hung.position.z, from.z, 0.001), "{hung:?}");
    assert!(
        close(hung.position.y, fell.position.y, 0.001),
        "{hung:?} {fell:?}"
    );
    assert!(fell.position.y < from.y - 4);
    assert_eq!(hung.scale, Num::from(2));
    let mass = |game: &TestGame, entity| body(game, entity).mass_now();
    assert!(close(mass(&game, rock), mass(&game, free), 0.01));
    // A rule that calls it leaves it the size and in the place that the arm gives it.
    game.run(move |mut bodies: Query<'_, &mut Body3d>| {
        for rock in [rock, free] {
            let rock = bodies.get_mut(rock).expect("a rock");
            rock.impulse(vec3(0, 40, 0));
        }
    })?;
    assert!(close(mass(&game, rock), mass(&game, free), 0.01));
    let rising = |entity| body(&game, entity).velocity().y;
    assert!(close(rising(rock), rising(free), 0.001));
    assert_eq!(at(&game, walker).rotation, turned.rotation);
    Ok(())
}

/// A body on a body goes where the step puts it, not there and its parent's way as well, and
/// both fall asleep and are then left alone.
#[test]
fn a_body_on_a_moving_body_is_carried_once_and_sleeps() -> Result {
    let mut game = yard();
    let below = game.spawn(crate_at(0, 3, 0))?;
    let rider = game.spawn(crate_at(0, 0, 0))?;
    hang(&mut game, rider, below, Transform3d::at(3, 0, 0));
    let free = game.spawn(crate_at(6, 3, 0))?;
    game.step_ticks(20)?;
    let (rides, falls) = (stands(&mut game, rider), at(&game, free));
    assert!(falls.position.y < num(2.9));
    assert!(
        close(rides.position.y, falls.position.y, 0.001),
        "{rides:?} {falls:?}"
    );
    game.step_ticks(240)?;
    assert!(body(&game, rider).asleep() && body(&game, below).asleep());
    let rests = stands(&mut game, rider);
    assert!(close(rests.position.y, 0.5, 0.02), "{rests:?}");
    let rested = at(&game, rider);
    game.step_ticks(30)?;
    assert_eq!(at(&game, rider), rested);
    // Picked up with what it is on, it goes with it and falls from there.
    game.run(move |mut bodies: Query<'_, &mut Transform3d>| {
        let below = bodies.get_mut(below).expect("the lower crate");
        below.position.y += num(2.0);
    })?;
    game.step()?;
    let lifted = stands(&mut game, rider);
    assert!(close(lifted.position.y, 2.5, 0.05), "{lifted:?}");
    game.step_ticks(120)?;
    assert!(close(stands(&mut game, rider).position.y, 0.5, 0.02));
    Ok(())
}

/// A crate on the ground is put to sleep by the step once, however what it is attached to is
/// placed, and so is a pile whose top crate is attached. What it is attached to may even drive
/// away by its own velocity.
#[test]
fn an_attached_body_at_rest_falls_asleep_once_and_stays_asleep() -> Result {
    let mut game = yard();
    let still = Transform3d::at(3, 2, 1);
    let turned = still.turned_y(Angle::degrees(33));
    let parents = [
        still,
        turned,
        still.facing(vec3(1, 1, 0)),
        turned.scaled(1.7),
        turned.scaled(0.3),
    ];
    let mut resting = Vec::new();
    for (row, place) in (1..).zip(parents) {
        let parent = game.spawn((Transform3d {
            position: place.position + vec3(0, 0, 10 * row),
            ..place
        },))?;
        let hung = game.spawn(crate_at(0, 0, 0))?;
        hang(&mut game, hung, parent, Transform3d::at(1, 0, 0));
        resting.push(hung);
    }
    let cart = game.spawn((
        Transform3d::at(0, 5, -10),
        Body3d::kinematic().moving(vec3(1, 0, 0)),
        Collider3d::cuboid(1, 1, 1),
    ))?;
    let trailer = game.spawn(crate_at(0, 0, 0))?;
    hang(&mut game, trailer, cart, Transform3d::at(0, num(-4.5), 0));
    resting.push(trailer);
    for level in 0..5 {
        resting.push(game.spawn(crate_at(20, Num::from(level) + num(0.5), 0))?);
    }
    let pole = game.spawn((turned,))?;
    let top = *resting.last().expect("a pile");
    game.run(move |mut entities: Entities<'_>| {
        entities.attach(top).to(pole).keep_world();
    })?;

    // The step puts to sleep what has been still for half a second.
    game.step_ticks(150)?;
    let places: Vec<_> = resting.iter().map(|&crate_| at(&game, crate_)).collect();
    for _ in 0..150 {
        game.step()?;
        for (index, &crate_) in resting.iter().enumerate() {
            assert!(body(&game, crate_).asleep(), "crate {index} is awake");
        }
    }
    for (&crate_, place) in resting.iter().zip(places) {
        assert!(crate_ == trailer || at(&game, crate_) == place);
    }
    let left = stands(&mut game, trailer).position;
    assert!(
        close(left.x, 0, 0.01) && close(left.z, -10, 0.01),
        "{left:?}"
    );
    Ok(())
}

#[derive(Component)]
struct Ship;

/// Sails, yaws and rolls from the second tick.
fn sail(mut ships: Query<'_, &mut Transform3d, With<Ship>>, tick: Tick) {
    let sails = tick.number() > Tick::test(1).number();
    for at in ships.iter_mut().filter(|_| sails) {
        at.position.x += num(0.05);
        at.turn_y(Angle::degrees(3));
        at.rotation = at.rotation * Rot3::facing(vec3(0, 0.02, -1));
    }
}

/// A lift climbs a ship's mast and a rotor turns on it at the rate it does on a still ship:
/// while a rule moves and turns the ship, and while the step does. A rule's write to the lift
/// itself is where it ends the tick, and it goes on from there.
#[test]
fn a_kinematic_child_goes_by_its_own_velocity_on_what_carries_it() -> Result {
    let mut game = started(|scene| {
        scene.physics3d(Physics3d::gravity(Vec3::ZERO));
        scene.rules((sail, physics3d::step));
    });
    let flying = |z: i32, body: Body3d| {
        let body = body.moving(vec3(3, 1, 0)).spinning(vec3(0, 0.5, 0.1));
        (Transform3d::at(0, 0, z), body, Collider3d::sphere(0.5))
    };
    let ships = [
        game.spawn((Transform3d::ORIGIN,))?,
        game.spawn((Transform3d::at(0, 0, 40), Ship))?,
        game.spawn(flying(80, Body3d::kinematic()))?,
        game.spawn(flying(120, Body3d::dynamic()))?,
    ];
    let mounted = Transform3d::at(2, 1, 0);
    let lifts = ships.map(|ship| {
        let lift = Body3d::kinematic()
            .moving(vec3(0.5, 1, 0))
            .spinning(vec3(0, 1, 0));
        let lift = game.spawn((mounted, lift, Collider3d::cuboid(1, 0.2, 0.2)));
        let lift = lift.expect("a lift");
        hang(&mut game, lift, ship, mounted);
        lift
    });
    // One with no velocity keeps its very transform.
    let braced = Transform3d::at(-1, 1, 0).facing(vec3(1, 1, 0));
    let brace = game.spawn((braced, Body3d::kinematic(), Collider3d::cuboid(1, 0.2, 0.2)))?;
    hang(&mut game, brace, ships[1], braced);
    game.step_ticks(40)?;
    assert_eq!(at(&game, brace), braced);
    let still = at(&game, lifts[0]);
    let gone = still.position - mounted.position;
    let expected = vec3(num(0.5), 1, 0) * num(40.0 / 60.0);
    assert!(gone.distance(expected) < num(0.001), "{gone:?}");
    let blade = vec3(1, 0, 0);
    for lift in lifts {
        let on = at(&game, lift);
        let apart = on.position.distance(still.position);
        assert!(apart < num(0.0005), "{on:?} {still:?}");
        let turned = on
            .rotation
            .rotate(blade)
            .distance(still.rotation.rotate(blade));
        assert!(turned < num(0.0005), "{on:?} {still:?}");
    }

    let put = Transform3d::at(-1, 2, 0);
    game.set(lifts[1], put)?;
    game.step()?;
    assert_eq!(at(&game, lifts[1]), put);
    game.step()?;
    let gone = at(&game, lifts[1]).position - put.position;
    let expected = vec3(num(0.5), 1, 0) / 60;
    assert!(gone.distance(expected) < num(0.001), "{gone:?}");
    Ok(())
}

/// A hatch, which shrinks by a step a tick to an exact zero or by a share of what is left.
#[derive(Component)]
struct Hatch {
    exact: bool,
}

fn open_and_close(mut hatches: Query<'_, (&mut Transform3d, &Hatch)>, tick: Tick) {
    let step = num(1.0 / 30.0);
    for (at, hatch) in &mut hatches {
        at.scale = if tick.number() > Tick::test(150).number() {
            (at.scale + step).min(1)
        } else if hatch.exact {
            (at.scale - step).max(0)
        } else {
            at.scale * num(0.7)
        };
    }
}

/// Reads the space, so that it is built from every collider, however small.
fn feel(space: Space3d<'_>) {
    let _ = space.nearest(Vec3::ZERO).count();
}

/// Pushes the blocks hard upward for as long as they are gone.
fn heave(mut blocks: Query<'_, &mut Body3d, With<Hero>>, tick: Tick) {
    let now = tick.number();
    if now > Tick::test(60).number() && now < Tick::test(140).number() {
        blocks
            .iter_mut()
            .for_each(|body| body.push(vec3(0, 5000, 0)));
    }
}

/// A body whose parent shrinks to nothing leaves the world: what stood on it falls, and no push
/// is saved up for it. It is back as its parent grows, and lifts what lies there.
#[test]
fn a_body_goes_and_comes_back_with_the_size_of_its_parent() -> Result {
    let mut game = started(|scene| {
        scene.ground(Ground::flat().on(STONE));
        scene.rules((open_and_close, feel, heave, physics3d::step));
    });
    let mount = Transform3d::at(0, 0.5, 0);
    let mut columns = Vec::new();
    for (column, kind) in (0..).zip([
        Body3d::kinematic(),
        Body3d::fixed(),
        Body3d::dynamic(),
        Body3d::dynamic().upright(),
    ]) {
        for exact in [false, true] {
            let x = 8 * column + 4 * i32::from(exact);
            let hatch = game.spawn((Transform3d::at(x, 0, 0), Hatch { exact }))?;
            let block = game.spawn((mount, kind, Collider3d::cuboid(1, 1, 1), Hero))?;
            hang(&mut game, block, hatch, mount);
            columns.push((block, game.spawn(crate_at(x, 1.5, 0))?));
        }
    }
    game.step_ticks(145)?;
    for &(_, above) in &columns {
        let fell = at(&game, above).position.y;
        assert!(close(fell, 0.5, 0.02), "{fell:?}");
    }
    game.step_ticks(120)?;
    for (block, above) in columns {
        let (stood, lifted) = (stands(&mut game, block), at(&game, above));
        assert_eq!(stood.scale, Num::ONE);
        // Two crates that are pushed apart may end side by side, but neither was flung.
        assert!(stood.position.y < num(1.6), "{stood:?}");
        assert!(stood.position.distance(lifted.position) > num(0.9));
        if !body(&game, block).is_dynamic() {
            assert!(close(lifted.position.y, 1.5, 0.15), "{lifted:?}");
        }
    }
    Ok(())
}
