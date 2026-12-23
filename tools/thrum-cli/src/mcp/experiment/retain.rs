//! Persist an experiment turn into the project's content-addressed take store.

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use thrum_asset::ContentHash;
use thrum_review::{
    BuildIdentity, CameraDescriptor, CaptureRef, ContentIdentity, FrameInput, Sequence, StartState,
    StartStateKind, TakeEvent, TakeId, TakeInput, TakeReading, TakeStore,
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
    let start = &context.start;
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

    let frames = samples
        .iter()
        .map(|sample| {
            let offset = sample["offset"].as_u64().ok_or("missing sample offset")?;
            paused_frame(offset, &sample["frame"], None)
        })
        .collect::<Result<Vec<_>>>()?;
    let kept = Kept {
        label: input["label"].as_str(),
        pinned: input["pin"] == true,
        sequence: Sequence::Sampled,
        readings,
        frames,
    };
    Ok(keep(project_dir, context, kept)?.1)
}

/// The dev link's `picture` reply as the frame a take holds.
pub(super) fn paused_frame(
    offset: u64,
    frame: &Value,
    camera: Option<CameraDescriptor>,
) -> Result<FrameInput> {
    let number = |key: &str| {
        frame[key]
            .as_u64()
            .ok_or_else(|| format!("the picture reports no {key}"))
    };
    let axis = |index: usize| {
        frame["extent"][index]
            .as_u64()
            .and_then(|size| u32::try_from(size).ok())
            .ok_or("the picture reports no extent")
    };
    Ok(FrameInput {
        offset,
        capture: CaptureRef {
            session: number("session")?,
            submission: number("submission")?,
            device_generation: number("device_generation")?,
            world_epoch: frame["world_epoch"]
                .as_str()
                .ok_or("the picture reports no world_epoch")?
                .to_owned(),
            timeline: number("timeline")?,
        },
        older_tick: number("older_tick")?,
        newer_tick: number("newer_tick")?,
        fraction: frame["fraction"]
            .as_f64()
            .ok_or("the picture reports no fraction")?,
        // The turn's start names the publication, and `keep` adds it to every frame.
        drawn_publication: None,
        view: "main".to_owned(),
        extent: [axis(0)?, axis(1)?],
        camera,
        elapsed_ms: None,
        picture_png: Some(
            STANDARD.decode(
                frame["png"]
                    .as_str()
                    .ok_or("the picture has no PNG bytes")?,
            )?,
        ),
    })
}

/// What a finished turn is kept as.
pub(super) struct Kept<'a> {
    pub(super) label: Option<&'a str>,
    pub(super) pinned: bool,
    pub(super) sequence: Sequence,
    pub(super) readings: Vec<TakeReading>,
    pub(super) frames: Vec<FrameInput>,
}

/// Write a finished turn to the project's store. Returns its identity and the tool's reply.
pub(super) fn keep(
    project_dir: &Path,
    context: RetainedContext,
    mut kept: Kept<'_>,
) -> Result<(TakeId, Value)> {
    let start = context.start;
    let store = TakeStore::open_project(project_dir).map_err(|err| err.to_string())?;
    let rule_set = store
        .recorded_rules(&context.recording_bytes)
        .map_err(|err| err.to_string())?;
    let content = parse_drawn_publication(&start.assets);
    for frame in &mut kept.frames {
        frame.drawn_publication = content;
    }
    let events: Vec<TakeEvent> = context
        .events
        .into_iter()
        .map(|event| TakeEvent {
            tick: event["tick"].as_u64(),
            kind: event["event"].as_str().unwrap_or("event").to_owned(),
            payload: event,
        })
        .collect();

    let input = TakeInput {
        label: kept.label.map(str::to_owned),
        pinned: kept.pinned,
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
        readings: kept.readings,
        sequence: kept.sequence,
        frames: kept.frames,
    };

    let id = store.add_take(&input).map_err(|err| err.to_string())?;
    let stored_bytes = store.stored_bytes().map_err(|err| err.to_string())?;
    let reply = json!({
        "id": id.to_hex(),
        "project_id": store.project_id().as_str(),
        "label": input.label,
        "pinned": input.pinned,
        "mode": input.sequence.mode(),
        "stored_bytes": stored_bytes,
    });
    Ok((id, reply))
}

fn parse_drawn_publication(assets: &Value) -> Option<ContentIdentity> {
    let generation = assets["generation"].as_u64()?;
    let manifest_hex = assets["manifest"].as_str()?;
    let manifest = ContentHash::from_hex(manifest_hex)?;
    Some(ContentIdentity::from_drawn(generation, manifest))
}
