//! A zoom follows a wheel, a trackpad, two fingers, and keys and sticks held over.

use std::sync::{Arc, Mutex};

use thrum::{TestGame, prelude::*};

#[derive(LocalActions)]
struct View {
    #[bind(Mouse::wheel(), Touch::pinch(), Keys::UP_DOWN, Pad::RIGHT_STICK_Y)]
    #[zoom(0.5..=3.0)]
    zoom: Zoom,
    #[bind(Touch::look())]
    look: Aim,
    #[bind(Mouse::WHEEL_UP)]
    next: Button,
}

#[derive(Actions)]
struct Scope {
    #[bind(Mouse::wheel())]
    zoom: Zoom,
}

#[derive(Resource, Default)]
struct Seen(Num);

#[expect(clippy::needless_pass_by_value, reason = "rules do so too")]
fn aim(input: Inputs<'_, Scope>, mut seen: ResMut<'_, Seen>) {
    seen.0 = input.of(Player::FIRST).zoom.times();
}

type Presses = Arc<Mutex<usize>>;

fn game(presses: &Presses) -> TestGame {
    let presses = Arc::clone(presses);
    let game = Game::new("Zoom")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            let presses = Arc::clone(&presses);
            scene.rules(aim);
            scene.each_frame(move |view: MyInput<'_, View>| {
                *presses.lock().expect("presses") += usize::from(view.next.pressed);
            });
        });
    game.test().expect("a scene")
}

fn zoom(game: &mut TestGame) -> f32 {
    game.screen().zoom(View::ZOOM).times().f32()
}

#[test]
fn a_wheel_zooms_by_notches_and_stops_at_its_limits() {
    let mut game = game(&Presses::default());
    assert!((zoom(&mut game) - 1.0).abs() < 1e-6);
    game.screen().wheel(1.0);
    let one = zoom(&mut game);
    assert!((1.05..1.2).contains(&one), "{one}");
    // A trackpad gets there by degrees, and back again.
    game.screen().wheel(-0.25);
    game.screen().wheel(-0.75);
    assert!((zoom(&mut game) - 1.0).abs() < 1e-4);
    game.screen().wheel(100.0);
    assert!((zoom(&mut game) - 3.0).abs() < 1e-6);
    game.screen().wheel(-1.0);
    assert!(zoom(&mut game) < 3.0, "it leaves its limit at once");
    game.screen().pinch(0.01);
    assert!((zoom(&mut game) - 0.5).abs() < 1e-6);
}

#[test]
fn two_fingers_pinch_and_one_goes_on_looking() {
    let mut game = game(&Presses::default());
    game.screen().touch_down(1, 100.0, 400.0);
    game.screen().touch_move(1, 150.0, 400.0);
    let looked = game.screen().look(View::LOOK);
    assert_ne!(looked, Aim::default());

    game.screen().touch_down(2, 250.0, 400.0);
    game.screen().touch_move(2, 350.0, 400.0);
    assert!((zoom(&mut game) - 2.0).abs() < 1e-4);
    assert_eq!(
        game.screen().look(View::LOOK),
        looked,
        "a pinch turns nothing"
    );

    game.screen().touch_up(2, 350.0, 400.0);
    game.screen().touch_move(1, 200.0, 400.0);
    assert!((zoom(&mut game) - 2.0).abs() < 1e-4);
    assert_ne!(game.screen().look(View::LOOK), looked);
}

#[test]
fn the_last_finger_down_turns_the_view_whichever_it_is() {
    let mut game = game(&Presses::default());
    for (finger, x) in [(1, 100.0), (2, 250.0), (3, 400.0)] {
        game.screen().touch_down(finger, x, 400.0);
    }
    game.screen().touch_up(1, 100.0, 400.0);
    game.screen().touch_up(3, 400.0, 400.0);
    let before = game.screen().look(View::LOOK);
    game.screen().touch_move(2, 300.0, 400.0);
    assert_ne!(game.screen().look(View::LOOK), before);
}

#[test]
fn keys_and_sticks_held_over_double_it_in_a_second() -> Result {
    let mut game = game(&Presses::default());
    game.screen().key(Key::Up, true);
    game.screen().advance(seconds(1))?;
    assert!((zoom(&mut game) - 2.0).abs() < 0.05);
    game.screen().key(Key::Up, false);
    game.screen().key(Key::Down, true);
    game.screen().advance(seconds(1))?;
    assert!((zoom(&mut game) - 1.0).abs() < 0.05);
    Ok(())
}

#[test]
fn a_notch_is_one_press_of_a_button() -> Result {
    let presses = Presses::default();
    let mut game = game(&presses);
    // Three notches, one of which a trackpad made by degrees, and one the other way.
    for notches in [1.0, 1.0, 0.5, 0.5, -1.0] {
        game.screen().wheel(notches);
        game.screen().picture(true)?;
    }
    assert_eq!(*presses.lock().expect("presses"), 3);
    Ok(())
}

#[test]
fn a_rule_reads_the_zoom_that_its_player_reached() -> Result {
    let mut game = game(&Presses::default());
    game.screen().wheel(3.0);
    game.step()?;
    let kept = game.screen().zoom(Scope::ZOOM).times();
    assert!(kept > num(1.2));
    assert_eq!(game.resource::<Seen>()?.0, kept);
    game.steer(Scope::ZOOM, num(2.0));
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.0, num(2.0));
    Ok(())
}

/// The pause menu gives it other keys or another stick, and the wheel and the pinch stay beside them.
#[test]
fn a_player_gives_a_zoom_other_keys_in_the_pause_menu() -> Result {
    #[derive(LocalActions)]
    struct Map {
        #[bind(Mouse::wheel(), Touch::pinch(), Keys::UP_DOWN, Pad::DPAD_Y)]
        zoom: Zoom,
    }
    fn look(mut camera: Screen<'_, Camera2d>, view: MyInput<'_, Map>) {
        camera.rig().zoom = view.zoom.times().f32();
    }
    fn picture(game: &mut TestGame) -> Result {
        game.screen().picture(true)
    }
    fn click(game: &mut TestGame, label: &str) -> Result {
        game.screen().click(label)?;
        picture(game)
    }
    fn tap(game: &mut TestGame, key: Key) -> Result {
        game.screen().key(key, true);
        picture(game)?;
        game.screen().key(key, false);
        picture(game)
    }
    let mut game = Game::new("Map")
        .scene(|scene: &mut Scene| {
            scene.each_frame(look);
            scene.pause_menu(PauseMenu::new());
        })
        .test()?;
    game.step()?;
    tap(&mut game, Key::Escape)?;
    click(&mut game, "Options")?;
    click(&mut game, "Controls")?;
    let shown = |game: &mut TestGame| game.screen().shown("Zoom").unwrap_or_default();
    assert_eq!(shown(&mut game), "Wheel, ↑/↓, D-pad");
    click(&mut game, "Zoom")?;
    assert!(
        game.screen()
            .has_text("Press a key for out, or push a stick")
    );
    tap(&mut game, Key::Q)?;
    assert!(game.screen().has_text("Press a key for in"));
    tap(&mut game, Key::E)?;
    assert_eq!(shown(&mut game), "Wheel, Q/E, D-pad");
    click(&mut game, "Zoom")?;
    game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, 1.0);
    picture(&mut game)?;
    game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, 0.0);
    picture(&mut game)?;
    assert_eq!(shown(&mut game), "Wheel, Q/E, Right stick");
    click(&mut game, "Back")?;
    click(&mut game, "Resume")?;

    let times = |game: &mut TestGame| game.screen().zoom(Map::ZOOM).times();
    game.screen().key(Key::Up, true);
    game.screen().advance(seconds(1))?;
    assert_eq!(times(&mut game), 1, "it has given up this key");
    game.screen().key(Key::E, true);
    game.screen().advance(seconds(0.5))?;
    let near = times(&mut game);
    assert!(near > num(1.3), "{near:?}");
    game.screen().key(Key::E, false);
    game.screen().wheel(-3.0);
    assert!(times(&mut game) < near, "the wheel goes on working");
    Ok(())
}
