mod changes;
pub(crate) mod ios;
mod live;
mod mac_reload;
mod program;
pub(crate) mod web;

use crate::fs::{self, Run as _};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::Duration,
};

pub(crate) use program::Ended;
use program::Program;
use serde_json::Value;

use crate::{
    Result,
    args::{GameCommand, Mode, Page},
    catalog,
    engine::{PAGE, Stage},
    metadata,
    own::{self, Session, Turn},
    rules::{Cargo, has_kind, package, probe::messages, text},
    source, stages, tools_page,
};

/// The lease helper will wait for this command to exit. Build only the
/// two independent Cargo targets. A real launch still verifies the game
/// library and publishes its own receipt before opening the window.
pub(crate) fn prebuild(cargo: &Cargo<'_>, command: &GameCommand, output: &Path) -> Result<()> {
    let live = live::Live::new(cargo, command, output)?;
    crate::rules::warm::build(cargo, output, || {
        mac_reload::prebuild(cargo, &live.accepted)
    })?;
    live.verify_start()
}

/// Compile what `run` would start, so that nothing is left to compile when it does.
pub(crate) fn compile(cargo: &Cargo<'_>, command: &GameCommand, output: &Path) -> Result<()> {
    let dev = development(cargo, command);
    let window = matches!(command.mode, Mode::Mac | Mode::Offscreen);
    if dev && window && editor(cargo, command) {
        return prebuild(cargo, command, output);
    }
    let digest = &crate::rules::check(cargo, output)?;
    if command.mode == Mode::Ios {
        let session = Session::new(output)?;
        return ios::build_app(cargo, digest, &session.0.join("ios-0"), dev).map(drop);
    }
    build(cargo, digest, command.mode, dev, &Session::new(output)?).map(drop)
}

pub(crate) fn run(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    output: &Path,
    browser: &tools_page::Browser,
    ios_env: &ios::IosEnvironment,
) -> Result<()> {
    let dev = development(cargo, command);
    if dev && editor(cargo, command) {
        return launch_game(cargo, command, output, browser, true)?.run_edits();
    }
    let digest = &crate::rules::check(cargo, output)?;
    let session = Session::new(output)?;
    if command.mode == Mode::Serve {
        let executable = build(cargo, digest, Mode::Serve, false, &session)?;
        let mut launch = Command::new(executable);
        launch
            .current_dir(cargo.directory)
            .args([
                "--thrum-serve",
                command.bind.as_deref().unwrap_or("127.0.0.1:0"),
            ])
            .args(&command.game_args);
        cargo.assets.apply(&mut launch);
        let status = launch.run()?;
        return if status.success() {
            Ok(())
        } else {
            Err(format!("match host exited with {status}").into())
        };
    }
    if command.mode == Mode::Web {
        let wasm = build(cargo, digest, Mode::Web, dev, &session)?;
        let watch = cargo.assets.watch(cargo.directory, cargo.legacy, true)?;
        return web::serve(
            cargo,
            command,
            output,
            &wasm,
            &watch,
            dev.then_some(browser),
        );
    }
    if command.mode == Mode::Ios {
        return ios::run(cargo, command, output, digest, dev, browser, ios_env);
    }
    // A game that is only heard ends by itself, and nobody works it.
    let listens = command.game_args.iter().any(|arg| arg == "--thrum-listen");
    let single_run = command.bind.is_some()
        || command.join.is_some()
        || command.mode == Mode::Shot
        || command.record.is_some()
        || command.replay.is_some()
        || command
            .game_args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--thrum-fixed" | "--thrum-realtime"))
        || listens;
    let mut executable = build(cargo, digest, command.mode, dev, &session)?;
    if single_run {
        let _watch = if command.mode == Mode::Shot
            || listens
            || command.bind.is_some()
            || command.join.is_some()
        {
            None
        } else {
            Some(cargo.assets.watch(cargo.directory, cargo.legacy, false)?)
        };
        let tools = (dev && command.replay.is_none() && !listens)
            .then(|| tools_page::Server::start(cargo.directory, false, browser))
            .transpose()?;
        let link = tools.as_ref().and_then(|server| server.link.as_ref());
        let result = native(cargo, command, &executable, None, link)?.run()?;
        return if result.success() {
            Ok(())
        } else {
            Err(format!("game exited with {result}").into())
        };
    }
    let watch = cargo.assets.watch(cargo.directory, cargo.legacy, false)?;
    let tools = dev
        .then(|| tools_page::Server::start(cargo.directory, false, browser))
        .transpose()?;
    let link = tools.as_ref().and_then(|server| server.link.as_ref());
    let mut edits = Edits::new(cargo)?;
    let mut child = Running(
        native(
            cargo,
            command,
            &executable,
            Some((&session.0.join("entry"), None)),
            link,
        )?
        .start()?,
    );
    loop {
        if let Some(status) = child.0.try_wait()? {
            drop(watch);
            return if status.success() {
                Ok(())
            } else {
                Err(format!("game exited with {status}").into())
            };
        }
        if let Some(edition) = edits.ready(cargo, output, command, &watch, &session)? {
            match edition {
                Ok((rebuilt_executable, assets)) => {
                    let entry = session.0.join("entry");
                    let resume = session.0.join("resume");
                    let resume = if fs::copy(&entry, &resume).is_ok() {
                        Some(resume.as_path())
                    } else {
                        None
                    };
                    child.0.kill()?;
                    child.0.wait()?;
                    let rebuilt = Cargo {
                        assets: &assets,
                        ..cargo.clone()
                    };
                    child = Running(
                        native(
                            &rebuilt,
                            command,
                            &rebuilt_executable,
                            Some((&entry, resume)),
                            link,
                        )?
                        .start()?,
                    );
                    let _removed = fs::remove_file(&executable);
                    executable = rebuilt_executable;
                }
                Err(error) => {
                    let _reported = writeln!(io::stderr().lock(), "{error}");
                }
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub(super) struct AgentGame {
    /// The game's own program on this Mac.
    program: Option<Program>,
    /// The browser that shows its page.
    child: Option<Running>,
    web: Option<web::Server>,
    pub(super) tools: tools_page::Server,
    watch: std::sync::Arc<catalog::AssetWatch>,
    native: Option<mac_reload::MacParts>,
    // The host or browser can install code before we receive its confirmation.
    // Until a complete receipt, never infer what is running from disk.
    code_unconfirmed: bool,
    session: Session,
    /// Where this game keeps its saves, where the tool chose it.
    slots: Option<PathBuf>,
    live: Option<live::Live>,
}

impl AgentGame {
    /// How its program ended, if it did for good, and why, if that is known.
    pub(super) fn exited(&mut self) -> io::Result<Option<Ended>> {
        if let Some(over) = self.program.as_ref().and_then(Program::over) {
            return Ok(Some(over));
        }
        let Some(child) = &mut self.child else {
            return Ok(None);
        };
        Ok(child
            .0
            .try_wait()?
            .map(|status| Ended { status, why: None }))
    }

    /// The folder this game keeps its saves in, and whether that is removed when it stops.
    pub(crate) fn slots(&self) -> Option<(&Path, bool)> {
        let slots = self.slots.as_deref()?;
        Some((slots, slots.starts_with(&self.session.0)))
    }

    /// A folder, removed with this game, for another version of it to keep its saves in.
    pub(crate) fn slots_beside(&self) -> PathBuf {
        self.session.0.join("slots-beside")
    }

    /// Where a Web game's page is served.
    pub(super) fn page(&self) -> Option<&str> {
        self.web.as_ref().map(|server| server.address.as_str())
    }
}

/// Split one machine's default capacity between independent startup
/// builds. Keep small machines and other commands on Cargo's usual path.
pub(super) fn startup_jobs(cargo: &Cargo<'_>, command: &GameCommand) -> Option<usize> {
    let native = command.mode != Mode::Web;
    if !editor(cargo, command)
        || !development(cargo, command)
        || native && mac_reload::is_whole(cargo)
    {
        return None;
    }
    let lanes = if command.mode == Mode::Web { 3 } else { 2 };
    let jobs = thread::available_parallelism().ok()?.get() / lanes;
    (jobs >= 2).then_some(jobs)
}

fn editor(cargo: &Cargo<'_>, command: &GameCommand) -> bool {
    command.bind.is_none()
        && command.join.is_none()
        && command.record.is_none()
        && command.replay.is_none()
        && (command.mode == Mode::Web
            || matches!(command.mode, Mode::Mac | Mode::Offscreen) && mac_reload::supported(cargo))
}

pub(super) fn agent_game(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    output: &Path,
    browser: &tools_page::Browser,
) -> Result<AgentGame> {
    launch_game(
        cargo,
        command,
        output,
        &browser.for_agent(),
        editor(cargo, command),
    )
}

fn launch_game(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    output: &Path,
    browser: &tools_page::Browser,
    editor: bool,
) -> Result<AgentGame> {
    let session = Session::new(output)?;
    let slots = slots_of(command, &cargo.game["name"], output, &session);
    let own_slots;
    let command = match &slots {
        Some(slots) if named_slots(command).is_none() => {
            let mut with_slots = command.clone();
            with_slots
                .game_args
                .extend([SLOTS.into(), slots.display().to_string()]);
            own_slots = with_slots;
            &own_slots
        }
        _ => command,
    };
    let is_web = command.mode == Mode::Web;
    // Keep the same edition from compilation through admission. Data
    // saves can remain pending when the first link comes up.
    let live = editor
        .then(|| live::Live::new(cargo, command, output))
        .transpose()?;
    let edition = live.as_ref().map(|live| &live.accepted);
    let executable = || {
        if is_web
            && let Some(edition) = edition
            && cargo.launch_jobs.is_some()
        {
            return crate::rules::warm::start_web(cargo, output, &edition.inputs, || {
                game_binary(
                    cargo,
                    "",
                    Mode::Web,
                    true,
                    !command.web_debug_names,
                    Some(edition),
                    &session,
                )
                .map(|(path, _)| path)
            });
        }
        let crate::rules::Checked {
            digest,
            source,
            notes,
        } = crate::rules::check_saved_identities(
            cargo,
            output,
            edition.map(|edition| &edition.inputs),
        )?;
        crate::rules::tell(&notes);
        if command.trace_size.is_some()
            && let Some(recording) = &command.replay
        {
            recorded_under(recording, &source)?;
        }
        game_binary(
            cargo,
            &digest,
            command.mode,
            true,
            !command.web_debug_names,
            edition,
            &session,
        )
        .map(|(path, _)| path)
    };
    let watch = cargo.assets.watch(cargo.directory, cargo.legacy, is_web)?;
    let mut native_parts = None;
    let (tools, web, child, program) = if is_web {
        let executable = executable()?;
        if let Some(live) = &live {
            live.verify_start()?;
        }
        let (tools, server) =
            web::development(cargo, command, &session, &executable, &watch, browser)?;
        let child = (command.mcp && command.page == Page::Launcher)
            .then(|| chrome(&session, &server.address))
            .transpose()?;
        (tools, Some(server), child, None)
    } else {
        let marker = if command.trace_size.is_some() || command.apart.is_some() {
            &session.0
        } else {
            cargo.directory
        };
        let tools = tools_page::Server::start(marker, false, browser)?.of(cargo.directory);
        let link = tools.link.as_ref();
        let entry = session.0.join("entry");
        let command = if let Some(live) = &live {
            // Validate the actual library before opening a device, as on
            // an engine restart. This avoids compiling and linking a second
            // copy of the game just to run its startup checks.
            let start = || {
                crate::rules::warm::start(
                    cargo,
                    output,
                    || mac_reload::build_parts(cargo, &session, 1, &live.accepted),
                    |parts, pass| {
                        live.verify_start()?;
                        stages::time("check_start_ms", || {
                            mac_reload::preflight(cargo, &session, parts, pass)
                        })
                    },
                )
            };
            let parts = match start() {
                Err(why) if mac_reload::link_again(&*why) => start()?,
                result => result?,
            };
            let entry = (entry.as_path(), None);
            let command =
                native_two_part(cargo.directory, cargo.assets, command, &parts, entry, link)?;
            native_parts = Some(parts);
            command
        } else {
            native(cargo, command, &executable()?, Some((&entry, None)), link)?
        };
        // A recording begins with its own world, so its game cannot go on in another program.
        let goes_on = live.is_some();
        let program = Program::start(command, &session.0.join("kept"), goes_on, &tools.bridge)?;
        (tools, None, None, Some(program))
    };
    if !command.mcp && command.mode == Mode::Offscreen {
        writeln!(io::stderr().lock(), "THRUM_TOOLS_URL={}", tools.address)?;
    }
    if !command.mcp {
        tools.bridge.show_said();
    }
    Ok(AgentGame {
        program,
        child: child.map(Running),
        web,
        tools,
        watch: std::sync::Arc::new(watch),
        native: native_parts,
        code_unconfirmed: false,
        session,
        slots,
        live,
    })
}

const SLOTS: &str = "--thrum-slot-directory";

/// The folder for saves that a game's own arguments name.
fn named_slots(command: &GameCommand) -> Option<&String> {
    let mut arguments = command.game_args.iter();
    arguments.find(|argument| *argument == SLOTS)?;
    arguments.next()
}

/// Where a game keeps its saves, settings and controls. `None` leaves it to the game: a window's own
/// folder, a page's storage, or nothing for a replay.
fn slots_of(
    command: &GameCommand,
    package: &Value,
    output: &Path,
    session: &Session,
) -> Option<PathBuf> {
    if let Some(named) = named_slots(command) {
        return Some(named.into());
    }
    if command.replay.is_some() {
        return None;
    }
    match command.mode {
        // Where a window's game keeps them (`saves_of` in crates/thrum/src/game/play/mac.rs).
        Mode::Offscreen | Mode::Mac if command.saves == crate::args::Saves::Player => {
            let home = std::env::home_dir()?;
            let games = home.join("Library/Application Support/Thrum");
            Some(games.join(package.as_str()?))
        }
        // Agents play at the same time as each other and as the player, so each game of theirs
        // begins with empty slots of its own, removed with it.
        Mode::Offscreen | Mode::Mac if command.mcp => Some(session.0.join("slots")),
        // A run without a window keeps what it saves from one start to the next.
        Mode::Offscreen => Some(output.join("slots")),
        _ => None,
    }
}

/// A replay reproduces a recording's digests only under the rules that made it, so a trace of one
/// made under other rules is refused before the game is built, naming both rule-set identities.
fn recorded_under(recording: &Path, current: &str) -> Result<()> {
    let bytes = fs::read(recording)?;
    let header =
        bytes
            .strip_prefix(b"THRUM RUN 1\n".as_slice())
            .map_or(bytes.as_slice(), |stream| {
                stream
                    .split(|&byte| byte == b'\n')
                    .next()
                    .unwrap_or_default()
            });
    let recorded = serde_json::from_slice::<Value>(header)
        .ok()
        .and_then(|run| run["rules"].as_str().map(str::to_owned));
    match recorded {
        Some(recorded) if recorded != current => Err(format!(
            "{} was recorded under the rule set {recorded}, and this game's rule set is {current}. \
             Record the run again under these rules, or replay its inputs under the new rules \
             with play_recording in a test.",
            recording.display()
        )
        .into()),
        _ => Ok(()),
    }
}

fn chrome(session: &Session, address: &str) -> Result<Child> {
    let profile = session.0.join("chrome");
    Ok(crate::review::chrome::headless(&profile)
        .arg("--window-size=960,640")
        .arg(format!("{address}/"))
        .start()?)
}

struct Running(Child);

// Let Chrome retire its child renderers before deleting their profile.
// Child::kill is the bounded fallback in Running if the browser hung.
#[cfg(unix)]
impl Drop for AgentGame {
    fn drop(&mut self) {
        if self.web.is_some()
            && let Some(Running(child)) = &mut self.child
            && matches!(child.try_wait(), Ok(None))
        {
            let sent = Command::new("/bin/kill")
                .arg("-TERM")
                .arg(child.id().to_string())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .run();
            if sent.is_ok_and(|status| status.success()) {
                let started = std::time::Instant::now();
                while started.elapsed() < Duration::from_secs(3)
                    && matches!(child.try_wait(), Ok(None))
                {
                    thread::sleep(Duration::from_millis(12));
                }
            }
        }
    }
}
fn native_two_part(
    directory: &Path,
    assets: &catalog::Assets,
    command: &GameCommand,
    parts: &mac_reload::MacParts,
    (entry_out, resume): (&Path, Option<&Path>),
    link: Option<&crate::dev_link::Listener>,
) -> Result<Command> {
    let mut launch = Command::new(&parts.host);
    launch.args(&command.game_args).current_dir(directory);
    if let Some(library) = &parts.game_dylib {
        launch.env("THRUM_DEV_GAME_DYLIB", library);
    }
    assets.apply(&mut launch);
    if let Some(link) = link {
        launch
            .arg("--thrum-dev-link")
            .arg(link.address()?.to_string());
    }
    launch.arg("--thrum-entry-out").arg(entry_out);
    if let Some(resume) = resume {
        launch.arg("--thrum-entry-in").arg(resume);
    }
    if command.mcp {
        launch
            .env("THRUM_BACKGROUND", "1")
            .stdin(std::process::Stdio::null());
    }
    Ok(launch)
}

impl Drop for Running {
    fn drop(&mut self) {
        let _stopped = self.0.kill();
        let _waited = self.0.wait();
    }
}

fn native(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    path: &Path,
    entry: Option<(&Path, Option<&Path>)>,
    link: Option<&crate::dev_link::Listener>,
) -> Result<Command> {
    let mut launch = Command::new(path);
    launch.args(&command.game_args).current_dir(cargo.directory);
    cargo.assets.apply(&mut launch);
    if let Some(address) = &command.bind {
        launch.args(["--thrum-host", address]);
    }
    if let Some(ticket) = &command.join {
        launch.args(["--thrum-join", ticket]);
    }
    if let Some(link) = link {
        launch
            .arg("--thrum-dev-link")
            .arg(link.address()?.to_string());
    }
    if let Some((output, resume)) = entry {
        launch.arg("--thrum-entry-out").arg(output);
        if let Some(resume) = resume {
            launch.arg("--thrum-entry-in").arg(resume);
        }
    }
    if command.mcp {
        launch.env("THRUM_BACKGROUND", "1");
    }
    if command.mode == Mode::Offscreen || command.mcp {
        launch.stdin(std::process::Stdio::null());
    }
    Ok(launch)
}

/// The state of the files that the game is built from.
pub(crate) fn saved_files(cargo: &Cargo<'_>) -> Result<u64> {
    changes::Changes::new(cargo).map(|changes| changes.digest())
}

struct Edits {
    changes: changes::Changes,
    pending: Option<(catalog::Assets, Option<thrum_asset::Head>)>,
}

impl Edits {
    fn new(cargo: &Cargo<'_>) -> Result<Self> {
        Ok(Self {
            changes: changes::Changes::new(cargo)?,
            pending: None,
        })
    }

    fn ready(
        &mut self,
        cargo: &Cargo<'_>,
        output: &Path,
        command: &GameCommand,
        watch: &catalog::AssetWatch,
        session: &Session,
    ) -> Result<Option<Result<(PathBuf, catalog::Assets)>>> {
        if self.changes.ready()? {
            self.pending = match self.prepare(cargo, command, watch) {
                Ok(assets) => Some((assets, None)),
                Err(error) => {
                    self.pending = None;
                    return Ok(Some(Err(error)));
                }
            };
        }
        if self.changes.settling() {
            return Ok(None);
        }
        let Some((assets, head)) = &mut self.pending else {
            return Ok(None);
        };
        match assets.sheets_published(head) {
            Ok(false) => Ok(None),
            // The old game keeps running while the cooker publishes.
            Ok(true) => Ok(self
                .pending
                .take()
                .map(|(assets, _)| reload(cargo, output, command, assets, watch, session))),
            Err(error) => {
                self.pending = None;
                Ok(Some(Err(error)))
            }
        }
    }

    fn prepare(
        &mut self,
        cargo: &Cargo<'_>,
        command: &GameCommand,
        watch: &catalog::AssetWatch,
    ) -> Result<catalog::Assets> {
        // A running tool has to agree with the current game before writing
        // another catalog, just as a newly dispatched command does.
        let _admission = watch.admission();
        let metadata = metadata::matched(cargo.directory, cargo.legacy)?;
        let resolved = Cargo {
            game: metadata::package(&metadata, cargo.directory)?,
            metadata: &metadata,
            ..cargo.clone()
        };
        self.changes.retarget(&resolved)?;
        cargo.assets.refresh(cargo.directory, command.json)
    }
}

fn reload(
    cargo: &Cargo<'_>,
    output: &Path,
    command: &GameCommand,
    assets: catalog::Assets,
    watch: &catalog::AssetWatch,
    session: &Session,
) -> Result<(PathBuf, catalog::Assets)> {
    // Publication of newly added sheets can delay this step. Resolve again
    // so the rule check and build don't reuse the graph from before that wait.
    let metadata = {
        let _admission = watch.admission();
        metadata::matched(cargo.directory, cargo.legacy)?
    };
    let rebuilt = Cargo {
        game: metadata::package(&metadata, cargo.directory)?,
        metadata: &metadata,
        assets: &assets,
        ..cargo.clone()
    };
    // The notes were told when the game started.
    let digest = crate::rules::check_saved_identities(&rebuilt, output, None)?.digest;
    // A pin can also change during the isolated rules check. Don't build
    // or launch a game on a graph different from the one just checked.
    let current = {
        let _admission = watch.admission();
        metadata::matched_locked(cargo.directory, cargo.legacy)?
    };
    if current["resolve"] != metadata["resolve"] {
        return Err(
            "the game's Cargo resolution changed during its rules check; save again to rebuild"
                .into(),
        );
    }
    let executable = if command.mode == Mode::Ios {
        let rebuild_dir = output.join(format!("ios-rebuild-{}", std::process::id()));
        ios::build_app(
            &rebuilt,
            &digest,
            &rebuild_dir,
            development(&rebuilt, command),
        )?
        .0
    } else {
        build(
            &rebuilt,
            &digest,
            command.mode,
            development(&rebuilt, command),
            session,
        )?
    };
    Ok((executable, assets))
}

fn development(cargo: &Cargo<'_>, command: &GameCommand) -> bool {
    // One of the repository's own examples on a device is a plain build, which nothing here talks to.
    let example_on_ios = cargo.legacy.is_some() && command.mode == Mode::Ios;
    !example_on_ios
        && command.mode != Mode::Shot
        && !command
            .game_args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--thrum-fixed" | "--thrum-realtime"))
}

/// The sound mix's module and its page scripts, which a Chrome page loads.
pub(crate) struct SoundModule {
    pub(crate) mix: PathBuf,
    pub(crate) scripts: PathBuf,
}

/// The sound mix that belongs to a page's engine, when the game's catalog has sound.
pub(crate) fn sound_module(cargo: &Cargo<'_>, stage: Stage) -> Result<Option<SoundModule>> {
    if !cargo.assets.has_sound() {
        return Ok(None);
    }
    let folder = cargo.sound_mix(stage)?;
    Ok(Some(SoundModule {
        mix: folder.join("mix.wasm"),
        scripts: folder,
    }))
}

/// A game's program as `thrum shot` runs it, built if it has to be.
pub(crate) fn program(cargo: &Cargo<'_>, output: &Path) -> Result<own::Program> {
    let digest = crate::rules::check(cargo, output)?;
    let session = Session::new(output)?;
    let program = build(cargo, &digest, Mode::Shot, false, &session)?;
    Ok(own::Program::new(program, session))
}

fn build(
    cargo: &Cargo<'_>,
    digest: &str,
    mode: Mode,
    dev: bool,
    session: &Session,
) -> Result<PathBuf> {
    Ok(game_binary(cargo, digest, mode, dev, false, None, session)?.0)
}

/// The stack of a game's page. Preparing a 3D scene nests more than a page's usual megabyte holds
/// in a build that is not optimised for size.
pub(crate) const WEB_STACK: &str = "link-arg=-zstack-size=4194304";

/// In how many parts the compiler makes a saved game's machine code, and keeps those that did not
/// change for the next save. It makes 256 by itself. Most of them hold the engine's generic code, and
/// a save copies every one of them twice: that took 0.4 s of the system's time beside 0.2 s of
/// compiling. With 64 it takes 0.15 s, and the compiling no more (M3 Max, 24 December 2026).
const PARTS: &str = "-Ccodegen-units=64";

/// Build the game's program into this session, and name what was compiled for it.
fn game_binary(
    cargo: &Cargo<'_>,
    digest: &str,
    mode: Mode,
    dev: bool,
    compact_web: bool,
    edition: Option<&changes::Edition>,
    session: &Session,
) -> Result<(PathBuf, Vec<String>)> {
    let targets: Vec<_> = cargo.game["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|target| has_kind(target, "bin"))
        .collect();
    let target = match targets.as_slice() {
        [one] => *one,
        _ => targets
            .into_iter()
            .find(|target| target["name"] == cargo.game["default_run"])
            .ok_or("the game must declare one binary or set default-run")?,
    };
    let live_web = dev && mode == Mode::Web;
    let library = if live_web {
        web::dev_entry::library(cargo, target)
    } else {
        None
    };
    let name = text(library.unwrap_or(target), "name")?;
    let mut build = cargo.command(if mode == Mode::Web { "rustc" } else { "build" });
    cargo.assets.apply(&mut build);
    build.args([
        "--locked",
        "-p",
        text(cargo.game, "name")?,
        "--message-format=json",
    ]);
    build.env_remove("THRUM_DEV_WEB_LIBRARY");
    let folder = if mode == Mode::Web { PAGE } else { "debug" };
    let _turn = Turn::wait(&Path::new(text(cargo.metadata, "target_directory")?).join(folder))?;
    let _package = if live_web {
        let output = if library.is_some() {
            package::Output::WebLibrary
        } else {
            package::Output::WebBinary
        };
        output.configure(cargo, edition.map(|edition| &edition.inputs), &mut build)?
    } else {
        None
    };
    let kind = if library.is_some() {
        // The library and binary can have the same wasm file name. Keep
        // their artifacts separate, including when a custom main is added.
        build
            .args(["--lib", "--crate-type=cdylib"])
            .env("THRUM_DEV_WEB_LIBRARY", "1");
        "cdylib"
    } else {
        build.args(["--bin", name]);
        "bin"
    };
    // A program whose saves reach it reads its content from the game's folder.
    let live = live_web || dev && edition.is_some() && mac_reload::is_whole(cargo);
    if live {
        crate::rules::warm::dev_inputs(
            cargo,
            &mut build,
            edition.map(|edition| edition.inputs.game.as_str()),
        );
    } else if !dev {
        build.env("THRUM_CHECKED_RULES_DIGEST", digest);
    } else {
        build.env_remove("THRUM_CHECKED_RULES_DIGEST");
    }
    let page = (mode == Mode::Web).then_some(PAGE);
    if cargo.use_engine(&mut build, page, Stage::Making)?.is_none() {
        if dev {
            build.args(["--features", &source::dev_feature(cargo.game)?]);
        }
        if mode == Mode::Serve {
            build.arg("--no-default-features");
        }
    }
    if mode == Mode::Web {
        build.args(["--target", PAGE]);
        build.args(["--", "-C", WEB_STACK, crate::engine::PAGE_FLAG]);
        if dev {
            // A page puts its stack back after a rule that failed, and counts the rounds of the game's
            // loops (`web/loops.rs`).
            build.args(["-C", "link-arg=--export=__stack_pointer"]);
            build.args(["-C", &format!("link-arg=--export-if-defined={}", web::LOOK)]);
        }
        if library.is_some() && compact_web {
            // This development bundle drops DWARF during binding. Skip
            // generating it in the edited game and discard dependency
            // DWARF at link time. Stripping symbols would also remove the
            // target_features section wasm-bindgen uses to select its ABI.
            build.args(["-C", "debuginfo=none", "-C", "strip=debuginfo", PARTS]);
        }
    }
    if !live {
        let content: BTreeMap<_, _> = catalog::files(&cargo.directory.join("assets/content"))?
            .into_iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
            .map(|path| -> Result<_> {
                let relative = path
                    .strip_prefix(cargo.directory)?
                    .to_str()
                    .ok_or("non-UTF-8 content path")?
                    .replace(std::path::MAIN_SEPARATOR, "/");
                Ok((relative, fs::read_to_string(path)?))
            })
            .collect::<Result<_>>()?;
        build.env("THRUM_SDK_CONTENT_JSON", serde_json::to_string(&content)?);
    }
    let artifacts = messages(&mut build)?;
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    if !artifacts.iter().any(|artifact| {
        artifact["reason"] == "compiler-artifact" && artifact["package_id"] == sdk["id"]
    }) {
        // A manifest or lockfile save may have raced Cargo's build.
        // Never start an executable that did not build with the admitted SDK.
        metadata::matched_locked(cargo.directory, cargo.legacy)?;
        return Err(
            "Cargo did not build the game with the checked SDK; save again to rebuild".into(),
        );
    }
    let artifact = artifacts
        .iter()
        .find(|artifact| {
            artifact["reason"] == "compiler-artifact"
                && artifact["package_id"] == cargo.game["id"]
                && artifact["target"]["name"] == name
                && has_kind(&artifact["target"], kind)
        })
        .ok_or("Cargo did not emit the game executable")?;
    let path = if mode == Mode::Web {
        artifact["filenames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find(|path| Path::new(path).extension().is_some_and(|ext| ext == "wasm"))
    } else {
        artifact["executable"].as_str()
    };
    let made = path.ok_or("Cargo did not report the game executable's path")?;
    let own = session.keep(Path::new(made))?;
    Ok((own, crate::rules::warm::units(&artifacts)))
}

#[cfg(test)]
mod tests;
