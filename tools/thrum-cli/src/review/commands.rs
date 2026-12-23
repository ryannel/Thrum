//! `PLAY-REVIEW` entries contributed to the tool's command table.

use std::process::ExitCode;

use serde_json::{Value, json};
use thrum_review::{
    ComparedFrame, Comparison, FrameRecord, Marker, MarkerPoint, PictureStatus, ReviewError, Take,
    TakeId, TakeStore, Unpaired, compare, compare_frame, rule_set_to_hex,
};

use crate::{
    command_table::{CliContext, CliEntry, CommandEntry, FORMAT, Flag, McpContext, McpEntry, Need},
    mcp::{
        motion,
        schemas::{actions, choice, flag, text, whole},
    },
};

use super::replay;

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
        "--tick-hz",
        "<rate>",
        "The game's ticks a second, when it cannot be read",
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
    "list", "open", "replay", "record", "compare", "mark", "resolve", "restore",
];

/// What the `takes` tool takes, one shape for all its operations.
fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "operation": choice("list (default) names the takes. open and replay read and check one. record makes one from a fresh game and needs mode. compare needs take, with and offset. mark names a frame, resolve finds the frame a marker names, restore replays to it.", OPERATIONS),
            "take": text("A take's ID, or for compare its label."),
            "label": text("A take's label. With record, the new take's name."),
            "target": choice("Where the game runs. Default offscreen. attach records a paused `thrum run`, fixed mode only.",
                &["offscreen", "chrome-webgpu", "attach"]),
            "frame": whole("With mark or restore, the frame's index.", 0, Some(u64::from(u32::MAX))),
            "point": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2,
                "description": "With mark, a point [x, y] as shares of the picture."},
            "marker": text("The marker line to resolve or restore."),
            "mode": choice("fixed pictures every tick and needs ticks. realtime captures the game's clock and needs frames or duration_ms.",
                &["fixed", "realtime"]),
            "ticks": whole("With mode fixed, how many ticks.", 1, Some(motion::MOST_TICKS)),
            "frames": whole("With mode realtime, how many frames.", 1, Some(motion::MOST_FRAMES.into())),
            "duration_ms": whole("With mode realtime, how long.", 1, Some(motion::MOST_MS.into())),
            "tick_hz": whole("The game's ticks a second, when it cannot be read.", 1, Some(1000)),
            "settings": {"type": "object", "additionalProperties": true,
                "description": "With record, setting keys from `catalog` and the values to use."},
            "actions": actions("With record, input to play."),
            "read": {"type": ["object", "array"],
                "description": "With record or restore, what to read beside each frame: {resource, field} or {entity, components, field}, or a list of up to 8."},
            "pin": flag("With record, keep the take when the store is full."),
            "with": text("With compare, the other take's ID or label."),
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
                "thrum takes --record fixed --ticks <1-120> | --record realtime [--frames <1-600>] [--duration-ms <1-10000>] [--tick-hz <rate>]",
                "    [--set <key>=<value>]... [--action <json>]... [--read <json>]... [--label <name>] [--pin] [--target offscreen|chrome-webgpu|attach]",
                "thrum takes --compare <id|label> --with <id|label> --offset <ticks> [--fraction <0-1>]",
                "thrum takes --restore <marker|id|label> [--frame <index>] [--read <json>]... [--target offscreen|chrome-webgpu]",
            ],
            run_cli,
        ),
        McpEntry::new(
            "Recorded turns kept in this project: list, open, replay, record, compare, mark a frame, and restore one as a paused live world.",
            schema(),
            run_mcp,
        )
        .with_needs(NEEDS),
    )]
}

fn run_mcp(context: &McpContext<'_>, arguments: &Value) -> Result<Value, String> {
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
        "record" => motion::record(context.directory, context.environment, arguments)
            .map_err(|e| open_elsewhere(e.to_string(), "record it with target `attach`")),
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
                &motion::reads(&arguments["read"]).map_err(|e| e.to_string())?,
            )
            .map_err(|e| open_elsewhere(e, "`resolve` the marker, which needs no game"))
        }
        other => Err(format!(
            "unknown takes operation `{other}`; choose list, open, record, compare, replay, mark, resolve or restore"
        )),
    }
}

/// The flags of `--record`, `--compare` and `--restore`, gathered as the MCP tool's arguments so
/// that both go through one reader.
fn motion_flag(asked: &mut Value, flag: &str, value: &str) -> Result<(), String> {
    let number = || {
        value
            .parse::<u64>()
            .map(Value::from)
            .map_err(|_| format!("{flag} needs a whole number"))
    };
    let parsed = || serde_json::from_str::<Value>(value).map_err(|e| format!("{flag}: {e}"));
    let push = |list: &mut Value, item: Value| {
        if list.is_null() {
            *list = json!([]);
        }
        list.as_array_mut().expect("a list").push(item);
    };
    match flag {
        "--record" => asked["mode"] = value.into(),
        "--with" => asked["with"] = value.into(),
        "--ticks" => asked["ticks"] = number()?,
        "--frames" => asked["frames"] = number()?,
        "--duration-ms" => asked["duration_ms"] = number()?,
        "--tick-hz" => asked["tick_hz"] = number()?,
        "--offset" => asked["offset"] = number()?,
        "--fraction" => asked["fraction"] = parsed()?,
        "--action" => push(&mut asked["actions"], parsed()?),
        "--read" => push(&mut asked["read"], parsed()?),
        "--set" => {
            let (key, value) = value
                .split_once('=')
                .ok_or("--set is written <key>=<value>")?;
            // A bare word is text, so a choice needs no quotes.
            asked["settings"][key] =
                serde_json::from_str(value).unwrap_or_else(|_| value.to_owned().into());
        }
        other => return Err(format!("unexpected argument `{other}`")),
    }
    Ok(())
}

fn run_cli(context: &mut CliContext<'_>, args: &[String]) -> ExitCode {
    let mut label: Option<&str> = None;
    let mut open_selector: Option<&str> = None;
    let mut replay_selector: Option<&str> = None;
    let mut mark_selector: Option<&str> = None;
    let mut marker: Option<&str> = None;
    let mut frame: Option<u32> = None;
    let mut point: Option<MarkerPoint> = None;
    let mut target = "offscreen";
    let mut operation: Option<&str> = None;
    let mut asked = json!({});
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<&str, String> {
            *idx += 1;
            args.get(*idx)
                .map(String::as_str)
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        let parsed = match arg {
            "--label" => next(&mut index, "--label").map(|v| label = Some(v)),
            "--open" => next(&mut index, "--open").map(|v| open_selector = Some(v)),
            "--replay" => next(&mut index, "--replay").map(|v| replay_selector = Some(v)),
            "--mark" => next(&mut index, "--mark").map(|v| mark_selector = Some(v)),
            "--resolve" => next(&mut index, "--resolve").map(|v| marker = Some(v)),
            "--frame" => next(&mut index, "--frame")
                .and_then(frame_index)
                .map(|v| frame = Some(v)),
            "--point" => next(&mut index, "--point")
                .and_then(|v| v.parse().map_err(|e: ReviewError| e.to_string()))
                .map(|v| point = Some(v)),
            "--target" => next(&mut index, "--target").map(|v| target = v),
            "--pin" => {
                asked["pin"] = true.into();
                Ok(())
            }
            "--compare" => next(&mut index, "--compare").map(|v| {
                operation = Some("compare");
                asked["take"] = v.into();
            }),
            "--restore" => next(&mut index, "--restore").map(|v| {
                operation = Some("restore");
                asked["marker"] = v.into();
            }),
            "--record" | "--with" | "--ticks" | "--frames" | "--duration-ms" | "--tick-hz"
            | "--offset" | "--fraction" | "--action" | "--read" | "--set" => {
                if arg == "--record" {
                    operation = Some("record");
                }
                next(&mut index, arg).and_then(|v| motion_flag(&mut asked, arg, v))
            }
            // The tool reads the format itself, so here it is only a value to step over.
            "--message-format" => next(&mut index, "--message-format").and_then(known_format),
            other if other.starts_with("--message-format=") => {
                known_format(other.trim_start_matches("--message-format="))
            }
            other => Err(format!("unexpected argument `{other}`")),
        };
        if let Err(err) = parsed {
            return context.misread(&err);
        }
        index += 1;
    }

    let misplaced = if point.is_some() && mark_selector.is_none() {
        Some("--point goes with --mark")
    } else if frame.is_some() && mark_selector.is_none() && operation != Some("restore") {
        Some("--frame goes with --mark or --restore")
    } else if operation.is_none() && asked != json!({}) {
        Some("--pin and the capture flags go with --record, --compare or --restore")
    } else {
        None
    };
    if let Some(why) = misplaced {
        return context.misread(why);
    }

    let result = if let Some(operation) = operation {
        asked["operation"] = operation.into();
        asked["target"] = target.into();
        for (key, value) in [
            ("label", label.map(Value::from)),
            ("frame", frame.map(Value::from)),
        ] {
            if let Some(value) = value {
                asked[key] = value;
            }
        }
        let context = McpContext {
            directory: context.directory,
            environment: context.environment,
        };
        run_mcp(&context, &asked)
    } else if let Some(marker) = marker {
        resolve(context.directory, marker)
    } else if let Some(selector) = mark_selector {
        let (id, lbl) = split_selector(selector);
        mark(context.directory, id, lbl, frame, point)
    } else if let Some(selector) = replay_selector {
        let (id, lbl) = split_selector(selector);
        replay::replay_take(context.directory, context.environment, id, lbl, target)
    } else if let Some(selector) = open_selector {
        let (id, lbl) = split_selector(selector);
        open_take(context.directory, id, lbl)
    } else {
        list_takes(context.directory, label)
    };

    match result {
        Ok(value) => {
            if context.json {
                let _written = writeln!(context.stdout, "{value}");
            } else if let Some(takes) = value["takes"].as_array() {
                for take in takes {
                    let id = take["id"].as_str().unwrap_or_default();
                    let pin = if take["pinned"] == true {
                        "pinned"
                    } else {
                        "unpinned"
                    };
                    let lbl = take["label"].as_str().unwrap_or("-");
                    let mode = take["mode"].as_str().unwrap_or_default();
                    let _written = writeln!(context.stdout, "{id}  {pin}  {mode}  {lbl}");
                }
            } else if mark_selector.is_some() && marker.is_none() {
                // The line on its own, ready to copy or pipe.
                let line = value["marker"].as_str().unwrap_or_default();
                let _written = writeln!(context.stdout, "{line}");
            } else {
                let _written = writeln!(context.stdout, "{value}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => context.refuse(&err),
    }
}

fn known_format(format: &str) -> Result<(), String> {
    if matches!(format, "text" | "json") {
        Ok(())
    } else {
        Err(format!(
            "unsupported message format `{format}`. Use text or json"
        ))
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
) -> Result<TakeId, String> {
    if let Some(hex) = take {
        return TakeId::from_hex(hex).ok_or_else(|| format!("invalid take identity `{hex}`"));
    }
    if let Some(label) = label {
        let matches = store.find_by_label(label).map_err(|e| e.to_string())?;
        return matches
            .last()
            .map(|summary| summary.id)
            .ok_or_else(|| format!("no retained take with label `{label}`"));
    }
    Err("specify a take identity (`take`) or `label`".to_owned())
}

fn list_takes(project_dir: &std::path::Path, label: Option<&str>) -> Result<Value, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let takes = match label {
        Some(lbl) => store.find_by_label(lbl).map_err(|e| e.to_string())?,
        None => store.list_takes().map_err(|e| e.to_string())?,
    };
    let stored_bytes = store.stored_bytes().map_err(|e| e.to_string())?;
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
) -> Result<Value, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id).map_err(|e| e.to_string())?;
    let recording = store.open_recording(&take).map_err(|e| e.to_string())?;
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

fn select(
    project_dir: &std::path::Path,
    chosen: &str,
    frame: Option<u32>,
) -> Result<Selected, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let marker: Marker = if chosen.trim_start().starts_with("thrum") && chosen.contains(':') {
        if frame.is_some() {
            return Err("a marker already names its frame".to_owned());
        }
        chosen.parse().map_err(|e: ReviewError| e.to_string())?
    } else {
        let (id, label) = split_selector(chosen);
        let id = resolve_take_id(&store, id, label)?;
        let take = store.open_take(id).map_err(|e| e.to_string())?;
        Marker::for_frame(&take, one_frame(&take, frame)?, None).map_err(|e| e.to_string())?
    };
    let found = store.resolve(&marker).map_err(|e| e.to_string())?;
    Ok(Selected {
        take: found.take,
        frame: found.frame,
        marker: marker.to_string(),
    })
}

/// The frame asked for, or the only one there is.
fn one_frame(take: &Take, frame: Option<u32>) -> Result<u32, String> {
    match (frame, take.captures.as_slice()) {
        (Some(frame), _) => Ok(frame),
        (None, [only]) => Ok(only.frame_index),
        (None, frames) => Err(format!(
            "take {} holds {} frames; choose one with `frame`, counting from 0",
            take.id,
            frames.len()
        )),
    }
}

/// What a new motion take holds, without a row for every frame.
pub(crate) fn summary(project_dir: &std::path::Path, id: TakeId) -> crate::Result<Value> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let take = store.open_take(id).map_err(|e| e.to_string())?;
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

/// Say what to do when this project's game is already open, which leaves no room for a second one.
fn open_elsewhere(error: String, instead: &str) -> String {
    if error.contains("store is locked") {
        format!(
            "this game is already open in this folder, and a recording or a restore opens its own. Stop that game first, or {instead}"
        )
    } else {
        error
    }
}

fn fraction(value: &Value) -> Result<f64, String> {
    match value {
        Value::Null => Ok(1.0),
        given => given
            .as_f64()
            .filter(|share| (0.0..=1.0).contains(share))
            .ok_or_else(|| "`fraction` is a number from 0 through 1".to_owned()),
    }
}

fn compare_takes(
    project_dir: &std::path::Path,
    before: &str,
    after: &str,
    offset: u64,
    fraction: f64,
) -> Result<Value, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let open = |selector: &str| {
        let (id, label) = split_selector(selector);
        let id = resolve_take_id(&store, id, label)?;
        store.open_take(id).map_err(|e| e.to_string())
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

fn frame_index(text: &str) -> Result<u32, String> {
    text.parse()
        .map_err(|_| format!("`{text}` is not a frame index"))
}

fn point(value: &Value) -> Result<MarkerPoint, String> {
    let shares = value.as_array().filter(|pair| pair.len() == 2);
    let at = |index: usize| shares.and_then(|pair| pair[index].as_f64());
    let (Some(x), Some(y)) = (at(0), at(1)) else {
        return Err("a point is [x, y], each a share from 0 through 1".to_owned());
    };
    MarkerPoint::new(x, y).map_err(|e| e.to_string())
}

/// Write the marker of one retained frame. The command, `thrum mcp` and the tools page all come
/// here, so they give the same text.
pub(super) fn mark(
    project_dir: &std::path::Path,
    take_hex: Option<&str>,
    label: Option<&str>,
    frame: Option<u32>,
    point: Option<MarkerPoint>,
) -> Result<Value, String> {
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id).map_err(|e| e.to_string())?;
    let frame = one_frame(&take, frame)?;
    let marker = Marker::for_frame(&take, frame, point).map_err(|e| e.to_string())?;
    Ok(json!({
        "marker": marker.to_string(),
        "take_id": id.to_hex(),
        "frame_index": frame,
        "tick": marker.tick,
        "fraction": marker.fraction,
        "point": marker.point.map(MarkerPoint::share),
    }))
}

fn resolve(project_dir: &std::path::Path, text: &str) -> Result<Value, String> {
    let marker: Marker = text.parse().map_err(|e: ReviewError| e.to_string())?;
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let found = store.resolve(&marker).map_err(|e| e.to_string())?;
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
            "object": point.object,
        })),
    }))
}
