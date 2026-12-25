//! Live review capture of a sky scene, for a creator's saves on a machine with no visible window:
//! the same host, contribution, file watch and reload body as the window, rendered offscreen.
//! After each settled save is applied and drawn it writes the next numbered PNG and one report
//! line, so a script can check each save's outcome. A newly drawn content generation, or one the
//! loader refused while the previous one keeps drawing, writes a `content` line of its own when
//! no save is being reported. It exercises the shared reload path, not the window's event path,
//! and makes no presentation or timing claim.

use std::{
    ffi::OsStr,
    fmt::Write as _,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::{ContentStatus, SkyGame, capture};
use crate::{
    Config, Game,
    file_watch::{self, FileWatch, Kinds, Reload},
    game::apply_params_file,
};

/// With `THRUM_CAPTURE_PNG`, the seconds to keep watching and capturing.
pub(super) const LIVE_VARIABLE: &str = "THRUM_CAPTURE_LIVE";
/// Interval between idle frames, which advance the contribution's uploads.
const IDLE_FRAME: Duration = Duration::from_millis(20);

#[expect(
    clippy::print_stderr,
    reason = "capture failures are explained to the person who asked for them"
)]
pub(super) fn run(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, super::SkyBuildError>,
    path: &Path,
    seconds: &OsStr,
) {
    if let Err(error) = live(config, game, path, seconds) {
        eprintln!(
            "{}: live capture to {}: {error}",
            config.name,
            path.display()
        );
        std::process::exit(1);
    }
}

fn live(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, super::SkyBuildError>,
    path: &Path,
    seconds: &OsStr,
) -> Result<(), String> {
    let seconds: f64 = seconds
        .to_str()
        .and_then(|value| value.parse().ok())
        .filter(|seconds: &f64| seconds.is_finite() && *seconds > 0.0 && *seconds <= 3600.0)
        .ok_or_else(|| format!("{LIVE_VARIABLE} must be a number of seconds up to 3600"))?;
    #[cfg(live_shaders)]
    crate::engine_shaders::read();
    let mut game = game().map_err(|error| error.to_string())?;
    let settle = capture::settle_frames(&mut game)?;
    let (device, queue, capabilities) = pollster::block_on(capture::headless_device_for(&game))
        .map_err(|error| error.to_string())?;
    let extent = config.window_size;
    let params = std::env::var_os("THRUM_PARAMS").map(PathBuf::from);
    let still = capture::Still::new(&device, extent, settle);
    let mut live = Live {
        name: config.name,
        game,
        host: None,
        params: params.clone(),
        extent,
        path: path.to_owned(),
        index: 0,
        still,
        outcome: String::new(),
        awaiting: false,
        drawn: None,
        #[cfg(live_shaders)]
        frames: 0,
    };
    // Watch before the files are first read, so that no save falls between the two.
    let files = params.into_iter().map(|path| (path, Kinds::PARAMS)).chain(
        live.game
            .reload_files()
            .into_iter()
            .map(|path| (path, Kinds::GAME)),
    );
    #[cfg(live_shaders)]
    let files = files.chain(crate::engine_shaders::files(&live.game.reload_files()));
    let watch = FileWatch::start(files.collect(), file_watch::TICK, Box::new(|_| {}))
        .map_err(|error| format!("cannot watch files: {error}"))?
        .ok_or("nothing to watch: set THRUM_PARAMS or THRUM_MATERIAL")?;
    // The window applies the file and reloads the game once it is up; so does this.
    live.reload_params(false)?;
    let config = live.still.frame_config();
    let mut host = pollster::block_on(live.game.build_host(&capabilities, &queue, config))
        .map_err(|error| error.to_string())?;
    live.still.wait_drawn(&mut live.game, &mut host)?;
    live.host = Some(host);
    live.reload_game();
    live.settle()?;
    live.write("start")?;
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    while Instant::now() < end {
        let kinds = watch.take();
        if kinds.is_empty() {
            live.draw()?;
            if !live.outcome.is_empty() {
                live.write("content")?;
            }
            std::thread::sleep(IDLE_FRAME);
            continue;
        }
        #[cfg(live_shaders)]
        if kinds.shaders() {
            live.reload_shaders()?;
        }
        file_watch::deliver(&mut live, kinds, true)?;
        live.settle()?;
        let label = match (kinds.params(), kinds.game()) {
            (true, true) => "params+game",
            (true, false) => "params",
            #[cfg(live_shaders)]
            _ if kinds.shaders() => "shaders",
            _ => "game",
        };
        live.write(label)?;
    }
    drop(watch);
    drop(live.host.take());
    drop(device);
    Ok(())
}

struct Live {
    name: &'static str,
    game: SkyGame,
    host: Option<capture::Host>,
    params: Option<PathBuf>,
    extent: [u32; 2],
    path: PathBuf,
    index: usize,
    /// How frames are drawn, and how many settle before each PNG.
    still: capture::Still,
    /// What the reloads since the last PNG reported.
    outcome: String,
    /// A game reload started and has not reported yet.
    awaiting: bool,
    /// The content generation last reported drawn.
    drawn: Option<u64>,
    /// Frames drawn since the graphics device was made.
    #[cfg(live_shaders)]
    frames: u64,
}

impl Live {
    /// Compile the saved engine shaders. The next frame shows them.
    #[cfg(live_shaders)]
    fn reload_shaders(&mut self) -> Result<(), String> {
        while self.frames < thrum_render::live_shaders::FRAMES_BEFORE_RELOAD {
            self.draw()?;
        }
        let host = self.host.as_mut().ok_or("no host")?;
        let _ = write!(
            self.outcome,
            "; engine: {}",
            crate::engine_shaders::reload(self.name)
        );
        let remade = crate::engine_shaders::remake(
            host,
            Game::hardware_requests(&self.game),
            self.still.frame_config().surface,
        )
        .map_err(|error| error.to_string())?;
        if let Some(opened) = remade {
            // Held frames are drawn into a texture of the device that is now gone.
            self.still = capture::Still::new(&opened.device, self.extent, self.still.settle());
            let whole = Game::replay(&self.game);
            SkyGame::apply(host, whole).map_err(|error| error.to_string())?;
            self.still.wait_drawn(&mut self.game, host)?;
            self.frames = 0;
        }
        Ok(())
    }

    /// The settled picture.
    fn picture(&mut self) -> Result<Vec<u8>, String> {
        let host = self.host.as_mut().ok_or("no host")?;
        let pixels = self.still.picture(&self.game, host)?;
        self.observe();
        Ok(pixels)
    }

    /// Draw one frame without reading it back: a frame boundary at which uploads and a prepared
    /// material install.
    fn draw(&mut self) -> Result<(), String> {
        self.still.draw(self.host.as_mut().ok_or("no host")?)?;
        self.observe();
        Ok(())
    }

    /// Note content generations drawn or kept since the last frame, and completed frames'
    /// ambient occlusion.
    fn observe(&mut self) {
        #[cfg(live_shaders)]
        {
            self.frames += 1;
        }
        if let Some(host) = self.host.as_mut() {
            drop(self.game.drain_completed(host));
        }
        // The first draw is the baseline; later generations and refusals are reported.
        if let Some(ContentStatus::Drawn(generation)) = self.game.poll_status()
            && self.drawn != Some(generation)
        {
            if self.drawn.is_some() {
                let _ = write!(self.outcome, "; content: drawn {generation}");
            }
            self.drawn = Some(generation);
        }
        for (generation, error) in self.game.poll_kept() {
            let _ = write!(self.outcome, "; content: kept {generation} ({error})");
        }
    }

    /// Render until a started game reload reports, then once more so its result is drawn.
    fn settle(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.awaiting {
            self.draw()?;
            if let Some((_, report)) = self.game.reload.as_mut() {
                for line in report() {
                    let _ = match line {
                        Ok(line) => write!(self.outcome, "; game: {line}"),
                        Err(line) => write!(self.outcome, "; game: kept the last good ({line})"),
                    };
                    self.awaiting = false;
                }
            }
            if self.awaiting && Instant::now() >= deadline {
                return Err("the game's reload did not report within 30 s".to_owned());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }

    /// Write the next numbered PNG and its report line.
    #[expect(
        clippy::print_stdout,
        reason = "each line reports one capture to the script driving the saves"
    )]
    fn write(&mut self, label: &str) -> Result<(), String> {
        let pixels = self.picture()?;
        let stem = self
            .path
            .file_stem()
            .ok_or("the capture path has no file name")?
            .to_string_lossy()
            .into_owned();
        let numbered = self
            .path
            .with_file_name(format!("{stem}-{}.png", self.index));
        capture::write_png(&numbered, self.extent, &pixels)?;
        println!(
            "live {} {label}: {}; {}{}",
            self.index,
            numbered.display(),
            capture::settled_frames(self.still.settle()),
            self.outcome
        );
        self.outcome.clear();
        self.index += 1;
        Ok(())
    }
}

impl Reload for Live {
    fn stopped(&self) -> bool {
        false
    }

    /// The window's apply: a refused entry is reported and keeps its value while the others
    /// apply; an unreadable or malformed file changes nothing.
    #[expect(
        clippy::print_stderr,
        reason = "parameter diagnostics are for the person editing the file"
    )]
    fn reload_params(&mut self, saved: bool) -> Result<(), String> {
        let Some(path) = self.params.as_deref() else {
            return Ok(());
        };
        let tag = if saved { " (saved)" } else { "" };
        match apply_params_file(path, &mut self.game.controls) {
            Ok(report) => {
                eprintln!("{}: {}{tag}: {report}", self.name, path.display());
                for problem in &report.problems {
                    eprintln!("  {problem}");
                }
                let _ = write!(self.outcome, "; params: {report}");
                let (edits, _) = self.game.take_edits();
                if let Some(host) = self.host.as_mut() {
                    SkyGame::apply(host, edits).map_err(|error| error.to_string())?;
                }
            }
            Err(error) => {
                eprintln!(
                    "{}: {}{tag}: {error}; controls keep their values",
                    self.name,
                    path.display()
                );
                let _ = write!(self.outcome, "; params: kept ({error})");
            }
        }
        Ok(())
    }

    fn reload_game(&mut self) {
        if let Some((reload, _)) = self.game.reload.as_mut() {
            match reload() {
                Ok(()) => self.awaiting = true,
                Err(error) => {
                    let _ = write!(self.outcome, "; game: kept ({error})");
                }
            }
        }
    }

    fn redraw(&self) {}
}
