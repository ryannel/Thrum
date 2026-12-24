//! Repeat real tool input on the paused game. The only history of worlds
//! is TestGame's undo window. This client retains a plan and one comparison.
pub(crate) mod motion;
mod plan;
mod recorded;
pub(crate) mod retain;
pub(super) use recorded::recorded_plan;
pub(super) use retain::TurnEvents;

/// Turn one `read` argument into the request it stands for.
pub(super) fn one_read(value: &Value) -> Result<Value> {
    plan::read(value)
}
#[cfg(test)]
mod tests;
use self::plan::Plan;
use super::{Connection, Result, Session, Value, json};
use crate::refusal::Refusal;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::time::Instant;

const MAX_RESULT: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct History {
    last: Option<Plan>,
    reference: Option<Comparison>,
    pinned: bool,
    revision: u64,
}

struct Comparison {
    label: Value,
    plan: Plan,
    start: Value,
    samples: Vec<Value>,
}

fn elapsed(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.
}

fn checked(reply: Value) -> Result<Value> {
    if reply.get("error").is_some() {
        return Err(reply.to_string().into());
    }
    Ok(reply)
}

fn error(why: &(dyn std::error::Error + 'static)) -> Value {
    crate::refusal::document_as(why, "experiment-refused")
}

impl Session<'_> {
    pub(super) fn experiment(&mut self, input: &Value) -> Value {
        let start = Instant::now();
        let mut receipt = Value::Null;
        let mut observing = None;
        // What the finished turn leaves to keep, or why nothing can be kept.
        let mut kept: Result<retain::RetainedContext> = Err(
            "this game keeps no recording to replay, because status has no recording.inspect"
                .into(),
        );
        let result = (|| -> Result<Option<Comparison>> {
            let plan = Plan::parse(input, self.experiments.last.as_ref())?;
            receipt = self.saved_edits(&mut observing)?;
            let art = match &self.running {
                Some(Connection::Owned(game)) => game.experiment_art(),
                _ => None,
            };
            let _gate = art.as_ref().map(|(watch, _)| watch.admission());
            if receipt.get("error").is_some() {
                // Keep diagnostics primary. A refused save never runs the
                // inputs or replaces the comparison. Show what is still live.
                match self.running_picture() {
                    Ok(picture) => receipt["running"] = picture,
                    Err(why) => receipt["running_error"] = why.to_string().into(),
                }
                return Ok(None);
            }
            if let Some((watch, drawn)) = &art
                && watch.published() > *drawn
            {
                return Err(
                    "another art edit arrived before sampling. Retry the experiment".into(),
                );
            }
            let advancing = plan.frames != [0];
            // A still cannot change the playhead. Read its status, fields
            // and picture together so a one-frame edit costs one trip.
            let (mark, first) = if advancing {
                (checked(self.wire("mark", json!({}))?)?, None)
            } else {
                let mut requests = vec![json!({"request":"status"})];
                requests.extend(plan.requests(0, 0));
                let mut replies = self.batch(requests)?;
                (checked(replies.remove(0))?, Some(replies))
            };
            let anchor = json!({"tick":mark["tick"],"digest":mark["result"]["digest"]});
            if !advancing && mark["result"]["paused"] != true {
                return Err("pause the game before taking an experiment picture".into());
            }
            if input.get("frames").is_none()
                && let Some(previous) = &self.experiments.reference
                && previous.start != anchor
            {
                return Err("the paused world changed. Reach the approach and supply frames to start a new comparison".into());
            }
            let tick = mark["tick"].as_u64().ok_or("missing committed tick")?;
            if advancing
                && *plan.frames.last().expect("frame")
                    > mark["result"]["limit"].as_u64().unwrap_or_default()
            {
                return Err("last sample is beyond this game's rewind window".into());
            }

            // Only a game that retains its recording has a turn to keep, so ask no other for one.
            let started = self.inspect_live.then(|| self.turn_start(tick, &anchor));
            self.turn_events = Some(TurnEvents::default());

            // Even a refused action, read or picture must return to the mark.
            let sampled = self.sample(&plan, start, tick, first);
            let events = self.turn_events.take().expect("turn under way");
            if sampled.is_ok()
                && let Some(started) = started
            {
                let end = tick.saturating_add(*plan.frames.last().expect("frame"));
                kept = started.and_then(|start| {
                    Ok(retain::RetainedContext {
                        start,
                        recording_bytes: self.export_recording_bytes(tick, end)?,
                        events: events.finish()?,
                    })
                });
            }
            if advancing {
                let restored = self.wire("rewind", json!({"mark":mark["result"]["mark"]}))?;
                if restored["tick"] != tick
                    || restored["result"]["digest"] != anchor["digest"]
                    || restored.get("error").is_some()
                {
                    return Err(
                        json!({"error":"Could not return to the marked world. Check status before continuing.",
                        "error_code":"rewind-failed","expected":anchor,"reply":restored,
                        "sample_error":sampled.err().map(|why| why.to_string())}).to_string().into(),
                    );
                }
            }
            let samples = sampled?;
            Ok(Some(Comparison {
                plan,
                label: input["label"].clone(),
                start: anchor,
                samples,
            }))
        })();
        // A refused step leaves the turn early.
        self.turn_events = None;
        // Release even on a refusal or a bad read. Never replace a known
        // comparison with a sequence the watcher could no longer confirm.
        let confirmed = observing
            .map(|id| {
                self.wire("observed_edits", json!({"receipt":id}))
                    .and_then(checked)
            })
            .transpose();
        let mut result = match result {
            Ok(None) => receipt.take(),
            Ok(Some(turn)) => match confirmed {
                Ok(_) => {
                    let take = kept.and_then(|context| {
                        retain::persist_take(self.game, &turn.plan, input, &turn.samples, context)
                    });
                    let mut compared = self.experiments.compare(turn, input);
                    match take {
                        Ok(take) => compared["take"] = take,
                        // The pictures are still worth having. Say plainly that nothing was
                        // kept, so a pin is never reported for a turn the store doesn't hold.
                        Err(why) => {
                            compared["take_error"] = why.to_string().into();
                            if input["pin"] == true {
                                compared["pinned"] = false.into();
                            }
                        }
                    }
                    compared
                }
                Err(why) => error(why.as_ref()),
            },
            Err(why) => error(why.as_ref()),
        };
        if !receipt.is_null() {
            result["reload"] = receipt;
        }
        result["session"] = self.generation.into();
        result["elapsed_ms"] = elapsed(start).into();
        result
    }

    /// Read what the turn starts from before it steps. The world image and the digest and seed
    /// beside it come in one reply, at one commit.
    fn turn_start(&mut self, tick: u64, anchor: &Value) -> Result<retain::TurnStart> {
        let mut replies = self
            .batch(vec![
                json!({"request":"status"}),
                json!({"request":"settings"}),
                json!({"request":"take_reload_handoff"}),
            ])?
            .into_iter()
            .map(checked);
        let mut next = || replies.next().expect("one reply for each request");
        let (status, settings, mut image) = (next()?, next()?, next()?);
        if image["tick"] != tick || image["result"]["digest"] != anchor["digest"] {
            return Err("the start state is not the world the turn starts from".into());
        }
        let digest = anchor["digest"].as_str().ok_or("missing start digest")?;
        let Value::String(handoff) = image["result"]["handoff"].take() else {
            return Err("missing start state".into());
        };
        Ok(retain::TurnStart {
            assets: status["result"]["assets"].clone(),
            settings: settings["result"].clone(),
            tick,
            digest: u64::from_str_radix(digest, 16)?,
            seed: image["result"]["seed"].as_u64().ok_or("missing seed")?,
            image: handoff.into_bytes(),
        })
    }

    /// The recording that holds the world at `from` and every commit after it through `tick`.
    fn export_recording_bytes(&mut self, from: u64, tick: u64) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut offset = 0;
        loop {
            let reply = self.wire(
                "trace_recording",
                json!({"offset":offset,"tick":tick,"from":from}),
            )?;
            if reply.get("error").is_some() {
                return Err(reply.to_string().into());
            }
            let fragment = reply["result"]["fragment"]
                .as_str()
                .ok_or("missing recording fragment")?;
            out.extend_from_slice(fragment.as_bytes());
            offset += fragment.len();
            if offset > 128 * 1024 * 1024 {
                return Err("recording exceeds 128 MiB".into());
            }
            if reply["result"]["complete"] == true {
                return Ok(out);
            }
            if fragment.is_empty() {
                return Err("incomplete recording transfer".into());
            }
        }
    }

    fn saved_edits(&mut self, observing: &mut Option<u64>) -> Result<Value> {
        match &mut self.running {
            None => Err(Refusal::new(
                "no-running-game",
                "start a game before running an experiment",
            )
            .into()),
            Some(Connection::Owned(game)) => Ok(game.reload()),
            Some(Connection::Scene(_)) => Err(Refusal::new(
                "not-in-a-scene",
                "an engine scene has no turn to play again: set a setting, step and take a picture",
            )
            .into()),
            Some(Connection::Attached { .. }) => {
                let mut reply = checked(self.wire("await_edits", json!({"observe":true}))?)?;
                if reply["observing"] == true {
                    *observing = reply["id"].as_u64();
                }
                let revision = reply["result"]["revision"]
                    .as_u64()
                    .ok_or("missing watcher revision")?;
                let mut receipt = reply["result"]["receipt"].take();
                if receipt.is_null()
                    || (revision == self.experiments.revision && receipt.get("error").is_none())
                {
                    receipt = json!({"reloaded":[]});
                }
                receipt["watch_revision"] = revision.into();
                self.experiments.revision = revision;
                Ok(receipt)
            }
        }
    }

    fn running_picture(&mut self) -> Result<Value> {
        let mut replies = self.batch(vec![
            json!({"request":"status"}),
            json!({"request":"picture"}),
        ])?;
        let mut picture = checked(replies.pop().expect("requested picture"))?;
        let status = checked(replies.pop().expect("requested status"))?;
        let frame = picture["result"].take();
        if status["result"]["paused"] != true
            || frame["newer_tick"] != status["tick"]
            || frame["fraction"].as_f64() != Some(1.)
            || !frame["png"].is_string()
            || !frame["submission"].is_u64()
        {
            return Err("could not confirm the paused game after the refusal".into());
        }
        Ok(
            json!({"tick":status["tick"],"digest":status["result"]["digest"],"frame":frame,"image":0}),
        )
    }

    fn sample(
        &mut self,
        plan: &Plan,
        start: Instant,
        tick: u64,
        mut first: Option<Vec<Value>>,
    ) -> Result<Vec<Value>> {
        let mut at = 0;
        let mut bytes = 0;
        let mut samples = Vec::new();
        for &offset in &plan.frames {
            let mut replies = match first.take() {
                Some(replies) => replies,
                None => self.batch(plan.requests(at, offset))?,
            };
            let observed = elapsed(start);
            if let Some(refused) = replies.iter().find(|reply| reply.get("error").is_some()) {
                return Err(refused.to_string().into());
            }
            let mut picture = replies.pop().expect("picture requested");
            let frame = picture["result"].take();
            let target = tick.checked_add(offset).ok_or("tick overflow")?;
            let mut row = json!({"offset":offset,"observed_ms":observed});
            if plan.read.is_some() {
                let mut read = replies.pop().expect("read requested");
                if read["tick"] != target {
                    return Err("the read missed the requested tick".into());
                }
                row["state"] = read["result"].take();
            }
            if picture["tick"] != target
                || frame["newer_tick"] != target
                || frame["fraction"].as_f64() != Some(1.)
                || !frame["submission"].is_u64()
            {
                return Err("the submitted picture missed the requested committed tick".into());
            }
            let png = frame["png"].as_str().ok_or("missing submitted PNG")?;
            bytes += png.len() + row.to_string().len();
            if bytes > MAX_RESULT {
                return Err(
                    "sequence exceeds 8 MiB. Request fewer frames or a narrower read".into(),
                );
            }
            row["sha256"] = format!("{:x}", Sha256::digest(STANDARD.decode(png)?)).into();
            row["frame"] = frame;
            samples.push(row);
            at = offset;
        }
        Ok(samples)
    }
}

impl History {
    fn compare(&mut self, current: Comparison, input: &Value) -> Value {
        let previous = self.reference.as_ref().filter(|prior| {
            prior.start == current.start && prior.plan.frames == current.plan.frames
        });
        let mut rows = Vec::new();
        let mut images = Vec::new();
        for (index, sample) in current.samples.iter().enumerate() {
            let mut row = sample.clone();
            let png = row["frame"]
                .as_object_mut()
                .expect("picture")
                .remove("png")
                .expect("checked PNG");
            if let Some(prior) = previous {
                let other = &prior.samples[index];
                row["png_changed"] = (sample["sha256"] != other["sha256"]).into();
                row["previous_sha256"] = other["sha256"].clone();
                if current.plan.read.is_some() && current.plan.read == prior.plan.read {
                    row["previous_state"] = other["state"].clone();
                }
                if input["pairs"] == true {
                    row["previous_image"] = images.len().into();
                    images.push(other["frame"]["png"].clone());
                }
            }
            row["image"] = images.len().into();
            images.push(png);
            rows.push(row);
        }
        let replace = previous.is_none() || !self.pinned || input.get("pin").is_some();
        let pinned = input["pin"]
            .as_bool()
            .unwrap_or(self.pinned && previous.is_some());
        let reply = json!({"start":current.start,"label":current.label,"samples":rows,
            "comparison":previous.map(|prior|json!({"label":prior.label,
                "same_actions":prior.plan.actions == current.plan.actions})),
            "pinned":pinned, "images":images});
        self.last = Some(current.plan.clone());
        self.pinned = pinned;
        if replace {
            self.reference = Some(current);
        }
        reply
    }
}
