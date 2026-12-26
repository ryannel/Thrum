//! The `log` tool: what the game said, what went wrong in it, and what was refused.

use serde_json::{Value, json};

use super::{Connection, Session};
use crate::Result;

/// The newest rows of each line of source that a search answers with.
const FOUND: usize = 40;

/// What tells one failure from another. The words about a rule that hangs say for how long, so that
/// they differ each time.
fn which(row: &Value) -> Option<String> {
    if row["error_code"] == thrum_link::pulse::HANGS && !row["fault"].is_null() {
        return Some(row["fault"].to_string());
    }
    row["error"].as_str().map(str::to_owned)
}

impl Session<'_> {
    pub(super) fn log(&mut self, input: &Value) -> Result<Value> {
        let scene = matches!(self.running, Some(Connection::Scene(_)));
        if let Some(about) = input["about"].as_str().filter(|_| !scene) {
            return self.said_about(about, input);
        }
        if scene {
            let reply = self.wire("saves", json!({}))?;
            let refused = reply["result"]["refused_saves"].as_array();
            let rows = refused.into_iter().flatten();
            self.errors.extend(rows.map(|why| json!({"error": why})));
        }
        let mut answer = if self.running.is_some() && !scene {
            self.wire("log", input.clone())
                .map(|mut reply| reply["result"].take())
        } else {
            Ok(json!({}))
        };
        // A program that just ended for good is told once, beside what was kept of it.
        let mut errors: Vec<_> = std::mem::take(&mut self.errors).into();
        if let Err(why) = &answer {
            errors.push(crate::refusal::document(why.as_ref()));
            answer = Ok(json!({}));
        }
        // Every call that met the same failure has it. Here it is said once.
        let mut told = std::collections::BTreeSet::new();
        errors.retain(|row| which(row).is_none_or(|which| told.insert(which)));
        let mut answer = answer?;
        // A failure that answered a request was told there. This is the rest.
        for fault in answer["faults"].take().as_array_mut().into_iter().flatten() {
            if !errors.iter().any(|told| which(told) == which(fault)) {
                errors.push(fault.take());
            }
        }
        if let Some(notices) = answer["notices"].as_array_mut() {
            notices.retain(|notice| {
                let notice = notice.as_str().unwrap_or_default();
                let told = |row: &Value| {
                    let error = row["error"].as_str();
                    error.is_some_and(|error| notice.starts_with(error))
                };
                !errors.iter().any(told)
            });
        }
        if let Some(rows) = answer.as_object_mut() {
            rows.retain(|_, row| {
                !row.is_null() && row.as_array().is_none_or(|row| !row.is_empty())
            });
        }
        // Failures come first, because they are why most people ask.
        let mut log = json!({"errors": errors});
        for (name, rows) in answer.as_object_mut().into_iter().flatten() {
            log[name] = rows.take();
        }
        Ok(log)
    }

    /// What an entity said, or a rule, or whoever said these words: the first of them that spoke.
    fn said_about(&mut self, about: &str, input: &Value) -> Result<Value> {
        let mut answer = Value::Null;
        for field in ["entity", "rule", "text"] {
            let mut asked = json!({field: about, "last": FOUND});
            if let Some(side) = input.get("side") {
                asked["side"] = side.clone();
            }
            answer = self.wire("log", asked)?["result"].take();
            let said = answer["said"].as_array();
            if said.is_some_and(|said| !said.is_empty()) {
                // A number can be an entity, or stand in what somebody said.
                answer["matched"] = field.into();
                break;
            }
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hang_is_the_same_one_at_every_age() {
        let hang = |taking: &str, tick: u64| json!({"error": taking, "error_code": "T0318", "fault": {"rule": "walk", "tick": tick}});
        assert_eq!(which(&hang("for 1.0 s", 3)), which(&hang("for 5.0 s", 3)));
        assert_ne!(which(&hang("for 1.0 s", 3)), which(&hang("for 1.0 s", 4)));
        assert_ne!(which(&json!({"error": "a"})), which(&json!({"error": "b"})));
    }
}
