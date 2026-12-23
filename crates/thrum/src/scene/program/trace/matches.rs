//! What a traced rule was given: the entities each query matched and the events waiting for it,
//! so that a rule that ran and changed nothing says why.

use serde_json::{Value, json};

use crate::{
    dev::short_type,
    rule::access::{Matches, Parameter, Signature},
    runtime::{Candidate, collect_entities},
};
use thrum_core::sim::WorldRead;

#[derive(Default)]
pub(super) struct Inputs {
    queries: Vec<(String, Matches)>,
    events: Vec<(String, String, usize)>,
}

impl Inputs {
    /// Count before the rule runs, over the world it is about to read.
    pub(super) fn count(signature: &Signature, world: &WorldRead<'_>, c: &Candidate) -> Self {
        let mut inputs = Self::default();
        let mut entities = Vec::new();
        for parameter in &signature.0 {
            match parameter {
                Parameter::Query(name, projection) => {
                    if entities.is_empty() {
                        collect_entities(world, &mut entities);
                    }
                    let tree = &c.state.tree;
                    let matches =
                        projection.matches_in(world, &entities, |entity| tree.is_disabled(entity));
                    inputs.queries.push((short_type(name), matches));
                }
                Parameter::Events(name, id, kind) => {
                    let waiting = c
                        .events
                        .lengths()
                        .find_map(|(found, count)| (found == *id).then_some(count));
                    inputs
                        .events
                        .push((short_type(name), short_type(kind), waiting.unwrap_or(0)));
                }
                _ => {}
            }
        }
        inputs
    }

    pub(super) fn describe(&self, row: &mut Value) {
        row["queries"] = self
            .queries
            .iter()
            .map(|(name, matches)| {
                let needs = matches.requirements.iter().map(|row| row.text.as_str());
                let mut query = json!({
                    "name": name, "matched": matches.matched, "of": matches.entities,
                    "needs": needs.collect::<Vec<_>>(),
                });
                if matches.matched == 0 {
                    query["excluded_by"] = matches
                        .blame()
                        .into_iter()
                        .map(|row| {
                            json!({"needs": row.text, "excluded": row.excluded, "alone": row.alone})
                        })
                        .collect();
                }
                query
            })
            .collect();
        if !self.events.is_empty() {
            row["events"] = self
                .events
                .iter()
                .map(
                    |(name, kind, waiting)| json!({"name": name, "type": kind, "waiting": waiting}),
                )
                .collect();
        }
    }

    /// One sentence for each input that came up empty, or what the rule was given when none did.
    pub(super) fn explain(&self) -> String {
        let mut empty: Vec<_> = self
            .queries
            .iter()
            .filter(|(_, matches)| matches.matched == 0)
            .map(|(name, matches)| nothing_matched(name, matches))
            .collect();
        empty.extend(
            self.events
                .iter()
                .filter(|(_, _, waiting)| *waiting == 0)
                .map(|(name, kind, _)| format!("`{name}` had no {kind} event to read.")),
        );
        if !empty.is_empty() {
            return empty.join(" ");
        }
        let given: Vec<_> = self
            .queries
            .iter()
            .map(|(name, matches)| format!("`{name}` matched {}", entities(matches.matched)))
            .chain(
                self.events
                    .iter()
                    .map(|(name, _, waiting)| format!("`{name}` had {waiting} waiting")),
            )
            .collect();
        if given.is_empty() {
            "The rule ran and wrote no value that differs. It reads no entities or events, so \
             look at its resources and controls."
                .to_owned()
        } else {
            format!(
                "The rule ran and wrote no value that differs: {}.",
                given.join(" and ")
            )
        }
    }
}

fn entities(count: usize) -> String {
    if count == 1 {
        "1 entity".to_owned()
    } else {
        format!("{count} entities")
    }
}

fn nothing_matched(name: &str, matches: &Matches) -> String {
    if matches.entities == 0 {
        return format!("`{name}` matched nothing: the world has no entities.");
    }
    let mut blame = matches.blame();
    // Entities one need away say the most. When there are none, no entity is close.
    if blame.first().is_some_and(|row| row.alone > 0) {
        blame.retain(|row| row.alone > 0);
    }
    let reasons: Vec<_> = blame
        .iter()
        .map(|row| {
            if row.alone > 0 {
                let has = if row.alone == 1 { "has" } else { "have" };
                format!(
                    "{} {has} everything it needs but {}",
                    entities(row.alone),
                    row.text
                )
            } else {
                format!(
                    "{} of {} are {}",
                    row.excluded, matches.entities, row.failing
                )
            }
        })
        .collect();
    format!(
        "`{name}` matched none of {}: {}.",
        entities(matches.entities),
        reasons.join(", and ")
    )
}
