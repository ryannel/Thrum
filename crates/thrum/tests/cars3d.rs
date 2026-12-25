//! A car in a 3D game through the SDK's public names: the one the book drives, on the ground, on a
//! hill, on ice and grown to twice its size, with no window.

use thrum::prelude::*;
use thrum::{RulesModule, TestGame};

/// The book's car.
mod road {
    use thrum::prelude::*;

    pub(super) const ROAD: Layer = Layer::new("road");

    #[derive(Actions)]
    struct Drive {
        #[bind(Key::W, Pad::RIGHT_TRIGGER)]
        gas: Pull,
        #[bind(Key::S, Pad::LEFT_TRIGGER)]
        brake: Pull,
        #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
        steer: Axis,
        #[bind(Key::Space, Pad::SOUTH)]
        slide: Button,
    }

    pub(super) fn track(scene: &mut Scene) {
        scene.ground(Ground::flat().on(ROAD));
        scene.camera(Camera3d::looking_at([0.0, 6.0, 12.0], [0.0, 0.0, 0.0]));
        scene.players().spawn(racer).control(drive);
        scene.rules(physics3d::step);
    }

    pub(super) fn racer(_: Joined) -> impl Spawn {
        let body = (
            Body3d::dynamic().mass(1200),
            Collider3d::cuboid(1.7, 0.7, 4),
            Model::cuboid(1.7, 0.7, 4),
        );
        let car = Car::four_wheels(1.5, 2.6, 0.34);
        (Transform3d::at(0, 0.55, 0), body.0, body.1, body.2, car)
    }

    fn drive(car: &mut Car, drive: &Drive) {
        car.drive(drive.gas, drive.brake, drive.steer);
        car.handbrake(drive.slide.held);
    }

    pub(super) fn stand(mut entities: Entities<'_>) {
        entities.spawn(super::car(&Car::four_wheels(1.5, 2.6, 0.34)));
    }

    /// Full gas, from side to side, and the handbrake at the end of each turn.
    pub(super) fn weave(mut cars: Query<'_, &mut Car>, tick: Tick) {
        for car in &mut cars {
            let round = tick.seconds().num() / 2;
            let part = round - round.floor();
            car.drive(1, 0, (part - num(0.5)) * 2);
            car.handbrake(part > 0.8);
        }
    }
}

/// A road with the book's car on it, and nobody in it.
fn parked() -> Result<TestGame> {
    let mut game = Game::new("Road")
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(road::ROAD));
            scene.rules(physics3d::step);
        })
        .test()?;
    game.spawn(car(&Car::four_wheels(1.5, 2.6, 0.34)))?;
    game.step()?;
    Ok(game)
}

fn car(car: &Car) -> impl Spawn + use<> {
    let (body, shape) = (
        Body3d::dynamic().mass(1200),
        Collider3d::cuboid(1.7, 0.7, 4),
    );
    (Transform3d::at(0, 0.55, 0), body, shape, *car)
}

fn only(game: &mut TestGame) -> (Entity, Car) {
    let [entity] = game.find::<With<Car>>()[..] else {
        panic!("one car")
    };
    (entity, game.get(entity).expect("a car"))
}

fn at(game: &TestGame, entity: Entity) -> Transform3d {
    game.get(entity).expect("a transform")
}

/// Run a rule each tick for some ticks, and say how the car is then.
fn driven(game: &mut TestGame, ticks: u32, ask: impl Fn(&mut Car)) -> Result<Car> {
    let (entity, _) = only(game);
    for _ in 0..ticks {
        let mut car: Car = game.get(entity)?;
        ask(&mut car);
        game.set(entity, car)?;
        game.step()?;
    }
    game.get(entity)
}

#[test]
fn a_pad_and_a_keyboard_drive_the_books_car() -> Result {
    let mut game = Game::new("Road").scene(road::track).test()?;
    game.step()?;
    let (entity, parked) = only(&mut game);
    assert!(parked.speed().abs() < 0.01 && parked.gear() == 1);
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.5);
    game.step_ticks(120)?;
    let (_, half) = only(&mut game);
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 1.0);
    game.screen().pad_stick(Pad::LEFT_STICK, 0.4, 0.0);
    game.step_ticks(120)?;
    let (_, full) = only(&mut game);
    assert!(half.speed() > 5 && full.speed() > half.speed() + 8);
    assert!(full.gear() > 1 && full.revs() > 0.2);
    // It turns to the right, which is toward +X from -Z.
    let place = at(&game, entity);
    assert!(place.position.z < -25 && place.position.x > 2, "{place:?}");
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.0);
    game.screen().pad_stick(Pad::LEFT_STICK, 0.0, 0.0);
    game.screen().key(Key::S, true);
    game.step_ticks(150)?;
    let (_, stopped) = only(&mut game);
    assert!(stopped.speed() < 0 && stopped.gear() == 0, "it backs up");
    Ok(())
}

#[test]
fn a_car_reads_out_what_its_wheels_do() -> Result {
    let mut game = parked()?;
    let straight = driven(&mut game, 180, |car| car.drive(1, 0, 0))?;
    let weight: Num = straight.wheels().iter().map(|wheel| wheel.load).sum();
    assert!(weight > 1200 * 9 && weight < 1200 * 14, "{weight:?} N");
    for wheel in straight.wheels() {
        let point = wheel.touches.expect("it stands");
        assert!(point.y.abs() < 0.01 && wheel.on.is_none() && wheel.slip < 1.5);
    }
    // The handbrake in a bend swings the back out to the left, so it slides to its own left.
    let slides = driven(&mut game, 45, |car| {
        car.drive(0, 0, 1);
        car.handbrake(true);
    })?;
    assert!(slides.drift() < -15, "{:?} degrees", slides.drift());
    assert!(slides.wheels()[2].slip > 1);
    let caught = driven(&mut game, 90, |car| {
        car.drive(0.4, 0, 0);
        car.handbrake(false);
    })?;
    assert!(caught.drift().abs() < 4, "{:?} degrees", caught.drift());
    Ok(())
}

/// Its wheels roll as fast as it goes wherever a rule puts it, so none squeals there.
#[test]
fn a_car_put_back_on_the_road_stands_on_wheels_that_do_not_slip() -> Result {
    fn race(mut cars: Query<'_, (&mut Car, &mut Transform3d, &mut Body3d)>, tick: Tick) {
        for (car, at, body) in &mut cars {
            if tick.seconds() <= seconds(4) {
                car.drive(1, 0, 0);
            } else if car.speed() > 25 {
                *at = Transform3d::at(8, 0.55, 0);
                *body = body.moving(Vec3::ZERO);
            }
        }
    }
    let mut game = Game::new("Road")
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(road::ROAD));
            scene.on_enter(road::stand);
            scene.rules((race, physics3d::step));
        })
        .test()?;
    game.step_ticks(240)?;
    assert!(only(&mut game).1.speed() > 25);
    for _ in 0..3 {
        game.step()?;
        let (entity, car) = only(&mut game);
        assert_eq!(at(&game, entity).position.x.round(), 8);
        let slips = car.wheels().map(|wheel| wheel.slip);
        assert!(slips.iter().all(|slip| *slip < 0.5), "{slips:?}");
    }
    Ok(())
}

/// One that nobody asks for anything holds its brakes, and a touch of gas lets it roll.
#[test]
fn a_car_tows_another_that_has_a_touch_of_gas() -> Result {
    let towed = |gas: f32| -> Result<Num> {
        let mut game = parked()?;
        let (first, _) = only(&mut game);
        let hitch = Ball3d::new(vec3(0, 0, -2.4)).to(first);
        let second = game.spawn((
            Transform3d::at(0, 0.55, 4.8),
            Body3d::dynamic().mass(1200),
            Collider3d::cuboid(1.7, 0.7, 4),
            Car::four_wheels(1.5, 2.6, 0.34),
            hitch,
        ))?;
        for _ in 0..300 {
            for (entity, gas) in [(first, 1.0), (second, gas)] {
                let mut car: Car = game.get(entity)?;
                car.drive(gas, 0, 0);
                game.set(entity, car)?;
            }
            game.step()?;
        }
        let [front, back] = [first, second].map(|car| at(&game, car).position);
        assert!((front.distance(back) - num(4.8)).abs() < 0.3, "it came off");
        Ok(num(4.8) - back.z)
    };
    let (held, rolling) = (towed(0.0)?, towed(0.02)?);
    assert!(held < 1 && rolling > 30, "{held:?} and {rolling:?} m");
    Ok(())
}

/// One car twice its size drives as the other does, with everything about it twice as large.
#[test]
fn a_car_grows_with_its_entity() -> Result {
    let mut game = parked()?;
    let (small, _) = only(&mut game);
    let large = game.spawn(car(&Car::four_wheels(1.5, 2.6, 0.34)))?;
    game.set(large, Transform3d::at(20, 1.1, 0).scaled(2))?;
    game.step_ticks(60)?;
    for (car, scale) in [(small, 1), (large, 2)] {
        assert!(game.get::<Body3d>(car)?.asleep());
        let bottom = at(&game, car).position.y - num(0.35) * scale;
        assert!((bottom - num(0.2) * scale).abs() < 0.02, "{bottom:?} m");
        let wheels = game.get::<Car>(car)?.wheels();
        let [left, right] = [0, 1].map(|at| wheels[at].touches.expect("it stands").x);
        assert!((right - left - num(1.5) * scale).abs() < 0.01);
    }
    Ok(())
}

#[test]
fn a_car_parks_on_a_hill_and_a_rule_can_ice_the_road() -> Result {
    fn hill(mut level: LevelMut3d<'_>) {
        level.add(
            Model::cuboid(40, 1, 200),
            on(Vec3::ZERO, Angle::degrees(25)),
            road::ROAD,
        );
    }
    fn on(place: Vec3, slope: Angle) -> Transform3d {
        Transform3d::at(place.x, place.y, place.z).rotated(Rot3::about(vec3(1, 0, 0), slope))
    }
    let mut game = Game::new("Hill")
        .scene(|scene: &mut Scene| {
            scene.on_enter(hill);
            scene.rules(physics3d::step);
        })
        .test()?;
    let slope = Rot3::about(vec3(1, 0, 0), Angle::degrees(25));
    let place = slope.rotate(vec3(0, 1.05, 0));
    let car = game.spawn((
        on(place, Angle::degrees(25)),
        Body3d::dynamic().mass(1200),
        Collider3d::cuboid(1.7, 0.7, 4),
        Car::four_wheels(1.5, 2.6, 0.34),
    ))?;
    game.step_ticks(30)?;
    let parked = at(&game, car).position;
    game.step_ticks(600)?;
    assert!(at(&game, car).position.distance(parked) < 0.01);
    assert!(game.get::<Body3d>(car)?.asleep());
    let iced = game.get::<Car>(car)?.grip(0.2);
    game.set(car, iced)?;
    game.step_ticks(60)?;
    assert!(at(&game, car).position.distance(parked) > 0.5, "it holds");
    Ok(())
}

#[test]
fn a_car_that_cannot_be_is_refused() -> Result {
    let good = Car::four_wheels(1.5, 2.6, 0.34);
    let mut said = Vec::new();
    for car in [
        Car::four_wheels(1.5, 0, 0.34),
        good.keeps(1.5),
        good.grip(-1),
        good.gears(0),
        good.top_speed(0),
    ] {
        let mut game = parked()?;
        game.spawn(self::car(&car))?;
        said.push(game.step().expect_err("a car that cannot be").to_string());
    }
    let mut game = parked()?;
    game.spawn((Transform3d::ORIGIN, good))?;
    said.push(game.step().expect_err("no body").to_string());
    for body in [Body3d::fixed(), Body3d::kinematic()] {
        let mut game = parked()?;
        game.spawn((
            Transform3d::ORIGIN,
            body,
            Collider3d::cuboid(1.7, 0.7, 4),
            good,
        ))?;
        said.push(game.step().expect_err("no driving it").to_string());
    }
    for (error, part) in said.iter().zip([
        "above zero",
        "0 to 1",
        "grip",
        "gear",
        "above zero",
        "no Body3d",
        "not dynamic",
        "not dynamic",
    ]) {
        assert!(error.contains(part), "{part:?} is not in: {error}");
        assert!(error.contains("its Car"), "{error}");
    }
    Ok(())
}

#[test]
fn a_drive_replays_after_a_save_and_a_rewind() -> Result {
    let made = || {
        Game::new("Road")
            .add(RulesModule::declared(
                module_path!(),
                "crate::cars3d::road",
                Some("road"),
                None,
                (None, None, "it", None),
            ))
            .scene(|scene: &mut Scene| {
                scene.ground(Ground::flat().on(road::ROAD));
                scene.on_enter(road::stand);
                scene.rules((road::weave, physics3d::step));
            })
    };
    let mut game = made().test()?;
    game.step_ticks(150)?;
    game.start_recording()?;
    let mut digests = Vec::new();
    for _ in 0..90 {
        game.step()?;
        digests.push(game.digest());
    }
    let run = game.finish_recording().expect("a recording");
    game.rewind(60)?;
    assert_eq!(game.digest(), digests[29]);
    for &digest in &digests[30..] {
        game.step()?;
        assert_eq!(game.digest(), digest);
    }
    assert_eq!(made().play_run(run)?.digest(), digests[89]);
    Ok(())
}

#[cfg(feature = "dev")]
#[test]
fn a_tool_asks_to_see_what_a_game_has() -> Result {
    use serde_json::{Value, json};
    let mut link = super::frame_costs::Link::to(parked()?);
    let mut ask = |request: Value| link.request(request);
    let shows = |status: Value| status["result"]["shows"].clone();
    assert_eq!(
        shows(ask(json!({"request": "status"}))),
        json!({"physics": false})
    );
    let shown = ask(json!({"request": "show", "show": ["physics"]}));
    assert_eq!(shown["result"], json!({}), "{shown}");
    assert_eq!(
        shows(ask(json!({"request": "status"}))),
        json!({"physics": true})
    );
    let none = ask(json!({"request": "show", "show": ["minds"]}));
    assert!(
        none["error"].as_str().expect("why").contains("Walker3d"),
        "{none}"
    );
    Ok(())
}

/// A step uses up what a driver asks, so between two of them a tool reads what the last was asked.
#[cfg(feature = "dev")]
#[test]
fn a_tool_reads_what_the_last_step_was_asked() -> Result {
    use serde_json::json;
    let mut game = parked()?;
    driven(&mut game, 30, |car| {
        car.drive(1, 0, -0.5);
        car.handbrake(true);
    })?;
    let mut link = super::frame_costs::Link::to(game);
    let cars = json!({"by": "component", "name": "Car"});
    let found = link.request(json!({"request": "entities", "group": cars, "limit": 1}));
    let entity = &found["result"][0]["entity"];
    let ask = json!({"request": "entity", "entity": entity, "components": ["Car"]});
    let asked = |link: &mut super::frame_costs::Link| {
        let seen = link.request(ask.clone());
        assert!(seen["error"].is_null(), "{seen}");
        seen["result"]["components"]["Car"]["asked"].clone()
    };
    assert_eq!(
        asked(&mut link),
        json!({"gas": 1.0, "brake": 0.0, "steer": -0.5, "handbrake": true})
    );
    link.game.step()?;
    assert_eq!(
        asked(&mut link),
        json!({"gas": 0.0, "brake": 0.0, "steer": 0.0, "handbrake": false})
    );
    Ok(())
}
