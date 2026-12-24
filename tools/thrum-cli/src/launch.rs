mod changes;
pub(crate) mod ios;
mod live;
mod mac_reload;
pub(crate) mod profile;
pub(crate) mod web;

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::Duration,
};

use crate::{
    Result,
    args::{GameCommand, Mode, Page},
    catalog, engine, metadata,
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
    if command.mode == Mode::Serve {
        let executable = build(cargo, digest, Mode::Serve, false)?;
        let mut launch = Command::new(executable);
        launch
            .current_dir(cargo.directory)
            .args([
                "--thrum-serve",
                command.bind.as_deref().unwrap_or("127.0.0.1:0"),
            ])
            .args(&command.game_args);
        cargo.assets.apply(&mut launch);
        let status = launch.status()?;
        return if status.success() {
            Ok(())
        } else {
            Err(format!("match host exited with {status}").into())
        };
    }
    if command.mode == Mode::Web {
        let wasm = build(cargo, digest, Mode::Web, dev)?;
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
    let single_run = command.bind.is_some()
        || command.join.is_some()
        || command.mode == Mode::Shot
        || command.record.is_some()
        || command.replay.is_some()
        || command
            .game_args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--thrum-fixed" | "--thrum-realtime"));
    let executable = build(cargo, digest, command.mode, dev)?;
    if single_run {
        let _watch =
            if command.mode == Mode::Shot || command.bind.is_some() || command.join.is_some() {
                None
            } else {
                Some(cargo.assets.watch(cargo.directory, cargo.legacy, false)?)
            };
        let tools = (dev && command.replay.is_none())
            .then(|| tools_page::Server::start(cargo.directory, false, browser))
            .transpose()?;
        let link = tools.as_ref().and_then(|server| server.link.as_ref());
        let result = native(cargo, command, &executable, None, link)?.wait()?;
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
    let session = Session::new(output)?;
    let mut edits = Edits::new(cargo)?;
    let mut generation = 0;
    let mut child = Running(native(
        cargo,
        command,
        &copy_executable(&executable, &session, generation)?,
        Some((&session.0.join("entry"), None)),
        link,
    )?);
    loop {
        if let Some(status) = child.0.try_wait()? {
            drop(watch);
            return if status.success() {
                Ok(())
            } else {
                Err(format!("game exited with {status}").into())
            };
        }
        if let Some(edition) = edits.ready(cargo, output, command, &watch)? {
            let edition = edition.and_then(|(path, assets)| {
                Ok((copy_executable(&path, &session, generation + 1)?, assets))
            });
            match edition {
                Ok((executable, assets)) => {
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
                    child = Running(native(
                        &rebuilt,
                        command,
                        &executable,
                        Some((&entry, resume)),
                        link,
                    )?);
                    generation += 1;
                    let _removed = fs::remove_file(session.0.join(format!(
                        "game-{}{}",
                        generation - 1,
                        std::env::consts::EXE_SUFFIX
                    )));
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
    child: Option<Running>,
    web: Option<web::Server>,
    pub(super) tools: tools_page::Server,
    watch: std::sync::Arc<catalog::AssetWatch>,
    native: Option<mac_reload::MacParts>,
    // The host or browser can install code before we receive its confirmation.
    // Until a complete receipt, never infer what is running from disk.
    code_unconfirmed: bool,
    session: Session,
    live: Option<live::Live>,
}

impl AgentGame {
    pub(super) fn exited(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        self.child
            .as_mut()
            .map_or(Ok(None), |child| child.0.try_wait())
    }

    /// The folder this game keeps its saves in, and one for another version of it to start with a
    /// copy of them.
    pub(crate) fn saves_beside(&self) -> (PathBuf, PathBuf) {
        let output = self.session.0.parent().unwrap_or(&self.session.0);
        (output.join("slots"), output.join("mcp-beside/slots"))
    }

    /// Where a Web game's page is served.
    pub(super) fn page(&self) -> Option<&str> {
        self.web.as_ref().map(|server| server.address.as_str())
    }
}

/// Split one machine's default capacity between independent startup
/// builds. Keep small machines and other commands on Cargo's usual path.
pub(super) fn startup_jobs(cargo: &Cargo<'_>, command: &GameCommand) -> Option<usize> {
    if !editor(cargo, command) || !development(cargo, command) {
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
    let own_slots;
    let command = if command.mode == Mode::Offscreen
        && command.replay.is_none()
        && !(command.game_args.iter()).any(|arg| arg == "--thrum-slot-directory")
    {
        // A run without a window keeps what it saves from one start to the next, and apart from
        // the player's own.
        let mut with_slots = command.clone();
        let slots = output.join("slots").display().to_string();
        with_slots
            .game_args
            .extend(["--thrum-slot-directory".into(), slots]);
        own_slots = with_slots;
        &own_slots
    } else {
        command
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
        )
        .map(|(path, _)| path)
    };
    let session = Session::new(output)?;
    let watch = cargo.assets.watch(cargo.directory, cargo.legacy, is_web)?;
    let mut native_parts = None;
    let (tools, web, child) = if is_web {
        let executable = executable()?;
        if let Some(live) = &live {
            live.verify_start()?;
        }
        let (tools, server) =
            web::development(cargo, command, &session, &executable, &watch, browser)?;
        let child = (command.mcp && command.page == Page::Launcher)
            .then(|| chrome(&session, &server.address))
            .transpose()?;
        (tools, Some(server), child)
    } else {
        let marker = if command.trace_size.is_some() || command.apart.is_some() {
            &session.0
        } else {
            cargo.directory
        };
        let tools = tools_page::Server::start(marker, false, browser)?;
        let link = tools.link.as_ref();
        let entry = session.0.join("entry");
        let child = if let Some(live) = &live {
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
                            mac_reload::preflight(cargo, parts, pass)
                        })
                    },
                )
            };
            let parts = match start() {
                Err(why) if mac_reload::link_again(&*why) => start()?,
                result => result?,
            };
            let child =
                native_two_part(cargo.directory, cargo.assets, command, &parts, &entry, link)?;
            native_parts = Some(parts);
            child
        } else {
            let executable = executable()?;
            native(
                cargo,
                command,
                &copy_executable(&executable, &session, 0)?,
                Some((&entry, None)),
                link,
            )?
        };
        (tools, None, Some(child))
    };
    if !command.mcp && command.mode == Mode::Offscreen {
        writeln!(io::stderr().lock(), "THRUM_TOOLS_URL={}", tools.address)?;
    }
    let child = child.map(Running);
    Ok(AgentGame {
        child,
        web,
        tools,
        watch: std::sync::Arc::new(watch),
        native: native_parts,
        code_unconfirmed: false,
        session,
        live,
    })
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
    let recorded = serde_json::from_slice::<serde_json::Value>(header)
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
    let program = match std::env::consts::OS {
        "macos" => "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        _ => "google-chrome",
    };
    let profile = session.0.join("chrome");
    Ok(Command::new(program)
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--window-size=960,640",
            "--disable-backgrounding-occluded-windows",
        ])
        .arg(format!("{address}/"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()?)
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
                .status();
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
    entry_out: &Path,
    link: Option<&crate::dev_link::Listener>,
) -> Result<Child> {
    let mut launch = Command::new(&parts.host);
    launch
        .args(&command.game_args)
        .current_dir(directory)
        .env("THRUM_DEV_GAME_DYLIB", &parts.game_dylib);
    assets.apply(&mut launch);
    if let Some(link) = link {
        launch
            .arg("--thrum-dev-link")
            .arg(link.address()?.to_string());
    }
    launch.arg("--thrum-entry-out").arg(entry_out);
    if command.mcp {
        launch
            .env("THRUM_BACKGROUND", "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null());
    }
    Ok(launch.spawn()?)
}

impl Drop for Running {
    fn drop(&mut self) {
        let _stopped = self.0.kill();
        let _waited = self.0.wait();
    }
}

pub(super) struct Session(PathBuf);

impl Session {
    pub(super) fn new(output: &Path) -> Result<Self> {
        let folder = output.join(format!("play-{}", std::process::id()));
        // A game with no art has cooked nothing here yet.
        fs::create_dir_all(output)?;
        fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

fn copy_executable(path: &Path, session: &Session, generation: u64) -> Result<PathBuf> {
    let copy = session
        .0
        .join(format!("game-{generation}{}", std::env::consts::EXE_SUFFIX));
    fs::copy(path, &copy)?;
    Ok(copy)
}

fn native(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    path: &Path,
    entry: Option<(&Path, Option<&Path>)>,
    link: Option<&crate::dev_link::Listener>,
) -> Result<Child> {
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
        launch
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null());
    }
    Ok(launch.spawn()?)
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
                .map(|(assets, _)| reload(cargo, output, command, assets, watch))),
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
        let (metadata, _) = metadata::matched(cargo.directory, cargo.legacy, command.mode)?;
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
) -> Result<(PathBuf, catalog::Assets)> {
    // Publication of newly added sheets can delay this step. Resolve again
    // so the rule check and build don't reuse the graph from before that wait.
    let (metadata, _) = {
        let _admission = watch.admission();
        metadata::matched(cargo.directory, cargo.legacy, command.mode)?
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
        )?
    };
    Ok((executable, assets))
}

fn development(cargo: &Cargo<'_>, command: &GameCommand) -> bool {
    cargo.legacy.is_none()
        && command.mode != Mode::Shot
        && !command
            .game_args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--thrum-fixed" | "--thrum-realtime"))
}

/// The sound mix's module and its page scripts, built from the `thrum-audio` the game resolved.
pub(crate) struct SoundModule {
    pub(crate) mix: PathBuf,
    pub(crate) scripts: PathBuf,
}

/// Build the mix module a Chrome page loads, when the game's catalog has sound.
pub(crate) fn sound_module(cargo: &Cargo<'_>) -> Result<Option<SoundModule>> {
    sound_mix(cargo, None)
}

/// The sound mix's module, built with `rustflags` for an export, which rewrite the build's own
/// paths, in a build folder of its own so an export never rebuilds the mix `thrum run` serves.
pub(crate) fn sound_mix(
    cargo: &Cargo<'_>,
    rustflags: Option<&[String]>,
) -> Result<Option<SoundModule>> {
    if !cargo.assets.has_sound() {
        return Ok(None);
    }
    let audio = cargo.metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|package| package["name"] == "thrum-audio")
        .ok_or("the game's thrum has no sound mix; build it with the sound feature")?;
    let manifest = Path::new(text(audio, "manifest_path")?);
    let scripts = manifest
        .parent()
        .ok_or("thrum-audio has no folder")?
        .join("web");
    // Cargo takes features only for the workspace's own packages, so the mix is built from AUDIO's
    // manifest, into the game's target folder.
    let target =
        Path::new(text(cargo.metadata, "target_directory")?).join(if rustflags.is_some() {
            "thrum-sound-export"
        } else {
            "thrum-sound"
        });
    let mut build = cargo.command("rustc");
    if let Some(flags) = rustflags {
        build
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
            .env("CARGO_PROFILE_RELEASE_STRIP", "debuginfo");
    }
    build.arg("--manifest-path").arg(manifest);
    build.arg("--target-dir").arg(&target);
    build.args([
        "--lib",
        "--release",
        "--target",
        "wasm32-unknown-unknown",
        "--features",
        "mix-module",
        "--crate-type",
        "cdylib",
        "--message-format=json",
    ]);
    let mix = messages(&mut build)?
        .iter()
        .filter(|artifact| {
            artifact["reason"] == "compiler-artifact" && artifact["target"]["name"] == "thrum_audio"
        })
        .flat_map(|artifact| artifact["filenames"].as_array().into_iter().flatten())
        .filter_map(serde_json::Value::as_str)
        .find(|path| Path::new(path).extension().is_some_and(|ext| ext == "wasm"))
        .map(PathBuf::from)
        .ok_or("Cargo did not report the sound mix's module")?;
    Ok(Some(SoundModule { mix, scripts }))
}

fn build(cargo: &Cargo<'_>, digest: &str, mode: Mode, dev: bool) -> Result<PathBuf> {
    Ok(game_binary(cargo, digest, mode, dev, false, None)?.0)
}

fn game_binary(
    cargo: &Cargo<'_>,
    digest: &str,
    mode: Mode,
    dev: bool,
    compact_web: bool,
    edition: Option<&changes::Edition>,
) -> Result<(PathBuf, Vec<String>)> {
    if compact_web {
        profile::build(|compact| compile_game(cargo, digest, mode, dev, compact, edition))
    } else {
        compile_game(cargo, digest, mode, dev, false, edition)
    }
}

/// The stack of a game's page. Preparing a 3D scene nests more than a page's usual megabyte holds
/// in a build that is not optimised for size.
pub(crate) const WEB_STACK: &str = "link-arg=-zstack-size=4194304";

fn compile_game(
    cargo: &Cargo<'_>,
    digest: &str,
    mode: Mode,
    dev: bool,
    compact_web: bool,
    edition: Option<&changes::Edition>,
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
        if compact_web {
            // Pay once for a smaller engine. Every edit links and passes
            // that code through wasm-bindgen again. Leave the game's own
            // profile, checks and debug assertions alone.
            build.args([
                "--config",
                r#"profile.dev.package.thrum-engine.opt-level="s""#,
            ]);
            profile::configure(cargo, &mut build, true);
        }
        build
            .args(["--lib", "--crate-type=cdylib"])
            .env("THRUM_DEV_WEB_LIBRARY", "1");
        "cdylib"
    } else {
        if compact_web && mode == Mode::Offscreen {
            // A replay encodes pictures, as the editor's own build does.
            profile::configure(cargo, &mut build, false);
        }
        build.args(["--bin", name]);
        "bin"
    };
    if live_web {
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
    if dev {
        build.args(["--features", &source::dev_feature(cargo.game)?]);
    }
    if mode == Mode::Serve {
        build.arg("--no-default-features");
    }
    if mode == Mode::Web {
        build.args(["--target", "wasm32-unknown-unknown"]);
        build.args(["--", "-C", WEB_STACK]);
        if library.is_some() && compact_web {
            // This development bundle drops DWARF during binding. Skip
            // generating it in the edited game and discard dependency
            // DWARF at link time. Stripping symbols would also remove the
            // target_features section wasm-bindgen uses to select its ABI.
            build.args(["-C", "debuginfo=none", "-C", "strip=debuginfo"]);
        }
    }
    if !live_web {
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
    let artifacts = if matches!(mode, Mode::Web | Mode::Ios) {
        messages(&mut build)?
    } else {
        let target = Path::new(text(cargo.metadata, "target_directory")?);
        engine::build(cargo, engine::Lane::Game, target, || messages(&mut build))?
    };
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
            .filter_map(serde_json::Value::as_str)
            .find(|path| Path::new(path).extension().is_some_and(|ext| ext == "wasm"))
    } else {
        artifact["executable"].as_str()
    };
    path.map(|file| (PathBuf::from(file), crate::rules::warm::units(&artifacts)))
        .ok_or_else(|| "Cargo did not report the game executable's path".into())
}
