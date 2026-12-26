//! CPU guards for the unified command table.

mod sample_module;

use std::{
    io::Cursor,
    path::Path,
    process::{Command, ExitCode, Stdio},
};

use serde_json::{Value, json};
use thrum_cli::{
    ProcessEnvironment,
    command_table::{CliEntry, CommandEntry, CommandTable, CommandTableError, McpEntry},
};

/// Exact built-in `thrum help` output (`core` entries + trailing newline).
const BUILTIN_HELP: &str = "\
usage: thrum new <folder> [--template 2d|platformer|top-down|3d|3d-empty|first-person|stealth|multiplayer]
       thrum run [--mac|--web|--ios] [--scene <name>] [--record <file>|--replay <file>]
       thrum run --offscreen [--scene <name>]
       thrum serve [--port <port>|--bind <address>]
       thrum run [--mac|--web] [--host|--join <ticket>]
       thrum run --ios --join <invite link|code|ticket>
       thrum check [--cook] [--message-format text|json]
       thrum export --mac|--web|--ios|--server [--out <folder>]
       thrum shot <file.png|folder> [--plan <file.json>] [--size <width>x<height>] [--density <times>] [--scene <name>|--replay <file>]
       thrum trace <recording>|--live --tick <T> [--input <spec>] [--pictures <dir>] [--costs] [--web] [--width <pixels> --height <pixels>] [--message-format=json]
       thrum tools
       thrum mcp
       thrum docs [<name>|--search <words>] [--full]
       thrum inspect [<file>] [--message-format text|json]
       thrum inspect <model.glb|model.gltf> [--clip <name> [--time <seconds>]] [--out <folder>]
       thrum describe [capabilities [<words>]|commands|tools|errors|settings [<name>]]
       thrum help [<command>]
       thrum cloth [<model>] [--message-format text|json]
       thrum figure [<model>] [--message-format text|json]
       thrum get [--message-format text|json]
       thrum editor [<package>]
       thrum view <model.glb|model.gltf> [<picture.png>] [--message-format text|json]
       thrum view <model.glb|model.gltf> --window|--web|--offscreen
       thrum listen [--for <seconds>|--plan <file.json>|--replay <file>|--take <take>] [--scene <name>] [--only <sound>] [--out <file.wav>] [--all]
       thrum listen <file.wav|file.ogg> [--all]
";

fn run_mcp_session(
    table: Result<CommandTable, CommandTableError>,
    requests: &[Value],
) -> Result<Vec<String>, String> {
    let mut raw_in = String::new();
    for request in requests {
        raw_in.push_str(&request.to_string());
        raw_in.push('\n');
    }
    let mut out = Vec::new();
    let env = ProcessEnvironment::default();
    let cwd = std::env::current_dir().expect("cwd");
    thrum_cli::serve_mcp_io(table, &cwd, &env, Cursor::new(raw_in), &mut out)
        .map_err(|error| error.to_string())?;
    let text = String::from_utf8(out).expect("utf-8 mcp output");
    Ok(text.lines().map(ToOwned::to_owned).collect())
}

fn expected_default_help(module_entries: &[(&str, Vec<CommandEntry>)]) -> String {
    let mut expected = BUILTIN_HELP.trim_end_matches('\n').to_owned();
    for (_, entries) in module_entries {
        for entry in entries {
            for line in entry.cli_help_lines() {
                expected.push_str("\n       ");
                expected.push_str(line);
            }
        }
    }
    expected.push('\n');
    expected
}

#[test]
fn help_and_tools_list_come_from_the_command_table() {
    let env = ProcessEnvironment::default();

    // 1. The built-in (`core`-only) command table reproduces the built-in `help` byte for byte.
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        CommandTable::builtin_table(),
        ["help".to_owned()],
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(stderr.as_slice(), b"");
    assert_eq!(
        stdout.as_slice(),
        BUILTIN_HELP.as_bytes(),
        "built-in thrum help differed from baseline"
    );

    // 2. The default table and compiled `thrum` binary equal the built-in baseline plus any
    //    entries contributed by the four module folders (so they equal the baseline byte for byte
    //    while the four folders are empty, and keep passing without touching this test once any
    //    module adds commands or MCP tools in its own folder).
    let module_entries = thrum_cli::command_table::module_folder_entries();
    let expected_help = expected_default_help(&module_entries);
    let tools = CommandTable::default_table().unwrap().listed_tools();
    let expected_tools = json!({"jsonrpc": "2.0", "id": 1, "result": {"tools": tools}}).to_string();

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        CommandTable::default_table(),
        ["help".to_owned()],
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(stderr.as_slice(), b"");
    assert_eq!(
        stdout.as_slice(),
        expected_help.as_bytes(),
        "default command table help did not equal built-in + module entries"
    );

    let bin = env!("CARGO_BIN_EXE_thrum");
    let output = Command::new(bin)
        .arg("help")
        .output()
        .expect("run thrum help");
    assert!(output.status.success(), "thrum help failed: {output:?}");
    assert_eq!(output.stdout.as_slice(), expected_help.as_bytes());
    assert_eq!(output.stderr.as_slice(), b"");

    let default_lines = run_mcp_session(
        CommandTable::default_table(),
        &[json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})],
    )
    .expect("serve default tools/list");
    assert_eq!(default_lines.len(), 1);
    assert_eq!(
        default_lines[0].as_bytes(),
        expected_tools.as_bytes(),
        "tools/list did not equal the command table's schemas"
    );

    let mut child = Command::new(bin)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn thrum mcp");
    {
        use std::io::Write as _;
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        )
        .expect("write tools/list");
    }
    let output = child.wait_with_output().expect("wait thrum mcp");
    assert!(output.status.success(), "thrum mcp failed: {output:?}");
    assert_eq!(output.stderr.as_slice(), b"");
    assert_eq!(output.stdout, format!("{expected_tools}\n").into_bytes());
}

#[test]
fn four_module_folders_are_wired_into_the_table() {
    let folders = thrum_cli::command_table::module_folder_entries();
    let names: Vec<&str> = folders.iter().map(|&(name, _)| name).collect();
    assert_eq!(names, vec!["review", "playtest", "bench", "bake"]);

    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for folder in names {
        let dir = src.join(folder);
        assert!(dir.is_dir(), "missing module folder {}", dir.display());
        let entry_file = dir.join("commands.rs");
        assert!(
            entry_file.is_file(),
            "missing module entry file {}",
            entry_file.display()
        );
    }

    // The default table assembles cleanly with whatever entries those four folders return, and
    // exposes every CLI and MCP entry they contribute.
    let table = CommandTable::default_table().expect("default command table validates");
    let help = table.help();
    let mcp_schemas = table.mcp_tool_schemas();
    let mcp_names: Vec<&str> = mcp_schemas
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    for (folder, entries) in &folders {
        for entry in entries {
            for line in entry.cli_help_lines() {
                assert!(
                    help.contains(line),
                    "module `{folder}` CLI help line missing from default table: {line}"
                );
            }
            if entry.mcp_tool_schema().is_some() {
                assert!(
                    mcp_names.contains(&entry.name()),
                    "module `{folder}` MCP tool `{}` missing from default table",
                    entry.name()
                );
            }
        }
    }
}

#[test]
fn module_in_its_own_folder_adds_cli_command_and_mcp_tool() {
    let table = CommandTable::with_modules([("sample", sample_module::entries())])
        .expect("valid table with sample module");
    let env = ProcessEnvironment::default();

    // 1. Help includes the existing lines plus the module's new commands.
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        Ok(table.clone()),
        ["help".to_owned()],
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(stderr.as_slice(), b"");
    let help = String::from_utf8(stdout).expect("utf-8 help");
    assert!(help.starts_with(BUILTIN_HELP.trim_end_matches('\n')));
    assert!(
        help.contains("       thrum sample-echo [--tag <label>] [--exit <code>] <words...>"),
        "help missing sample-echo:\n{help}"
    );
    assert!(
        help.contains("       thrum sample-dual [--label <text>]"),
        "help missing sample-dual:\n{help}"
    );

    // 2. Added CLI command receives arguments, writes output, and returns ExitCode::SUCCESS.
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        Ok(table.clone()),
        [
            "sample-echo",
            "--tag",
            "alpha",
            "--exit",
            "0",
            "hello",
            "world",
        ]
        .into_iter()
        .map(ToOwned::to_owned),
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(stderr.as_slice(), b"");
    let reply: Value = serde_json::from_slice(&stdout).expect("json echo output");
    assert_eq!(
        reply,
        json!({
            "args": ["--tag", "alpha", "--exit", "0", "hello", "world"],
            "exit": 0
        })
    );

    // 3. Added CLI command returns a non-zero exit code when its handler does.
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        Ok(table.clone()),
        ["sample-echo", "--exit", "7", "failing"]
            .into_iter()
            .map(ToOwned::to_owned),
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(7));
    assert_eq!(stderr.as_slice(), b"");
    let reply: Value = serde_json::from_slice(&stdout).expect("json echo output");
    assert_eq!(reply["exit"], 7);

    // 4. Unlisted flags on an added CLI command are refused.
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        Ok(table.clone()),
        ["sample-echo", "--bogus"]
            .into_iter()
            .map(ToOwned::to_owned),
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::from(2));
    let err = String::from_utf8(stderr).expect("utf-8 stderr");
    assert!(err.contains("unexpected argument --bogus"), "{err}");

    // 5. Added MCP tools appear in `tools/list`, receive arguments, and return results.
    let lines = run_mcp_session(
        Ok(table),
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {"name": "sample_sum", "arguments": {"a": 19, "b": 23}}
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {"name": "sample-dual", "arguments": {"label": "from-mcp"}}
            }),
        ],
    )
    .expect("run mcp with sample module");
    assert_eq!(lines.len(), 3);

    let list: Value = serde_json::from_str(&lines[0]).expect("tools/list json");
    let tools = list["result"]["tools"].as_array().expect("tools array");
    assert!(
        tools.iter().any(|tool| {
            tool["name"] == "sample_sum"
                && tool["description"] == "Add two integers from a test module folder."
                && tool["inputSchema"]["required"] == json!(["a", "b"])
        }),
        "tools/list missing sample_sum: {list}"
    );
    assert!(
        tools.iter().any(|tool| tool["name"] == "sample-dual"),
        "tools/list missing sample-dual: {list}"
    );

    let sum_reply: Value = serde_json::from_str(&lines[1]).expect("sample_sum json");
    assert_eq!(sum_reply["result"]["isError"], false);
    assert_eq!(sum_reply["result"]["structuredContent"], json!({"sum": 42}));

    let dual_reply: Value = serde_json::from_str(&lines[2]).expect("sample-dual json");
    assert_eq!(dual_reply["result"]["isError"], false);
    assert_eq!(
        dual_reply["result"]["structuredContent"],
        json!({"dual": "from-mcp"})
    );
}

#[test]
fn a_fault_inside_one_tool_is_a_refusal_and_the_session_goes_on() {
    let faulty = CommandEntry::mcp(
        "sample_fault",
        McpEntry::new(
            "Fail as a fault in the tool would.",
            json!({"type": "object", "additionalProperties": false}),
            |_, _| panic!("index 7 is past the end"),
        ),
    );
    let table = CommandTable::with_modules([
        ("sample", sample_module::entries()),
        ("faulty", vec![faulty]),
    ]);
    let ask = |id: u32, name: &str, arguments: Value| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
               "params": {"name": name, "arguments": arguments}})
    };
    let lines = run_mcp_session(
        table,
        &[
            ask(1, "sample_fault", json!({})),
            ask(2, "sample_sum", json!({"a": 19, "b": 23})),
        ],
    )
    .expect("the session outlives the fault");
    let reply = |index: usize| serde_json::from_str::<Value>(&lines[index]).expect("a reply");
    let fault = &reply(0)["result"];
    assert_eq!(fault["isError"], true);
    let fault = &fault["structuredContent"];
    assert_eq!(fault["error_code"], "tool-fault");
    let why = fault["error"].as_str().expect("why");
    assert!(
        why.contains("sample_fault") && why.contains("index 7 is past the end"),
        "{why}"
    );
    assert_eq!(reply(1)["result"]["structuredContent"], json!({"sum": 42}));
}

#[test]
fn duplicate_entry_is_refused_at_startup_naming_both() {
    let env = ProcessEnvironment::default();

    // 1. Duplicate against a built-in CLI command name (`run`).
    let cli_clash = CommandTable::with_modules([(
        "clash-cli",
        vec![CommandEntry::cli(
            "run",
            CliEntry::new("A duplicate.", &[], &["thrum run (duplicate)"], |_, _| {
                ExitCode::SUCCESS
            }),
        )],
    )]);
    assert_eq!(
        cli_clash.as_ref().err(),
        Some(&CommandTableError::DuplicateEntry {
            name: "run".to_owned(),
            first_owner: "core".to_owned(),
            second_owner: "clash-cli".to_owned(),
        })
    );
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        cli_clash,
        ["help".to_owned()],
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(stdout.as_slice(), b"");
    let err = String::from_utf8(stderr).expect("utf-8 stderr");
    assert!(
        err.contains("run") && err.contains("core") && err.contains("clash-cli"),
        "duplicate CLI error must name the command and both owners: {err}"
    );

    // 2. Duplicate against a built-in MCP tool name (`picture`).
    let mcp_clash = CommandTable::with_modules([(
        "clash-mcp",
        vec![CommandEntry::mcp(
            "picture",
            McpEntry::new("duplicate picture", json!({"type": "object"}), |_, _| {
                Ok(json!({}))
            }),
        )],
    )]);
    assert_eq!(
        mcp_clash.as_ref().err(),
        Some(&CommandTableError::DuplicateEntry {
            name: "picture".to_owned(),
            first_owner: "core".to_owned(),
            second_owner: "clash-mcp".to_owned(),
        })
    );
    let mcp_err = run_mcp_session(
        mcp_clash,
        &[json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})],
    )
    .expect_err("MCP startup must refuse duplicate tool name");
    assert!(
        mcp_err.contains("picture") && mcp_err.contains("core") && mcp_err.contains("clash-mcp"),
        "duplicate MCP error must name the tool and both owners: {mcp_err}"
    );

    // 3. Duplicate between two feature modules (`module-a` and `module-b`).
    let peer_clash = CommandTable::with_modules([
        (
            "module-a",
            vec![CommandEntry::cli(
                "shared-cmd",
                CliEntry::new("Shared.", &[], &["thrum shared-cmd"], |_, _| {
                    ExitCode::SUCCESS
                }),
            )],
        ),
        (
            "module-b",
            vec![CommandEntry::mcp(
                "shared-cmd",
                McpEntry::new("clash", json!({"type": "object"}), |_, _| Ok(json!({}))),
            )],
        ),
    ]);
    assert_eq!(
        peer_clash.as_ref().err(),
        Some(&CommandTableError::DuplicateEntry {
            name: "shared-cmd".to_owned(),
            first_owner: "module-a".to_owned(),
            second_owner: "module-b".to_owned(),
        })
    );
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = thrum_cli::entry_with_table(
        peer_clash,
        ["shared-cmd".to_owned()],
        None,
        &env,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, ExitCode::FAILURE);
    let err = String::from_utf8(stderr).expect("utf-8 stderr");
    assert!(
        err.contains("shared-cmd") && err.contains("module-a") && err.contains("module-b"),
        "duplicate peer error must name the entry and both owners: {err}"
    );
}
