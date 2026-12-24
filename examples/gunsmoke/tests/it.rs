//! Both places, read through the test screen with no window.

use gunsmoke::rules::{Crate, Room, Track};
use thrum::{DrawnLineKind3d, TestGame, prelude::*};

fn play(game: &mut TestGame, pictures: u32) -> Result {
    for _ in 0..pictures {
        game.step()?;
        game.screen().advance(seconds(1.0 / 60.0))?;
    }
    Ok(())
}

#[test]
fn twenty_shots_leave_holes_on_the_wall_and_on_the_crate_and_no_lamp_goes_out() -> Result {
    let mut game = gunsmoke::game().test_in(Room::default())?;
    let mut flashes = 0;
    for _ in 0..300 {
        play(&mut game, 1)?;
        let lights = game.screen().lights3d();
        let lamps = lights.iter().filter(|light| light.entity.is_some());
        assert_eq!(lamps.count(), 64);
        flashes += usize::from(lights.len() > 64);
    }
    assert!((20..160).contains(&flashes), "{flashes}");
    let holes = game.screen().decals();
    let on_crate = holes.iter().filter(|hole| hole.on.is_some());
    let moving = game.find::<With<Crate>>()[0];
    assert!(on_crate.clone().all(|hole| hole.on == Some(moving)));
    let on_crate = on_crate.count();
    assert_eq!(holes.len(), 20);
    assert!((3..17).contains(&on_crate), "{on_crate} on the crate");
    let particles = game.screen().particles3d().len();
    assert!((40..400).contains(&particles), "{particles}");
    assert_eq!(game.screen().diagnostics(), [""; 0]);
    Ok(())
}

#[test]
fn a_rocket_leaves_a_trail_and_a_car_two_skid_marks() -> Result {
    let mut game = gunsmoke::game().test_in(Track::default())?;
    play(&mut game, 120)?;
    let lines = game.screen().lines3d();
    let points: Vec<_> = lines.iter().map(|line| line.points.len()).collect();
    assert!(lines.iter().all(|line| line.kind == DrawnLineKind3d::Trail));
    assert_eq!(points.len(), 3, "{points:?}");
    assert!(
        points.iter().all(|points| (10..80).contains(points)),
        "{points:?}"
    );
    play(&mut game, 125)?;
    let bursts = game.screen().bursts3d();
    assert!(bursts.len() >= 2, "{bursts:?}");
    assert_eq!(game.screen().diagnostics(), [""; 0]);
    Ok(())
}
