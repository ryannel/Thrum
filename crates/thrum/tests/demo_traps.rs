//! A test's controls after it has used the screen (GAME-SDK WP105.1, the story game's S13).
//!
//! The game has a title scene with a "Play" button and a play scene whose rule moves the player's
//! character by its controls. A test that clicked the button and tapped a key on the screen steers,
//! holds and presses the character exactly as a test that never used the screen, and its controls
//! add to keys held on the screen as a pad adds to a keyboard.

use thrum::{TestGame, prelude::*};

#[derive(Scene, Default)]
struct Title;

#[derive(Scene, Default)]
struct Play;

#[derive(Actions)]
struct Controls {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    walk: Axis,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
}

/// The player's character: where it is, the jumps it has started and whether jump is held.
#[derive(Component, Default)]
struct Hero {
    x: Num,
    jumps: u32,
    holding: bool,
    walk: Num,
}

fn hero() -> impl Spawn {
    (Hero::default(),)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the engine supplies rule parameters"
)]
fn drive(inputs: Inputs<'_, Controls>, mut heroes: Query<'_, &mut Hero>) {
    let controls = inputs.of(Player::FIRST);
    for hero in &mut heroes {
        hero.walk = *controls.walk;
        hero.x += *controls.walk;
        hero.jumps += u32::from(controls.jump.presses);
        hero.holding = controls.jump.held;
    }
}

fn title(mut ui: Ui<'_>, mut request: Request<'_>) {
    if ui.button("Play").clicked() {
        request.scene(Play);
    }
}

fn game() -> Result<TestGame> {
    Game::new("Two scenes")
        .tick_rate(10)
        .component::<Hero>()
        .scene(|scene: &mut Scene<Title>| {
            scene.accepts::<Play>();
            scene.each_frame(title);
        })
        .scene(|scene: &mut Scene<Play>| {
            scene.players().spawn(hero);
            scene.rules(drive);
        })
        .test()
}

fn state(game: &TestGame) -> Result<Hero> {
    game.get::<Hero>(game.character(Player::FIRST)?)
}

/// Into the play scene through the title's button, then a key pressed and released on the screen.
fn through_the_screen() -> Result<TestGame> {
    let mut game = game()?;
    game.screen().picture(true)?;
    game.step()?;
    game.screen().click("Play")?;
    game.step()?;
    assert!(game.in_scene::<Play>(), "the button entered the play scene");
    game.screen().key(Key::P, true);
    game.screen().key(Key::P, false);
    game.screen().picture(true)?;
    game.step()?;
    Ok(game)
}

/// Into the play scene with no screen at all.
fn without_the_screen() -> Result<TestGame> {
    let mut game = game()?;
    game.step()?;
    game.go_to(Play)?;
    game.step()?;
    game.step()?;
    assert!(game.in_scene::<Play>());
    Ok(game)
}

/// One scripted run of the test's controls, and the character after each tick of it.
fn script(game: &mut TestGame, pictures: bool) -> Result<Vec<Hero>> {
    let start = state(game)?;
    let mut seen = Vec::new();
    let mut tick = |game: &mut TestGame| -> Result {
        if pictures {
            game.screen().picture(true)?;
        }
        game.step()?;
        let now = state(game)?;
        seen.push(Hero {
            x: now.x - start.x,
            jumps: now.jumps - start.jumps,
            ..now
        });
        Ok(())
    };
    game.steer(Controls::WALK, 1);
    for _ in 0..4 {
        tick(game)?;
    }
    game.hold(Controls::JUMP);
    for _ in 0..3 {
        tick(game)?;
    }
    game.release(Controls::JUMP);
    game.steer(Controls::WALK, num(-0.5));
    tick(game)?;
    game.press(Controls::JUMP);
    tick(game)?;
    tick(game)?;
    game.press(Controls::JUMP);
    game.press(Controls::JUMP);
    tick(game)?;
    game.steer(Controls::WALK, 0);
    tick(game)?;
    Ok(seen)
}

#[test]
fn controls_after_the_screen_move_the_character_as_in_a_test_that_never_used_it() -> Result {
    let expected = script(&mut without_the_screen()?, false)?;
    assert_eq!(expected[3].x, num(4.0), "{expected:?}");
    assert_eq!(expected.last().unwrap().jumps, 4, "{expected:?}");
    assert!(expected[4].holding && !expected[7].holding, "{expected:?}");
    for pictures in [false, true] {
        let seen = script(&mut through_the_screen()?, pictures)?;
        assert_eq!(seen, expected, "pictures between ticks: {pictures}");
    }
    Ok(())
}

/// The walk and jump a rule reads in the tick after this setup.
fn read(setup: impl FnOnce(&mut TestGame)) -> Result<Hero> {
    let mut game = through_the_screen()?;
    setup(&mut game);
    game.screen().picture(true)?;
    let before = state(&game)?;
    game.step()?;
    let after = state(&game)?;
    Ok(Hero {
        x: after.x - before.x,
        jumps: after.jumps - before.jumps,
        ..after
    })
}

#[test]
fn a_held_key_and_the_tests_controls_add_as_a_keyboard_and_a_pad_do() -> Result {
    // What a pad alone gives, so the test can steer the same value.
    let pad = read(|game| game.screen().pad_axis(Pad::LEFT_STICK_X, -0.5))?.walk;
    assert!(pad < Num::ZERO, "the pad walks left: {pad:?}");
    let keyboard_and_pad = read(|game| {
        game.screen().key(Key::D, true);
        game.screen().pad_axis(Pad::LEFT_STICK_X, -0.5);
    })?;
    let keyboard_and_test = read(|game| {
        game.screen().key(Key::D, true);
        game.steer(Controls::WALK, pad);
    })?;
    assert_eq!(keyboard_and_test.walk, keyboard_and_pad.walk);
    assert_eq!(keyboard_and_test.walk, Num::ONE + pad);

    // A key held on the screen and a press from the pad, or from the test, in one tick.
    let key_then_pad = read(|game| {
        game.screen().key(Key::Space, true);
        game.screen().pad(Pad::SOUTH);
    })?;
    let key_then_test = read(|game| {
        game.screen().key(Key::Space, true);
        game.press(Controls::JUMP);
    })?;
    assert_eq!(key_then_test.jumps, key_then_pad.jumps);
    assert_eq!(key_then_test.jumps, 2);
    assert!(key_then_test.holding && key_then_pad.holding);

    // A hold from the test outlasts a key let go on the screen, as a pad's button held does.
    let mut game = through_the_screen()?;
    game.hold(Controls::JUMP);
    game.screen().key(Key::Space, true);
    game.step()?;
    game.screen().key(Key::Space, false);
    game.step()?;
    assert!(state(&game)?.holding, "the test still holds jump");
    game.release(Controls::JUMP);
    game.step()?;
    assert!(!state(&game)?.holding, "neither holds jump");
    Ok(())
}

#[test]
fn a_key_on_the_screen_still_acts_beside_the_tests_controls() -> Result {
    let mut game = through_the_screen()?;
    game.steer(Controls::WALK, 1);
    game.step()?;
    game.steer(Controls::WALK, 0);
    game.screen().key(Key::A, true);
    let before = state(&game)?;
    game.step_ticks(3)?;
    let after = state(&game)?;
    assert_eq!(after.x - before.x, num(-3.0), "the held key walks left");
    game.screen().key(Key::A, false);
    game.screen().key(Key::Space, true);
    game.step()?;
    game.screen().key(Key::Space, false);
    game.step()?;
    let jumped = state(&game)?;
    assert_eq!(jumped.jumps - after.jumps, 1, "the key jumped once");
    assert_eq!(jumped.x, after.x, "nothing walks");
    Ok(())
}
