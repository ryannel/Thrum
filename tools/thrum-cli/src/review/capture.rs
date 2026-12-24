//! Play a turn's recording on the clock and keep every frame the engine submits.
//!
//! The Mac's tap writes a folder of PNGs with a record of each submission. A page's tap is polled
//! by a script, driven in a browser of the tool's own. Times are when the engine submitted a
//! frame. Neither says when a display showed it.

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use thrum_review::{CameraDescriptor, CaptureRef, FrameInput, Sequence};

use super::{chrome::Chrome, replay::send_and_wait};
use crate::{
    ProcessEnvironment, Result,
    args::{GameCommand, Mode, Page},
    launch, prepared_game,
};

const PAGE_SCRIPT: &str = include_str!("../../support/review_capture.js");
/// How long past its own length a capture may take to start, drain and write its pictures.
const GRACE: Duration = Duration::from_secs(90);

/// Where a recording keeps its working files, removed when it ends.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new(game: &Path) -> Result<Self> {
        let folder = std::path::absolute(game)?
            .join("target")
            .join(format!(".take-{}", std::process::id()));
        fs::create_dir_all(folder.join("slots"))?;
        Ok(Self(folder))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// An empty save folder for the games this recording starts.
    pub(crate) fn slots(&self) -> PathBuf {
        self.0.join("slots")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

/// Where a capture stops: at whichever comes first.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) frames: u32,
    pub(crate) duration_ms: u32,
    /// Frames asked for a second.
    pub(crate) rate: u32,
}

impl Limits {
    /// The rate at which Chrome asks a page for frames, and a Mac capture's own unless one is given.
    pub(crate) const RATE: u32 = 60;

    /// How long the capture should run, at the submissions a second that it asks for.
    fn expected_ms(self) -> u32 {
        self.duration_ms
            .min((self.frames * 1000).div_ceil(self.rate))
    }

    /// Ticks to record so that the turn outlasts the capture, even on a machine that runs late.
    pub(crate) fn ticks(self, tick_hz: u32) -> u64 {
        let needed = (u64::from(self.expected_ms()) * u64::from(tick_hz)).div_ceil(1000);
        needed + needed / 2 + u64::from(tick_hz / 2) + 1
    }
}

/// One capture to make.
pub(crate) struct Run<'a> {
    pub(crate) game: &'a Path,
    pub(crate) environment: &'a ProcessEnvironment,
    pub(crate) folder: &'a Folder,
    /// The turn, rooted at its own start state.
    pub(crate) recording: &'a Path,
    pub(crate) extent: [u32; 2],
    pub(crate) start_tick: u64,
    /// The recording's last tick.
    pub(crate) end_tick: u64,
    /// The camera the turn starts with. A scene that has none is never given one.
    pub(crate) camera: Option<CameraDescriptor>,
    pub(crate) limits: Limits,
    /// Settings the turn's start state doesn't hold, because they belong to a screen.
    pub(crate) local_settings: Vec<(String, Value)>,
    /// How the same game, started the same way, named its submissions.
    pub(crate) like: CaptureRef,
}

pub(crate) struct Captured {
    pub(crate) frames: Vec<FrameInput>,
    pub(crate) sequence: Sequence,
}

/// One submission as a tap reported it.
struct Shown {
    tick: u64,
    fraction: f64,
    submission: u64,
    timeline: u64,
    at_ms: f64,
    extent: [u32; 2],
    camera: Option<CameraDescriptor>,
    png: Vec<u8>,
}

impl Run<'_> {
    fn command(&self, mode: Mode) -> GameCommand {
        GameCommand {
            mode,
            web_debug_names: self.environment.web_debug_names,
            mcp: true,
            json: true,
            trace_size: Some(self.extent),
            replay: Some(self.recording.to_owned()),
            page: Page::Caller,
            ..GameCommand::default()
        }
    }

    fn launch(&self, command: &GameCommand) -> Result<launch::AgentGame> {
        prepared_game(
            self.game,
            command,
            None,
            self.environment,
            |cargo, path, _| launch::agent_game(cargo, command, path),
        )
    }

    /// Capture on the Mac's Metal device with no window.
    pub(crate) fn mac(&self) -> Result<Captured> {
        let output = self.folder.path().join("frames");
        let plan = self.folder.path().join("plan.json");
        // The tap offers this many submissions, evenly at the rate.
        let rate = self.limits.rate;
        let chances = (self.limits.expected_ms() * rate).div_ceil(1000);
        fs::write(&plan, json!({"rate": rate, "frames": chances}).to_string())?;
        let mut command = self.command(Mode::Offscreen);
        let [width, height] = self.extent;
        for (flag, value) in [
            ("--thrum-replay", self.recording.display().to_string()),
            ("--thrum-realtime", output.display().to_string()),
            ("--thrum-capture-plan", plan.display().to_string()),
            ("--thrum-shot-size", format!("{width}x{height}")),
            (
                "--thrum-slot-directory",
                self.folder.slots().display().to_string(),
            ),
        ] {
            command.game_args.extend([flag.to_owned(), value]);
        }
        let mut game = self.launch(&command)?;
        let started = Instant::now();
        let status = loop {
            if let Some(status) = game.exited()? {
                break status;
            }
            if started.elapsed() > GRACE + Duration::from_millis(self.limits.duration_ms.into()) {
                return Err("the game did not finish its realtime capture".into());
            }
            thread::sleep(Duration::from_millis(20));
        };
        if !status.success() {
            return Err(format!("the realtime capture ended with {status}").into());
        }
        let record: Value = serde_json::from_slice(&fs::read(output.join("frames.json"))?)?;
        let rows = |key: &str| record[key].as_array().cloned().unwrap_or_default();
        let (pictures, worlds) = (rows("pictures"), rows("world"));
        let mut shown = Vec::with_capacity(pictures.len());
        for (nth, picture) in pictures.iter().enumerate() {
            let file = picture["file"].as_str().ok_or("a picture has no file")?;
            let tick = whole(picture, "tick")?;
            shown.push(Shown {
                tick,
                fraction: real(picture, "alpha")?,
                submission: whole(picture, "submission")?,
                timeline: whole(picture, "timeline")?,
                at_ms: real(picture, "submitted_seconds")? * 1000.0,
                extent: self.extent,
                camera: if worlds.len() == pictures.len() {
                    self.camera(&worlds[nth])
                } else {
                    self.camera_at(&worlds, tick)
                },
                png: fs::read(output.join(file))?,
            });
        }
        self.captured(shown, chances)
    }

    /// Capture in Chrome, in a page whose frames the tool's own script asks for.
    pub(crate) fn chrome(&self) -> Result<Captured> {
        let mut game = self.launch(&self.command(Mode::Web))?;
        let address = game.page().ok_or("the game has no page")?.to_owned();
        let mut chrome = Chrome::open(&self.folder.path().join("chrome"), self.extent)?;
        // Hold the page's own frame loop, or the turn would start before the capture does.
        chrome.before_page("window.thrumManual = true;")?;
        chrome.visit(&format!("{address}/"))?;
        let deadline = Instant::now() + GRACE;
        loop {
            let ready = chrome.evaluate(
                "window.thrumError ? {error: String(window.thrumError)} : {ready: !!window.thrum}",
            )?;
            if let Some(error) = ready["error"].as_str() {
                return Err(format!("the game's page failed to start: {error}").into());
            }
            if ready["ready"] == true {
                break;
            }
            if Instant::now() > deadline {
                return Err("the game's page did not start".into());
            }
            thread::sleep(Duration::from_millis(25));
        }
        chrome.evaluate(PAGE_SCRIPT)?;
        let asked = json!({
            "frames": self.limits.frames,
            "durationMs": self.limits.duration_ms,
            "settings": self.local_settings,
        });
        let record = chrome.evaluate(&format!("window.thrumTake.capture({asked})"))?;
        let chances = u32::try_from(whole(&record, "chances")?)?;
        let pictures = record["pictures"]
            .as_array()
            .ok_or("the page returned no pictures")?;
        let mut shown = Vec::with_capacity(pictures.len());
        for (nth, picture) in pictures.iter().enumerate() {
            let png = chrome.evaluate(&format!("window.thrumTake.png({nth})"))?;
            let size = |axis: &str| -> Result<u32> { Ok(u32::try_from(whole(picture, axis)?)?) };
            shown.push(Shown {
                tick: whole(picture, "tick")?,
                fraction: real(picture, "alpha")?,
                submission: whole(picture, "submission")?,
                timeline: whole(&picture["world"], "timeline")?,
                at_ms: real(picture, "at")?,
                extent: [size("width")?, size("height")?],
                camera: self.camera(&picture["world"]),
                png: STANDARD.decode(png.as_str().ok_or("the page returned no PNG")?)?,
            });
        }
        // The page's own loop runs again now, so the game can say what it drew with.
        let status = send_and_wait(&mut game, &mut 0, json!({"request": "status"}))?;
        if status["result"]["adapter"]["fallback"] != false {
            return Err(format!(
                "the capture ran on a fallback adapter: {}",
                status["result"]["adapter"]
            )
            .into());
        }
        self.captured(shown, chances)
    }

    fn captured(&self, mut shown: Vec<Shown>, chances: u32) -> Result<Captured> {
        let first = shown
            .first()
            .ok_or("the realtime capture submitted nothing")?
            .at_ms;
        let taken = shown.len();
        shown.retain(|frame| frame.at_ms - first <= f64::from(self.limits.duration_ms));
        shown.truncate(usize::try_from(self.limits.frames)?);
        // Once the turn has run out, the world stands still on its last tick.
        let ran = shown.partition_point(|frame| frame.tick < self.end_tick);
        shown.truncate(ran + 1);
        // Chances after the frames that are kept are not gaps in them.
        let chances = usize::try_from(chances)?.saturating_sub(taken - shown.len());
        let span_ms = shown.last().map_or(0.0, |frame| frame.at_ms - first);
        let sequence = Sequence::Realtime {
            span_ms,
            submitted_frames: u32::try_from(shown.len())?,
            omitted: u32::try_from(chances.saturating_sub(shown.len()))?,
        };
        let frames = shown
            .into_iter()
            .map(|frame| {
                let offset = frame
                    .tick
                    .checked_sub(self.start_tick)
                    .ok_or("the capture drew a tick before the turn")?;
                Ok(FrameInput {
                    offset,
                    // The taps don't repeat the device or the epoch in their records. Each game
                    // opens its one tap as session 1.
                    capture: CaptureRef {
                        session: 1,
                        submission: frame.submission,
                        timeline: frame.timeline,
                        ..self.like.clone()
                    },
                    // A clock blends from the commit before. The start has none before it.
                    older_tick: if offset == 0 {
                        frame.tick
                    } else {
                        frame.tick - 1
                    },
                    newer_tick: frame.tick,
                    fraction: frame.fraction,
                    drawn_publication: None,
                    view: "main".to_owned(),
                    extent: frame.extent,
                    camera: frame.camera,
                    elapsed_ms: Some(frame.at_ms - first),
                    picture_png: Some(frame.png),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Captured { frames, sequence })
    }

    /// The camera of a tick's pictures, when some chances to submit were missed.
    ///
    /// The record has a world for each chance, and says which tick it drew but not which picture.
    /// A camera that moved while a tick was on screen leaves its pictures' cameras unknown.
    fn camera_at(&self, worlds: &[Value], tick: u64) -> Option<CameraDescriptor> {
        let mut cameras = worlds
            .iter()
            .filter(|world| world["commit_tick"] == tick)
            .map(|world| self.camera(world));
        let camera = cameras.next()??;
        cameras.all(|other| other == Some(camera)).then_some(camera)
    }

    /// The camera a world's witness says its picture showed.
    fn camera(&self, world: &Value) -> Option<CameraDescriptor> {
        if world["view3d"].is_object() {
            return camera(&world["view3d"]);
        }
        self.camera?;
        let view = |side: usize| world["view"][side].as_f64();
        let [left, bottom, right, top] = [view(0)?, view(1)?, view(2)?, view(3)?];
        Some(CameraDescriptor::Flat {
            centre: [f64::midpoint(left, right), f64::midpoint(bottom, top)],
            pixels_per_unit: f64::from(self.extent[1]) / (top - bottom),
        })
    }
}

/// A camera as the engine reports one: a 2D view's centre and scale, or where a 3D one stands and
/// looks.
pub(crate) fn camera(view: &Value) -> Option<CameraDescriptor> {
    let point = |key: &str| -> Option<[f64; 3]> {
        Some([
            view[key][0].as_f64()?,
            view[key][1].as_f64()?,
            view[key][2].as_f64()?,
        ])
    };
    if view["eye"].is_array() {
        return Some(CameraDescriptor::Solid {
            eye: point("eye")?,
            forward: point("forward")?,
            up: point("up")?,
            fov: view["fov"].as_f64()?,
        });
    }
    Some(CameraDescriptor::Flat {
        centre: [view["centre"][0].as_f64()?, view["centre"][1].as_f64()?],
        pixels_per_unit: view["pixels_per_unit"].as_f64()?,
    })
}

fn whole(row: &Value, key: &str) -> Result<u64> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a page's numbers are whole counts far below 2^53"
    )]
    row[key]
        .as_u64()
        .or_else(|| {
            row[key]
                .as_f64()
                .filter(|value| *value >= 0.0 && value.fract() == 0.0)
                .map(|value| value as u64)
        })
        .ok_or_else(|| format!("the capture reports no {key}").into())
}

fn real(row: &Value, key: &str) -> Result<f64> {
    row[key]
        .as_f64()
        .ok_or_else(|| format!("the capture reports no {key}").into())
}
