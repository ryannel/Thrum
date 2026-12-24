//! The menu a finished game has from one line: opened, paged and left with each device, every action
//! bound anew, and all of it kept on the player's machine.

use std::path::Path;

use thrum::prelude::*;
use thrum_test_support::Scratch;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
    #[bind(Key::Q, Pad::WEST)]
    #[hold]
    #[label("Run fast")]
    run: Button,
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    look: Aim,
}

#[derive(Data, Default, Copy)]
enum Difficulty {
    Gentle,
    #[default]
    Fair,
    Cruel,
}

/// What the player chooses about the world.
#[derive(Settings)]
struct Rules {
    #[choice]
    difficulty: Difficulty,
}

/// What the maker tunes.
#[derive(Settings)]
struct Tuning {
    #[slider(1..=9, default = 2)]
    gravity: Num,
}

#[derive(Resource, Default)]
struct Seen {
    ticks: u32,
    jumps: u32,
    running: bool,
    go: Vec2,
    difficulty: Difficulty,
}

#[expect(clippy::needless_pass_by_value, reason = "the engine supplies them")]
fn record(input: Inputs<'_, Walk>, rules: Res<'_, Rules>, mut seen: ResMut<'_, Seen>) {
    let walk = input.of(Player::FIRST);
    seen.ticks += 1;
    seen.jumps += u32::from(walk.jump.presses);
    seen.running = walk.run.held;
    seen.go = *walk.go;
    seen.difficulty = rules.difficulty;
}

/// A game that can be heard has volumes, and one whose camera it moves has a shake.
#[expect(clippy::needless_pass_by_value, reason = "the engine supplies them")]
fn click(seen: Res<'_, Seen>, mut audio: Audio<'_>, mut camera: Screen<'_, Camera2d>) {
    if seen.jumps > 1000 {
        audio.play(SoundAsset::new("sounds/click"));
        camera.shake(0.1);
    }
}

fn credits(mut ui: Ui<'_>) {
    ui.text("Made by two people and a dog");
}

fn restart(mut mix: Screen<'_, Mix>) {
    mix.effects = 0.25;
}

fn game(folder: impl AsRef<Path>) -> thrum::TestGame {
    Game::new("Skylark")
        .options::<Rules>()
        .settings::<Tuning>()
        .resource(Seen::default())
        .scene(|scene: &mut Scene| {
            scene.rules(record);
            scene.each_frame(click);
            scene.pause_menu(
                PauseMenu::new()
                    .button("Start again", restart)
                    .page("Credits", credits),
            );
        })
        .test_setup()
        .settings_file(folder.as_ref().join("settings.json"))
        .start()
        .expect("the game")
}

/// Press a key for as long as two pictures and a tick.
fn tap(game: &mut thrum::TestGame, key: Key) {
    game.screen().key(key, true);
    game.screen().picture(true).expect("a picture");
    game.step().expect("a tick");
    game.screen().key(key, false);
    game.screen().picture(true).expect("a picture");
}

fn press(game: &mut thrum::TestGame, button: Pad) {
    let mut screen = game.screen();
    screen.pad(button);
    screen.picture(true).expect("a picture");
    screen.picture(true).expect("a picture");
}

fn click_on(game: &mut thrum::TestGame, label: &str) {
    let mut screen = game.screen();
    screen
        .click(label)
        .unwrap_or_else(|error| panic!("{error}: {:?}", screen.__interface_elements()));
    screen.picture(true).expect("a picture");
}

fn seen(game: &thrum::TestGame) -> Seen {
    game.resource::<Seen>().expect("what the rules saw")
}

#[test]
fn what_a_player_chooses_is_there_when_the_game_starts_again() {
    let scratch = Scratch::new("sdk-pause-menu");
    let mut first = game(&scratch);
    first.step().unwrap();
    tap(&mut first, Key::Escape);
    click_on(&mut first, "Options");
    first.screen().set("Music volume", "30%").unwrap();
    click_on(&mut first, "Controls");
    first.screen().set("Sensitivity", "150%").unwrap();
    first.screen().set("Invert up and down", "On").unwrap();
    click_on(&mut first, "Jump");
    assert!(first.screen().has_text("Press a key or a button"));
    tap(&mut first, Key::E);
    assert_eq!(first.screen().shown("Jump").as_deref(), Some("E, A"));
    click_on(&mut first, "Game");
    first.screen().set("Difficulty", "Cruel").unwrap();
    // The world has it at its next tick, which a game on hold still takes.
    first.step().unwrap();
    click_on(&mut first, "Back");
    click_on(&mut first, "Resume");
    first.step().unwrap();
    assert_eq!(seen(&first).difficulty, Difficulty::Cruel);
    drop(first);

    let mut again = game(&scratch);
    again.step().unwrap();
    assert_eq!(seen(&again).difficulty, Difficulty::Cruel);
    again.screen().key(Key::Space, true);
    again.step().unwrap();
    assert_eq!(seen(&again).jumps, 0, "Space was given up for E");
    again.screen().key(Key::E, true);
    again.step().unwrap();
    assert_eq!(seen(&again).jumps, 1);
    tap(&mut again, Key::Escape);
    click_on(&mut again, "Options");
    assert_eq!(again.screen().shown("Music volume").as_deref(), Some("30%"));
    click_on(&mut again, "Controls");
    assert_eq!(again.screen().shown("Sensitivity").as_deref(), Some("150%"));
    let up = again.screen().shown("Invert up and down");
    assert_eq!(up.as_deref(), Some("On"));
    assert_eq!(again.screen().shown("Jump").as_deref(), Some("E, A"));

    // And all of it goes back to the game's own.
    click_on(&mut again, "Reset to defaults");
    assert_eq!(again.screen().shown("Jump").as_deref(), Some("Space, A"));
    assert_eq!(again.screen().shown("Sensitivity").as_deref(), Some("100%"));
}

#[test]
fn a_pad_alone_goes_all_the_way_through_the_menu() {
    let scratch = Scratch::new("sdk-pause-pad");
    let mut game = game(&scratch);
    game.step().unwrap();
    press(&mut game, Pad::START);
    assert!(game.screen().has_text("Paused"));
    let held = seen(&game).ticks;
    game.step().unwrap();
    assert_eq!(seen(&game).ticks, held, "the menu holds the game");

    // Past "Resume" and "Start again" to the options, whose first row has the focus.
    press(&mut game, Pad::DPAD_DOWN);
    press(&mut game, Pad::DPAD_DOWN);
    press(&mut game, Pad::SOUTH);
    press(&mut game, Pad::DPAD_LEFT);
    let level = game.screen().shown("Master volume");
    assert_eq!(level.as_deref(), Some("95%"));

    // The shoulders turn the pages. Down past the looks to an action, and a new button for it.
    press(&mut game, Pad::RIGHT_SHOULDER);
    for _ in 0..4 {
        press(&mut game, Pad::DPAD_DOWN);
    }
    press(&mut game, Pad::SOUTH);
    assert!(game.screen().has_text("Press a key or a button"));
    press(&mut game, Pad::NORTH);
    assert_eq!(game.screen().shown("Jump").as_deref(), Some("Space, Y"));

    // B lets a wait for a stick be. Then it goes back a step at a time, to where the focus was.
    press(&mut game, Pad::DPAD_UP);
    press(&mut game, Pad::SOUTH);
    assert!(
        game.screen()
            .has_text("Press a key for up, or push a stick")
    );
    press(&mut game, Pad::EAST);
    assert_eq!(
        game.screen().shown("Go").as_deref(),
        Some("WASD, Left stick")
    );
    press(&mut game, Pad::EAST);
    assert!(game.screen().has_text("Paused"));
    press(&mut game, Pad::SOUTH);
    assert!(game.screen().has_text("Master volume"));
    press(&mut game, Pad::START);
    assert!(!game.screen().has_text("Master volume"));
    let held = seen(&game).ticks;
    game.step().unwrap();
    game.step().unwrap();
    assert!(seen(&game).ticks > held, "and the game goes on");
}

/// The pages lie on both sides of this one, and still a shoulder is a button like any other.
#[test]
fn a_shoulder_is_the_answer_while_an_action_waits_and_turns_the_page_after() {
    let scratch = Scratch::new("sdk-pause-shoulders");
    let mut game = game(&scratch);
    game.step().unwrap();
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    press(&mut game, Pad::RIGHT_SHOULDER);
    click_on(&mut game, "Jump");
    press(&mut game, Pad::LEFT_SHOULDER);
    assert_eq!(game.screen().shown("Jump").as_deref(), Some("Space, LB"));
    click_on(&mut game, "Run fast");
    press(&mut game, Pad::RIGHT_SHOULDER);
    assert_eq!(game.screen().shown("Run fast").as_deref(), Some("Q, RB"));

    // It is no way for a stick to go, which goes on waiting.
    click_on(&mut game, "Go");
    press(&mut game, Pad::RIGHT_SHOULDER);
    let asks = "Press a key for up, or push a stick";
    assert!(game.screen().has_text(asks));
    // Whoever goes to another action first is asked for that one.
    click_on(&mut game, "Jump");
    assert!(!game.screen().has_text(asks));
    press(&mut game, Pad::SOUTH);
    assert_eq!(game.screen().shown("Jump").as_deref(), Some("Space, A"));

    press(&mut game, Pad::RIGHT_SHOULDER);
    assert!(game.screen().has_text("Text size"));
    press(&mut game, Pad::LEFT_SHOULDER);
    press(&mut game, Pad::LEFT_SHOULDER);
    assert!(game.screen().has_text("Master volume"));
}

#[test]
fn an_action_that_takes_anothers_key_is_said_to() {
    let scratch = Scratch::new("sdk-pause-clash");
    let mut game = game(&scratch);
    game.step().unwrap();
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    click_on(&mut game, "Controls");
    assert!(!game.screen().has_text("Shared with Jump"));
    click_on(&mut game, "Run fast");
    tap(&mut game, Key::Space);
    assert_eq!(game.screen().shown("Run fast").as_deref(), Some("Space, X"));
    assert!(game.screen().has_text("Shared with Jump"));
    assert!(game.screen().has_text("Shared with Run fast"));

    // Each way of a stick has a key of its own, and a stick is pushed to be the one.
    click_on(&mut game, "Go");
    for (way, key) in [
        ("up", Key::I),
        ("left", Key::J),
        ("down", Key::K),
        ("right", Key::L),
    ] {
        let mut screen = game.screen();
        assert!(screen.has_text(&format!("Press a key for {way}")), "{way}");
        tap(&mut game, key);
    }
    let shown = game.screen().shown("Go");
    assert_eq!(shown.as_deref(), Some("I J K L, Left stick"));
    click_on(&mut game, "Go");
    let mut screen = game.screen();
    screen.pad_stick(Pad::RIGHT_STICK, 0.0, 1.0);
    screen.picture(true).unwrap();
    screen.pad_stick(Pad::RIGHT_STICK, 0.0, 0.0);
    screen.picture(true).unwrap();
    assert_eq!(screen.shown("Go").as_deref(), Some("I J K L, Right stick"));
    assert!(screen.has_text("Shared with Look"));

    // Escape lets a wait be, and leaves the menu where it is.
    click_on(&mut game, "Jump");
    tap(&mut game, Key::Escape);
    assert_eq!(game.screen().shown("Jump").as_deref(), Some("Space, A"));
    tap(&mut game, Key::Escape);
    tap(&mut game, Key::Escape);
    game.screen().key(Key::I, true);
    game.screen().key(Key::L, true);
    game.step().unwrap();
    let go = seen(&game).go;
    assert!(go.x > 0 && go.y > 0, "{go:?}");
}

#[test]
fn a_button_that_is_held_can_be_pressed_once() {
    let scratch = Scratch::new("sdk-pause-hold");
    let mut game = game(&scratch);
    game.step().unwrap();
    let running = |game: &mut thrum::TestGame, held| {
        game.screen().key(Key::Q, held);
        game.step().unwrap();
        seen(game).running
    };
    assert!(running(&mut game, true));
    assert!(!running(&mut game, false));
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    click_on(&mut game, "Accessibility");
    game.screen().set("Buttons you hold", "Press once").unwrap();
    tap(&mut game, Key::Escape);
    tap(&mut game, Key::Escape);
    assert!(running(&mut game, true));
    assert!(running(&mut game, false), "it stays on");
    assert!(!running(&mut game, true));
    assert!(!running(&mut game, false));
}

#[test]
fn a_maker_adds_a_page_and_a_button_and_a_tuning_value_is_not_there() {
    let scratch = Scratch::new("sdk-pause-own");
    let mut game = game(&scratch);
    game.step().unwrap();
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    for page in ["Sound", "Controls", "Accessibility", "Game"] {
        click_on(&mut game, page);
        assert!(!game.screen().has_text("Gravity"), "{page}");
    }
    click_on(&mut game, "Credits");
    assert!(game.screen().has_text("Made by two people and a dog"));
    click_on(&mut game, "Back");
    click_on(&mut game, "Start again");
    game.screen().picture(true).unwrap();
    assert!(!game.screen().has_text("Paused"));
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    let effects = game.screen().shown("Effects volume");
    assert_eq!(effects.as_deref(), Some("25%"));
}

#[test]
fn a_phone_has_a_button_for_it_and_no_keys_to_bind() {
    let scratch = Scratch::new("sdk-pause-phone");
    let mut game = game(&scratch);
    game.step().unwrap();
    let mut screen = game.screen();
    assert!(screen.click("Menu").is_err(), "a keyboard has Escape");
    screen.touch_viewport([390.0, 844.0], [0.0; 4]);
    screen.touch_down(1, 200.0, 400.0);
    screen.touch_up(1, 200.0, 400.0);
    screen.picture(true).unwrap();
    screen.picture(true).unwrap();
    click_on(&mut game, "Menu");
    click_on(&mut game, "Options");
    click_on(&mut game, "Controls");
    assert!(game.screen().has_text("Sensitivity"));
    assert!(!game.screen().has_text("Jump"));
}

fn title(mut ui: Ui<'_>, mut options: Options<'_>) {
    ui.page("Skylark", |ui| {
        ui.button("Play").key("play").clicked();
        if ui.button("Options").clicked() {
            options.open();
        }
    });
}

#[test]
fn a_title_opens_the_options_and_has_the_picture_back() {
    let mut game = Game::new("Skylark")
        .local_options::<Rules>()
        .scene(|scene: &mut Scene| {
            scene.each_frame(title);
            scene.pause_menu(PauseMenu::new().without(OptionsPart::Accessibility));
        })
        .test()
        .unwrap();
    game.screen().picture(true).unwrap();
    // Escape on a title is the title's own.
    tap(&mut game, Key::Escape);
    assert!(!game.screen().has_text("Paused"));
    click_on(&mut game, "Options");
    game.screen().picture(true).unwrap();
    assert!(!game.screen().has_text("Skylark"));
    game.screen().set("Difficulty", "Gentle").unwrap();
    tap(&mut game, Key::Escape);
    game.screen().picture(true).unwrap();
    assert!(game.screen().has_text("Skylark"));
    // Whoever goes there by keys has the focus back on the button that opened them.
    tap(&mut game, Key::Down);
    for _ in 0..2 {
        tap(&mut game, Key::Enter);
        game.screen().picture(true).unwrap();
        assert!(!game.screen().has_text("Skylark"));
        click_on(&mut game, "Back");
        game.screen().picture(true).unwrap();
        assert!(game.screen().has_text("Skylark"));
    }
}

#[test]
fn options_opened_without_the_menu_name_the_line_that_is_missing() {
    let mut game = Game::new("Skylark")
        .scene(|scene: &mut Scene| scene.each_frame(title))
        .test()
        .unwrap();
    game.screen().picture(true).unwrap();
    let mut screen = game.screen();
    screen.click("Options").unwrap();
    let said = screen.diagnostics().join(" ");
    assert!(
        said.contains("scene.pause_menu(PauseMenu::new())"),
        "{said:?}"
    );
}

#[derive(Actions)]
struct Hop {
    #[bind(Key::Space, Key::Enter, Pad::SOUTH)]
    hop: Button,
}

#[derive(Resource, Default)]
struct Hops([u32; 2]);

#[expect(clippy::needless_pass_by_value, reason = "the engine supplies them")]
fn count(input: Inputs<'_, Hop>, players: Players<'_>, mut hops: ResMut<'_, Hops>) {
    for player in players.iter() {
        hops.0[player.index() as usize] += u32::from(input.of(player).hop.presses);
    }
}

fn game_for(players: LocalPlayers) -> thrum::TestGame {
    Game::new("Hop")
        .local_players(players)
        .resource(Hops::default())
        .scene(|scene: &mut Scene| {
            scene.players().spawn(|| (Transform2d::at(0, 0),));
            scene.rules(count);
            scene.pause_menu(PauseMenu::new());
        })
        .test()
        .expect("the game")
}

/// Whoever sits at the screen works the one menu it has, and may leave from it.
#[test]
fn a_friend_with_a_pad_works_the_menu_too_and_goes_home_from_it() -> Result {
    let mut game = game_for(LocalPlayers::up_to(2));
    tap(&mut game, Key::Space);
    let pad = game.plug_in_pad();
    let press = |game: &mut thrum::TestGame, button: Pad| {
        game.pad(pad).press(button);
        game.screen().picture(true).expect("a picture");
        game.step().expect("a tick");
    };
    press(&mut game, Pad::START);
    press(&mut game, Pad::SOUTH);
    assert_eq!(game.players().count(), 2);

    press(&mut game, Pad::START);
    assert!(game.screen().has_text("Paused"));
    click_on(&mut game, "Options");
    click_on(&mut game, "Controls");
    click_on(&mut game, "Hop");
    press(&mut game, Pad::NORTH);
    game.screen().picture(true)?;
    let hop = game.screen().shown("Hop");
    assert_eq!(hop.as_deref(), Some("Space, Enter, Y"));
    press(&mut game, Pad::START);
    game.step()?;
    let before = game.resource::<Hops>()?.0;
    press(&mut game, Pad::NORTH);
    game.step()?;
    assert_eq!(game.resource::<Hops>()?.0, [before[0], before[1] + 1]);

    tap(&mut game, Key::Escape);
    click_on(&mut game, "Player 2 goes home");
    assert!(game.screen().has_text("Paused"));
    assert!(!game.screen().has_text("Player 2 goes home"));
    click_on(&mut game, "Resume");
    game.step_ticks(2)?;
    assert_eq!(game.players().count(), 1);
    Ok(())
}

#[test]
fn a_new_key_for_one_of_two_on_a_keyboard_leaves_the_others() -> Result {
    let mut game = game_for(LocalPlayers::up_to(2).halves_of_the_keyboard());
    tap(&mut game, Key::Space);
    for _ in 0..2 {
        tap(&mut game, Key::Enter);
    }
    game.step()?;
    assert_eq!(game.players().count(), 2);
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    for (key, shown) in [(Key::P, "Space, P, A"), (Key::F, "P, F, A")] {
        click_on(&mut game, "Hop");
        tap(&mut game, key);
        assert_eq!(game.screen().shown("Hop").as_deref(), Some(shown));
    }
    Ok(())
}

#[derive(Actions)]
struct Drive {
    #[bind(Key::W, Pad::RIGHT_TRIGGER)]
    gas: Pull,
}

#[derive(Resource, Default)]
struct Gas(Num);

#[expect(clippy::needless_pass_by_value, reason = "the engine supplies them")]
fn pull(input: Inputs<'_, Drive>, mut gas: ResMut<'_, Gas>) {
    gas.0 = *input.of(Player::FIRST).gas;
}

#[test]
fn a_pedal_takes_a_new_key_and_a_new_trigger() -> Result {
    let mut game = Game::new("Drive")
        .resource(Gas::default())
        .scene(|scene: &mut Scene| {
            scene.rules(pull);
            scene.pause_menu(PauseMenu::new());
        })
        .test()?;
    game.step()?;
    tap(&mut game, Key::Escape);
    click_on(&mut game, "Options");
    click_on(&mut game, "Gas");
    assert!(game.screen().has_text("Press a key or a button"));
    tap(&mut game, Key::I);
    click_on(&mut game, "Gas");
    press(&mut game, Pad::LEFT_TRIGGER);
    let shown = game.screen().shown("Gas");
    assert_eq!(shown.as_deref(), Some("I, LT"));
    tap(&mut game, Key::Escape);
    tap(&mut game, Key::Escape);
    game.screen().pad_axis(Pad::LEFT_TRIGGER, 0.5);
    game.step()?;
    let gas = game.resource::<Gas>()?.0;
    assert!((gas.f32() - 0.5).abs() < 0.01, "{gas:?}");
    Ok(())
}
