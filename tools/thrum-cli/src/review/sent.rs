//! Send a play as one small file, and take one in that somebody sent.

use std::{io::Write as _, path::Path};

use serde_json::{Value, json};
use thrum_review::{
    FrameInput, FrameRecord, Marker, ResolvedMarker, Sequence, TakeEvent, TakeStore,
};

use crate::{
    Result, edition, fs,
    mcp::{
        moment::thing_at,
        retain::{Kept, RetainedContext, TurnStart, keep},
    },
};

/// Write the play that leads up to a marked moment to one file, `out` or one in `target/sent`.
pub(super) fn pack(game: &Path, marker: &str, out: Option<&str>) -> Result<Value> {
    let marker: Marker = marker.parse()?;
    let store = TakeStore::open_project(game)?;
    let ResolvedMarker { take, frame, .. } = store.resolve(&marker)?;
    let start: Value = serde_json::from_slice(&take.start_state.bytes)?;
    let tick = frame.newer_tick;
    let moment = json!({
        "label": take.label,
        "point": marker.point.map(thrum_review::MarkerPoint::share),
        "pointed": take.events.iter().find(|event| event.kind == "pointed"),
        "frame": FrameRecord { picture: None, ..frame },
        "settings": take.settings,
        "seed": take.seed,
        "seconds_on_screen": start["seconds"],
    });
    let recording = store.replay_recording(&take)?;
    let tools = recording.__made_with_tools().filter(|at| *at <= tick);
    let package = edition::package(game)?;
    let mut file = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    file.write_all(&recording.__send(tick, &package, &moment.to_string())?)?;
    let file = file.finish()?;
    let path = match out {
        Some(out) => game.join(out),
        None => game.join(format!("target/sent/{package}-t{tick}.thrum-play")),
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&path, &file)?;
    let limit = tools.map_or_else(String::new, |at| format!(". The tools stepped or changed the world at tick {at}, so only a game that `thrum run` started plays it past there"));
    let says = format!(
        "Whoever has a copy of the game opens it with `thrum run --replay <file>`, or drops it on the game's page{limit}"
    );
    Ok(json!({
        "file": path.display().to_string(),
        "bytes": file.len(),
        "marker": marker.to_string(),
        "ticks": [take.start_state.tick, tick],
        "made_with_tools_at": tools,
        "says": says,
    }))
}

/// Add a play that somebody sent to the takes of this copy of the game, and answer with its marker
/// here.
pub(super) fn unpack(game: &Path, file: &str) -> Result<Value> {
    let recording = TakeStore::read_recording(&game.join(file))?;
    let Some((sent_from, moment)) = recording.__sent() else {
        return Err(
            format!("`{file}` is a plain recording. `thrum run --replay {file}` plays it").into(),
        );
    };
    let package = edition::package(game)?;
    if sent_from != package {
        return Err(
            format!("this is a play of `{sent_from}`, and this game is `{package}`").into(),
        );
    }
    let moment: Value = serde_json::from_str(&moment)?;
    let frame: FrameRecord = serde_json::from_value(moment["frame"].clone())?;
    let rules = recording.__rules().to_owned();
    let (tick, digest) = recording.digests().next().ok_or("it holds no tick")?;
    let last = recording.digests().last().map_or(tick, |(last, _)| last);
    if !(tick..=last).contains(&frame.newer_tick) {
        let moment = frame.newer_tick;
        return Err(format!(
            "it was sent for tick {moment} and holds ticks {tick} to {last}, so whatever made it went wrong. Have it sent again"
        )
        .into());
    }
    let seconds = moment["seconds_on_screen"].as_f64().unwrap_or_default();
    let (recording_bytes, image) = recording.__receive(seconds)?;
    let pointed: Option<TakeEvent> = serde_json::from_value(moment["pointed"].clone())?;
    let label = moment["label"].as_str();
    let label = label.map_or_else(|| "sent".to_owned(), |label| format!("{label} (sent)"));
    let context = RetainedContext {
        start: TurnStart {
            assets: Value::Null,
            settings: moment["settings"].clone(),
            tick,
            digest,
            seed: moment["seed"].as_u64().ok_or("it names no seed")?,
            image: image.into_bytes(),
        },
        recording_bytes,
        events: pointed.into_iter().map(|event| event.payload).collect(),
    };
    let kept = Kept {
        label: Some(&label),
        pinned: false,
        sequence: Sequence::Realtime {
            span_ms: 0.0,
            submitted_frames: 1,
            omitted: 0,
        },
        readings: Vec::new(),
        frames: vec![FrameInput {
            offset: frame.newer_tick - tick,
            capture: frame.capture,
            older_tick: frame.older_tick,
            newer_tick: frame.newer_tick,
            fraction: frame.fraction,
            drawn_publication: None,
            view: frame.view,
            extent: frame.extent,
            camera: frame.camera,
            elapsed_ms: Some(0.0),
            picture_png: None,
        }],
    };
    let (id, take) = keep(game, context, kept)?;
    let opened = TakeStore::open_project(game)?.open_take(id)?;
    let point = match &moment["point"] {
        Value::Null => None,
        point => Some(super::commands::point(point)?),
    };
    let marker = Marker::for_frame(&opened, 0, point)?;
    let same = edition::saved_rules(game)? == rules;
    let says = if same {
        "This copy of the game has the rules that the play was made with, so every tick comes out the same"
    } else {
        "This play was made with other rules than the files here make. The same input can go another way in this copy"
    };
    Ok(json!({
        "marker": marker.to_string(),
        "tick": frame.newer_tick,
        "from": tick,
        "same_rules": same,
        "says": says,
        "pointed": thing_at(&opened.events, None),
        "take": take,
    }))
}

#[cfg(test)]
mod tests;
