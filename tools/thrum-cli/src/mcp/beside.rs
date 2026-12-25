//! Two versions of one game, stepped together: `start` with `beside`, and what every other tool
//! does while both run.
//!
//! The first side is the session the caller has. The second is a session of its own, so each has a
//! dev link, a build and saves apart from the other. A call that moves the game goes to both, a
//! tick at a time, and what is watched is compared after each.

mod compare;
mod page;

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageFormat, RgbImage, imageops};
use serde_json::{Value, json};
use thrum_review::Take;

use super::{Connection, Purpose, Session};
use crate::{Result, catalog, edition, fs, refusal::Refusal, review};

use compare::{MOST_WATCHED, Watch, asked};
pub(crate) use page::Stage;

/// What stands between the two halves of a joined picture, in pixels.
const DIVIDER: u32 = 4;
const SIDES: [&str; 2] = ["a", "b"];

pub(super) struct Beside<'a> {
    other: Other<'a>,
    names: [String; 2],
    /// What is read of both sides after each tick.
    watch: Watch,
    /// The tick each side began at.
    from: [u64; 2],
    now: [u64; 2],
    marks: Option<Value>,
    /// The call that started a recorded turn. The caller's own hands play the first side alone, and
    /// a saved edit plays it from its start again.
    turn: Option<Value>,
}

enum Other<'a> {
    Game(Box<Session<'a>>),
    /// A take from before takes kept the game's files, which has only its pictures to show.
    Pictures(Box<Kept>),
}

struct Kept {
    game: PathBuf,
    take: Take,
    why: String,
}

/// What one side is.
#[derive(Default)]
struct Side {
    name: String,
    turn: Option<Turn>,
    files: Source,
    set: serde_json::Map<String, Value>,
}

#[derive(Default)]
enum Source {
    /// The files as they are now.
    #[default]
    Saved,
    Revision(String),
    Take(edition::Files),
}

/// A take, with its recording in a file for the game to read.
struct Turn {
    take: Take,
    recording: PathBuf,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let _removed = fs::remove_file(&self.recording);
    }
}

/// The recordings of turns written so far, each of which needs a name.
static WRITTEN: AtomicU64 = AtomicU64::new(0);

fn refused(field: &str, told: impl std::fmt::Display) -> Box<dyn std::error::Error> {
    Refusal::new("invalid-arguments", format!("start: {told}"))
        .with("field", field)
        .into()
}

impl Side {
    /// A recorded turn played by the rules it was made with. Without the files that hold them, the
    /// take's pictures are all there is, and the reason is said.
    fn take(game: &Path, name: &str) -> Result<Self> {
        let (store, take) = review::named_take(game, name)?;
        let nth = WRITTEN.fetch_add(1, Ordering::Relaxed);
        let recording = game.join(format!(
            "target/.turn-{}-{nth}.thrum-rec",
            std::process::id()
        ));
        fs::create_dir_all(game.join("target"))?;
        store.write_replay(&take, &recording)?;
        let files = store.read_source(&take)?;
        // The page asks by the whole ID, which nobody reads.
        let label = take.manifest.label.as_deref();
        let called = label.unwrap_or_else(|| name.get(..8).unwrap_or(name));
        let played = if files.is_empty() {
            "its own pictures"
        } else {
            "by the rules it was made with"
        };
        Ok(Self {
            name: format!("take {called}, {played}"),
            turn: Some(Turn { take, recording }),
            files: Source::Take(files),
            set: serde_json::Map::new(),
        })
    }

    fn has_no_files(&self) -> bool {
        matches!(&self.files, Source::Take(files) if files.is_empty())
    }
}

/// The two sides that a call to `start` asks for.
fn sides(game: &Path, own: Option<&str>, beside: Option<&Value>) -> Result<(Side, Option<Side>)> {
    let mut first = match own {
        Some(name) => Side::take(game, name)?,
        None => Side {
            name: "the files as they are now".to_owned(),
            ..Side::default()
        },
    };
    if own.is_some() && first.has_no_files() {
        return Err(refused(
            "take",
            "this take keeps no files, so it can only be shown beside another game",
        ));
    }
    let Some(beside) = beside else {
        return Ok((first, None));
    };
    let set = beside["set"].as_object().cloned().unwrap_or_default();
    let mut second = match (beside["source"].as_str(), beside["take"].as_str()) {
        (Some(_), Some(_)) => {
            return Err(refused(
                "beside",
                "`beside` is a `source` or a `take`, not both",
            ));
        }
        (Some(revision), None) => Side {
            name: format!("the game at {revision}"),
            files: Source::Revision(revision.to_owned()),
            ..Side::default()
        },
        (None, Some(name)) => Side::take(game, name)?,
        (None, None) if set.is_empty() => {
            return Err(refused(
                "beside",
                "`beside` needs `set`, `source` or `take`, to say what the second version is",
            ));
        }
        (None, None) => Side {
            name: first.name.clone(),
            ..Side::default()
        },
    };
    if !set.is_empty() {
        let list: Vec<_> = set
            .iter()
            .map(|(key, value)| format!("{key} {value}"))
            .collect();
        second.name = format!("{} with {}", second.name, list.join(", "));
        second.set = set;
    }
    // The first side goes on from the world and the hands that the take holds.
    if first.turn.is_none()
        && let Some(turn) = &second.turn
    {
        let recording = turn.recording.with_extension("first");
        fs::copy(&turn.recording, &recording)?;
        first.turn = Some(Turn {
            take: turn.take.clone(),
            recording,
        });
    }
    Ok((first, Some(second)))
}

/// Hold what is to be watched against what a take read. Without the files of its game that is all
/// there is to compare with.
fn watch_readings(take: &Take, watch: &mut Watch) -> Result<()> {
    for nth in 0..watch.asks.len() {
        let readings = take.readings.iter();
        let same = readings.filter(|read| read.query == watch.asks[nth]);
        let offsets: Vec<_> = same.map(|read| read.offset).collect();
        if offsets.is_empty() {
            let mut read: Vec<_> = take
                .readings
                .iter()
                .map(|read| asked(&read.query).to_string())
                .collect();
            read.dedup();
            let instead = if read.is_empty() {
                "it read nothing. Leave out `watch` and look with `picture`".to_owned()
            } else {
                format!("only what it read can be watched: {}", read.join(", "))
            };
            return Err(refused(
                "watch",
                format!("this take keeps no files of its game, and {instead}"),
            ));
        }
        watch.read_only_at(nth, &offsets);
    }
    Ok(())
}

impl Session<'_> {
    /// Start the game, and another version of it where the call asks for one.
    pub(super) fn start(&mut self, mut input: Value) -> Result<Value> {
        let again = input.clone();
        let mut asked = |name: &str| {
            let fields = input.as_object_mut()?;
            fields.remove(name)
        };
        let (beside, take, watch) = (asked("beside"), asked("take"), asked("watch"));
        if beside.is_none() && take.is_none() {
            if watch.is_some() {
                return Err(refused(
                    "watch",
                    "`watch` compares two versions. Give `beside` too",
                ));
            }
            if let Some(marker) = asked("marker") {
                let marker = marker.as_str().unwrap_or_default().to_owned();
                let started = self.start_at(&marker, &input);
                if started.is_err() {
                    self.close_running();
                }
                return started;
            }
            return self.start_game(&input, &Purpose::default());
        }
        let alone = [
            "host",
            "join",
            "record",
            "auto_reload",
            "options",
            "tools_url",
            "marker",
        ];
        let alone = alone
            .into_iter()
            .chain(take.is_some().then_some("scene"))
            .find(|name| input.get(name).is_some_and(|value| *value != false));
        if let Some(name) = alone {
            return Err(refused(
                name,
                format!("`{name}` is for one game on its own"),
            ));
        }
        if input["target"].as_str().unwrap_or("offscreen") != "offscreen" {
            return Err(refused(
                "target",
                "two versions, and a take, run with `target` offscreen",
            ));
        }
        if crate::scene::chosen(self.game, input["folder"].as_str())?.is_some() {
            return Err(refused("folder", "an engine scene runs on its own"));
        }
        let watch = match &watch {
            None => Vec::new(),
            Some(list) => list
                .as_array()
                .into_iter()
                .flatten()
                .map(watched)
                .collect::<Result<_>>()?,
        };
        if self.running.is_some() {
            return self.start_game(&input, &Purpose::default());
        }
        let started = self.start_sides(&input, take.as_ref(), beside.as_ref(), watch, again);
        if started.is_err() {
            self.close_running();
        }
        started
    }

    fn start_sides(
        &mut self,
        input: &Value,
        take: Option<&Value>,
        beside: Option<&Value>,
        watch: Vec<Value>,
        again: Value,
    ) -> Result<Value> {
        let own = take.and_then(Value::as_str);
        let (first, second) = sides(self.game, own, beside)?;
        let mut watch = Watch::new(watch);
        let bare = second.as_ref().filter(|side| side.has_no_files());
        if let Some(turn) = bare.and_then(|side| side.turn.as_ref()) {
            watch_readings(&turn.take, &mut watch)?;
        }
        let mut names = [first.name.clone(), String::new()];
        let mut answer = self.start_side(input, &first, &mut names[0])?;
        let Some(second) = second else {
            return Ok(answer);
        };
        names[1].clone_from(&second.name);
        let other = if second.has_no_files() {
            let turn = second
                .turn
                .as_ref()
                .ok_or("a side without files is a take")?;
            Other::Pictures(Box::new(Kept {
                game: self.game.to_owned(),
                take: turn.take.clone(),
                why: "this take keeps no files of the game it was made from, so its own pictures and readings stand for it".to_owned(),
            }))
        } else {
            let mut other = Session::new(self.table, self.game, self.environment);
            other.apart = Some(if self.apart.is_some() {
                "review-beside"
            } else {
                "mcp-beside"
            });
            other.slots = self.same_saves(input)?;
            let mut input = input.clone();
            if let Some(fields) = input.as_object_mut() {
                // Each side writes to its own.
                fields.remove("slots");
            }
            other
                .start_side(&input, &second, &mut names[1])
                .map_err(|why| format!("the second version: {why}"))?;
            Other::Game(Box::new(other))
        };
        let mut both = Beside {
            other,
            names,
            watch,
            from: [0; 2],
            now: [0; 2],
            marks: None,
            turn: first.turn.is_some().then_some(again),
        };
        both.begin(self)?;
        both.learn(self)?;
        both.look(self)?;
        answer["status"] = both.call(self, "status", None, json!({}))?;
        answer["beside"] = answer["status"]["beside"].take();
        if let Some(fields) = answer["status"].as_object_mut() {
            fields.remove("beside");
        }
        self.beside = Some(Box::new(both));
        Ok(answer)
    }

    /// Start one side from its files, in its turn's world and with its own settings.
    fn start_side(&mut self, input: &Value, side: &Side, name: &mut String) -> Result<Value> {
        match &side.files {
            Source::Saved => {}
            Source::Take(files) => self.copy = Some(edition::Copy::of_files(self.game, files)?),
            Source::Revision(revision) => {
                let (copy, commit) = edition::Copy::at_revision(self.game, revision)?;
                *name = name.replacen(
                    &format!("the game at {revision}"),
                    &format!("the game at {commit}"),
                    1,
                );
                self.copy = Some(copy);
            }
        }
        let purpose = Purpose {
            turn: side.turn.as_ref().map(|turn| turn.recording.as_path()),
            ..Purpose::default()
        };
        let answer = self.start_game(input, &purpose)?;
        if let Some(turn) = &side.turn {
            let own_rules = matches!(side.files, Source::Take(_));
            let played = &answer["status"]["result"]["turn"];
            if own_rules && played["same_rules"] != true {
                return Err(Refusal::new(
                    "other-rules",
                    "the files kept with this take do not make the rules it was recorded under, so they cannot play it again",
                )
                .with("take", turn.take.id.to_hex())
                .into());
            }
            // What belongs to a screen is not in the world that the turn starts from.
            for control in turn.take.settings["controls"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if control["owner"] == "local" {
                    let local = json!({"key": control["key"], "value": control["value"]});
                    // A setting that these files no longer have changes nothing in the world.
                    let _reply = self.wire("set_setting", local)?;
                }
            }
        }
        for (key, value) in &side.set {
            self.refuse_out_of_range(key, value)?;
            let reply = self.wire("set_setting", json!({"key": key, "value": value}))?;
            if let Some(error) = reply.get("error") {
                let told = format!("`beside.set` cannot set `{key}`: {}", said(error));
                return Err(refused("beside.set", told));
            }
        }
        Ok(answer)
    }

    /// A slider holds a number to its range, and the side would be named by a value it does not have.
    fn refuse_out_of_range(&mut self, key: &str, value: &Value) -> Result<()> {
        let settings = self.wire("settings", json!({}))?;
        let rows = settings["result"]["controls"].as_array();
        let row = rows.into_iter().flatten().find(|row| row["key"] == key);
        let end = |name: &str| row.and_then(|row| row[name].as_f64());
        if let (Some(value), Some(min), Some(max)) = (value.as_f64(), end("min"), end("max"))
            && !(min..=max).contains(&value)
        {
            let told = format!("`beside.set`: `{key}` goes from {min} to {max}");
            return Err(refused("beside.set", told));
        }
        Ok(())
    }

    /// The saves that the first side started with, copied for the second to start with too.
    fn same_saves(&self, input: &Value) -> Result<Option<PathBuf>> {
        let Some(Connection::Owned(game)) = &self.running else {
            return Ok(None);
        };
        let (mut from, to) = game.saves_beside();
        if let Some(folder) = input["slots"].as_str() {
            from = self.game.join(folder);
        }
        if to.exists() {
            fs::remove_dir_all(&to)?;
        }
        for file in catalog::files(&from)? {
            let copy = to.join(file.strip_prefix(&from)?);
            fs::create_dir_all(copy.parent().ok_or("a save has no folder")?)?;
            fs::copy(&file, copy)?;
        }
        Ok(Some(to))
    }

    /// Run a tool on the side it names, or on both where it moves the game.
    pub(super) fn call_sides(&mut self, name: &str, mut input: Value) -> Result<Value> {
        let side = input
            .as_object_mut()
            .and_then(|input| input.remove("side"))
            .and_then(|side| side.as_str().map(str::to_owned));
        if matches!(name, "start" | "stop") {
            return self.call(name, input);
        }
        let Some(mut beside) = self.beside.take() else {
            if side.as_deref() == Some("b") {
                return Err(Refusal::new(
                    "no-second-version",
                    format!("{name}: one version of the game runs. `start` with `beside` runs two"),
                )
                .with("field", "side")
                .into());
            }
            return self.call(name, input);
        };
        let answer = beside.call(self, name, side.as_deref(), input);
        // A first side that ended takes the second with it. A call may also have started both anew.
        if self.running.is_some() && self.beside.is_none() {
            self.beside = Some(beside);
        }
        answer
    }
}

fn said(error: &Value) -> String {
    error
        .as_str()
        .or_else(|| error["message"].as_str())
        .map_or_else(|| error.to_string(), str::to_owned)
}

/// The first request that a side refused, and that side.
fn refused_read(replies: &[Vec<Value>; 2]) -> Option<(&'static str, &Value)> {
    SIDES.into_iter().zip(replies).find_map(|(side, replies)| {
        let error = replies.iter().find_map(|reply| reply.get("error"))?;
        Some((side, error))
    })
}

/// The refusal in either answer, with the side it came from.
fn refusal_in(replies: &[Value; 2]) -> Option<Value> {
    let nth = replies
        .iter()
        .position(|reply| reply.get("error").is_some())?;
    let mut refusal = replies[nth].clone();
    refusal["side"] = SIDES[nth].into();
    Some(refusal)
}

/// One picture with `left` and `right` in it, at their own sizes, and its size.
fn joined(left: &[u8], right: &[u8]) -> Result<(Vec<u8>, [u32; 2])> {
    let read = |png| image::load_from_memory_with_format(png, ImageFormat::Png);
    let (left, right) = (read(left)?.into_rgb8(), read(right)?.into_rgb8());
    let height = left.height().max(right.height());
    let start = left.width() + DIVIDER;
    let mut whole = RgbImage::new(start + right.width(), height);
    for (x, _, pixel) in whole.enumerate_pixels_mut() {
        if (left.width()..start).contains(&x) {
            *pixel = image::Rgb([255; 3]);
        }
    }
    imageops::replace(&mut whole, &left, 0, 0);
    imageops::replace(&mut whole, &right, start.into(), 0);
    let mut png = std::io::Cursor::new(Vec::new());
    whole.write_to(&mut png, ImageFormat::Png)?;
    Ok((png.into_inner(), whole.dimensions().into()))
}

impl Beside<'_> {
    fn call(
        &mut self,
        first: &mut Session<'_>,
        name: &str,
        side: Option<&str>,
        input: Value,
    ) -> Result<Value> {
        if name == "experiment" {
            return Err(Refusal::new(
                "two-versions",
                "experiment plays one game on its own. With two, step them with `time` and look with `picture`, or `stop` first",
            )
            .into());
        }
        if let Some(side) = side {
            if side == "a" {
                return first.call(name, input);
            }
            let Other::Game(other) = &mut self.other else {
                return Err(self.no_game(name));
            };
            if name == "trace_input" && other.copy.is_some() {
                return Err(Refusal::new(
                    "two-versions",
                    "trace_input follows the files as they are now, and this side was made from others",
                )
                .into());
            }
            return other.call(name, input);
        }
        match name {
            "time" => self.time(first, &input),
            "picture" => self.picture(first, &input),
            "reload" => self.reload(first),
            "status" => {
                let mut status = first.call(name, input)?;
                status["beside"] = self.summary(first)?;
                Ok(status)
            }
            "input" | "screen" => self.hands(first, name, input),
            _ => first.call(name, input),
        }
    }

    fn no_game(&self, name: &str) -> Box<dyn std::error::Error> {
        let Other::Pictures(kept) = &self.other else {
            return "the second version is a game".into();
        };
        Refusal::new("no-second-version", format!("{name}: {}", kept.why)).into()
    }

    /// Send the same requests to the first side, and to the second once the first has answered.
    fn send(&mut self, first: &mut Session<'_>, requests: &[Value]) -> Result<[Vec<Value>; 2]> {
        let left = first.batch(requests.to_vec())?;
        let right = match &mut self.other {
            _ if left.iter().any(|reply| reply.get("error").is_some()) => Vec::new(),
            Other::Game(other) => other
                .batch(requests.to_vec())
                .map_err(|why| format!("the second version: {why}"))?,
            Other::Pictures(_) => Vec::new(),
        };
        Ok([left, right])
    }

    /// Both sides are paused now. Count their ticks from here.
    fn begin(&mut self, first: &mut Session<'_>) -> Result<()> {
        let replies = self.send(first, &[json!({"request": "status"})])?;
        if let Some((side, error)) = refused_read(&replies) {
            return Err(format!("side {side}: {}", said(error)).into());
        }
        let [left, right] = replies;
        let tick = |replies: &[Value]| replies.first().and_then(|reply| reply["tick"].as_u64());
        let left = tick(&left).ok_or("status has no tick")?;
        self.now = [left, tick(&right).unwrap_or(left)];
        self.from = self.now;
        Ok(())
    }

    fn offset(&self, side: usize) -> u64 {
        self.now[side].saturating_sub(self.from[side])
    }

    /// Ask both what their things hold, before anything is compared.
    fn learn(&mut self, first: &mut Session<'_>) -> Result<()> {
        if self.watch.asks.is_empty() {
            return Ok(());
        }
        let replies = self.send(first, &[json!({"request": "catalog"})])?;
        let result =
            |side: usize| Some(&replies[side].first()?["result"]).filter(|told| told.is_object());
        self.watch
            .learn(result(0).zip(result(1)).map(<[_; 2]>::from));
        Ok(())
    }

    /// Read what is watched on both sides, and note it where it first differs.
    fn look(&mut self, first: &mut Session<'_>) -> Result<()> {
        if self.watch.asks.is_empty() {
            return Ok(());
        }
        let replies = self.send(first, &self.watch.asks.clone())?;
        if let Some((side, error)) = refused_read(&replies) {
            let told = format!("cannot watch that on side {side}: {}", said(error));
            return Err(refused("watch", told));
        }
        self.compare(&replies[0], &replies[1]);
        Ok(())
    }

    fn compare(&mut self, left: &[Value], right: &[Value]) {
        let answered = |replies: &[Value]| replies.iter().cloned().map(Some).collect::<Vec<_>>();
        let right = match &self.other {
            Other::Game(_) => answered(right),
            Other::Pictures(_) => self.kept_readings(),
        };
        let at = [self.now[0], self.offset(0)];
        self.watch.compare(at, [&answered(left), &right]);
    }

    /// What a take without its files read at this tick, for each thing that is watched.
    fn kept_readings(&self) -> Vec<Option<Value>> {
        let Other::Pictures(kept) = &self.other else {
            return Vec::new();
        };
        let at = self.offset(0);
        let asks = self.watch.asks.iter();
        asks.map(|query| {
            let mut readings = kept.take.readings.iter();
            let read = readings.find(|read| read.offset == at && read.query == *query)?;
            Some(json!({"result": read.value}))
        })
        .collect()
    }

    /// Step both by one tick after another. Neither starts one before the other has finished the
    /// last. Returns the first refusal.
    fn step(&mut self, first: &mut Session<'_>, ticks: u64) -> Result<Option<Value>> {
        let mut requests = vec![json!({"request": "step", "ticks": 1})];
        requests.extend(self.watch.asks.iter().cloned());
        for _ in 0..ticks {
            let [left, right] = self.send(first, &requests)?;
            let step = |replies: &[Value]| replies.first().cloned().unwrap_or_default();
            let steps = [step(&left), step(&right)];
            for (now, reply) in self.now.iter_mut().zip(&steps) {
                *now = reply["tick"].as_u64().unwrap_or(*now + 1);
            }
            if let Some(refusal) = refusal_in(&steps) {
                return Ok(Some(refusal));
            }
            self.compare(&left[1..], right.get(1..).unwrap_or_default());
        }
        Ok(None)
    }

    fn time(&mut self, first: &mut Session<'_>, input: &Value) -> Result<Value> {
        let request = match input["operation"].as_str().unwrap_or_default() {
            "step" => {
                let ticks = input["ticks"].as_u64().unwrap_or(1);
                let refused = self.step(first, ticks)?;
                return refused.map_or_else(|| self.answer(first), Ok);
            }
            "resume" => {
                return Err(Refusal::new(
                    "two-versions",
                    "two versions go on together a tick at a time, so neither runs on its own. Use `time` with `step`",
                )
                .into());
            }
            "rewind" => {
                let marks = self.marks.clone().ok_or("mark a tick first")?;
                let given = input["mark"].as_str();
                if given.is_some_and(|given| marks["a"] != given) {
                    return Err("both versions hold one mark: the last that `time` gave".into());
                }
                Some(marks)
            }
            _ => None,
        };
        let operation = input["operation"].clone();
        let ask = |side: &str| {
            let mut ask = json!({"request": operation});
            if let Some(marks) = &request {
                ask["mark"] = marks[side].clone();
            }
            ask
        };
        let left = first.batch(vec![ask("a")])?.remove(0);
        let right = match &mut self.other {
            Other::Game(other) => other.batch(vec![ask("b")])?.remove(0),
            Other::Pictures(_) => json!({}),
        };
        let replies = [left, right];
        if let Some(refusal) = refusal_in(&replies) {
            return Ok(refusal);
        }
        for (now, reply) in self.now.iter_mut().zip(&replies) {
            *now = reply["tick"].as_u64().unwrap_or(*now);
        }
        let mark = |reply: &Value| reply["result"]["mark"].clone();
        if operation == "mark" {
            self.marks = Some(json!({"a": mark(&replies[0]), "b": mark(&replies[1])}));
            self.watch.mark();
        } else if operation == "rewind" {
            self.watch.rewind(self.offset(0));
        }
        let mut answer = self.answer(first)?;
        if operation == "mark" {
            answer["result"] = json!({"mark": mark(&replies[0])});
        }
        Ok(answer)
    }

    fn answer(&mut self, first: &mut Session<'_>) -> Result<Value> {
        Ok(json!({
            "session": first.generation,
            "tick": self.now[0],
            "beside": self.summary(first)?,
        }))
    }

    /// Where both sides stand, and where they parted.
    fn summary(&mut self, first: &mut Session<'_>) -> Result<Value> {
        let replies = self.send(first, &[json!({"request": "status"})])?;
        let mut rows = json!({});
        for (nth, replies) in replies.iter().enumerate() {
            let mut row = json!({"name": self.names[nth]});
            if let Some(status) = replies.first() {
                self.now[nth] = status["tick"].as_u64().unwrap_or(self.now[nth]);
                row["tick"] = self.now[nth].into();
                row["ticks_played"] = self.offset(nth).into();
                let turn = &status["result"]["turn"];
                if !turn.is_null() {
                    row["turn"] = turn.clone();
                }
            }
            rows[SIDES[nth]] = row;
        }
        if let Other::Pictures(kept) = &self.other {
            rows["b"]["pictures_only"] = kept.why.as_str().into();
        }
        self.watch.tell(&mut rows);
        if !replies[1].is_empty() && self.offset(0) != self.offset(1) {
            rows["apart_by"] = (self.offset(0).abs_diff(self.offset(1))).into();
        }
        Ok(rows)
    }

    /// Work the controls or the screen of both, or of the first alone where the second plays a take.
    fn hands(&mut self, first: &mut Session<'_>, name: &str, mut input: Value) -> Result<Value> {
        let wants_picture = name == "screen"
            && input
                .as_object_mut()
                .and_then(|input| input.remove("picture"))
                == Some(Value::Bool(true));
        let before = self.offset(0);
        let left = first.call(name, input.clone())?;
        let right = match &mut self.other {
            Other::Game(other) if self.turn.is_none() && left.get("error").is_none() => {
                Some(other.call(name, input)?)
            }
            _ => None,
        };
        let replies = [left, right.unwrap_or_else(|| json!({}))];
        if let Some(refusal) = refusal_in(&replies) {
            return Ok(refusal);
        }
        self.begin_from_here(first)?;
        let parted = self.watch.has_parted();
        self.look(first)?;
        if !parted && self.offset(0) > before + 1 {
            // The screen's own ticks are not looked at one by one.
            self.watch.found_after(before);
        }
        let [left, right] = replies;
        let mut answer = left;
        if right.as_object().is_some_and(|fields| !fields.is_empty()) {
            answer["b"] = right["result"].clone();
        }
        if wants_picture {
            let mut picture = self.picture(first, &json!({}))?;
            if picture.get("error").is_some() {
                return Ok(picture);
            }
            answer["picture"] = picture["result"].take();
        }
        answer["beside"] = self.summary(first)?;
        Ok(answer)
    }

    /// Read both ticks again, after a call that may have moved them.
    fn begin_from_here(&mut self, first: &mut Session<'_>) -> Result<()> {
        let from = self.from;
        self.begin(first)?;
        self.from = from;
        Ok(())
    }

    fn picture(&mut self, first: &mut Session<'_>, input: &Value) -> Result<Value> {
        if input["costs"] == true {
            return Err(Refusal::new(
                "two-versions",
                "picture: `costs` are one side's. Give `side` too",
            )
            .with("field", "costs")
            .into());
        }
        if let Some(refusal) = self.step(first, input["step"].as_u64().unwrap_or(0))? {
            return Ok(refusal);
        }
        let [mut left, right] = self.send(first, &[json!({"request": "picture"})])?;
        let mut left = left.remove(0);
        if left.get("error").is_some() {
            return Ok(left);
        }
        let mut right = match right.into_iter().next() {
            Some(reply) => reply,
            None => json!({"result": self.kept_picture()?}),
        };
        if right.get("error").is_some() {
            right["side"] = "b".into();
            return Ok(right);
        }
        let png = |reply: &mut Value| -> Result<Vec<u8>> {
            let png = reply["result"]
                .as_object_mut()
                .and_then(|picture| picture.remove("png"));
            let png = png.as_ref().and_then(Value::as_str);
            Ok(STANDARD.decode(png.ok_or("the picture has no PNG")?)?)
        };
        let (whole, extent) = joined(&png(&mut left)?, &png(&mut right)?)?;
        Ok(json!({
            "session": first.generation,
            "tick": self.now[0],
            "result": {
                "left": self.names[0],
                "right": self.names[1],
                "a": left["result"],
                "b": right["result"],
                "extent": extent,
                "png": STANDARD.encode(whole),
            },
            "beside": self.summary(first)?,
        }))
    }

    /// The last picture that a take kept at or before this tick.
    fn kept_picture(&self) -> Result<Value> {
        let Other::Pictures(kept) = &self.other else {
            return Err("the second version did not answer".into());
        };
        let at = self.offset(0);
        let frames = kept.take.captures.iter();
        let frame = frames
            .filter(|frame| frame.offset <= at && frame.picture.is_some())
            .max_by_key(|frame| frame.offset)
            .ok_or("the take keeps no picture this early in its turn")?;
        let (store, _) = review::named_take(&kept.game, &kept.take.id.to_hex())?;
        let hash = frame.picture.as_ref().ok_or("a picture was found")?.hash;
        let png = store
            .read_picture(hash)?
            .ok_or("the take's picture has gone")?;
        Ok(json!({
            "newer_tick": frame.newer_tick,
            "offset": frame.offset,
            "extent": frame.extent,
            "png": STANDARD.encode(png),
        }))
    }

    /// Bring saved edits in. A recorded turn plays from its start again, by the rules as they are
    /// now, once they are known to build.
    fn reload(&mut self, first: &mut Session<'_>) -> Result<Value> {
        let mut receipt = first.call("reload", json!({}))?;
        if receipt.get("error").is_some() {
            return Ok(receipt);
        }
        if let Some(again) = self.turn.take() {
            first.close_running();
            if let Other::Game(other) = &mut self.other {
                other.close_running();
            }
            let mut answer = first.start(again)?;
            answer["reload"] = receipt;
            return Ok(answer);
        }
        let played = [self.offset(0), self.offset(1)];
        if let Other::Game(other) = &mut self.other
            && other.copy.is_none()
        {
            let second = other.call("reload", json!({}))?;
            if second.get("error").is_some() {
                receipt["b"] = second;
                return Ok(receipt);
            }
        }
        self.begin(first)?;
        for (from, played) in self.from.iter_mut().zip(played) {
            *from = from.saturating_sub(played);
        }
        self.marks = None;
        self.learn(first)?;
        receipt["beside"] = self.summary(first)?;
        Ok(receipt)
    }
}

/// The request that reads one thing to watch: a component on everything that has it, or what
/// `experiment` can read.
fn watched(value: &Value) -> Result<Value> {
    if let (Some(name), Some(1)) = (
        value["component"].as_str(),
        value.as_object().map(serde_json::Map::len),
    ) {
        return Ok(json!({
            "request": "entities",
            "group": {"by": "component", "name": name},
            "components": [name],
            // One more, to know that there are more.
            "limit": MOST_WATCHED + 1,
        }));
    }
    super::experiment::one_read(value).map_err(|why| refused("watch", why))
}

#[cfg(test)]
mod tests;
