//! What an agent that has only the installed tool can find out, and how it is told no.

use std::{io::Cursor, path::Path, process::ExitCode, time::Instant};

use serde_json::{Value, json};
use thrum_cli::{ProcessEnvironment, command_table::CommandTable};

/// Run a command line in this process and return its exit code and both outputs.
fn thrum(words: &[&str]) -> (ExitCode, String, String) {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = thrum_cli::entry_with_table(
        CommandTable::default_table(),
        words.iter().map(|word| (*word).to_owned()),
        None,
        &ProcessEnvironment::default(),
        &mut stdout,
        &mut stderr,
    );
    let text = |bytes| String::from_utf8(bytes).expect("UTF-8 output");
    (code, text(stdout), text(stderr))
}

/// Call MCP tools in one session with no game, in an empty folder.
fn mcp(folder: &Path, calls: &[(&str, Value)]) -> Vec<Value> {
    let mut lines = String::new();
    for (index, (name, arguments)) in calls.iter().enumerate() {
        let request = json!({"jsonrpc": "2.0", "id": index, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}});
        lines.extend([request.to_string(), "\n".to_owned()]);
    }
    let mut out = Vec::new();
    thrum_cli::serve_mcp_io(
        CommandTable::default_table(),
        folder,
        &ProcessEnvironment::default(),
        Cursor::new(lines),
        &mut out,
    )
    .expect("serve");
    String::from_utf8(out)
        .expect("UTF-8 output")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("a reply")["result"].take())
        .collect()
}

/// Every argument at every depth says what it is for and what shape it has.
fn undescribed(schema: &Value, path: &str, missing: &mut Vec<String>) {
    for (name, field) in schema["properties"].as_object().into_iter().flatten() {
        let path = format!("{path}.{name}");
        let any = name == "value" && path.starts_with("edit");
        if field["description"]
            .as_str()
            .is_none_or(|about| about.len() < 10)
            || (field["type"].is_null() && !any)
            || (field["type"] == "array" && field["items"]["type"].is_null())
            || (field["type"].to_string().contains("\"object\"")
                && field["properties"].is_null()
                && field["additionalProperties"] != true)
        {
            missing.push(path.clone());
        }
        undescribed(field, &path, missing);
        undescribed(&field["items"], &path, missing);
    }
}

#[test]
fn every_tool_argument_is_described_with_its_choices_and_shape() {
    let mut missing = Vec::new();
    let tools = CommandTable::default_table().unwrap().mcp_tool_schemas();
    for tool in &tools {
        let name = tool["name"].as_str().unwrap();
        let schema = &tool["inputSchema"];
        assert_eq!(schema["additionalProperties"], false, "{name}");
        undescribed(schema, name, &mut missing);
        for choice in ["operation", "target", "section"] {
            let field = &schema["properties"][choice];
            assert!(
                field.is_null() || field["enum"].is_array(),
                "{name}.{choice}"
            );
        }
    }
    assert_eq!(missing, Vec::<String>::new());
    // A client reads this list into every conversation, so it stays short.
    let listed = CommandTable::default_table().unwrap().listed_tools();
    let size = json!(listed).to_string().len();
    assert!(
        size < 17_200,
        "tools/list is {size} bytes, and a client pays for them in every conversation. Say it in fewer words, or put a tool that is seldom needed into SELDOM in src/mcp/schemas.rs, for `more` to call"
    );
    // `more` names each tool that the list leaves out, and says what each is for.
    let named = |tool: &Value| tool["name"].as_str().unwrap().to_owned();
    let listed_names: Vec<_> = listed.iter().map(named).collect();
    let more = &listed[listed_names.iter().position(|name| name == "more").unwrap()];
    let offered = &more["inputSchema"]["properties"]["tool"]["enum"];
    for tool in &tools {
        let name = named(tool);
        if !listed_names.contains(&name) {
            assert!(offered.as_array().unwrap().contains(&json!(name)), "{name}");
            assert!(
                more["description"].as_str().unwrap().contains(&name),
                "{name}"
            );
        }
    }
    assert_eq!(
        tools.len(),
        listed.len() + offered.as_array().unwrap().len()
    );
}

#[test]
fn a_refused_tool_call_is_an_error_with_a_code_and_never_waits() {
    let folder = thrum_test_support::Scratch::new("discovery-refusals");
    let calls = [
        ("entities", json!({"limit": 1}), "invalid-arguments"),
        ("time", json!({"operation": "stpe"}), "invalid-arguments"),
        (
            "takes",
            json!({"operation": "compare"}),
            "invalid-arguments",
        ),
        ("tiem", json!({}), "unknown-tool"),
        (
            "more",
            json!({"tool": "network", "arguments": {}}),
            "no-running-game",
        ),
        // Some clients write the inner arguments as text.
        (
            "more",
            json!({"tool": "network", "arguments": "{}"}),
            "no-running-game",
        ),
        ("status", json!({}), "no-running-game"),
        ("catalog", json!({"section": "scenes"}), "no-running-game"),
        ("experiment", json!({}), "no-running-game"),
        ("reload", json!({}), "reload-unavailable"),
        ("trace_input", json!({"tick": 1}), "T0902"),
        ("check", json!({}), "no-game"),
        ("start", json!({}), "no-game"),
        ("start", json!({"target": "attach"}), "no-running-game"),
        ("inspect", json!({"path": "absent.glb"}), "io-error"),
        ("docs", json!({"name": "Sprit"}), "unknown-name"),
        (
            "describe",
            json!({"section": "errors", "name": "T9"}),
            "unknown-name",
        ),
        (
            "takes",
            json!({"operation": "open", "label": "x"}),
            "no-game",
        ),
        (
            "takes",
            json!({"operation": "record", "mode": "fixed", "ticks": 2}),
            "no-game",
        ),
        (
            "trace_input",
            json!({"tick": 1, "recording": "x.thrum-rec"}),
            "no-game",
        ),
    ];
    let asked: Vec<_> = calls
        .iter()
        .map(|(name, given, _)| (*name, given.clone()))
        .collect();
    let started = Instant::now();
    let replies = mcp(folder.path(), &asked);
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    for ((name, given, code), reply) in calls.iter().zip(&replies) {
        let told = &reply["structuredContent"];
        assert_eq!(reply["isError"], true, "{name} {given}: {reply}");
        assert_eq!(told["success"], false, "{told}");
        assert_eq!(told["error_code"], *code, "{name} {given}: {told}");
        assert!(told["error"].is_string(), "{told}");
        let text = reply["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains(&format!("\"error_code\":\"{code}\"")),
            "{text}"
        );
    }
    assert_eq!(replies[0]["structuredContent"]["field"], "group");
    assert_eq!(replies[3]["structuredContent"]["nearest"][0], "time");
}

#[test]
fn docs_and_describe_answer_the_same_over_mcp() {
    let folder = thrum_test_support::Scratch::new("discovery-docs");
    let replies = mcp(
        folder.path(),
        &[
            ("docs", json!({"name": "T0305"})),
            ("docs", json!({"search": "save slots"})),
            ("docs", json!({})),
            ("describe", json!({})),
            (
                "describe",
                json!({"section": "capabilities", "name": "split screen for two players"}),
            ),
            (
                "describe",
                json!({"section": "capabilities", "name": "particles in 3D"}),
            ),
            ("more", json!({"tool": "takes"})),
            ("describe", json!({"name": "two cameras"})),
            ("describe", json!({"section": "capabilities", "name": " "})),
            ("describe", json!({"name": "rain"})),
        ],
    );
    for (index, reply) in replies.iter().enumerate() {
        assert_eq!(reply["isError"], false, "{reply}");
        let size = reply["structuredContent"].to_string().len();
        // The book's contents have a line for every chapter, and the list of tasks one for each.
        let most = match index {
            2 => 8000,
            8 => 7500,
            _ => 6500,
        };
        assert!(size < most, "{size}");
    }
    let told = |index: usize| &replies[index]["structuredContent"];
    assert!(told(0)["text"].as_str().unwrap().contains("Game::scene"));
    assert!(told(1)["results"].as_array().unwrap().len() > 3);
    assert!(told(3)["capabilities"]["not_built"].is_array());
    let no = &told(4)["capabilities"][0];
    assert_eq!(no["answer"], "no");
    assert!(no["instead"].as_str().unwrap().contains("Split::shared"));
    let yes = &told(5)["capabilities"][0];
    assert_eq!(yes["answer"], "yes");
    assert!(yes["example"].as_str().unwrap().contains("draw.burst("));
    // Words alone are a question, and none of them is the list to choose from.
    assert_eq!(told(7)["capabilities"][0]["answer"], "no");
    assert!(told(8)["capabilities"]["tasks"].is_object());
    assert_eq!(told(9)["capabilities"][0]["not_built"], "rain");
    assert!(told(6)["input_schema"]["properties"]["marker"].is_object());
    let (_, line, _) = thrum(&["docs", "T0305", "--message-format", "json"]);
    let line: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(line["text"], told(0)["text"]);
}

#[test]
fn every_command_describes_itself_and_answers_in_one_failure_shape() {
    let (_, commands, _) = thrum(&["describe", "commands", "--message-format=json"]);
    let commands: Value = serde_json::from_str(&commands).unwrap();
    assert_eq!(commands["success"], true);
    assert_eq!(commands["exit_codes"].as_array().unwrap().len(), 5);
    // Three go on until they are stopped, and an editor gets Cargo's own lines.
    let no_document = ["run", "serve", "mcp", "editor"];
    for command in commands["commands"].as_array().unwrap() {
        let name = command["name"].as_str().unwrap();
        for words in [&[name, "--help"][..], &["help", name]] {
            let (code, help, errors) = thrum(words);
            assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""), "{name}");
            assert!(help.starts_with(&format!("thrum {name}: ")), "{help}");
            for flag in command["flags"].as_array().unwrap() {
                let (flag, about) = (flag["flag"].as_str(), flag["about"].as_str());
                assert!(help.contains(flag.unwrap()) && help.contains(about.unwrap()));
            }
            assert!(help.contains("exit codes:"), "{help}");
        }
        assert_eq!(command["json"], !no_document.contains(&name), "{name}");
        // A line that no command understands is refused alike, in JSON when it was asked for.
        let (code, told, errors) = thrum(&[name, "--bogus", "--message-format", "json"]);
        assert_eq!(
            (code, errors.as_str()),
            (ExitCode::from(2), ""),
            "{name}: {told}"
        );
        let told: Value = serde_json::from_str(&told).expect("one JSON document");
        assert_eq!(told["success"], false, "{told}");
        assert_eq!(told["error_code"], "invalid-command", "{told}");
        assert!(told["error"].is_string(), "{told}");
    }
    let (code, _, told) = thrum(&["chekc"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(told.contains("Did you mean check?"), "{told}");
    let (code, _, told) = thrum(&["check", "--mesage-format", "json"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(told.contains("Did you mean --message-format?"), "{told}");
}

#[test]
fn exit_codes_tell_a_missing_game_from_a_refused_one() {
    // The tests run in the tool's own folder, which is a crate and no game.
    let (code, told, _) = thrum(&["tools", "--message-format", "json"]);
    assert_eq!(code, ExitCode::from(3), "{told}");
    let told: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(told["error_code"], "no-running-game");
    let folder = thrum_test_support::Scratch::new("discovery-exit-codes");
    let (_, commands, _) = thrum(&["describe", "commands", "--message-format=json"]);
    let commands: Value = serde_json::from_str(&commands).unwrap();
    let mut finishing: Vec<_> = commands["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|command| command["json"] == true)
        .map(|command| command["name"].as_str().unwrap())
        .collect();
    // Each finishing command in an empty folder, with a recording that no game there made.
    std::fs::write(folder.path().join("x.thrum-rec"), "{}").unwrap();
    for (line, exit, code) in [
        ("check", 3, "no-game"),
        ("shot x.png", 3, "no-game"),
        ("export --mac", 3, "no-game"),
        ("tools", 3, "no-running-game"),
        ("trace x.thrum-rec --tick 1", 3, "no-game"),
        ("trace --live --tick 3", 3, "no-running-game"),
        ("trace", 2, "T0902"),
        ("trace --live --tick x", 2, "T0901"),
        ("trace --live --tick 0", 2, "T0901"),
        ("trace x.thrum-rec --tick 1 --input lmb", 2, "T0903"),
        ("takes", 3, "no-game"),
        ("takes --open x", 3, "no-game"),
        ("takes --record fixed --ticks 2", 3, "no-game"),
        ("takes --record fixed", 2, "invalid-command"),
        ("takes --record fixed --ticks two", 2, "invalid-command"),
        ("takes --target zz", 2, "invalid-command"),
        ("takes --open x --replay y", 2, "invalid-command"),
        ("takes --open x --pin", 2, "invalid-command"),
        ("playtest", 3, "no-game"),
        ("playtest --seeds none", 2, "invalid-command"),
        ("new", 2, "invalid-command"),
        ("docs watr", 2, "unknown-name"),
        ("describe nothing", 2, "unknown-name"),
        ("cloth", 3, "no-game"),
        ("get", 3, "no-game"),
        ("cloth person cape", 2, "invalid-command"),
        ("figure", 3, "no-game"),
        ("figure person cape", 2, "invalid-command"),
        ("view", 2, "invalid-command"),
        ("view a.glb b.png c", 2, "invalid-command"),
        ("view absent.glb", 1, "io-error"),
        ("view a.glb b.glb", 2, "invalid-command"),
        ("view a.glb b.jpg", 2, "invalid-command"),
        ("listen absent.wav", 1, "io-error"),
        ("inspect absent.glb", 1, "io-error"),
        ("inspect absent.glb --clip Walk", 1, "io-error"),
        ("inspect absent.glb --time 1", 2, "invalid-command"),
        (
            "inspect absent.glb --clip Walk --time soon",
            2,
            "invalid-command",
        ),
        ("inspect --clip Walk", 2, "invalid-command"),
        ("inspect", 0, ""),
        ("help", 0, ""),
    ] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_thrum"))
            .args(line.split(' '))
            .args(["--message-format", "json"])
            .current_dir(folder.path())
            .output()
            .expect("run thrum");
        let told: Value = serde_json::from_slice(&output.stdout).expect("one JSON document");
        assert_eq!(output.status.code(), Some(exit), "{line}: {told}");
        assert_eq!(told["success"], exit == 0, "{line}: {told}");
        assert_eq!(
            told["error_code"].as_str().unwrap_or_default(),
            code,
            "{line}: {told}"
        );
        finishing.retain(|name| !line.starts_with(name));
    }
    assert_eq!(finishing, Vec::<&str>::new(), "commands with no line above");
    let left: Vec<_> = std::fs::read_dir(folder.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "a refused command made files: {left:?}");

    let (code, told, _) = thrum(&["docs", "Sprit", "--message-format", "json"]);
    assert_eq!(code, ExitCode::from(2));
    let told: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(told["nearest"][0], "thrum::Sprite");
    let (code, told, _) = thrum(&["inspect", "absent.glb", "--message-format", "json"]);
    assert_eq!(code, ExitCode::from(1));
    assert!(told.contains("\"error_code\""), "{told}");
}
