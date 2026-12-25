//! Replay a retained take under its recorded rules through the SDK.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use thrum_review::{CameraDescriptor, TakeStore, rule_set_to_hex};

use crate::{
    ProcessEnvironment, Result,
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
) -> Result<Value> {
    let mode = target_mode(target)?;

    let store = TakeStore::open_project(project_dir)?;
    let id = resolve_take_id(&store, take_hex, label)?;
    let take = store.open_take(id)?;
    // The SDK installs the retained start state and admits only the turn's own commits.
    let submitted = Submitted::in_project(project_dir)?;
    let recording = store.write_replay(&take, &submitted.0)?;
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

    let replayer = Replayer {
        project_dir,
        environment,
        mode,
        target,
        recording: recording_path,
        slots: None,
        first,
        last,
    };
    let mut replay: Option<Replay> = None;
    for frame in &take.captures {
        let target_tick = frame.newer_tick;
        // One game plays the whole take. Only a frame that goes back, or has another size, needs
        // another.
        let game = match replay.take() {
            Some(game) if game.extent == frame.extent && game.tick <= target_tick => game,
            _ => replayer.start(frame.extent, &[])?,
        };
        let game = replay.insert(game);
        for (tick, digest) in game.go_to(target_tick)? {
            note_digest(&mut fresh_digests, &tick, &digest)?;
        }
        let pic_result = &game.picture;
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

/// Plays a take's recording in a game of its own, from its start.
pub(super) struct Replayer<'a> {
    pub(super) project_dir: &'a Path,
    pub(super) environment: &'a ProcessEnvironment,
    pub(super) mode: Mode,
    pub(super) target: &'a str,
    pub(super) recording: &'a Path,
    /// A save folder to use in place of the player's own.
    pub(super) slots: Option<PathBuf>,
    pub(super) first: u64,
    pub(super) last: u64,
}

impl Replayer<'_> {
    /// Start the game with these settings, stopped before the recording's first commit.
    pub(super) fn start(&self, extent: [u32; 2], settings: &[(String, Value)]) -> Result<Replay> {
        let [width, height] = extent;
        let mut command = GameCommand {
            mode: self.mode,
            web_debug_names: self.environment.web_debug_names,
            mcp: true,
            json: true,
            trace_size: Some(extent),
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
            |cargo, path| launch::agent_game(cargo, &command, path, &self.environment.browser),
        )?;
        game.wait_for_link()?;
        let mut replay = Replay {
            game,
            serial: 0,
            extent,
            last: self.last,
            tick: self.first,
            prepared: None,
            picture: Value::Null,
        };
        // The first answer says that the link is up.
        replay.ask(json!({"request": "status"}))?;
        for (key, value) in settings {
            replay.ask(json!({"request": "set_setting", "key": key, "value": value}))?;
        }
        Ok(replay)
    }
}

/// One game playing a recording, stopped on one committed tick after another.
pub(super) struct Replay {
    game: launch::AgentGame,
    serial: u64,
    extent: [u32; 2],
    /// The recording's last tick.
    last: u64,
    /// The tick it stands on.
    tick: u64,
    /// The next tick, when the replay is ready to commit it.
    prepared: Option<u64>,
    /// The picture of `tick`, once one was taken.
    pub(super) picture: Value,
}

impl Replay {
    pub(super) fn ask(&mut self, request: Value) -> Result<Value> {
        Ok(self.ask_all(vec![request])?.remove(0))
    }

    /// Send several requests in one trip and return their replies in order.
    fn ask_all(&mut self, requests: Vec<Value>) -> Result<Vec<Value>> {
        let steps: Vec<_> = requests
            .iter()
            .map(|sent| sent["request"].clone())
            .collect();
        let replies = send_all(&mut self.game, &mut self.serial, requests)?;
        for (step, reply) in steps.iter().zip(&replies) {
            if let Some(error) = reply.get("error") {
                let step = step.as_str().unwrap_or_default();
                let tick = self.tick;
                return Err(
                    format!("the replay's {step} failed after tick {tick}: {error}").into(),
                );
            }
        }
        Ok(replies)
    }

    /// Play on to `tick` and picture it. Returns every tick it passed and the digest it computed
    /// there.
    pub(super) fn go_to(&mut self, tick: u64) -> Result<Vec<(Value, Value)>> {
        let mut digests = Vec::new();
        if self.tick == tick && !self.picture.is_null() {
            return Ok(digests);
        }
        // A replay stops one commit before the tick it is asked for. The first frame is the start
        // state itself, which is there before the turn's first commit, or alone in a still.
        let commit = tick > self.tick;
        let asked = if commit {
            tick
        } else {
            (tick + 1).min(self.last)
        };
        let mut trip = Vec::new();
        if self.prepared != Some(asked) {
            trip.push(json!({
                "request": "trace_prepare",
                "tick": asked,
                "viewport": self.extent,
                "digests": true,
            }));
        }
        if commit {
            trip.push(json!({"request": "trace_commit"}));
        }
        trip.push(json!({"request": "picture"}));
        let mut replies = self.ask_all(trip)?;
        self.picture = replies
            .pop()
            .map_or(Value::Null, |mut reply| reply["result"].take());
        for mut reply in replies {
            let row = &mut reply["result"];
            if let Some(rows) = row["digests"].as_array_mut() {
                digests.extend(
                    rows.iter_mut()
                        .map(|row| (row["tick"].take(), row["digest"].take())),
                );
            } else {
                digests.push((row["tick"].take(), row["digest"].take()));
            }
        }
        self.prepared = (!commit).then_some(asked);
        self.tick = tick;
        if self.picture["newer_tick"] != tick {
            return Err(format!(
                "the replay pictured tick {} instead of tick {tick}",
                self.picture["newer_tick"]
            )
            .into());
        }
        Ok(digests)
    }

    /// The camera `picture` was drawn through, once the game keeps frame costs.
    pub(super) fn camera(&mut self) -> Result<Option<CameraDescriptor>> {
        let request = json!({
            "request": "frame_costs",
            "operation": "read",
            "session": self.picture["session"],
            "submission": self.picture["submission"],
        });
        let report = self.ask(request)?;
        Ok(super::capture::camera(&report["result"]["view"]))
    }

    fn read(&mut self, query: &Value) -> Result<Value> {
        let mut reply = self.ask(query.clone())?;
        if reply["tick"] != self.tick {
            return Err(format!("a read missed tick {}", self.tick).into());
        }
        Ok(reply["result"].take())
    }
}

/// The settings of the screen that a take was made with, which no world holds.
pub(crate) fn local_settings(take: &thrum_review::Take) -> Vec<(String, Value)> {
    let controls = take.settings["controls"].as_array().into_iter().flatten();
    controls
        .filter(|control| control["owner"] == "local")
        .filter_map(|control| {
            Some((
                control["key"].as_str()?.to_owned(),
                control["value"].clone(),
            ))
        })
        .collect()
}

/// Bring a retained frame's world back, live and paused, from its take alone.
pub(super) fn restore(
    project_dir: &Path,
    environment: &ProcessEnvironment,
    selected: &Selected,
    target: &str,
    reads: &[Value],
) -> Result<Value> {
    let mode = target_mode(target)?;
    let store = TakeStore::open_project(project_dir)?;
    let Selected {
        take,
        frame,
        marker,
    } = selected;
    let plan = frame.restore_plan();
    let folder = super::capture::Folder::new(project_dir)?;
    let path = folder.path().join("restore.thrum-rec");
    let recording = store.write_replay(take, &path)?;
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
    let local = local_settings(take);
    let mut replay = Replayer {
        project_dir,
        environment,
        mode,
        target,
        recording: &path,
        slots: Some(folder.slots()),
        first,
        last: digests.keys().next_back().copied().unwrap_or(first),
    }
    .start(frame.extent, &local)?;
    let digests = replay.go_to(plan.tick)?;
    let read = asked
        .iter()
        .map(|query| replay.read(query))
        .collect::<Result<Vec<_>>>()?;
    let status = replay.ask(json!({"request": "status"}))?["result"].take();

    let digest = digests
        .iter()
        .rev()
        .find(|(tick, _)| *tick == plan.tick)
        .and_then(|(_, digest)| digest.as_str())
        .ok_or_else(|| format!("the replay gave no digest at tick {}", plan.tick))?;
    if digest != recorded {
        return Err(format!(
            "the replay reached tick {} with digest {digest}, and the take recorded {recorded}",
            plan.tick
        )
        .into());
    }
    let png = replay.picture["png"]
        .as_str()
        .and_then(|png| STANDARD.decode(png).ok())
        .ok_or("the restored picture has no PNG")?;
    let sha256 = format!("{:x}", Sha256::digest(&png));
    let restored = store.root().with_file_name("restored");
    crate::fs::create_dir_all(&restored)?;
    let file = restored.join(format!(
        "{}-f{}-{target}.png",
        &take.id.to_hex()[..12],
        frame.frame_index
    ));
    crate::fs::write(&file, &png)?;
    let readings: Vec<Value> = asked
        .into_iter()
        .zip(read)
        .enumerate()
        .map(|(at, (query, value))| {
            let matched = kept.get(at).map(|reading| reading.value == value);
            json!({"query": query, "value": value, "matched": matched})
        })
        .collect();
    let picture = &replay.picture;
    Ok(json!({
        "marker": marker,
        "take_id": take.id.to_hex(),
        "label": take.label,
        "frame_index": frame.frame_index,
        "mode": take.manifest.sequence.mode(),
        "target": target,
        "adapter": status["adapter"],
        "paused": true,
        "tick": plan.tick,
        "offset": plan.tick - take.start_state.tick,
        "game_tick": status["game_tick"],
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

fn target_mode(target: &str) -> Result<Mode> {
    match target {
        "offscreen" => Ok(Mode::Offscreen),
        "chrome-webgpu" => Ok(Mode::Web),
        other => Err(format!(
            "unsupported replay target `{other}`; choose offscreen or chrome-webgpu"
        )
        .into()),
    }
}

/// Keep the digest the replaying game computed at a tick. A replay that goes on tells again the
/// tick it stood on, which must agree with itself.
pub(super) fn note_digest(
    fresh: &mut BTreeMap<u64, String>,
    tick: &Value,
    digest: &Value,
) -> Result<()> {
    let (Some(tick), Some(digest)) = (tick.as_u64(), digest.as_str()) else {
        return Err("the replay reported a tick with no digest".into());
    };
    match fresh.insert(tick, digest.to_owned()) {
        Some(before) if before != digest => {
            Err(format!("two replays of tick {tick} disagree: {before} and {digest}").into())
        }
        _ => Ok(()),
    }
}

/// The recording submitted to the SDK, removed when the replay ends.
struct Submitted(PathBuf);

impl Submitted {
    fn in_project(project_dir: &Path) -> Result<Self> {
        let directory = project_dir.join("target");
        crate::fs::create_dir_all(&directory)?;
        Ok(Self(
            directory.join(format!(".take-{}.thrum-rec", std::process::id())),
        ))
    }
}

impl Drop for Submitted {
    fn drop(&mut self) {
        let _removed = crate::fs::remove_file(&self.0);
    }
}

pub(super) fn send_and_wait(
    game: &mut launch::AgentGame,
    serial: &mut u64,
    request: Value,
) -> Result<Value> {
    Ok(send_all(game, serial, vec![request])?.remove(0))
}

/// Send requests in one trip and wait for a reply to each, in order.
fn send_all(
    game: &mut launch::AgentGame,
    serial: &mut u64,
    mut requests: Vec<Value>,
) -> Result<Vec<Value>> {
    let first = *serial + 1;
    for request in &mut requests {
        *serial += 1;
        request["id"] = (*serial).into();
    }
    let mut replies: Vec<Option<Value>> = vec![None; requests.len()];
    let mut start = Instant::now();
    loop {
        if let Some(status) = game.exited()? {
            return Err(format!("replay game exited early: {status}").into());
        }
        let events = game
            .tools
            .bridge
            .poll(&json!({"client": "mcp", "requests": requests}))
            .ok_or_else(|| "cannot open dev link client for replay".to_owned())?;
        requests.clear();
        for message in events {
            let at = message["id"]
                .as_u64()
                .and_then(|id| usize::try_from(id.checked_sub(first)?).ok());
            let Some(reply) = at.and_then(|at| replies.get_mut(at)) else {
                continue;
            };
            if message["progress"]["tick"].is_u64() {
                start = Instant::now();
            } else if message.get("event").is_none() {
                *reply = Some(message);
            }
        }
        if replies.iter().all(Option::is_some) {
            return Ok(replies.into_iter().flatten().collect());
        }
        if start.elapsed() >= REPLAY_DEADLINE {
            return Err("timed out waiting for replay response from SDK".into());
        }
        game.tools
            .bridge
            .wait_for_reply("mcp", REPLAY_DEADLINE.saturating_sub(start.elapsed()));
    }
}
