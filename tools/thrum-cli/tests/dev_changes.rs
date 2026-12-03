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
    assert_eq!(reopened, json!({"angle": 37.5, "panel": 37.5}));
    std::fs::remove_file(settings).expect("clean the settings fixture");
}
