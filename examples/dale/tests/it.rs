//! The dale as a rule finds it, with no window.

use dale::rules::{Dale, Runner};
use thrum::prelude::*;

#[test]
fn the_runner_keeps_to_the_mud_and_the_sides_are_steep_and_white_on_top() -> Result {
    let mut game = dale::game().test_in(Dale {
        behind: true,
        ..Dale::default()
    })?;
    let runner = game.find::<With<Runner>>()[0];
    let mut muddy = 0;
    for _ in 0..600 {
        game.step()?;
        let at = game.get::<Transform3d>(runner)?.position;
        let level = game.level3d();
        assert_eq!(level.ground_height(at.x, at.z), Some(at.y));
        muddy += u32::from(level.soil_at(at) == Some(SoilAsset::MUD));
    }
    assert!(muddy > 540, "{muddy} of 600 ticks on the track");

    let mut lies = [0; 4];
    let soils = [
        SoilAsset::GRASS,
        SoilAsset::MUD,
        SoilAsset::ROCK,
        SoilAsset::SNOW,
    ];
    for z in (-500..500).step_by(20) {
        for x in (-500..500).step_by(20) {
            let soil = game.level3d().soil_at(vec3(x, 0, z)).expect("ground");
            lies[soils
                .iter()
                .position(|known| *known == soil)
                .expect("one of four")] += 1;
        }
    }
    println!("{lies:?} of 2500");
    assert!(lies.iter().all(|&count| count >= 12), "{lies:?}");
    assert!(lies[0] > 900, "most of it is grass: {lies:?}");
    Ok(())
}
