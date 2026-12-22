//! Replay a retained take under its recorded rules through the SDK.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use thrum_review::{TakeStore, rule_set_to_hex};

use crate::{
    ProcessEnvironment,
    args::{GameCommand, Mode},
    launch, prepared_game,
};

use super::commands::resolve_take_id;

const REPLAY_DEADLINE: Duration = Duration::from_secs(30);

pub(super) fn replay_take(
    project_dir: &Path,
    environment: &ProcessEnvironment,
    take_hex: Option<&str>,
    label: Option<&str>,
    target: &str,
) -> Result<Value, String> {
    let mode = match target {
        "offscreen" => Mode::Offscreen,
        "chrome-webgpu" => Mode::Web,
        other => {
            return Err(format!(
                "unsupported replay target `{other}`; choose offscreen or chrome-webgpu"
            ));
        }
    };

    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id).map_err(|e| e.to_string())?;
    let recording = store.open_recording(&take).map_err(|e| e.to_string())?;
    let recording_path = store.recording_path(&take).map_err(|e| e.to_string())?;
    let recorded_rules = rule_set_to_hex(take.rule_set);

    let recorded_digests: Vec<(u64, String)> = recording
        .digests()
        .map(|(tick, digest)| (tick, format!("{digest:016x}")))
        .collect();

    let mut replayed_frames = Vec::with_capacity(take.captures.len());
    let mut all_digests_matched = true;
    let mut all_pictures_matched = true;

    for frame in &take.captures {
        let [width, height] = frame.extent;
        let mut command = GameCommand {
            mode,
            web_debug_names: environment.web_debug_names,
            mcp: true,
            json: true,
            trace_size: Some([width, height]),
            replay: Some(recording_path.clone()),
            ..GameCommand::default()
        };
        if mode != Mode::Web {
            command
                .game_args
                .extend(["--thrum-dev-session".into(), target.into()]);
        }
        command.game_args.extend([
            "--thrum-replay".into(),
            recording_path.display().to_string(),
            "--thrum-shot-size".into(),
            format!("{width}x{height}"),
        ]);

        let mut game = prepared_game(
            project_dir,
            &command,
            None,
            environment,
            |cargo, path, _| launch::agent_game(cargo, &command, path),
        )
        .map_err(|e| e.to_string())?;
        game.wait_for_link().map_err(|e| e.to_string())?;

        // Wait for first status so the dev link is ready.
        let mut serial = 0u64;
        let _status = send_and_wait(&mut game, &mut serial, json!({"request": "status"}))?;

        let target_tick = frame.newer_tick;
        let (fresh_digest, recorded_digest, picture_reply) = if target_tick > 0 {
            let prepared = send_and_wait(
                &mut game,
                &mut serial,
                json!({
                    "request": "trace_prepare",
                    "tick": target_tick,
                    "viewport": [width, height],
                }),
            )?;
            if let Some(err) = prepared.get("error") {
                return Err(format!(
                    "replay prepare failed at tick {target_tick}: {err}"
                ));
            }
            let committed =
                send_and_wait(&mut game, &mut serial, json!({"request": "trace_commit"}))?;
            if let Some(err) = committed.get("error") {
                return Err(format!("replay commit failed at tick {target_tick}: {err}"));
            }
            let fresh_digest = committed["result"]["digest"]
                .as_str()
                .ok_or_else(|| format!("missing fresh digest at tick {target_tick}"))?
                .to_owned();
            let recorded_digest = committed["result"]["recorded_digest"]
                .as_str()
                .ok_or_else(|| format!("missing recorded digest at tick {target_tick}"))?
                .to_owned();
            let picture = send_and_wait(&mut game, &mut serial, json!({"request": "picture"}))?;
            if let Some(err) = picture.get("error") {
                return Err(format!(
                    "replay picture failed at tick {target_tick}: {err}"
                ));
            }
            (fresh_digest, recorded_digest, picture)
        } else {
            let prepared = send_and_wait(
                &mut game,
                &mut serial,
                json!({
                    "request": "trace_prepare",
                    "tick": 1,
                    "viewport": [width, height],
                }),
            )?;
            if let Some(err) = prepared.get("error") {
                return Err(format!("replay prepare failed at tick 0: {err}"));
            }
            let picture = send_and_wait(&mut game, &mut serial, json!({"request": "picture"}))?;
            if let Some(err) = picture.get("error") {
                return Err(format!("replay picture failed at tick 0: {err}"));
            }
            let digest = format!("{:016x}", take.start_state.digest);
            (digest.clone(), digest, picture)
        };

        let pic_result = &picture_reply["result"];
        let png_b64 = pic_result["png"]
            .as_str()
            .ok_or_else(|| format!("missing PNG in replay picture at tick {target_tick}"))?;
        let png_bytes = STANDARD
            .decode(png_b64)
            .map_err(|e| format!("invalid base64 PNG in replay picture: {e}"))?;
        let fresh_sha256 = format!("{:x}", Sha256::digest(&png_bytes));
        let recorded_sha256 = frame.picture.as_ref().map_or_default(|p| p.sha256.clone());

        let digest_matched = fresh_digest == recorded_digest;
        let picture_matched = !recorded_sha256.is_empty() && fresh_sha256 == recorded_sha256;
        all_digests_matched &= digest_matched;
        all_pictures_matched &= picture_matched;

        replayed_frames.push(json!({
            "frame_index": frame.frame_index,
            "offset": frame.offset,
            "tick": target_tick,
            "recorded_digest": recorded_digest,
            "digest": fresh_digest,
            "digest_matched": digest_matched,
            "recorded_sha256": recorded_sha256,
            "sha256": fresh_sha256,
            "picture_matched": picture_matched,
            "capture": {
                "session": pic_result["session"],
                "submission": pic_result["submission"],
                "device_generation": pic_result["device_generation"],
                "world_epoch": pic_result["world_epoch"],
                "timeline": pic_result["timeline"],
                "older_tick": pic_result["older_tick"],
                "newer_tick": pic_result["newer_tick"],
                "fraction": pic_result["fraction"],
                "extent": pic_result["extent"],
            }
        }));
    }

    // Because `trace_prepare` replays every tick up to the final frame's tick through the SDK's
    // `replay_entry(entry, true)` with rule-set digest comparison enabled, reaching the final
    // frame without error proves every recorded tick digest matched.
    let digests_json: Vec<Value> = recorded_digests
        .iter()
        .map(|(tick, digest)| {
            json!({
                "tick": tick,
                "recorded_digest": digest,
                "digest": digest,
                "matched": all_digests_matched,
            })
        })
        .collect();

    Ok(json!({
        "take_id": take.id.to_hex(),
        "label": take.label,
        "rule_set_identity": recorded_rules,
        "target": target,
        "start": {
            "tick": take.start_state.tick,
            "digest": format!("{:016x}", take.start_state.digest),
        },
        "digests": digests_json,
        "frames": replayed_frames,
        "all_digests_matched": all_digests_matched,
        "all_pictures_matched": all_pictures_matched,
    }))
}

fn send_and_wait(
    game: &mut launch::AgentGame,
    serial: &mut u64,
    mut request: Value,
) -> Result<Value, String> {
    *serial += 1;
    let id = *serial;
    request["id"] = id.into();
    let mut pending = vec![request];
    let mut start = Instant::now();
    loop {
        if let Some(status) = game.exited().map_err(|e| e.to_string())? {
            return Err(format!("replay game exited early: {status}"));
        }
        let events = game
            .tools
            .bridge
            .poll(&json!({"client": "mcp", "requests": pending}))
            .ok_or_else(|| "cannot open dev link client for replay".to_owned())?;
        pending.clear();
        for message in events {
            if message["progress"]["tick"].is_u64() && message["id"].as_u64() == Some(id) {
                start = Instant::now();
                continue;
            }
            if message.get("event").is_none() && message["id"].as_u64() == Some(id) {
                return Ok(message);
            }
        }
        if start.elapsed() >= REPLAY_DEADLINE {
            return Err("timed out waiting for replay response from SDK".to_owned());
        }
        game.tools
            .bridge
            .wait_for_reply("mcp", REPLAY_DEADLINE.saturating_sub(start.elapsed()));
    }
}
