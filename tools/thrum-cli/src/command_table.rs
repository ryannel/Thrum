//! Unified command table for `thrum` CLI commands and `thrum mcp` tools.
//!
//! Every CLI subcommand and every MCP tool is registered here once. Feature modules
//! (`review`, `playtest`, `bench`, `bake`) contribute their entries from their own
//! folder without editing any shared file.

use std::{collections::HashMap, fmt, io::Write, path::Path, process::ExitCode};

use serde_json::{Value, json};

use crate::ProcessEnvironment;

mod builtin;

/// One `--flag` of a command, as `thrum <command> --help` and `thrum describe` show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flag {
    pub(crate) name: &'static str,
    pub(crate) value: Option<&'static str>,
    pub(crate) help: &'static str,
}

impl Flag {
    /// A flag that takes no value.
    #[must_use]
    pub const fn new(name: &'static str, help: &'static str) -> Self {
        Self {
            name,
            value: None,
            help,
        }
    }

    /// A flag that takes a value, named as the help shows it, such as `<file>` or `text|json`.
    #[must_use]
    pub const fn taking(name: &'static str, value: &'static str, help: &'static str) -> Self {
        Self {
            name,
            value: Some(value),
            help,
        }
    }
}

/// The flag of every command that finishes: with `json`, one document on standard output.
pub(crate) const FORMAT: Flag = Flag::taking(
    "--message-format",
    "text|json",
    "Print text (default) or one JSON document, a refusal included",
);

/// Flags the proof and capture harnesses pass to `run`, `serve` and `shot`.
const PROOF_FLAGS: &[Flag] = &[
    Flag::taking(
        "--proof-window",
        "<folder>",
        "Open a proof window and write its frames",
    ),
    Flag::taking("--capture-fixed", "<folder>", "Capture at fixed ticks"),
    Flag::taking(
        "--capture-realtime",
        "<folder>",
        "Capture on the game's clock",
    ),
    Flag::taking("--capture-plan", "<file>", "What to capture"),
    Flag::taking(
        "--window-interface-proof",
        "<file>",
        "Record what the interface did",
    ),
    Flag::taking("--window-witness", "<file>", "Record what the window did"),
    Flag::taking(
        "--window-pointer-proof",
        "<file>",
        "Record what the pointer did",
    ),
    Flag::taking("--shot-size", "<width>x<height>", "A shot's size in pixels"),
    Flag::taking("--shot-witness", "<file>", "Record what a shot drew"),
    Flag::taking("--shot-density", "<scale>", "A shot's pixels per point"),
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
    /// Whether the command line asked for `--message-format json`.
    pub json: bool,
}

impl CliContext<'_> {
    /// Report a refusal in the format asked for. Its code settles the exit code.
    pub fn refuse(&mut self, error: &(dyn std::error::Error + 'static)) -> ExitCode {
        crate::fail_to(error, self.json, self.stdout, self.stderr)
    }

    /// Print what the command answers with, as one JSON document or as `text`.
    pub fn answer(&mut self, document: &Value, text: &str) -> ExitCode {
        match crate::answer(self.stdout, document, text, self.json) {
            Ok(code) => code,
            Err(error) => self.refuse(error.as_ref()),
        }
    }

    /// Report that the command line was not understood.
    pub fn misread(&mut self, error: &str) -> ExitCode {
        let refusal = crate::refusal::Refusal::new("invalid-command", error);
        crate::fail_to(&refusal, self.json, self.stdout, self.stderr)
    }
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

/// Handler for a module-contributed MCP tool. Its error keeps its code on the way out.
pub type McpHandler = fn(&McpContext<'_>, &Value) -> Result<Value, Box<dyn std::error::Error>>;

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
    Describe,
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
    pub(crate) summary: &'static str,
    pub(crate) flags: &'static [Flag],
    /// Flags of the repository's own harnesses, which the help keeps apart.
    pub(crate) extra_flags: &'static [Flag],
    pub(crate) help: Vec<HelpLine>,
    pub(crate) validate: Option<ArgValidator>,
    pub(crate) run: CliRun,
}

impl CliEntry {
    /// Define a CLI command contributed by a module folder. `summary` is the sentence its
    /// `--help` opens with.
    pub fn new(
        summary: &'static str,
        flags: &'static [Flag],
        help: &'static [&'static str],
        run: CliHandler,
    ) -> Self {
        Self {
            summary,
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
        summary: &'static str,
        flags: &'static [Flag],
        extra_flags: &'static [Flag],
        help: &[(usize, &'static str)],
    ) -> Self {
        Self {
            summary,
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
            .map(|flag| flag.name)
            .chain(["--help"])
            .collect()
    }

    /// Whether the command answers with one JSON document when asked.
    pub(crate) fn answers_in_json(&self) -> bool {
        self.flags.iter().any(|flag| flag.name == FORMAT.name)
    }
}

#[derive(Clone)]
pub(crate) enum McpRun {
    Builtin,
    Module(McpHandler),
}

/// Arguments that a tool needs only when another argument has one value.
#[derive(Debug, Clone, Copy)]
pub struct Need {
    /// The deciding argument, as a dotted path such as `group.by`.
    pub field: &'static str,
    /// The value that brings the need.
    pub value: &'static str,
    /// The arguments then needed, beside the deciding one.
    pub needs: &'static [&'static str],
}

/// The MCP half of a command table entry.
#[derive(Clone)]
pub struct McpEntry {
    pub(crate) description: &'static str,
    pub(crate) input_schema: Value,
    pub(crate) needs: &'static [Need],
    /// Whether `tools/list` leaves it out and the tool `more` calls it.
    pub(crate) seldom: bool,
    pub(crate) run: McpRun,
}

impl McpEntry {
    /// Define an MCP tool contributed by a module folder.
    pub fn new(description: &'static str, input_schema: Value, run: McpHandler) -> Self {
        Self {
            description,
            input_schema,
            needs: &[],
            seldom: false,
            run: McpRun::Module(run),
        }
    }

    /// Name the arguments that one operation needs, which JSON Schema for tools cannot say.
    #[must_use]
    pub fn with_needs(mut self, needs: &'static [Need]) -> Self {
        self.needs = needs;
        self
    }

    /// Leave it out of the list that every client reads into every conversation. The tool `more`
    /// names it and calls it.
    #[must_use]
    pub fn seldom(mut self) -> Self {
        self.seldom = true;
        self
    }

    pub(crate) fn builtin(description: &'static str, input_schema: Value) -> Self {
        Self {
            description,
            input_schema,
            needs: &[],
            seldom: false,
            run: McpRun::Builtin,
        }
    }
}

/// Cut a schema to what helps somebody write a call. A shape with an example needs no more.
fn brief(schema: &mut Value) {
    match schema {
        Value::Object(fields) => {
            fields.remove("additionalProperties");
            // The server says so to whoever breaks these.
            for bound in [0, 1] {
                if fields.get("minimum") == Some(&bound.into()) {
                    fields.remove("minimum");
                }
            }
            fields.remove("uniqueItems");
            if fields.get("maximum").and_then(Value::as_u64) > Some(1000) {
                fields.remove("maximum");
            }
            if fields.contains_key("examples") {
                fields.remove("items");
                fields.remove("properties");
            }
            fields.values_mut().for_each(brief);
        }
        Value::Array(items) => items.iter_mut().for_each(brief),
        _ => {}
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

    /// What `tools/list` answers. A client reads it into every conversation, so it has the tools
    /// used most, and of each schema what a caller needs to write a call: the server refuses the
    /// rest by name, and `describe` has it whole.
    pub fn listed_tools(&self) -> Vec<Value> {
        let tools = self.entries.iter().filter_map(|entry| {
            let mcp = entry.mcp.as_ref().filter(|mcp| !mcp.seldom)?;
            let mut schema = mcp.input_schema.clone();
            brief(&mut schema);
            Some(json!({
                "name": entry.name,
                "description": mcp.description,
                "inputSchema": schema,
            }))
        });
        tools.collect()
    }

    /// Every tool with its whole schema.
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
        let known = self.find_cli(name).map_or_default(CliEntry::accepted_flags);
        let near = crate::refusal::nearest(flag, known, 1);
        let hint = near
            .first()
            .map_or_else(String::new, |near| format!("Did you mean {near}? "));
        Err(format!(
            "unexpected argument {option}. {hint}`thrum {name} --help` lists the flags"
        ))
    }

    /// What `thrum <command> --help` prints: what it is for, its usage, flags and exit codes.
    pub(crate) fn command_help(&self, name: &str) -> Option<String> {
        use fmt::Write as _;
        let cli = self.find_cli(name)?;
        let mut text = format!("thrum {name}: {}\n", cli.summary);
        for (index, line) in cli.help.iter().enumerate() {
            let lead = if index == 0 { "usage:" } else { "      " };
            let _written = write!(text, "\n{lead} {}", line.text);
        }
        let named = |flag: &Flag| match flag.value {
            Some(value) => format!("{} {value}", flag.name),
            None => flag.name.to_owned(),
        };
        let help = Flag::new("--help", "Print this");
        let flags: Vec<_> = cli.flags.iter().chain([&help]).collect();
        let width = flags
            .iter()
            .map(|flag| named(flag).len())
            .max()
            .unwrap_or(0);
        let width = width.min(36);
        text.push_str("\n\nflags:");
        for flag in flags {
            let _written = write!(text, "\n  {:width$}  {}", named(flag), flag.help);
        }
        if !cli.extra_flags.is_empty() {
            let names: Vec<_> = cli.extra_flags.iter().map(|flag| flag.name).collect();
            let _written = write!(
                text,
                "\n\nThrum's own test harnesses also pass {}.",
                names.join(", ")
            );
        }
        text.push_str("\n\nexit codes:");
        for ending in crate::refusal::Ending::ALL {
            let _written = write!(text, "\n  {}  {}", ending.code(), ending.meaning());
        }
        let _written = write!(
            text,
            "\n\n`thrum docs <name>` looks up anything named here, and `thrum describe` lists what Thrum offers."
        );
        Some(text)
    }

    /// Every entry, in table order.
    pub(crate) fn entries(&self) -> &[CommandEntry] {
        &self.entries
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
    let mut tools = crate::mcp::schemas::builtin_tools();
    let mut entries: Vec<_> = builtin::commands()
        .into_iter()
        .map(|(name, cli)| {
            match tools.iter().position(|(tool, _)| *tool == name) {
                // A command and a tool of one name are one entry.
                Some(at) => CommandEntry::both(name, cli, tools.remove(at).1),
                None => CommandEntry::cli(name, cli),
            }
        })
        .collect();
    entries.extend(
        tools
            .into_iter()
            .map(|(name, mcp)| CommandEntry::mcp(name, mcp)),
    );
    entries
}
