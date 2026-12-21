//! Unified command table for `thrum` CLI commands and `thrum mcp` tools.
//!
//! Every CLI subcommand and every MCP tool is registered here once. Feature modules
//! (`review`, `playtest`, `bench`, `bake`) contribute their entries from their own
//! folder without editing any shared file.

use std::{collections::HashMap, fmt, io::Write, path::Path, process::ExitCode};

use serde_json::{Value, json};

use crate::ProcessEnvironment;

/// Flags the proof and capture harnesses pass to `run`, `serve` and `shot`.
const PROOF_FLAGS: [&str; 10] = [
    "--proof-window",
    "--capture-fixed",
    "--capture-realtime",
    "--capture-plan",
    "--window-interface-proof",
    "--window-witness",
    "--window-pointer-proof",
    "--shot-size",
    "--shot-witness",
    "--shot-density",
];

/// Errors raised when assembling or validating the tool's command table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandTableError {
    /// Two command table entries claimed the same name.
    DuplicateEntry {
        /// The clashing command or MCP tool name.
        name: String,
        /// The owner that registered the name first.
        first_owner: String,
        /// The owner that attempted to register the name again.
        second_owner: String,
    },
    /// An entry declared neither a CLI command nor an MCP tool.
    EmptyEntry {
        /// The entry's name.
        name: String,
        /// The owner that registered the empty entry.
        owner: String,
    },
}

impl fmt::Display for CommandTableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateEntry {
                name,
                first_owner,
                second_owner,
            } => write!(
                f,
                "duplicate command table entry `{name}`: already registered by `{first_owner}`, also registered by `{second_owner}`"
            ),
            Self::EmptyEntry { name, owner } => write!(
                f,
                "command table entry `{name}` from `{owner}` has neither a CLI command nor an MCP tool"
            ),
        }
    }
}

impl std::error::Error for CommandTableError {}

/// Execution context passed to a module-contributed CLI command handler.
pub struct CliContext<'a> {
    /// Working directory the command runs in.
    pub directory: &'a Path,
    /// Process environment inputs.
    pub environment: &'a ProcessEnvironment,
    /// Standard output sink.
    pub stdout: &'a mut dyn Write,
    /// Standard error sink.
    pub stderr: &'a mut dyn Write,
}

/// Handler for a module-contributed CLI command.
pub type CliHandler = fn(&mut CliContext<'_>, &[String]) -> ExitCode;

/// Optional argument validator for syntax checks without running a command.
pub type ArgValidator = fn(&[String]) -> Result<(), String>;

/// Execution context passed to a module-contributed MCP tool handler.
pub struct McpContext<'a> {
    /// Working directory the server runs in.
    pub directory: &'a Path,
    /// Process environment inputs.
    pub environment: &'a ProcessEnvironment,
}

/// Handler for a module-contributed MCP tool.
pub type McpHandler = fn(&McpContext<'_>, &Value) -> Result<Value, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HelpLine {
    pub(crate) text: &'static str,
    pub(crate) order: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuiltinCli {
    New,
    Run,
    Serve,
    Check,
    Shot,
    Export,
    Trace,
    Tools,
    Mcp,
    Docs,
    Inspect,
    Help,
}

#[derive(Clone)]
pub(crate) enum CliRun {
    Builtin(BuiltinCli),
    Module(CliHandler),
}

/// The CLI half of a command table entry.
#[derive(Clone)]
pub struct CliEntry {
    pub(crate) flags: &'static [&'static str],
    pub(crate) extra_flags: &'static [&'static str],
    pub(crate) help: Vec<HelpLine>,
    pub(crate) validate: Option<ArgValidator>,
    pub(crate) run: CliRun,
}

impl CliEntry {
    /// Define a CLI command contributed by a module folder.
    pub fn new(
        flags: &'static [&'static str],
        help: &'static [&'static str],
        run: CliHandler,
    ) -> Self {
        Self {
            flags,
            extra_flags: &[],
            help: help
                .iter()
                .map(|&text| HelpLine { text, order: None })
                .collect(),
            validate: None,
            run: CliRun::Module(run),
        }
    }

    /// Attach an optional argument validator checked without running the command.
    #[must_use]
    pub fn with_validator(mut self, validate: ArgValidator) -> Self {
        self.validate = Some(validate);
        self
    }

    fn builtin(
        kind: BuiltinCli,
        flags: &'static [&'static str],
        extra_flags: &'static [&'static str],
        help: &[(usize, &'static str)],
    ) -> Self {
        Self {
            flags,
            extra_flags,
            help: help
                .iter()
                .map(|&(order, text)| HelpLine {
                    text,
                    order: Some(order),
                })
                .collect(),
            validate: None,
            run: CliRun::Builtin(kind),
        }
    }

    /// All `--flag` names this CLI command accepts, including `--help`.
    pub(crate) fn accepted_flags(&self) -> Vec<&'static str> {
        self.flags
            .iter()
            .chain(self.extra_flags.iter())
            .copied()
            .chain(["--help"])
            .collect()
    }
}

#[derive(Clone)]
pub(crate) enum McpRun {
    Builtin,
    Module(McpHandler),
}

/// The MCP half of a command table entry.
#[derive(Clone)]
pub struct McpEntry {
    pub(crate) description: &'static str,
    pub(crate) input_schema: Value,
    pub(crate) run: McpRun,
}

impl McpEntry {
    /// Define an MCP tool contributed by a module folder.
    pub fn new(description: &'static str, input_schema: Value, run: McpHandler) -> Self {
        Self {
            description,
            input_schema,
            run: McpRun::Module(run),
        }
    }

    pub(crate) fn builtin(description: &'static str, input_schema: Value) -> Self {
        Self {
            description,
            input_schema,
            run: McpRun::Builtin,
        }
    }
}

/// One entry in the tool's unified command table: a CLI command, an MCP tool, or both.
#[derive(Clone)]
pub struct CommandEntry {
    pub(crate) name: &'static str,
    pub(crate) cli: Option<CliEntry>,
    pub(crate) mcp: Option<McpEntry>,
}

impl CommandEntry {
    /// Create an entry that provides a CLI command.
    pub fn cli(name: &'static str, cli: CliEntry) -> Self {
        Self {
            name,
            cli: Some(cli),
            mcp: None,
        }
    }

    /// Create an entry that provides an MCP tool.
    pub fn mcp(name: &'static str, mcp: McpEntry) -> Self {
        Self {
            name,
            cli: None,
            mcp: Some(mcp),
        }
    }

    /// Create an entry that provides both a CLI command and an MCP tool under the same name.
    pub fn both(name: &'static str, cli: CliEntry, mcp: McpEntry) -> Self {
        Self {
            name,
            cli: Some(cli),
            mcp: Some(mcp),
        }
    }

    /// The entry's registered command or MCP tool name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Usage lines contributed to `thrum help` by this entry, if it defines a CLI command.
    #[must_use]
    pub fn cli_help_lines(&self) -> Vec<&'static str> {
        self.cli
            .as_ref()
            .map_or_default(|cli| cli.help.iter().map(|line| line.text).collect())
    }

    /// The `tools/list` schema entry contributed by this entry, if it defines an MCP tool.
    #[must_use]
    pub fn mcp_tool_schema(&self) -> Option<Value> {
        let mcp = self.mcp.as_ref()?;
        Some(json!({
            "name": self.name,
            "description": mcp.description,
            "inputSchema": mcp.input_schema,
        }))
    }
}

type ModuleEntriesFn = fn() -> Vec<CommandEntry>;

/// The four feature-module folders wired into the default command table.
pub(crate) const MODULE_FOLDERS: &[(&str, ModuleEntriesFn)] = &[
    ("review", crate::review::entries),
    ("playtest", crate::playtest::entries),
    ("bench", crate::bench::entries),
    ("bake", crate::bake::entries),
];

/// The validated, unified command table for `thrum` and `thrum mcp`.
#[derive(Clone)]
pub struct CommandTable {
    entries: Vec<CommandEntry>,
}

impl CommandTable {
    /// Build the command table containing only the built-in (`core`) entries.
    ///
    /// # Errors
    /// Returns [`CommandTableError`] if any two built-in entries share a name or an entry defines
    /// neither a CLI command nor an MCP tool.
    pub fn builtin_table() -> Result<Self, CommandTableError> {
        Self::from_sources([("core", builtin_entries())])
    }

    /// Build the default command table from built-in entries and the four module folders.
    ///
    /// # Errors
    /// Returns [`CommandTableError`] if any two entries share a name or an entry defines neither
    /// a CLI command nor an MCP tool.
    pub fn default_table() -> Result<Self, CommandTableError> {
        Self::from_sources(
            std::iter::once(("core", builtin_entries()))
                .chain(MODULE_FOLDERS.iter().map(|&(owner, load)| (owner, load()))),
        )
    }

    /// Build a command table from the default sources plus additional module contributors.
    ///
    /// # Errors
    /// Returns [`CommandTableError`] if any two entries share a name or an entry defines neither
    /// a CLI command nor an MCP tool.
    pub fn with_modules<'a>(
        extra: impl IntoIterator<Item = (&'a str, Vec<CommandEntry>)>,
    ) -> Result<Self, CommandTableError> {
        let mut sources: Vec<(&str, Vec<CommandEntry>)> = Vec::new();
        sources.push(("core", builtin_entries()));
        for &(owner, load) in MODULE_FOLDERS {
            sources.push((owner, load()));
        }
        sources.extend(extra);
        Self::from_sources(sources)
    }

    /// Assemble and validate a command table from `(owner, entries)` pairs.
    ///
    /// # Errors
    /// Returns [`CommandTableError`] if any two entries share a name or an entry defines neither
    /// a CLI command nor an MCP tool.
    pub fn from_sources<'a>(
        sources: impl IntoIterator<Item = (&'a str, Vec<CommandEntry>)>,
    ) -> Result<Self, CommandTableError> {
        let mut entries = Vec::new();
        let mut owners: HashMap<String, String> = HashMap::new();
        for (owner, module_entries) in sources {
            for entry in module_entries {
                if entry.cli.is_none() && entry.mcp.is_none() {
                    return Err(CommandTableError::EmptyEntry {
                        name: entry.name.to_owned(),
                        owner: owner.to_owned(),
                    });
                }
                if let Some(first_owner) = owners.get(entry.name) {
                    return Err(CommandTableError::DuplicateEntry {
                        name: entry.name.to_owned(),
                        first_owner: first_owner.clone(),
                        second_owner: owner.to_owned(),
                    });
                }
                owners.insert(entry.name.to_owned(), owner.to_owned());
                entries.push(entry);
            }
        }
        Ok(Self { entries })
    }

    /// Produce the full `thrum help` usage block from the table's CLI entries.
    pub fn help(&self) -> String {
        let mut lines: Vec<(usize, usize, &str)> = Vec::new();
        let mut seq = 0usize;
        for entry in &self.entries {
            if let Some(cli) = &entry.cli {
                for line in &cli.help {
                    lines.push((line.order.unwrap_or(usize::MAX), seq, line.text));
                    seq += 1;
                }
            }
        }
        lines.sort_by_key(|&(order, seq, _)| (order, seq));
        let mut out = String::new();
        for (index, (_, _, text)) in lines.into_iter().enumerate() {
            if index == 0 {
                out.push_str("usage: ");
            } else {
                out.push('\n');
                out.push_str("       ");
            }
            out.push_str(text);
        }
        out
    }

    /// Produce the `tools/list` schema array from the table's MCP entries.
    pub fn mcp_tool_schemas(&self) -> Vec<Value> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let mcp = entry.mcp.as_ref()?;
                Some(json!({
                    "name": entry.name,
                    "description": mcp.description,
                    "inputSchema": mcp.input_schema,
                }))
            })
            .collect()
    }

    /// Look up a CLI command entry by name.
    pub(crate) fn find_cli(&self, name: &str) -> Option<&CliEntry> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.cli.as_ref())
    }

    /// Look up an MCP tool entry by name.
    pub(crate) fn find_mcp(&self, name: &str) -> Option<&McpEntry> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.mcp.as_ref())
    }

    /// Iterate over all CLI command names and their accepted flags (including `--help`).
    pub(crate) fn cli_commands(
        &self,
    ) -> impl Iterator<Item = (&'static str, Vec<&'static str>)> + '_ {
        self.entries.iter().filter_map(|entry| {
            let cli = entry.cli.as_ref()?;
            Some((entry.name, cli.accepted_flags()))
        })
    }

    /// Check whether `option` is allowed for CLI command `name`.
    pub(crate) fn check_cli_flag(&self, name: &str, option: &str) -> Result<(), String> {
        let flag = option.split_once('=').map_or(option, |(flag, _)| flag);
        if !flag.starts_with("--") || flag == "--help" {
            return Ok(());
        }
        if let Some(cli) = self.find_cli(name)
            && cli.accepted_flags().contains(&flag)
        {
            return Ok(());
        }
        Err(format!("unexpected argument {option}"))
    }
}

/// Report the four module folders wired into the default table and their contributed entries.
#[doc(hidden)]
pub fn module_folder_entries() -> Vec<(&'static str, Vec<CommandEntry>)> {
    MODULE_FOLDERS
        .iter()
        .map(|&(name, load)| (name, load()))
        .collect()
}

/// Report the four module folders wired into the default table and how many entries each gives.
#[doc(hidden)]
pub fn module_folder_counts() -> Vec<(&'static str, usize)> {
    MODULE_FOLDERS
        .iter()
        .map(|&(name, load)| (name, load().len()))
        .collect()
}

fn builtin_entries() -> Vec<CommandEntry> {
    let mut mcp_tools = crate::mcp::schemas::builtin_tools().into_iter();
    let mut take_mcp = |expected: &str| {
        let (name, entry) = mcp_tools
            .next()
            .unwrap_or_else(|| panic!("missing built-in MCP tool `{expected}`"));
        assert_eq!(name, expected, "built-in MCP tool order mismatch");
        entry
    };

    let mut entries = vec![
        CommandEntry::cli(
            "new",
            CliEntry::builtin(
                BuiltinCli::New,
                &["--template"],
                &[],
                &[(
                    0,
                    "thrum new <folder> [--template 2d|platformer|top-down|multiplayer]",
                )],
            ),
        ),
        CommandEntry::cli(
            "run",
            CliEntry::builtin(
                BuiltinCli::Run,
                &[
                    "--mac",
                    "--web",
                    "--ios",
                    "--offscreen",
                    "--scene",
                    "--record",
                    "--replay",
                    "--replay-start",
                    "--host",
                    "--bind",
                    "--join",
                    "--slot-directory",
                    "--pad-script",
                    "--pad-trace",
                ],
                &PROOF_FLAGS,
                &[
                    (
                        1,
                        "thrum run [--mac|--web|--ios] [--scene <name>] [--record <file>|--replay <file>]",
                    ),
                    (2, "thrum run --offscreen [--scene <name>]"),
                    (4, "thrum run [--mac|--web] [--host|--join <ticket>]"),
                    (5, "thrum run --ios --join <invite link|code|ticket>"),
                ],
            ),
        ),
        CommandEntry::cli(
            "serve",
            CliEntry::builtin(
                BuiltinCli::Serve,
                &["--port", "--bind", "--slot-directory", "--match-trace"],
                &PROOF_FLAGS,
                &[(3, "thrum serve [--port <port>|--bind <address>]")],
            ),
        ),
        CommandEntry::mcp("start", take_mcp("start")),
        CommandEntry::mcp("reload", take_mcp("reload")),
        CommandEntry::mcp("stop", take_mcp("stop")),
        CommandEntry::mcp("experiment", take_mcp("experiment")),
        CommandEntry::both(
            "check",
            CliEntry::builtin(
                BuiltinCli::Check,
                &["--message-format"],
                &[],
                &[(6, "thrum check [--message-format text|json]")],
            ),
            take_mcp("check"),
        ),
        CommandEntry::both(
            "inspect",
            CliEntry::builtin(
                BuiltinCli::Inspect,
                &["--message-format"],
                &[],
                &[(13, "thrum inspect [<file>] [--message-format text|json]")],
            ),
            take_mcp("inspect"),
        ),
        CommandEntry::cli(
            "shot",
            CliEntry::builtin(
                BuiltinCli::Shot,
                &["--scene", "--record", "--replay"],
                &PROOF_FLAGS,
                &[(8, "thrum shot <file>")],
            ),
        ),
        CommandEntry::cli(
            "export",
            CliEntry::builtin(
                BuiltinCli::Export,
                &["--mac", "--web", "--ios", "--server", "--out"],
                &[],
                &[(
                    7,
                    "thrum export --mac|--web|--ios|--server [--out <folder>]",
                )],
            ),
        ),
        CommandEntry::cli(
            "trace",
            CliEntry::builtin(
                BuiltinCli::Trace,
                &[
                    "--live",
                    "--tick",
                    "--input",
                    "--pictures",
                    "--costs",
                    "--web",
                    "--width",
                    "--height",
                    "--message-format",
                ],
                &[],
                &[(
                    9,
                    "thrum trace <recording>|--live --tick <T> [--input <spec>] [--pictures <dir>] [--costs] [--web] [--width <pixels> --height <pixels>] [--message-format=json]",
                )],
            ),
        ),
        CommandEntry::cli(
            "tools",
            CliEntry::builtin(BuiltinCli::Tools, &[], &[], &[(10, "thrum tools")]),
        ),
        CommandEntry::cli(
            "mcp",
            CliEntry::builtin(BuiltinCli::Mcp, &[], &[], &[(11, "thrum mcp")]),
        ),
        CommandEntry::cli(
            "docs",
            CliEntry::builtin(
                BuiltinCli::Docs,
                &["--full"],
                &[],
                &[(12, "thrum docs [<chapter>|--full]")],
            ),
        ),
        CommandEntry::cli("help", CliEntry::builtin(BuiltinCli::Help, &[], &[], &[])),
    ];

    for (name, mcp) in mcp_tools {
        entries.push(CommandEntry::mcp(name, mcp));
    }
    entries
}
