use serde_json::{Value, json};

use super::dev_fixture::Game;

fn state(game: &mut Game) -> Value {
    game.oracle("snapshot")["game"].take()
}

fn group(game: &mut Game) -> Value {
    game.request(json!({
        "request": "entities", "group": {"by": "prefab", "name": "enemy"},
        "components": ["Health", "Cooldown"], "limit": 16,
    }))
}

#[test]
fn structural_and_typed_field_edits_land_at_admission_and_rewind() {
    let mut game = Game::start(true, None);
    let initial = group(&mut game);
    let entity = initial["result"][0]["entity"].clone();
    for edit in [
        json!({"request": "set_component", "entity": entity, "name": "Health", "field": ["points"], "value": 55}),
        json!({"request": "set_resource", "name": "Clock", "field": ["edited"], "value": 11}),
        json!({"request": "spawn", "prefab": "enemy"}),
        json!({"request": "despawn", "entity": entity}),
    ] {
        let before = state(&mut game);
        let earlier = group(&mut game);
        let changed = game.request(edit.clone());
        let after = state(&mut game);
        let now = group(&mut game);
        assert_eq!(changed["tick"], earlier["tick"].as_u64().unwrap() + 1);
        assert_eq!(now["tick"], changed["tick"]);
        assert_ne!(before["digest"], after["digest"]);
        match edit["request"].as_str().unwrap() {
            "set_component" => {
                assert_eq!(earlier["result"][0]["components"]["Health"]["points"], 10);
                assert_eq!(now["result"][0]["components"]["Health"]["points"], 55);
            }
            "set_resource" => {
                assert_eq!(before["edited"], 0);
                assert_eq!(after["edited"], 11);
                let read = game
                    .request(json!({"request": "resource", "name": "Clock", "field": ["edited"]}));
                assert_eq!(read["tick"], changed["tick"]);
                assert_eq!(read["result"], 11);
            }
            "spawn" => {
                assert_eq!(earlier["result"].as_array().unwrap().len(), 4);
                assert_eq!(now["result"].as_array().unwrap().len(), 5);
                assert_eq!(now["result"][4]["components"]["Cooldown"]["left"], 79);
            }
            "despawn" => {
                assert_eq!(earlier["result"][0]["entity"], entity);
                assert_eq!(now["result"].as_array().unwrap().len(), 4);
                assert!(
                    !now["result"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|row| row["entity"] == entity)
                );
            }
            _ => unreachable!(),
        }
        assert_eq!(game.oracle("rewind")["game"], before);
        assert_eq!(
            game.oracle("replay")["game"],
            after,
            "retained input re-admission"
        );
        assert_eq!(game.oracle("rewind")["game"], before);
        let repeated = game.request(edit);
        assert_eq!(repeated["tick"], changed["tick"]);
        assert_eq!(
            state(&mut game),
            after,
            "resending the same edit at its original tick"
        );
    }
}

#[test]
fn paused_edits_admit_before_marked_rules_without_advancing_game_time() {
    let mut game = Game::start(true, None);
    game.oracle("tick");
    game.request(json!({"request": "pause"}));
    let before = state(&mut game);
    let status = game.request(json!({"request": "status"}));
    let edit = game.request(json!({
        "request": "set_resource", "name": "Clock", "field": ["edited"], "value": 22,
    }));
    let after = state(&mut game);
    let read = game.request(json!({"request": "resource", "name": "Clock", "field": ["edited"]}));
    assert_eq!(edit["tick"], status["tick"].as_u64().unwrap() + 1);
    assert_eq!(read["tick"], edit["tick"]);
    assert_eq!(read["result"], 22);
    assert_eq!(
        after["seen_edited"], 22,
        "marked rule saw the edit in this tick"
    );
    assert_eq!(after["ordinary"], before["ordinary"]);
    assert_eq!(after["marked"], before["marked"].as_u64().unwrap() + 1);
    assert_eq!(after["left"], before["left"]);
    let paused = game.request(json!({"request": "status"}));
    assert_eq!(paused["result"]["game_tick"], status["result"]["game_tick"]);
    assert_eq!(paused["result"]["paused"], true);

    assert_eq!(before["speed"], 1.0);
    assert_eq!(after["seen_speed"], 1.0);
    let setting = game.request(json!({"request": "set_setting", "key": "feel.speed", "value": 6}));
    assert_eq!(setting["tick"], edit["tick"].as_u64().unwrap() + 1);
    assert_eq!(state(&mut game)["seen_speed"], 6.0);
    assert_eq!(game.oracle("rewind")["game"], after);
    assert_eq!(game.oracle("replay")["game"]["seen_speed"], 6.0);

    game.request(json!({"request": "step", "ticks": 3}));
    let stepped = game.request(json!({"request": "status"}));
    assert_eq!(stepped["result"]["paused"], true);
    assert_eq!(
        stepped["result"]["game_tick"],
        status["result"]["game_tick"].as_u64().unwrap() + 3
    );
    let resume = game.request(json!({"request": "resume"}));
    assert_eq!(resume["tick"], stepped["tick"]);
    assert_eq!(
        state(&mut game)["ordinary"],
        after["ordinary"].as_u64().unwrap() + 3
    );
    game.oracle("tick");
    assert_eq!(
        game.request(json!({"request": "status"}))["result"]["paused"],
        false
    );
}

#[test]
fn sampled_actions_match_a_device_and_local_controls_stay_on_the_screen() {
    let mut source = Game::start(true, None);
    let settings = source.settings_path();
    let mut game = Game::start(true, Some(&settings));
    for (field, edit) in [
        ("hold", json!({"kind": "hold"})),
        ("fire", json!({"kind": "press"})),
        ("move_x", json!({"kind": "steer", "x": 1.0})),
    ] {
        game.request(
            json!({"request": "input", "seat": 0, "map": "Pad", "field": field, "edit": edit}),
        );
    }
    let from_link = game.oracle("tick")["game"].take();
    let from_keys = source.oracle("key")["game"].take();
    for field in ["held", "pressed", "axis"] {
        assert_eq!(from_link[field], from_keys[field], "{field}");
    }
    assert_eq!(from_link["held"], true);
    assert_eq!(from_link["pressed"], true);
    assert_eq!(from_link["axis"], 1.0);

    let tick = game.request(json!({"request": "status"}))["tick"].take();
    let change = game.request(json!({"request": "set_setting", "key": "sun.angle", "value": 37.5}));
    assert_eq!(change["tick"], tick);
    assert_eq!(
        game.oracle("picture"),
        json!({"angle": 37.5, "panel": 37.5})
    );
    assert_eq!(state(&mut game)["digest"], from_link["digest"]);
    let reopened = Game::start(false, Some(&settings)).oracle("picture");
    assert_eq!(
        reopened,
        json!({"angle": 25.0, "panel": 25.0}),
        "what a maker tunes is never kept"
    );
}

#[test]
fn shared_and_local_link_edits_use_the_owner_of_each_control() {
    let source = Game::start(true, None);
    let path = source.settings_path();
    let mut game = Game::start(true, Some(&path));
    let owners = game.request(json!({ "request": "settings" }))["result"]["controls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|control| {
            (
                control["key"].as_str().unwrap().to_owned(),
                control["owner"].as_str().unwrap().to_owned(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(owners["options.labels"], "local");
    assert_eq!(owners["options.assist"], "shared");

    let before = state(&mut game);
    let local =
        game.request(json!({"request":"set_setting", "key":"options.labels", "value":true}));
    assert_eq!(local["tick"], 0);
    assert_eq!(
        state(&mut game),
        before,
        "the local edit must not advance any world state"
    );
    let shared =
        game.request(json!({"request":"set_setting", "key":"options.assist", "value":true}));
    assert_eq!(shared["tick"], 1);
    assert_eq!(state(&mut game)["assist"], true);
    let stored: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored["options.labels"], true, "the player's own option");
    assert!(!stored.as_object().unwrap().contains_key("options.assist"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn composite_values_are_validated_admitted_and_replayed() {
    let mut game = Game::start(true, None);
    for (field, value) in [
        (json!(["bonus"]), json!(-4)),
        (json!(["loot"]), json!({"unknown": 1})),
        (json!(["slots", "2"]), json!(4)),
        (json!(["slots"]), json!([1, 2, 3, 4, 5])),
        (json!(["wait"]), json!(-2.5)),
        (json!(["pauses"]), json!([1.5, -2.5])),
        (json!(["mode"]), json!({"$variant": "Run"})),
        (json!(["waves"]), json!([3])),
        (json!(["pair"]), json!([3, -1.5])),
    ] {
        let before = state(&mut game);
        let refused = game.exchange(json!({
            "request": "set_resource", "name": "Pack", "field": field, "value": value,
        }));
        assert_eq!(refused["tick"], 0);
        assert!(refused["error"].is_string());
        assert_eq!(state(&mut game), before);
    }
    let misspelt = game.exchange(json!({
        "request": "set_resource", "name": "Pack", "field": ["slotz"], "value": [1],
    }));
    let told = misspelt["error"].as_str().unwrap();
    assert!(told.contains("The nearest of 12 are slots"), "{told}");
    let registered = game.request(json!({
        "request": "resource", "name": "Pack", "field": ["other"],
    }))["result"]
        .take();
    assert_eq!(registered, "crate");
    let unknown = game.exchange(json!({
        "request": "set_resource", "name": "Pack", "field": ["next"], "value": "not declared",
    }));
    assert_eq!(unknown["tick"], 0);
    assert!(unknown["error"].is_string());
    for (field, value, typed, expected) in [
        (
            json!(["current"]),
            registered.clone(),
            "current",
            json!("crate"),
        ),
        (json!(["next"]), registered.clone(), "next", json!("crate")),
        (
            json!(["queued"]),
            json!([registered]),
            "queued",
            json!(["crate"]),
        ),
        (json!(["bonus"]), json!(4), "bonus", json!(4)),
        (json!(["loot"]), json!({"count": 6}), "loot", json!(6)),
        (json!(["slots", "1"]), json!(12), "slots", json!([5, 12])),
        (json!(["bonus"]), Value::Null, "bonus", Value::Null),
        (json!(["wait"]), json!(2.5), "wait", json!(2.5)),
        (
            json!(["pauses"]),
            json!([1.5, 2.5]),
            "pauses",
            json!([1.5, 2.5]),
        ),
        (
            json!(["mode"]),
            json!({"$variant": "Run", "stride": 2.5}),
            "stride",
            json!(2.5),
        ),
        (
            json!(["mode"]),
            json!({"$variant": "Walk"}),
            "stride",
            Value::Null,
        ),
        (json!(["waves"]), json!([3, 4]), "waves", json!([3, 4])),
        (json!(["pair"]), json!([7, 2.5]), "pair", json!([7, 2.5])),
        (
            json!(["slots"]),
            json!([2, 4, 6]),
            "slots",
            json!([2, 4, 6]),
        ),
    ] {
        let read = json!({"request": "resource", "name": "Pack", "field": field});
        let earlier = game.request(read.clone());
        let before = state(&mut game);
        let admitted = game.request(json!({
            "request": "set_resource", "name": "Pack", "field": field, "value": value,
        }));
        let committed = game.request(read.clone());
        assert_ne!(earlier["result"], value);
        assert_eq!(admitted["tick"], earlier["tick"].as_u64().unwrap() + 1);
        assert_eq!(committed["tick"], admitted["tick"]);
        assert_eq!(committed["result"], value);
        let after = state(&mut game);
        assert_eq!(after[typed], expected);
        assert_eq!(game.oracle("rewind")["game"], before);
        assert_eq!(game.oracle("replay")["game"], after);
        assert_eq!(game.request(read)["result"], value);
    }
}

#[test]
fn quick_taps_and_repeated_presses_match_device_edges_and_bad_seats_are_refused() {
    let mut device = Game::start(true, None);
    let mut game = Game::start(true, None);
    let input = |seat: usize, kind| {
        json!({
            "request": "input", "seat": seat, "map": "Pad", "field": "fire", "edit": {"kind": kind},
        })
    };
    let baseline = state(&mut game);
    let rejected = game.exchange(input(usize::MAX, "hold"));
    assert_eq!(rejected["tick"], 0);
    assert_eq!(rejected["error_code"], "T0401");
    assert!(
        rejected["error"]
            .as_str()
            .unwrap()
            .contains("seat is out of range")
    );
    assert_eq!(state(&mut game), baseline);
    for kind in ["hold", "hold", "release"] {
        assert_eq!(game.request(input(0, kind))["tick"], 0);
    }
    let linked = game.oracle("tick");
    let sampled = device.oracle("tap");
    for key in ["pressed", "fire_held", "fire_presses"] {
        assert_eq!(linked["game"][key], sampled["game"][key], "{key}");
    }
    assert_eq!(linked["game"]["pressed"], true);
    assert_eq!(linked["game"]["fire_held"], false);
    assert_eq!(linked["game"]["fire_presses"], 1);
    game.oracle("tick");
    device.oracle("tick");
    for kind in ["press", "press"] {
        game.request(input(0, kind));
    }
    let linked = game.oracle("tick");
    let sampled = device.oracle("double_tap");
    assert_eq!(linked["game"]["fire_presses"], 2);
    assert_eq!(
        linked["game"]["fire_presses"],
        sampled["game"]["fire_presses"]
    );
    assert_eq!(linked["game"]["fire_held"], true);
    let expired = game.oracle("tick");
    assert_eq!(expired["game"]["fire_held"], false);
    assert_eq!(expired["game"]["fire_presses"], 0);

    // Releasing a pulse still leaves its edge, but the sampled button is up.
    device.oracle("tick");
    game.request(input(0, "press"));
    game.request(input(0, "release"));
    let linked = game.oracle("tick");
    let keys = device.oracle("tap");
    assert_eq!(linked["game"], keys["game"]);
    assert_eq!(linked["game"]["fire_presses"], 1);
    assert_eq!(linked["game"]["fire_held"], false);
}

#[test]
fn button_edges_follow_the_presser_screen_across_pause_and_resume() {
    let mut device = Game::start(true, None);
    let mut game = Game::start(true, None);
    let input = |kind| {
        json!({
            "request": "input", "seat": 0, "map": "Pad", "field": "fire", "edit": {"kind": kind},
        })
    };
    let pause = json!({"request": "pause"});
    let resume = json!({"request": "resume"});
    let step = json!({"request": "step", "ticks": 1});
    // The link refuses what a paused screen would ignore, and keeps nothing of it.
    let refused = |game: &mut Game, kind| {
        let told = game.exchange(input(kind));
        assert_eq!(told["error_code"], "T0401", "{told}");
        assert!(
            told["error"].as_str().unwrap().contains("`ticks`"),
            "{told}"
        );
    };
    let paused_tap = |game: &mut Game, device: &mut Game| {
        refused(game, "hold");
        game.request(input("release"));
        device.oracle("fire_down");
        device.oracle("fire_up");
    };
    let tap = |game: &mut Game, device: &mut Game| {
        game.request(input("hold"));
        game.request(input("release"));
        device.oracle("fire_down");
        device.oracle("fire_up");
    };
    let paired = |game: &mut Game, device: &mut Game, command: &Value| {
        let linked = game.request(command.clone());
        let keys = device.request(command.clone());
        assert_eq!(linked["tick"], keys["tick"]);
        let sampled = state(game);
        assert_eq!(sampled, state(device));
        sampled
    };

    paired(&mut game, &mut device, &pause);
    paused_tap(&mut game, &mut device);
    refused(&mut game, "press");
    paired(&mut game, &mut device, &resume);
    assert_eq!(paired(&mut game, &mut device, &step)["fire_presses"], 0);

    paired(&mut game, &mut device, &pause);
    paused_tap(&mut game, &mut device);
    assert_eq!(paired(&mut game, &mut device, &step)["fire_presses"], 0);
    refused(&mut game, "hold");
    device.oracle("fire_down");
    paired(&mut game, &mut device, &resume);
    // Repeating a held key cannot re-arm a down that was ignored in pause.
    device.oracle("fire_down");
    let held = paired(&mut game, &mut device, &step);
    assert_eq!(held["fire_presses"], 0);
    assert_eq!(held["fire_held"], false);
    device.oracle("fire_up");
    tap(&mut game, &mut device);
    assert_eq!(paired(&mut game, &mut device, &step)["fire_presses"], 1);

    // An edge made in play just before pause is not lost.
    tap(&mut game, &mut device);
    paired(&mut game, &mut device, &pause);
    paired(&mut game, &mut device, &resume);
    assert_eq!(paired(&mut game, &mut device, &step)["fire_presses"], 1);
    assert_eq!(paired(&mut game, &mut device, &step)["fire_presses"], 0);
}

#[test]
fn per_player_edits_admit_only_the_value_of_an_occupied_seat() {
    let mut game = Game::start(true, None);
    let catalog = game.request(json!({"request":"catalog"}));
    let name = catalog["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["name"])
        .find(|name| name.as_str().unwrap().contains("::PerPlayer<"))
        .unwrap();
    let paused = game.request(json!({"request":"pause"}));
    let original = state(&mut game);
    for field in [
        json!(["1", "value", "points"]),
        json!(["0", "player", "stay"]),
    ] {
        let refusal = game.exchange(json!({
            "request": "set_resource", "name": name, "field":field, "value": 8
        }));
        assert!(refusal["error"].is_string());
        assert_eq!(refusal["tick"], paused["tick"]);
        assert_eq!(state(&mut game), original);
    }
    let field = json!(["0", "value", "points"]);
    let edit =
        game.request(json!({"request": "set_resource", "name":name, "field":field, "value":8}));
    let written = state(&mut game);
    assert_eq!(written["score"], 8);
    assert_eq!(edit["tick"], paused["tick"].as_u64().unwrap() + 1);
    let read = game.request(json!({"request": "resource", "name":name, "field":field}));
    assert_eq!(read["tick"], edit["tick"]);
    assert_eq!(read["result"], 8);
    assert_eq!(game.oracle("rewind")["game"], original);
    assert_eq!(game.oracle("replay")["game"], written);
}

#[test]
fn link_and_keys_match_while_inactive_returning_to_play_and_steering_during_pause() {
    let mut device = Game::start(true, None);
    let mut linked = Game::start(true, None);
    let controls = |linked: &mut Game, device: &mut Game, down| {
        let kind = if down { "hold" } else { "release" };
        let direction = i32::from(down);
        for (field, edit) in [
            ("fire", json!({"kind": kind})),
            ("move_x", json!({"kind": "steer", "x": direction})),
        ] {
            linked.request(json!({
                "request": "input", "seat": 0, "map": "Pad", "field": field, "edit": edit,
            }));
        }
        device.oracle(if down { "fire_down" } else { "fire_up" });
        device.oracle(if down { "axis_down" } else { "axis_up" });
    };
    let paired = |linked: &mut Game, device: &mut Game, step| {
        let link = linked.oracle(step)["game"].take();
        assert_eq!(link, device.oracle(step)["game"], "{step}");
        link
    };
    let check = |sample: &Value, active| {
        assert_eq!(sample["fire_held"], active);
        assert_eq!(sample["fire_presses"], u8::from(active));
        assert_eq!(sample["axis"], f64::from(u8::from(active)));
    };

    paired(&mut linked, &mut device, "shop");
    controls(&mut linked, &mut device, true);
    check(&paired(&mut linked, &mut device, "tick"), false);
    paired(&mut linked, &mut device, "room");
    controls(&mut linked, &mut device, true);
    check(&paired(&mut linked, &mut device, "tick"), false);
    controls(&mut linked, &mut device, false);
    controls(&mut linked, &mut device, true);
    check(&paired(&mut linked, &mut device, "tick"), true);
    paired(&mut linked, &mut device, "shop");
    check(&paired(&mut linked, &mut device, "tick"), false);
    paired(&mut linked, &mut device, "room");
    check(&paired(&mut linked, &mut device, "tick"), false);

    controls(&mut linked, &mut device, false);
    for game in [&mut linked, &mut device] {
        game.request(json!({"request": "pause"}));
    }
    device.oracle("fire_down");
    device.oracle("axis_down");
    for game in [&mut linked, &mut device] {
        game.request(json!({"request": "step", "ticks": 1}));
    }
    assert_eq!(state(&mut linked), state(&mut device));
    for game in [&mut linked, &mut device] {
        game.request(json!({"request": "resume"}));
    }
    check(&paired(&mut linked, &mut device, "tick"), false);
    controls(&mut linked, &mut device, false);
    controls(&mut linked, &mut device, true);
    check(&paired(&mut linked, &mut device, "tick"), true);
}

#[test]
fn registered_world_names_round_trip_and_unknown_content_is_refused_before_admission() {
    let mut game = Game::start(true, None);
    let read = |field| json!({"request": "resource", "name": "Names", "field": [field]});
    let edit = |field, value| {
        json!({
            "request": "set_resource", "name": "Names", "field": [field], "value": value,
        })
    };
    let before = game.oracle("names");
    let refused = game.exchange(edit("item", json!(0)));
    assert_eq!(refused["tick"], 0);
    assert_eq!(refused["error_code"], "T0602");
    assert_eq!(game.oracle("names"), before);
    for (field, source, new) in [
        ("mark", "other_mark", json!(true)),
        ("part", "other_part", json!(true)),
        ("item", "other_item", json!(7)),
    ] {
        let baseline = game.oracle("names");
        let old = game.request(read(field));
        let copy = game.request(read(source))["result"].take();
        let reply = game.request(edit(field, copy.clone()));
        let committed = game.request(read(field));
        assert_eq!(reply["tick"], old["tick"].as_u64().unwrap() + 1);
        assert_eq!(committed["tick"], reply["tick"]);
        assert_eq!(committed["result"], copy);
        let after = game.oracle("names");
        assert_eq!(after[field], new);
        game.oracle("rewind");
        assert_eq!(game.oracle("names"), baseline);
        game.oracle("replay");
        assert_eq!(game.oracle("names"), after);
    }
}

#[test]
fn linked_buttons_and_physical_bindings_combine_until_the_last_release() {
    let mut keys = Game::start(true, None);
    let mut linked = Game::start(true, None);
    let input = |kind| {
        json!({
            "request": "input", "seat": 0, "map": "Pad", "field": "fire", "edit": {"kind": kind},
        })
    };
    for (physical, second_key, edits, held, released, presses) in [
        ("fire_down", "", &[][..], true, false, 1),
        ("", "second_fire_down", &["hold"], true, false, 1),
        ("", "second_fire_up", &["release"], true, false, 0),
        ("", "tap_second_fire", &["press", "release"], true, false, 1),
        ("", "second_fire_down", &["hold"], true, false, 1),
        ("fire_up", "", &[], true, false, 0),
        ("", "second_fire_up", &["release"], false, true, 0),
        ("", "", &[], false, false, 0),
        ("", "second_fire_down", &["hold"], true, false, 1),
        ("fire_down", "second_fire_up", &["release"], true, false, 1),
        ("fire_up", "", &[], false, true, 0),
    ] {
        if !physical.is_empty() {
            keys.oracle(physical);
            linked.oracle(physical);
        }
        if !second_key.is_empty() {
            keys.oracle(second_key);
        }
        for kind in edits {
            linked.request(input(kind));
        }
        let physical = keys.oracle("tick")["game"].take();
        let remote = linked.oracle("tick")["game"].take();
        assert_eq!(
            remote, physical,
            "keys and link must commit the same digests"
        );
        assert_eq!(remote["fire_held"], held);
        assert_eq!(remote["fire_released"], released);
        assert_eq!(remote["fire_presses"], presses);
    }
}

#[test]
fn asset_handles_round_trip_through_plain_optional_and_bounded_list_edits() {
    let mut game = Game::start(true, None);
    let rows = game.request(json!({
        "request": "entities", "group": {"by": "component", "name": "Sprite"},
        "components": ["Sprite"], "limit": 2,
    }));
    let entity = &rows["result"][0]["entity"];
    let source = &rows["result"][1]["components"]["Sprite"];
    let frame = source["asset"].clone();
    let clip = source["clip"].clone();
    assert!(frame.is_string() && clip.is_string() && frame != clip);
    let read = |field| json!({"request": "entity", "entity": entity, "components": ["Sprite"], "field": [field]});
    let edit = |field, value| json!({"request": "set_component", "entity": entity, "name": "Sprite", "field": [field], "value": value});
    let list = |value| json!({"request": "set_resource", "name": "AnimationSet", "field": ["clips"], "value": value});

    let original = game.oracle("animations");
    for invalid in [edit("asset", json!(false)), list(json!([clip, clip, clip]))] {
        let reply = game.exchange(invalid);
        assert_eq!(reply["error_code"], "T0401");
        assert_eq!(reply["tick"], 0);
        assert_eq!(game.oracle("animations"), original);
    }
    let idle = rows["result"][0]["components"]["Sprite"]["asset"].clone();
    for (read, edit, old, new, typed, expected) in [
        (
            read("asset"),
            edit("asset", frame.clone()),
            idle,
            frame,
            "frame",
            json!(true),
        ),
        (
            read("clip"),
            edit("clip", clip.clone()),
            Value::Null,
            clip.clone(),
            "animated",
            json!(true),
        ),
        (
            json!({"request": "resource", "name": "AnimationSet", "field": ["clips"]}),
            list(json!([clip])),
            json!([]),
            json!([clip]),
            "clips",
            json!([true]),
        ),
    ] {
        let before = game.oracle("animations");
        let earlier = game.request(read.clone());
        assert_eq!(earlier["result"], old);
        let admitted = game.request(edit.clone());
        assert_eq!(admitted["tick"], earlier["tick"].as_u64().unwrap() + 1);
        let committed = game.request(read.clone());
        assert_eq!(committed["tick"], admitted["tick"]);
        assert_eq!(committed["result"], new);
        let after = game.oracle("animations");
        assert_eq!(after[typed], expected);
        assert_ne!(after["digest"], before["digest"]);
        game.oracle("rewind");
        assert_eq!(game.oracle("animations"), before);
        assert_eq!(game.request(read.clone())["result"], old);
        game.oracle("replay");
        assert_eq!(game.oracle("animations"), after);
        assert_eq!(game.request(read.clone())["result"], new);
        game.oracle("rewind");
        assert_eq!(game.request(edit)["tick"], admitted["tick"]);
        assert_eq!(game.oracle("animations"), after);
        assert_eq!(game.request(read)["result"], new);
    }
}

#[test]
fn linked_zero_turns_matches_the_mouse_and_only_release_restores_its_heading() {
    let input =
        |edit| json!({"request": "input", "seat": 0, "map": "Pad", "field": "aim", "edit": edit});
    for turns in [-0.0, 0.0, 1.0] {
        let mut mouse = Game::start(true, None);
        let mut linked = Game::start(true, None);
        for game in [&mut mouse, &mut linked] {
            game.oracle("pointer_right");
        }
        let before = mouse.oracle("tick")["game"].take();
        assert_eq!(before["facing"], json!([0, 1]));
        assert_eq!(linked.oracle("tick")["game"], before);

        mouse.oracle("pointer_left");
        linked.request(input(json!({"kind": "steer", "x": turns})));
        let turned = mouse.oracle("tick")["game"].take();
        assert_eq!(turned["facing"], json!([1, 0]));
        assert_eq!(linked.oracle("tick")["game"], turned, "{turns} turns");
        assert_eq!(linked.oracle("rewind")["game"], before);
        assert_eq!(linked.oracle("replay")["game"], turned);

        // The linked heading stays at zero even while the mouse is still at 90°.
        assert_eq!(linked.oracle("tick")["game"], mouse.oracle("tick")["game"]);
        linked.request(input(json!({"kind": "release"})));
        mouse.oracle("pointer_right");
        let released = mouse.oracle("tick")["game"].take();
        assert_eq!(released["facing"], json!([0, 1]));
        assert_eq!(linked.oracle("tick")["game"], released);
    }
}

#[test]
fn linked_absolute_heading_matches_the_mouse_across_context_and_pause() {
    let mut mouse = Game::start(true, None);
    let mut linked = Game::start(true, None);
    let aim = |linked: &mut Game, turns| {
        linked.request(json!({
            "request": "input", "seat": 0, "map": "Pad", "field": "aim",
            "edit": {"kind": "steer", "x": turns},
        }));
    };
    let paired = |linked: &mut Game, mouse: &mut Game, command| {
        let linked = linked.oracle(command)["game"].take();
        assert_eq!(linked, mouse.oracle(command)["game"], "{command}");
        linked
    };
    // The linked game must have no physical heading to fall back to.
    mouse.oracle("pointer_right");
    aim(&mut linked, 0.25);
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([0, 1])
    );
    paired(&mut linked, &mut mouse, "shop");
    // Requests received while this map has no active binding must not reappear.
    aim(&mut linked, 0.0);
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([1, 0]),
        "the heading is sampled as idle outside its context"
    );
    paired(&mut linked, &mut mouse, "room");
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([0, 1])
    );

    aim(&mut linked, 0.5);
    mouse.oracle("pointer_right");
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([-1, 0])
    );

    for game in [&mut mouse, &mut linked] {
        game.request(json!({"request": "pause"}));
    }
    let paused = state(&mut linked);
    aim(&mut linked, 0.0);
    aim(&mut linked, 0.75);
    mouse.oracle("pointer_right");
    assert_eq!(state(&mut linked), paused, "input alone does not step time");
    assert_eq!(state(&mut mouse), paused);
    for game in [&mut mouse, &mut linked] {
        game.request(json!({"request": "resume"}));
    }
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([0, -1])
    );

    aim(&mut linked, 0.0);
    mouse.oracle("pointer_right");
    let committed = paired(&mut linked, &mut mouse, "tick");
    assert_eq!(committed["facing"], json!([1, 0]));
    linked.oracle("rewind");
    assert_eq!(linked.oracle("replay")["game"], committed);

    mouse.oracle("pointer_right");
    aim(&mut linked, 0.25);
    paired(&mut linked, &mut mouse, "tick");
    for game in [&mut mouse, &mut linked] {
        game.request(json!({"request": "pause"}));
    }
    mouse.oracle("pointer_right");
    aim(&mut linked, 0.5);
    paired(&mut linked, &mut mouse, "shop");
    for game in [&mut mouse, &mut linked] {
        game.request(json!({"request": "resume"}));
    }
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([1, 0])
    );
    paired(&mut linked, &mut mouse, "room");
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([-1, 0]),
        "a turn made during pause is still the latest heading after the shop"
    );

    paired(&mut linked, &mut mouse, "shop");
    paired(&mut linked, &mut mouse, "tick");
    linked.request(json!({
        "request": "input", "seat": 0, "map": "Pad", "field": "aim",
        "edit": {"kind": "release"},
    }));
    paired(&mut linked, &mut mouse, "room");
    mouse.oracle("pointer_left");
    mouse.oracle("pointer_left");
    assert_eq!(
        paired(&mut linked, &mut mouse, "tick")["facing"],
        json!([1, 0]),
        "an explicit release while inactive clears the saved heading"
    );
}

#[test]
fn a_linked_aim_steers_its_yaw_and_pitch_in_turns_within_its_limits() {
    let mut game = Game::start(true, None);
    let look = |game: &mut Game, edit| {
        game.request(json!({
            "request": "input", "seat": 0, "map": "Pad", "field": "look", "edit": edit,
        }));
        game.oracle("tick")["game"]["look"].take()
    };
    let steered = look(&mut game, json!({"kind": "steer", "x": 0.25, "y": 0.0}));
    assert_eq!(steered, json!([-100, 0, 0]));
    let lifted = look(&mut game, json!({"kind": "steer", "x": 0.0, "y": -0.2}));
    assert_eq!(
        lifted,
        json!([0, -71, -71]),
        "the pitch stops at 45 degrees"
    );
    // Unlike a heading, it holds still while its context is away.
    game.oracle("shop");
    assert_eq!(game.oracle("tick")["game"]["look"], lifted);
    game.oracle("room");
    let released = look(&mut game, json!({"kind": "release"}));
    assert_eq!(released, json!([0, 0, -100]));
}

#[test]
fn explicitly_timed_steering_waits_for_and_expires_after_a_game_tick() {
    let mut game = Game::start(true, None);
    game.request(json!({"request": "pause"}));
    let mut steer = json!({
        "request": "input", "seat": 0, "map": "Pad", "field": "move_x",
        "edit": {"kind": "steer", "x": 1},
    });
    // Without its length it is refused, and does not stand in the way of the timed one.
    let told = game.exchange(steer.clone());
    assert!(
        told["error"].as_str().unwrap().contains("`ticks`"),
        "{told}"
    );
    steer["ticks"] = 1.into();
    game.request(steer);
    assert_eq!(state(&mut game)["axis"], 0.0);
    game.request(json!({"request": "step", "ticks": 1}));
    assert_eq!(state(&mut game)["axis"], 1.0);
    game.request(json!({"request": "step", "ticks": 1}));
    assert_eq!(state(&mut game)["axis"], 0.0);
}
