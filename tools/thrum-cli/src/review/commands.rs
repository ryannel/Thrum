//! `PLAY-REVIEW` entries contributed to the tool's command table.

use std::process::ExitCode;

use serde_json::{Value, json};
use thrum_review::{
    FrameRecord, Marker, MarkerPoint, PictureStatus, ReviewError, Take, TakeId, TakeStore,
    rule_set_to_hex,
};

use crate::command_table::{CliContext, CliEntry, CommandEntry, McpContext, McpEntry};

use super::replay;

pub(crate) fn entries() -> Vec<CommandEntry> {
    vec![CommandEntry::both(
        "takes",
        CliEntry::new(
            &[
                "--label",
                "--open",
                "--replay",
                "--mark",
                "--frame",
                "--point",
                "--resolve",
                "--target",
                "--message-format",
            ],
            &[
                "thrum takes [--label <name>|--open <id|label>|--replay <id|label>] [--target offscreen|chrome-webgpu] [--message-format text|json]",
                "thrum takes --mark <id|label> [--frame <index>] [--point <x>,<y>] | --resolve <marker>",
            ],
            run_cli,
        ),
        McpEntry::new(
            "List, open or replay retained takes in this project's take store. Use operation 'list' (default, optional label), 'open' (take ID or label), 'replay' (take ID or label, optional target 'offscreen' or 'chrome-webgpu'), 'mark' (take ID or label, frame index, optional point [x, y] as shares from 0 to 1) for the one-line marker of a frame, or 'resolve' (marker) for the exact frame a pasted marker names.",
            json!({
                "type": "object",
                "properties": {
                    "operation": {"type": "string"},
                    "label": {"type": "string"},
                    "take": {"type": "string"},
                    "target": {"type": "string"},
                    "frame": {"type": "integer", "minimum": 0},
                    "point": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                    "marker": {"type": "string"}
                },
                "additionalProperties": false
            }),
            run_mcp,
        ),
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
        other => Err(format!(
            "unknown takes operation `{other}`; choose list, open, replay, mark or resolve"
        )),
    }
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
    let mut json_out = false;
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
            "--message-format" => next(&mut index, "--message-format").and_then(|v| match v {
                "json" => {
                    json_out = true;
                    Ok(())
                }
                "text" => {
                    json_out = false;
                    Ok(())
                }
                other => Err(format!("unsupported message format `{other}`")),
            }),
            other if other.starts_with("--message-format=") => {
                match other.trim_start_matches("--message-format=") {
                    "json" => {
                        json_out = true;
                        Ok(())
                    }
                    "text" => {
                        json_out = false;
                        Ok(())
                    }
                    fmt => Err(format!("unsupported message format `{fmt}`")),
                }
            }
            other => Err(format!("unexpected argument `{other}`")),
        };
        if let Err(err) = parsed {
            let _written = writeln!(context.stderr, "{err}");
            return ExitCode::FAILURE;
        }
        index += 1;
    }

    if mark_selector.is_none() && (frame.is_some() || point.is_some()) {
        let _written = writeln!(context.stderr, "--frame and --point go with --mark");
        return ExitCode::FAILURE;
    }

    let result = if let Some(marker) = marker {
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
            if json_out {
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
                    let _written = writeln!(context.stdout, "{id}  {pin}  {lbl}");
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
        Err(err) => {
            let _written = writeln!(context.stderr, "{err}");
            ExitCode::FAILURE
        }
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
    let frame = match (frame, take.captures.as_slice()) {
        (Some(frame), _) => frame,
        (None, [only]) => only.frame_index,
        (None, frames) => {
            return Err(format!(
                "take {id} holds {} frames; choose one with `frame`, counting from 0",
                frames.len()
            ));
        }
    };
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
        },
        "frame": frame,
        "point": found.point.map(|point| json!({
            "share": point.share,
            "pixel": point.pixel,
            "object": point.object,
        })),
    }))
}
