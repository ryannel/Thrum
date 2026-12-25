//! The camera that chases a car, in a pause and while a tool steps the world.
use glam::Vec3 as Point;

use crate::{Result, TestGame, frame::camera3d::View, prelude::*};

/// The ticks after which the tests look at the car.
const LOOKS: u32 = 84;

/// It goes ahead at 40 metres a second, and after one it brakes as its back steps out to the right.
fn way(time: Num) -> Transform3d {
    let past = (time - 1).max(Num::ZERO);
    let ahead = time * 40 - past * past * 6;
    Transform3d::at(0, 0.5, -ahead).turned_y(Angle::degrees(past * 90))
}

fn go(mut cars: Query<'_, &mut Transform3d>, tick: Tick) {
    for car in &mut cars {
        *car = way(tick.seconds().num());
    }
}

fn road() -> Result<TestGame> {
    Game::new("Road")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::chasing_my_character());
            scene.players().spawn(|_: Joined| (way(Num::ZERO),));
            scene.rules(go);
        })
        .test()
}

/// One picture this far to the last tick, and how it shows the car: where the eye is from the
/// middle of the world, the way it looks and how wide.
fn picture(game: &mut TestGame, dt: f32, alpha: f32) -> Result<View> {
    game.publish_screen_page();
    game.draw_sample(dt, Some(alpha), Some([320.0, 180.0]))?;
    game.submit_screen_interface();
    Ok(game.screen.view3d.expect("a view"))
}

/// Two pictures in each tick, as a display of 120 Hz shows them. Returns the last.
fn driven(game: &mut TestGame, ticks: u32) -> Result<View> {
    let mut view = None;
    for _ in 0..ticks {
        game.step()?;
        picture(game, 1.0 / 120.0, 0.5)?;
        view = Some(picture(game, 1.0 / 120.0, 1.0)?);
    }
    Ok(view.expect("a tick"))
}

#[track_caller]
fn alike(view: View, other: View, metres: f32, degrees: f32) {
    let apart = Point::from_array(view.eye).distance(Point::from_array(other.eye));
    let turned = view.rotation.angle_between(other.rotation).to_degrees();
    let wider = (view.fov - other.fov).abs();
    assert!(
        apart < metres && turned < degrees && wider < degrees,
        "{apart} m, {turned} and {wider} degrees apart"
    );
}

/// The view has all that a chase adds: it is wide, the car is nearer for its brakes, and it is seen
/// from its side.
fn is_chase(game: &TestGame, view: View) {
    let state = &game.authority.state;
    let tick = state.tick_number(game.runtime.tick());
    let car = way(Num::ratio(tick, 60));
    let [x, _, z] = view.forward();
    let looks = (-x).atan2(-z).to_degrees();
    let points = car.rotation.heading().turns_f32() * 360.0;
    assert!(view.fov > 55.0, "{} degrees wide", view.fov);
    assert!(
        points > 30.0 && looks < points - 15.0,
        "{looks} of {points}"
    );
    let eye = Point::from_array(view.eye);
    let away = eye.distance(Point::from_array(car.position.f32()));
    let rig = Camera3d::chasing_my_character();
    let still = rig.distance.hypot(rig.height);
    assert!(away < still - 0.3, "{away} m away, and {still} at a stand");
}

#[test]
fn a_pause_holds_a_chase_as_it_is_and_it_goes_on_as_if_there_had_been_none() -> Result {
    let (mut game, mut other) = (road()?, road()?);
    let before = driven(&mut game, LOOKS)?;
    driven(&mut other, LOOKS)?;
    is_chase(&game, before);
    game.pause();
    game.step()?;
    for _ in 0..90 {
        assert_eq!(picture(&mut game, 1.0 / 120.0, 1.0)?, before);
    }
    game.unpause();
    for _ in 0..20 {
        let (view, without) = (driven(&mut game, 1)?, driven(&mut other, 1)?);
        alike(view, without, 1e-3, 0.1);
    }
    Ok(())
}

#[test]
fn a_tool_that_steps_sees_the_chase_that_its_driver_would() -> Result {
    let (mut stepped, mut other) = (road()?, road()?);
    let driver = driven(&mut other, LOOKS)?;
    let mut view = None;
    for _ in 0..LOOKS {
        stepped.step()?;
        view = Some(picture(&mut stepped, 1.0 / 60.0, 1.0)?);
    }
    let view = view.expect("a tick");
    alike(view, driver, 0.1, 0.5);
    is_chase(&stepped, view);
    // It takes the same tick's picture again as often as it needs to.
    for _ in 0..32 {
        assert_eq!(picture(&mut stepped, 0.0, 1.0)?, view);
    }
    stepped.step()?;
    let next = picture(&mut stepped, 1.0 / 60.0, 1.0)?;
    alike(next, driven(&mut other, 1)?, 0.1, 0.5);
    // With no picture before it, one lands behind a car that keeps its velocity.
    let mut late = road()?;
    late.step_ticks(u64::from(LOOKS))?;
    let late = picture(&mut late, 0.0, 1.0)?;
    assert!((late.fov - driver.fov).abs() < 1.0, "{}", late.fov);
    alike(late, driver, 1.5, 8.0);
    Ok(())
}
