//! What bodies stand on, through the SDK's public names: ice and rubber in a level, and a ball on a
//! deck that a rule moves by its transform.
use thrum::TestGame;
use thrum::prelude::*;

const TRACK: Layer = Layer::new("track");

#[derive(Component)]
struct Deck {
    from: Vec3,
}

/// Eight metres across and back in ten seconds, from rest.
fn sail(mut decks: Query<'_, (&Deck, &mut Transform3d)>, tick: Tick) {
    let turn = Angle::turns(tick.in_scene() / seconds(10));
    for (deck, at) in &mut decks {
        at.position = deck.from + vec3((Num::ONE - turn.cos()) * 4, 0, 0);
    }
}

fn sail_flat(mut decks: Query<'_, (&Deck, &mut Transform2d)>, tick: Tick) {
    let turn = Angle::turns(tick.in_scene() / seconds(10));
    for (deck, at) in &mut decks {
        at.position = vec2(deck.from.x + (Num::ONE - turn.cos()) * 4, deck.from.y);
    }
}

fn game(scene: impl Fn(&mut Scene) + Send + Sync + 'static) -> TestGame {
    let game = Game::new("Footing").component::<Deck>();
    let game = game.scene(move |s: &mut Scene| scene(s));
    game.test().expect("the game starts")
}

fn run(game: &mut TestGame, ticks: u32) -> Result {
    (0..ticks).try_for_each(|_| game.step())
}

fn near(a: Num, b: impl Into<Num>, within: f32) -> bool {
    (a - b.into()).abs() < num(within)
}

/// A strip of ice beside one of stone, with a rubber kerb across the end of each.
fn rink(mut level: LevelMut3d<'_>) {
    let strip = || Model::cuboid(4, 1, 80).material(Color::WHITE);
    level.add(strip(), vec3(-2, -0.5, 0), TRACK);
    level.add(strip(), vec3(2, -0.5, 0), TRACK.friction(0.02));
    level.add_box(vec3(0, 0.5, -20), vec3(8, 1, 1), TRACK.bounce(0.8));
}

#[test]
fn ice_and_a_rubber_kerb_are_a_word_on_the_layer() -> Result {
    let mut game = game(|scene| {
        scene.on_enter(rink);
        scene.rules(physics3d::step);
    });
    let sled = |x: i32| {
        let body = Body3d::dynamic().moving(vec3(0, 0, 3));
        (
            Transform3d::at(x, 0.25, 0),
            body,
            Collider3d::cuboid(1, 0.5, 1),
        )
    };
    let (stone, ice) = (game.spawn(sled(-2))?, game.spawn(sled(2))?);
    let puck = Body3d::dynamic().friction(0).moving(vec3(0, 0, -5));
    let puck = game.spawn((
        Transform3d::at(2, 0.2, -15),
        puck,
        Collider3d::cuboid(0.4, 0.4, 0.4),
    ))?;
    run(&mut game, 80)?;
    let back = game.get::<Body3d>(puck)?.velocity().z;
    assert!(
        near(back, 4, 0.05),
        "a kerb of 0.8 gives 4 of 5 m/s, not {back:?}"
    );
    run(&mut game, 340)?;
    let slid = |body| game.get::<Transform3d>(body).map(|at| at.position.z);
    // v² / 2µg, where µ is the root of the product of the two frictions.
    let (stone, ice) = (slid(stone)?, slid(ice)?);
    assert!(near(stone, 0.76, 0.05), "{stone:?} m on stone");
    assert!(near(ice, 4.19, 0.1), "{ice:?} m on ice");
    // A question still asks for the layer.
    let level = game.run(|level: Level3d<'_>| level.solid_at(vec3(2, -0.5, 0)))?;
    assert_eq!(level, Some(TRACK));
    Ok(())
}

#[test]
fn a_level_keeps_what_its_pieces_are_made_of() -> Result {
    let digest = |level: fn(LevelMut3d<'_>)| {
        let mut game = game(move |scene| {
            scene.on_enter(level);
            scene.rules(physics3d::step);
        });
        game.step().map(|()| game.digest())
    };
    let edge = |mut level: LevelMut3d<'_>| {
        level.add_box(vec3(0, 0, 0), vec3(1, 1, 1), TRACK);
    };
    let said = |mut level: LevelMut3d<'_>| {
        level.add_box(vec3(0, 0, 0), vec3(1, 1, 1), TRACK.friction(0.6).bounce(0));
    };
    let ice = |mut level: LevelMut3d<'_>| {
        level.add_box(vec3(0, 0, 0), vec3(1, 1, 1), TRACK.friction(0.1));
    };
    assert_eq!(digest(edge)?, digest(said)?);
    assert_ne!(digest(edge)?, digest(ice)?);
    Ok(())
}

#[test]
fn a_layer_that_no_body_can_meet_is_refused_by_name() {
    let refused = |scene: fn(&mut Scene)| {
        let game = Game::new("Bad").scene(scene).test();
        let error = game.and_then(|mut game| game.step());
        error.expect_err("it is refused").to_string()
    };
    let ground = refused(|scene| {
        scene.ground(Ground::flat().on(TRACK.friction(-1)));
        scene.rules(physics3d::step);
    });
    assert!(ground.contains("friction: -1 is below zero"), "{ground}");
    let kerb = refused(|scene| {
        scene.on_enter(|mut level: LevelMut3d<'_>| {
            level.add_box(vec3(0, 0, 0), vec3(1, 1, 1), TRACK.bounce(1.5));
        });
        scene.rules(physics3d::step);
    });
    assert!(kerb.contains("bounce: 1.5 is not from 0 to 1"), "{kerb}");
    let flat = refused(|scene| {
        scene.on_enter(|mut level: LevelMut2d<'_>| {
            level.add_rect(Rect::centered(Vec2::ZERO, 1, 1), TRACK.bounce(2));
        });
        scene.rules(physics::step);
    });
    assert!(flat.contains("bounce: 2 is not from 0 to 1"), "{flat}");
}

#[test]
fn a_ball_rides_a_deck_that_a_rule_moves() -> Result {
    let mut game = game(|scene| scene.rules((sail, physics3d::step)));
    let from = vec3(0, 0, 0);
    let deck = game.spawn((
        Transform3d::at(0, 0, 0),
        Deck { from },
        Body3d::kinematic(),
        Collider3d::cuboid(6, 1, 6),
    ))?;
    let ball = |z: i32, body: Body3d| (Transform3d::at(0, 1, z), body, Collider3d::sphere(0.5));
    let rides = game.spawn(ball(-2, Body3d::dynamic()))?;
    let free = game.spawn(ball(2, Body3d::dynamic().rolls_free()))?;
    let off = |game: &TestGame, ball| -> Result<Num> {
        let (ball, deck): (Transform3d, Transform3d) = (game.get(ball)?, game.get(deck)?);
        Ok(ball.position.x - deck.position.x)
    };
    let mut most = Num::ZERO;
    for tick in 0..300 {
        game.step()?;
        most = most.max(off(&game, free).map_or(Num::ZERO, Num::abs));
        if tick == 60 {
            let (deck, ball): (Body3d, Body3d) = (game.get(deck)?, game.get(rides)?);
            // 4 m, a turn in ten seconds, a tenth of the way round.
            assert!(near(deck.velocity().x, 1.48, 0.03), "{:?}", deck.velocity());
            assert_eq!(ball.floor_velocity(), deck.velocity());
            assert!(near(ball.velocity().x, deck.velocity().x, 0.05));
        }
    }
    let slipped = off(&game, rides)?;
    assert!(near(slipped, 0, 0.05), "it slipped {slipped:?} m");
    assert!(most > 1, "a real ball rolls {most:?} m at most");
    // A ball that a rule stops, as one that starts again does, is taken along anew.
    run(&mut game, 60)?;
    let mut stopped: Body3d = game.get(rides)?;
    assert!(stopped.velocity().x < -1, "{:?}", stopped.velocity());
    stopped.set_velocity(Vec3::ZERO);
    game.set(rides, stopped)?;
    run(&mut game, 60)?;
    let (deck, ball): (Body3d, Body3d) = (game.get(deck)?, game.get(rides)?);
    let (deck, ball) = (deck.velocity().x, ball.velocity().x);
    assert!(near(ball, deck, 0.05), "{ball:?} on a deck of {deck:?} m/s");
    Ok(())
}

#[test]
fn a_ball_rides_a_platform_that_a_rule_moves() -> Result {
    let mut game = game(|scene| scene.rules((sail_flat, physics::step)));
    let from = vec3(0, 0, 0);
    let deck = game.spawn((
        Transform2d::at(0, 0),
        Deck { from },
        Body2d::kinematic(),
        Collider2d::rect(8, 1),
    ))?;
    let ball = game.spawn((
        Transform2d::at(0, 1),
        Body2d::dynamic(),
        Collider2d::circle(0.5),
    ))?;
    run(&mut game, 60)?;
    let (deck_now, ball_now): (Body2d, Body2d) = (game.get(deck)?, game.get(ball)?);
    assert!(near(deck_now.velocity().x, 1.45, 0.05));
    assert_eq!(ball_now.floor_velocity(), deck_now.velocity());
    run(&mut game, 240)?;
    let (ball, deck): (Transform2d, Transform2d) = (game.get(ball)?, game.get(deck)?);
    assert!(near(ball.position.x - deck.position.x, 0, 0.05));
    Ok(())
}

#[test]
fn a_flat_level_has_ice_and_rubber_too() -> Result {
    let mut game = game(|scene| {
        scene.on_enter(|mut level: LevelMut2d<'_>| {
            let ice = Rect::centered(vec2(0, -0.5), 100, 1);
            level.add_rect(ice, TRACK.friction(0.02));
            level.add_segment(vec2(-20, 20), vec2(20, 20), TRACK.bounce(0.9));
        });
        scene.rules(physics::step);
    });
    let crate_ = |body| (Transform2d::at(0, 0.25), body, Collider2d::rect(1, 0.5));
    let sled = game.spawn(crate_(Body2d::dynamic().moving(vec2(3, 0))))?;
    let drop = Body2d::dynamic().moving(vec2(0, 0));
    let drop = game.spawn((Transform2d::at(0, 22.25), drop, Collider2d::circle(0.25)))?;
    let (mut lowest, mut high) = (num(100.0), Num::ZERO);
    for _ in 0..90 {
        game.step()?;
        let at = game.get::<Transform2d>(drop)?.position.y - num(20.25);
        lowest = lowest.min(at);
        if lowest < num(0.1) {
            high = high.max(at);
        }
    }
    // 0.9 squared of two metres.
    assert!(near(high, 1.62, 0.06), "it came back {high:?} m");
    run(&mut game, 330)?;
    let slid = game.get::<Transform2d>(sled)?.position.x;
    assert!(near(slid, 4.19, 0.1), "{slid:?} m on ice");
    Ok(())
}

#[test]
fn a_car_brakes_a_sixth_as_hard_on_an_icy_road() -> Result {
    let slowed = |road: fn(&mut Scene)| -> Result<f32> {
        let mut game = game(move |scene| {
            road(scene);
            scene.rules(physics3d::step);
        });
        let shape = Collider3d::cuboid(1.7, 0.7, 4);
        let body = Body3d::dynamic().mass(1200);
        let car = game.spawn((
            Transform3d::at(0, 0.55, 0),
            body,
            shape,
            Car::four_wheels(1.5, 2.6, 0.34),
        ))?;
        let ask = |game: &mut TestGame, gas: i32, brake: i32, ticks: u32| -> Result<f32> {
            for _ in 0..ticks {
                let mut wheels: Car = game.get(car)?;
                wheels.drive(gas, brake, 0);
                game.set(car, wheels)?;
                game.step()?;
            }
            Ok(game.get::<Body3d>(car)?.velocity().length().f32())
        };
        let fast = ask(&mut game, 1, 0, 300)?;
        Ok(fast - ask(&mut game, 0, 1, 30)?)
    };
    let road = slowed(|scene| {
        scene.ground(Ground::flat().on(TRACK));
    })?;
    let ice = slowed(|scene| {
        scene.ground(Ground::flat().on(TRACK.friction(0.02)));
    })?;
    // Half a second at a grip of 1.6 and more, and at the root of 0.02 over 0.6 of that.
    assert!((7.0..9.5).contains(&road), "{road} m/s off on the road");
    let share = ice / road;
    assert!(
        (share - 0.18).abs() < 0.05,
        "{ice} m/s off on ice, {share} of {road}"
    );
    Ok(())
}
