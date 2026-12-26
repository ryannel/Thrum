//! Pipeline shared by the installed command and the repository's existing Cargo alias.

use std::{
    io::{self, BufRead, Write},
    path::Path,
    process::ExitCode,
};

mod args;
mod bake;
mod bench;
mod book;
mod catalog;
mod cloth;
#[doc(hidden)]
pub mod command_table;
mod describe;
pub mod dev_link;
mod direct;
mod edition;
mod editor;
mod engine;
mod export;
mod figure;
mod get;
mod inspect;
mod launch;
mod listen;
mod mcp;
mod metadata;
mod own;
mod playtest;
mod pointed;
mod reach;
mod refusal;
mod review;
mod rules;
mod scene;
mod source;
mod stages;
mod starts;
mod template;
mod tools_page;
mod view;
mod web_tool;
mod written;

use args::{Action, Cook, ExportTarget, GameCommand, Mode};
#[doc(hidden)]
pub use catalog::asset_catalog;
use command_table::{CliContext, CliRun, CommandTable, CommandTableError};
#[doc(hidden)]
pub use engine::compile_one;
use refusal::Refusal;
use serde_json::{Value, json};
use thrum_cook::fs;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default, Debug, PartialEq, Eq)]
enum BuildSchedule {
    #[default]
    Automatic,
    Sequential,
    WindowPrebuild,
}

/// Process inputs for the command pipeline.
#[derive(Default)]
pub struct ProcessEnvironment {
    rustc: Option<std::ffi::OsString>,
    path: Option<std::ffi::OsString>,
    fixture: Option<std::ffi::OsString>,
    web_debug_names: bool,
    schedule: BuildSchedule,
    cargo_home: Option<std::path::PathBuf>,
    engine: engine::Settings,
    browser: tools_page::Browser,
    ios: launch::ios::IosEnvironment,
    /// A live game's silenced output tap, passed to the Mac and simulator shells as launch options.
    sound_tap: Vec<String>,
    /// A match service's launch contract, passed to `thrum serve`'s host as launch options.
    launch_contract: Vec<std::ffi::OsString>,
    /// Compile what the command needs and end there, for a caller who must not hold a device meanwhile.
    only_compile: bool,
    /// How long a trace's replay may go without committing a tick before the tool gives up,
    /// when a test sets it shorter than the tool's own.
    trace_silence: Option<std::time::Duration>,
}

impl ProcessEnvironment {
    /// Select process inputs without letting libraries read process-global configuration.
    pub fn from_vars(
        vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    ) -> Self {
        let vars: Vec<_> = vars.into_iter().collect();
        let mut selected = Self::default();
        let mut default_cargo_home = None;
        let mut lease = None;
        let mut join_offered = false;
        let mut background = None;
        let mut automation = false;
        let (mut tap, mut tap_seconds) = (None, None);
        for (key, value) in vars.iter().cloned() {
            match key.to_str() {
                Some("RUSTC") => selected.rustc = Some(value),
                Some("PATH") => selected.path = Some(value),
                Some("CARGO_HOME") if !value.is_empty() => selected.cargo_home = Some(value.into()),
                Some("HOME") => default_cargo_home = Some(Path::new(&value).join(".cargo")),
                Some("THRUM_PROOF_ASSETS") => selected.fixture = Some(value),
                Some("THRUM_WEB_DEBUG_NAMES") => selected.web_debug_names = value == "1",
                Some("CARGO_BUILD_JOBS" | "CARGO_MAKEFLAGS") => {
                    selected.schedule = BuildSchedule::Sequential;
                }
                Some("THRUM_ONLY_COMPILE") => selected.only_compile = value == "1",
                Some("THRUM_LEASE_BUILD_MODE") => lease = Some(value),
                Some("THRUM_LEASE_BUILD_JOIN") => join_offered = value == "offer",
                Some("THRUM_BROWSER") => selected.browser.program = Some(value),
                Some("THRUM_BACKGROUND") => background = Some(value == "1"),
                Some("THRUM_IOS_DEVICE") => selected.ios.device = value.into_string().ok(),
                Some("THRUM_IOS_WITNESS") => selected.ios.witness = Some(value),
                Some("THRUM_IOS_TOUCH_SCRIPT") => selected.ios.touch_script = Some(value),
                Some("THRUM_SOUND_TAP") => tap = value.into_string().ok(),
                Some("THRUM_SOUND_TAP_SECONDS") => tap_seconds = value.into_string().ok(),
                Some("THRUM_TRACE_SILENCE_MS") => {
                    if let Some(ms) = value.to_str().and_then(|ms| ms.parse().ok()) {
                        selected.trace_silence = Some(std::time::Duration::from_millis(ms));
                    }
                }
                Some(
                    name @ ("THRUM_HOST_BIND"
                    | "THRUM_HOST_EMPTY_SECONDS"
                    | "THRUM_HOST_LONGEST_SECONDS"),
                ) => {
                    let flag = format!("--{}", name.to_ascii_lowercase().replace('_', "-"));
                    selected.launch_contract.extend([flag.into(), value]);
                }
                Some("ORCHESTRATE_ROLE") => {
                    automation = matches!(value.to_str(), Some("build" | "review"));
                }
                _ => (),
            }
        }
        selected.cargo_home = selected.cargo_home.or(default_cargo_home);
        selected.engine = engine::Settings::from_vars(&vars, selected.cargo_home.as_deref());
        // An older prebuild kills the tool at the first game build. Overlap
        // the rules check only if the helper can wait for both results.
        if let Some(mode) = lease
            && selected.schedule == BuildSchedule::Automatic
        {
            selected.schedule = if mode == "prebuild" && join_offered {
                BuildSchedule::WindowPrebuild
            } else {
                BuildSchedule::Sequential
            };
        }
        selected.browser.unattended = background.unwrap_or(automation);
        selected.browser.vars = vars.into();
        if let Some(tap) = tap {
            selected.sound_tap = vec!["--thrum-sound-tap".into(), tap];
            if let Some(seconds) = tap_seconds {
                selected
                    .sound_tap
                    .extend(["--thrum-sound-tap-seconds".into(), seconds]);
            }
        }
        selected.ios.sound_tap.clone_from(&selected.sound_tap);
        selected
    }
}

/// Dispatch the installed command or the checkout's legacy alias.
pub fn entry(
    input: impl IntoIterator<Item = String>,
    legacy: Option<&Path>,
    environment: &ProcessEnvironment,
) -> ExitCode {
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    entry_with_table(
        CommandTable::default_table(),
        input,
        legacy,
        environment,
        &mut stdout,
        &mut stderr,
    )
}

/// Dispatch a command line against a supplied command table and output sinks.
#[doc(hidden)]
pub fn entry_with_table(
    table: std::result::Result<CommandTable, CommandTableError>,
    input: impl IntoIterator<Item = String>,
    legacy: Option<&Path>,
    environment: &ProcessEnvironment,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> ExitCode {
    let table = match table {
        Ok(table) => table,
        Err(error) => return fail_to(&error, false, stdout, stderr),
    };
    let input: Vec<String> = input.into_iter().collect();
    let json = args::wants_json(&input);
    let action = match args::parse(&table, input, legacy.is_some()) {
        Ok(action) => action,
        Err(error) => {
            let refusal = Refusal::new("invalid-command", error);
            return fail_to(&refusal, json, stdout, stderr);
        }
    };
    let result: Result<ExitCode> = match action {
        Action::Help(None) if json => describe::document(&table, None, None)
            .map_err(Into::into)
            .and_then(|document| answer(stdout, &document, "", true)),
        Action::Help(Some(name)) if json => {
            describe::document(&table, Some("commands"), Some(&name))
                .map_err(Into::into)
                .and_then(|document| answer(stdout, &document, "", true))
        }
        Action::Help(name) => {
            let text = name.and_then(|name| table.command_help(&name));
            answer(
                stdout,
                &json!({}),
                &text.unwrap_or_else(|| table.help()),
                false,
            )
        }
        Action::Version => answer(
            stdout,
            &json!({"success": true, "version": source::VERSION, "revision": source::REVISION}),
            &format!("thrum {} ({})", source::VERSION, source::REVISION),
            json,
        ),
        Action::New { folder, template } => {
            let name = template.as_deref().unwrap_or(template::NAMES[0]);
            template::create(&folder, name)
                .map_err(Into::into)
                .and_then(|()| made(&folder, name, template.is_some(), environment, json, stdout))
        }
        Action::Tools => std::env::current_dir()
            .map_err(Into::into)
            .and_then(|directory| tools_page::open_running(&directory, &environment.browser))
            .and_then(|address| {
                let opened = json!({"success": true, "address": address});
                answer(stdout, &opened, "", json)
            }),
        Action::Trace(args) => std::env::current_dir()
            .map_err(Into::into)
            .and_then(|directory| {
                mcp::trace::cli(&table, &directory, environment, &args, json, stdout)
            })
            .map(|()| ExitCode::SUCCESS),
        Action::Docs {
            search: Some(words),
            ..
        } => {
            let hits = book::search(&table, &words);
            answer(
                stdout,
                &search_document(&words, &hits),
                &search_text(&words, &hits),
                json,
            )
        }
        Action::Docs { name, full, .. } => book::find(&table, name.as_deref(), full)
            .map_err(Into::into)
            .and_then(|found| {
                let text = if full {
                    found.text.clone()
                } else {
                    found_text(&found)
                };
                answer(stdout, &found_document(&found), &text, json)
            }),
        Action::Describe { section, name } => {
            let (section, name) = (section.as_deref(), name.as_deref());
            describe::document(&table, section, name)
                .map_err(Into::into)
                .and_then(|document| {
                    let text = if json {
                        String::new()
                    } else {
                        describe::text(&table, section, name)
                    };
                    answer(stdout, &document, &text, json)
                })
        }
        Action::Inspect(path, ask) => std::env::current_dir()
            .map_err(Into::into)
            .and_then(|directory| match &path {
                Some(path) if ask != inspect::pose::Ask::default() => {
                    inspect::run_pose(&directory, path, &ask, json, stdout)
                }
                _ => inspect::run_cli(&directory, path.as_deref(), json, stdout),
            })
            .map(|()| ExitCode::SUCCESS),
        Action::Mcp => std::env::current_dir()
            .map_err(Into::into)
            .and_then(|directory| mcp::serve(&table, &directory, environment))
            .map(|()| ExitCode::SUCCESS),
        Action::Export(export) => std::env::current_dir()
            .map_err(Into::into)
            .and_then(|directory| export::run(&directory, &export, legacy, environment))
            .and_then(|(mut record, folder)| {
                record["success"] = true.into();
                record["folder"] = json!(folder);
                let mut text = format!(
                    "Exported {} for {} to {} ({} bytes)",
                    record["game"].as_str().unwrap_or_default(),
                    export.target.name(),
                    folder.display(),
                    record["bytes"]
                );
                if let Some(advice) = record["advice"].as_str() {
                    text += "\n";
                    text += advice;
                }
                answer(stdout, &record, &text, json)
            }),
        Action::Module { name, args } => {
            std::env::current_dir()
                .map_err(Into::into)
                .and_then(
                    |directory| match table.find_cli(&name).map(|cli| &cli.run) {
                        Some(CliRun::Module(handler)) => {
                            let mut context = CliContext {
                                directory: &directory,
                                environment,
                                stdout,
                                stderr,
                                json,
                            };
                            Ok(handler(&mut context, &args))
                        }
                        _ => Err(format!("unknown command {name}").into()),
                    },
                )
        }
        Action::Game(mut game) => {
            game.web_debug_names = environment.web_debug_names;
            std::env::current_dir()
                .map_err(Into::into)
                .and_then(|directory| {
                    if matches!(game.mode, Mode::Mac | Mode::Offscreen) {
                        game.game_args.extend(environment.sound_tap.iter().cloned());
                    }
                    if game.mode == Mode::Serve {
                        game.game_args.extend(
                            environment
                                .launch_contract
                                .iter()
                                .map(|value| value.to_string_lossy().into_owned()),
                        );
                    }
                    dispatch(&directory, &game, legacy, environment, stdout)
                })
                .map(|()| ExitCode::SUCCESS)
        }
    };
    match result {
        Ok(code) => code,
        Err(error) => fail_to(error.as_ref(), json, stdout, stderr),
    }
}

/// Finish a new game, with its first picture where the engine arrives compiled. `chosen` is false
/// for somebody who named no template.
fn made(
    folder: &Path,
    template: &str,
    chosen: bool,
    environment: &ProcessEnvironment,
    json: bool,
    stdout: &mut dyn Write,
) -> Result<ExitCode> {
    let mut made = json!({
        "success": true, "folder": folder, "template": template,
        "next": ["thrum check", "thrum run"],
    });
    if let Some(about) = template::about(template) {
        made["about"] = json!(about);
    }
    let shown = folder.display();
    let mut text = format!("{shown} is made. Play it with: cd {shown} && thrum run");
    let picture = get::first_picture(folder, environment).map_err(|why| {
        let folder = folder.display();
        format!("{folder} is made, and its first picture is not drawn yet: {why}\nThe next command in it tries again")
    })?;
    if let Some(picture) = picture {
        made["picture"] = json!(picture);
        text = format!(
            "{shown} is made, and {shown}/target/first.png shows it. Play it with: cd {shown} && thrum run"
        );
    } else {
        // A help for an editor, and nothing the game needs.
        let _unwritten = editor::describe_new(folder, environment);
    }
    if !chosen {
        // Whoever named no template may not know that there are others, or that this one is 2D.
        text = format!(
            "{text}\n\nIt starts from the {template} template. For another start, delete it and run: thrum new {shown} --template <name>\n{}",
            template::list()
        );
        made["templates"] = json!(template::NAMES);
    }
    answer(stdout, &made, &text, json)
}

/// Print a finished command's answer: one JSON document, or its text when it has any.
fn answer(stdout: &mut dyn Write, document: &Value, text: &str, json: bool) -> Result<ExitCode> {
    if json {
        let mut document = document.clone();
        if document.get("success").is_none() {
            document["success"] = true.into();
        }
        writeln!(stdout, "{document}")?;
    } else if !text.is_empty() {
        writeln!(stdout, "{}", text.trim_end_matches('\n'))?;
    }
    Ok(ExitCode::SUCCESS)
}

/// What `docs` answers with for a name, on the command line and over MCP.
fn found_document(found: &book::Answer) -> Value {
    let mut document = json!({"kind": found.kind, "name": found.name, "text": found.text});
    if !found.also.is_empty() {
        document["also"] = json!(found.also);
    }
    document
}

fn found_text(found: &book::Answer) -> String {
    let mut text = found.text.clone();
    if !found.also.is_empty() {
        let names: Vec<_> = found
            .also
            .iter()
            .map(|name| format!("`thrum docs {name}`"))
            .collect();
        text = format!(
            "{}\n\nAlso of this name: {}",
            text.trim_end(),
            names.join(", ")
        );
    }
    text
}

fn search_document(words: &str, hits: &[book::Hit]) -> Value {
    let rows: Vec<_> = hits
        .iter()
        .map(|hit| json!({"name": hit.name, "about": hit.about}))
        .collect();
    json!({"search": words, "results": rows})
}

fn search_text(words: &str, hits: &[book::Hit]) -> String {
    if hits.is_empty() {
        return format!("Nothing in the book matches `{words}`. `thrum docs` lists its chapters.");
    }
    let mut text = String::new();
    for hit in hits {
        for part in [&hit.name, "  ", &hit.about, "\n"] {
            text.push_str(part);
        }
    }
    text + "\nOpen one with `thrum docs <name>`."
}

/// Serve MCP JSON-RPC requests over caller-supplied streams using a supplied command table.
#[doc(hidden)]
pub fn serve_mcp_io(
    table: std::result::Result<CommandTable, CommandTableError>,
    directory: &Path,
    environment: &ProcessEnvironment,
    input: impl BufRead,
    output: impl Write,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let table = table?;
    mcp::serve_io(&table, directory, environment, input, output)
}

/// Report a refusal as text, or as the one document every refusal has, and give its exit code.
pub(crate) fn fail_to(
    error: &(dyn std::error::Error + 'static),
    json: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> ExitCode {
    if json {
        let _reported = writeln!(stdout, "{}", refusal::document(error));
    } else {
        let _reported = writeln!(stderr, "thrum: {error}");
    }
    refusal::ending(error).into()
}

fn dispatch(
    directory: &Path,
    command: &GameCommand,
    legacy: Option<&Path>,
    environment: &ProcessEnvironment,
    stdout: &mut dyn Write,
) -> Result<()> {
    prepared_game(directory, command, legacy, environment, |cargo, output| {
        if command.mode == Mode::Check {
            let rules::Checked {
                digest, mut notes, ..
            } = rules::check_saved_identities(cargo, output, None)?;
            notes.extend(cargo.assets.stand_ins());
            if command.json {
                let response = json!({
                    "digest": digest,
                    "notes": notes,
                    "success": true,
                    "sheet_slots": cargo.assets.sheet_slots_json(),
                });
                writeln!(stdout, "{response}")?;
            } else {
                rules::tell(&notes);
                writeln!(
                    stdout,
                    "Checked rules {digest}\n{}",
                    cargo.assets.sheet_slots_summary()
                )?;
            }
            Ok(())
        } else if environment.schedule == BuildSchedule::WindowPrebuild
            && cargo.launch_jobs.is_some()
        {
            launch::prebuild(cargo, command, output)
        } else if environment.only_compile {
            launch::compile(cargo, command, output)
        } else {
            launch::run(
                cargo,
                command,
                output,
                &environment.browser,
                &environment.ios,
            )?;
            if let Some(file) = &command.shot
                && command.json
            {
                let shot = if file.is_dir() {
                    let record = fs::read(file.join("frames.json"))?;
                    let record: Value = serde_json::from_slice(&record)?;
                    json!({
                        "success": true, "folder": file, "rate": record["rate"],
                        "pictures": record["pictures"].as_array().map(Vec::len),
                        "width": record["extent"][0], "height": record["extent"][1],
                    })
                } else {
                    let (width, height) = image::image_dimensions(file)?;
                    json!({
                        "success": true, "file": file, "width": width, "height": height,
                    })
                };
                writeln!(stdout, "{shot}")?;
            }
            Ok(())
        }
    })
}

fn prepared_game<T>(
    directory: &Path,
    command: &GameCommand,
    legacy: Option<&Path>,
    environment: &ProcessEnvironment,
    ready: impl FnOnce(&rules::Cargo<'_>, &Path) -> Result<T>,
) -> Result<T> {
    let metadata = stages::time("resolve_ms", || metadata::matched(directory, legacy))?;
    let game = metadata::package(&metadata, directory)?;
    let compiler = rules::compiler(environment.rustc.clone(), directory)?;
    let path = prepared_path(&compiler, environment.path.as_ref());
    let web = if command.mode == Mode::Web {
        Some(web_tool::Tool::check(
            &compiler,
            &source::wasm_bindgen_version(&metadata, game)?,
            environment.cargo_home.as_deref(),
        )?)
    } else {
        None
    };
    if command.mode == Mode::Ios {
        launch::ios::prerequisites(&compiler)?;
    }
    let output = Path::new(rules::text(&metadata, "target_directory")?)
        .join("sdk")
        .join(rules::text(game, "name")?);
    // Two versions of one game have files of their own, so each has a cooked store and saves too.
    // Everything else that runs in this folder shares one store, and a save is cooked once.
    let output = command
        .apart
        .map_or(output.clone(), |folder| output.join(folder));
    let assets = stages::time("cook_ms", || {
        if command.cook == Cook::Names {
            return catalog::Assets::name_again(directory, output.clone(), command.json);
        }
        catalog::Assets::prepare(
            directory,
            output.clone(),
            command.mode == Mode::Check && command.cook == Cook::Refuse,
            command.json,
            legacy.and(environment.fixture.clone()),
        )
    })?;
    // A session starts replays and checks beside its game, in the same process.
    let output = if command.trace_size.is_some() {
        output.join("mcp-trace")
    } else if command.mcp && command.mode == Mode::Check && command.cook != Cook::All {
        output.join("mcp-check")
    } else {
        output
    };
    let mut cargo = rules::Cargo {
        directory,
        game,
        metadata: &metadata,
        assets: &assets,
        legacy,
        structured_findings: command.json,
        agent: command.mcp,
        launch_jobs: None,
        web,
        compiler,
        path,
        engine: environment.engine.clone(),
    };
    let parallel = match environment.schedule {
        BuildSchedule::Automatic => true,
        BuildSchedule::Sequential => false,
        BuildSchedule::WindowPrebuild => command.mode == Mode::Mac && !command.mcp,
    };
    if parallel {
        cargo.launch_jobs = launch::startup_jobs(&cargo, command);
    }
    ready(&cargo, &output)
}

/// The SDK's features as `thrum export` resolves them for the game in `directory`, for each of `builds`: a
/// target (`mac`, `web`, `ios` or `server`) and Cargo options such as the `--features` that `thrum run`
/// adds. The checkout's tests resolve a game that names this checkout's SDK by path.
#[doc(hidden)]
pub fn export_features(
    directory: &Path,
    checkout: &Path,
    builds: &[(&str, &[String])],
) -> std::result::Result<Vec<Vec<String>>, String> {
    let metadata = metadata::matched(directory, Some(checkout)).map_err(|e| e.to_string())?;
    let game = metadata::package(&metadata, directory).map_err(|e| e.to_string())?;
    let assets = catalog::Assets::empty(directory);
    let compiler = rules::compiler(None, directory).map_err(|e| e.to_string())?;
    let path = prepared_path(&compiler, None);
    let cargo = rules::Cargo {
        directory,
        game,
        metadata: &metadata,
        assets: &assets,
        legacy: Some(checkout),
        structured_findings: false,
        agent: false,
        launch_jobs: None,
        web: None,
        compiler,
        path,
        engine: engine::Settings::default(),
    };
    let features = |&(target, extra): &(&str, &[String])| {
        let target = match target {
            "mac" => ExportTarget::Mac,
            "web" => ExportTarget::Web,
            "ios" => ExportTarget::Ios,
            "server" => ExportTarget::Server,
            other => return Err(format!("unknown export target {other}")),
        };
        let resolved =
            export::resolved_features(&cargo, target, extra).map_err(|e| e.to_string())?;
        resolved
            .into_iter()
            .find(|(package, _)| package.as_str() == env!("THRUM_SDK_PACKAGE"))
            .map(|(_, features)| features)
            .ok_or_else(|| "Cargo did not resolve the SDK".to_owned())
    };
    builds.iter().map(features).collect()
}

/// Test the installed tool's syntax without running a command.
#[doc(hidden)]
pub fn accepts_command(input: impl IntoIterator<Item = String>) -> bool {
    command_refusal(input).is_none()
}

/// Why the installed tool refuses a command line, read without running it. A `trace` line's
/// options are checked as `thrum trace` reads them.
#[doc(hidden)]
pub fn command_refusal(input: impl IntoIterator<Item = String>) -> Option<String> {
    let table = match CommandTable::default_table() {
        Ok(table) => table,
        Err(error) => return Some(error.to_string()),
    };
    match args::parse(&table, input, false) {
        Err(error) => Some(error),
        Ok(Action::Trace(options)) => mcp::trace::option_refusal(&options),
        Ok(_) => None,
    }
}

/// What the installed tool offers, for the book's guard: each command with its flags, the
/// global flags, the templates, the book's chapters and each `thrum mcp` tool with its schema.
#[doc(hidden)]
pub fn surface() -> Value {
    let table = CommandTable::default_table().expect("valid built-in command table");
    let commands: serde_json::Map<_, _> = table
        .cli_commands()
        .map(|(name, flags)| (name.to_owned(), json!(flags)))
        .collect();
    json!({
        "commands": commands,
        "global": ["--help", "--version"],
        "templates": template::NAMES,
        "chapters": book::chapters().collect::<Vec<_>>(),
        "mcp": table.mcp_tool_schemas(),
    })
}

pub(crate) fn prepared_path(
    compiler: &std::ffi::OsStr,
    path: Option<&std::ffi::OsString>,
) -> Option<std::ffi::OsString> {
    let compiler_folder = Path::new(compiler)
        .parent()
        .filter(|path| path.is_absolute())?;
    std::env::join_paths(
        std::iter::once(compiler_folder.to_owned())
            .chain(path.into_iter().flat_map(std::env::split_paths)),
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::{BuildSchedule, ProcessEnvironment};

    #[test]
    fn only_a_cooperating_prebuild_can_share_the_default_job_budget() {
        let schedule = |settings: &[(&str, &str)]| {
            ProcessEnvironment::from_vars(settings.iter().map(|&(k, v)| (k.into(), v.into())))
                .schedule
        };
        let offer = ("THRUM_LEASE_BUILD_JOIN", "offer");
        let prebuild = ("THRUM_LEASE_BUILD_MODE", "prebuild");
        let lease = ("THRUM_LEASE_BUILD_MODE", "lease");
        assert_eq!(schedule(&[]), BuildSchedule::Automatic);
        assert_eq!(schedule(&[offer]), BuildSchedule::Automatic);
        assert_eq!(schedule(&[prebuild, offer]), BuildSchedule::WindowPrebuild);
        assert_eq!(schedule(&[prebuild]), BuildSchedule::Sequential);
        assert_eq!(schedule(&[offer, lease]), BuildSchedule::Sequential);
        for budget in [("CARGO_BUILD_JOBS", "3"), ("CARGO_MAKEFLAGS", "-j")] {
            assert_eq!(
                schedule(&[prebuild, budget, offer]),
                BuildSchedule::Sequential
            );
        }
    }

    /// `thrum serve` hands the match service's three launch-contract values to the game's
    /// host as the options its contract reader takes (`live/contract.rs`), and nothing else.
    #[test]
    fn the_launch_contract_environment_becomes_the_hosts_launch_options() {
        let contract = |settings: &[(&str, &str)]| {
            ProcessEnvironment::from_vars(settings.iter().map(|&(k, v)| (k.into(), v.into())))
                .launch_contract
                .into_iter()
                .map(|value| value.into_string().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            contract(&[("THRUM_HOST", "x"), ("THRUM_MATCH_LISTEN", "y")]),
            Vec::<String>::new()
        );
        assert_eq!(
            contract(&[
                ("THRUM_HOST_BIND", "127.0.0.1:47000"),
                ("THRUM_HOST_EMPTY_SECONDS", "300"),
                ("THRUM_HOST_LONGEST_SECONDS", "3600"),
            ]),
            [
                "--thrum-host-bind",
                "127.0.0.1:47000",
                "--thrum-host-empty-seconds",
                "300",
                "--thrum-host-longest-seconds",
                "3600",
            ]
        );
    }
}
