use serde_json::json;

use super::dev_fixture::Game;

#[test]
fn allocations_and_profiler_work_follow_active_subscriptions() {
    let mut default = Game::with_sdk_features(false, true, None);
    assert!(default.wire.is_none());
    default.oracle("tick");
    let mut plain = Game::start(false, None);
    let mut game = Game::start(true, None);
    let status = json!({"request": "status"});
    let discover = |game: &mut Game| {
        let catalog = game.request(json!({"request": "catalog"}));
        assert_eq!(catalog["result"]["prefabs"], json!(["enemy"]));
        catalog["tick"].clone()
    };
    assert_eq!(discover(&mut game), 0);
    let group = json!({
        "request": "entities", "group": {"by": "prefab", "name": "enemy"},
        "components": ["Cooldown"], "limit": 4,
    });
    let entity = game.request(group.clone())["result"][0]["entity"].take();
    assert_eq!(game.request(status.clone())["result"]["profile_work"], 0);
    assert!(game.wire.is_some());
    assert!(plain.wire.is_none());
    for _ in 0..12 {
        plain.oracle("tick");
        game.oracle("tick");
        game.request(group.clone());
        assert_eq!(game.request(status.clone())["result"]["profile_work"], 0);
    }
    let baseline = plain.oracle("allocations");
    let idle = game.oracle("allocations");
    assert_eq!(baseline, idle);

    let watcher = game
        .request(json!({"request": "watch_entity", "entity": entity, "components": ["Cooldown"]}));
    let profile = game.request(json!({"request": "watch_profile"}));
    let second = game.request(json!({"request": "watch_profile"}));
    let mut work = 0;
    for _ in 0..3 {
        game.oracle("tick");
        let after_tick = game.request(status.clone());
        let now = after_tick["result"]["profile_work"].as_u64().unwrap();
        assert_eq!(now - work, 7, "two clock reads per rule and a prefab count");
        work = now;
        let reports = std::mem::take(&mut game.events);
        assert_eq!(reports.len(), 3);
        assert_eq!(reports[0]["event"], "entity");
        for report in &reports[1..] {
            assert_eq!(report["event"], "profile");
            assert_eq!(report["tick"], after_tick["tick"]);
            assert_eq!(report["result"]["prefabs"]["enemy"], 4);
            let rules = report["result"]["rules"].as_array().unwrap();
            let names: Vec<_> = rules
                .iter()
                .map(|value| {
                    assert!(value["nanos"].is_u64(), "{value}");
                    assert!(value.get("phase").is_some(), "{value}");
                    assert_eq!(value["scene"], "()");
                    value["rule"].as_str().unwrap().rsplit("::").next().unwrap()
                })
                .collect();
            assert_eq!(&names[1..], ["cool", "ordinary", "marked"]);
            assert!(
                rules[1..]
                    .iter()
                    .any(|rule| rule["nanos"].as_u64().unwrap() > 0)
            );
            assert_eq!(rules[1]["phase"]["$variant"], "Active");
            assert_eq!(rules[2]["phase"], serde_json::Value::Null);
            assert_eq!(rules[3]["phase"]["$variant"], "Active");
        }
    }
    game.request(json!({"request": "stop", "subscription": profile["id"]}));
    game.oracle("tick");
    let active = game.request(status.clone());
    assert!(active["result"]["profile_work"].as_u64().unwrap() > work);
    let events = std::mem::take(&mut game.events);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1]["id"], second["id"]);
    game.request(json!({"request": "stop", "subscription": watcher["id"]}));
    game.request(json!({"request": "stop", "subscription": second["id"]}));
    let stopped = active["result"]["profile_work"].clone();
    for _ in 0..12 {
        game.oracle("tick");
        let catalog_tick = discover(&mut game);
        let after = game.request(status.clone());
        assert_eq!(catalog_tick, after["tick"]);
        assert_eq!(after["result"]["profile_work"], stopped);
        assert_eq!(game.events, Vec::<serde_json::Value>::new());
    }
    let ended = game.oracle("allocations");
    assert_eq!(baseline, ended);
    println!(
        "warmed tick allocation counts: plain {baseline}, attached {idle}, unsubscribed {ended}; profile work after last subscription: {stopped}"
    );
}
