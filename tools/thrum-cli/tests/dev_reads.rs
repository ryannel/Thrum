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
