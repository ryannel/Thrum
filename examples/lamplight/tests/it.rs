//! The three places' lamps, read through the test screen with no window.

use lamplight::rules::{Flame, Room, Street, Worn, Yard};
use thrum::prelude::*;

const TICK: f64 = 1.0 / 60.0;

fn step(game: &mut thrum::TestGame) -> Result {
    game.step()?;
    game.screen().advance(seconds(TICK))
}

#[test]
fn the_street_lamps_light_the_road_and_the_worn_one_cuts_out() -> Result {
    let mut game = lamplight::game().test_in(Street::default())?;
    step(&mut game)?;
    let worn = game.find::<With<Worn>>()[0];
    let whole = game.screen().lights3d().len();
    assert_eq!(whole, 12, "ten lamps and the car's two");
    let mut brightness: Vec<f32> = Vec::new();
    for _ in 0..120 {
        step(&mut game)?;
        let lights = game.screen().lights3d();
        assert_eq!(lights.len(), whole);
        let lamp = lights.iter().find(|light| light.entity == Some(worn));
        brightness.push(lamp.expect("the worn lamp").lumens);
    }
    assert!(brightness.contains(&2600.0), "it is lit");
    assert!(
        brightness.iter().any(|&lumens| lumens < 500.0),
        "and cuts out"
    );
    Ok(())
}

#[test]
fn the_fire_wavers_and_the_yard_holds_no_lamp() -> Result {
    let mut game = lamplight::game().test_in(Room::default())?;
    step(&mut game)?;
    let fire = game.find::<With<Flame>>()[0];
    let mut brightness = std::collections::BTreeSet::new();
    for _ in 0..30 {
        step(&mut game)?;
        let lights = game.screen().lights3d();
        let flame = lights.iter().find(|light| light.entity == Some(fire));
        brightness.insert(flame.expect("the fire").lumens.to_bits());
    }
    assert!(brightness.len() > 20, "the fire wavers");
    let mut yard = lamplight::game().test_in(Yard::default())?;
    step(&mut yard)?;
    assert_eq!(yard.screen().lights3d(), []);
    Ok(())
}
