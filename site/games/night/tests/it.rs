//! Plays the game with no window.

use night::rules::house::FRONT_DOOR;
use night::rules::thing::{Mood, Thing};
use night::rules::*;
use thrum::TestGame;
use thrum::prelude::*;

/// A night that has just begun.
fn night_one() -> Result<TestGame> {
    let mut game = night::game().test_in(Night { number: 1, before: Seconds::ZERO })?;
    game.step()?;
    Ok(game)
}

fn hero(game: &TestGame) -> Result<Vec3> {
    Ok(game.get::<Transform3d>(game.character(Player::FIRST)?)?.position)
}

fn thing(game: &TestGame) -> Result<(Entity, Vec3, Mood)> {
    let thing = game.single::<With<Thing>>()?;
    Ok((thing, game.get::<Transform3d>(thing)?.position, game.get::<Thing>(thing)?.mood))
}

/// Turns the player toward a place, `down` degrees under the level.
fn face(game: &mut TestGame, place: Vec3, down: i32) -> Result {
    let away = place - hero(game)?;
    // Zero looks north, along -z, and a turn goes to the left. `Angle::of` counts from the x axis.
    let yaw = Angle::of(vec2(-away.z, -away.x)) - Angle::degrees(FIRST_LOOK);
    game.steer(Walk::LOOK, (yaw, Angle::degrees(-down)));
    Ok(())
}

/// Walks straight to a place, and says whether they got there.
fn go(game: &mut TestGame, x: f32, z: f32) -> Result {
    let place = vec3(x, 0, z);
    for _ in 0..1200 {
        if hero(game)?.distance(place) < 0.25 {
            game.steer(Walk::GO, Stick::ZERO);
            return Ok(());
        }
        face(game, place, 0)?;
        game.steer(Walk::GO, Stick::UP);
        game.step()?;
    }
    panic!("never got to {x}, {z}, but to {:?}", hero(game)?)
}

fn use_at(game: &mut TestGame, x: f32, z: f32, down: i32) -> Result {
    face(game, vec3(x, 0, z), down)?;
    game.step_ticks(2)?;
    game.press(Walk::REACH);
    game.step_ticks(40)
}

/// Leaves the thing out, for the tests that are about the house.
fn alone(mut game: TestGame) -> Result<TestGame> {
    let thing = thing(&game)?.0;
    game.despawn(thing)?;
    Ok(game)
}

#[test]
fn three_keys_open_the_front_door() -> Result {
    let mut game = alone(night_one()?)?;
    go(&mut game, -2.1, -3.5)?;
    use_at(&mut game, -1.3, -3.5, 0)?;
    go(&mut game, 0.0, -3.5)?;

    // The front door wants all three.
    go(&mut game, 0.0, -1.1)?;
    use_at(&mut game, 0.0, 0.0, 0)?;
    assert_eq!(game.phase::<Hours>()?, Hours::Walking);
    assert!(game.events::<Happened>().contains(&Happened::Locked(FRONT_DOOR)));

    go(&mut game, 0.0, -6.0)?;
    use_at(&mut game, 1.3, -6.0, 0)?;
    go(&mut game, 2.5, -6.0)?;
    use_at(&mut game, 4.0, -6.35, 20)?;
    assert!(game.resource::<Found>()?.brass, "the brass key lies in the kitchen");

    go(&mut game, 2.5, -8.3)?;
    go(&mut game, 5.5, -8.9)?;
    use_at(&mut game, 5.5, -10.0, 0)?;
    go(&mut game, 5.4, -17.0)?;
    go(&mut game, 6.0, -18.6)?;
    use_at(&mut game, 6.5, -19.2, 45)?;
    assert!(game.resource::<Found>()?.bone, "the bone key lies in the nursery");

    go(&mut game, 5.4, -17.0)?;
    go(&mut game, 2.2, -16.0)?;
    use_at(&mut game, 1.3, -16.0, 0)?;
    go(&mut game, 0.0, -16.0)?;
    go(&mut game, 0.0, -21.0)?;
    use_at(&mut game, -1.3, -21.0, 0)?;
    go(&mut game, -2.4, -21.0)?;
    go(&mut game, -2.4, -24.4)?;
    go(&mut game, -4.3, -24.7)?;
    use_at(&mut game, -4.3, -25.5, 40)?;
    assert_eq!(game.resource::<Found>()?.count(), 3, "the iron key lies in the dining room");

    go(&mut game, -2.4, -24.4)?;
    go(&mut game, -2.4, -21.0)?;
    go(&mut game, 0.0, -21.0)?;
    go(&mut game, 0.0, -1.1)?;
    use_at(&mut game, 0.0, 0.0, 0)?;
    assert_eq!(game.phase::<Hours>()?, Hours::Leaving);
    game.step_until(seconds(4), |game| Ok(game.in_scene::<Morning>()))?;
    assert_eq!(game.scene::<Morning>()?.nights, 1);
    Ok(())
}

#[test]
fn it_sees_you_and_comes_and_the_next_night_begins() -> Result {
    let mut game = night_one()?;
    let hero = game.character(Player::FIRST)?;
    game.set(hero, Transform3d::at(0, 0, -15))?;
    game.step_until(seconds(6), |game| Ok(thing(game)?.2 == Mood::Rising))?;
    // It stands for a moment, so that you can run.
    game.step_for(seconds(0.6))?;
    assert_eq!(thing(&game)?.2, Mood::Rising);
    game.step_until(seconds(8), |game| Ok(game.phase::<Hours>()? == Hours::Caught))?;
    game.step_until(seconds(4), |game| Ok(game.scene::<Night>()?.number == 2))?;
    assert_eq!(game.resource::<Found>()?.count(), 0);
    Ok(())
}

#[test]
fn a_shut_door_hides_you_and_it_stops_to_open_it() -> Result {
    let mut game = night_one()?;
    let hero = game.character(Player::FIRST)?;
    // In the library, before its shut door, while it walks by outside.
    game.set(hero, Transform3d::at(-3, 0, -11))?;
    let mut nearest = Num::from(100);
    for _ in 0..60 * 14 {
        game.step()?;
        let (_, at, mood) = thing(&game)?;
        nearest = nearest.min(at.distance(vec3(-3, 0, -11)));
        assert_eq!(mood, Mood::Walking, "it cannot see through a door");
    }
    assert!(nearest < 4, "it did walk by, {nearest:?} m away");

    // It hears you run, and has to open the door.
    game.run(|mut noises: ResMut<Noises3d>| noises.make(vec3(-3, 0, -11), 20))?;
    let shut = |game: &TestGame| -> Result<bool> {
        let doors = game.find::<With<Door>>();
        Ok(doors.iter().all(|&door| game.get::<Door>(door).is_ok_and(|door| !door.wanted)))
    };
    assert!(shut(&game)?);
    game.step_until(seconds(20), |game| Ok(!shut(game)?))?;
    game.step_until(seconds(8), |game| Ok(game.phase::<Hours>()? == Hours::Caught))?;
    Ok(())
}

#[test]
fn a_pad_plays_it_too() -> Result {
    let mut game = alone(night_one()?)?;
    let start = hero(&game)?;
    let mut screen = game.screen();
    screen.pad_connected(true);
    screen.pad_stick(Pad::LEFT_STICK, 0.0, 1.0);
    screen.advance(seconds(0.02))?;
    for _ in 0..60 {
        game.step()?;
        game.screen().advance(seconds(1.0 / 60.0))?;
    }
    assert!(hero(&game)?.distance(start) > 1.5);
    game.screen().pad_stick(Pad::LEFT_STICK, 0.0, 0.0);
    game.screen().pad_hold(Pad::WEST, true);
    game.screen().advance(seconds(0.02))?;
    game.step_ticks(2)?;
    let sleeper = game.get::<Sleeper>(game.character(Player::FIRST)?)?;
    assert!(!sleeper.lit, "the west button shuts the lantern");
    Ok(())
}

#[test]
fn no_word_is_cut_on_any_screen() -> Result {
    let screens = [([960, 540], 1.0), ([1920, 1080], 1.0), ([2532, 1170], 3.0), ([1170, 2532], 3.0)];
    let mut title = night::game().test()?;
    title.step()?;
    let mut night = night_one()?;
    let mut morning = night::game().test_in(Morning { nights: 3, time: seconds(612) })?;
    morning.step()?;
    for game in [&mut title, &mut night, &mut morning] {
        game.screen().advance(seconds(0.02))?;
        for (size, density) in screens {
            let cut = game.screen().cut_text(size, density)?;
            assert!(cut.is_empty(), "{size:?}: {cut:?}");
        }
    }
    Ok(())
}

#[test]
fn with_two_keys_gone_it_walks_from_room_to_room() -> Result {
    let mut game = night_one()?;
    // The sleeper hides in the bedroom, where it does not go.
    game.run(|mut found: ResMut<Found>| {
        found.brass = true;
        found.iron = true;
    })?;
    let mut seen = std::collections::BTreeSet::new();
    let (mut still, mut before) = (0, Vec3::ZERO);
    for _ in 0..240 {
        game.step_for(seconds(1))?;
        if game.phase::<Hours>()? != Hours::Walking {
            break;
        }
        let at = thing(&game)?.1;
        still = if at.distance(before) < 0.1 { still + 1 } else { 0 };
        before = at;
        assert!(still < 6, "it stands still at {at:?}");
        seen.insert(match () {
            () if at.x > 1.5 && at.z > -10 => "kitchen",
            () if at.x > 1.5 => "nursery",
            () if at.x < -1.5 && at.z > -15 => "library",
            () if at.x < -1.5 => "dining",
            () => "corridor",
        });
    }
    assert_eq!(seen.len(), 5, "{seen:?}");
    Ok(())
}
