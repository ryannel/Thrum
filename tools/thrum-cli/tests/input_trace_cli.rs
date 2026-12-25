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
        (vec!["missing.thrum-rec", "--live", "--tick", "2"], "T0902"),
        (vec!["--live", "--tick", "0"], "T0901"),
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
        ("ticks", "integer"),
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
        "invalid-arguments",
        "T0902",
        "T0902",
        "T0903",
        "T0903",
        "T0903",
        "invalid-arguments",
        "T0902",
    ]) {
        assert_eq!(answer["isError"], true, "{answer}");
        assert_eq!(answer["structuredContent"]["error_code"], code);
    }
}

#[test]
fn a_range_must_fit_the_turn_and_only_reads_a_live_recording() {
    let queries = [
        json!({"tick":10,"ticks":0}),
        json!({"tick":10,"ticks":121}),
        json!({"tick":10,"ticks":1.5}),
        json!({"tick":u64::MAX,"ticks":2}),
        json!({"tick":10,"ticks":4,"input":"key:Space"}),
        json!({"tick":10,"ticks":4,"pictures":true}),
        json!({"tick":10,"ticks":4,"recording":"clip.thrum-rec"}),
        json!({"tick":10,"ticks":4,"target":"chrome-webgpu"}),
        json!({"tick":10,"ticks":4,"width":200}),
        json!({"tick":10,"ticks":4,"height":120}),
        json!({"tick":10,"ticks":120}),
    ];
    let requests = queries.iter().enumerate().map(|(id, arguments)| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"trace_input","arguments":arguments}})
    }).collect::<Vec<_>>();
    for (answer, code) in mcp(&requests).iter().zip([
        "invalid-arguments",
        "invalid-arguments",
        "invalid-arguments",
        "T0901",
        "T0903",
        "T0903",
        "T0903",
        "T0903",
        "T0903",
        "T0903",
        "T0902",
    ]) {
        assert_eq!(answer["isError"], true, "{answer}");
        assert_eq!(answer["structuredContent"]["error_code"], code, "{answer}");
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

/// The run without its pictures: the screen's clock goes on when the world goes back.
fn rules_alone(mut run: Value) -> Value {
    for tick in run["ticks"].as_array_mut().expect("a run's ticks") {
        tick.as_object_mut()
            .expect("a tick")
            .remove("screen_events");
    }
    run
}

#[test]
fn live_buffer_keeps_only_the_repeated_branch_after_rewind() {
    for mode in ["--retain-inputs", "--retain-reload"] {
        let mut game = Game::start(true, Some(Path::new(mode)));
        assert!(
            game.exchange(json!({"request":"mark"}))
                .get("error")
                .is_some()
        );
        game.request(json!({"request":"pause"}));
        let mark = game.request(json!({"request":"mark"}));
        let at = mark["tick"].as_u64().unwrap();
        let limit = mark["result"]["limit"].as_u64().unwrap();
        assert!((1..=120).contains(&limit));
        let prefix = export(&mut game, at);
        let step = json!({"request":"step","ticks":limit});
        let first = game.request(step.clone());
        assert_eq!(first["tick"], at + limit);
        let intended = export(&mut game, at + limit);
        let stale = game.exchange(json!({"request":"rewind","mark":"wrong"}));
        assert!(stale.get("error").is_some());
        assert_eq!(stale["tick"], at + limit);
        let restored = game.request(json!({"request":"rewind","mark":mark["result"]["mark"]}));
        assert_eq!(restored["tick"], at);
        assert_eq!(restored["result"]["digest"], mark["result"]["digest"]);
        assert_eq!(prefix, export(&mut game, at));
        game.request(step);
        let repeated = export(&mut game, at + limit);
        assert_eq!(rules_alone(intended), rules_alone(repeated));
        game.request(json!({"request":"step","ticks":1}));
        let expired = game.exchange(json!({"request":"rewind"}));
        assert!(expired.get("error").is_some());
        assert_eq!(expired["tick"], at + limit + 1);
    }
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

#[test]
fn cli_live_attaches_to_the_existing_session_and_detaches_after_a_refusal() {
    check_live_refusal(false);
    check_live_refusal(true);
}
fn check_live_refusal(inspect: bool) {
    use super::version_match::Scratch;
    use std::{
        fs,
        io::{BufRead as _, BufReader, Read as _},
        net::{Ipv4Addr, TcpListener},
        time::{Duration, Instant},
    };
    let game = Scratch::new(env!("CARGO_PKG_VERSION"), env!("THRUM_TOOL_REVISION"));
    let marker = game.0.join("target/.thrum-tools");
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .current_dir(&game.0)
            .args(["trace", "--live", "--tick", "99", "--message-format=json"])
            .output()
            .expect("query CLI");
        assert!(!output.status.success());
        serde_json::from_slice::<Value>(&output.stdout).expect("structured refusal")
    };
    fs::write(&marker, "http://192.0.2.1:42").expect("foreign marker");
    assert_eq!(run()["error_code"], "no-running-game");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("local test server");
    let address = format!("http://{}", listener.local_addr().expect("local address"));
    fs::write(&marker, &address).expect("write tools marker");
    listener.set_nonblocking(true).expect("bound accept wait");
    let peer = std::thread::spawn(move || {
        let start = Instant::now();
        let request = if inspect {
            "trace_inspect"
        } else {
            "trace_recording"
        };
        for action in ["health", "status", request, "close"] {
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(why) if why.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            start.elapsed() < Duration::from_secs(8),
                            "timeout waiting for {action}"
                        );
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(why) => panic!("accept: {why}"),
                }
            };
            socket
                .set_nonblocking(false)
                .expect("use blocking client socket");
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .expect("bound the request read");
            let mut reader = BufReader::new(&mut socket);
            let mut first = String::new();
            reader.read_line(&mut first).expect("HTTP request line");
            let mut length = 0;
            loop {
                let mut header = String::new();
                assert_ne!(
                    reader.read_line(&mut header).expect("HTTP request header"),
                    0
                );
                if header == "\r\n" {
                    break;
                }
                if let Some(size) = header.strip_prefix("Content-Length: ") {
                    length = size.trim().parse::<usize>().expect("HTTP body size");
                }
            }
            let response = if action == "health" {
                assert_eq!(first, "GET /health HTTP/1.1\r\n");
                String::from("Thrum tools ready")
            } else {
                assert_eq!(first, "POST /poll HTTP/1.1\r\n");
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).expect("poll body");
                let poll: Value = serde_json::from_slice(&bytes).expect("poll request");
                assert_eq!(poll["close"], action == "close");
                let query = &poll["requests"][0];
                if action=="close"{
                    assert_eq!(poll["requests"],json!([]));
                    json!({"events":[]})
                }else{
                    assert_eq!(query["request"],action);
                    let event=if action=="status" {
                        json!({"id":query["id"],"tick":7,"result":{"adapter":{"backend":"Metal"},"recording":{"inspect":inspect}}})
                    }else{
                        if inspect{assert_eq!(query["viewport"],json!([960,540]));}else{assert_eq!(query["offset"],0);}
                        assert_eq!(query["tick"],99);
                        json!({"id":query["id"],"tick":7,"error_code":"T0901","error":"not retained"})
                    };
                    json!({"events":[event]})
                }.to_string()
            };
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            )
            .expect("send local response");
        }
    });
    let answer = run();
    peer.join().expect("complete local session");
    assert_eq!(answer["error_code"], "T0901", "{answer}");
    assert_eq!(answer["tick"], 7);
    assert_eq!(
        fs::read_to_string(marker).expect("retained tools marker"),
        address
    );
    assert!(
        !fs::read_dir(game.0.join("target"))
            .expect("session output folder")
            .any(|entry| {
                entry
                    .expect("read session entry")
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".trace-")
            })
    );
}

#[test]
fn live_buffer_starts_at_a_kept_image_and_reports_only_later_ticks() {
    let mut game = Game::start(true, Some(Path::new("--retain-reload")));
    let active = game.request(json!({"request":"take_reload_handoff"}));
    assert_eq!(active["result"]["paused"], false);
    game.request(json!({"request":"pause"}));
    game.request(json!({"request":"step","ticks":4}));
    let before = game.request(json!({"request":"status"}));
    let handoff = game.request(json!({"request":"take_reload_handoff"}));
    assert_eq!(handoff["result"]["paused"], true);
    assert_eq!(handoff["tick"], before["tick"]);
    assert_eq!(before["result"]["recording"]["root"], "image");
    let run = export(&mut game, 12);
    assert_eq!(run["image"]["tick"], 11);
    assert_eq!(run["ticks"][0]["tick"], 12);
    assert_eq!(run, export(&mut game, before["tick"].as_u64().unwrap()));
    let old = game.exchange(json!({"request":"trace_recording","tick":11,"offset":0}));
    assert_eq!(old["error_code"], "T0901");
    assert_eq!(
        before["result"],
        game.request(json!({"request":"status"}))["result"]
    );
}

#[test]
fn live_buffer_forgets_its_beginning_and_exports_from_an_image() {
    let mut game = Game::start(true, Some(Path::new("--retain-inputs")));
    game.request(json!({"request":"pause"}));
    for _ in 0..155 {
        game.request(json!({"request":"step","ticks":120}));
    }
    let status = game.request(json!({"request":"status"}));
    let recording = &status["result"]["recording"];
    assert_eq!(recording["latest_tick"], status["tick"]);
    // Five minutes are remembered, from one image every ten seconds.
    let first = recording["first_tick"].as_u64().unwrap();
    assert_eq!(first % 600, 1);
    let kept = status["tick"].as_u64().unwrap() - first;
    assert!((17_400..=18_600).contains(&kept), "{kept}");
    let prior = export(&mut game, first + 599);
    assert_eq!(prior["image"]["tick"], first - 1);
    let prior_ticks = prior["ticks"].as_array().unwrap();
    assert_eq!(prior_ticks.len(), 600);
    // The next image has no screen, so what was drawn before it comes with a later tick.
    let next = export(&mut game, first + 600);
    assert_eq!(next["image"], prior["image"]);
    assert!(next["ticks"].as_array().unwrap().starts_with(prior_ticks));
}
