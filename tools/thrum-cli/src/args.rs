use std::path::PathBuf;

use crate::command_table::{BuiltinCli, CliRun, CommandTable};

#[derive(Debug)]
pub(crate) enum Action {
    Help,
    Version,
    Tools,
    Mcp,
    Docs(Option<String>),
    Inspect(crate::inspect::InspectCommand),
    Trace(Vec<String>),
    New { folder: PathBuf, template: String },
    Game(GameCommand),
    Export(ExportCommand),
    Module { name: String, args: Vec<String> },
}

/// What `thrum export` makes, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportTarget {
    /// An app bundle for the Mac.
    Mac,
    /// A folder any static host serves.
    Web,
    /// An Xcode project for the iPhone.
    Ios,
    /// The windowless match host for Linux, as the `host/` folder of an operator's package.
    Server,
}

impl ExportTarget {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Mac => "mac",
            Self::Web => "web",
            Self::Ios => "ios",
            Self::Server => "server",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ExportCommand {
    pub(crate) target: ExportTarget,
    pub(crate) out: Option<PathBuf>,
}

/// `thrum new <folder> [--template <name>]`.
fn new(mut input: impl Iterator<Item = String>) -> Result<Action, String> {
    let folder = argument(&mut input, "new")?.into();
    let template = match input.next().as_deref() {
        None => "2d".to_owned(),
        Some("--template") => argument(&mut input, "--template")?,
        Some(other) => return Err(format!("unknown new argument {other}")),
    };
    if let Some(other) = input.next() {
        return Err(format!("unexpected argument {other}"));
    }
    if !crate::template::NAMES.contains(&template.as_str()) {
        return Err(format!(
            "unknown template {template}. Templates: {}",
            crate::template::NAMES.join(", ")
        ));
    }
    Ok(Action::New { folder, template })
}

/// `thrum docs`, `thrum docs <chapter>` or `thrum docs --full`.
fn docs(mut input: impl Iterator<Item = String>) -> Result<Action, String> {
    match (input.next(), input.next()) {
        (None, _) => Ok(Action::Docs(None)),
        (Some(flag), None) if matches!(flag.as_str(), "--help" | "-h") => Ok(Action::Help),
        (Some(what), None) if what == "--full" || !what.starts_with('-') => {
            Ok(Action::Docs(Some(what)))
        }
        (Some(other), None) | (_, Some(other)) => Err(format!("unexpected argument {other}")),
    }
}

/// `thrum inspect [<file>] [--message-format text|json]`.
fn inspect(
    table: &CommandTable,
    mut input: impl Iterator<Item = String>,
) -> Result<Action, String> {
    let mut path = None;
    let mut json = false;
    while let Some(option) = input.next() {
        if matches!(option.as_str(), "--help" | "-h") {
            return Ok(Action::Help);
        }
        if option.starts_with("--") {
            table.check_cli_flag("inspect", &option)?;
            let format = if let Some(value) = option.strip_prefix("--message-format=") {
                value.to_owned()
            } else if option == "--message-format" {
                argument(&mut input, "--message-format")?
            } else {
                return Err(format!("unexpected argument {option}"));
            };
            match format.as_str() {
                "json" => json = true,
                "text" => json = false,
                other => return Err(format!("unknown message format {other} (use text or json)")),
            }
        } else if path.is_none() {
            path = Some(PathBuf::from(option));
        } else {
            return Err(format!("unexpected argument {option}"));
        }
    }
    Ok(Action::Inspect(crate::inspect::InspectCommand {
        path,
        json,
    }))
}

fn export(table: &CommandTable, mut input: impl Iterator<Item = String>) -> Result<Action, String> {
    let (mut target, mut out) = (None, None);
    while let Some(option) = input.next() {
        table.check_cli_flag("export", &option)?;
        let chosen = match option.as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--mac" => ExportTarget::Mac,
            "--web" => ExportTarget::Web,
            "--ios" => ExportTarget::Ios,
            "--server" => ExportTarget::Server,
            "--out" if out.is_none() => {
                out = Some(argument(&mut input, &option)?.into());
                continue;
            }
            _ => return Err(format!("unexpected argument {option}")),
        };
        if target.replace(chosen).is_some() {
            return Err("export one target at a time: --mac, --web, --ios or --server".into());
        }
    }
    let target = target.ok_or("name what to export: --mac, --web, --ios or --server")?;
    Ok(Action::Export(ExportCommand { target, out }))
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Mode {
    #[default]
    Mac,
    Web,
    Ios,
    Check,
    Shot,
    Offscreen,
    Serve,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct GameCommand {
    pub(crate) mode: Mode,
    pub(crate) mcp: bool,
    pub(crate) web_debug_names: bool,
    pub(crate) trace_size: Option<[u32; 2]>,
    pub(crate) json: bool,
    pub(crate) game_args: Vec<String>,
    pub(crate) bind: Option<String>,
    pub(crate) join: Option<String>,
    pub(crate) scene: Option<String>,
    pub(crate) record: Option<PathBuf>,
    pub(crate) replay: Option<PathBuf>,
    pub(crate) page: Page,
}

/// Who opens a Web game's page.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    /// The launcher, or the player from the printed address. An agent's page starts paused.
    #[default]
    Launcher,
    /// The caller, in a browser it drives. The page runs on the game's clock.
    Caller,
}

fn argument(input: &mut impl Iterator<Item = String>, option: &str) -> Result<String, String> {
    input
        .next()
        .filter(|value| !value.starts_with("--"))
        .ok_or_else(|| format!("{option} needs a value"))
}

/// A shot's path, read from the folder the command was run from, whichever folder the game runs in.
fn shot_path(input: &mut impl Iterator<Item = String>, option: &str) -> Result<String, String> {
    let path = argument(input, option)?;
    Ok(std::path::absolute(&path).map_or(path, |path| path.to_string_lossy().into_owned()))
}

fn parse_module(
    table: &CommandTable,
    name: &str,
    validate: Option<crate::command_table::ArgValidator>,
    input: impl Iterator<Item = String>,
) -> Result<Action, String> {
    let args: Vec<String> = input.collect();
    for option in &args {
        if matches!(option.as_str(), "--help" | "-h") {
            return Ok(Action::Help);
        }
        table.check_cli_flag(name, option)?;
    }
    if let Some(validate) = validate {
        validate(&args)?;
    }
    Ok(Action::Module {
        name: name.to_owned(),
        args,
    })
}

pub(crate) fn parse(
    table: &CommandTable,
    input: impl IntoIterator<Item = String>,
    legacy: bool,
) -> Result<Action, String> {
    let mut input = input.into_iter().peekable();
    let mut game = GameCommand::default();
    let mut target_set = false;
    let mut command = "run";
    // The checkout's entry point exports too, so its tests link this worktree offline.
    if legacy && input.next_if(|first| first == "export").is_some() {
        return export(table, input);
    }
    if !legacy {
        match input.next().as_deref() {
            None | Some("--help" | "-h") => return Ok(Action::Help),
            Some("--version" | "-V") => return Ok(Action::Version),
            Some(name) => {
                let Some(cli) = table.find_cli(name) else {
                    return Err(format!("unknown command {name}"));
                };
                match cli.run {
                    CliRun::Builtin(BuiltinCli::Help) => return Ok(Action::Help),
                    CliRun::Builtin(BuiltinCli::New) => return new(input),
                    CliRun::Builtin(BuiltinCli::Trace) => {
                        let args: Vec<String> = input.collect();
                        for option in &args {
                            table.check_cli_flag("trace", option)?;
                        }
                        return Ok(Action::Trace(args));
                    }
                    CliRun::Builtin(BuiltinCli::Docs) => return docs(input),
                    CliRun::Builtin(BuiltinCli::Inspect) => return inspect(table, input),
                    CliRun::Builtin(BuiltinCli::Mcp) => {
                        return match input.next().as_deref() {
                            None => Ok(Action::Mcp),
                            Some("--help" | "-h") => Ok(Action::Help),
                            Some(other) => Err(format!("unexpected argument {other}")),
                        };
                    }
                    CliRun::Builtin(BuiltinCli::Tools) => {
                        return match input.next().as_deref() {
                            None => Ok(Action::Tools),
                            Some("--help" | "-h") => Ok(Action::Help),
                            Some(other) => Err(format!("unexpected argument {other}")),
                        };
                    }
                    CliRun::Builtin(BuiltinCli::Export) => return export(table, input),
                    CliRun::Builtin(BuiltinCli::Run) => (),
                    CliRun::Builtin(BuiltinCli::Serve) => {
                        game.mode = Mode::Serve;
                        command = "serve";
                    }
                    CliRun::Builtin(BuiltinCli::Check) => {
                        game.mode = Mode::Check;
                        command = "check";
                    }
                    CliRun::Builtin(BuiltinCli::Shot) => {
                        game.mode = Mode::Shot;
                        command = "shot";
                        game.game_args
                            .extend(["--thrum-shot".to_owned(), shot_path(&mut input, "shot")?]);
                    }
                    CliRun::Module(_) => return parse_module(table, name, cli.validate, input),
                }
            }
        }
    }
    while let Some(option) = input.next() {
        if !legacy {
            table.check_cli_flag(command, &option)?;
        }
        let (flag, attached) = option
            .split_once('=')
            .filter(|(flag, _)| *flag == "--message-format")
            .map_or((option.as_str(), None), |(flag, value)| (flag, Some(value)));
        match flag {
            "--help" | "-h" => return Ok(Action::Help),
            "--check" if legacy && !target_set => {
                game.mode = Mode::Check;
                target_set = true;
            }
            "--offscreen" if !legacy && !target_set && game.mode == Mode::Mac => {
                game.mode = Mode::Offscreen;
                game.game_args
                    .extend(["--thrum-dev-session".into(), "offscreen".into()]);
                target_set = true;
            }
            "--mac" | "--web" | "--ios" if !target_set && game.mode == Mode::Mac => {
                game.mode = match option.as_str() {
                    "--web" => Mode::Web,
                    "--ios" => Mode::Ios,
                    _ => Mode::Mac,
                };
                target_set = true;
            }
            "--shot" if legacy && !target_set => {
                game.mode = Mode::Shot;
                target_set = true;
                game.game_args
                    .extend(["--thrum-shot".to_owned(), shot_path(&mut input, &option)?]);
            }
            "--message-format" if legacy || game.mode == Mode::Check => {
                let format = attached.map_or_else(
                    || argument(&mut input, &option),
                    |value| Ok(value.to_owned()),
                )?;
                if !matches!(format.as_str(), "text" | "json") {
                    return Err(format!("unknown message format {format}"));
                }
                game.json = format == "json";
            }
            "--host" if game.mode == Mode::Mac && game.bind.is_none() => {
                game.bind = Some("127.0.0.1:0".into());
            }
            "--bind" if matches!(game.mode, Mode::Mac | Mode::Serve) => {
                if game.mode == Mode::Serve && game.bind.is_some() {
                    return Err("specify one of --port or --bind once".into());
                }
                let address = argument(&mut input, &option)?;
                let address: std::net::SocketAddr = address
                    .parse()
                    .map_err(|why| format!("invalid bind address: {why}"))?;
                game.bind = Some(address.to_string());
            }
            "--port" if game.mode == Mode::Serve => {
                if game.bind.is_some() {
                    return Err("specify one of --port or --bind once".into());
                }
                let port = argument(&mut input, &option)?
                    .parse::<u16>()
                    .map_err(|why| format!("invalid port: {why}"))?;
                game.bind = Some(std::net::SocketAddr::from(([127, 0, 0, 1], port)).to_string());
            }
            "--join"
                if matches!(game.mode, Mode::Mac | Mode::Web | Mode::Ios)
                    && game.join.is_none() =>
            {
                game.join = Some(argument(&mut input, &option)?);
            }
            "--scene" if game.mode != Mode::Check => {
                let scene = argument(&mut input, &option)?;
                game.game_args
                    .extend(["--thrum-scene".to_owned(), scene.clone()]);
                game.scene = Some(scene);
            }
            "--record" if game.mode != Mode::Check && game.record.is_none() => {
                let file = argument(&mut input, &option)?;
                game.game_args
                    .extend(["--thrum-record".into(), file.clone()]);
                game.record = Some(file.into());
            }
            "--replay" if game.mode != Mode::Check && game.replay.is_none() => {
                let file = argument(&mut input, &option)?;
                game.game_args
                    .extend(["--thrum-replay".into(), file.clone()]);
                game.replay = Some(file.into());
            }
            "--slot-directory" | "--match-trace"
                if game.mode == Mode::Serve
                    || (game.mode == Mode::Mac && flag == "--slot-directory") =>
            {
                game.game_args.extend([
                    format!("--thrum{}", &flag[1..]),
                    argument(&mut input, &option)?,
                ]);
            }
            // A scripted pad for the Mac shell's pad route, and a trace of what it read and played.
            "--pad-script" | "--pad-trace" if game.mode == Mode::Mac => {
                game.game_args.extend([
                    format!("--thrum{}", &flag[1..]),
                    argument(&mut input, &option)?,
                ]);
            }
            "--replay-start" if game.mode == Mode::Mac && game.replay.is_some() => {
                let tick = argument(&mut input, &option)?;
                if tick.parse::<u64>().is_err() {
                    return Err("--replay-start expects a committed tick".into());
                }
                game.game_args
                    .extend(["--thrum-replay-start".to_owned(), tick]);
            }
            "--proof-window"
            | "--capture-fixed"
            | "--capture-realtime"
            | "--capture-plan"
            | "--window-interface-proof"
            | "--window-witness"
            | "--window-pointer-proof"
            | "--shot-size"
            | "--shot-witness"
            | "--shot-density"
                if game.mode != Mode::Check =>
            {
                let flag = match flag {
                    "--capture-fixed" => "fixed",
                    "--capture-realtime" => "realtime",
                    _ => &flag[2..],
                };
                game.game_args
                    .extend([format!("--thrum-{flag}"), argument(&mut input, &option)?]);
            }
            _ => return Err(format!("unexpected argument {option}")),
        }
    }
    validate(game)
}

fn validate(game: GameCommand) -> Result<Action, String> {
    if game.mode == Mode::Offscreen
        && (game.bind.is_some()
            || game.join.is_some()
            || game.replay.is_some()
            || game.game_args.iter().any(|arg| {
                matches!(
                    arg.as_str(),
                    "--thrum-fixed"
                        | "--thrum-realtime"
                        | "--thrum-proof-window"
                        | "--thrum-window-witness"
                        | "--thrum-window-pointer-proof"
                        | "--thrum-window-interface-proof"
                )
            }))
    {
        return Err("run --offscreen starts a solo development session. Use thrum trace for a saved replay.".into());
    }
    if game.bind.is_some() && (game.join.is_some() || game.mode == Mode::Web) {
        return Err("a match can either be hosted on the Mac or joined by ticket".into());
    }
    if (game.bind.is_some() || game.join.is_some() || game.mode == Mode::Serve)
        && (game.replay.is_some() || game.scene.is_some())
    {
        return Err("start a match in its lobby without a scene or replay override".into());
    }
    if game.replay.is_some() && (game.record.is_some() || game.scene.is_some()) {
        return Err(
            "--replay supplies its own entry and cannot be combined with --scene or --record"
                .into(),
        );
    }
    if game.record.is_some() && game.mode == Mode::Web {
        return Err("record on Mac, then use thrum run --web --replay to play it in Chrome".into());
    }
    Ok(Action::Game(game))
}
