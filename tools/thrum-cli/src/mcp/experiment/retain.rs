//! Persist an experiment turn into the project's content-addressed take store.

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use thrum_asset::ContentHash;
use thrum_review::{
    BuildIdentity, CaptureRef, ContentIdentity, FrameInput, StartState, StartStateKind, TakeEvent,
    TakeInput, TakeReading, TakeStore, rule_set_from_hex,
};

use super::{Plan, Result};

pub(super) struct RetainedContext {
    pub(super) status: Value,
    pub(super) settings: Value,
    pub(super) start_tick: u64,
    pub(super) start_digest: u64,
    pub(super) start_bytes: Vec<u8>,
    pub(super) recording_bytes: Vec<u8>,
    pub(super) events: Vec<Value>,
}

pub(super) fn persist_take(
    project_dir: &Path,
    plan: &Plan,
    label: Option<&str>,
    pinned: bool,
    samples: &[Value],
    context: RetainedContext,
) -> Result<Value> {
    let recording_json: Value = serde_json::from_slice(&context.recording_bytes)
        .map_err(|err| format!("invalid recording JSON for take retention: {err}"))?;
    let rules_hex = recording_json["rules"]
        .as_str()
        .ok_or("missing rule-set identity in SDK recording")?;
    let rule_set = rule_set_from_hex(rules_hex).map_err(|err| err.to_string())?;

    let content = parse_drawn_publication(&context.status["result"]["assets"]);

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
            let offset = sample["offset"].as_u64().unwrap_or(0);
            readings.push(TakeReading {
                offset,
                tick: context.start_tick.saturating_add(offset),
                query: query.clone(),
                value: sample["state"].clone(),
            });
        }
    }

    let mut frames = Vec::with_capacity(samples.len());
    for sample in samples {
        let offset = sample["offset"].as_u64().unwrap_or(0);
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
                device_generation: frame["device_generation"].as_u64().unwrap_or(0),
                world_epoch: frame["world_epoch"].as_str().unwrap_or("0").to_owned(),
                timeline: frame["timeline"].as_str().unwrap_or("main").to_owned(),
            },
            older_tick: frame["older_tick"]
                .as_u64()
                .unwrap_or(context.start_tick.saturating_add(offset)),
            newer_tick: frame["newer_tick"]
                .as_u64()
                .unwrap_or(context.start_tick.saturating_add(offset)),
            fraction: frame["fraction"].as_f64().unwrap_or(1.0),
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
        settings: context.settings,
        start_state: StartState {
            kind: StartStateKind::WorldImage,
            tick: context.start_tick,
            digest: context.start_digest,
            bytes: context.start_bytes,
        },
        seed: 0,
        recording_bytes: context.recording_bytes,
        events,
        readings,
        frames,
    };

    let store = TakeStore::open_project(project_dir).map_err(|err| err.to_string())?;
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
