//! The development link of an engine scene: `thrum mcp` drives a scene that draws off-screen.
//!
//! The scene connects to the tools that launched it and answers the same requests an SDK game does:
//! its settings are its own [`Controls`](thrum_controls::Controls), a step advances its clock tick by
//! tick, and a picture, its costs and a pixel come from the frames it submits. The clock is held
//! until a request moves it, so what an agent sees repeats. What a scene has no answer for, such as
//! entities or a rewind, is refused with the reason.
//!
//! Only the `dev-link` feature builds this, and a shipped scene does not select it.

use std::{
    error::Error,
    fmt, io,
    net::SocketAddr,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
pub use thrum_link::ADDRESS_VARIABLE;
use thrum_link::{Envelope, Link, costs};
use thrum_render::{
    look::Look,
    runtime::{CaptureLimits, FrameError, FrameSample, FrameWorld as _, SubmittedImage},
    synthetic::CaptureSource,
};

use crate::{
    Game,
    offscreen::{
        Offscreen, OffscreenError,
        pixel::{PixelError, RESTORE_WAIT, identity},
    },
    sky::ContentStatus,
};

mod request;
mod saves;

use request::{Operation, Request};
pub use saves::Followed;
use saves::Saves;

/// How long a paused scene sleeps before it looks at its files and its link again.
const IDLE: Duration = Duration::from_millis(12);
/// How long cooked content may take to draw for the first time.
const CONTENT_WAIT: Duration = Duration::from_secs(40);
/// How often a long answer says that it is still being worked on. The tools take a longer silence for
/// a scene that hangs.
const WORD: Duration = Duration::from_secs(1);
/// How long a picture's timestamps may take to come back once its frame has finished.
const SAMPLE_WAIT: Duration = Duration::from_secs(2);

/// What the link asks of a scene besides what every [`Game`] gives its host.
pub trait LinkedScene: Game {
    /// The rendering choices the scene asked for.
    fn look(&self) -> Look;
    /// Whether cooked content draws yet. `None` when the scene has none.
    fn content(&self) -> Option<ContentStatus>;
    /// Whether its content is cooked, so that it counts the generations of the cooked store.
    fn draws_store(&self) -> bool;
    /// How many times it has kept its content because it refused a newer generation, and why the
    /// last one was refused, if nothing newer has drawn since.
    fn refused_content(&self) -> (u64, Option<&str>);
    /// What became of the last [`Game::reload`], or `None` while that is not known.
    fn reloaded(&self) -> Option<Result<(), &str>>;
    /// Frames its picture takes to settle after a change, on a held clock.
    fn settle_frames(&self) -> u32;
    /// Whether its clock ticks. A still scene has one picture for each set of settings.
    fn ticks(&self) -> bool;
}

/// Why a scene stopped answering its tools.
#[derive(Debug)]
pub enum LinkError {
    /// The address in the environment is not a socket address.
    Address(std::net::AddrParseError),
    /// The tools could not be reached.
    Connect(io::Error),
    /// The scene could not be prepared or drawn.
    Scene(OffscreenError),
    /// The scene's content did not draw.
    Content(String),
}

impl fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address(error) => {
                write!(formatter, "{ADDRESS_VARIABLE}: {error}")
            }
            Self::Connect(error) => write!(formatter, "connect to the tools: {error}"),
            Self::Scene(error) => error.fmt(formatter),
            Self::Content(message) => write!(formatter, "the scene's content: {message}"),
        }
    }
}

impl Error for LinkError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Address(error) => Some(error),
            Self::Connect(error) => Some(error),
            Self::Scene(error) => Some(error),
            Self::Content(_) => None,
        }
    }
}

impl From<OffscreenError> for LinkError {
    fn from(error: OffscreenError) -> Self {
        Self::Scene(error)
    }
}

impl From<FrameError> for LinkError {
    fn from(error: FrameError) -> Self {
        Self::Scene(OffscreenError::Frame(error))
    }
}

/// Answer the tools at `address` from `output` until they close the link. `name` is what the scene
/// calls itself, and `parameters` the file its settings were read from.
///
/// # Errors
/// Returns a link that cannot be opened, content that never draws, and the first failure to draw.
/// A request the scene refuses is answered, and the scene goes on.
pub fn serve<G: LinkedScene>(
    name: &str,
    output: Offscreen<G>,
    parameters: Option<Followed>,
    address: &str,
) -> Result<(), LinkError> {
    let address: SocketAddr = address.parse().map_err(LinkError::Address)?;
    let link = Link::open(address).map_err(LinkError::Connect)?;
    let mut session = Session::new(name, output, parameters, link);
    session.first_picture()?;
    while !session.link.closed() {
        session.turn()?;
    }
    Ok(())
}

/// A refusal in the words and code the tools pass on.
struct Refused {
    code: &'static str,
    message: String,
}

impl Refused {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

type Answer = Result<Value, Refused>;

fn no_clock() -> Refused {
    Refused::new(
        "refused",
        "this scene has no clock: its picture follows its settings alone, so there is no tick to step",
    )
}

struct Session<G: LinkedScene> {
    name: String,
    link: Link,
    output: Offscreen<G>,
    /// The scene's own clock, which only a step or a resumed run moves.
    now: Duration,
    paused: bool,
    /// Frames still to draw on a held clock before a picture shows the last change settled.
    unsettled: u32,
    frames: u64,
    pictures: u64,
    costs: costs::Recorder,
    /// The request being answered, and when the tools last heard about it.
    answering: Option<(u64, Instant)>,
    saves: Saves,
    /// The content and the device that the last frame drew with. New ones have to settle.
    drawn_with: (Option<u64>, u64),
}

impl<G: LinkedScene> Session<G> {
    fn new(name: &str, mut output: Offscreen<G>, parameters: Option<Followed>, link: Link) -> Self {
        output.set_timing_requested(false);
        let unsettled = output.game().settle_frames();
        let saves = Saves::new(parameters, output.reload_files());
        Self {
            name: name.to_owned(),
            link,
            output,
            now: Duration::ZERO,
            paused: true,
            unsettled,
            frames: 0,
            pictures: 0,
            costs: costs::Recorder::default(),
            answering: None,
            saves,
            drawn_with: (None, 0),
        }
    }

    /// Draw until the content does, while the clock stands at zero.
    fn first_picture(&mut self) -> Result<(), LinkError> {
        let started = Instant::now();
        loop {
            self.draw()?;
            match self.output.game().content() {
                None | Some(ContentStatus::Drawn(_)) => break,
                Some(ContentStatus::Failed(message)) => return Err(LinkError::Content(message)),
                Some(ContentStatus::Loading) if started.elapsed() > CONTENT_WAIT => {
                    return Err(LinkError::Content(format!(
                        "nothing drew in {} s",
                        CONTENT_WAIT.as_secs()
                    )));
                }
                Some(ContentStatus::Loading) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        self.reload_own()?;
        self.unsettle();
        Ok(())
    }

    /// Answer what arrived, then let time pass if it runs.
    fn turn(&mut self) -> Result<(), LinkError> {
        if self.paused {
            // An unreadable socket is closed by the read that follows.
            drop(self.link.wait_for_input(IDLE));
        }
        for Envelope { id, request } in self.link.receive::<serde_json::Map<String, Value>>() {
            self.answering = Some((id, Instant::now()));
            let answer = match Request::read(request) {
                Ok(request) => self.answer(request)?,
                Err(refused) => Err(refused),
            };
            self.answering = None;
            let tick = self.tick();
            self.link.send(&match answer {
                Ok(result) => json!({"id": id, "tick": tick, "result": result}),
                Err(refused) => json!({
                    "id": id, "tick": tick, "error": refused.message, "error_code": refused.code,
                }),
            });
        }
        self.link.flush_all(Duration::from_secs(2));
        if !self.paused {
            self.advance()?;
        }
        Ok(())
    }

    /// The outer error ends the session: nothing can be drawn any more.
    fn answer(&mut self, request: Request) -> Result<Answer, LinkError> {
        Ok(match request {
            Request::Status => Ok(self.with_refused(self.status())),
            Request::Settings => Ok(self.settings()),
            Request::SetSetting { key, value } => self.set(&key, &value),
            Request::Pause => {
                self.paused = true;
                Ok(Value::Null)
            }
            Request::Resume => {
                self.paused = false;
                Ok(Value::Null)
            }
            Request::Step { ticks } => match self.step(ticks)? {
                Ok(()) => Ok(Value::Null),
                Err(refused) => Err(refused),
            },
            Request::Picture { step, .. } if step > 0 && !self.output.game().ticks() => {
                Err(no_clock())
            }
            // The picture shows the frame of the last tick, so its costs are those of a moving scene.
            Request::Picture { step, published } => {
                self.take_saves(published)?;
                match self.step(step.saturating_sub(1))? {
                    Ok(()) => self
                        .picture(step > 0)?
                        .map(|picture| self.with_refused(picture)),
                    Err(refused) => Err(refused),
                }
            }
            Request::FrameCosts {
                operation,
                gpu,
                session,
                submission,
            } => self.frame_costs(operation, gpu, session.zip(submission))?,
            Request::Pixel {
                x,
                y,
                parts,
                published,
            } => {
                self.take_saves(published)?;
                self.settle()?;
                self.pixel([x, y], parts)?
                    .map(|pixel| self.with_refused(pixel))
            }
            Request::Saves { published } => {
                self.take_saves(published)?;
                Ok(self.with_refused(json!({})))
            }
        })
    }

    /// `answer` with every save that is not in the picture, and why.
    fn with_refused(&self, mut answer: Value) -> Value {
        let refused = self.saves.refused();
        if !refused.is_empty() {
            answer["refused_saves"] = json!(refused);
        }
        answer
    }

    fn tick(&self) -> u64 {
        self.output.host().world().source().tick
    }

    fn status(&self) -> Value {
        let host = self.output.host();
        let adapter = host.device_capabilities().adapter();
        let look = self.output.game().look();
        let parts: Vec<_> = crate::frame_costs::choices(host, &look)
            .into_iter()
            .map(|choice| {
                json!({"part": choice.part, "asked": choice.asked, "chosen": choice.chosen, "why": choice.why})
            })
            .collect();
        let content = match self.output.game().content() {
            None => json!({"state": "none"}),
            Some(ContentStatus::Loading) => json!({"state": "loading"}),
            Some(ContentStatus::Drawn(generation)) => {
                json!({"state": "drawn", "generation": generation})
            }
            Some(ContentStatus::Failed(message)) => json!({"state": "failed", "reason": message}),
        };
        json!({
            "version": thrum_link::VERSION,
            "kind": "engine scene",
            "scene": self.name,
            "paused": self.paused,
            "game_tick": self.tick(),
            "ticks": self.output.game().ticks(),
            "extent": self.output.extent(),
            "frames": self.frames,
            "content": content,
            "frame_costs": {
                "armed": self.costs.armed(),
                "gpu": self.costs.wants_gpu(),
                "retained": self.costs.retained(),
            },
            "look": {"parts": parts},
            "adapter": {
                "name": adapter.name,
                "backend": format!("{:?}", adapter.backend),
                "driver": adapter.driver,
            },
        })
    }

    fn settings(&self) -> Value {
        let mut described: Value =
            serde_json::from_str(&self.output.controls().describe_json()).unwrap_or(Value::Null);
        for control in described["controls"].as_array_mut().into_iter().flatten() {
            let shown_only = matches!(control["kind"].as_str(), Some("readout" | "table"));
            control["editable"] = (!shown_only).into();
        }
        described
    }

    fn set(&mut self, key: &str, value: &Value) -> Answer {
        let value = match value {
            Value::Bool(on) => thrum_controls::Value::Flag(*on),
            Value::String(text) => thrum_controls::Value::Text(text.clone()),
            Value::Number(number) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "controls hold single precision, and what does not fit is refused below"
                )]
                let value = number.as_f64().unwrap_or(f64::NAN) as f32;
                // A panel takes a number that is not finite for the end of its slider.
                if !value.is_finite() {
                    return Err(Refused::new(
                        "refused",
                        format!("`{key}` cannot hold {number}: it is too large"),
                    ));
                }
                thrum_controls::Value::Number(value)
            }
            _ => {
                return Err(Refused::new(
                    "invalid-arguments",
                    "a setting is a number, true, false or text",
                ));
            }
        };
        let changed = self
            .output
            .edit_control(key, value)
            .map_err(|error| Refused::new("refused", error.to_string()))?;
        if changed {
            self.unsettle();
        }
        Ok(json!({"changed": changed}))
    }

    /// Advance the clock by whole ticks, drawing each as a window would.
    fn step(&mut self, ticks: u32) -> Result<Result<(), Refused>, LinkError> {
        if ticks == 0 {
            return Ok(Ok(()));
        }
        if !self.output.game().ticks() {
            return Ok(Err(no_clock()));
        }
        for _ in 0..ticks {
            self.advance()?;
        }
        Ok(Ok(()))
    }

    fn advance(&mut self) -> Result<(), LinkError> {
        self.now += self.output.host().world().tick_duration();
        self.draw()
    }

    /// Submit one frame at the held time and wait until the GPU has finished it.
    fn draw(&mut self) -> Result<(), LinkError> {
        let tick = self.tick();
        say(&mut self.link, &mut self.answering, tick, None);
        for sample in self.output.draw_at(self.now)? {
            self.completed(&sample);
        }
        self.frames += 1;
        self.unsettled = self.unsettled.saturating_sub(1);
        let content = match self.output.game().content() {
            Some(ContentStatus::Drawn(generation)) => Some(generation),
            _ => None,
        };
        let drawn_with = (
            content,
            self.output.host().device_capabilities().generation(),
        );
        if self.drawn_with != drawn_with || !self.output.host_mut().contribution_restored() {
            self.drawn_with = drawn_with;
            self.unsettle();
        }
        Ok(())
    }

    /// Something changed that builds up over frames.
    fn unsettle(&mut self) {
        self.unsettled = self.output.game().settle_frames();
        // Until a scene has its own materials back a plain one stands in, and the frame after
        // draws them.
        if !self.output.host_mut().contribution_restored() {
            self.unsettled = self.unsettled.max(1);
        }
    }

    /// Draw until the last change has settled, with the clock held.
    fn settle(&mut self) -> Result<u32, LinkError> {
        let started = Instant::now();
        let mut frames = 0;
        while self.unsettled > 0 {
            if started.elapsed() > RESTORE_WAIT && !self.output.host_mut().contribution_restored() {
                self.saves.materials_missing();
                break;
            }
            self.draw()?;
            frames += 1;
        }
        Ok(frames)
    }

    fn picture(&mut self, ticks: bool) -> Result<Answer, LinkError> {
        let settled = self.settle()?;
        if ticks {
            self.now += self.output.host().world().tick_duration();
        }
        self.pictures += 1;
        let session = self.pictures;
        let gpu = self.costs.wants_gpu();
        self.output.set_timing_requested(gpu);
        self.output.enable_capture_from(
            session,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 1,
                ..CaptureLimits::default()
            },
            CaptureSource::Sdr,
        )?;
        let submitted = self.captured(session);
        self.output.host_mut().disable_submitted_capture();
        self.output.set_timing_requested(false);
        let image = submitted?;
        let tick = image.sample.tick;
        self.costs.pictured(
            session,
            image.sample.submission_order,
            costs::Pictured {
                device_generation: image.device_generation,
                tick,
            },
        );
        let png = match thrum_link::picture::png(&image.rgba, image.extent) {
            Ok(png) => thrum_link::picture::base64(&png),
            Err(error) => return Ok(Err(Refused::new("refused", error.to_string()))),
        };
        Ok(Ok(json!({
            "session": session,
            "submission": image.sample.submission_order,
            "device_generation": image.device_generation,
            "newer_tick": tick,
            "older_tick": if image.sample.clock_interpolating {
                tick.saturating_sub(1)
            } else {
                tick
            },
            "fraction": image.sample.presentation_alpha,
            "extent": image.extent,
            "settled_frames": settled,
            "png": png,
        })))
    }

    /// Draw the frame a picture shows and bind its costs to it.
    fn captured(&mut self, session: u64) -> Result<SubmittedImage, LinkError> {
        let before = self.tick();
        // Bound before the frame's own sample can come back.
        self.output.step_at(self.now)?;
        self.frames += 1;
        let ticks = u32::try_from(self.tick() - before).unwrap_or(u32::MAX);
        if self.costs.armed()
            && let Some(submission) = self.output.last_submission()
        {
            let host = self.output.host();
            let look = self.output.game().look();
            self.costs.bind(costs::Bound {
                session,
                submission,
                call: costs::Call {
                    ticks,
                    rules: Vec::new(),
                },
                scene: Some(crate::frame_costs::scene(host, &look)),
                declared: crate::frame_costs::declared(host),
                ..costs::Bound::default()
            });
        }
        let started = Instant::now();
        loop {
            if let Some(image) = self.output.image()? {
                return Ok(image);
            }
            if started.elapsed() > Duration::from_secs(10) {
                return Err(FrameError::InvalidState("the picture was not read back").into());
            }
            self.drain()?;
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Take the frame samples that came back since the last look.
    fn drain(&mut self) -> Result<(), LinkError> {
        while let Some(sample) = self.output.completed()? {
            self.completed(&sample);
        }
        Ok(())
    }

    fn completed(&mut self, sample: &FrameSample) {
        if self.costs.armed() {
            let declared = crate::frame_costs::declared(self.output.host());
            self.costs
                .complete(crate::frame_costs::completed(sample, &declared));
        }
    }

    fn frame_costs(
        &mut self,
        operation: Operation,
        gpu: bool,
        picture: Option<(u64, u64)>,
    ) -> Result<Answer, LinkError> {
        Ok(match operation {
            Operation::Start => {
                self.costs.arm(gpu);
                Ok(json!({"armed": true, "gpu": gpu, "retained": costs::RETAINED}))
            }
            Operation::Stop => {
                self.costs.disarm();
                Ok(json!({"armed": false}))
            }
            Operation::Read => match picture {
                Some((session, submission)) => self.report(session, submission)?,
                None => Err(Refused::new(
                    "refused",
                    "name the session and submission of a picture taken after starting frame costs",
                )),
            },
        })
    }

    /// The report of one picture, once its timestamps are back: a held scene draws nothing that
    /// would bring them.
    fn report(&mut self, session: u64, submission: u64) -> Result<Answer, LinkError> {
        let started = Instant::now();
        loop {
            self.drain()?;
            let report = match self.costs.report(session, submission) {
                Ok(report) => report,
                Err(error) => return Ok(Err(Refused::new("refused", error.to_string()))),
            };
            if report["state"] != "pending" || started.elapsed() > SAMPLE_WAIT {
                return Ok(Ok(report));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn pixel(&mut self, at: [u32; 2], parts: Option<bool>) -> Result<Answer, LinkError> {
        let settle = self.output.game().settle_frames();
        let tick = self.tick();
        let Self {
            output,
            link,
            now,
            answering,
            ..
        } = self;
        let Some(parts) = parts else {
            return Ok(match output.pick_pixel(at, *now) {
                Ok(picked) => Ok(json!({
                    "pixel": at, "extent": picked.extent, "identity": identity(&picked),
                })),
                Err(PixelError::Host(error)) => return Err(LinkError::Scene(error)),
                Err(refused) => Err(Refused::new("refused", refused.to_string())),
            });
        };
        let mut told = |part: &str| say(link, answering, tick, Some(part));
        match output.explain_pixel(at, *now, settle, parts, &mut told) {
            Ok(pixel) => Ok(Ok(pixel.report())),
            Err(PixelError::Host(error)) => Err(LinkError::Scene(error)),
            // Sprites have no light to explain, and are as well known as anything else.
            Err(refused @ PixelError::TwoD) => Ok(match output.pick_pixel(at, *now) {
                Ok(picked) => Ok(json!({
                    "pixel": at, "extent": picked.extent, "identity": identity(&picked),
                    "light": {"known": false, "reason": refused.to_string()},
                })),
                Err(PixelError::Host(error)) => return Err(LinkError::Scene(error)),
                Err(refused) => Err(Refused::new("refused", refused.to_string())),
            }),
            Err(refused) => {
                // It may have been refused half way, with new frame histories.
                self.unsettle();
                Ok(Err(Refused::new("refused", refused.to_string())))
            }
        }
    }
}

/// Tell the tools that a request is still being worked on, at most once every [`WORD`].
fn say(link: &mut Link, answering: &mut Option<(u64, Instant)>, tick: u64, part: Option<&str>) {
    if let Some((id, heard)) = answering
        && heard.elapsed() > WORD
    {
        link.send(&json!({"id": id, "progress": {"tick": tick, "part": part}}));
        link.flush();
        *heard = Instant::now();
    }
}

#[cfg(test)]
mod tests;
