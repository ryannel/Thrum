use thrum_nav_overlay::OverlayMark;

use super::*;
use crate::{prelude::*, scene::Scene};

const YARD: Layer = Layer::new("yard");

/// A lamp near what its hook can carry, a door that a weak motor cannot turn against its stop, a
/// crate at rest on the ground and a car.
fn yard() -> Result<(TestGame, [Entity; 4])> {
    let mut game = Game::new("Yard")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 3.0, 14.0], [0.0, 2.0, 0.0]));
            scene.ground(Ground::flat().on(YARD));
            scene.rules(physics3d::step);
        })
        .test()?;
    let hook = Ball3d::new(vec3(0, 0.4, 0)).breaks_at(130);
    let ball = (Body3d::dynamic().mass(12), Collider3d::sphere(0.4));
    let lamp = game.spawn((Transform3d::at(0, 4, 0), ball.0, ball.1, hook))?;
    let mut lid = Hinge3d::new(vec3(-0.5, 0, 0), vec3(0, 0, 1))
        .stops(Angle::degrees(-20), Angle::degrees(90))
        .motor(20);
    lid.turn_to(Angle::degrees(60), 1);
    let board = (Body3d::dynamic().mass(25), Collider3d::cuboid(1, 0.1, 1));
    let door = game.spawn((Transform3d::at(4, 2, 0), board.0, board.1, lid))?;
    let block = (Body3d::dynamic().mass(100), Collider3d::cuboid(1, 1, 1));
    let block = game.spawn((Transform3d::at(-4, 0.5, 0), block.0, block.1))?;
    let body = (
        Body3d::dynamic().mass(1200),
        Collider3d::cuboid(1.7, 0.7, 4),
    );
    let car = Car::four_wheels(1.5, 2.6, 0.34);
    let car = game.spawn((Transform3d::at(-9, 0.55, 0), body.0, body.1, car))?;
    Ok((game, [lamp, door, block, car]))
}

fn seen(game: &TestGame) -> Seen {
    let page = game.runtime.latest().unwrap();
    Seen::of(game, &page, game.standing(&page).showing(1.0, None))
}

/// The dots, hinges before balls.
fn dots(seen: &Seen) -> Vec<([f32; 3], [f32; 4])> {
    let dots = seen.marks.iter().filter_map(|mark| match *mark {
        OverlayMark::Dot { at, colour, .. } => Some((at, colour)),
        OverlayMark::Line { .. } => None,
    });
    dots.collect()
}

#[test]
fn what_holds_and_carries_the_bodies_is_drawn_where_they_are() -> Result {
    let (mut game, _) = yard()?;
    game.step_ticks(20)?;
    let seen = seen(&game);
    let [door, lamp] = dots(&seen)[..] else {
        panic!("a dot for each joint")
    };
    assert!((lamp.0[1] - 4.4).abs() < 0.01 && (door.0[0] - 3.5).abs() < 0.01);
    let [red, green, _, _] = lamp.1;
    assert!(red > 0.9 && green < 0.35, "nearly breaking: {:?}", lamp.1);
    assert!(door.1[..3] == WHITE, "it cannot break: {:?}", door.1);
    let mut pushes = 0;
    for mark in &seen.marks {
        let OverlayMark::Line { ends, colour, .. } = mark else {
            continue;
        };
        if colour[..3] == GREEN && ends[0][1].abs() < 0.02 && ends[1][1] > 0.1 {
            pushes += 1;
        }
    }
    assert_eq!(pushes, 4 + 4, "the corners of the crate and the wheels");
    Ok(())
}

#[test]
fn an_answer_names_the_joints_in_sight_and_the_nearest_to_its_limit_first() -> Result {
    let (mut game, [lamp, door, ..]) = yard()?;
    game.step_ticks(60)?;
    let id = |entity: Entity| Resting::id(entity);
    let seen = seen(&game);
    let view = Camera3d::looking_at([0.0, 3.0, 14.0], [0.0, 2.0, 0.0]).view();
    let named = seen.named(view, [1600, 900]);
    assert_eq!(named["joints"], 2);
    let [first, second] = [0, 1].map(|at| &named["in_sight"][at]);
    // The motor gives all it has, and the hook bears nine tenths of what breaks it.
    assert_eq!(
        [&first["entity"], &second["entity"]],
        [&id(door), &id(lamp)]
    );
    assert!(first["motor_gives"].as_f64().unwrap() > 0.99, "{first}");
    assert!(
        (second["of_what_breaks_it"].as_f64().unwrap() - 0.905).abs() < 0.01,
        "{second}"
    );
    let [x, y] = [0, 1].map(|axis| second["pixel"][axis].as_f64().unwrap());
    assert!((x - 800.0).abs() < 2.0 && y < 450.0, "{second}");
    // One that is behind the camera or beside the picture is only counted.
    assert_eq!(
        seen.named(view, [40, 900])["in_sight"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    Ok(())
}

#[test]
fn a_broken_joint_holds_nothing_and_shows_grey() -> Result {
    let (mut game, [lamp, ..]) = yard()?;
    game.step_ticks(20)?;
    let mut hook: Ball3d = game.get(lamp)?;
    hook = hook.breaks_at(50);
    game.set(lamp, hook)?;
    game.step_ticks(5)?;
    assert!(game.get::<Ball3d>(lamp)?.broken());
    let seen = seen(&game);
    assert_eq!(dots(&seen)[1].1[..3], GREY);
    assert_eq!(seen.joints.len(), 1);
    Ok(())
}
