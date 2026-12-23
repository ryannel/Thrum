//! Replay a retained take under its recorded rules through the SDK.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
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

use super::commands::{Selected, resolve_take_id};

const REPLAY_DEADLINE: Duration = Duration::from_secs(30);

pub(super) fn replay_take(
    project_dir: &Path,
    environment: &ProcessEnvironment,
    take_hex: Option<&str>,
    label: Option<&str>,
    target: &str,
) -> Result<Value, String> {
    let mode = target_mode(target)?;

    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id).map_err(|e| e.to_string())?;
    // The SDK installs the retained start state and admits only the turn's own commits.
    let submitted = Submitted::in_project(project_dir)?;
    let recording = store
        .write_replay(&take, &submitted.0)
        .map_err(|e| e.to_string())?;
    let recording_path = &submitted.0;
    let recorded_rules = rule_set_to_hex(take.rule_set);

    let recorded_digests: BTreeMap<u64, String> = recording
        .digests()
        .map(|(tick, digest)| (tick, format!("{digest:016x}")))
        .collect();
    let first = recording.first_tick();
    let last = recorded_digests
        .keys()
        .next_back()
        .copied()
        .unwrap_or(first);

    let mut fresh_digests: BTreeMap<u64, String> = BTreeMap::new();
    let mut replayed_frames = Vec::with_capacity(take.captures.len());
    let mut all_digests_matched = true;
    let mut all_pictures_matched = true;

    let game = Replayer {
        project_dir,
        environment,
        mode,
        target,
        recording: recording_path,
        slots: None,
        first,
        last,
    };
    for frame in &take.captures {
        let target_tick = frame.newer_tick;
        let paused = game.pause_at(target_tick, frame.extent, &[], &[])?;
        for (tick, digest) in &paused.digests {
            note_digest(&mut fresh_digests, tick, digest)?;
        }
        let pic_result = paused.picture;
        let fresh_digest = fresh_digests
            .get(&target_tick)
            .ok_or_else(|| format!("missing fresh digest at tick {target_tick}"))?;
        let recorded_digest = recorded_digests
            .get(&target_tick)
            .ok_or_else(|| format!("missing recorded digest at tick {target_tick}"))?;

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

    let digests_json: Vec<Value> = recorded_digests
        .iter()
        .map(|(tick, recorded)| {
            let fresh = fresh_digests.get(tick);
            let matched = fresh == Some(recorded);
            all_digests_matched &= matched;
            json!({
                "tick": tick,
                "recorded_digest": recorded,
                "digest": fresh,
                "matched": matched,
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
            "bytes_len": take.start_state.bytes.len(),
        },
        "digests": digests_json,
        "frames": replayed_frames,
        "all_digests_matched": all_digests_matched,
        "all_pictures_matched": all_pictures_matched,
    }))
}

/// Plays a take's recording in a game of its own, up to one tick at a time.
struct Replayer<'a> {
    project_dir: &'a Path,
    environment: &'a ProcessEnvironment,
    mode: Mode,
    target: &'a str,
    recording: &'a Path,
    /// A save folder to use in place of the player's own.
    slots: Option<PathBuf>,
    first: u64,
    last: u64,
}

/// A replay stopped on one committed tick.
struct Paused {
    /// Every tick the replay reached and the digest it computed there.
    digests: Vec<(Value, Value)>,
    picture: Value,
    /// The dev link's answers to what was asked of the paused world.
    readings: Vec<Value>,
    status: Value,
}

impl Replayer<'_> {
    /// Start the game, set `settings`, replay to `tick`, picture it, and read `reads` there.
    fn pause_at(
        &self,
        tick: u64,
        [width, height]: [u32; 2],
        settings: &[(String, Value)],
        reads: &[Value],
    ) -> Result<Paused, String> {
        let mut command = GameCommand {
            mode: self.mode,
            web_debug_names: self.environment.web_debug_names,
            mcp: true,
            json: true,
            trace_size: Some([width, height]),
            replay: Some(self.recording.to_owned()),
            ..GameCommand::default()
        };
        if self.mode != Mode::Web {
            command
                .game_args
                .extend(["--thrum-dev-session".into(), self.target.into()]);
            if let Some(slots) = &self.slots {
                command
                    .game_args
                    .extend(["--thrum-slot-directory".into(), slots.display().to_string()]);
            }
        }
        command.game_args.extend([
            "--thrum-replay".into(),
            self.recording.display().to_string(),
            "--thrum-shot-size".into(),
            format!("{width}x{height}"),
        ]);

        let mut game = prepared_game(
            self.project_dir,
            &command,
            None,
            self.environment,
            |cargo, path, _| launch::agent_game(cargo, &command, path),
        )
        .map_err(|e| e.to_string())?;
        game.wait_for_link().map_err(|e| e.to_string())?;

        // Wait for first status so the dev link is ready.
        let mut serial = 0u64;
        let mut request = |request: Value, step: &str| -> Result<Value, String> {
            let reply = send_and_wait(&mut game, &mut serial, request)?;
            match reply.get("error") {
                Some(err) => Err(format!("replay {step} failed at tick {tick}: {err}")),
                None => Ok(reply),
            }
        };
        request(json!({"request": "status"}), "status")?;
        for (key, value) in settings {
            request(
                json!({"request": "set_setting", "key": key, "value": value}),
                "setting",
            )?;
        }

        // A replay stops one commit before the tick it is asked for. The first frame is the start
        // state itself, which is there before the turn's first commit, or alone in a still.
        let at_start = tick == self.first;
        let asked = if at_start && self.last > self.first {
            self.first + 1
        } else {
            tick
        };
        let mut prepared = request(
            json!({
                "request": "trace_prepare",
                "tick": asked,
                "viewport": [width, height],
                "digests": true,
            }),
            "prepare",
        )?;
        let mut digests: Vec<(Value, Value)> = prepared["result"]["digests"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .map(|row| (row["tick"].take(), row["digest"].take()))
            .collect();
        if !at_start {
            let mut committed = request(json!({"request": "trace_commit"}), "commit")?;
            let row = &mut committed["result"];
            digests.push((row["tick"].take(), row["digest"].take()));
        }
        let picture = request(json!({"request": "picture"}), "picture")?["result"].take();
        if picture["newer_tick"] != tick {
            return Err(format!(
                "the replay pictured tick {} instead of tick {tick}",
                picture["newer_tick"]
            ));
        }
        let readings = reads
            .iter()
            .map(|read| {
                let mut reply = request(read.clone(), "read")?;
                if reply["tick"] != tick {
                    return Err(format!("a read missed tick {tick}"));
                }
                Ok(reply["result"].take())
            })
            .collect::<Result<_, _>>()?;
        let status = request(json!({"request": "status"}), "status")?["result"].take();
        Ok(Paused {
            digests,
            picture,
            readings,
            status,
        })
    }
}

/// Bring a retained frame's world back, live and paused, from its take alone.
pub(super) fn restore(
    project_dir: &Path,
    environment: &ProcessEnvironment,
    selected: &Selected,
    target: &str,
    reads: &[Value],
) -> Result<Value, String> {
    let mode = target_mode(target)?;
    let store = TakeStore::open_project(project_dir).map_err(|e| e.to_string())?;
    let Selected {
        take,
        frame,
        marker,
    } = selected;
    let plan = frame.restore_plan();
    let folder = super::capture::Folder::new(project_dir).map_err(|e| e.to_string())?;
    let path = folder.path().join("restore.thrum-rec");
    let recording = store.write_replay(take, &path).map_err(|e| e.to_string())?;
    let digests: BTreeMap<u64, u64> = recording.digests().collect();
    let first = recording.first_tick();
    let recorded = digests
        .get(&plan.tick)
        .map(|digest| format!("{digest:016x}"))
        .ok_or_else(|| format!("the take's recording does not hold tick {}", plan.tick))?;

    // What the take read there, then what this call asks for.
    let kept: Vec<_> = take
        .readings
        .iter()
        .filter(|reading| reading.tick == plan.tick)
        .collect();
    let mut asked: Vec<Value> = kept.iter().map(|reading| reading.query.clone()).collect();
    asked.extend(
        reads
            .iter()
            .filter(|read| !asked.contains(read))
            .cloned()
            .collect::<Vec<_>>(),
    );
    // The start state holds the world's own settings. A screen's come from the take's snapshot.
    let local: Vec<(String, Value)> = take.settings["controls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|control| control["owner"] == "local")
        .filter_map(|control| {
            Some((
                control["key"].as_str()?.to_owned(),
                control["value"].clone(),
            ))
        })
        .collect();
    let paused = Replayer {
        project_dir,
        environment,
        mode,
        target,
        recording: &path,
        slots: Some(folder.slots()),
        first,
        last: digests.keys().next_back().copied().unwrap_or(first),
    }
    .pause_at(plan.tick, frame.extent, &local, &asked)?;

    let digest = paused
        .digests
        .iter()
        .rev()
        .find(|(tick, _)| *tick == plan.tick)
        .and_then(|(_, digest)| digest.as_str())
        .ok_or_else(|| format!("the replay gave no digest at tick {}", plan.tick))?;
    if digest != recorded {
        return Err(format!(
            "the replay reached tick {} with digest {digest}, and the take recorded {recorded}",
            plan.tick
        ));
    }
    let png = paused.picture["png"]
        .as_str()
        .and_then(|png| STANDARD.decode(png).ok())
        .ok_or("the restored picture has no PNG")?;
    let sha256 = format!("{:x}", Sha256::digest(&png));
    let restored = store.root().with_file_name("restored");
    std::fs::create_dir_all(&restored).map_err(|e| e.to_string())?;
    let file = restored.join(format!(
        "{}-f{}-{target}.png",
        &take.id.to_hex()[..12],
        frame.frame_index
    ));
    std::fs::write(&file, &png).map_err(|e| e.to_string())?;
    let readings: Vec<Value> = asked
        .into_iter()
        .zip(paused.readings)
        .enumerate()
        .map(|(at, (query, value))| {
            let matched = kept.get(at).map(|reading| reading.value == value);
            json!({"query": query, "value": value, "matched": matched})
        })
        .collect();
    let picture = &paused.picture;
    Ok(json!({
        "marker": marker,
        "take_id": take.id.to_hex(),
        "label": take.label,
        "frame_index": frame.frame_index,
        "mode": take.manifest.sequence.mode(),
        "target": target,
        "adapter": paused.status["adapter"],
        "paused": true,
        "tick": plan.tick,
        "offset": plan.tick - take.start_state.tick,
        "game_tick": paused.status["game_tick"],
        "digest": digest,
        "digest_matched": true,
        "exact_fraction": plan.exact_fraction,
        "marked": {
            "older_tick": plan.older_tick,
            "newer_tick": plan.newer_tick,
            "fraction": plan.fraction,
        },
        "readings": readings,
        "picture": {
            "path": file.display().to_string(),
            "sha256": sha256,
            // Between two ticks the retained picture is of another moment, so no match is claimed.
            "matched": plan.exact_fraction.then(|| {
                frame.picture.as_ref().map(|kept| kept.sha256 == sha256)
            }).flatten(),
            "session": picture["session"],
            "submission": picture["submission"],
            "older_tick": picture["older_tick"],
            "newer_tick": picture["newer_tick"],
            "fraction": picture["fraction"],
            "extent": picture["extent"],
        },
    }))
}

fn target_mode(target: &str) -> Result<Mode, String> {
    match target {
        "offscreen" => Ok(Mode::Offscreen),
        "chrome-webgpu" => Ok(Mode::Web),
        other => Err(format!(
            "unsupported replay target `{other}`; choose offscreen or chrome-webgpu"
        )),
    }
}

/// Keep the digest the replaying game computed at a tick. Each frame starts the replay again, so
/// a tick is reached more than once and must agree with itself.
fn note_digest(
    fresh: &mut BTreeMap<u64, String>,
    tick: &Value,
    digest: &Value,
) -> Result<(), String> {
    let (Some(tick), Some(digest)) = (tick.as_u64(), digest.as_str()) else {
        return Err("the replay reported a tick with no digest".to_owned());
    };
    match fresh.insert(tick, digest.to_owned()) {
        Some(before) if before != digest => Err(format!(
            "two replays of tick {tick} disagree: {before} and {digest}"
        )),
        _ => Ok(()),
    }
}

/// The recording submitted to the SDK, removed when the replay ends.
struct Submitted(PathBuf);

impl Submitted {
    fn in_project(project_dir: &Path) -> Result<Self, String> {
        let directory = project_dir.join("target");
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        Ok(Self(
            directory.join(format!(".take-{}.thrum-rec", std::process::id())),
        ))
    }
}

impl Drop for Submitted {
    fn drop(&mut self) {
        let _removed = std::fs::remove_file(&self.0);
    }
}

pub(super) fn send_and_wait(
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
