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
#[derive(Actions)]
struct Pilot {
    #[bind(Pad::SOUTH)]
    armed: Button,
    #[bind(Pad::LEFT_TRIGGER)]
    accelerate: Button,
}
mod rules {
    use super::*;
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn trigger(input: Inputs<'_, Pilot>, mut score: ResMut<'_, Score>) {
        let map = input.of(Player::FIRST);
        if map.armed.held && map.accelerate.pressed {
            score.0 += 1;
        }
    }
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
    // Nor did one from then say where its actions sit or which settings had moved.
    for newer in ["actions", "moved"] {
        legacy.as_object_mut().unwrap().remove(newer);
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

#[test]
fn a_discarded_draw_never_steals_the_previous_submissions_hit_test() -> Result {
    fn changing() -> Game {
        base().scene(|scene: &mut Scene| {
            scene.each_frame(|mut ui: Ui<'_>, mut frame: Screen<'_, u32>| {
                *frame += 1;
                ui.modal("Counter", |ui| {
                    let _activated = ui.button(format!("Frame {}", *frame)).clicked();
                });
            });
        })
    }
    for discarded in [false, true] {
        let mut game = changing().test()?;
        game.start_recording()?;
        game.screen().picture(true)?;
        game.step()?;
        if discarded {
            game.screen().picture(false)?;
        }
        game.step()?;
        let report = changing().trace_input(
            game.finish_recording().unwrap(),
            2,
            Some("key:Enter"),
            [640, 480],
        )?;
        let report: Value = serde_json::from_str(&report).unwrap();
        let event = &report["routing"]["events"][0];
        assert_eq!(event["disposition"], "activated", "{report}");
        assert_eq!(event["label"], "Frame 1", "{report}");
        let controls = report["screen"]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["path"] == "controls")
            .unwrap();
        assert_eq!(controls["before"][0]["label"], "Frame 1");
        assert_eq!(
            controls["after"][0]["label"],
            if discarded { "Frame 4" } else { "Frame 3" }
        );
    }
    Ok(())
}

#[test]
fn named_screen_actions_keep_their_public_label_or_key_in_a_recording() -> Result {
    for keyed in [false, true] {
        let mut game = offered().test()?;
        game.start_recording()?;
        if keyed {
            game.screen().choose("three")?;
        } else {
            game.screen().click("Three")?;
        }
        game.step()?;
        let value = report(&mut game, offered(), None)?;
        let activated = value["routing"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["disposition"] == "activated")
            .expect("activated card");
        assert_eq!(activated["label"], "Three", "{value}");
        assert_eq!(activated["choice_key"], "three", "{value}");
        let expected = if keyed {
            serde_json::json!({"ChooseKey":"\"three\""})
        } else {
            serde_json::json!({"ClickLabel":"Three"})
        };
        assert_eq!(activated["event"], expected);
        assert_eq!(value["routing"]["replies"][0]["choice_key"], "three");
        assert_eq!(value["digest"], format!("{:016x}", game.digest()));
    }
    Ok(())
}

#[test]
fn pad_edges_distinguish_a_new_press_from_an_unrelated_held_button() -> Result {
    let mut game = play(0).test()?;
    game.start_recording()?;
    game.screen().pad_hold(Pad::SOUTH, true);
    game.screen().pad_hold(Pad::WEST, true);
    game.screen().pad_hold(Pad::SOUTH, false);
    game.step()?;
    let value = report(&mut game, play(0), Some("pad:West"))?;
    let events = value["routing"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 1, "{value}");
    assert_eq!(events[0]["sampling"], "unbound_input", "{value}");
    assert_eq!(
        value["rules"][0]["reads"][0]["bound_fields"],
        serde_json::json!([])
    );
    assert_eq!(value["digest"], format!("{:016x}", game.digest()));
    Ok(())
}

#[test]
fn a_trigger_probe_supplies_travel_and_keeps_the_other_pad_controls_held() -> Result {
    fn controls() -> Game {
        base().scene(|s: &mut Scene| {
            s.rules(rules::trigger);
        })
    }
    let initial = || -> Result<thrum::TestGame> {
        let mut game = controls().test()?;
        game.start_recording()?;
        game.screen().pad_hold(Pad::SOUTH, true);
        game.step()?;
        Ok(game)
    };
    let mut game = initial()?;
    game.step()?;
    let value = report(&mut game, controls(), Some("pad:LEFT_TRIGGER"))?;
    let mut ordinary = initial()?;
    ordinary.screen().pad_hold(Pad::LEFT_TRIGGER, true);
    ordinary.step()?;
    assert_eq!(ordinary.resource::<Score>()?.0, 1);
    assert_eq!(
        value["digest"],
        format!("{:016x}", ordinary.digest()),
        "{value}"
    );
    assert_eq!(value["routing"]["source"], "probe");
    assert_eq!(
        value["rules"][0]["reads"][0]["bound_fields"],
        serde_json::json!(["accelerate"])
    );
    Ok(())
}

#[derive(Scene, Default)]
struct Pier;
#[derive(Scene)]
struct Harbour {
    berth: u32,
}

fn book(mut ui: Ui<'_>, mut request: Request<'_>) {
    ui.modal("Pier", |ui| {
        if ui.button("Dock").clicked() {
            request.scene(Harbour { berth: 17 });
        }
    })
    .pausing();
}

fn port() -> Game {
    base()
        .scene(|scene: &mut Scene<Pier>| {
            scene.accepts::<Harbour>();
            scene.each_frame(book);
        })
        .scene(|scene: &mut Scene<Harbour>| {
            scene.each_frame(|mut ui: Ui<'_>| {
                ui.text("Welcome ashore");
            });
        })
}

#[test]
fn the_activating_frame_queues_a_typed_scene_request_and_replaces_the_modal() -> Result {
    let mut game = port().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.step()?;
    game.screen().click("Dock")?;
    game.step()?;
    assert_eq!(game.scene::<Harbour>()?.berth, 17);
    let digest = game.digest();
    let run = game.finish_recording().expect("two ticks");
    let report: Value =
        serde_json::from_str(&port().trace_input(run, 2, None, [640, 480])?).expect("JSON trace");
    assert_eq!(report["digest"], format!("{digest:016x}"));
    let route = &report["routing"];
    assert_eq!(route["events"][0]["label"], "Dock", "{report}");
    assert!(
        route["scene"]
            .as_str()
            .is_some_and(|s| s.ends_with("Harbour"))
    );
    let handler = route["handlers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["request"] == "scene")
        .expect("scene request");
    assert_eq!(handler["scene"], route["scene"]);
    assert_eq!(handler["fields"]["berth"], 17, "{handler}");
    let diff = &report["screen"]["changes"];
    for field in ["scene", "modal", "text", "controls"] {
        assert!(
            diff.as_array().unwrap().iter().any(|e| e["path"] == field),
            "{report}"
        );
    }
    assert!(diff.to_string().contains("Welcome ashore"));
    Ok(())
}

#[test]
fn replacing_a_button_press_does_not_buy_the_item_or_erase_an_independent_command() -> Result {
    fn shop(buy: bool) -> Result<thrum::TestGame> {
        let mut game = description().test()?;
        game.start_recording()?;
        game.screen().key(Key::Escape, true);
        game.screen().picture(true)?;
        game.step()?;
        assert_eq!(game.send(Buy(3)), Delivery::Queued);
        if buy {
            game.screen().click("Buy")?;
        } else {
            game.screen().picture(true)?;
        }
        game.step()?;
        Ok(game)
    }
    let mut bought = shop(true)?;
    let idle = shop(false)?;
    assert_eq!(bought.resource::<Score>()?.0, 10);
    assert_eq!(idle.resource::<Score>()?.0, 3);
    let alternative = report(&mut bought, description(), Some("click:4,4"))?;
    assert_eq!(
        alternative["routing"]["events"][0]["disposition"],
        "exclusive_modal_scrim"
    );
    assert_eq!(
        alternative["routing"]["commands"].as_array().unwrap().len(),
        1
    );
    assert_eq!(alternative["digest"], format!("{:016x}", idle.digest()));
    assert_eq!(
        alternative["recorded_digest"],
        format!("{:016x}", bought.digest())
    );
    Ok(())
}

#[test]
fn replacing_a_choice_does_not_send_the_original_offer_reply() -> Result {
    let mut game = offered().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.screen().choose("three")?;
    game.step()?;
    let alternative = report(&mut game, offered(), Some("click:4,4"))?;
    assert_eq!(alternative["routing"]["replies"], serde_json::json!([]));
    let mut idle = offered().test()?;
    idle.screen().picture(true)?;
    idle.step()?;
    assert_eq!(alternative["digest"], format!("{:016x}", idle.digest()));
    Ok(())
}

#[test]
fn replacing_a_navigation_button_does_not_keep_its_scene_request() -> Result {
    let mut game = port().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.step()?;
    game.screen().click("Dock")?;
    game.step()?;
    let alternative = report(&mut game, port(), Some("click:4,4"))?;
    assert!(alternative["routing"]["scene"].is_null());
    let mut idle = port().test()?;
    idle.screen().picture(true)?;
    idle.step()?;
    idle.screen().picture(true)?;
    idle.step()?;
    assert_eq!(alternative["digest"], format!("{:016x}", idle.digest()));
    Ok(())
}

#[test]
fn replacing_a_frame_drops_its_pause_request() -> Result {
    fn prompt() -> Game {
        base().scene(|scene: &mut Scene| {
            scene.each_frame(|mut ui: Ui<'_>, pause: Pause<'_>| {
                ui.modal("Rest", |ui| {
                    if ui.button("Hold").clicked() {
                        pause.on();
                    }
                });
            });
        })
    }
    let mut game = prompt().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.screen().click("Hold")?;
    game.step()?;
    let probe = report(&mut game, prompt(), Some("click:4,4"))?;
    let mut idle = prompt().test()?;
    idle.screen().picture(true)?;
    idle.step()?;
    assert!(probe["routing"]["pause"].is_null(), "{probe}");
    assert_ne!(idle.digest(), game.digest());
    assert_eq!(probe["digest"], format!("{:016x}", idle.digest()));
    Ok(())
}

#[test]
fn replacing_an_input_still_admits_the_previous_frames_queued_command_once() -> Result {
    fn basket() -> Game {
        base().scene(|scene: &mut Scene| {
            scene.rules(rules::buy);
            scene.each_frame(|mut ui: Ui<'_>, mut out: Outbox<'_>| {
                ui.modal("Shop", |ui| {
                    if ui.button("Pair").clicked() {
                        assert_eq!(out.send(Buy(7)), Delivery::Queued);
                        assert_eq!(out.send(Buy(11)), Delivery::Queued);
                    }
                });
            });
        })
    }
    let mut game = basket().test()?;
    game.start_recording()?;
    game.screen().picture(true)?;
    game.screen().click("Pair")?;
    game.step()?;
    assert_eq!(game.resource::<Score>()?.0, 7);
    game.step()?;
    assert_eq!(game.resource::<Score>()?.0, 18);
    let probe = report(&mut game, basket(), Some("click:4,4"))?;
    assert_eq!(probe["routing"]["commands"].as_array().unwrap().len(), 1);
    assert_eq!(probe["digest"], format!("{:016x}", game.digest()));
    Ok(())
}

#[test]
fn the_selected_picture_reports_its_own_sounds_and_repeated_rumble() -> Result {
    fn signal() -> Game {
        base().scene(|scene: &mut Scene| {
            scene.each_frame(|mut audio: Audio<'_>, mut rumble: Rumble<'_>| {
                audio.play(SoundAsset::new("bell")).volume(0.5).pitch(1.25);
                rumble.pulse(0.5, 0.1);
            });
        })
    }
    let mut game = signal().test()?;
    game.start_recording()?;
    game.screen().pad_connected(true);
    game.screen().picture(true)?;
    game.step()?;
    game.step()?;
    let run = game.finish_recording().expect("started");
    let report: Value =
        serde_json::from_str(&signal().trace_input(run, 2, None, [640, 480])?).expect("trace");
    let changes = report["screen"]["changes"].as_array().expect("changes");
    let change = |path: &str| {
        changes
            .iter()
            .find(|row| row["path"] == path)
            .expect("one-shot request")
    };
    for path in ["sounds", "rumble"] {
        let row = change(path);
        assert_eq!(row["before"], serde_json::json!([]), "{changes:?}");
        assert_eq!(row["after"].as_array().unwrap().len(), 1, "{changes:?}");
    }
    assert_eq!(change("sounds")["after"][0]["pitch"], 1.25);
    assert_eq!(change("rumble")["after"][0]["strength"], 0.5);
    assert_eq!(report["digest"], format!("{:016x}", game.digest()));
    Ok(())
}

#[test]
fn image_root_replays_the_local_menu_before_routing_the_next_press() -> Result {
    let mut before = description().test()?;
    before.step_ticks(11)?;
    let handoff = before.__take_reload_handoff()?;
    let (mut kept, restored, diagnostic, _, _) = description().__start_for_reload(&handoff)?;
    assert!(restored, "{diagnostic:?}");
    kept.start_recording()?;
    kept.screen().key(Key::Escape, true);
    kept.screen().picture(true)?;
    kept.step()?;
    kept.screen().key(Key::Enter, true);
    kept.screen().picture(true)?;
    kept.step()?;
    let run = kept
        .finish_recording()
        .expect("recording from the installed world");
    assert!(run.starts_from_image());
    let report: Value =
        serde_json::from_str(&description().trace_input(run, 13, Some("key:Enter"), [640, 480])?)
            .expect("trace");
    let event = &report["routing"]["events"][0];
    assert_eq!(report["routing"]["source"], "screen_events");
    assert_eq!(event["disposition"], "activated", "{report}");
    assert_eq!(event["label"], "Buy");
    assert_eq!(report["rules"][0]["reads"][0]["kind"], "Commands");
    assert_eq!(report["digest"], format!("{:016x}", kept.digest()));
    assert_eq!(report["digest"], report["recorded_digest"]);
    Ok(())
}

#[test]
fn touch_hides_the_submitted_highlight_without_moving_logical_focus() -> Result {
    let probe = |input: &str| -> Result<Value> {
        let mut game = description().test()?;
        game.start_recording()?;
        game.screen().key(Key::Escape, true);
        game.screen().picture(true)?;
        game.step()?;
        // Opening the modal chose the initial focus. Submit once more to
        // display its highlight, then probe outside the button.
        game.screen().picture(true)?;
        game.step()?;
        let text = description().trace_input(
            game.finish_recording().unwrap(),
            2,
            Some(input),
            [640, 480],
        )?;
        Ok(serde_json::from_str(&text).unwrap())
    };
    let click = probe("click:4,4")?;
    let touch = probe("touch:4,4")?;
    for report in [&click, &touch] {
        assert_eq!(
            report["routing"]["events"][0]["disposition"],
            "exclusive_modal_scrim"
        );
        assert_eq!(report["digest"], report["recorded_digest"]);
    }
    assert_eq!(click["screen"]["changes"], serde_json::json!([]));
    let changes = touch["screen"]["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0]["path"], "focus_highlight");
    assert!(changes[0]["after"].is_null());
    let button = &trace(Some("key:Enter"))?["routing"]["events"][0];
    let before = &changes[0]["before"];
    assert_eq!(before["node"], button["node"]);
    for i in 0..2 {
        assert_eq!(before["origin"][i], button["drawn"][i]);
        assert_eq!(before["size"][i], button["drawn"][i + 2]);
    }
    Ok(())
}

#[test]
fn the_recorded_scale_keeps_the_edge_of_a_button_interactive_in_pixels() -> Result {
    let baseline = trace(Some("key:Enter"))?;
    let button = &baseline["routing"]["events"][0];
    let mut game = description().test()?;
    game.start_recording()?;
    game.screen().key(Key::Escape, true);
    game.screen().picture(true)?;
    game.step_ticks(2)?;
    let dir = thrum_test_support::Scratch::new("scale-trace");
    let file = dir.join("shop.thrum-rec");
    game.finish_recording().unwrap().write(&file)?;
    let mut run: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let draw = run["ticks"][0]["screen_events"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find_map(|e| e["event"].get_mut("Draw"))
        .expect("recorded frame");
    assert!(draw.get("layout").is_none());
    // A 640 by 480 point safe area offset inside a 2x output.
    draw["layout"] = serde_json::json!({"scale":2,"insets":[32.0,12.0,0.0,0.0]});
    std::fs::write(&file, run.to_string()).unwrap();
    assert_eq!(description().play_recording(&file)?.digest(), game.digest());
    let at = &button["drawn"];
    let right = (at[0].as_f64().unwrap() + at[2].as_f64().unwrap() - 8.0) * 2.0;
    let mid = at[1].as_f64().unwrap() * 2.0 + at[3].as_f64().unwrap();
    let probe = format!("touch:{},{}", right + 64.0, mid + 24.0);
    let text =
        description().trace_input(thrum::Recording::read(&file)?, 2, Some(&probe), [1344, 984])?;
    let value: Value = serde_json::from_str(&text).unwrap();
    let event = &value["routing"]["events"][1];
    assert_eq!(event["disposition"], "activated", "{event}");
    assert_eq!(event["label"], "Buy");
    assert_eq!(value["routing"]["commands"][0]["fields"]["0"], 7);
    for kind in ["drawn", "hit"] {
        for i in 0..4 {
            assert_eq!(
                event[kind][i].as_f64(),
                button[kind][i]
                    .as_f64()
                    .map(|n| n * 2.0 + [64.0, 24.0, 0.0, 0.0][i]),
                "{event}"
            );
        }
    }
    for observation in run["ticks"][0]["screen_events"].as_array_mut().unwrap() {
        if let Some(draw) = observation["event"].get_mut("Draw") {
            draw["layout"]["scale"] = 0.into();
        }
    }
    std::fs::write(&file, run.to_string()).unwrap();
    let error = description()
        .trace_input(thrum::Recording::read(&file)?, 2, None, [1344, 984])
        .unwrap_err();
    assert_eq!(error.code(), "T0903");
    Ok(())
}
