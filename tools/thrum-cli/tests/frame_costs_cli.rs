//! The tool's side of frame costs: the MCP tool and options an agent reads, and a linked game that
//! does no report work until asked and refuses a report for a submission it never pictured.

use serde_json::{Value, json};

use super::dev_fixture::Game;

fn tool(name: &str) -> Value {
    thrum_cli::surface()["mcp"]
        .as_array()
        .expect("MCP tools")
        .iter()
        .find(|tool| tool["name"] == name)
        .unwrap_or_else(|| panic!("no MCP tool {name}"))
        .clone()
}

fn properties(name: &str) -> Vec<String> {
    let mut names: Vec<_> = tool(name)["inputSchema"]["properties"]
        .as_object()
        .expect("schema properties")
        .keys()
        .cloned()
        .collect();
    names.sort();
    names
}

#[test]
fn the_tool_offers_frame_costs_by_picture_and_by_replay() {
    assert_eq!(
        properties("frame_costs"),
        ["gpu", "operation", "session", "submission", "wait_ms"]
    );
    let description = tool("frame_costs")["description"]
        .as_str()
        .unwrap()
        .to_owned();
    for part in [
        "rule",
        "GPU passes",
        "sprite work",
        "sheet memory",
        "session and submission",
    ] {
        assert!(description.contains(part), "{description}");
    }
    assert_eq!(properties("picture"), ["costs", "gpu", "step"]);
    assert!(properties("trace_input").contains(&"costs".to_owned()));
    let trace = thrum_cli::surface()["commands"]["trace"].clone();
    assert!(
        trace.as_array().unwrap().contains(&json!("--costs")),
        "{trace}"
    );
    let accepted =
        |args: &[&str]| thrum_cli::command_refusal(args.iter().map(|arg| (*arg).to_owned()));
    assert_eq!(
        accepted(&[
            "trace",
            "run.thrum-rec",
            "--tick",
            "4",
            "--costs",
            "--pictures",
            "out"
        ]),
        None
    );
    assert!(
        accepted(&["trace", "--costs", "--tick", "4"]).is_some(),
        "a recording or --live"
    );
}

#[test]
fn a_linked_game_keeps_no_costs_until_asked_and_refuses_unpictured_submissions() {
    let mut game = Game::start(true, None);
    let status = |game: &mut Game| game.request(json!({"request": "status"}))["result"].clone();
    for _ in 0..12 {
        game.oracle("tick");
    }
    let idle = status(&mut game);
    assert_eq!(idle["frame_cost_work"], 0, "{idle}");
    assert_eq!(idle["profile_work"], 0, "no rule clock while nobody asks");
    assert_eq!(idle["frame_costs"]["armed"], false);
    assert_eq!(idle["frame_costs"]["retained"], 0);

    let started =
        game.request(json!({"request": "frame_costs", "operation": "start", "gpu": false}));
    assert_eq!(
        started["result"],
        json!({"armed": true, "gpu": false, "retained": 8})
    );
    game.oracle("tick");
    let armed = status(&mut game);
    assert!(armed["profile_work"].as_u64().unwrap() > 0, "{armed}");
    assert_eq!(
        armed["frame_costs"],
        json!({"armed": true, "gpu": false, "retained": 0})
    );
    assert_eq!(
        armed["frame_cost_work"], 0,
        "a windowless game pictures no submission"
    );

    let unknown = game.exchange(json!({"request": "frame_costs", "session": 4, "submission": 9}));
    assert_eq!(unknown["error_code"], "T0401");
    assert!(
        unknown["error"].as_str().unwrap().contains("unknown"),
        "{unknown}"
    );
    let unnamed = game.exchange(json!({"request": "frame_costs", "operation": "read"}));
    assert!(
        unnamed["error"]
            .as_str()
            .unwrap()
            .contains("session and submission")
    );
    let picture = game.exchange(json!({"request": "picture", "step": 1}));
    assert!(
        picture["error"]
            .as_str()
            .unwrap()
            .contains("running renderer"),
        "{picture}"
    );

    let stopped = game.request(json!({"request": "frame_costs", "operation": "stop"}));
    assert_eq!(stopped["result"]["armed"], false);
    let before = status(&mut game)["profile_work"].clone();
    game.oracle("tick");
    let after = status(&mut game);
    assert_eq!(
        after["profile_work"], before,
        "stopping costs stops the rule clock"
    );
    assert_eq!(after["frame_cost_work"], 0);
}
