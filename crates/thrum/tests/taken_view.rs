//! Where a scene has its player start to look, and a view that a frame function takes for a while.

use std::sync::{Arc, Mutex};

use thrum::{TestGame, prelude::*};

#[derive(Actions)]
struct Walk {
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    #[aim(pitch = -80.0..=80.0)]
    look: Aim,
}

#[derive(Actions)]
struct Steer {
    #[bind(Mouse::look_x())]
    way: Heading,
}

#[derive(Scene, Default)]
struct Bedroom;

#[derive(Scene)]
struct Hall;

/// What the rules last heard of the hand.
#[derive(Resource, Default)]
struct Heard {
    look: Aim,
    way: Angle,
}

/// The direction of each picture, and what takes the view from the player.
#[derive(Clone, Default)]
struct Shown(Arc<Mutex<(Vec3, Option<Taken>)>>);

#[derive(Clone, Copy)]
struct Taken {
    eye: Option<Vec3>,
    place: Vec3,
    over: Seconds,
}

mod rules {
    use super::*;

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK supplies rule parameters by value"
    )]
    pub(super) fn hear(
        walk: Inputs<'_, Walk>,
        steer: Inputs<'_, Steer>,
        mut heard: ResMut<'_, Heard>,
    ) {
        heard.look = walk.of(Player::FIRST).look;
        heard.way = steer.of(Player::FIRST).way.angle();
    }

    pub(super) fn sleeper(_: Joined) -> impl Spawn {
        (Transform3d::ORIGIN,)
    }
}

fn game(shown: &Shown) -> Result<TestGame> {
    let start = Camera3d::eyes_of_my_character()
        .look(Walk::LOOK)
        .height(0.0);
    let shown = shown.clone();
    let mut game = Game::new("Taken")
        .resource(Heard::default())
        .scene(move |scene: &mut Scene<Bedroom>| {
            scene.camera(start.first_look(-72.0, 10.0));
            scene.players().spawn(rules::sleeper);
            scene.rules(rules::hear);
            let shown = shown.clone();
            scene.each_frame(move |mut camera: Screen<'_, Camera3d>| {
                let mut shown = shown.0.lock().expect("one picture at a time");
                if let Some(taken) = shown.1 {
                    match taken.eye {
                        Some(eye) => camera.look_from(eye, taken.place, taken.over),
                        None => camera.look_at(taken.place, taken.over),
                    }
                }
                let [x, y, z] = camera.direction();
                shown.0 = vec3(x, y, z);
            });
        })
        .scene(move |scene: &mut Scene<Hall>| {
            scene.camera(
                // Either may be written first.
                Camera3d::eyes_of_my_character()
                    .first_look(90.0, 0.0)
                    .look(Steer::WAY),
            );
            scene.players().spawn(rules::sleeper);
            scene.rules(rules::hear);
        })
        .test()?;
    game.screen().pointer_captured(true);
    Ok(game)
}

fn look(left: i32, up: i32) -> Aim {
    Aim::of(Angle::degrees(left), Angle::degrees(up))
}

#[track_caller]
fn near(actual: Vec3, expected: Vec3) {
    assert!(
        actual.distance(expected) < 0.001,
        "{actual:?} is not {expected:?}"
    );
}

#[test]
fn a_scene_says_where_its_player_starts_to_look_and_the_hand_goes_on_from_there() -> Result {
    let shown = Shown::default();
    let mut game = game(&shown)?;
    game.step()?;
    // The rules and the picture have it before anybody touches anything.
    near(
        game.resource::<Heard>()?.look.direction(),
        look(-72, 10).direction(),
    );
    let pictured = |game: &mut TestGame| -> Result<Vec3> {
        game.screen().picture(true)?;
        Ok(shown.0.lock().expect("a picture").0)
    };
    near(pictured(&mut game)?, look(-72, 10).direction());

    // 9 degrees to the right at the default speed.
    game.screen().move_pointer(9.0 / 0.07, 0.0);
    near(pictured(&mut game)?, look(-81, 10).direction());
    game.step()?;
    near(
        game.resource::<Heard>()?.look.direction(),
        look(-81, 10).direction(),
    );

    // A test steers past it, as it steers past a hand.
    game.steer(Walk::LOOK, look(20, 0));
    game.step()?;
    near(
        game.resource::<Heard>()?.look.direction(),
        look(20, 0).direction(),
    );
    game.steer(Walk::LOOK, Aim::default());

    // Each beginning of a scene has it again, and a heading starts as a look does.
    game.go_to(Hall)?;
    game.step()?;
    let way = game.resource::<Heard>()?.way;
    assert!(
        (way.cos() - 0).abs() < 0.001 && way.sin() < 0,
        "to the left: {way:?}"
    );
    game.screen().move_pointer(9.0 / 0.07, 0.0);
    game.go_to(Hall)?;
    game.step()?;
    assert!((game.resource::<Heard>()?.way.cos() - 0).abs() < 0.001);
    game.go_to(Bedroom)?;
    game.step()?;
    near(
        game.resource::<Heard>()?.look.direction(),
        look(-72, 10).direction(),
    );
    Ok(())
}

#[test]
fn a_first_look_with_no_look_to_start_is_refused() {
    let refused = Game::new("Asleep")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0; 3]).first_look(-72.0, 0.0));
        })
        .test();
    let error = refused.err().expect("nothing turns this camera");
    assert_eq!(error.code(), "T0221");
    assert!(error.to_string().contains(".look(Walk::LOOK)"), "{error}");
}

#[test]
fn a_frame_function_takes_the_view_and_the_hand_has_it_back_where_it_left_it() -> Result {
    let shown = Shown::default();
    let mut game = game(&shown)?;
    game.step()?;
    let picture = |game: &mut TestGame, taken: Option<Taken>| -> Result<Vec3> {
        shown.0.lock().expect("a picture").1 = taken;
        game.screen().advance(seconds(0.1))?;
        game.screen().move_pointer(300.0, 200.0);
        game.screen().picture(true)?;
        Ok(shown.0.lock().expect("a picture").0)
    };
    let own = look(-72, 10).direction();
    // Straight behind, and a little up.
    let at = |over: f64| {
        Some(Taken {
            eye: None,
            place: vec3(0, 3, 4),
            over: seconds(over),
        })
    };
    let there = vec3(0, 0.6, 0.8);
    let mut last = own.distance(there);
    for _ in 0..12 {
        let now = picture(&mut game, at(0.5))?.distance(there);
        assert!(
            now <= last + 0.001,
            "it turns that way and no other: {now:?} after {last:?}"
        );
        last = now;
    }
    assert!(last < 0.001, "it is there after its time: {last:?}");
    for _ in 0..12 {
        shown.0.lock().expect("a picture").1 = None;
        game.screen().advance(seconds(0.1))?;
        game.screen().picture(true)?;
    }
    // Nothing that the hand did meanwhile has turned it.
    near(shown.0.lock().expect("a picture").0, own);

    // At once, from another place, and back at once.
    let cut = Taken {
        eye: Some(vec3(10, 0, 0)),
        place: vec3(10, 0, -5),
        over: Seconds::ZERO,
    };
    shown.0.lock().expect("a picture").1 = Some(cut);
    // A frame function reads the view as the picture before left it.
    game.screen().picture(true)?;
    game.screen().picture(true)?;
    near(shown.0.lock().expect("a picture").0, vec3(0, 0, -1));
    shown.0.lock().expect("a picture").1 = None;
    game.screen().advance(seconds(0.1))?;
    game.screen().picture(true)?;
    near(shown.0.lock().expect("a picture").0, own);
    Ok(())
}
