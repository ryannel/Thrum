//! `PLAY-REVIEW` entries contributed to the tool's command table.

use std::process::ExitCode;

use serde_json::{Map, Value, json};
use thrum_review::{
    ComparedFrame, Comparison, FrameRecord, Marker, MarkerPoint, PictureStatus, Take, TakeId,
    TakeStore, Unpaired, compare, compare_frame, rule_set_to_hex,
};

use crate::{
    Result,
    command_table::{CliContext, CliEntry, CommandEntry, FORMAT, Flag, McpContext, McpEntry, Need},
    mcp::{
        arguments,
        moment::{self, Moment, thing_at},
        motion,
        schemas::{actions, choice, flag, reads, text, whole},
    },
};

use super::{replay, sent};

const FLAGS: &[Flag] = &[
    Flag::taking(
        "--label",
        "<name>",
        "List takes with this label, or name a new take",
    ),
    Flag::taking("--open", "<id|label>", "Read one take"),
    Flag::taking(
        "--replay",
        "<id|label>",
        "Play a take again and check that it matches",
    ),
    Flag::taking(
        "--mark",
        "<id|label>",
        "Write a marker that names one frame",
    ),
    Flag::taking(
        "--frame",
        "<index>",
        "With --mark or --restore, which frame, from 0",
    ),
    Flag::taking(
        "--point",
        "<x>,<y>",
        "With --mark, a point as shares of the picture",
    ),
    Flag::taking(
        "--resolve",
        "<marker>",
        "Find the frame that a marker names",
    ),
    Flag::taking(
        "--record",
        "fixed|realtime",
        "Record a new take from a fresh game",
    ),
    Flag::taking("--ticks", "<1-120>", "With --record fixed, how many ticks"),
    Flag::taking(
        "--frames",
        "<1-600>",
        "With --record realtime, how many frames",
    ),
    Flag::taking(
        "--duration-ms",
        "<1-10000>",
        "With --record realtime, how long",
    ),
    Flag::taking(
        "--rate",
        "<1-240>",
        "With --record realtime, frames a second (default 60)",
    ),
    Flag::taking(
        "--set",
        "<key>=<value>",
        "With --record, a setting to use. Repeatable",
    ),
    Flag::taking(
        "--action",
        "<json>",
        "With --record, one input to play. Repeatable",
    ),
    Flag::taking(
        "--read",
        "<json>",
        "A resource or entity to read beside the frames. Repeatable",
    ),
    Flag::new("--pin", "Keep the new take when the store is full"),
    Flag::new(
        "--keep",
        "Keep what was just played in the open game, and print its marker",
    ),
    Flag::taking(
        "--seconds",
        "<1-300>",
        "With --keep, how much of it (default 30)",
    ),
    Flag::taking(
        "--pack",
        "<marker>",
        "Write one small file that plays up to a marked moment",
    ),
    Flag::taking("--out", "<file>", "With --pack, the file to write"),
    Flag::taking(
        "--unpack",
        "<file>",
        "Add a play that somebody sent to this project's takes",
    ),
    Flag::taking("--compare", "<id|label>", "Compare this take with another"),
    Flag::taking("--with", "<id|label>", "With --compare, the other take"),
    Flag::taking(
        "--offset",
        "<ticks>",
        "With --compare, ticks from the start",
    ),
    Flag::taking(
        "--fraction",
        "<0-1>",
        "With --compare, how far to the next tick",
    ),
    Flag::taking(
        "--restore",
        "<marker|id|label>",
        "Bring a frame back as a paused live world",
    ),
    Flag::taking(
        "--target",
        "offscreen|chrome-webgpu|attach",
        "Where to run it",
    ),
    FORMAT,
];

const OPERATIONS: &[&str] = &[
    "list", "open", "replay", "record", "compare", "mark", "resolve", "restore", "keep", "pack",
    "unpack",
];

/// What the `takes` tool takes, one shape for all its operations.
fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "operation": choice("Default list. open reads one, replay checks it. record makes one in a fresh game. mark names a frame, resolve reads a marker, restore replays to it. keep takes what was just played. pack writes a file to send, unpack reads one.", OPERATIONS),
            "take": text("A take's ID or label."),
            "label": text("A take's label, or the new take's."),
            "target": choice("Default offscreen. attach records a paused `thrum run`, fixed mode only.",
                &["offscreen", "chrome-webgpu", "attach"]),
            "frame": whole("With mark or restore, the frame's index.", 0, None),
            "point": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2,
                "description": "With mark, [x, y] as shares of the picture."},
            "marker": text("The marker to resolve, restore or pack."),
            "mode": choice("fixed pictures every tick, for ticks. realtime films the clock, for frames or duration_ms.",
                &["fixed", "realtime"]),
            "ticks": whole("With fixed, how many ticks.", 1, Some(motion::MOST_TICKS)),
            "frames": whole("With realtime, how many frames.", 1, Some(motion::MOST_FRAMES.into())),
            "duration_ms": whole("With realtime, how long.", 1, Some(motion::MOST_MS.into())),
            "rate": whole("With realtime offscreen, frames a second. Default 60.", 1, Some(motion::MOST_RATE.into())),
            "settings": {"type": "object", "additionalProperties": true,
                "description": "With record, settings by key."},
            "actions": actions("With record, input to play."),
            "read": reads("With record or restore, what to read."),
            "seconds": whole("With keep. Default 30.", 1, Some(moment::MOST_SECONDS)),
            "file": text("For pack or unpack."),
            "pin": flag("With record or keep, never drop it."),
            "with": text("With compare, the other take."),
            "offset": whole("With compare, ticks from each take's start.", 0, None),
            "fraction": {"type": "number", "minimum": 0, "maximum": 1,
                "description": "With compare, how far to the next tick. Default 1."}
        },
        "additionalProperties": false
    })
}

const NEEDS: &[Need] = &[
    Need {
        field: "operation",
        value: "record",
        needs: &["mode"],
    },
    Need {
        field: "operation",
        value: "compare",
        needs: &["with", "offset"],
    },
    Need {
        field: "operation",
        value: "resolve",
        needs: &["marker"],
    },
    Need {
        field: "operation",
        value: "pack",
        needs: &["marker"],
    },
    Need {
        field: "operation",
        value: "unpack",
        needs: &["file"],
    },
    Need {
        field: "mode",
        value: "fixed",
        needs: &["ticks"],
    },
];

pub(crate) fn entries() -> Vec<CommandEntry> {
    vec![CommandEntry::both(
        "takes",
        CliEntry::new(
            "Keep, compare, replay and mark recorded turns of this game.",
            FLAGS,
            &[
                "thrum takes [--label <name>|--open <id|label>|--replay <id|label>] [--target offscreen|chrome-webgpu] [--message-format text|json]",
                "thrum takes --mark <id|label> [--frame <index>] [--point <x>,<y>] | --resolve <marker>",
                "thrum takes --record fixed --ticks <1-120> | --record realtime [--frames <1-600>] [--duration-ms <1-10000>] [--rate <1-240>]",
                "    [--set <key>=<value>]... [--action <json>]... [--read <json>]... [--label <name>] [--pin] [--target offscreen|chrome-webgpu|attach]",
                "thrum takes --keep [--seconds <1-300>] [--label <name>] [--pin]",
                "thrum takes --pack <marker> [--out <file>] | --unpack <file>",
                "thrum takes --compare <id|label> --with <id|label> --offset <ticks> [--fraction <0-1>]",
                "thrum takes --restore <marker|id|label> [--frame <index>] [--read <json>]... [--target offscreen|chrome-webgpu]",
            ],
            run_cli,
        ),
        tool(),
    )]
}

fn tool() -> McpEntry {
    McpEntry::new(
        "Recorded turns of this project, to compare, mark or restore, and play to keep or send.",
        schema(),
        run_mcp,
    )
    .with_needs(NEEDS)
    .seldom()
}

fn run_mcp(context: &McpContext<'_>, arguments: &Value) -> Result<Value> {
    // The store would otherwise be made in whatever folder this is.
    crate::metadata::game_folder(context.directory)?;
    let operation = arguments["operation"].as_str().unwrap_or("list");
    match operation {
        "list" => list_takes(context.directory, arguments["label"].as_str()),
        "open" => open_take(
            context.directory,
            arguments["take"].as_str(),
            arguments["label"].as_str(),
        ),
        "replay" => {
            let target = arguments["target"].as_str().unwrap_or("offscreen");
            replay::replay_take(
                context.directory,
                context.environment,
                arguments["take"].as_str(),
                arguments["label"].as_str(),
                target,
            )
        }
        "mark" => {
            let frame = match &arguments["frame"] {
                Value::Null => None,
                given => Some(frame_index(&given.to_string())?),
            };
            let point = match &arguments["point"] {
                Value::Null => None,
                given => Some(point(given)?),
            };
            mark(
                context.directory,
                arguments["take"].as_str(),
                arguments["label"].as_str(),
                frame,
                point,
            )
        }
        "resolve" => resolve(
            context.directory,
            arguments["marker"]
                .as_str()
                .ok_or("supply the pasted `marker`")?,
        ),
        "keep" => moment::keep_from(
            context.directory,
            context.environment,
            None,
            &Moment::of(arguments),
            |_| false,
        ),
        "pack" => sent::pack(
            context.directory,
            arguments["marker"]
                .as_str()
                .ok_or("supply the pasted `marker`")?,
            arguments["file"].as_str(),
        ),
        "unpack" => sent::unpack(
            context.directory,
            arguments["file"].as_str().ok_or("supply the `file`")?,
        ),
        "record" => motion::record(context.directory, context.environment, arguments),
        "compare" => compare_takes(
            context.directory,
            arguments["take"]
                .as_str()
                .or(arguments["label"].as_str())
                .ok_or("supply `take`, an identity or a label")?,
            arguments["with"]
                .as_str()
                .ok_or("supply `with`, the other take's identity or label")?,
            arguments["offset"]
                .as_u64()
                .ok_or("supply `offset`, in ticks from the turn's start")?,
            fraction(&arguments["fraction"])?,
        ),
        "restore" => {
            let selected = select(
                context.directory,
                arguments["marker"]
                    .as_str()
                    .or(arguments["take"].as_str())
                    .or(arguments["label"].as_str())
                    .ok_or("supply the pasted `marker`, or a `take` and its `frame`")?,
                match &arguments["frame"] {
                    Value::Null => None,
                    given => Some(frame_index(&given.to_string())?),
                },
            )?;
            replay::restore(
                context.directory,
                context.environment,
                &selected,
                arguments["target"].as_str().unwrap_or("offscreen"),
                &motion::reads(&arguments["read"])?,
            )
        }
        other => Err(format!(
            "unknown takes operation `{other}`; choose list, open, record, compare, replay, mark, resolve, restore, keep, pack or unpack"
        ).into()),
    }
}

/// What the flags ask for, gathered as the MCP tool's arguments so that both go through one
/// reader.
#[derive(Default)]
struct Asked {
    arguments: Map<String, Value>,
    /// A flag that only a recording, comparison or restore reads.
    motion: Option<String>,
}

impl Asked {
    fn put(&mut self, name: &str, value: impl Into<Value>) {
        self.arguments.insert(name.to_owned(), value.into());
    }

    fn push(&mut self, name: &str, item: Value) {
        let list = self.arguments.entry(name).or_insert_with(|| json!([]));
        list.as_array_mut().expect("a list").push(item);
    }

    fn operation(&self) -> &str {
        self.arguments
            .get("operation")
            .and_then(Value::as_str)
            .unwrap_or("list")
    }

    fn operate(&mut self, name: &str) -> Result<()> {
        if self.arguments.contains_key("operation") {
            return Err(format!("--{} and --{name} are two commands", self.operation()).into());
        }
        self.put("operation", name);
        Ok(())
    }

    /// Start an operation on one take, named by its identity or its label.
    fn on_take(&mut self, name: &str, selector: &str) -> Result<()> {
        self.operate(name)?;
        let by = if TakeId::from_hex(selector).is_some() {
            "take"
        } else {
            "label"
        };
        self.put(by, selector);
        Ok(())
    }

    fn read(args: &[String]) -> Result<Self> {
        let mut asked = Self::default();
        let mut args = args.iter();
        let mut label = None;
        let (mut pins, mut out) = (false, false);
        while let Some(flag) = args.next() {
            let flag = flag.as_str();
            if flag == "--pin" {
                asked.put("pin", true);
                pins = true;
                continue;
            }
            if flag == "--keep" {
                asked.operate("keep")?;
                continue;
            }
            // The tool reads the format itself, so here it is only a value to step over.
            if let Some(format) = flag.strip_prefix("--message-format=") {
                known_format(format)?;
                continue;
            }
            if !FLAGS.iter().any(|known| known.name == flag) {
                return Err(format!("unexpected argument `{flag}`").into());
            }
            let value = args
                .next()
                .ok_or_else(|| format!("missing value for {flag}"))?;
            match flag {
                "--message-format" => known_format(value)?,
                "--label" => label = Some(value.as_str()),
                "--open" => asked.on_take("open", value)?,
                "--replay" => asked.on_take("replay", value)?,
                "--mark" => asked.on_take("mark", value)?,
                "--target" => asked.put("target", value.as_str()),
                "--frame" => asked.put("frame", frame_index(value)?),
                "--point" => asked.put("point", json!(value.parse::<MarkerPoint>()?.share())),
                "--resolve" | "--restore" => {
                    asked.operate(&flag[2..])?;
                    asked.put("marker", value.as_str());
                }
                "--pack" => {
                    asked.operate("pack")?;
                    asked.put("marker", value.as_str());
                }
                "--unpack" => {
                    asked.operate("unpack")?;
                    asked.put("file", value.as_str());
                }
                "--out" => {
                    out = true;
                    asked.put("file", value.as_str());
                }
                "--record" => {
                    asked.operate("record")?;
                    asked.put("mode", value.as_str());
                }
                "--compare" => {
                    asked.operate("compare")?;
                    asked.put("take", value.as_str());
                }
                "--seconds" => asked.motion_flag(flag, value)?,
                _ => {
                    asked.motion_flag(flag, value)?;
                    asked.motion = Some(flag.to_owned());
                }
            }
        }
        if let Some(label) = label {
            if !matches!(asked.operation(), "list" | "record" | "keep") {
                return Err(
                    "--label goes with --record or --keep, or lists the takes that have it".into(),
                );
            }
            asked.put("label", label);
        }
        if pins && !matches!(asked.operation(), "record" | "keep") {
            return Err("--pin goes with --record or --keep".into());
        }
        if out && asked.operation() != "pack" {
            return Err("--out goes with --pack".into());
        }
        asked.placed()?;
        Ok(asked)
    }

    /// The flags of `--record`, `--compare` and `--restore`.
    fn motion_flag(&mut self, flag: &str, value: &str) -> Result<()> {
        let parsed = || serde_json::from_str::<Value>(value).map_err(|e| format!("{flag}: {e}"));
        match flag {
            "--with" => self.put("with", value),
            "--fraction" => self.put("fraction", parsed()?),
            "--action" => self.push("actions", parsed()?),
            "--read" => self.push("read", parsed()?),
            "--set" => {
                let (key, value) = value
                    .split_once('=')
                    .ok_or("--set is written <key>=<value>")?;
                // A bare word is text, so a choice needs no quotes.
                let value = serde_json::from_str(value).unwrap_or_else(|_| value.to_owned().into());
                let settings = self
                    .arguments
                    .entry("settings")
                    .or_insert_with(|| json!({}));
                settings[key] = value;
            }
            number => {
                let count: u64 = value
                    .parse()
                    .map_err(|_| format!("{number} needs a whole number"))?;
                self.put(&number[2..].replace('-', "_"), count);
            }
        }
        Ok(())
    }

    /// Refuse a flag that the operation would leave unread.
    fn placed(&self) -> Result<()> {
        let operation = self.operation();
        if self.arguments.contains_key("point") && operation != "mark" {
            return Err("--point goes with --mark".into());
        }
        if self.arguments.contains_key("frame") && !matches!(operation, "mark" | "restore") {
            return Err("--frame goes with --mark or --restore".into());
        }
        if self.arguments.contains_key("seconds") && operation != "keep" {
            return Err("--seconds goes with --keep".into());
        }
        match &self.motion {
            Some(flag) if !matches!(operation, "record" | "compare" | "restore") => {
                Err(format!("{flag} goes with --record, --compare or --restore").into())
            }
            _ => Ok(()),
        }
    }
}

fn run_cli(context: &mut CliContext<'_>, args: &[String]) -> ExitCode {
    let asked = match Asked::read(args) {
        Ok(asked) => asked,
        Err(error) => return context.misread(&error.to_string()),
    };
    let mark = matches!(asked.operation(), "mark" | "keep");
    let told = asked.operation() == "unpack";
    let asked = Value::Object(asked.arguments);
    if let Err(refusal) = arguments::check("takes", &tool(), &asked) {
        return context.refuse(&refusal.misread());
    }
    let place = McpContext {
        directory: context.directory,
        environment: context.environment,
    };
    match run_mcp(&place, &asked) {
        Ok(value) => {
            let text = if let Some(takes) = value["takes"].as_array() {
                takes.iter().map(listed).collect()
            } else if let Some(file) = value["file"].as_str() {
                format!("{file}\n{}", value["says"].as_str().unwrap_or_default())
            } else if let (true, Some(says)) = (told, value["says"].as_str()) {
                format!("{says}\n{}", value["marker"].as_str().unwrap_or_default())
            } else if mark {
                // The line on its own, ready to copy or pipe.
                value["marker"].as_str().unwrap_or_default().to_owned()
            } else {
                value.to_string()
            };
            context.answer(&value, &text)
        }
        Err(error) => context.refuse(error.as_ref()),
    }
}

/// A take's line in the list.
fn listed(take: &Value) -> String {
    let id = take["id"].as_str().unwrap_or_default();
    let pin = if take["pinned"] == true {
        "pinned"
    } else {
        "unpinned"
    };
    let label = take["label"].as_str().unwrap_or("-");
    let mode = take["mode"].as_str().unwrap_or_default();
    format!("{id}  {pin}  {mode}  {label}\n")
}

fn known_format(format: &str) -> Result<()> {
    if matches!(format, "text" | "json") {
        Ok(())
    } else {
        Err(format!("unsupported message format `{format}`. Use text or json").into())
    }
}

fn split_selector(selector: &str) -> (Option<&str>, Option<&str>) {
    if TakeId::from_hex(selector).is_some() {
        (Some(selector), None)
    } else {
        (None, Some(selector))
    }
}

pub(super) fn resolve_take_id(
    store: &TakeStore,
    take: Option<&str>,
    label: Option<&str>,
) -> Result<TakeId> {
    if let Some(hex) = take {
        return TakeId::from_hex(hex)
            .ok_or_else(|| format!("invalid take identity `{hex}`").into());
    }
    if let Some(label) = label {
        let matches = store.find_by_label(label)?;
        return matches
            .last()
            .map(|summary| summary.id)
            .ok_or_else(|| format!("no retained take with label `{label}`").into());
    }
    Err("specify a take identity (`take`) or `label`".into())
}

/// Open the take a caller names by its identity or its label. Of several with one label it is the
/// last.
pub(crate) fn named_take(project_dir: &std::path::Path, name: &str) -> Result<(TakeStore, Take)> {
    let store = TakeStore::open_project(project_dir)?;
    let (id, label) = match TakeId::from_hex(name) {
        Some(_) => (Some(name), None),
        None => (None, Some(name)),
    };
    let take = store.open_take(resolve_take_id(&store, id, label)?)?;
    Ok((store, take))
}

fn list_takes(project_dir: &std::path::Path, label: Option<&str>) -> Result<Value> {
    let store = TakeStore::open_project(project_dir)?;
    let takes = match label {
        Some(lbl) => store.find_by_label(lbl)?,
        None => store.list_takes()?,
    };
    let stored_bytes = store.stored_bytes()?;
    Ok(json!({
        "project_id": store.project_id().as_str(),
        "budget_bytes": store.budget_bytes(),
        "stored_bytes": stored_bytes,
        "takes": takes,
    }))
}

fn open_take(
    project_dir: &std::path::Path,
    take_hex: Option<&str>,
    label: Option<&str>,
) -> Result<Value> {
    let store = TakeStore::open_project(project_dir)?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id)?;
    let recording = store.open_recording(&take)?;
    let digests: Vec<Value> = recording
        .digests()
        .map(|(tick, digest)| json!({"tick": tick, "digest": format!("{digest:016x}")}))
        .collect();
    Ok(take_to_json(&take, recording.first_tick(), &digests))
}

/// One frame of one opened take, chosen by a marker or by a take and a frame index.
pub(super) struct Selected {
    pub(super) take: Take,
    pub(super) frame: FrameRecord,
    pub(super) marker: String,
}

fn select(project_dir: &std::path::Path, chosen: &str, frame: Option<u32>) -> Result<Selected> {
    let store = TakeStore::open_project(project_dir)?;
    let marker: Marker = if chosen.trim_start().starts_with("thrum") && chosen.contains(':') {
        if frame.is_some() {
            return Err("a marker already names its frame".into());
        }
        chosen.parse()?
    } else {
        let (id, label) = split_selector(chosen);
        let id = resolve_take_id(&store, id, label)?;
        let take = store.open_take(id)?;
        Marker::for_frame(&take, one_frame(&take, frame)?, None)?
    };
    let found = store.resolve(&marker)?;
    Ok(Selected {
        take: found.take,
        frame: found.frame,
        marker: marker.to_string(),
    })
}

/// The frame asked for, or the only one there is.
fn one_frame(take: &Take, frame: Option<u32>) -> Result<u32> {
    match (frame, take.captures.as_slice()) {
        (Some(frame), _) => Ok(frame),
        (None, [only]) => Ok(only.frame_index),
        (None, frames) => Err(format!(
            "take {} holds {} frames; choose one with `frame`, counting from 0",
            take.id,
            frames.len()
        )
        .into()),
    }
}

/// What a new motion take holds, without a row for every frame.
pub(crate) fn summary(project_dir: &std::path::Path, id: TakeId) -> Result<Value> {
    let store = TakeStore::open_project(project_dir)?;
    let take = store.open_take(id)?;
    let mut frames = captures_to_json(&take);
    let count = frames.len();
    let last = frames.pop();
    let first = if count > 1 {
        frames.swap_remove(0)
    } else {
        json!(last)
    };
    Ok(json!({
        "sequence": take.manifest.sequence,
        "rule_set_identity": rule_set_to_hex(take.rule_set),
        "start_tick": take.start_state.tick,
        "frame_count": count,
        "first_frame": first,
        "last_frame": last,
        "readings": take.readings.iter().filter(|reading| {
            take.captures.last().is_some_and(|frame| frame.newer_tick == reading.tick)
        }).collect::<Vec<_>>(),
    }))
}

fn fraction(value: &Value) -> Result<f64> {
    match value {
        Value::Null => Ok(1.0),
        given => given
            .as_f64()
            .filter(|share| (0.0..=1.0).contains(share))
            .ok_or_else(|| "`fraction` is a number from 0 through 1".into()),
    }
}

fn compare_takes(
    project_dir: &std::path::Path,
    before: &str,
    after: &str,
    offset: u64,
    fraction: f64,
) -> Result<Value> {
    let store = TakeStore::open_project(project_dir)?;
    let open = |selector: &str| -> Result<Take> {
        let (id, label) = split_selector(selector);
        let id = resolve_take_id(&store, id, label)?;
        Ok(store.open_take(id)?)
    };
    let (before, after) = (open(before)?, open(after)?);
    let mut answer = comparison_to_json(&compare(&before, &after, offset, fraction));
    answer["offset"] = offset.into();
    answer["fraction"] = fraction.into();
    for (side, take) in [("before", &before), ("after", &after)] {
        let index = answer[side]["frame_index"].as_u64();
        let row = captures_to_json(take)
            .into_iter()
            .find(|row| row["frame_index"].as_u64() == index);
        answer[side] = json!({
            "take": take.id.to_hex(),
            "label": take.label,
            "sequence": take.manifest.sequence,
            "start_tick": take.start_state.tick,
            "frame": row,
        });
    }
    Ok(answer)
}

/// Whether two frames pair, the frames themselves by index, and why not when they don't.
pub(super) fn comparison_to_json(found: &Comparison) -> Value {
    let side = |frame: &Option<ComparedFrame>| {
        frame
            .as_ref()
            .map(|side| json!({"take": side.take.to_hex(), "frame_index": side.frame.frame_index}))
    };
    json!({
        "paired": found.unpaired.is_none(),
        "reason": found.unpaired.as_ref().map(ToString::to_string),
        "reason_code": found.unpaired.as_ref().map(Unpaired::code),
        "pixels_changed": found.pixels_changed,
        "before": side(&found.before),
        "after": side(&found.after),
    })
}

/// Every frame of `before`, beside where `after` is at the same moment.
pub(super) fn compare_every_frame(before: &Take, after: &Take) -> Vec<Value> {
    before
        .captures
        .iter()
        .map(|frame| comparison_to_json(&compare_frame(before, frame, after)))
        .collect()
}

fn take_to_json(take: &Take, recording_first_tick: u64, digests: &[Value]) -> Value {
    let captures = captures_to_json(take);

    json!({
        "id": take.id.to_hex(),
        "project_id": take.project_id.as_str(),
        "label": take.label,
        "pinned": take.pinned,
        "build": take.build,
        "rule_set_identity": rule_set_to_hex(take.rule_set),
        "content": take.content,
        "settings": take.settings,
        "start": {
            "kind": take.start_state.kind,
            "tick": take.start_state.tick,
            "digest": format!("{:016x}", take.start_state.digest),
            "bytes_len": take.start_state.bytes.len(),
        },
        "seed": take.seed,
        "sequence": take.manifest.sequence,
        "recording": {
            "first_tick": recording_first_tick,
            "digests": digests,
        },
        "events": take.events,
        "readings": take.readings,
        "captures": captures,
    })
}

/// Every frame of a take, each with the marker that names it.
pub(super) fn captures_to_json(take: &Take) -> Vec<Value> {
    take.captures
        .iter()
        .zip(&take.picture_statuses)
        .map(|(frame, status)| {
            let mut row = frame_to_json(frame, status);
            row["marker"] = Marker::for_frame(take, frame.frame_index, None)
                .map_or(Value::Null, |marker| marker.to_string().into());
            row
        })
        .collect()
}

fn frame_to_json(frame: &FrameRecord, status: &PictureStatus) -> Value {
    let picture = match status {
        PictureStatus::None => Value::Null,
        PictureStatus::Available { reference } => json!({
            "status": "available",
            "hash": reference.hash.to_hex(),
            "sha256": reference.sha256,
            "mime": reference.mime,
        }),
        PictureStatus::Unavailable { reference } => json!({
            "status": "unavailable",
            "hash": reference.hash.to_hex(),
            "sha256": reference.sha256,
            "mime": reference.mime,
        }),
    };
    json!({
        "frame_index": frame.frame_index,
        "offset": frame.offset,
        "capture": frame.capture,
        "older_tick": frame.older_tick,
        "newer_tick": frame.newer_tick,
        "fraction": frame.fraction,
        "drawn_publication": frame.drawn_publication,
        "view": frame.view,
        "extent": frame.extent,
        "camera": frame.camera,
        "elapsed_ms": frame.elapsed_ms,
        "picture": picture,
    })
}

fn frame_index(text: &str) -> Result<u32> {
    text.parse()
        .map_err(|_| format!("`{text}` is not a frame index").into())
}

pub(super) fn point(value: &Value) -> Result<MarkerPoint> {
    let shares = value.as_array().filter(|pair| pair.len() == 2);
    let at = |index: usize| shares.and_then(|pair| pair[index].as_f64());
    let (Some(x), Some(y)) = (at(0), at(1)) else {
        return Err("a point is [x, y], each a share from 0 through 1".into());
    };
    Ok(MarkerPoint::new(x, y)?)
}

/// Write the marker of one retained frame. The command, `thrum mcp` and the tools page all come
/// here, so they give the same text.
pub(super) fn mark(
    project_dir: &std::path::Path,
    take_hex: Option<&str>,
    label: Option<&str>,
    frame: Option<u32>,
    point: Option<MarkerPoint>,
) -> Result<Value> {
    let store = TakeStore::open_project(project_dir)?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id)?;
    let frame = one_frame(&take, frame)?;
    let marker = Marker::for_frame(&take, frame, point)?;
    Ok(json!({
        "marker": marker.to_string(),
        "take_id": id.to_hex(),
        "frame_index": frame,
        "tick": marker.tick,
        "fraction": marker.fraction,
        "point": marker.point.map(MarkerPoint::share),
    }))
}

fn resolve(project_dir: &std::path::Path, text: &str) -> Result<Value> {
    let marker: Marker = text.parse()?;
    let store = TakeStore::open_project(project_dir)?;
    let found = store.resolve(&marker)?;
    let mut frame = frame_to_json(&found.frame, &found.picture);
    if let PictureStatus::Available { reference } = &found.picture {
        frame["picture"]["path"] = store
            .picture_path(reference.hash)
            .display()
            .to_string()
            .into();
    }
    Ok(json!({
        "marker": marker.to_string(),
        "project_id": found.take.project_id.as_str(),
        "take": {
            "id": found.take.id.to_hex(),
            "label": found.take.label,
            "pinned": found.take.pinned,
            "build": found.take.build,
            "rule_set_identity": rule_set_to_hex(found.take.rule_set),
            "seed": found.take.seed,
            "start_tick": found.take.start_state.tick,
            "sequence": found.take.manifest.sequence,
        },
        "frame": frame,
        "point": found.point.map(|point| json!({
            "share": point.share,
            "pixel": point.pixel,
            "object": thing_at(&found.take.events, marker.point),
        })),
        "pointed": thing_at(&found.take.events, None),
    }))
}
