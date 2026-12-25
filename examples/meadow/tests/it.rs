//! The meadow as a rule finds it, with no window.

use meadow::rules::{Meadow, Walker};
use thrum::prelude::*;

#[test]
fn a_walker_goes_through_grass_and_the_wind_is_what_was_asked_for() -> Result {
    let mut game = meadow::game().test_in(Meadow {
        behind: true,
        wind: 10,
        ..Meadow::default()
    })?;
    let walker = game.find::<With<Walker>>()[0];
    let mut grassy = 0;
    for _ in 0..600 {
        game.step()?;
        let at = game.get::<Transform3d>(walker)?.position;
        let level = game.level3d();
        assert_eq!(level.ground_height(at.x, at.z), Some(at.y));
        grassy += u32::from(level.soil_at(at) == Some(SoilAsset::GRASS));
    }
    assert!(grassy > 400, "{grassy} of 600 ticks in the grass");
    let wind = game.resource::<Weather>()?.wind_now();
    assert!((wind.length() - 10).abs() < num(0.01), "{wind:?}");
    Ok(())
}
