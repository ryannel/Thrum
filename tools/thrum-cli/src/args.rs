use std::path::PathBuf;

pub(crate) const USAGE: &str = "usage: thrum new <folder> [--template 2d|platformer|top-down|multiplayer]\n       thrum run [--mac|--web|--ios] [--scene <name>] [--record <file>|--replay <file>]\n       thrum run --offscreen [--scene <name>]\n       thrum serve [--port <port>|--bind <address>]\n       thrum run [--mac|--web] [--host|--join <ticket>]\n       thrum run --ios --join <invite link|code|ticket>\n       thrum check [--message-format text|json]\n       thrum export --mac|--web|--ios|--server [--out <folder>]\n       thrum shot <file>\n       thrum trace <recording>|--live --tick <T> [--input <spec>] [--pictures <dir>] [--costs] [--web] [--width <pixels> --height <pixels>] [--message-format=json]\n       thrum tools\n       thrum mcp\n       thrum docs [<chapter>|--full]";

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

/// Every command of the installed tool and each flag it takes. The parser refuses a flag that is not
/// listed for its command, so this table is the tool's whole command line, and the book's guard
/// reads it.
pub(crate) const COMMANDS: &[(&str, &[&str])] = &[
    ("new", &["--template"]),
    (
        "run",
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
    ),
    (
        "serve",
        &["--port", "--bind", "--slot-directory", "--match-trace"],
    ),
    ("check", &["--message-format"]),
    ("shot", &["--scene", "--record", "--replay"]),
    ("export", &["--mac", "--web", "--ios", "--server", "--out"]),
    (
        "trace",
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
    ),
    ("tools", &[]),
    ("mcp", &[]),
    ("docs", &["--full"]),
    ("help", &[]),
];

/// The flags `command` accepts, `--help` included.
pub(crate) fn flags(command: &str) -> Vec<&'static str> {
    let proof = matches!(command, "run" | "serve" | "shot").then_some(PROOF_FLAGS.as_slice());
    COMMANDS
        .iter()
        .filter(|(name, _)| *name == command)
        .flat_map(|(_, flags)| flags.iter())
        .chain(proof.into_iter().flatten())
        .copied()
        .chain(["--help"])
        .collect()
}

fn listed(command: &str, option: &str) -> Result<(), String> {
    let flag = option.split_once('=').map_or(option, |(flag, _)| flag);
    if !flag.starts_with("--") || flag == "--help" || flags(command).contains(&flag) {
        return Ok(());
    }
    Err(format!("unexpected argument {option}"))
}

#[derive(Debug)]
pub(crate) enum Action {
    Help,
    Version,
    Tools,
    Mcp,
    Docs(Option<String>),
    Trace(Vec<String>),
    New { folder: PathBuf, template: String },
    Game(GameCommand),
    Export(ExportCommand),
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

fn export(mut input: impl Iterator<Item = String>) -> Result<Action, String> {
    let (mut target, mut out) = (None, None);
    while let Some(option) = input.next() {
        listed("export", &option)?;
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

pub(crate) fn parse(
    input: impl IntoIterator<Item = String>,
    legacy: bool,
) -> Result<Action, String> {
    let mut input = input.into_iter().peekable();
    let mut game = GameCommand::default();
    let mut target_set = false;
    let mut command = "run";
    // The checkout's entry point exports too, so its tests link this worktree offline.
    if legacy && input.next_if(|first| first == "export").is_some() {
        return export(input);
    }
    if !legacy {
        match input.next().as_deref() {
            None | Some("--help" | "-h" | "help") => return Ok(Action::Help),
            Some("--version" | "-V") => return Ok(Action::Version),
            Some("new") => return new(input),
            Some("trace") => {
                let args: Vec<String> = input.collect();
                for option in &args {
                    listed("trace", option)?;
                }
                return Ok(Action::Trace(args));
            }
            Some("docs") => return docs(input),
            Some("mcp") => {
                return match input.next().as_deref() {
                    None => Ok(Action::Mcp),
                    Some("--help" | "-h") => Ok(Action::Help),
                    Some(other) => Err(format!("unexpected argument {other}")),
                };
            }
            Some("tools") => {
                return match input.next().as_deref() {
                    None => Ok(Action::Tools),
                    Some("--help" | "-h") => Ok(Action::Help),
                    Some(other) => Err(format!("unexpected argument {other}")),
                };
            }
            Some("export") => return export(input),
            Some("run") => (),
            Some("serve") => {
                game.mode = Mode::Serve;
                command = "serve";
            }
            Some("check") => {
                game.mode = Mode::Check;
                command = "check";
            }
            Some("shot") => {
                game.mode = Mode::Shot;
                command = "shot";
                game.game_args
                    .extend(["--thrum-shot".to_owned(), shot_path(&mut input, "shot")?]);
            }
            Some(other) => return Err(format!("unknown command {other}")),
        }
    }
    while let Some(option) = input.next() {
        if !legacy {
            listed(command, &option)?;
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
