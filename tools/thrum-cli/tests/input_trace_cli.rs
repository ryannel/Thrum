use super::dev_fixture::Game;
use serde_json::{Value, json};
use std::{
    io::Write as _,
    path::Path,
    process::{Command, Stdio},
};

fn mcp(requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_thrum"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("launch thrum mcp");
    let mut input = child.stdin.take().expect("MCP stdin");
    for request in requests {
        writeln!(input, "{request}").expect("send request");
    }
    drop(input);
    let output = child.wait_with_output().expect("read replies");
    assert!(output.status.success());
    let replies = String::from_utf8(output.stdout)
        .expect("UTF-8 response")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("JSON response")["result"].take())
        .collect::<Vec<_>>();
    assert_eq!(replies.len(), requests.len());
    replies
}

#[test]
fn cli_refuses_out_of_range_missing_and_malformed_queries_with_codes() {
    for (args, code) in [
        (vec!["missing.thrum-rec", "--tick", "0"], "T0901"),
        (
            vec![
                "missing.thrum-rec",
                "--tick",
                "3",
                "--pictures",
                "out",
                "--web",
            ],
            "T0902",
        ),
        (
            vec!["missing.thrum-rec", "--tick", "1", "--input", "touch:NaN,4"],
            "T0903",
        ),
        (
            vec!["missing.thrum-rec", "--tick", "1", "--input", "lmb"],
            "T0903",
        ),
        (vec!["--tick", "-7"], "T0901"),
        (
            vec!["missing.thrum-rec", "--tick", "1", "--input", "touch:0,540"],
            "T0903",
        ),
        (
            vec![
                "missing.thrum-rec",
                "--tick",
                "1",
                "--input",
                "click:800,200",
                "--width",
                "800",
            ],
            "T0903",
        ),
        (
            vec!["missing.thrum-rec", "--tick", "1", "--height", "0"],
            "T0903",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .arg("trace")
            .args(args)
            .arg("--message-format=json")
            .output()
            .expect("run CLI");
        assert!(!output.status.success());
        let reply: Value = serde_json::from_slice(&output.stdout).expect("diagnostic JSON");
        assert_eq!(reply["error_code"], code, "{reply}");
        assert!(reply["error"].is_string());
    }
}

#[test]
fn mcp_accepts_saved_or_live_sources_and_returns_structured_diagnostics() {
    let call = |id: u32, arguments: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"trace_input","arguments":arguments}});
    let answers = mcp(&[
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
        call(1, json!({"tick":0})),
        call(2, json!({"tick":1,"pictures":true})),
        call(
            3,
            json!({"tick":2,"recording":"missing.thrum-rec","input":"touch:1,2","target":"chrome-webgpu"}),
        ),
        call(4, json!({"tick":2,"input":"key:"})),
        call(5, json!({"tick":2,"input":"click:510.5,160","width":510})),
        call(6, json!({"tick":2,"input":"touch:640,360","height":360})),
        call(7, json!({"tick":2,"target":false})),
        call(
            8,
            json!({"tick":2,"input":"touch:639.9,359.9","width":640,"height":360}),
        ),
    ]);
    let tool = answers[0]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|t| t["name"] == "trace_input")
        .expect("trace tool");
    let schema = &tool["inputSchema"];
    assert_eq!(schema["required"], json!(["tick"]));
    for (name, kind) in [
        ("tick", "integer"),
        ("input", "string"),
        ("recording", "string"),
        ("width", "integer"),
        ("height", "integer"),
        ("pictures", "boolean"),
        ("target", "string"),
    ] {
        assert_eq!(schema["properties"][name]["type"], kind);
    }
    for (answer, code) in answers[1..].iter().zip([
        "T0901", "T0902", "T0902", "T0903", "T0903", "T0903", "T0903", "T0902",
    ]) {
        assert_eq!(answer["isError"], true, "{answer}");
        assert_eq!(answer["structuredContent"]["error_code"], code);
    }
}

fn export(game: &mut Game, tick: u64) -> Value {
    let mut bytes = String::new();
    loop {
        let reply =
            game.request(json!({"request":"trace_recording","tick":tick,"offset":bytes.len()}));
        let fragment = reply["result"]["fragment"]
            .as_str()
            .expect("recording fragment");
        assert!(!fragment.is_empty() && fragment.len() <= 256 * 1024);
        bytes.push_str(fragment);
        if reply["result"]["complete"] == true {
            break;
        }
    }
    serde_json::from_str(&bytes).expect("retained recording")
}

#[test]
fn live_buffer_exports_prior_and_latest_commits_without_advancing_or_a_file() {
    let mut game = Game::start(true, Some(Path::new("--retain-inputs")));
    game.request(json!({"request":"pause"}));
    game.request(json!({"request":"step","ticks":4}));
    let before = game.request(json!({"request":"status"}));
    let first = export(&mut game, 2);
    assert_eq!(first["format"], 1);
    assert_eq!(first["ticks"][1]["tick"], 2);
    assert_eq!(first["ticks"][4]["tick"], 5);
    assert_eq!(first, export(&mut game, 5));
    let after = game.request(json!({"request":"status"}));
    assert_eq!(before["tick"], after["tick"]);
    assert_eq!(before["result"], after["result"]);
    let refused = game.exchange(json!({"request":"trace_recording","offset":0,"tick":6}));
    assert_eq!(refused["error_code"], "T0901");
    game.request(json!({"request":"step","ticks":1}));
    assert_eq!(export(&mut game, 6)["ticks"][5]["tick"], 6);
}

#[test]
fn guide_and_generated_agents_teach_the_same_trace_command() {
    let template = include_str!("../templates/AGENTS.md");
    assert!(template.contains("trace_input"));
    let advertised = mcp(&[json!({"jsonrpc":"2.0","id":0,"method":"tools/list"})]);
    assert!(
        advertised[0]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .any(|tool| tool["name"] == "trace_input")
    );
    let example = template
        .split("thrum trace ")
        .nth(1)
        .expect("trace command")
        .split('`')
        .next()
        .expect("example");
    assert!(example.contains("--tick"));
    assert!(thrum_cli::accepts_command(
        std::iter::once("trace")
            .chain(example.split_whitespace())
            .map(str::to_owned)
    ));
}
