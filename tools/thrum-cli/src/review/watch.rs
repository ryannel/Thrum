//! Keep a recording as a take, with a picture of every tick, so that it can be watched.

use std::path::Path;

use serde_json::{Value, json};
use thrum_review::{Sequence, TakeStore};

use super::{
    capture,
    replay::{Replayer, note_digest},
};
use crate::{
    ProcessEnvironment, Result,
    args::Mode,
    mcp::retain::{self, Kept, RetainedContext, TurnStart},
};

/// The size of the pictures: small, because there is one for every tick of a few seconds.
const EXTENT: [u32; 2] = [640, 360];

/// Play `recording`, which starts from an image of a world, picture each of its ticks and keep them
/// as a take. Refuses a replay that comes to another world than the one recorded.
pub(crate) fn keep(
    game: &Path,
    environment: &ProcessEnvironment,
    recording: &Path,
    label: &str,
) -> Result<Value> {
    let folder = capture::Folder::new(game)?;
    let recording_bytes = crate::fs::read(recording)?;
    let recorded = TakeStore::open_project(game)?.recorded_digests(&recording_bytes)?;
    let (Some(&(first, _)), Some(&(last, _))) = (recorded.first(), recorded.last()) else {
        return Err("the recording is empty".into());
    };
    let mut replay = Replayer {
        project_dir: game,
        environment,
        mode: Mode::Offscreen,
        target: "offscreen",
        recording,
        slots: Some(folder.slots()),
        first,
        last,
    }
    .start(EXTENT, &[])?;
    let status = replay.ask(json!({"request": "status"}))?["result"].take();
    let settings = replay.ask(json!({"request": "settings"}))?["result"].take();
    let mut image = replay.ask(json!({"request": "take_reload_handoff"}))?["result"].take();
    let Value::String(handoff) = image["handoff"].take() else {
        return Err("the replay gave no start state".into());
    };
    let tick_hz = status["tick_rate"]
        .as_u64()
        .ok_or("status has no tick_rate")?;
    let digest = image["digest"].as_str().ok_or("missing start digest")?;
    let start = TurnStart {
        assets: status["assets"].clone(),
        settings,
        tick: first,
        digest: u64::from_str_radix(digest, 16)?,
        seed: image["seed"].as_u64().ok_or("missing seed")?,
        image: handoff.into_bytes(),
    };
    // The cost report is where the engine says which camera a picture was drawn through.
    replay.ask(json!({"request": "frame_costs", "operation": "start", "gpu": false}))?;
    let mut fresh = std::collections::BTreeMap::new();
    let mut frames = Vec::new();
    for tick in first..=last {
        for (tick, digest) in replay.go_to(tick)? {
            note_digest(&mut fresh, &tick, &digest)?;
        }
        let camera = replay.camera()?;
        frames.push(retain::paused_frame(tick - first, &replay.picture, camera)?);
    }
    if let Some((tick, _)) = recorded
        .iter()
        .find(|(tick, digest)| fresh.get(tick) != Some(&format!("{digest:016x}")))
    {
        return Err(format!("the replay came to another world at tick {tick}").into());
    }
    let context = RetainedContext {
        start,
        recording_bytes,
        events: Vec::new(),
    };
    let kept = Kept {
        label: Some(label),
        pinned: false,
        sequence: Sequence::Fixed {
            tick_hz: u32::try_from(tick_hz)?,
        },
        readings: Vec::new(),
        frames,
    };
    Ok(retain::keep(game, context, kept)?.1)
}
