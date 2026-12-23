use serde_json::json;

use super::dev_fixture::Game;

#[test]
fn groups_fields_and_watches_read_only_the_last_committed_world() {
    let mut game = Game::start(true, None);
    let start = game.oracle("snapshot");
    let group = |by, name, limit| {
        json!({
            "request": "entities", "group": {"by": by, "name": name},
            "components": ["Health", "Cooldown"], "limit": limit,
        })
    };
    let by_prefab = game.request(group("prefab", "enemy", 16));
    let by_component = game.request(group("component", "Cooldown", 16));
    assert_eq!(
        by_prefab,
        json!({
            "id": by_prefab["id"], "tick": by_component["tick"], "result": by_component["result"],
        })
    );
    assert_eq!(by_prefab["tick"], 0);
    let crowd = by_prefab["result"].as_array().expect("crowd rows");
    assert_eq!(crowd.len(), 4);
    for (row, expected) in crowd
        .iter()
        .zip(start["game"]["entities"].as_array().unwrap())
    {
        assert_eq!(row["components"]["Health"]["points"], expected["points"]);
        assert_eq!(row["components"]["Cooldown"]["left"], expected["left"]);
    }
    let bounded = game.request(group("prefab", "enemy", 2));
    assert_eq!(bounded["result"].as_array().unwrap().len(), 2);
    let bounded = game.request(group("component", "Cooldown", 0));
    assert_eq!(bounded["result"], json!([]));
    let entity = &crowd[0]["entity"];
    let read = game.request(json!({
        "request": "entity", "entity": entity, "components": ["Cooldown"],
    }));
    assert_eq!(read["tick"], 0);
    assert_eq!(
        read["result"]["components"],
        json!({
            "Cooldown": {"left": start["game"]["entities"][0]["left"], "limit": start["game"]["entities"][0]["limit"]},
        })
    );
    let selected = game.request(json!({
        "request": "entity", "entity": entity, "components": ["Cooldown"], "field": ["limit"],
    }));
    assert_eq!(selected["tick"], 0);
    assert_eq!(selected["result"], start["game"]["entities"][0]["limit"]);
    let nested = game.request(json!({
        "request": "entity", "entity": crowd[1]["entity"], "components": ["Transform2d"],
        "field": ["position", "x"],
    }));
    assert_eq!(nested["tick"], 0);
    assert_eq!(nested["result"], start["game"]["entities"][1]["x"]);
    let bad_path = game.exchange(json!({
        "request": "entity", "entity": entity, "components": ["Cooldown"], "field": ["missing"],
    }));
    assert_eq!(bad_path["tick"], 0);
    assert!(bad_path["error"].is_string());
    for (field, expected) in [
        (json!(["slots"]), &start["game"]["slots"]),
        (json!(["slots", "1"]), &start["game"]["slots"][1]),
    ] {
        let read = game.request(json!({"request": "resource", "name": "Pack", "field": field}));
        assert_eq!(read["tick"], 0);
        assert_eq!(&read["result"], expected);
    }
    let missing =
        game.exchange(json!({"request":"resource", "name": "Pack", "field": ["slots", "2"]}));
    assert_eq!(missing["tick"], 0);
    assert!(missing["error"].is_string(), "capacity is not occupancy");
    let resource =
        game.request(json!({"request": "resource", "name": "Clock", "field": ["ordinary"]}));
    assert_eq!(resource["tick"], 0);
    assert_eq!(resource["result"], start["game"]["ordinary"]);
    assert_eq!(start["game"]["digest"], start["twin"]["digest"]);

    let watch = game.request(json!({
        "request": "watch_entity", "entity": entity, "components": ["Cooldown"],
    }));
    assert_eq!(watch["tick"], 0);
    let field_watch = game.request(json!({
        "request": "watch_entity", "entity": entity, "components": ["Cooldown"], "field": ["left"],
    }));
    assert_eq!(field_watch["tick"], 0);
    for tick in 1..=10 {
        let state = game.oracle("tick");
        let events = game.drain_events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1]["id"], field_watch["id"]);
        assert_eq!(events[1]["tick"], tick);
        assert_eq!(events[1]["result"], state["game"]["entities"][0]["left"]);
        assert_eq!(events[0]["id"], watch["id"]);
        assert_eq!(events[0]["event"], "entity");
        assert_eq!(events[0]["tick"], tick);
        assert_eq!(
            events[0]["result"]["components"]["Cooldown"]["left"],
            state["game"]["entities"][0]["left"]
        );
        assert_eq!(state["game"]["digest"], state["twin"]["digest"]);
    }
    game.request(json!({"request": "stop", "subscription": watch["id"]}));
    game.request(json!({"request": "stop", "subscription": field_watch["id"]}));
    let state = game.oracle("tick");
    assert_eq!(game.drain_events(), Vec::<serde_json::Value>::new());
    assert_eq!(state["game"]["digest"], state["twin"]["digest"]);

    let paused = game.request(json!({"request": "pause"}));
    let state = game.oracle("twin_pause");
    let resource =
        game.request(json!({"request": "resource", "name": "Clock", "field": ["ordinary"]}));
    assert_eq!(resource["tick"], paused["tick"]);
    assert_eq!(resource["result"], state["game"]["ordinary"]);
    assert_eq!(game.oracle("snapshot")["game"], state["game"]);
    assert_eq!(state["game"]["digest"], state["twin"]["digest"]);
}

#[test]
fn bounded_groups_keep_spawn_order_after_slot_reuse() {
    let mut game = Game::start(true, None);
    let group = |by, name, limit| {
        json!({
            "request": "entities", "group": {"by": by, "name": name}, "components": ["Health"],
            "limit": limit,
        })
    };
    let oldest = game.request(group("prefab", "enemy", 1))["result"][0]["entity"].take();
    let removed = game.request(json!({"request":"despawn", "entity": oldest}));
    let spawned = game.request(json!({"request":"spawn", "prefab":"enemy"}));
    assert_eq!(spawned["tick"], removed["tick"].as_u64().unwrap() + 1);
    let state = game.oracle("snapshot");
    let game_state = &state["game"];
    let oracle: Vec<_> = game_state["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["points"].clone())
        .collect();
    assert_eq!(oracle, [11, 12, 13, 10].map(serde_json::Value::from));

    for (by, name) in [("prefab", "enemy"), ("component", "Health")] {
        for bound in [0, 1, 3, 5] {
            let reply = game.request(group(by, name, bound));
            assert_eq!(reply["tick"], spawned["tick"]);
            let selected: Vec<_> = reply["result"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| {
                    assert_ne!(row["entity"], oldest);
                    row["components"]["Health"]["points"].clone()
                })
                .collect();
            assert_eq!(selected, &oracle[..bound.min(oracle.len())]);
        }
    }
    assert_eq!(game.oracle("snapshot")["game"], state["game"]);
}

#[test]
fn per_player_reads_project_the_committed_value_of_an_occupied_seat() {
    let mut game = Game::start(true, None);
    let state = game.oracle("tick");
    let score = &state["game"]["score"];
    assert_eq!(*score, 1);
    let catalog = game.request(json!({"request":"catalog"}));
    let name = catalog["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["name"])
        .find(|name| name.as_str().unwrap().contains("::PerPlayer<"))
        .unwrap();
    let whole = game.request(json!({"request":"resource", "name":name}));
    assert_eq!(whole["tick"], 1);
    assert_eq!(
        whole["result"],
        json!({"0": {"player": {"seat": 0, "stay": 1}, "value": {"points": score}}, "departed": []})
    );
    let field = game.request(json!({
        "request":"resource", "name":name, "field":["0","value","points"],
    }));
    assert_eq!(field["tick"], whole["tick"]);
    assert_eq!(&field["result"], score);
    let absent = game.exchange(json!({
        "request":"resource", "name":name, "field":["1","value","points"],
    }));
    assert_eq!(absent["tick"], whole["tick"]);
    assert!(absent["error"].is_string());
    assert_eq!(game.oracle("snapshot")["game"], state["game"]);
}

#[test]
fn active_scene_entry_is_discoverable_and_read_only() {
    let mut game = Game::start(true, None);
    let initial = game.oracle("scene");
    let catalog = game.request(json!({"request": "catalog"}));
    let resources = catalog["result"]["resources"].as_array().unwrap();
    let room = resources
        .iter()
        .map(|row| &row["name"])
        .find(|name| name.as_str().unwrap().ends_with("::Room"))
        .unwrap();
    let field = json!({"request": "resource", "name": room, "field": ["number"]});
    let read = game.request(field.clone());
    assert_eq!(read["tick"], 0);
    assert_eq!(read["result"], initial["room"]);
    let refused = game.exchange(json!({
        "request": "set_resource", "name": room, "field": ["number"], "value": 44,
    }));
    assert_eq!(refused["tick"], 0);
    assert!(refused["error"].as_str().unwrap().contains("read-only"));
    assert_eq!(game.oracle("scene"), initial);

    game.request(json!({
        "request": "set_resource", "name": "Travel", "field": ["shopping"], "value": true,
    }));
    let missing = game.exchange(field);
    assert_eq!(missing["tick"], 1);
    assert!(missing["error"].is_string());
    let active = game.oracle("scene");
    let read = game.request(json!({"request": "resource", "name": "Shop"}));
    assert_eq!(read["tick"], 1);
    assert_eq!(read["result"], json!({"number": active["shop"]}));
    let catalog = game.request(json!({"request": "catalog"}));
    let resources = catalog["result"]["resources"].as_array().unwrap();
    assert!(resources.iter().all(|row| row["name"] != *room));
    assert!(
        resources
            .iter()
            .any(|row| row["name"].as_str().unwrap().ends_with("::Shop"))
    );
    assert_eq!(game.oracle("scene"), active);
}

#[test]
fn departed_value_has_the_typed_lifetime_and_player_identity() {
    let mut game = Game::start(true, None);
    let departure = game.oracle("depart");
    let catalog = game.request(json!({"request":"catalog"}));
    let name = catalog["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["name"])
        .find(|name| name.as_str().unwrap().contains("::PerPlayer<"))
        .unwrap();
    let whole = json!({"request": "resource", "name": name});
    let read = game.request(whole.clone());
    assert_eq!(read["tick"], 2);
    assert_eq!(
        read["result"]["departed"],
        json!([
            {"player": {"seat": departure["seat"], "stay": 1}, "value": {"points": departure["score"]}}
        ])
    );
    assert_eq!(departure["score"], 31);
    assert!(read["result"].get("1").is_none());
    let value = game.request(json!({
        "request": "resource", "name": name, "field": ["departed", "0", "value", "points"],
    }));
    assert_eq!(value["tick"], 2);
    assert_eq!(value["result"], departure["score"]);
    let refused = game.exchange(json!({
        "request": "set_resource", "name": name, "field": ["departed", "0", "value", "points"], "value": 7,
    }));
    assert_eq!(refused["tick"], 2);
    assert!(refused["error"].is_string());
    assert_eq!(
        game.request(whole.clone()),
        json!({
            "id": refused["id"].as_u64().unwrap() + 1, "tick": 2, "result": read["result"],
        })
    );

    game.oracle("tick");
    let advanced = game.request(whole);
    assert_eq!(advanced["tick"], 3);
    assert_eq!(advanced["result"]["departed"], json!([]));
}
