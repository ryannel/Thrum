//! Record one turn as motion: one paused picture for every tick, or a capture of the same turn
//! played on the clock. Both start a game of their own, so neither moves the designer's.

use std::{collections::VecDeque, path::Path, time::Duration};

use thrum_review::{
    CameraDescriptor, CaptureRef, FrameInput, Sequence, StartState, StartStateKind, TakeReading,
    TakeStore,
};

use super::{
    TurnEvents, checked,
    plan::{self, Plan},
    retain::{self, Kept, RetainedContext},
};
use crate::{
    ProcessEnvironment, Result,
    command_table::CommandTable,
    mcp::{Session, Value, json},
    refusal::Refusal,
    review::capture,
};

/// The most ticks one fixed playback steps.
pub(crate) const MOST_TICKS: u64 = 120;
/// The most frames one realtime capture submits.
pub(crate) const MOST_FRAMES: u32 = 600;
/// The longest one realtime capture runs.
pub(crate) const MOST_MS: u32 = 10_000;
/// The most frames a second one realtime capture asks for.
pub(crate) const MOST_RATE: u32 = 240;
const MOST_READS: usize = 8;
/// Requests sent in one trip, below the broker's limit so that a tick's own always fit.
const TRIP: usize = 28;
/// The game committed a tick of its own between two requests of one trip.
const LATE: &str = "the game ran on between two requests of the turn";
/// How often a turn that ran late is tried again.
const TRIES: usize = 4;

enum Length {
    Fixed { ticks: u64 },
    Realtime(capture::Limits),
}

struct Request {
    target: String,
    length: Length,
    /// The inputs to play. A realtime turn's length, and so its plan, waits for the game to say its
    /// tick rate.
    actions: Value,
    settings: Vec<(String, Value)>,
    reads: Vec<Value>,
    label: Option<String>,
    pinned: bool,
}

impl Request {
    fn parse(input: &Value) -> Result<Self> {
        let whole = |name: &str, most: u64| -> Result<Option<u64>> {
            match input.get(name) {
                None | Some(Value::Null) => Ok(None),
                Some(value) => value
                    .as_u64()
                    .filter(|count| (1..=most).contains(count))
                    .map(Some)
                    .ok_or_else(|| format!("choose {name} from 1 to {most}").into()),
            }
        };
        let ticks = whole("ticks", MOST_TICKS)?;
        let frames = whole("frames", MOST_FRAMES.into())?;
        let duration = whole("duration_ms", MOST_MS.into())?;
        let rate = whole("rate", MOST_RATE.into())?;
        if rate.is_some() && input["mode"] == "fixed" {
            return Err("fixed playback pictures every tick, so it has no `rate`".into());
        }
        let length = match input["mode"].as_str() {
            Some("fixed") if frames.or(duration).is_none() => Length::Fixed {
                ticks: ticks.ok_or("fixed playback needs `ticks`, from 1 to 120")?,
            },
            Some("realtime") if ticks.is_none() && frames.or(duration).is_some() => {
                Length::Realtime(capture::Limits {
                    frames: u32::try_from(frames.unwrap_or(MOST_FRAMES.into()))?,
                    duration_ms: u32::try_from(duration.unwrap_or(MOST_MS.into()))?,
                    rate: u32::try_from(rate.unwrap_or(capture::Limits::RATE.into()))?,
                })
            }
            Some("fixed") => return Err("fixed playback is measured in `ticks` alone".into()),
            Some("realtime") => {
                return Err(
                    "a realtime capture needs `frames` or `duration_ms`, and no `ticks`".into(),
                );
            }
            _ => return Err("choose `mode` fixed or realtime".into()),
        };
        let reads = reads(&input["read"])?;
        let settings = match input.get("settings") {
            None | Some(Value::Null) => Vec::new(),
            Some(given) => given
                .as_object()
                .ok_or("settings is an object of setting keys and values")?
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        };
        let label = match input.get("label") {
            None | Some(Value::Null) => None,
            Some(label) => Some(
                label
                    .as_str()
                    .filter(|label| label.len() <= 128)
                    .ok_or("use a label of at most 128 characters")?
                    .to_owned(),
            ),
        };
        let target = input["target"].as_str().unwrap_or("offscreen");
        if target == "chrome-webgpu"
            && rate.is_some_and(|rate| rate != u64::from(capture::Limits::RATE))
        {
            return Err("Chrome asks a page for 60 frames a second. Choose another `rate` with target offscreen".into());
        }
        match (&length, target) {
            (_, "offscreen" | "chrome-webgpu") | (Length::Fixed { .. }, "attach") => {}
            (Length::Realtime(_), "attach") => {
                return Err(
                    "a realtime capture runs its own game. Choose offscreen or chrome-webgpu"
                        .into(),
                );
            }
            _ => return Err("target must be offscreen, chrome-webgpu or attach".into()),
        }
        if target == "attach" && !settings.is_empty() {
            return Err("change an attached game's settings before recording it".into());
        }
        let request = Self {
            target: target.to_owned(),
            length,
            actions: input.get("actions").cloned().unwrap_or_default(),
            settings,
            reads,
            label,
            pinned: input["pin"] == true,
        };
        // Refuse a plan that no tick rate would fit before a game starts for it.
        request.plan(1000)?;
        Ok(request)
    }

    /// The turn of a game with this many ticks a second. An action starts inside what is captured.
    fn plan(&self, tick_hz: u32) -> Result<Plan> {
        let end = match &self.length {
            Length::Fixed { ticks } => *ticks,
            Length::Realtime(limits) => limits.ticks(tick_hz),
        };
        Ok(Plan {
            frames: vec![end],
            actions: match &self.actions {
                Value::Null => Vec::new(),
                list => plan::actions(list, end)?,
            },
            read: None,
        })
    }

    /// The inputs that start on the tick before `offset`, and the step that commits it.
    fn tick(&self, plan: &Plan, offset: u64) -> Vec<Value> {
        let mut requests = Vec::new();
        if offset > 0 {
            requests = plan.requests(offset - 1, offset);
            // The plan asks for a picture last. Only fixed playback takes one, after the reads.
            requests.pop();
        }
        requests.extend(self.reads.iter().cloned());
        requests
    }
}

/// The world readings a call asks for: none, one or a list, each written as `experiment` writes it.
pub(crate) fn reads(given: &Value) -> Result<Vec<Value>> {
    let reads: Vec<Value> = match given {
        Value::Null => Vec::new(),
        Value::Array(list) => list.iter().map(plan::read).collect::<Result<_>>()?,
        one => vec![plan::read(one)?],
    };
    if reads.len() > MOST_READS {
        return Err(format!("read at most {MOST_READS} things at each tick").into());
    }
    Ok(reads)
}

/// Record and keep a turn. `input` is what `takes` was asked, and the reply names the take.
pub(crate) fn record(
    game: &Path,
    environment: &ProcessEnvironment,
    input: &Value,
) -> Result<Value> {
    let request = Request::parse(input)?;
    // A busy machine can let the game commit between two requests. Nothing was kept, so go again.
    for _ in 1..TRIES {
        match attempt(game, environment, &request) {
            Err(late) if late.to_string() == LATE => {}
            done => return done,
        }
    }
    attempt(game, environment, &request)
}

fn attempt(game: &Path, environment: &ProcessEnvironment, request: &Request) -> Result<Value> {
    let table = CommandTable::default_table()?;
    let folder = capture::Folder::new(game)?;
    let mut session = Session::new(&table, game, environment);
    // The player's own saves and local settings must neither change the take nor be changed by it.
    session.slots = Some(folder.slots());
    let started = session.start_game(
        &json!({"target": request.target}),
        &super::super::Purpose::default(),
    )?;
    if !session.inspect_live {
        return Err(
            "this game keeps no recording to replay, because status has no recording.inspect"
                .into(),
        );
    }
    if request.target == "attach" && started["status"]["result"]["paused"] != true {
        return Err("pause the game before recording it".into());
    }
    for (key, value) in &request.settings {
        checked(session.wire("set_setting", json!({"key": key, "value": value}))?)?;
    }
    let tick_hz = started["status"]["result"]["tick_rate"]
        .as_u64()
        .and_then(|rate| u32::try_from(rate).ok())
        .ok_or("the game's status has no tick_rate")?;
    let plan = request.plan(tick_hz)?;
    let mark = checked(session.wire("mark", json!({}))?)?;
    if request.target == "attach" && mark["result"]["writes_slots"] == true {
        return Err(Refusal::new(
            "writes-slots",
            "this game saves as it plays, and a take recorded in the open game would write to its player's slots. Leave out `target`, and the take has a game and slots of its own. `takes` with `keep` keeps what was just played here",
        )
        .with("field", "target")
        .into());
    }
    let tick = mark["tick"].as_u64().ok_or("missing committed tick")?;
    let anchor = json!({"tick": tick, "digest": mark["result"]["digest"]});
    let start = session.turn_start(tick, &anchor)?;
    session.turn_events = Some(TurnEvents::default());

    let turn = match &request.length {
        Length::Fixed { ticks } => session.step_pictured(request, &plan, tick, *ticks),
        Length::Realtime(limits) => session.run_turn(request, &plan, tick, limits.ticks(tick_hz)),
    };
    let events = session.turn_events.take().expect("turn under way");
    let finished = turn.and_then(|turn| {
        let recording_bytes = session.export_recording_bytes(tick, tick + turn.ticks)?;
        let context = RetainedContext {
            start,
            recording_bytes,
            events: events.finish()?,
        };
        Ok((turn, context))
    });
    if request.target == "attach" {
        // Leave the designer's game where it was, whatever happened to the turn.
        let restored = session.wire("rewind", json!({"mark": mark["result"]["mark"]}))?;
        if checked(restored)?["result"]["digest"] != anchor["digest"] {
            return Err(
                "could not return to the marked world. Check status before continuing".into(),
            );
        }
    }
    let (mut turn, context) = finished?;
    drop(session);

    let sequence = match request.length {
        Length::Fixed { .. } => Sequence::Fixed { tick_hz },
        Length::Realtime(limits) => {
            let captured = play(game, environment, request, &context, &folder, limits, &turn)?;
            turn.frames = captured.frames;
            captured.sequence
        }
    };
    let last = turn.frames.last().ok_or("the capture kept no frame")?;
    let reached = last.offset;
    turn.readings.retain(|reading| reading.offset <= reached);
    let kept = Kept {
        label: request.label.as_deref(),
        pinned: request.pinned,
        sequence,
        readings: turn.readings,
        frames: turn.frames,
    };
    let (id, take) = retain::keep(game, context, kept)?;
    let mut reply = crate::review::summary(game, id)?;
    reply["take"] = take;
    reply["target"] = request.target.as_str().into();
    reply["adapter"] = started["status"]["result"]["adapter"].clone();
    Ok(reply)
}

/// Play the stepped turn on the clock in a game of its own, and capture what it submits.
fn play(
    game: &Path,
    environment: &ProcessEnvironment,
    request: &Request,
    context: &RetainedContext,
    folder: &capture::Folder,
    limits: capture::Limits,
    turn: &Turn,
) -> Result<capture::Captured> {
    let start = turn.playable.as_ref().ok_or("the turn never ran")?;
    let store = TakeStore::open_project(game).map_err(|err| err.to_string())?;
    let path = folder.path().join("turn.thrum-rec");
    store
        .root_recording(&context.recording_bytes, start)
        .map_err(|err| err.to_string())?
        .write(&path)?;
    let owner = |key: &str| {
        let controls = context.start.settings["controls"].as_array()?;
        let control = controls.iter().find(|control| control["key"] == key)?;
        control["owner"].as_str()
    };
    let run = capture::Run {
        game,
        environment,
        folder,
        recording: &path,
        extent: turn.extent,
        start_tick: context.start.tick,
        end_tick: context.start.tick + turn.ticks,
        camera: turn.camera,
        limits,
        local_settings: request
            .settings
            .iter()
            .filter(|(key, _)| owner(key) == Some("local"))
            .cloned()
            .collect(),
        like: turn.like.clone(),
    };
    if request.target == "chrome-webgpu" {
        run.chrome()
    } else {
        run.mac()
    }
}

/// What stepping a turn gave.
struct Turn {
    ticks: u64,
    extent: [u32; 2],
    /// The camera the turn's first picture was drawn through.
    camera: Option<CameraDescriptor>,
    /// The first unpaused world, for a turn that was run.
    playable: Option<StartState>,
    /// How the turn's first picture was submitted.
    like: CaptureRef,
    frames: Vec<FrameInput>,
    readings: Vec<TakeReading>,
}

impl Session<'_> {
    /// Step the turn a tick at a time and picture each.
    fn step_pictured(
        &mut self,
        request: &Request,
        plan: &Plan,
        start: u64,
        ticks: u64,
    ) -> Result<Turn> {
        // The cost report is where the engine says which camera a submission was drawn with.
        checked(self.wire_costs("start")?)?;
        let mut frames = Vec::new();
        let mut readings = Vec::new();
        for offset in 0..=ticks {
            let mut requests = request.tick(plan, offset);
            requests.push(json!({"request": "picture"}));
            let mut replies = self.batch(requests)?;
            let mut picture = checked(replies.pop().expect("a picture reply"))?;
            request.keep_readings(replies, start, offset, &mut readings)?;
            let picture = picture["result"].take();
            if picture["newer_tick"] != start + offset || picture["fraction"].as_f64() != Some(1.0)
            {
                return Err("the submitted picture missed the requested committed tick".into());
            }
            let camera = self.drawn_camera(&picture)?;
            frames.push(retain::paused_frame(offset, &picture, camera)?);
        }
        checked(self.wire_costs("stop")?)?;
        Ok(Turn {
            ticks,
            extent: frames[0].extent,
            playable: None,
            camera: frames[0].camera,
            like: frames[0].capture.clone(),
            frames,
            readings,
        })
    }

    /// Run the turn unpaused, as a player's would, with one picture before it to learn its extent
    /// and its camera. What the turn looks like comes from playing it.
    ///
    /// The game runs on between two trips, so every trip but the last ends paused. That commits a
    /// tick in which nothing moves. Only a plan of many changes needs a second trip.
    fn run_turn(&mut self, request: &Request, plan: &Plan, start: u64, ticks: u64) -> Result<Turn> {
        let mut turn = self.step_pictured(request, plan, start, 0)?;
        turn.frames.clear();
        let mut steps = VecDeque::new();
        for mut part in plan.requests(0, ticks) {
            match part["request"].as_str() {
                Some("picture") => {}
                Some("step") => {
                    let mut left = part["ticks"].as_u64().ok_or("a step has no ticks")?;
                    while left > 0 {
                        // The page can only play from a world that isn't paused, which the first
                        // commit makes it. Take that world as soon as it is there.
                        let first = turn.playable.is_none() && !steps.iter().any(is_step);
                        let ticks = if first { 1 } else { left.min(MOST_TICKS) };
                        steps.push_back(json!({"request": "step", "ticks": ticks}));
                        if first {
                            steps.push_back(json!({"request": "take_reload_handoff"}));
                        }
                        left -= ticks;
                    }
                }
                _ => steps.push_back(part.take()),
            }
        }
        let mut tick = start;
        while !steps.is_empty() {
            let mut trip = vec![json!({"request": "resume"})];
            trip.extend(steps.drain(..steps.len().min(TRIP)));
            trip.push(json!({"request": "pause"}));
            for (sent, reply) in trip.clone().iter().zip(self.batch(trip)?) {
                let mut reply = checked(reply)?;
                tick += match sent["request"].as_str() {
                    Some("step") => sent["ticks"].as_u64().unwrap_or_default(),
                    Some("pause") => 1,
                    _ => 0,
                };
                if reply["tick"] != tick {
                    return Err(LATE.into());
                }
                if sent["request"] == "take_reload_handoff" {
                    let world = &mut reply["result"];
                    let digest = world["digest"].as_str().ok_or("missing world digest")?;
                    let digest = u64::from_str_radix(digest, 16)?;
                    let Value::String(image) = world["handoff"].take() else {
                        return Err("missing world image".into());
                    };
                    turn.playable = Some(StartState {
                        kind: StartStateKind::WorldImage,
                        tick,
                        digest,
                        bytes: image.into_bytes(),
                    });
                }
            }
        }
        // The last trip's pause is after the turn.
        turn.ticks = tick - 1 - start;
        Ok(turn)
    }

    fn wire_costs(&mut self, operation: &str) -> Result<Value> {
        let request = json!({"request": "frame_costs", "operation": operation, "gpu": false});
        Ok(self.batch(vec![request])?.pop().expect("one reply"))
    }

    /// The camera a picture's submission was drawn with. A scene with no camera has none.
    fn drawn_camera(&mut self, picture: &Value) -> Result<Option<CameraDescriptor>> {
        let (Some(session), Some(submission)) =
            (picture["session"].as_u64(), picture["submission"].as_u64())
        else {
            return Err("the picture named no session and submission".into());
        };
        let report = checked(self.read_costs(session, submission, Duration::from_secs(2))?)?;
        Ok(capture::camera(&report["result"]["view"]))
    }
}

fn is_step(request: &Value) -> bool {
    request["request"] == "step"
}

impl Request {
    /// Check a tick's replies and keep what was read. The reads come last.
    fn keep_readings(
        &self,
        replies: Vec<Value>,
        start: u64,
        offset: u64,
        kept: &mut Vec<TakeReading>,
    ) -> Result<()> {
        let first_read = replies.len() - self.reads.len();
        for (at, reply) in replies.into_iter().enumerate() {
            let mut reply = checked(reply)?;
            let Some(query) = at.checked_sub(first_read).map(|read| &self.reads[read]) else {
                continue;
            };
            let tick = start + offset;
            if reply["tick"] != tick {
                return Err("the read missed the requested tick".into());
            }
            kept.push(TakeReading {
                offset,
                tick,
                query: query.clone(),
                value: reply["result"].take(),
            });
        }
        Ok(())
    }
}
