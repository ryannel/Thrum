//! CPU guards for the unified command table (`GAME-SDK` WP119).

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

/// Exact `thrum help` output before WP119 (from `args::USAGE` + trailing newline).
const PRE_WP119_HELP: &str = "\
usage: thrum new <folder> [--template 2d|platformer|top-down|multiplayer]
       thrum run [--mac|--web|--ios] [--scene <name>] [--record <file>|--replay <file>]
       thrum run --offscreen [--scene <name>]
       thrum serve [--port <port>|--bind <address>]
       thrum run [--mac|--web] [--host|--join <ticket>]
       thrum run --ios --join <invite link|code|ticket>
       thrum check [--message-format text|json]
       thrum export --mac|--web|--ios|--server [--out <folder>]
       thrum shot <file>
       thrum trace <recording>|--live --tick <T> [--input <spec>] [--pictures <dir>] [--costs] [--web] [--width <pixels> --height <pixels>] [--message-format=json]
       thrum tools
       thrum mcp
       thrum docs [<chapter>|--full]
";

/// Exact `tools/list` JSON-RPC response line produced by `thrum mcp` before WP119.
const PRE_WP119_TOOLS_LIST: &str = include_str!("command_table/pre_wp119_tools_list.json");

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

#[test]
fn help_and_tools_list_match_pre_wp119_byte_for_byte() {
    // 1. In-process `thrum help` from the default command table.
    let env = ProcessEnvironment::default();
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
    assert!(
        stderr.is_empty(),
        "unexpected stderr: {:?}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(
        stdout.as_slice(),
        PRE_WP119_HELP.as_bytes(),
        "thrum help differed from pre-WP119 output"
    );

    // 2. Real `thrum help` binary output matches byte for byte.
    let bin = env!("CARGO_BIN_EXE_thrum");
    let output = Command::new(bin)
        .arg("help")
        .output()
        .expect("run thrum help");
    assert!(output.status.success(), "thrum help failed: {output:?}");
    assert_eq!(output.stdout.as_slice(), PRE_WP119_HELP.as_bytes());
    assert_eq!(output.stderr.as_slice(), b"");

    // 3. In-process `tools/list` from the default command table matches byte for byte.
    let lines = run_mcp_session(
        CommandTable::default_table(),
        &[json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})],
    )
    .expect("serve tools/list");
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].as_bytes(),
        PRE_WP119_TOOLS_LIST.trim_end_matches('\n').as_bytes(),
        "tools/list differed from pre-WP119 output"
    );

    // 4. Real `thrum mcp` binary `tools/list` matches byte for byte.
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
    assert_eq!(output.stdout.as_slice(), PRE_WP119_TOOLS_LIST.as_bytes());
}

#[test]
fn four_module_folders_exist_and_give_empty_lists() {
    assert_eq!(
        thrum_cli::command_table::module_folder_counts(),
        vec![("review", 0), ("playtest", 0), ("bench", 0), ("bake", 0)]
    );
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for folder in ["review", "playtest", "bench", "bake"] {
        let dir = src.join(folder);
        assert!(dir.is_dir(), "missing module folder {}", dir.display());
        let entry_file = dir.join("commands.rs");
        assert!(
            entry_file.is_file(),
            "missing module entry file {}",
            entry_file.display()
        );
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
    assert!(help.starts_with(PRE_WP119_HELP.trim_end_matches('\n')));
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
    assert_eq!(code, ExitCode::FAILURE);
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
fn duplicate_entry_is_refused_at_startup_naming_both() {
    let env = ProcessEnvironment::default();

    // 1. Duplicate against a built-in CLI command name (`run`).
    let cli_clash = CommandTable::with_modules([(
        "clash-cli",
        vec![CommandEntry::cli(
            "run",
            CliEntry::new(&[], &["thrum run (duplicate)"], |_, _| ExitCode::SUCCESS),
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
                CliEntry::new(&[], &["thrum shared-cmd"], |_, _| ExitCode::SUCCESS),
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
