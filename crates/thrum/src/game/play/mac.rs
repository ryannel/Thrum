use std::{
    ops::ControlFlow,
    path::Path,
    time::{Duration, Instant},
};

use thrum_app::{
    arguments::{self, Given},
    offscreen::{Offscreen, open_device},
};
use thrum_render::capabilities::OpenedDevice;

use super::{Game, hosted::Hosted};

mod capture;
mod costs;
#[cfg(feature = "dev")]
mod dev_session;
#[cfg(feature = "dev")]
pub(super) mod host_dylib;
mod launch_arguments;
mod pad;
use crate::{Error, Result};
use launch_arguments::{ARGUMENTS, TOOL, left_out, wrong_value};

pub(super) fn measure(
    game: Game,
    warmup: u32,
    pictures: u32,
    keys: impl Fn(u32) -> Option<(crate::Key, crate::Key)>,
    measure: impl FnOnce(&str, &mut dyn FnMut() -> Result) -> Result,
) -> Result {
    use super::hosted::DeviceEvent;

    let invalid =
        |error: &dyn std::fmt::Display| Error::invalid("offscreen measurement", error.to_string());
    let hosted = Hosted::new(game.test()?, super::super::assets::Assets::default(), None)?;
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&hosted)).map_err(|error| invalid(&error))?;
    let input = hosted.input();
    let mut offscreen = Offscreen::new(
        hosted.offscreen(),
        &device,
        &capabilities,
        &queue,
        [480, 360],
    )
    .map_err(|error| invalid(&error))?;
    let mut submit = |frame| -> Result {
        if let Some((key, other)) = keys(frame) {
            input
                .lock()
                .expect("offscreen controls")
                .extend([DeviceEvent::Key(other, false), DeviceEvent::Key(key, true)]);
        }
        let report = offscreen
            .step_at(Duration::from_nanos(16_666_667) * frame)
            .map_err(|error| invalid(&error))?;
        if !report.submitted || report.tick != u64::from(frame) {
            return Err(invalid(&format!("frame {frame} did not submit its tick")));
        }
        wait_frames(&mut offscreen).map_err(|error| invalid(&error))
    };
    let end = warmup
        .checked_add(pictures)
        .ok_or_else(|| invalid(&"too many pictures"))?;
    if pictures == 0 {
        return Err(invalid(&"no pictures to measure"));
    }
    for frame in 1..=warmup {
        submit(frame)?;
    }
    measure(&capabilities.adapter().name, &mut || {
        for frame in warmup + 1..=end {
            submit(frame)?;
        }
        Ok(())
    })
}

/// Play a checked game, once what its program was started with is something it takes.
pub(super) fn launch(game: Game) -> Result {
    let options = LaunchOptions::read()?;
    #[cfg(feature = "dev")]
    options.keep();
    check_or_launch(game, options)
}

/// Check a game for the tool that built it, before it opens anything, or play it.
fn check_or_launch(game: Game, options: LaunchOptions) -> Result {
    #[cfg(feature = "dev")]
    if let Some(pass) = &options.check_candidate {
        game.verify_dev_rules(pass)?;
        return game.checked_start().map(drop);
    }
    game.__require_rules_pass()?;
    #[cfg(feature = "dev")]
    options.try_shader_edits()?;
    launch_with_options(game, options)
}

#[cfg(feature = "dev")]
fn use_trace_content(game: &mut Game, records: Option<&Path>) -> Result {
    let Some(records) = records else {
        return Ok(());
    };
    let bytes =
        std::fs::read(records).map_err(|why| Error::invalid("trace content", why.to_string()))?;
    let records = std::sync::Arc::new(
        serde_json::from_slice(&bytes)
            .map_err(|why| Error::invalid("trace content", why.to_string()))?,
    );
    let root =
        std::env::current_dir().map_err(|why| Error::invalid("game directory", why.to_string()))?;
    for source in &mut game.description.content {
        source.trace_from(&root, &records);
    }
    Ok(())
}

/// Start from a recording: to play it again, or to go on from its start as a turn of this game.
#[cfg_attr(
    not(feature = "dev"),
    expect(
        unused_mut,
        reason = "only a development build reads a trace's content"
    )
)]
fn recorded(mut game: Game, options: &mut LaunchOptions) -> Result<crate::TestGame> {
    #[cfg(feature = "dev")]
    use_trace_content(&mut game, options.trace_content.as_deref())?;
    #[cfg(feature = "dev")]
    if let Some(turn) = options.turn.take() {
        return game.carry(crate::Recording::read(turn)?);
    }
    match options.replay.clone() {
        Some(replay) => {
            let run = crate::Recording::read(replay)?;
            if let Some(doubt) = game.doubt(&run)? {
                crate::notice::say(&doubt);
            }
            game.open_recording(run)
        }
        None => game.test(),
    }
}

/// Start a game for one machine: a recording, a scene, or where the program before this one ended.
fn play_alone(game: Game, options: &mut LaunchOptions, for_tool: bool) -> Result<crate::TestGame> {
    if options.has_recording() {
        return recorded(game, options);
    }
    #[cfg(feature = "dev")]
    let game = match game.go_on()? {
        Ok(game) => return Ok(game),
        Err(game) => game,
    };
    if for_tool {
        let resume = options
            .entry_input
            .as_ref()
            .and_then(|path| super::scene_entry::read(path.as_os_str()));
        return game.start_for_tool(options.scene.as_deref(), resume);
    }
    match options.scene.take() {
        Some(scene) => game.start_authored(&scene),
        None => game.test(),
    }
}

fn launch_with_options(mut game: Game, mut options: LaunchOptions) -> Result {
    let name = game.description.name.clone();
    #[cfg_attr(
        not(feature = "sound"),
        expect(unused_mut, reason = "only a sound build sets the tap")
    )]
    let mut assets =
        super::super::assets::Assets::load(game.description.rules_module.expect("checked digest"))?;
    #[cfg(feature = "sound")]
    {
        use crate::sound::output::{Hearer, Tap};
        let tap = Tap::new(options.sound_tap.clone(), options.sound_tap_seconds);
        assets.hearer = match tap {
            Some(tap) => Hearer::Tap(tap),
            None if options.sound.unwrap_or(!options.is_offscreen()) => Hearer::Speakers,
            None => Hearer::Nobody,
        };
    }
    let output = options.entry_output.take();
    let package = game
        .description
        .rules_module
        .expect("checked digest")
        .package();
    let folder = options.saves_of(package);
    let choices = folder.clone();
    if let Some(folder) = &folder {
        game.begin_with_choices_in(folder);
    }
    game.description.save_setup.backend =
        folder.map_or(crate::save::Backend::Memory, crate::save::Backend::native);
    #[cfg(feature = "multiplayer")]
    if options.table.is_some() {
        game.require_multiplayer()?;
    } else {
        game.check_multiplayer()?;
    }
    #[cfg(feature = "multiplayer")]
    let live_local = options
        .table
        .as_ref()
        .map(|mode| matches!(mode, TableMode::Listen(_)));
    #[cfg(not(feature = "multiplayer"))]
    let live_local: Option<bool> = None;
    #[cfg(feature = "multiplayer")]
    if live_local.is_some() && (options.replay.is_some() || options.scene.is_some()) {
        return Err(Error::invalid(
            "match launch",
            "start in the standard lobby without scene or replay overrides",
        ));
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    let trace_module = (options.replay.is_some() && options.dev_paused)
        .then(|| game.description.rules_module.expect("checked digest"));
    let mut game = if live_local == Some(true) {
        start_match(game, true)?
    } else if live_local == Some(false) {
        game.test()?
    } else {
        play_alone(game, &mut options, output.is_some())?
    };
    if let Some(tick) = options.replay_start {
        if game.playback.is_none() {
            return Err(Error::invalid(
                "replay start",
                "choose a recording before seeking",
            ));
        }
        while game.committed_tick() < tick {
            if game.playback.is_none() {
                return Err(Error::invalid(
                    "replay start",
                    "the recording ends before that tick",
                ));
            }
            game.replay_commit()?;
        }
    }
    assets.verify(&game)?;
    if let Some(folder) = choices {
        game.use_choices_in(&folder)?;
    }
    if let Some(path) = options.record.take() {
        game.record_to_file(&path)?;
    }
    #[cfg(feature = "dev")]
    let game = {
        let mut game = game;
        #[cfg(feature = "ui")]
        if let Some(module) = trace_module {
            game.park_trace(super::super::assets::Assets::load(module)?);
        } else if options.dev_link.is_some()
            && live_local.is_none()
            && game.playback.is_none()
            && !game.replay_finished
        {
            game.retain_inputs()?;
        }
        if options.dev_paused
            && live_local.is_none()
            && !game.replay_finished
            && !game.is_carrying()
            && !game.is_stopped()
        {
            game.screen.tool_hold = Some(false);
            game.pause();
            game.step()?;
        }
        if let Some(address) = options.dev_link.take() {
            game.__dev_connect(address)?;
            if options.dev_offscreen
                && live_local.is_none()
                && let Some(link) = &mut game.dev_link
            {
                link.offscreen_extent = Some(options.offscreen_extent());
            }
        }
        game
    };
    let warning = game.restart_warning.as_deref();
    if let Some(warning) = warning {
        use std::io::Write as _;
        let _reported = writeln!(std::io::stderr().lock(), "{warning}");
    }
    let source = assets.store.clone().map(Into::into);
    #[cfg(feature = "multiplayer")]
    let mut hosted = if let Some(table) = options.table.take() {
        use super::super::multiplayer::live::RunningGame;
        let identity = game.match_identity()?;
        let running = match table {
            TableMode::Listen(address) => RunningGame::listen(game, identity, address, true)?,
            TableMode::Join(ticket) => RunningGame::join(game, identity, &ticket)?,
        };
        Hosted::with_game(running, assets, source)?
    } else {
        Hosted::new(game, assets, source)?
    };
    #[cfg(not(feature = "multiplayer"))]
    let mut hosted = Hosted::new(game, assets, source)?;
    if let Some(output) = output {
        hosted.report_entries(super::scene_entry::Report::new(Box::new(move |record| {
            super::scene_entry::write(&output, record);
        })));
    }
    // Every Mac run, windowed or captured, reads the pad through the same route. The pad in the
    // player's hands belongs to the game on the screen.
    hosted.use_pad(Box::new(pad::MacPad::open(
        &options.pad,
        !options.is_offscreen(),
    )));
    let mut hosted = match ended(offscreen(hosted, &mut options)) {
        ControlFlow::Break(ran) => return ran.map_err(|error| Error::invalid(name, error)),
        ControlFlow::Continue(hosted) => hosted,
    };
    if let Some((path, prove_pointer)) = options.window_witness {
        hosted
            .watch_window(&path, prove_pointer)
            .map_err(|error| Error::invalid(name.as_str(), error.to_string()))?;
    }
    #[cfg(feature = "ui")]
    if let Some(script) = options.interface_script {
        hosted.script_window(script);
    }
    let title = Box::leak(name.into_boxed_str());
    let config = thrum_app::Config {
        arguments: Some(ARGUMENTS),
        ..thrum_app::Config::new("thrum", title)
    };
    #[cfg(feature = "dev")]
    if options.dev_paused {
        hosted.request_window_focus();
    }
    if let Some(output) = options.proof_window {
        hosted.proof_input(output.clone());
        thrum_app::run_with_extent_capture(
            config,
            thrum_app::WindowExtentCapture {
                output,
                window: thrum_app::ExtentWindow::Points([480, 270]),
                status: false,
                resize: None,
                scripted: true,
            },
            || Ok::<_, Error>(hosted),
        );
    } else if let Some(length) = options.full_screen {
        thrum_app::run_full_screen_check(config, length, || Ok::<_, Error>(hosted));
    } else {
        thrum_app::run_until_closed(config, || Ok::<_, Error>(hosted));
    }
    Ok(())
}

/// A run without a window that drew with shader edits did so with all of them.
fn ended<T>(
    ran: ControlFlow<std::result::Result<(), String>, T>,
) -> ControlFlow<std::result::Result<(), String>, T> {
    match ran {
        ControlFlow::Break(Ok(())) => {
            ControlFlow::Break(costs::edited().map(drop).map_err(|error| error.to_string()))
        }
        ran => ran,
    }
}

/// Run the game without a window when the launch asks for an offscreen run, or hand it back.
fn offscreen(
    #[cfg_attr(
        not(feature = "sound"),
        expect(unused_mut, reason = "nothing is heard")
    )]
    mut hosted: Hosted,
    options: &mut LaunchOptions,
) -> ControlFlow<std::result::Result<(), String>, Hosted> {
    #[cfg(feature = "dev")]
    if options.dev_offscreen {
        return ControlFlow::Break(
            dev_session::run(hosted, options.offscreen_extent(), options.shot_density)
                .map_err(|error| error.to_string()),
        );
    }
    if let Some(costs) = options.costs.take() {
        let extent = options.shot_size.unwrap_or([1920, 1080]);
        return ControlFlow::Break(
            match costs {
                Costs::Record(output) => costs::record(hosted, &output, extent),
                Costs::TakeTurns => costs::take_turns(hosted),
            }
            .map_err(|error| error.to_string()),
        );
    }
    #[cfg(feature = "sound")]
    let listen = options.listen.take();
    #[cfg(feature = "sound")]
    if listen.is_some()
        && let Err(error) = hosted.keep_heard(options.listen_only.as_deref())
    {
        return ControlFlow::Break(Err(error));
    }
    #[cfg(not(feature = "sound"))]
    let listen = None::<std::path::PathBuf>;
    if let Some(output) = options.capture.take() {
        return ControlFlow::Break(
            capture::record(
                hosted,
                capture::Film {
                    keep: capture::Keep::Film(&output),
                    realtime: options.realtime,
                    plan: options.capture_plan.as_deref(),
                    replays: options.replay.is_some(),
                    extent: options.shot_size.unwrap_or([640, 360]),
                    density: options.shot_density,
                    listen: listen.as_deref(),
                },
            )
            .map_err(|error| error.to_string()),
        );
    }
    if let (Some(output), Some(plan)) = (&options.shot, &options.capture_plan) {
        return ControlFlow::Break(
            capture::record(
                hosted,
                capture::Film {
                    keep: capture::Keep::Last(output),
                    realtime: false,
                    plan: Some(plan),
                    replays: options.replay.is_some(),
                    extent: options.shot_size.unwrap_or([960, 540]),
                    density: options.shot_density,
                    listen: listen.as_deref(),
                },
            )
            .map_err(|error| error.to_string()),
        );
    }
    #[cfg(feature = "sound")]
    if let (Some(file), None) = (&listen, &options.shot) {
        let (plan, replays) = (options.capture_plan.as_deref(), options.replay.is_some());
        let extent = options.shot_size.unwrap_or([960, 540]);
        return ControlFlow::Break(
            capture::hear(hosted, file, plan, replays, extent).map_err(|error| error.to_string()),
        );
    }
    if let Some(output) = options.shot.take() {
        return ControlFlow::Break(
            shot(
                hosted,
                &output,
                options.shot_witness.as_deref(),
                options.shot_size.unwrap_or([960, 540]),
                options.shot_density,
            )
            .map_err(|error| error.to_string()),
        );
    }
    ControlFlow::Continue(hosted)
}

#[cfg(feature = "multiplayer")]
fn start_match(game: Game, local: bool) -> Result<crate::TestGame> {
    game.start_live_match(local, local)
}

#[cfg(not(feature = "multiplayer"))]
fn start_match(game: Game, _: bool) -> Result<crate::TestGame> {
    game.test()
}

#[cfg(feature = "multiplayer")]
enum TableMode {
    Listen(std::net::SocketAddr),
    Join(super::super::multiplayer::live::MatchTicket),
}

/// What an offscreen run that times the picture does.
enum Costs {
    /// Record each part of every picture to this file.
    Record(std::path::PathBuf),
    /// Draw in turns with another build ([`costs::take_turns`]).
    TakeTurns,
}

#[derive(Default)]
struct LaunchOptions {
    #[cfg(feature = "multiplayer")]
    table: Option<TableMode>,
    /// Where to write what a player would hear.
    #[cfg(feature = "sound")]
    listen: Option<std::path::PathBuf>,
    #[cfg(feature = "sound")]
    listen_only: Option<String>,
    slots: Option<std::path::PathBuf>,
    #[cfg(feature = "dev")]
    dev_link: Option<std::net::SocketAddr>,
    #[cfg(feature = "dev")]
    check_candidate: Option<serde_json::Value>,
    #[cfg(feature = "dev")]
    dev_paused: bool,
    #[cfg(feature = "dev")]
    dev_offscreen: bool,
    #[cfg(feature = "dev")]
    keep: Option<std::path::PathBuf>,
    /// A recording to play as a turn of this game, whatever its rules are.
    #[cfg(feature = "dev")]
    turn: Option<std::path::PathBuf>,
    #[cfg(feature = "ui")]
    interface_script: Option<std::path::PathBuf>,
    proof_window: Option<std::path::PathBuf>,
    entry_input: Option<std::path::PathBuf>,
    entry_output: Option<std::path::PathBuf>,
    scene: Option<String>,
    record: Option<std::path::PathBuf>,
    #[cfg(feature = "dev")]
    trace_content: Option<std::path::PathBuf>,
    replay: Option<std::path::PathBuf>,
    replay_start: Option<u64>,
    shot: Option<std::path::PathBuf>,
    shot_witness: Option<std::path::PathBuf>,
    shot_size: Option<[u32; 2]>,
    shot_density: Option<f64>,
    capture: Option<std::path::PathBuf>,
    capture_plan: Option<std::path::PathBuf>,
    costs: Option<Costs>,
    /// Edits of the engine's shaders to draw with, for a trial.
    #[cfg(feature = "dev")]
    shader_edits: Option<std::path::PathBuf>,
    window_witness: Option<(std::path::PathBuf, bool)>,
    /// Hold the whole screen for this long and report every late picture.
    full_screen: Option<Duration>,
    realtime: bool,
    pad: pad::PadProof,
    /// Whether the Mac's speakers play the mix. Without a word, only a window's game is heard.
    #[cfg(feature = "sound")]
    sound: Option<bool>,
    #[cfg(feature = "sound")]
    sound_tap: Option<std::path::PathBuf>,
    #[cfg(feature = "sound")]
    sound_tap_seconds: Option<usize>,
}

impl LaunchOptions {
    /// Where the game keeps saves, settings and controls. Only a window is the player's own game. A
    /// picture, a capture, an agent's run and a play that is shown again leave the player's alone,
    /// and keep nothing unless they are given a folder.
    fn saves_of(&self, package: &str) -> Option<std::path::PathBuf> {
        self.slots.clone().or_else(|| {
            let own = !self.is_offscreen() && self.replay.is_none();
            let home = std::env::home_dir().filter(|_| own)?;
            Some(home.join("Library/Application Support/Thrum").join(package))
        })
    }

    /// Draw with the edits of the engine's shaders that the maker asked for, from the first picture on.
    #[cfg(feature = "dev")]
    fn try_shader_edits(&self) -> Result {
        let Some(file) = &self.shader_edits else {
            return Ok(());
        };
        std::fs::read_to_string(file)
            .map_err(|why| why.to_string())
            .and_then(|edits| {
                thrum_render::live_shaders::try_edits(&edits).map_err(|why| why.to_string())
            })
            .map_err(|why| Error::invalid("shader edits", why))
    }

    /// Whether this run starts from a recording.
    fn has_recording(&self) -> bool {
        #[cfg(feature = "dev")]
        if self.turn.is_some() {
            return true;
        }
        self.replay.is_some()
    }

    #[cfg(feature = "dev")]
    fn offscreen_extent(&self) -> [u32; 2] {
        self.shot_size.unwrap_or([960, 540])
    }

    /// Whether this run draws for a file or an agent, with no window for a player.
    fn is_offscreen(&self) -> bool {
        #[cfg(feature = "dev")]
        if self.dev_offscreen {
            return true;
        }
        #[cfg(feature = "sound")]
        if self.listen.is_some() {
            return true;
        }
        self.costs.is_some() || self.capture.is_some() || self.shot.is_some()
    }

    /// Read what the program was started with, before it opens anything. One that was asked what it
    /// takes, or given what it doesn't, says so and ends here.
    fn read() -> Result<Self> {
        let program = std::env::current_exe().ok();
        let program = program.as_deref().and_then(Path::file_name);
        let program = program.map_or("this game".into(), |name| name.to_string_lossy());
        let given = std::env::args_os().skip(1);
        let given = arguments::read(&program, ARGUMENTS, &[TOOL], given)
            .unwrap_or_else(|stop| arguments::end(&program, &left_out(stop)));
        Self::of(given)
    }

    fn of(given: Vec<Given>) -> Result<Self> {
        let mut options = Self::default();
        for (flag, value) in given {
            let shown = value.to_string_lossy().into_owned();
            options
                .take(flag, value)
                .map_err(|refused| wrong_value(flag, &shown, &refused))?;
        }
        Ok(options)
    }

    /// Keep what the program is at where the tool says. One that plays also keeps its run there, and
    /// tells the tool what the game says.
    #[cfg(feature = "dev")]
    fn keep(&self) {
        let Some(folder) = &self.keep else {
            return;
        };
        crate::fault::beat(&folder.join(thrum_link::pulse::FILE));
        if self.check_candidate.is_none() {
            super::super::recording::kept::keep_in(folder);
        }
    }

    /// Read one argument that the program was started with.
    fn take(&mut self, flag: &str, value: std::ffi::OsString) -> Result {
        let options = self;
        match flag {
            #[cfg(feature = "multiplayer")]
            "--thrum-host" => {
                let address =
                    value
                        .to_string_lossy()
                        .parse()
                        .map_err(|why: std::net::AddrParseError| {
                            Error::invalid("match bind address", why.to_string())
                        })?;
                options.table = Some(TableMode::Listen(address));
            }
            #[cfg(feature = "multiplayer")]
            "--thrum-join" => {
                options.table = Some(TableMode::Join(
                    super::super::multiplayer::live::MatchTicket::read(&value.to_string_lossy())?,
                ));
            }
            "--thrum-slot-directory" => options.slots = Some(value.into()),
            #[cfg(feature = "ui")]
            "--thrum-window-interface-proof" => options.interface_script = Some(value.into()),
            "--thrum-proof-window" => options.proof_window = Some(value.into()),
            #[cfg(feature = "dev")]
            "--thrum-check-candidate" => {
                options.check_candidate = Some(
                    serde_json::from_str(&value.to_string_lossy())
                        .map_err(|why| Error::invalid("rules receipt", why.to_string()))?,
                );
            }
            #[cfg(feature = "dev")]
            "--thrum-dev-session" => {
                options.dev_paused = true;
                options.dev_offscreen = value == "offscreen";
            }
            #[cfg(feature = "dev")]
            "--thrum-dev-link" => {
                let address = value.to_string_lossy().parse().map_err(
                    |error: std::net::AddrParseError| Error::invalid("dev link", error.to_string()),
                )?;
                options.dev_link = Some(address);
            }
            #[cfg(feature = "dev")]
            "--thrum-keep" => options.keep = Some(value.into()),
            "--thrum-record" => options.record = Some(value.into()),
            #[cfg(feature = "dev")]
            "--thrum-trace-content" => options.trace_content = Some(value.into()),
            "--thrum-replay" => options.replay = Some(value.into()),
            #[cfg(feature = "dev")]
            "--thrum-turn" => options.turn = Some(value.into()),
            "--thrum-replay-start" => {
                options.replay_start = Some(value.to_string_lossy().parse().map_err(
                    |why: std::num::ParseIntError| Error::invalid("replay start", why.to_string()),
                )?);
            }
            "--thrum-entry-in" => options.entry_input = Some(value.into()),
            "--thrum-entry-out" => options.entry_output = Some(value.into()),
            "--thrum-fixed" => options.capture = Some(value.into()),
            "--thrum-realtime" => {
                options.capture = Some(value.into());
                options.realtime = true;
            }
            "--thrum-capture-plan" => options.capture_plan = Some(value.into()),
            "--thrum-costs" => options.costs = Some(Costs::Record(value.into())),
            "--thrum-paired" => options.costs = Some(Costs::TakeTurns),
            #[cfg(feature = "dev")]
            "--thrum-shader-edits" => options.shader_edits = Some(value.into()),
            "--thrum-pad-script" => options.pad.script = Some(value.into()),
            "--thrum-pad-trace" => options.pad.trace = Some(value.into()),
            #[cfg(feature = "sound")]
            "--thrum-listen" => options.listen = Some(value.into()),
            #[cfg(feature = "sound")]
            "--thrum-listen-only" => {
                options.listen_only = Some(value.to_string_lossy().into_owned());
            }
            #[cfg(feature = "sound")]
            "--thrum-sound" => {
                options.sound = Some(match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err(Error::invalid("sound", "expected on or off")),
                });
            }
            #[cfg(feature = "sound")]
            "--thrum-sound-tap" => options.sound_tap = Some(value.into()),
            #[cfg(feature = "sound")]
            "--thrum-sound-tap-seconds" => {
                options.sound_tap_seconds = Some(value.to_string_lossy().parse().map_err(
                    |why: std::num::ParseIntError| {
                        Error::invalid("sound tap seconds", why.to_string())
                    },
                )?);
            }
            "--thrum-window-witness" | "--thrum-window-pointer-proof" => {
                options.window_witness =
                    Some((value.into(), flag == "--thrum-window-pointer-proof"));
            }
            "--thrum-full-screen" => {
                let seconds = value
                    .to_string_lossy()
                    .parse()
                    .ok()
                    .filter(|seconds| (1..=600).contains(seconds))
                    .ok_or_else(|| {
                        Error::invalid("full screen", "expected a number of seconds up to 600")
                    })?;
                options.full_screen = Some(Duration::from_secs(seconds));
            }
            "--thrum-shot" => options.shot = Some(value.into()),
            "--thrum-shot-witness" => options.shot_witness = Some(value.into()),
            "--thrum-shot-density" => {
                let density = value
                    .to_string_lossy()
                    .parse::<f64>()
                    .ok()
                    .filter(|density| density.is_finite() && *density > 0.0)
                    .ok_or_else(|| Error::invalid("shot density", "expected a positive number"))?;
                options.shot_density = Some(density);
            }
            "--thrum-shot-size" => {
                let value = value.to_string_lossy();
                let invalid = || Error::invalid("shot size", "expected WIDTHxHEIGHT");
                let (width, height) = value.split_once('x').ok_or_else(invalid)?;
                options.shot_size = Some([
                    width.parse().map_err(|_| invalid())?,
                    height.parse().map_err(|_| invalid())?,
                ]);
            }
            "--thrum-scene" => {
                options.scene = Some(
                    value
                        .into_string()
                        .map_err(|_| Error::invalid("scene", "expected UTF-8 RON"))?,
                );
            }
            "--thrum-log" => crate::logging::listen(&value.to_string_lossy())?,
            _ => return Err(Error::invalid(flag, "this build has no such launch option")),
        }
        Ok(())
    }
}

/// Pictures in which smooth edges, bounced light and the eye settle after a cut.
const SETTLED: u64 = 32;

/// Lay the interface out as a window on a display of this density does.
#[cfg_attr(
    not(feature = "ui"),
    expect(
        unused_variables,
        clippy::unnecessary_wraps,
        reason = "a game without an interface looks the same at any density"
    )
)]
fn at_density(
    offscreen: &mut Offscreen<Hosted>,
    extent: [u32; 2],
    density: Option<f64>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "ui")]
    if let Some(density) = density {
        offscreen.interface_output(thrum_app::OutputMetrics {
            extent,
            density,
            insets: [0.0; 4],
        })?;
    }
    Ok(())
}

fn shot(
    game: Hosted,
    file: &Path,
    witness: Option<&Path>,
    extent: [u32; 2],
    density: Option<f64>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&game))?;
    let target = u64::from(game.rate()) * 3 / 4;
    let mut offscreen = Offscreen::new(game.still(), &device, &capabilities, &queue, extent)?;
    at_density(&mut offscreen, extent, density)?;
    // The camera takes its place for the shot. A 3D picture builds up over the frames after a cut.
    let snap = if offscreen.host().world().is_3d() {
        45 - SETTLED
    } else {
        45
    };
    settle(&mut offscreen, Duration::ZERO)?;
    for picture in 0..45_u64 {
        if picture == snap {
            offscreen.host().world().snap_camera();
        }
        let now = Duration::from_nanos((picture * 1_000_000_000).div_ceil(60));
        offscreen.step_at(now)?;
        wait_frames(&mut offscreen)?;
        settle(&mut offscreen, now)?;
    }
    // One picture, whose size is whatever was asked for.
    offscreen.enable_capture_with_limits(
        1,
        thrum_render::runtime::CaptureLimits {
            staging_slots: 1,
            cpu_buffers: 1,
            ..thrum_render::runtime::CaptureLimits::default()
        },
    )?;
    if snap == 45 {
        offscreen.host().world().snap_camera();
    }
    let report = offscreen.step_at(Duration::from_millis(750))?;
    if !report.submitted || (report.tick != target && !offscreen.host().world().paused()) {
        return Err(format!("shot was not submitted at tick {target}: {report:?}").into());
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        offscreen.completed()?;
        if let Some(image) = offscreen.image()? {
            if image.sample.tick != report.tick {
                return Err("the captured image came from another submission".into());
            }
            costs::edited()?;
            let mut png = std::io::Cursor::new(Vec::new());
            image::write_buffer_with_format(
                &mut png,
                &image.rgba,
                image.extent[0],
                image.extent[1],
                image::ColorType::Rgba8,
                image::ImageFormat::Png,
            )?;
            write_picture(file, png.get_ref())?;
            if let Some(witness) = witness {
                let passes = offscreen.scene_pass_names()?;
                let digest = thrum_asset::ContentHash::of(&image.rgba);
                let row = serde_json::json!({
                    "tick": image.sample.tick,
                    "alpha": image.sample.presentation_alpha,
                    "submission": image.sample.submission_order,
                    "source": format!("{:?}", image.pixel_source),
                    "rgba_content_hash": digest.to_string(),
                    "extent": image.extent,
                    "passes": passes,
                    "device": capabilities.adapter().name,
                    "world": offscreen.host().world().witness(),
                });
                std::fs::write(witness, serde_json::to_vec_pretty(&row)?)?;
                std::fs::write(witness.with_extension("rgba"), &image.rgba)?;
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err("the sampled frame did not produce submitted pixels".into())
}

/// Write a shot's picture at its path, read from the folder the game runs in, making the folders
/// it needs. A path that cannot be written is named whole, with the system's reason.
fn write_picture(file: &Path, png: &[u8]) -> std::result::Result<(), String> {
    let file = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let refused =
        |error: std::io::Error| format!("thrum shot could not write {}: {error}", file.display());
    // The write's own error names what is wrong with the path, such as a file where a folder
    // should be, so a folder that cannot be made is left for it to report.
    if let Some(folder) = file.parent() {
        let _made = std::fs::create_dir_all(folder);
    }
    std::fs::write(&file, png).map_err(refused)
}

/// Draw the same moment again until what it should show has loaded.
pub(super) fn settle(
    offscreen: &mut Offscreen<Hosted>,
    now: Duration,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    while offscreen.host().world().waits() {
        offscreen.step_at(now)?;
        wait_frames(offscreen)?;
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

pub(super) fn wait_frames<G: thrum_app::Game>(
    offscreen: &mut Offscreen<G>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    while offscreen.pending_frames() != 0 {
        offscreen.completed()?;
        if started.elapsed() > Duration::from_secs(10) {
            return Err("the frame's GPU slot did not retire".into());
        }
        if offscreen.pending_frames() != 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use thrum_app::arguments::{self, Stop};

    use super::{ARGUMENTS, LaunchOptions, left_out};

    #[test]
    fn a_game_reads_every_argument_that_its_help_lists() {
        for argument in ARGUMENTS {
            let value = match argument.name {
                "--thrum-shot-size" => "64x36",
                "--thrum-shot-density"
                | "--thrum-replay-start"
                | "--thrum-full-screen"
                | "--thrum-sound-tap-seconds" => "2",
                "--thrum-log" => "warn",
                "--thrum-sound" => "on",
                "--thrum-host" | "--thrum-dev-link" => "127.0.0.1:0",
                "--thrum-check-candidate" => "{}",
                // A ticket is read whole, so this one is refused as a ticket.
                "--thrum-join" => "not-a-ticket",
                _ => "somewhere",
            };
            let read = LaunchOptions::of(vec![(argument.name, value.into())]);
            let refused = read.err().map(|error| error.to_string());
            if argument.name == "--thrum-join" {
                assert!(!refused.expect("a wrong ticket").contains("no such launch"));
            } else {
                assert_eq!(refused, None, "{}", argument.name);
            }
        }
    }

    #[test]
    fn the_help_lists_every_argument_that_a_game_reads() {
        let read = include_str!("mac.rs")
            .lines()
            .take_while(|line| *line != "mod tests {")
            .filter_map(|line| line.trim_start().strip_prefix("\"--thrum-"))
            .filter_map(|rest| rest.split('"').next());
        let parts: String = include_str!("mac/launch_arguments.rs").into();
        let missing: Vec<_> = read
            .filter(|name| !parts.contains(&format!("\"--thrum-{name}\"")))
            .collect();
        assert!(
            missing.is_empty(),
            "refused before they are read: {missing:?}"
        );
    }

    #[test]
    fn a_wrong_value_is_refused_in_words_with_what_would_be_right() {
        for (name, value, right) in [
            ("--thrum-shot-size", "12", "<width>x<height>"),
            ("--thrum-replay-start", "soon", "<tick>"),
            ("--thrum-shot-density", "-1", "a positive number"),
        ] {
            let refused = LaunchOptions::of(vec![(name, value.into())]);
            // As Rust prints what `main` returns.
            let text = format!("{:?}", refused.err().expect(name));
            assert!(
                text.starts_with(&format!("T0401: {name} {value}: ")),
                "{text}"
            );
            assert!(text.contains(right), "{text}");
            assert!(!text.contains("Refused("), "{text}");
        }
    }

    #[test]
    fn an_argument_that_this_build_left_out_names_the_feature_it_needs() {
        let refused = |name: &str| {
            let read = arguments::read("yard", ARGUMENTS, &[], [name.into(), "x".into()]);
            read.err().map(|stop| left_out(stop).to_string())
        };
        assert!(!refused("--thrum-hots").unwrap().contains("feature"));
        for (name, feature, has) in [
            ("--thrum-host", "multiplayer", cfg!(feature = "multiplayer")),
            ("--thrum-sound-tap", "sound", cfg!(feature = "sound")),
        ] {
            let said = refused(name);
            assert_eq!(said.is_none(), has, "{said:?}");
            if let Some(said) = said {
                assert!(
                    said.contains(&format!("without its {feature} feature")),
                    "{said}"
                );
            }
        }
        let help = Stop::Help("text".into());
        assert_eq!(left_out(help), Stop::Help("text".into()));
    }
}
