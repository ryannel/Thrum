use std::path::PathBuf;

use crate::command_table::{BuiltinCli, CliRun, CommandTable};

#[derive(Debug)]
pub(crate) enum Action {
    /// Every command's usage, or one command's own help.
    Help(Option<String>),
    Version,
    Tools,
    Mcp,
    Docs {
        name: Option<String>,
        search: Option<String>,
        full: bool,
    },
    Describe {
        section: Option<String>,
        name: Option<String>,
    },
    Inspect(Option<PathBuf>, crate::inspect::pose::Ask),
    Trace(Vec<String>),
    New {
        folder: PathBuf,
        /// The template that was asked for, if one was.
        template: Option<String>,
    },
    Game(GameCommand),
    Export(ExportCommand),
    Module {
        name: String,
        args: Vec<String>,
    },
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
        None => None,
        Some("--template") => Some(argument(&mut input, "--template")?),
        Some(other) => return Err(format!("unexpected argument {other}")),
    };
    if let Some(other) = input.next() {
        return Err(format!("unexpected argument {other}"));
    }
    if let Some(template) = &template
        && !crate::template::NAMES.contains(&template.as_str())
    {
        return Err(format!(
            "unknown template {template}. The templates are:\n{}",
            crate::template::list()
        ));
    }
    Ok(Action::New { folder, template })
}

/// `thrum docs [<name>|--search <words>] [--full]`.
fn docs(table: &CommandTable, input: impl Iterator<Item = String>) -> Result<Action, String> {
    let (mut name, mut words, mut full, mut searching) = (None, Vec::new(), false, false);
    for option in input {
        table.check_cli_flag("docs", &option)?;
        match option.as_str() {
            "--full" => full = true,
            "--search" if name.is_none() => searching = true,
            flag if flag.starts_with('-') => return Err(format!("unexpected argument {flag}")),
            // Every word after --search is part of what to look for, quoted or not.
            _ if searching => words.push(option),
            _ if name.is_none() => name = Some(option),
            _ => {
                return Err(format!(
                    "unexpected argument {option}. Search with --search"
                ));
            }
        }
    }
    if searching && words.is_empty() {
        return Err("--search needs words to look for".into());
    }
    if searching && full {
        return Err("--full goes with a name".into());
    }
    Ok(Action::Docs {
        name,
        search: searching.then(|| words.join(" ")),
        full,
    })
}

/// `thrum help [<command>]` and the commands without arguments take names alone.
fn names<const MOST: usize>(
    input: impl Iterator<Item = String>,
) -> Result<[Option<String>; MOST], String> {
    let mut found = [const { None }; MOST];
    for (index, name) in input.enumerate() {
        if name.starts_with('-') || index >= MOST {
            return Err(format!("unexpected argument {name}"));
        }
        found[index] = Some(name);
    }
    Ok(found)
}

/// `thrum inspect [<file>] [--clip <name>] [--time <seconds>] [--out <folder>]`.
fn inspect(
    table: &CommandTable,
    mut input: impl Iterator<Item = String>,
) -> Result<Action, String> {
    let mut path = None;
    let mut ask = crate::inspect::pose::Ask::default();
    while let Some(option) = input.next() {
        table.check_cli_flag("inspect", &option)?;
        match &*option {
            "--clip" => {
                ask.clip = Some(argument(&mut input, "--clip")?);
                continue;
            }
            "--out" => {
                ask.out = Some(argument(&mut input, "--out")?.into());
                continue;
            }
            "--time" => {
                let time = argument(&mut input, "--time")?;
                let seconds = time.parse::<f32>().ok().filter(|time| time.is_finite());
                ask.time = Some(seconds.ok_or_else(|| {
                    format!("--time takes seconds, such as 0.4, and {time} is no number")
                })?);
                continue;
            }
            _ => {}
        }
        if option.starts_with('-') || path.is_some() {
            return Err(format!("unexpected argument {option}"));
        }
        path = Some(PathBuf::from(option));
    }
    if let Some(why) = ask.fault(path.as_deref()) {
        return Err(why);
    }
    Ok(Action::Inspect(path, ask))
}

/// Whether a command line asks for JSON, read even from one that is refused.
pub(crate) fn wants_json(input: &[String]) -> bool {
    let mut words = input.iter();
    let mut json = false;
    while let Some(word) = words.next() {
        let format = match word.strip_prefix("--message-format=") {
            Some(format) => Some(format),
            None if word == "--message-format" => words.next().map(String::as_str),
            None => continue,
        };
        json = format == Some("json");
    }
    json
}

/// Take `--message-format` out of a finishing command's arguments, so no command reads it itself.
pub(crate) fn take_format(input: Vec<String>) -> Result<Vec<String>, String> {
    let mut rest = Vec::with_capacity(input.len());
    let mut words = input.into_iter();
    while let Some(word) = words.next() {
        let format = if word == "--message-format" {
            argument(&mut words, "--message-format")?
        } else if let Some(format) = word.strip_prefix("--message-format=") {
            format.to_owned()
        } else {
            rest.push(word);
            continue;
        };
        if !matches!(format.as_str(), "text" | "json") {
            return Err(format!("unknown message format {format}. Use text or json"));
        }
    }
    Ok(rest)
}

fn export(table: &CommandTable, mut input: impl Iterator<Item = String>) -> Result<Action, String> {
    let (mut target, mut out) = (None, None);
    while let Some(option) = input.next() {
        table.check_cli_flag("export", &option)?;
        let chosen = match option.as_str() {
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
    pub(crate) saves: Saves,
    pub(crate) web_debug_names: bool,
    pub(crate) trace_size: Option<[u32; 2]>,
    pub(crate) json: bool,
    pub(crate) game_args: Vec<String>,
    pub(crate) bind: Option<String>,
    pub(crate) join: Option<String>,
    pub(crate) scene: Option<String>,
    /// What the engine prints of what it logs, such as `wgpu=warn`.
    pub(crate) log: Option<String>,
    pub(crate) record: Option<PathBuf>,
    pub(crate) replay: Option<PathBuf>,
    pub(crate) page: Page,
    /// Bring the cooked assets and their generated names up to date before a check.
    pub(crate) cook: Cook,
    /// Where `thrum shot` writes its picture.
    pub(crate) shot: Option<PathBuf>,
    /// The folder of its own that a game keeps its files in, while another runs from the same place.
    pub(crate) apart: Option<&'static str>,
}

/// Whose saves, settings and controls an agent's game plays with.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Saves {
    #[default]
    Own,
    Player,
}

/// What a check does about assets that changed since they were cooked.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cook {
    /// Refuse them.
    #[default]
    Refuse,
    /// Name them in `src/art.rs`. The running game cooks them into the store it holds.
    Names,
    /// Name and cook them.
    All,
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

/// A shot's path or its plan's, read from the folder the command was run from, whichever folder the game runs in.
fn shot_path(input: &mut impl Iterator<Item = String>, option: &str) -> Result<String, String> {
    let path = argument(input, option)?;
    Ok(std::path::absolute(&path).map_or(path, |path| path.to_string_lossy().into_owned()))
}

fn parse_module(
    table: &CommandTable,
    name: &str,
    validate: Option<crate::command_table::ArgValidator>,
    args: Vec<String>,
) -> Result<Action, String> {
    for option in &args {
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
    let mut input: Vec<String> = input.into_iter().collect();
    let mut game = GameCommand {
        json: wants_json(&input),
        ..GameCommand::default()
    };
    let mut command = "run".to_owned();
    // The checkout's entry point exports too, so its tests link this worktree offline.
    if legacy && input.first().is_some_and(|first| first == "export") {
        return export(table, input.into_iter().skip(1));
    }
    if !legacy {
        if input.is_empty() {
            return Ok(Action::Help(None));
        }
        let name = input.remove(0);
        match name.as_str() {
            "--help" | "-h" => return Ok(Action::Help(None)),
            "--version" | "-V" => {
                return take_format(input)?
                    .first()
                    .map_or(Ok(Action::Version), |other| {
                        Err(format!("unexpected argument {other}"))
                    });
            }
            _ => {}
        }
        let Some(cli) = table.find_cli(&name) else {
            return Err(unknown_command(table, &name));
        };
        if input
            .iter()
            .any(|word| matches!(word.as_str(), "--help" | "-h"))
        {
            return Ok(Action::Help(Some(name)));
        }
        let CliRun::Builtin(kind) = cli.run else {
            return parse_module(table, &name, cli.validate, input);
        };
        if cli.answers_in_json() {
            input = take_format(input)?;
        }
        let mut rest = input.into_iter();
        match kind {
            BuiltinCli::Help => {
                let [name] = names(rest)?;
                return match name {
                    Some(name) if table.find_cli(&name).is_none() => {
                        Err(unknown_command(table, &name))
                    }
                    name => Ok(Action::Help(name)),
                };
            }
            BuiltinCli::New => return new(rest),
            BuiltinCli::Trace => {
                let args: Vec<String> = rest.collect();
                for option in &args {
                    table.check_cli_flag("trace", option)?;
                }
                return Ok(Action::Trace(args));
            }
            BuiltinCli::Docs => return docs(table, rest),
            BuiltinCli::Describe => {
                // A question about a capability is as many words as it takes.
                let mut rest = rest.peekable();
                let section = rest.next_if(|word| !word.starts_with('-'));
                let words = rest.collect::<Vec<_>>();
                if let Some(option) = words.iter().find(|word| word.starts_with('-')) {
                    return Err(format!("unexpected argument {option}"));
                }
                let asks = section.as_deref() == Some("capabilities");
                if let Some(word) = words.get(1).filter(|_| !asks) {
                    return Err(format!("unexpected argument {word}"));
                }
                let name = (!words.is_empty()).then(|| words.join(" "));
                return Ok(Action::Describe { section, name });
            }
            BuiltinCli::Inspect => return inspect(table, rest),
            BuiltinCli::Mcp => {
                let [] = names(rest)?;
                return Ok(Action::Mcp);
            }
            BuiltinCli::Tools => {
                let [] = names(rest)?;
                return Ok(Action::Tools);
            }
            BuiltinCli::Export => return export(table, rest),
            BuiltinCli::Run => (),
            BuiltinCli::Serve => game.mode = Mode::Serve,
            BuiltinCli::Check => game.mode = Mode::Check,
            BuiltinCli::Shot => {
                game.mode = Mode::Shot;
                let path = shot_path(&mut rest, "shot")?;
                game.shot = Some(path.clone().into());
                game.game_args.extend(["--thrum-shot".to_owned(), path]);
            }
        }
        command = name;
        input = rest.collect();
    }
    game_options(table, &command, legacy, game, input)
}

fn unknown_command(table: &CommandTable, name: &str) -> String {
    let known: Vec<_> = table.cli_commands().map(|(name, _)| name).collect();
    let near = crate::refusal::nearest(name, known.iter().copied(), 1);
    let hint = near
        .first()
        .map_or_else(String::new, |near| format!(" Did you mean {near}?"));
    format!(
        "unknown command {name}.{hint} The commands are {}",
        known.join(", ")
    )
}

/// The options of `run`, `serve`, `check` and `shot`, and of the checkout's entry point.
fn game_options(
    table: &CommandTable,
    command: &str,
    legacy: bool,
    mut game: GameCommand,
    input: Vec<String>,
) -> Result<Action, String> {
    let mut input = input.into_iter();
    let mut target_set = false;
    while let Some(option) = input.next() {
        if !legacy {
            table.check_cli_flag(command, &option)?;
        }
        let (flag, attached) = option
            .split_once('=')
            .filter(|(flag, _)| *flag == "--message-format")
            .map_or((option.as_str(), None), |(flag, value)| (flag, Some(value)));
        match flag {
            "--help" | "-h" => return Ok(Action::Help(None)),
            "--check" if legacy && !target_set => {
                game.mode = Mode::Check;
                target_set = true;
            }
            "--cook" if game.mode == Mode::Check => {
                game.cook = Cook::All;
            }
            "--offscreen" if !target_set && game.mode == Mode::Mac => {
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
            "--message-format" if legacy => {
                let format = attached.map_or_else(
                    || argument(&mut input, &option),
                    |value| Ok(value.to_owned()),
                )?;
                if !matches!(format.as_str(), "text" | "json") {
                    return Err(format!("unknown message format {format}. Use text or json"));
                }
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
            "--log" if game.mode != Mode::Check && game.log.is_none() => {
                let log = argument(&mut input, &option)?;
                game.game_args
                    .extend(["--thrum-log".to_owned(), log.clone()]);
                game.log = Some(log);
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
                    || (matches!(game.mode, Mode::Mac | Mode::Offscreen)
                        && flag == "--slot-directory") =>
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
            "--size" | "--density" if game.mode == Mode::Shot => {
                game.game_args.extend([
                    format!("--thrum-shot-{}", &flag[2..]),
                    argument(&mut input, &option)?,
                ]);
            }
            "--plan" if game.mode == Mode::Shot => {
                let plan = shot_path(&mut input, &option)?;
                game.game_args
                    .extend(["--thrum-capture-plan".to_owned(), plan]);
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

/// `thrum shot film --plan plan.json` keeps every picture of the plan, in a folder. A path with
/// an extension is one picture, the plan's last.
fn film(game: &mut GameCommand) {
    let planned = game
        .game_args
        .iter()
        .any(|arg| arg == "--thrum-capture-plan");
    let folder = game
        .shot
        .as_ref()
        .is_some_and(|path| path.extension().is_none());
    if game.mode != Mode::Shot || !planned || !folder {
        return;
    }
    for arg in &mut game.game_args {
        if arg == "--thrum-shot" {
            "--thrum-fixed".clone_into(arg);
        }
    }
    if !game.game_args.iter().any(|arg| arg == "--thrum-shot-size") {
        game.game_args
            .extend(["--thrum-shot-size".to_owned(), "960x540".to_owned()]);
    }
}

fn validate(mut game: GameCommand) -> Result<Action, String> {
    film(&mut game);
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

#[cfg(test)]
mod tests {
    use super::{Action, parse};
    use crate::command_table::CommandTable;

    fn game_args(input: &[&str]) -> Vec<String> {
        let table = CommandTable::builtin_table().expect("the commands");
        match parse(&table, input.iter().map(|&arg| arg.to_owned()), false) {
            Ok(Action::Game(game)) => game.game_args,
            Ok(_) => panic!("{input:?} starts no game"),
            Err(why) => panic!("{input:?}: {why}"),
        }
    }

    #[test]
    fn a_shot_with_a_plan_is_its_last_picture_or_a_film_of_it() {
        let here = |name: &str| std::path::absolute(name).unwrap().display().to_string();
        let (plan, png, film) = (here("throw.json"), here("throw.png"), here("film"));
        assert_eq!(
            game_args(&["shot", "throw.png", "--plan", "throw.json"]),
            ["--thrum-shot", &png, "--thrum-capture-plan", &plan]
        );
        assert_eq!(
            game_args(&["shot", "film", "--plan", "throw.json"]),
            [
                "--thrum-fixed",
                &film,
                "--thrum-capture-plan",
                &plan,
                "--thrum-shot-size",
                "960x540"
            ]
        );
        assert_eq!(
            game_args(&["shot", "film", "--size", "64x36", "--plan", "throw.json"]).len(),
            6
        );
        // With nothing to play, a name is the picture's own.
        assert_eq!(game_args(&["shot", "film"]), ["--thrum-shot", &film]);
    }
}
