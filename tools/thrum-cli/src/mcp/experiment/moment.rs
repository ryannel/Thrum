//! Keep what was just played, while it goes on being played, and stand at a moment that was kept.

use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use thrum_review::{
    CaptureRef, FrameInput, Marker, MarkerPoint, ResolvedMarker, Sequence, TakeStore,
};

use super::{
    super::Purpose,
    Refusal, Result, Session, Value, checked, json,
    retain::{Kept, RetainedContext, TurnStart, keep, paused_frame},
};
use crate::{ProcessEnvironment, command_table::CommandTable, fs, review};

/// What a person means by "just now", in seconds.
pub(crate) const SECONDS: u64 = 30;
pub(crate) const MOST_SECONDS: u64 = 300;
/// How far a tool steps a game in one request.
const STEPS: u64 = 120;

/// The recordings written for games that start at a moment, each of which needs a name.
static WRITTEN: AtomicU64 = AtomicU64::new(0);

/// What to keep of a running game.
pub(crate) struct Moment<'a> {
    pub(crate) seconds: u64,
    pub(crate) label: Option<&'a str>,
    pub(crate) pinned: bool,
}

impl<'a> Moment<'a> {
    /// What the arguments of `takes` ask for.
    pub(crate) fn of(arguments: &'a Value) -> Self {
        Self {
            seconds: arguments["seconds"].as_u64().unwrap_or(SECONDS),
            label: arguments["label"].as_str(),
            pinned: arguments["pin"] == true,
        }
    }
}

/// Keep what was just played in the game that answers at `address`, from a session of its own, and
/// tell the person who plays it. `copies` puts the marker on their clipboard if it can.
pub(crate) fn keep_from(
    game: &Path,
    environment: &ProcessEnvironment,
    address: Option<&str>,
    moment: &Moment<'_>,
    copies: impl FnOnce(&str) -> bool,
) -> Result<Value> {
    let table = CommandTable::default_table()?;
    let mut session = Session::new(&table, game, environment);
    let mut input = json!({"target": "attach"});
    if let Some(address) = address {
        input["tools_url"] = address.into();
    }
    session.start_game(&input, &Purpose::default())?;
    let mut kept = match session.keep_moment(moment) {
        Ok(kept) => kept,
        Err(why) => {
            session.wire(
                "say",
                json!({"text": "Nothing was kept. The terminal says why"}),
            )?;
            return Err(why);
        }
    };
    let copied = kept["marker"].as_str().is_some_and(copies);
    kept["on_clipboard"] = copied.into();
    let says = kept["says"].as_str().unwrap_or_default();
    let says = if copied {
        format!("{says}. Paste the marker to your agent")
    } else {
        says.to_owned()
    };
    session.wire("say", json!({"text": says}))?;
    Ok(kept)
}

/// The thing that the person pointed at while this was played, and the tick they did.
fn pointed(points: &Value, from: u64) -> Option<Value> {
    let within = |found: &Value| found["tick"].as_u64().is_some_and(|tick| tick >= from);
    let chosen = &points["chosen"];
    if within(chosen) {
        return Some(chosen.clone());
    }
    let over = &points["under_pointer"];
    (points["pointing"] == true && within(over)).then(|| over.clone())
}

/// Where in its picture a thing was pointed at, as shares of the width and height.
fn place(found: &Value) -> Option<MarkerPoint> {
    let share =
        |axis: usize| Some(found["pixel"][axis].as_f64()? / found["extent"][axis].as_f64()?);
    MarkerPoint::new(share(0)?, share(1)?).ok()
}

/// What the person pointed at, as a take keeps it. A marker with the same point names the thing.
pub(crate) fn thing_at(events: &[thrum_review::TakeEvent], point: Option<MarkerPoint>) -> Value {
    let told = events.iter().find(|event| event.kind == "pointed");
    let told = told.filter(|event| point.is_none() || place(&event.payload["what"]) == point);
    told.map_or(Value::Null, |event| event.payload["what"].clone())
}

/// The frame of a moment that nothing drew: the tick alone.
fn unpictured_frame(offset: u64, tick: u64) -> FrameInput {
    FrameInput {
        offset,
        capture: CaptureRef {
            session: 0,
            submission: 0,
            device_generation: 0,
            world_epoch: "0".to_owned(),
            timeline: 0,
        },
        older_tick: tick,
        newer_tick: tick,
        fraction: 1.0,
        drawn_publication: None,
        view: "main".to_owned(),
        // The size that a replay draws it at.
        extent: [960, 540],
        camera: None,
        elapsed_ms: None,
        picture_png: None,
    }
}

impl Session<'_> {
    /// Keep the last seconds of the running game as a take, with its picture as it is now, and
    /// answer with the marker of that tick. The game goes on meanwhile. What was played is worth
    /// keeping without a picture too, so a game that cannot take one is kept as it stands.
    pub(crate) fn keep_moment(&mut self, moment: &Moment<'_>) -> Result<Value> {
        let mut replies = self
            .batch(vec![
                json!({"request": "picture"}),
                json!({"request": "status"}),
                json!({"request": "settings"}),
                json!({"request": "pixel"}),
            ])?
            .into_iter();
        let mut next = || replies.next().expect("one reply for each request");
        let (mut picture, status) = (next(), checked(next())?);
        let (settings, points) = (checked(next())?, next());
        if status["result"]["in_match"] == true {
            return Err(Refusal::new(
                "solo-only",
                "this is a match, whose ticks are made by every machine in it, so there is no moment of it to keep. Record it with `thrum run --record`",
            )
            .into());
        }
        let unpictured = picture["error"].as_str().map(str::to_owned);
        let picture = picture["result"].take();
        let tick = match &unpictured {
            None => picture["newer_tick"].as_u64(),
            Some(_) => status["tick"].as_u64(),
        };
        let tick = tick.ok_or("the game names no tick")?;
        let world = checked(
            self.wire("moment", json!({"tick": tick, "seconds": moment.seconds}))?,
        )?["result"]
            .take();
        let from = world["from"]
            .as_u64()
            .ok_or("the game names no first tick")?;
        let recording_bytes = self.export_recording_bytes(from, tick)?;
        let digest = world["digest"].as_str().ok_or("missing start digest")?;
        let start = TurnStart {
            assets: status["result"]["assets"].clone(),
            settings: settings["result"].clone(),
            tick: from,
            digest: u64::from_str_radix(digest, 16)?,
            seed: world["seed"].as_u64().ok_or("missing seed")?,
            image: world["handoff"]
                .as_str()
                .ok_or("missing start state")?
                .as_bytes()
                .to_vec(),
        };
        let found = pointed(&points["result"], from);
        // A place in an older picture is no place in this one.
        let recent = |found: &&Value| found["tick"].as_u64().is_some_and(|at| at + STEPS >= tick);
        let point = found.as_ref().filter(recent).and_then(place);
        let events = found
            .map(|what| json!({"event": "pointed", "tick": what["tick"], "what": what}))
            .into_iter()
            .collect();
        let mut frame = if unpictured.is_some() {
            unpictured_frame(tick - from, tick)
        } else {
            paused_frame(tick - from, &picture, None)?
        };
        frame.elapsed_ms = Some(0.0);
        let label = moment
            .label
            .map_or_else(|| format!("kept at tick {tick}"), str::to_owned);
        let kept = Kept {
            label: Some(&label),
            pinned: moment.pinned,
            sequence: Sequence::Realtime {
                span_ms: 0.0,
                submitted_frames: 1,
                omitted: 0,
            },
            readings: Vec::new(),
            frames: vec![frame],
        };
        let context = RetainedContext {
            start,
            recording_bytes,
            events,
        };
        let (id, take) = keep(self.game, context, kept)?;
        let store = TakeStore::open_project(self.game)?;
        let opened = store.open_take(id)?;
        let marker = Marker::for_frame(&opened, 0, point)?.to_string();
        let rate = world["tick_rate"]
            .as_u64()
            .filter(|rate| *rate > 0)
            .unwrap_or(60);
        let seconds = (tick - from + rate / 2) / rate;
        Ok(json!({
            "marker": marker,
            "tick": tick,
            "from": from,
            "seconds": seconds,
            "pointed": thing_at(&opened.events, None),
            "take": take,
            "no_picture": unpictured,
            "says": format!("Kept the last {seconds} s"),
        }))
    }

    /// Start a game of this session's own that stands at the tick a marker names, and lives on from
    /// there under the rules as they are saved now.
    pub(in crate::mcp) fn start_at(&mut self, marker: &str, input: &Value) -> Result<Value> {
        let marker: Marker = marker.parse()?;
        let store = TakeStore::open_project(self.game)?;
        let ResolvedMarker {
            take, frame, point, ..
        } = store.resolve(&marker)?;
        let nth = WRITTEN.fetch_add(1, Ordering::Relaxed);
        let file = format!("target/.moment-{}-{nth}.thrum-rec", std::process::id());
        let file = self.game.join(file);
        fs::create_dir_all(self.game.join("target"))?;
        let recording = store.write_replay(&take, &file)?;
        let purpose = Purpose {
            turn: Some(&file),
            ..Purpose::default()
        };
        let started = self.start_game(input, &purpose);
        let _removed = fs::remove_file(&file);
        let mut started = started?;
        let tick = frame.newer_tick;
        let recorded = recording.digests().find(|(at, _)| *at == tick);
        let recorded = recorded.map(|(_, digest)| format!("{digest:016x}"));
        for (key, value) in review::local_settings(&take) {
            // A setting that has gone since leaves the others.
            drop(self.wire("set_setting", json!({"key": key, "value": value}))?);
        }

        let turn = started["status"]["result"]["turn"].take();
        let same_rules = turn["same_rules"] == true;
        if same_rules {
            checked(self.wire("go", json!({"tick": tick}))?)?;
        } else {
            let mut left = tick - take.start_state.tick;
            while left > 0 {
                let ticks = left.min(STEPS);
                checked(self.wire("step", json!({"ticks": ticks}))?)?;
                left -= ticks;
            }
        }
        started["status"] = checked(self.wire("status", json!({}))?)?;
        let digest = started["status"]["result"]["digest"].clone();
        let same = recorded.as_deref() == digest.as_str();
        let says = match (same_rules, same) {
            (_, true) => "This is the very moment: the same tick with the same digest".to_owned(),
            (true, false) => return Err(format!("the rules are the same, and tick {tick} came out as {digest} and not as {recorded:?}").into()),
            (false, false) => "The rules have changed since, so the same inputs have made another world by this tick. `status` says under `turn` where they parted".to_owned(),
        };
        started["stands"] = json!({
            "marker": marker.to_string(),
            "tick": tick,
            "recorded_from": take.start_state.tick,
            "digest": digest,
            "recorded_digest": recorded,
            "same_digest": same,
            "same_rules": same_rules,
            "says": says,
            "pointed": thing_at(&take.events, None),
        });
        if let Some(point) = point {
            started["stands"]["pixel"] = self.pixel_at(point.share)?;
        }
        Ok(started)
    }

    /// What is drawn at a place of the picture, given as shares of its width and height.
    fn pixel_at(&mut self, share: [f64; 2]) -> Result<Value> {
        let picture = checked(self.wire("picture", json!({}))?)?;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a pixel of a picture"
        )]
        let place = |axis: usize| {
            let size = picture["result"]["extent"][axis].as_u64().unwrap_or(1);
            ((share[axis] * size as f64) as u64).min(size - 1)
        };
        let mut reply = checked(self.wire("pixel", json!({"x": place(0), "y": place(1)}))?)?;
        Ok(reply["result"]["identity"].take())
    }
}
