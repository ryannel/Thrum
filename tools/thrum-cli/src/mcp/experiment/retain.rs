//! Persist an experiment turn into the project's content-addressed take store.

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use thrum_asset::ContentHash;
use thrum_review::{
    BuildIdentity, CaptureRef, ContentIdentity, FrameInput, StartState, StartStateKind, TakeEvent,
    TakeInput, TakeReading, TakeStore,
};

use super::{Plan, Result};

/// The most events one turn keeps. A turn that reports more is not kept in part.
const MAX_TURN_EVENTS: usize = 16_384;

/// The events that arrive while a turn runs, apart from the session's own bounded buffer, which
/// drops its oldest event once it is full.
#[derive(Default)]
pub(in crate::mcp) struct TurnEvents {
    events: Vec<Value>,
    overflowed: bool,
}

impl TurnEvents {
    pub(in crate::mcp) fn keep(&mut self, event: &Value) {
        if self.events.len() == MAX_TURN_EVENTS {
            self.overflowed = true;
        } else {
            self.events.push(event.clone());
        }
    }

    pub(super) fn finish(self) -> Result<Vec<Value>> {
        if self.overflowed {
            return Err(format!(
                "the turn reported more than {MAX_TURN_EVENTS} events. Watch less or use a shorter turn"
            )
            .into());
        }
        Ok(self.events)
    }
}

/// The world a turn starts from, as the SDK reported it before the first step.
pub(super) struct TurnStart {
    pub(super) assets: Value,
    pub(super) settings: Value,
    pub(super) tick: u64,
    pub(super) digest: u64,
    pub(super) seed: u64,
    /// The SDK's `take_reload_handoff` bytes.
    pub(super) image: Vec<u8>,
}

pub(super) struct RetainedContext {
    pub(super) start: TurnStart,
    pub(super) recording_bytes: Vec<u8>,
    pub(super) events: Vec<Value>,
}

pub(super) fn persist_take(
    project_dir: &Path,
    plan: &Plan,
    input: &Value,
    samples: &[Value],
    context: RetainedContext,
) -> Result<Value> {
    let label = input["label"].as_str();
    let pinned = input["pin"] == true;
    let start = context.start;
    let store = TakeStore::open_project(project_dir).map_err(|err| err.to_string())?;
    let rule_set = store
        .recorded_rules(&context.recording_bytes)
        .map_err(|err| err.to_string())?;

    let content = parse_drawn_publication(&start.assets);

    let events: Vec<TakeEvent> = context
        .events
        .into_iter()
        .map(|event| TakeEvent {
            tick: event["tick"].as_u64(),
            kind: event["event"].as_str().unwrap_or("event").to_owned(),
            payload: event,
        })
        .collect();

    let mut readings = Vec::new();
    if let Some(query) = &plan.read {
        for sample in samples {
            let offset = sample["offset"].as_u64().ok_or("missing sample offset")?;
            readings.push(TakeReading {
                offset,
                tick: start.tick.saturating_add(offset),
                query: query.clone(),
                value: sample["state"].clone(),
            });
        }
    }

    let mut frames = Vec::with_capacity(samples.len());
    for sample in samples {
        let offset = sample["offset"].as_u64().ok_or("missing sample offset")?;
        let frame = &sample["frame"];
        let extent_arr = frame["extent"]
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or("missing frame extent in experiment sample")?;
        let width = u32::try_from(extent_arr[0].as_u64().ok_or("invalid extent width")?)
            .map_err(|_| "extent width overflow")?;
        let height = u32::try_from(extent_arr[1].as_u64().ok_or("invalid extent height")?)
            .map_err(|_| "extent height overflow")?;
        let png_b64 = frame["png"]
            .as_str()
            .ok_or("missing PNG bytes in experiment sample")?;
        let png_bytes = STANDARD.decode(png_b64)?;

        frames.push(FrameInput {
            offset,
            capture: CaptureRef {
                session: frame["session"].as_u64().ok_or("missing capture session")?,
                submission: frame["submission"]
                    .as_u64()
                    .ok_or("missing capture submission")?,
                device_generation: frame["device_generation"]
                    .as_u64()
                    .ok_or("missing capture device generation")?,
                world_epoch: frame["world_epoch"]
                    .as_str()
                    .ok_or("missing capture world epoch")?
                    .to_owned(),
                timeline: frame["timeline"]
                    .as_u64()
                    .ok_or("missing capture timeline")?,
            },
            older_tick: frame["older_tick"].as_u64().ok_or("missing older tick")?,
            newer_tick: frame["newer_tick"].as_u64().ok_or("missing newer tick")?,
            fraction: frame["fraction"].as_f64().ok_or("missing fraction")?,
            drawn_publication: content,
            view: "main".to_owned(),
            extent: [width, height],
            picture_png: Some(png_bytes),
        });
    }

    let input = TakeInput {
        label: label.map(str::to_owned),
        pinned,
        build: BuildIdentity {
            build_id: crate::source::REVISION.to_owned(),
            tool_version: crate::source::VERSION.to_owned(),
        },
        rule_set,
        content,
        settings: start.settings,
        start_state: StartState {
            kind: StartStateKind::WorldImage,
            tick: start.tick,
            digest: start.digest,
            bytes: start.image,
        },
        seed: start.seed,
        recording_bytes: context.recording_bytes,
        events,
        readings,
        frames,
    };

    let id = store.add_take(&input).map_err(|err| err.to_string())?;
    let stored_bytes = store.stored_bytes().map_err(|err| err.to_string())?;
    Ok(json!({
        "id": id.to_hex(),
        "project_id": store.project_id().as_str(),
        "label": label,
        "pinned": pinned,
        "stored_bytes": stored_bytes,
    }))
}

fn parse_drawn_publication(assets: &Value) -> Option<ContentIdentity> {
    let generation = assets["generation"].as_u64()?;
    let manifest_hex = assets["manifest"].as_str()?;
    let manifest = ContentHash::from_hex(manifest_hex)?;
    Some(ContentIdentity::from_drawn(generation, manifest))
}
