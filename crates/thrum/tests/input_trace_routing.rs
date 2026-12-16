use serde_json::Value;
use thrum::{RulesModule, prelude::*};

#[derive(Command)]
struct Buy(u32);
#[derive(Resource, Default)]
struct Score(u32);
#[derive(LocalActions)]
struct Local {
    #[bind(Key::Escape)]
    menu: Button,
}
#[derive(Actions)]
struct Controls {
    #[bind(Key::Space, Pad::SOUTH, Touch::button("Jump"))]
    jump: Button,
    #[bind(Keys::WASD, Touch::stick())]
    walk: Stick,
    #[bind(Mouse::look_x(), Touch::look_x())]
    aim: Heading,
}
mod rules {
    use super::*;
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn read(input: Inputs<'_, Controls>, mut score: ResMut<'_, Score>) {
        if input.of(Player::FIRST).jump.pressed {
            score.0 += 1;
        }
    }
    pub(super) fn no_read(_: Inputs<'_, Controls>) {}
    pub(super) fn cards(mut hands: Offers<'_, u32>) {
        hands.open(Offer::to(Player::FIRST).choices([1, 3]));
    }
    pub(super) fn choose(mut hands: Offers<'_, u32>, mut score: ResMut<'_, Score>) {
        for answer in hands.accept() {
            score.0 += answer.choice;
        }
    }
    pub(super) fn buy(mut commands: Commands<'_, Buy>, mut score: ResMut<'_, Score>) {
        for (_, buy) in commands.read() {
            score.0 += buy.0;
        }
    }
}

fn base() -> thrum::NewGame {
    Game::new("Shop")
        .add(RulesModule::declared(
            module_path!(),
            "crate::input_trace_routing::rules",
            Some("shop"),
            None,
            (None, None, "it", None),
        ))
        .resource(Score::default())
}
fn description() -> Game {
    base().scene(|scene: &mut Scene| {
        scene.rules(rules::buy.even_when_paused());
        scene.each_frame(
            |mut ui: Ui<'_>,
             keys: MyInput<'_, Local>,
             mut modal: Screen<'_, bool>,
             mut out: Outbox<'_>| {
                if keys.menu.pressed {
                    *modal = !*modal;
                }
                if *modal {
                    ui.modal("Shop", |ui| {
                        if ui.button("Buy").clicked() {
                            assert_eq!(out.send(Buy(7)), Delivery::Queued);
                        }
                        let _disabled = ui.button("Locked").enabled(false).clicked();
                    })
                    .pausing();
                }
            },
        );
    })
}

fn trace(probe: Option<&str>) -> Result<Value> {
    let mut game = description().test()?;
    game.start_recording()?;
    game.screen().key(Key::Escape, true);
    game.screen().picture(true)?;
    game.step()?;
    game.step()?;
    let run = game.finish_recording().expect("started recording");
    let result = description().trace_input(run, 2, probe, [640, 480])?;
    Ok(serde_json::from_str(&result).expect("JSON trace"))
}

#[test]
fn routes_a_modal_contact_after_reconstructing_the_frame_local_write() -> Result {
    let report = trace(Some("key:Enter"))?;
    let event = &report["routing"]["events"][0];
    assert_eq!(event["disposition"], "activated", "{report}");
    assert_eq!(event["label"], "Buy");
    assert!(event["node"].is_number() && event["hit"].is_array() && event["drawn"].is_array());
    assert!(
        report["routing"]["commands"][0]["type"]
            .as_str()
            .unwrap()
            .ends_with("Buy")
    );
    assert_eq!(
        report["rules"][0]["reads"][0]["kind"], "Commands",
        "{report}"
    );
    let swallowed = trace(Some("click:4,4"))?;
    assert_eq!(
        swallowed["routing"]["events"][0]["disposition"],
        "exclusive_modal_scrim"
    );
    assert_eq!(swallowed["digest"], swallowed["recorded_digest"]);
    Ok(())
}

#[test]
fn key_and_local_write_do_not_change_recorded_authority() -> Result {
    let mut game = description().test()?;
    game.start_recording()?;
    game.screen().key(Key::Escape, true);
    game.screen().picture(true)?;
    game.step()?;
    let report =
        description().trace_input(game.finish_recording().unwrap(), 1, None, [640, 480])?;
    assert!(
        report.contains("input_read") && report.contains("screen_write"),
        "{report}"
    );
    let report: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(report["digest"], format!("{:016x}", game.digest()));
    Ok(())
}

#[test]
fn malformed_probe_and_wrong_tick_refuse() -> Result {
    assert_eq!(trace(Some("touch:NaN,2")).unwrap_err().code(), "T0903");
    let mut game = description().test()?;
    game.start_recording()?;
    assert_eq!(
        description()
            .trace_input(game.finish_recording().unwrap(), 1, None, [640, 480])
            .unwrap_err()
            .code(),
        "T0901"
    );
    Ok(())
}

fn play(mode: u8) -> Game {
    base().scene(move |scene: &mut Scene| {
        scene.rules((rules::read, rules::no_read));
        if mode == 1 {
            scene.each_frame(|mut context: Screen<'_, InputContext>| {
                *context = InputContext::new("bench");
            });
        }
        if mode == 2 {
            scene.each_frame(|pause: Pause<'_>| pause.on());
        }
    })
}

fn report(game: &mut thrum::TestGame, description: Game, probe: Option<&str>) -> Result<Value> {
    let tick = game.committed_tick();
    let run = game.finish_recording().expect("recording");
    let text = description.trace_input(run, tick, probe, [640, 480])?;
    Ok(serde_json::from_str(&text).expect("JSON trace"))
}

#[test]
fn gameplay_suppression_explains_the_active_context_pause_and_mouse_gesture() -> Result {
    for (mode, probe, reason) in [
        (0, "key:F", "unbound_input"),
        (1, "key:Space", "inactive_context"),
        (2, "key:Space", "paused_screen_ignores_new_press"),
        (0, "click:10,15", "pointer_capture_gesture"),
    ] {
        let mut game = play(mode).test()?;
        game.start_recording()?;
        game.screen().picture(true)?;
        game.step_ticks(2)?;
        let value = report(&mut game, play(mode), Some(probe))?;
        let event = &value["routing"]["events"][0];
        assert!(
            event["sampling"] == reason || event["disposition"] == reason,
            "{probe} {value}"
        );
        if mode == 1 {
            assert_eq!(event["active"], "bench");
            assert_eq!(event["required"], "play");
        }
        if mode == 2 {
            assert_eq!(value["rules"][0]["skip"], "paused");
        }
    }
    Ok(())
}

#[test]
fn multi_touch_button_stick_heading_and_actual_inputs_reads() -> Result {
    let mut game = play(0).test()?;
    game.start_recording()?;
    let screen = &mut game.screen();
    screen.touch_viewport([640.0, 480.0], [0.0; 4]);
    let [x, y] = screen.touch_button_center("Jump").unwrap();
    screen.touch_down(7, x, y);
    screen.touch_down(8, 80.0, 110.0);
    screen.touch_move(8, 170.0, 110.0);
    screen.touch_down(9, 410.0, 300.0);
    screen.touch_move(9, 490.0, 300.0);
    screen.key(Key::Right, true);
    game.step()?;
    assert_eq!(game.resource::<Score>()?.0, 1);
    let value = report(&mut game, play(0), None)?;
    let events = &value["routing"]["events"];
    assert_eq!(events[0]["widget"], "Touch::button", "{value}");
    assert_eq!(events[0]["label"], "Jump");
    assert_eq!(events[1]["widget"], "Touch::stick");
    let actions = &value["routing"]["actions"][0]["after"];
    for field in ["walk", "aim", "jump"] {
        assert!(!actions[field].is_null(), "{value}");
    }
    assert_eq!(value["rules"][0]["reads"][0]["kind"], "Inputs", "{value}");
    assert_eq!(value["rules"][1]["reads"], serde_json::json!([]));
    assert_eq!(format!("{:016x}", game.digest()), value["digest"]);
    Ok(())
}

#[test]
fn recorded_filter_keeps_other_actions_authoritative_and_pad_probe_admits_once() -> Result {
    for recorded in [true, false] {
        let mut game = play(0).test()?;
        game.start_recording()?;
        if recorded {
            game.screen().pad_hold(Pad::SOUTH, true);
            game.screen().key(Key::W, true);
        }
        game.step()?;
        let value = report(&mut game, play(0), Some("pad:South"))?;
        assert_eq!(
            value["routing"]["source"],
            if recorded { "screen_events" } else { "probe" }
        );
        assert_eq!(
            value["routing"]["events"].as_array().unwrap().len(),
            1,
            "{value}"
        );
        if !recorded {
            game = play(0).test()?;
            game.screen().pad_hold(Pad::SOUTH, true);
            game.step()?;
        }
        assert_eq!(
            format!("{:016x}", game.digest()),
            value["digest"],
            "{value}"
        );
    }
    Ok(())
}

#[test]
fn legacy_format_one_without_screen_events_preserves_every_digest() -> Result {
    let mut game = play(0).test()?;
    game.start_recording()?;
    game.screen().key(Key::Space, true);
    game.step_ticks(2)?;
    game.screen().key(Key::Space, false);
    game.step()?;
    let scratch = thrum_test_support::Scratch::new("input-trace-legacy");
    let file = scratch.join("run.thrum-rec");
    game.finish_recording().unwrap().write(&file)?;
    let mut legacy: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(legacy["format"], 1);
    assert!(legacy["ticks"][0]["screen_events"].is_array());
    for tick in legacy["ticks"].as_array_mut().unwrap() {
        tick.as_object_mut().unwrap().remove("screen_events");
    }
    std::fs::write(&file, legacy.to_string()).unwrap();
    assert_eq!(play(0).play_recording(&file)?.digest(), game.digest());
    let json = play(0).trace_input(thrum::Recording::read(file)?, 3, None, [640, 480])?;
    assert!(
        json.contains("admitted_recording") && json.contains("released"),
        "{json}"
    );
    Ok(())
}

fn offered() -> Game {
    base().scene(|scene: &mut Scene| {
        scene.on_enter(rules::cards);
        scene.rules(rules::choose);
        scene.each_frame(|mut ui: Ui<'_>, mut hand: MyOffer<'_, u32>| {
            if hand.open().is_some() {
                ui.modal("Offer", |ui| {
                    if ui.card("Three", "Choice").key("three").chosen() {
                        hand.choose(3);
                    }
                });
            }
        });
    })
}

#[test]
fn modal_offer_reply_is_attributed_to_the_accepting_rule() -> Result {
    let mut game = offered().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.screen().key(Key::Enter, true);
    game.screen().picture(true)?;
    game.step()?;
    let value = report(&mut game, offered(), None)?;
    assert_eq!(value["routing"]["events"][0]["label"], "Three", "{value}");
    assert_eq!(
        value["routing"]["replies"][0]["state"], "immediate",
        "{value}"
    );
    assert!(
        value["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["reads"][0]["kind"] == "Offers::accept"),
        "{value}"
    );
    assert_eq!(value["routing"]["events"][0]["control"], "card");
    assert!(value["routing"]["replies"][0]["choice_key"].is_string());
    assert_eq!(game.resource::<Score>()?.0, 3);
    Ok(())
}

#[test]
fn disabled_and_slid_off_contacts_stay_with_the_modal() -> Result {
    let report_enter = trace(Some("key:Enter"))?;
    let at = &report_enter["routing"]["events"][0]["drawn"];
    let mid = |i: usize| at[i].as_f64().unwrap() + at[i + 2].as_f64().unwrap() * 0.5;
    let (x, y) = (mid(0), mid(1));
    let disabled = trace(Some(&format!(
        "touch:{x},{}",
        y + at[3].as_f64().unwrap() + 8.0
    )))?;
    let event = &disabled["routing"]["events"][0];
    assert_eq!(event["disposition"], "disabled_control", "{disabled}");
    assert_eq!(event["label"], "Locked");
    #[expect(
        clippy::cast_possible_truncation,
        reason = "layout inside 640 by 480 test viewport"
    )]
    let finger = [x as f32, y as f32];
    let mut game = description().test()?;
    game.start_recording()?;
    game.screen().key(Key::Escape, true);
    game.screen().picture(true)?;
    game.screen().touch_down(1, finger[0], finger[1]);
    game.step()?;
    game.screen().touch_move(1, 2.0, 2.0);
    game.screen().touch_up(1, 2.0, 2.0);
    game.step()?;
    let slipped = report(&mut game, description(), None)?;
    assert_eq!(
        slipped["routing"]["events"][0]["disposition"], "slid_off_control",
        "{slipped}"
    );
    assert_eq!(slipped["routing"]["commands"], serde_json::json!([]));
    Ok(())
}

#[test]
fn an_older_held_contact_stays_suspended_through_the_opening_frame() -> Result {
    let mut game = description().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.screen().touch_down(23, 18.0, 13.0);
    game.step()?;
    game.screen().key(Key::Escape, true);
    game.screen().picture(true)?;
    game.step()?;
    game.screen().touch_up(23, 18.0, 13.0);
    game.step()?;
    let suspended = report(&mut game, description(), None)?;
    assert_eq!(
        suspended["routing"]["events"][0]["disposition"], "suspended_contact",
        "{suspended}"
    );
    Ok(())
}
