//! The wood as a rule finds it, with no window.

use thrum::prelude::*;
use woods::rules::{CABIN, CRATE, Kite, TREES, Woods};

/// Whether a trunk stands within so many metres of a place.
fn trunk_by(level: Level3d<'_>, (x, z): (i32, i32), metres: Num) -> bool {
    let at = vec3(x, level.ground_height(x, z).unwrap_or_default() + 1, z);
    let near = level
        .sweep_sphere(at, at + Vec3::UP * num(0.1), metres)
        .on(TREES);
    near.first_hit().is_some()
}

#[test]
fn no_tree_stands_in_the_river_or_the_cabin_and_a_gust_lifts_the_kite() -> Result {
    let mut game = woods::game().test_in(Woods {
        wind: 9,
        ..Woods::default()
    })?;
    let level = game.level3d();
    assert!(!trunk_by(level, CABIN, num(5.0)));
    assert!(!trunk_by(level, CRATE, num(4.5)));
    let mut trees = 0;
    for x in (-250..250).step_by(2) {
        for z in (-250..250).step_by(2) {
            let foot = level.ground_height(x, z).unwrap_or_default();
            if level.solid_at(vec3(x, foot + 1, z)) == Some(TREES) {
                trees += 1;
                assert_eq!(level.water((x, z)), None);
            }
        }
    }
    assert!(trees > 100, "{trees} trunks found");

    let kite = game.find::<With<Kite>>()[0];
    game.step_for(seconds(8))?;
    // What the kite does follows from the gust it is in: it flies high in a strong one.
    let (mut strong, mut weak) = ((num(0.0), 0), (num(0.0), 0));
    for _ in 0..3_600 {
        game.step()?;
        let at = game.get::<Transform3d>(kite)?.position;
        let wind = game.resource::<Weather>()?.wind_at(at).length();
        let sum = if wind > 10 {
            &mut strong
        } else if wind < 8 {
            &mut weak
        } else {
            continue;
        };
        sum.0 += at.y;
        sum.1 += 1;
    }
    let mean = |(sum, count): (Num, i32)| sum / count.max(1);
    assert!(strong.1 > 60 && weak.1 > 60, "{strong:?} {weak:?}");
    assert!(mean(strong) > mean(weak) + 1, "{strong:?} {weak:?}");
    Ok(())
}
