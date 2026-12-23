//! Looking up, down and around: an `Aim` turned by a mouse, a stick, a finger, a test and a bot,
//! kept within its pitch limits, read ahead of the tick, recorded, and sent in a match.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use thrum::{PointerCapture, TestGame, prelude::*};
use thrum_test_support::Scratch;

use crate::support::check_game;

const ESCAPE_MENU: InputContext = InputContext::new("journal");

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK, Touch::stick())]
    go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -80.0..=80.0)]
    look: Aim,
    #[bind(Mouse::LEFT)]
    fire: Button,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape)]
    toggle: Button,
}

/// What the rules last read, and where the shots went.
#[derive(Resource, Default)]
struct Seen {
    look: Aim,
    shot: Vec3,
    shots: u32,
}

#[derive(Component)]
struct Eyes {
    aim: Aim,
}

mod rules {
    use super::*;

    pub(super) fn walker(joined: Joined) -> impl Spawn {
        (
            Transform3d::at(joined.player.index() * 3, 0, 0),
            Eyes {
                aim: Aim::default(),
            },
        )
    }

    pub(super) fn walk(at: &mut Transform3d, eyes: &mut Eyes, input: &Walk, tick: Tick) {
        let forward = input.look.direction_xz();
        at.position += (forward * input.go.y + forward.right() * input.go.x) * (tick.dt() * 5);
        at.rotation = input.look.rotation();
        eyes.aim = input.look;
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK supplies rule parameters by value"
    )]
    pub(super) fn see(input: Inputs<'_, Walk>, mut seen: ResMut<'_, Seen>) {
        let walk = input.of(Player::FIRST);
        seen.look = walk.look;
        if walk.fire.pressed {
            seen.shot = walk.look.direction();
            seen.shots += 1;
        }
    }

    pub(super) fn seat_bot(mut players: PlayersMut<'_>) {
        assert!(players.add_bot().is_some());
    }

    /// The bot looks past straight up, which its limits stop.
    pub(super) fn think(players: Players<'_>, mut input: BotInputs<'_, Walk>) {
        for player in players.iter() {
            input.set(
                player,
                Walk {
                    look: Aim::of(Angle::degrees(45), Angle::degrees(120)),
                    ..Walk::default()
                },
            );
        }
    }
}

fn describe() -> Game {
    Game::new("Aim")
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::aim::rules",
            Some("aim rules"),
            None,
            (None, None, "it", None),
        ))
        .resource(Seen::default())
        .scene(|scene: &mut Scene| {
            scene.rules(rules::see);
            scene.players().spawn(rules::walker).control(rules::walk);
        })
}

fn first_person() -> Result<TestGame> {
    let mut game = describe().test()?;
    game.screen().pointer_captured(true);
    game.screen().pad_connected(true);
    Ok(game)
}

/// Degrees from −180 to 180.
fn degrees(angle: Angle) -> f64 {
    let [x, y] = [angle.cos(), angle.sin()].map(|part| f64::from(part.f32()));
    y.atan2(x).to_degrees()
}

fn read(game: &mut TestGame) -> Result<[f64; 2]> {
    game.step()?;
    let look = game.resource::<Seen>()?.look;
    Ok([degrees(look.yaw), degrees(look.pitch)])
}

#[track_caller]
fn near(actual: [f64; 2], expected: [f64; 2]) {
    let apart = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs())
        .fold(0.0, f64::max);
    assert!(apart < 0.01, "{actual:?} is not {expected:?}");
}

#[test]
fn an_aim_is_a_direction_a_level_heading_and_a_rotation_that_agree() {
    let aim = Aim::of(Angle::degrees(90), Angle::degrees(30));
    let direction = aim.direction();
    assert!(direction.distance(vec3(num(-0.866_025_4), 0.5, 0)) < 0.0001);
    assert!(aim.rotation().forward().distance(direction) < 0.0001);
    assert_eq!(aim.direction_xz(), Angle::degrees(90).direction_xz());
    // Straight up still knows which way it faces.
    let up = Aim::of(Angle::degrees(90), Angle::degrees(90)).rotation();
    assert!(up.rotate(vec3(0, -1, 0)).distance(vec3(-1, 0, 0)) < 0.0001);
}

#[test]
fn a_mouse_looks_right_and_up_and_the_pitch_stops_without_storing_the_excess() -> Result {
    let mut game = first_person()?;
    game.screen().move_pointer(100.0, -100.0);
    let [yaw, pitch] = read(&mut game)?;
    assert!(yaw < -1.0 && pitch > 1.0, "right and up: {yaw}, {pitch}");
    assert!(game.resource::<Seen>()?.look.direction().x > 0);

    // Twice the movement in one picture or in many turns twice as far, however fast it came.
    for _ in 0..50 {
        game.screen().move_pointer(2.0, -2.0);
    }
    near(read(&mut game)?, [2.0 * yaw, 2.0 * pitch]);

    game.screen().move_pointer(0.0, -50_000.0);
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.look.pitch, Angle::degrees(80));
    // The hand turns round, and the view comes back with it at once, even in the same picture.
    game.screen().move_pointer(0.0, 100.0);
    near(read(&mut game)?, [2.0 * yaw, 80.0 - pitch]);
    game.screen().move_pointer(0.0, 90_000.0);
    game.screen().move_pointer(0.0, -100.0);
    near(read(&mut game)?, [2.0 * yaw, pitch - 80.0]);

    // Round and round has no seam: a whole turn comes back to where it was.
    // 9 degrees at the default speed.
    let turn = 9.0 / 0.07;
    let mut last = read(&mut game)?[0];
    for _ in 0..40 {
        game.screen().move_pointer(turn, 0.0);
        let now = read(&mut game)?[0];
        near([now, 0.0], [last - 9.0, 0.0]);
        last = now;
    }
    near([last, 0.0], [2.0 * yaw, 0.0]);
    Ok(())
}

/// Hold the right stick over for a second at a picture rate.
fn push(rate: u32, x: f32, y: f32) -> Result<[f64; 2]> {
    let mut game = first_person()?;
    game.screen().pad_stick(Pad::RIGHT_STICK, x, y);
    for _ in 0..rate {
        game.screen().advance(seconds(1.0 / f64::from(rate)))?;
    }
    read(&mut game)
}

#[test]
fn a_stick_and_a_mouse_turn_the_same_at_30_and_120_pictures_a_second() -> Result {
    let slow = push(30, 0.6, 0.4)?;
    assert!(slow[0] < -5.0 && slow[1] > 5.0, "right and up: {slow:?}");
    near(slow, push(120, 0.6, 0.4)?);

    // Resting in the dead zone turns nothing, and half a push far less than half of a whole one.
    near(push(30, 0.1, -0.1)?, [0.0, 0.0]);
    let whole = push(30, 0.0, 1.0)?[1];
    let gentle = push(30, 0.0, 0.3)?[1];
    assert!(whole >= 79.9, "{whole}");
    assert!(gentle > 0.5 && gentle < 8.0, "{gentle}");

    let mouse = |rate: u32| -> Result<[f64; 2]> {
        let mut game = first_person()?;
        for _ in 0..rate {
            game.screen()
                .move_pointer(600.0 / rate as f32, 360.0 / rate as f32);
            game.screen().advance(seconds(1.0 / f64::from(rate)))?;
        }
        read(&mut game)
    };
    near(mouse(30)?, mouse(120)?);
    Ok(())
}

#[test]
fn a_finger_drags_the_look_beside_the_stick() -> Result {
    let mut game = first_person()?;
    game.screen().touch_viewport([800.0, 400.0], [0.0; 4]);
    game.screen().touch_down(1, 100.0, 300.0);
    game.screen().touch_move(1, 100.0, 200.0);
    game.screen().touch_down(2, 600.0, 200.0);
    game.screen().touch_move(2, 640.0, 180.0);
    let [yaw, pitch] = read(&mut game)?;
    near([yaw, pitch], [-14.0, 7.0]);
    assert!(
        game.get::<Transform3d>(game.single::<With<Eyes>>()?)?
            .position
            .z
            < 0
    );
    Ok(())
}

#[test]
fn the_screen_reads_the_look_in_the_picture_the_hand_moves_in() -> Result {
    let shown = Arc::new(Mutex::new(Aim::default()));
    let probe = Arc::clone(&shown);
    let mut game = Game::new("Live aim")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(rules::see);
            let probe = Arc::clone(&probe);
            scene.each_frame(move |walk: MyInput<'_, Walk>| {
                *probe.lock().expect("aim probe") = walk.look;
            });
        })
        .test()?;
    game.screen().pointer_captured(true);
    game.step()?;
    game.screen().move_pointer(300.0, -200.0);
    game.screen().picture(true)?;
    let live = *shown.lock().expect("aim probe");
    assert!(live.pitch != Angle::ZERO);
    assert_eq!(game.screen().look(Walk::LOOK), live);
    assert_eq!(game.resource::<Seen>()?.look, Aim::default(), "no tick yet");
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.look, live);

    // A test's steering stands in for the hand's on the screen as it does in the rules.
    game.steer(Walk::LOOK, (Angle::degrees(10), Angle::degrees(-95)));
    let steered = Aim::of(Angle::degrees(10), Angle::degrees(-80));
    assert_eq!(game.screen().look(Walk::LOOK), steered);
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.look, steered);
    Ok(())
}

#[test]
fn a_test_and_a_bot_aim_within_the_limits_and_a_missing_frame_holds_the_look() -> Result {
    let mut game = describe().test()?;
    let aim = Aim::of(Angle::degrees(200), Angle::degrees(-45));
    game.steer(Walk::LOOK, aim);
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.look, aim);
    game.stall_input(3);
    game.step_ticks(3)?;
    assert_eq!(game.resource::<Seen>()?.look, aim);

    let mut game = Game::new("Bots")
        .scene(|scene: &mut Scene| {
            scene.on_enter(rules::seat_bot);
            scene.rules(rules::think);
            scene.players().spawn(rules::walker).control(rules::walk);
        })
        .test()?;
    game.step_ticks(3)?;
    let aims =
        game.run(|eyes: Query<'_, &Eyes>| eyes.iter().map(|eyes| eyes.aim).collect::<Vec<_>>())?;
    let bot = Aim::of(Angle::degrees(45), Angle::degrees(80));
    assert!(
        aims.contains(&bot) && aims.contains(&Aim::default()),
        "{aims:?}"
    );
    Ok(())
}

#[derive(Default)]
struct Settings {
    shown: Option<(f32, bool, bool, String)>,
    change: bool,
    swap: bool,
}

fn settled(file: Option<&Path>) -> Result<(TestGame, Arc<Mutex<Settings>>)> {
    let settings = Arc::new(Mutex::new(Settings::default()));
    let shared = Arc::clone(&settings);
    let setup = Game::new("Aim settings")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(rules::see);
            let shared = Arc::clone(&shared);
            scene.each_frame(move |mut bindings: Bindings<'_>| {
                let mut settings = shared.lock().expect("aim settings");
                if std::mem::take(&mut settings.change) {
                    bindings.sensitivity(Walk::LOOK, 2.0);
                    bindings.invert_y(Walk::LOOK, true);
                }
                if std::mem::take(&mut settings.swap) {
                    bindings.rebind(Walk::LOOK, Key::E);
                    bindings.rebind(Walk::LOOK, Pad::LEFT_STICK);
                }
                settings.shown = Some((
                    bindings.sensitivity_of(Walk::LOOK),
                    bindings.inverted_x(Walk::LOOK),
                    bindings.inverted_y(Walk::LOOK),
                    bindings.prompt(Walk::LOOK),
                ));
            });
        })
        .test_setup();
    let mut game = match file {
        Some(file) => setup.settings_file(file).start()?,
        None => setup.start()?,
    };
    game.screen().pointer_captured(true);
    game.screen().pad_connected(true);
    game.screen().picture(true)?;
    Ok((game, settings))
}

#[test]
fn sensitivity_and_inverted_pitch_are_the_players_own_and_outlast_a_restart() -> Result {
    let scratch = Scratch::new("sdk-aim-settings");
    let file = scratch.join("settings.json");
    let (mut game, settings) = settled(Some(&file))?;
    game.screen().move_pointer(100.0, -100.0);
    let [yaw, pitch] = read(&mut game)?;
    let shown = |settings: &Mutex<Settings>| settings.lock().unwrap().shown.clone().unwrap();
    assert_eq!(shown(&settings), (1.0, false, false, "Mouse".to_owned()));

    settings.lock().unwrap().change = true;
    game.screen().picture(true)?;
    near(read(&mut game)?, [yaw, pitch]);
    game.screen().move_pointer(100.0, -100.0);
    near(read(&mut game)?, [3.0 * yaw, -pitch]);

    let (mut game, settings) = settled(Some(&file))?;
    assert_eq!(shown(&settings), (2.0, false, true, "Mouse".to_owned()));
    game.screen().move_pointer(100.0, -100.0);
    near(read(&mut game)?, [2.0 * yaw, -2.0 * pitch]);
    Ok(())
}

#[test]
fn a_look_moves_to_the_other_stick_and_never_to_a_key() -> Result {
    let (mut game, settings) = settled(None)?;
    settings.lock().unwrap().swap = true;
    game.screen().picture(true)?;
    game.screen().pad_stick(Pad::RIGHT_STICK, 1.0, 0.0);
    game.screen().advance(seconds(0.1))?;
    near(read(&mut game)?, [0.0, 0.0]);
    game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, 0.0);
    game.screen().pad_stick(Pad::LEFT_STICK, 1.0, 0.0);
    game.screen().advance(seconds(0.1))?;
    near(read(&mut game)?, [-18.0, 0.0]);
    assert_eq!(
        settings.lock().unwrap().shown.as_ref().unwrap().3,
        "Left stick"
    );
    game.screen().move_pointer(100.0, 0.0);
    assert!(read(&mut game)?[0] < -19.0, "the mouse still turns it");
    Ok(())
}

#[test]
fn escape_and_a_menu_give_the_pointer_back_and_the_look_holds_still() -> Result {
    // With no menu, Escape frees the pointer until a click takes it, which is not also a shot.
    let mut game = first_person()?;
    game.screen().move_pointer(100.0, -100.0);
    let look = read(&mut game)?;
    assert_eq!(game.screen().pointer_capture(), None);
    game.screen().key(Key::Escape, true);
    game.screen().key(Key::Escape, false);
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Release)
    );
    game.screen().pointer_captured(false);
    game.screen().move_pointer(100.0, -100.0);
    near(read(&mut game)?, look);
    assert_eq!(game.screen().pointer_capture(), None);
    game.screen().pointer_click(false);
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Acquire)
    );
    game.step()?;
    assert_eq!(game.resource::<Seen>()?.shots, 0);
    game.screen().pointer_captured(true);
    game.screen().pointer_click(false);
    game.step()?;
    let seen = game.resource::<Seen>()?;
    assert_eq!((seen.shots, seen.shot), (1, seen.look.direction()));

    // A menu takes the pointer while it is open, and the view takes it again when it closes.
    let mut game = Game::new("Escape menu")
        .resource(Seen::default())
        .scene(|scene: &mut Scene| {
            scene.rules(rules::see);
            scene.each_frame(
                |menu: MyInput<'_, Menu>, mut context: Screen<'_, InputContext>| {
                    if menu.toggle.pressed {
                        *context = if *context == ESCAPE_MENU {
                            InputContext::PLAY
                        } else {
                            ESCAPE_MENU
                        };
                    }
                },
            );
        })
        .test()?;
    game.screen().pointer_captured(true);
    game.screen().pad_connected(true);
    game.screen().move_pointer(100.0, -100.0);
    let look = read(&mut game)?;
    let escape = |game: &mut TestGame| {
        game.screen().key(Key::Escape, true);
        game.screen().key(Key::Escape, false);
        game.screen().advance(seconds(0.01))
    };
    escape(&mut game)?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Release)
    );
    game.screen().pointer_captured(false);
    game.screen().pad_stick(Pad::RIGHT_STICK, 1.0, 1.0);
    game.screen().advance(seconds(0.1))?;
    near(read(&mut game)?, look);
    game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, 0.0);
    escape(&mut game)?;
    assert_eq!(
        game.screen().pointer_capture(),
        Some(PointerCapture::Acquire)
    );
    near(read(&mut game)?, look);
    Ok(())
}

#[test]
fn a_recorded_look_rewinds_and_replays_to_the_same_digest() -> Result {
    let mut game = first_person()?;
    game.start_recording()?;
    game.screen().key(Key::W, true);
    for tick in 0..40 {
        game.screen()
            .move_pointer(37.0, if tick < 25 { -61.0 } else { 23.0 });
        game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, 0.7);
        game.screen().advance(seconds(1.0 / 60.0))?;
        game.step()?;
    }
    let (digest, look) = (game.digest(), game.resource::<Seen>()?.look);
    assert!(look.pitch != Angle::ZERO && look.yaw != Angle::ZERO);
    let run = game.finish_recording().expect("a recording");
    game.rewind(20)?;
    assert_ne!(game.digest(), digest);
    while game.replay_next()? {}
    assert_eq!(game.digest(), digest);

    let scratch = Scratch::new("sdk-aim-recording");
    let file = scratch.join("look.run");
    run.write(&file)?;
    let mut replayed = describe().play_recording(&file)?;
    assert_eq!(replayed.digest(), digest);
    assert_eq!(replayed.resource::<Seen>()?.look, look);
    // No hand is on a replay's mouse: its screen looks where the player looked.
    assert_eq!(replayed.screen().look(Walk::LOOK), look);
    Ok(())
}

#[test]
fn wrong_looks_are_refused_where_the_map_is_compiled() {
    let cases: &[(&str, &[&str])] = &[
        (
            "#[bind(Mouse::look())] #[aim(pitch = 80.0..=-80.0)] look: Aim",
            &[
                "T0242",
                "Walk::look",
                "out of order",
                "from 80 to -80",
                "pitch = -80.0..=80.0",
            ],
        ),
        (
            "#[bind(Mouse::look())] #[aim(pitch = -80..=120)] look: Aim",
            &["T0242", "Walk::look", "past straight up", "-90 to 90"],
        ),
        (
            "#[bind(Mouse::look())] #[aim(yaw = -80.0..=80.0)] look: Aim",
            &[
                "T0242",
                "Walk::look",
                "no pitch range",
                "pitch = -80.0..=80.0",
            ],
        ),
        (
            "#[bind(Mouse::look())] #[aim(pitch = LOW..=80.0)] look: Aim",
            &["T0242", "Walk::look", "numbers and no constants"],
        ),
        (
            "#[bind(Mouse::look())] #[aim(pitch = -80.0..=80.0)] #[aim(pitch = -9..=9)] look: Aim",
            &["T0242", "Walk::look", "two #[aim]", "Keep one"],
        ),
        (
            "#[bind(Mouse::look_x())] #[aim(pitch = -80.0..=80.0)] turn: Heading",
            &["T0242", "Walk::turn", "not an Aim", "Remove #[aim]"],
        ),
        (
            "#[bind(Mouse::look_x())] look: Aim",
            &[
                "T0242",
                "Walk::look",
                "Mouse::look_x()",
                "Bind Mouse::look()",
            ],
        ),
        (
            "#[bind(Mouse::look())] turn: Heading",
            &["T0242", "Walk::turn", "turns an Aim", "look_x()"],
        ),
        (
            "#[bind(Mouse::look())] look: Aim, #[bind(Mouse::look_x())] lean: Heading",
            &[
                "T0243",
                "Walk::look and Walk::lean",
                "the mouse",
                "one look on each device",
            ],
        ),
        (
            "#[bind(Mouse::look(), Pad::RIGHT_STICK)] look: Aim, #[bind(Pad::RIGHT_STICK)] free: Aim",
            &["T0243", "Walk::look and Walk::free", "the right stick"],
        ),
    ];
    for (fields, diagnostics) in cases {
        let output = check_game(&format!(
            "use thrum::prelude::*; #[derive(Actions)] struct Walk {{ {fields} }} fn main() {{}}"
        ));
        assert!(!output.status.success(), "{fields}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        for needle in *diagnostics {
            assert!(
                stderr.contains(needle),
                "missing {needle:?} for {fields}: {stderr}"
            );
        }
    }
    // The pitch is an aim's alone to invert.
    let output = check_game(
        "use thrum::prelude::*; #[derive(Actions)] struct Walk { #[bind(Mouse::look_x())] turn: Heading } fn set(mut bindings: Bindings) { bindings.invert_y(Walk::TURN, true); } fn main() {}",
    );
    assert!(!output.status.success());
}

#[cfg(feature = "multiplayer")]
#[test]
fn a_match_sends_one_players_aim_and_predicts_it_on_their_own_screen() -> Result {
    let mut table = TestMatch::new(|| describe().multiplayer(Multiplayer::players(1..=4)))?;
    table.step_for(seconds(0.2))?;
    let peer = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(0.9))?;
    let hero = table.peer(peer).my_character()?;
    let aim = Aim::of(Angle::degrees(250), Angle::degrees(35));
    table.peer(peer).steer(Walk::GO, vec2(0, 1));
    table.peer(peer).steer(Walk::LOOK, (aim.yaw, aim.pitch));
    assert_eq!(table.peer(peer).screen().look(Walk::LOOK), aim);
    for _ in 0..3 {
        table.step_for(seconds(1.0 / 60.0))?;
    }
    // Their own screen has turned the character before the host has heard.
    table.peer(peer).screen().picture(true)?;
    let predicted = table.peer(peer).shown::<Pose3d>(hero)?.rotation.forward();
    assert!(predicted.y > 0.3, "{predicted:?}");
    assert_eq!(table.host().get::<Eyes>(hero)?.aim, Aim::default());

    table.step_for(seconds(0.5))?;
    assert_eq!(table.host().get::<Eyes>(hero)?.aim, aim);
    assert_eq!(
        table.host().resource::<Seen>()?.look,
        Aim::default(),
        "only one player aims"
    );
    assert!(table.digests_agree());
    Ok(())
}
