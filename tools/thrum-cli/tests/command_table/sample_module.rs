//! Sample module in its own folder, touching no shared file of `thrum-cli`.

use std::process::ExitCode;

use serde_json::{Value, json};
use thrum_cli::command_table::{CliContext, CliEntry, CommandEntry, Flag, McpContext, McpEntry};

pub(super) fn entries() -> Vec<CommandEntry> {
    vec![
        CommandEntry::cli(
            "sample-echo",
            CliEntry::new(
                "Echo words from a test module folder.",
                const {
                    &[
                        Flag::taking("--tag", "<label>", "A label to echo"),
                        Flag::taking("--exit", "<code>", "The exit code to end with"),
                    ]
                },
                &["thrum sample-echo [--tag <label>] [--exit <code>] <words...>"],
                run_echo,
            ),
        ),
        CommandEntry::mcp(
            "sample_sum",
            McpEntry::new(
                "Add two integers from a test module folder.",
                json!({
                    "type": "object",
                    "properties": {
                        "a": {"type": "integer"},
                        "b": {"type": "integer"}
                    },
                    "required": ["a", "b"],
                    "additionalProperties": false
                }),
                run_sum,
            ),
        ),
        CommandEntry::both(
            "sample-dual",
            CliEntry::new(
                "Echo a label from both CLI and MCP.",
                const { &[Flag::taking("--label", "<text>", "The label to echo")] },
                &["thrum sample-dual [--label <text>]"],
                run_dual_cli,
            ),
            McpEntry::new(
                "Echo a label from both CLI and MCP.",
                json!({
                    "type": "object",
                    "properties": {
                        "label": {"type": "string"}
                    },
                    "required": ["label"],
                    "additionalProperties": false
                }),
                run_dual_mcp,
            ),
        ),
    ]
}

fn run_echo(context: &mut CliContext<'_>, args: &[String]) -> ExitCode {
    let mut exit_code = 0u8;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--exit"
            && let Some(raw) = args.get(index + 1)
            && let Ok(parsed) = raw.parse::<u8>()
        {
            exit_code = parsed;
            index += 2;
            continue;
        }
        index += 1;
    }
    let payload = json!({
        "args": args,
        "exit": exit_code,
    });
    let _written = writeln!(context.stdout, "{payload}");
    ExitCode::from(exit_code)
}

fn run_sum(_context: &McpContext<'_>, input: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let a = input["a"]
        .as_i64()
        .ok_or_else(|| "a must be an integer".to_owned())?;
    let b = input["b"]
        .as_i64()
        .ok_or_else(|| "b must be an integer".to_owned())?;
    Ok(json!({ "sum": a + b }))
}

fn run_dual_cli(context: &mut CliContext<'_>, args: &[String]) -> ExitCode {
    let _written = writeln!(context.stdout, "dual-cli: {}", args.join(" "));
    ExitCode::SUCCESS
}

fn run_dual_mcp(
    _context: &McpContext<'_>,
    input: &Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    let label = input["label"]
        .as_str()
        .ok_or_else(|| "label must be a string".to_owned())?;
    Ok(json!({ "dual": label }))
}
