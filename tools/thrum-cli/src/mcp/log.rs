//! The `log` tool: what the game said, what went wrong in it, and what was refused.

use serde_json::{Value, json};

use super::{Connection, Session};
use crate::Result;

impl Session<'_> {
    pub(super) fn log(&mut self, input: &Value) -> Result<Value> {
        let scene = matches!(self.running, Some(Connection::Scene(_)));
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
        if input.as_object().is_some_and(|asked| {
            asked
                .keys()
                .any(|name| !matches!(name.as_str(), "last" | "side"))
        }) {
            return answer;
        }
        // A program that just ended for good is told once, beside what was kept of it.
        let mut errors: Vec<_> = std::mem::take(&mut self.errors).into();
        if let Err(why) = &answer {
            errors.push(crate::refusal::document(why.as_ref()));
            answer = Ok(json!({}));
        }
        // Every call that met the same failure has it. Here it is said once.
        let mut told = std::collections::BTreeSet::new();
        errors.retain(|row| {
            row["error"]
                .as_str()
                .is_none_or(|why| told.insert(why.to_owned()))
        });
        let mut answer = answer?;
        // A failure that answered a request was told there. This is the rest.
        for fault in answer["faults"].take().as_array_mut().into_iter().flatten() {
            if !errors.iter().any(|told| told["error"] == fault["error"]) {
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
}
