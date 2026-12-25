//! Repeat real tool input on the paused game. The only history of worlds
//! is TestGame's undo window. This client retains a plan and one comparison.
//!
//! The first experiment after a save has nothing to compare with, so it plays the plan twice: on the
//! rules and assets that still run, and again once the saved ones do.
mod different;
pub(crate) mod moment;
pub(crate) mod motion;
mod plan;
mod recorded;
pub(crate) mod retain;
pub(super) use different::small;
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
    /// Whether the client was sent these pictures.
    seen: bool,
}

/// A plan played from the paused tick, which is where the game stands again.
struct Turn {
    start: Value,
    samples: Vec<Value>,
    /// What it leaves to keep, or why nothing can be kept.
    kept: Result<retain::RetainedContext>,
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
        let mut kept = None;
        let result = (|| -> Result<Option<Comparison>> {
            let plan = Plan::parse(input, self.experiments.last.as_ref())?;
            let before = self.show_before(&plan, input)?;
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
            let turn = self.play(&plan, true)?;
            if let Some(before) = before
                && receipt["world"] == "kept"
            {
                self.experiments.follow(&before, &turn.start);
            }
            kept = Some(turn.kept);
            Ok(Some(Comparison {
                plan,
                label: input["label"].clone(),
                start: turn.start,
                samples: turn.samples,
                seen: true,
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
                    let take = kept.expect("a turn was played").and_then(|context| {
                        retain::persist_take(self.game, &turn.plan, input, &turn.samples, context)
                    });
                    let mut compared = self
                        .experiments
                        .compare(turn, input)
                        .unwrap_or_else(|why| error(why.as_ref()));
                    match take {
                        Ok(take) => {
                            compared["take"] = json!({"id":take["id"],"pinned":take["pinned"]});
                        }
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

    /// Play the plan on what runs now, when a save waits and nothing yet shows how it was. Returns
    /// where the game stands when one does.
    fn show_before(&mut self, plan: &Plan, input: &Value) -> Result<Option<Value>> {
        let waits = match &self.running {
            Some(Connection::Owned(game)) => game.save_waits(),
            _ => false,
        };
        if !waits {
            return Ok(None);
        }
        let status = checked(self.wire("status", json!({}))?)?;
        let anchor = json!({"tick":status["tick"],"digest":status["result"]["digest"]});
        if self.experiments.compares(plan, &anchor) {
            return Ok(Some(anchor));
        }
        let turn = self.play(plan, false)?;
        self.experiments.pinned = input["pin"] == true;
        self.experiments.reference = Some(Comparison {
            label: "before this save".into(),
            plan: plan.clone(),
            start: turn.start,
            samples: turn.samples,
            seen: false,
        });
        Ok(Some(anchor))
    }

    /// Play the plan, picture it and go back.
    fn play(&mut self, plan: &Plan, keep: bool) -> Result<Turn> {
        let advancing = plan.frames != [0];
        // A still cannot change the playhead. Read its status, fields
        // and picture together so a one-frame edit costs one trip.
        let (mark, first) = if advancing {
            (checked(self.wire("mark", json!({}))?)?, None)
        } else {
            let mut requests = vec![json!({"request":"status"})];
            requests.extend(sampled(plan, 0, 0));
            let mut replies = self.batch(requests)?;
            (checked(replies.remove(0))?, Some(replies))
        };
        let anchor = json!({"tick":mark["tick"],"digest":mark["result"]["digest"]});
        if !advancing && mark["result"]["paused"] != true {
            return Err("pause the game before taking an experiment picture".into());
        }
        let tick = mark["tick"].as_u64().ok_or("missing committed tick")?;
        if advancing
            && *plan.frames.last().expect("frame")
                > mark["result"]["limit"].as_u64().unwrap_or_default()
        {
            return Err("last sample is beyond this game's rewind window".into());
        }

        // Only a game that retains its recording has a turn to keep, so ask no other for one.
        let started = (keep && self.inspect_live).then(|| self.turn_start(tick, &anchor));
        self.turn_events = Some(TurnEvents::default());

        // Even a refused action, read or picture must return to the mark.
        let samples = self.sample(plan, tick, first);
        let events = self.turn_events.take().expect("turn under way");
        let mut kept = Err(
            "this game keeps no recording to replay, because status has no recording.inspect"
                .into(),
        );
        if samples.is_ok()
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
                    "sample_error":samples.err().map(|why| why.to_string())}).to_string().into(),
                );
            }
        }
        Ok(Turn {
            start: anchor,
            samples: samples?,
            kept,
        })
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
        tick: u64,
        mut first: Option<Vec<Value>>,
    ) -> Result<Vec<Value>> {
        let mut at = 0;
        let mut bytes = 0;
        let mut samples = Vec::new();
        for &offset in &plan.frames {
            let mut replies = match first.take() {
                Some(replies) => replies,
                None => self.batch(sampled(plan, at, offset))?,
            };
            if let Some(refused) = replies.iter().find(|reply| reply.get("error").is_some()) {
                return Err(refused.to_string().into());
            }
            let mut picture = replies.pop().expect("picture requested");
            let frame = picture["result"].take();
            let target = tick.checked_add(offset).ok_or("tick overflow")?;
            let mut row = json!({"offset":offset});
            if plan.read.is_some() {
                let mut read = replies.pop().expect("read requested");
                if read["tick"] != target {
                    return Err("the read missed the requested tick".into());
                }
                row["state"] = read["result"].take();
            }
            row["world"] = replies.pop().expect("world requested")["result"].take();
            if picture["tick"] != target
                || frame["newer_tick"] != target
                || frame["fraction"].as_f64() != Some(1.)
                || !frame["submission"].is_u64()
            {
                return Err("the submitted picture missed the requested committed tick".into());
            }
            let png = frame["png"].as_str().ok_or("missing submitted PNG")?;
            bytes += png.len() + row["state"].to_string().len();
            if bytes > MAX_RESULT {
                return Err(
                    "sequence exceeds 8 MiB. Request fewer frames or a narrower read".into(),
                );
            }
            row["frame"] = frame;
            samples.push(row);
            at = offset;
        }
        Ok(samples)
    }
}

/// The plan's requests from one offset to the next, and a read of the whole world, which stays here
/// and is compared.
fn sampled(plan: &Plan, at: u64, offset: u64) -> Vec<Value> {
    let mut requests = plan.requests(at, offset);
    let seen = 1 + usize::from(plan.read.is_some());
    // Two pictures can be compared when neither owes anything to what was drawn before it.
    let picture = requests.last_mut().expect("a picture");
    picture["fresh"] = true.into();
    if offset == 0 {
        picture["starts"] = true.into();
    }
    requests.insert(requests.len() - seen, json!({"request":"world"}));
    requests
}

impl History {
    /// Whether the kept result shows this plan's ticks from this start.
    fn compares(&self, plan: &Plan, start: &Value) -> bool {
        let kept = self.reference.as_ref();
        kept.is_some_and(|prior| prior.start == *start && prior.plan.frames == plan.frames)
    }

    /// Compare on from `after` with what was kept from `before`. A save that changes the level
    /// changes the world that stands at the same tick.
    fn follow(&mut self, before: &Value, after: &Value) {
        if let Some(kept) = &mut self.reference
            && kept.start == *before
            && before["tick"] == after["tick"]
        {
            kept.start = after.clone();
        }
    }

    fn compare(&mut self, current: Comparison, input: &Value) -> Result<Value> {
        let compares = self.compares(&current.plan, &current.start);
        let previous = self.reference.as_ref().filter(|_| compares);
        let mut rows = Vec::new();
        let mut images = Vec::new();
        for (index, sample) in current.samples.iter().enumerate() {
            let png = &sample["frame"]["png"];
            let mut row = json!({"offset":sample["offset"]});
            if current.plan.read.is_some() {
                row["state"] = sample["state"].clone();
            }
            let mut news = true;
            if let Some(prior) = previous {
                let other = &prior.samples[index];
                let old = &other["frame"]["png"];
                if current.plan.read.is_some()
                    && current.plan.read == prior.plan.read
                    && other["state"] != sample["state"]
                {
                    row["previous_state"] = other["state"].clone();
                }
                row["world"] = different::worlds(&other["world"], &sample["world"]);
                let mut part = None;
                row["picture"] = if png == old {
                    json!({"changed":0})
                } else {
                    let before = different::image(old.as_str().ok_or("missing PNG")?)?;
                    let after = different::image(png.as_str().ok_or("missing PNG")?)?;
                    let mut told = different::pictures(&before, &after);
                    if told["changed"] == 0 && before != after {
                        told["slightly"] = true.into();
                    }
                    part = different::cut(&before, &told["box"])?;
                    told
                };
                // Only the part that changed is worth a second look at how it was.
                let was = match input["pairs"].as_bool() {
                    Some(true) => Some(old.clone()),
                    Some(false) => None,
                    None => part.map(Value::from),
                };
                if let Some(was) = was {
                    row["previous_image"] = images.len().into();
                    images.push(was);
                }
                news = !prior.seen || input["pairs"] == true || row["picture"]["changed"] != 0;
            }
            // The client has the picture already when nothing in it changed.
            if news {
                row["image"] = images.len().into();
                images.push(png.clone());
            }
            rows.push(row);
        }
        let replace = previous.is_none() || !self.pinned || input.get("pin").is_some();
        let pinned = input["pin"]
            .as_bool()
            .unwrap_or(self.pinned && previous.is_some());
        let mut reply = json!({"start":current.start,"samples":rows,"pinned":pinned});
        if !current.label.is_null() {
            reply["label"] = current.label.clone();
        }
        if let Some(prior) = previous {
            reply["comparison"] =
                json!({"same_actions":prior.plan.actions == current.plan.actions});
            if !prior.label.is_null() {
                reply["comparison"]["label"] = prior.label.clone();
            }
            let same = |row: &Value| row["picture"]["changed"] == 0 && row["world"] == json!([]);
            let slight = |row: &Value| row["picture"]["slightly"] == true;
            let rows = reply["samples"].as_array().map_or(&[][..], Vec::as_slice);
            if rows.iter().any(slight) && rows.iter().all(same) {
                reply["next"] =
                    "The picture differs only slightly at these ticks. Send pairs to look \
                    at both, or give later frames, such as [30], for a changed rule."
                        .into();
            } else if rows.iter().all(same) {
                reply["next"] = "Nothing differs at these ticks. A changed rule shows once it has \
                    run: give later frames, such as [30], and the actions that need it."
                    .into();
            }
        }
        if input["small"] == true {
            for image in &mut images {
                *image = small(image.as_str().ok_or("missing PNG")?)?.into();
            }
        }
        reply["images"] = images.into();
        self.last = Some(current.plan.clone());
        self.pinned = pinned;
        if replace {
            self.reference = Some(current);
        } else if let Some(kept) = &mut self.reference {
            kept.seen = false;
        }
        Ok(reply)
    }
}
