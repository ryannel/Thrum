//! Pad input headlessly: pad bindings beside keys, triggers, pad-driven menus, prompts that follow
//! the player's device, remapping and look settings kept across a restart, and rumble.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use thrum::prelude::*;
use thrum_test_support::Scratch;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    direction: Stick,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
    #[bind(Mouse::look_x(), Pad::RIGHT_STICK_X)]
    look: Heading,
}

/// A second game's action map: two axes do not fit in one input frame beside a stick.
#[derive(Actions)]
struct Drive {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    lean: Axis,
    #[bind(Key::F, Pad::RIGHT_TRIGGER)]
    fire: Button,
    #[bind(Pad::RIGHT_TRIGGER)]
    throttle: Axis,
}

/// A third game's: what a trigger, a key and a pad's button fill alike.
#[derive(Actions)]
struct Pedals {
    #[bind(Key::W, Pad::RIGHT_TRIGGER)]
    gas: Pull,
    #[bind(Key::S, Mouse::RIGHT, Pad::SOUTH)]
    brake: Pull,
}

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape, Pad::START)]
    pause: Button,
    #[bind(Key::Q, Pad::EAST)]
    close: Button,
    #[bind(Key::F1)]
    sensitive: Button,
    #[bind(Key::F2)]
    invert: Button,
    #[bind(Key::F3)]
    remap: Button,
    #[bind(Key::B)]
    buzz: Button,
}

#[derive(Resource, Default)]
struct Seen {
    direction: Vec2,
    lean: Num,
    jumps: u32,
    firing: bool,
    throttle: Num,
    facing: Angle,
}

#[derive(Default)]
struct Probe {
    device: Option<Device>,
    chosen: Vec<&'static str>,
    listening: bool,
}

type Shared = Arc<Mutex<Probe>>;

#[expect(
    clippy::needless_pass_by_value,
    reason = "the engine supplies rule parameters"
)]
fn record(input: Inputs<'_, Walk>, mut seen: ResMut<'_, Seen>) {
    let walk = input.of(Player::FIRST);
    seen.direction = *walk.direction;
    seen.jumps += u32::from(walk.jump.presses);
    seen.facing = walk.look.angle();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the engine supplies rule parameters"
)]
fn record_drive(input: Inputs<'_, Drive>, mut seen: ResMut<'_, Seen>) {
    let drive = input.of(Player::FIRST);
    seen.lean = *drive.lean;
    seen.firing = drive.fire.held;
    seen.throttle = *drive.throttle;
}

fn driving() -> Result<thrum::TestGame> {
    let mut game = Game::new("Pad driving")
        .resource(Seen::default())
        .scene(|scene: &mut Scene| scene.rules(record_drive))
        .test()?;
    game.screen().pad_connected(true);
    Ok(game)
}

fn spawn() -> impl Spawn {
    (Transform2d::at(0, 0),)
}

fn walk(at: &mut Transform2d, actions: &Walk) {
    at.position += *actions.direction;
}

fn describe(probe: Shared) -> Game {
    Game::new("Pad input")
        .resource(Seen::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(record);
            scene.players().spawn(spawn).control(walk);
            let probe = Arc::clone(&probe);
            scene.each_frame(
                move |mut ui: Ui<'_>,
                      menu: MyInput<'_, Menu>,
                      mut bindings: Bindings<'_>,
                      mut rumble: Rumble<'_>,
                      mut paused: Screen<'_, bool>| {
                    let mut probe = probe.lock().expect("pad probe");
                    probe.device = Some(menu.device());
                    if menu.sensitive.pressed {
                        bindings.sensitivity(Walk::LOOK, 1.4);
                    }
                    if menu.invert.pressed {
                        let inverted = bindings.inverted_x(Walk::LOOK);
                        bindings.invert_x(Walk::LOOK, !inverted);
                    }
                    if menu.remap.pressed {
                        probe.listening = true;
                    } else if probe.listening
                        && let Some(heard) = bindings.listen()
                    {
                        bindings.rebind(Walk::JUMP, heard);
                        probe.listening = false;
                    }
                    if menu.buzz.pressed {
                        rumble.pulse(0.6, 0.15);
                    }
                    if menu.pause.pressed {
                        *paused = true;
                    } else if menu.close.pressed {
                        *paused = false;
                    }
                    ui.bottom_center(|ui| ui.prompt(Walk::JUMP).caption("Jump"));
                    if *paused {
                        ui.modal("Paused", |ui| {
                            for label in ["Resume", "Options", "Quit"] {
                                if ui.button(label).clicked() {
                                    probe.chosen.push(label);
                                    *paused = label != "Resume";
                                }
                            }
                        })
                        .pausing();
                    }
                },
            );
        })
}

fn start(probe: &Shared, file: Option<&Path>) -> Result<thrum::TestGame> {
    let mut game = match file {
        Some(file) => describe(Arc::clone(probe))
            .test_setup()
            .settings_file(file)
            .start()?,
        None => describe(Arc::clone(probe)).test()?,
    };
    game.screen().pad_connected(true);
    game.screen().picture(true)?;
    Ok(game)
}

fn frame(game: &mut thrum::TestGame) -> Result {
    game.screen().advance(seconds(0.01))?;
    game.screen().picture(true)
}

fn tap(game: &mut thrum::TestGame, key: Key) -> Result {
    game.screen().key(key, true);
    game.screen().key(key, false);
    frame(game)
}

fn seen(game: &mut thrum::TestGame) -> Result<Seen> {
    game.step()?;
    let seen = game.resource::<Seen>()?;
    Ok(Seen {
        direction: seen.direction,
        lean: seen.lean,
        jumps: seen.jumps,
        firing: seen.firing,
        throttle: seen.throttle,
        facing: seen.facing,
    })
}

/// A heading's turn from zero in signed degrees, read through its direction.
fn turned(angle: Angle) -> f64 {
    let scale = |value: Num| f64::from((value * 100_000).to_i32());
    let at = angle.direction();
    let zero = Angle::ZERO.direction();
    let degrees = scale(at.y).atan2(scale(at.x)) - scale(zero.y).atan2(scale(zero.x));
    (degrees.to_degrees() + 540.0).rem_euclid(360.0) - 180.0
}

/// An axis value within its 16-bit input precision of the travel.
fn near(value: Num, travel: f32) -> bool {
    (value - num(travel)).abs() < num(0.001)
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 0.2
}

#[test]
fn keys_and_pad_bound_to_the_same_actions_give_rules_the_same_values() -> Result {
    let probe = Shared::default();
    let mut keys = start(&probe, None)?;
    keys.screen().key(Key::D, true);
    keys.screen().key(Key::Space, true);
    let mut by_keys = seen(&mut keys)?;
    let mut keys = driving()?;
    keys.screen().key(Key::D, true);
    keys.screen().key(Key::F, true);
    let driven = seen(&mut keys)?;
    (by_keys.lean, by_keys.firing) = (driven.lean, driven.firing);

    let mut pad = start(&probe, None)?;
    pad.screen().pad_stick(Pad::LEFT_STICK, 1.0, 0.0);
    pad.screen().pad_hold(Pad::SOUTH, true);
    let mut by_pad = seen(&mut pad)?;
    let mut pad = driving()?;
    pad.screen().pad_stick(Pad::LEFT_STICK, 1.0, 0.0);
    pad.screen().pad_hold(Pad::RIGHT_TRIGGER, true);
    let driven = seen(&mut pad)?;
    (by_pad.lean, by_pad.firing) = (driven.lean, driven.firing);

    assert_eq!(by_keys.direction, vec2(1, 0));
    assert_eq!(by_keys.lean, num(1.0));
    assert_eq!(by_keys.jumps, 1);
    assert!(by_keys.firing);
    assert_eq!(
        (by_pad.direction, by_pad.lean, by_pad.jumps, by_pad.firing),
        (
            by_keys.direction,
            by_keys.lean,
            by_keys.jumps,
            by_keys.firing
        )
    );
    Ok(())
}

#[test]
fn a_trigger_presses_past_half_travel_and_fills_an_axis_by_its_travel() -> Result {
    let mut game = driving()?;
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.4);
    let light = seen(&mut game)?;
    assert!(!light.firing);
    assert!(near(light.throttle, 0.4), "{:?}", light.throttle);
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.75);
    let deep = seen(&mut game)?;
    assert!(deep.firing);
    assert!(near(deep.throttle, 0.75), "{:?}", deep.throttle);
    game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.02);
    let rest = seen(&mut game)?;
    assert!(!rest.firing);
    assert_eq!(rest.throttle, num(0.0));
    Ok(())
}

#[test]
fn a_pause_menu_is_walked_by_d_pad_and_stick_while_the_walk_stick_is_suppressed() -> Result {
    let probe = Shared::default();
    let mut game = start(&probe, None)?;
    let hero = game.character(Player::FIRST)?;
    game.screen().pad(Pad::START);
    frame(&mut game)?;
    assert!(game.screen().has_text("Paused"));
    let still = game.get::<Transform2d>(hero)?.position;

    // The walk stick is pushed while the modal is open: the hero must not move.
    game.screen().pad_stick(Pad::LEFT_STICK, 0.0, -1.0);
    frame(&mut game)?;
    game.screen().pad_stick(Pad::LEFT_STICK, 0.0, 0.0);
    frame(&mut game)?;
    game.screen().pad(Pad::DPAD_DOWN);
    frame(&mut game)?;
    game.screen().pad(Pad::SOUTH);
    frame(&mut game)?;
    game.step()?;
    assert_eq!(game.get::<Transform2d>(hero)?.position, still);
    // From Resume, the stick moved focus once and the D-pad once more: Quit.
    assert_eq!(probe.lock().expect("pad probe").chosen, ["Quit"]);
    assert!(game.screen().has_text("Paused"));

    game.screen().pad(Pad::EAST);
    frame(&mut game)?;
    assert!(!game.screen().has_text("Paused"));
    game.screen().pad_stick(Pad::LEFT_STICK, 1.0, 0.0);
    frame(&mut game)?;
    game.step()?;
    assert_ne!(game.get::<Transform2d>(hero)?.position, still);
    Ok(())
}

#[test]
fn the_device_and_prompts_follow_the_last_input() -> Result {
    let probe = Shared::default();
    let mut game = start(&probe, None)?;
    assert_eq!(probe.lock().expect("pad probe").device, Some(Device::Keys));
    assert_eq!(
        game.screen().prompts(),
        [(Device::Keys, "Space".to_owned())]
    );
    game.screen().pad(Pad::NORTH);
    frame(&mut game)?;
    assert_eq!(probe.lock().expect("pad probe").device, Some(Device::Pad));
    assert_eq!(game.screen().prompts(), [(Device::Pad, "A".to_owned())]);
    // A stick resting inside its dead zone is no switch back.
    game.screen().pad_stick(Pad::LEFT_STICK, 0.1, 0.0);
    frame(&mut game)?;
    assert_eq!(probe.lock().expect("pad probe").device, Some(Device::Pad));
    tap(&mut game, Key::Q)?;
    assert_eq!(probe.lock().expect("pad probe").device, Some(Device::Keys));
    assert_eq!(
        game.screen().prompts(),
        [(Device::Keys, "Space".to_owned())]
    );
    Ok(())
}

#[test]
fn a_remapped_pad_button_is_kept_across_a_restart() -> Result {
    let scratch = Scratch::new("sdk-pad-remap");
    let file = scratch.join("settings.json");
    let probe = Shared::default();
    let mut game = start(&probe, Some(&file))?;
    tap(&mut game, Key::F3)?;
    game.screen().pad(Pad::NORTH);
    frame(&mut game)?;
    assert!(!probe.lock().expect("pad probe").listening);
    let jumps = seen(&mut game)?.jumps;
    game.screen().pad(Pad::SOUTH);
    assert_eq!(seen(&mut game)?.jumps, jumps, "south no longer jumps");
    game.screen().pad(Pad::NORTH);
    assert_eq!(seen(&mut game)?.jumps, jumps + 1, "north jumps");
    game.screen().key(Key::Space, true);
    assert_eq!(
        seen(&mut game)?.jumps,
        jumps + 2,
        "the key binding is untouched"
    );
    assert!(file.with_extension("bindings.json").exists());

    let mut reopened = start(&probe, Some(&file))?;
    reopened.screen().pad(Pad::SOUTH);
    assert_eq!(seen(&mut reopened)?.jumps, 0);
    reopened.screen().pad(Pad::NORTH);
    assert_eq!(seen(&mut reopened)?.jumps, 1);
    frame(&mut reopened)?;
    assert_eq!(reopened.screen().prompts(), [(Device::Pad, "Y".to_owned())]);
    Ok(())
}

/// Turn the look by a full right stick for a tenth of a second, or by 100 mouse points.
fn look(game: &mut thrum::TestGame, by_mouse: bool) -> Result<f64> {
    let before = seen(game)?.facing;
    if by_mouse {
        game.screen().pointer_captured(true);
        game.screen().move_pointer(100.0, 0.0);
        frame(game)?;
    } else {
        game.screen().pad_stick(Pad::RIGHT_STICK, 1.0, 0.0);
        game.screen().advance(seconds(0.1))?;
        game.screen().picture(true)?;
        game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, 0.0);
        frame(game)?;
    }
    let after = seen(game)?.facing;
    Ok(turned(after) - turned(before))
}

#[test]
fn sensitivity_and_inversion_turn_stick_and_mouse_look_and_are_kept_across_a_restart() -> Result {
    let probe = Shared::default();
    for by_mouse in [false, true] {
        let mut plain = start(&probe, None)?;
        let base = look(&mut plain, by_mouse)?;
        assert!(base.abs() > 5.0, "the look turned {base} degrees");

        let scratch = Scratch::new(if by_mouse {
            "sdk-pad-look-mouse"
        } else {
            "sdk-pad-look-stick"
        });
        let file = scratch.join("settings.json");
        let mut game = start(&probe, Some(&file))?;
        tap(&mut game, Key::F1)?;
        let scaled = look(&mut game, by_mouse)?;
        assert!(close(scaled, base * 1.4), "{scaled} is 1.4 × {base}");
        tap(&mut game, Key::F2)?;
        let inverted = look(&mut game, by_mouse)?;
        assert!(close(inverted, -base * 1.4), "{inverted} is -1.4 × {base}");

        let mut reopened = start(&probe, Some(&file))?;
        let kept = look(&mut reopened, by_mouse)?;
        assert!(close(kept, -base * 1.4), "{kept} kept -1.4 × {base}");
    }
    Ok(())
}

#[test]
fn rumble_reaches_a_connected_pad_and_nothing_without_one() -> Result {
    let probe = Shared::default();
    let mut game = start(&probe, None)?;
    game.screen().pad_connected(false);
    tap(&mut game, Key::B)?;
    assert_eq!(game.screen().rumbles().len(), 0);
    game.screen().pad_connected(true);
    tap(&mut game, Key::B)?;
    let pulses = game.screen().rumbles();
    assert_eq!(pulses.len(), 1);
    assert!((pulses[0].strength - 0.6).abs() < 1e-6 && (pulses[0].seconds - 0.15).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_pull_goes_as_far_as_its_trigger_and_all_the_way_by_a_key() -> Result {
    #[derive(Resource, Default)]
    struct Pulled(Num, Num);
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the engine supplies rule parameters"
    )]
    fn feet(pedals: Inputs<'_, Pedals>, mut pulled: ResMut<'_, Pulled>) {
        let pedals = pedals.of(Player::FIRST);
        *pulled = Pulled(*pedals.gas, *pedals.brake);
    }
    let mut game = Game::new("Pedals")
        .resource(Pulled::default())
        .scene(|scene: &mut Scene| scene.rules(feet))
        .test()?;
    game.screen().pad_connected(true);
    let mut feet = |set: &dyn Fn(&mut thrum::TestGame), gas: f32, brake: f32| -> Result {
        set(&mut game);
        game.step()?;
        let pulled = game.resource::<Pulled>()?;
        assert!(
            near(pulled.0, gas) && near(pulled.1, brake),
            "{:?} and {:?}, not {gas} and {brake}",
            pulled.0,
            pulled.1
        );
        Ok(())
    };
    feet(
        &|game| game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.4),
        0.4,
        0.0,
    )?;
    feet(&|game| game.screen().key(Key::W, true), 1.0, 0.0)?;
    feet(&|game| game.screen().key(Key::W, false), 0.4, 0.0)?;
    feet(&|game| game.screen().pad_hold(Pad::SOUTH, true), 0.4, 1.0)?;
    feet(
        &|game| game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.0),
        0.0,
        1.0,
    )
}
