//! A single replay tick. Direct writes are visible on return. A structural
//! barrier, when present, supersedes that observation before the next slot.
mod matches;

use super::{AccessMode, Bindings, Candidate, Column, Slot, Step, Transition, WorldRead};
use crate::{
    rule::access::{Kind, Parameter},
    runtime::{ValueRef, collect_entities},
};
use serde_json::{Value, json};
use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Default)]
pub(crate) struct RuleTrace {
    pub(crate) rows: Vec<Value>,
    current: Option<Observation>,
    pub(crate) actions: Value,
    pub(crate) previous: Value,
}

struct Observation {
    columns: Vec<Column>,
    structural: bool,
    resources: Vec<TypeId>,
    before: Fields,
    emitted: Vec<(TypeId, &'static str, usize)>,
    commands: Vec<(usize, &'static str, usize, Value)>,
    answers: Vec<crate::input::offer::Reply>,
    maps: Vec<&'static str>,
    seats: Vec<usize>,
    reads: BTreeSet<(&'static str, usize)>,
    level: Option<Value>,
    level3d: Option<Value>,
    transition: Value,
    offers: crate::input::offer::Book,
    roster: crate::player::Roster,
    controls: crate::input::frame::Maps,
    saves: usize,
    inputs: matches::Inputs,
}

#[derive(Default)]
struct Fields {
    data: BTreeMap<String, ValueRef>,
    entities: BTreeMap<String, Value>,
}

fn transition(candidate: &Candidate) -> Value {
    let requests = candidate.requests.lock().expect("requests");
    match &requests.next {
        Some(Transition::Phase(index)) => json!({"phase":index}),
        Some(Transition::Scene(index, data)) => json!({"scene":index,"value":data.read_fields()}),
        None => Value::Null,
    }
}

impl Observation {
    fn fields(&self, world: &WorldRead<'_>, c: &Candidate, bindings: &Bindings) -> Fields {
        let mut fields = Fields::default();
        for &id in &self.resources {
            if let Some(value) = c.state.resources.value(id) {
                fields.data.insert(
                    format!("resource/{}", value.name()),
                    value.copy_box().into(),
                );
            }
        }
        if self.structural || !self.columns.is_empty() {
            let mut entities = Vec::new();
            collect_entities(world, &mut entities);
            for (entity, handle) in entities {
                let key = format!("{:032x}", entity.0);
                if self.structural {
                    let tree = &c.state.tree;
                    fields.entities.insert(key.clone(),json!({"enabled":!tree.explicitly_disabled(entity),"parent":tree.parent(entity).map(|p|format!("{:032x}",p.0))}));
                }
                for col in &self.columns {
                    if let Some(value) = (col.keep)(bindings, world, handle) {
                        fields
                            .data
                            .insert(format!("component/{key}/{}", col.name), value);
                    }
                }
            }
        }
        fields
    }

    fn changes(&self, after: &Fields, c: &Candidate) -> Vec<Value> {
        let mut changes = Vec::new();
        for key in self
            .before
            .entities
            .keys()
            .chain(after.entities.keys())
            .collect::<BTreeSet<_>>()
        {
            let (before, after) = (self.before.entities.get(key), after.entities.get(key));
            if before != after {
                let kind = if before.is_none() {
                    "spawn"
                } else if after.is_none() {
                    "despawn"
                } else if before.map(|v| &v["enabled"]) != after.map(|v| &v["enabled"]) {
                    if after.is_some_and(|v| v["enabled"] == true) {
                        "enable"
                    } else {
                        "disable"
                    }
                } else {
                    "set_parent"
                };
                changes.push(json!({"kind":kind,"entity":key,"before":before,"after":after}));
                if matches!(kind, "enable" | "disable")
                    && before.map(|v| &v["parent"]) != after.map(|v| &v["parent"])
                {
                    changes.push(
                        json!({"kind":"set_parent","entity":key,"before":before,"after":after}),
                    );
                }
            }
        }
        for key in self
            .before
            .data
            .keys()
            .chain(after.data.keys())
            .collect::<BTreeSet<_>>()
        {
            let (before, after) = (self.before.data.get(key), after.data.get(key));
            if before.zip(after).is_some_and(|(a, b)| a.equals(b.as_ref())) {
                continue;
            }
            let kind = if before.is_none() {
                "insert"
            } else if after.is_none() {
                "remove"
            } else {
                "write"
            };
            changes.push(json!({"kind":kind,"path":key,"before":before.map(|v|v.read_fields()),"after":after.map(|v|v.read_fields())}));
        }
        for &(id, name, count) in &self.emitted {
            for event in c.events.emitted(id, count) {
                changes.push(json!({"kind":"event","type":name,"value":event}));
            }
        }
        if let Some(before) = &self.level {
            let after = c.state.level.trace_pieces();
            if before != &after {
                changes.push(json!({"kind":"level","before":before,"after":after}));
            }
        }
        if let Some(before) = &self.level3d {
            let after = c.state.level3d.trace_pieces();
            if before != &after {
                changes.push(json!({"kind":"level3d","before":before,"after":after}));
            }
        }
        let next = transition(c);
        if self.transition != next {
            changes.push(json!({"kind":"transition","before":self.transition,"after":next}));
        }
        self.requested(c, &mut changes);
        changes
    }

    /// What the rule asked of the SDK rather than wrote to a value of the game's own.
    fn requested(&self, c: &Candidate, changes: &mut Vec<Value>) {
        changes.extend(c.state.offers.trace_changes(&self.offers));
        for seat in 0..crate::player::SEAT_COUNT {
            let (before, after) = (self.roster.occupant(seat), c.state.roster.occupant(seat));
            if before != after {
                let [before, after] =
                    [before, after].map(|entry| entry.map(|entry| crate::Data::dev_read(&entry)));
                changes.push(json!({"kind":"player","seat":seat,"before":before,"after":after}));
            }
        }
        if self.controls != c.state.input {
            let (before, after) = (self.controls.trace_fields(), c.state.input.trace_fields());
            for (key, after) in after.as_object().into_iter().flatten() {
                // A seat that was just taken has no controls before. Its player row says so.
                if let Some(before) = before.get(key).filter(|before| *before != after)
                    && let Some((seat, map)) = key.split_once('/')
                {
                    let seat = seat.parse::<usize>().ok();
                    changes.push(json!({"kind":"bot_input","seat":seat,"map":map,"before":before,"after":after}));
                }
            }
        }
        for save in &c.save_requests[self.saves..] {
            changes.push(json!({"kind":"save","type":save.name,"slot":save.slot.name()}));
        }
    }
}

impl RuleTrace {
    pub(super) fn start(&mut self, step: &Step, slot: &Slot, world: &WorldRead<'_>, c: &Candidate) {
        self.current = None;
        let Some((scene, phase, rule)) = step.profile_rule() else {
            return;
        };
        if scene != c.state.scene {
            return;
        }
        let reason = if phase.is_some() && phase != c.state.phase {
            "inactive_phase"
        } else if c.state.paused() {
            "paused"
        } else if c.state.rules_wait() {
            "hit_stop"
        } else {
            "inactive_phase"
        };
        self.rows.push(
            json!({"rule":rule.invoke.name,"ran":false,"skip":reason,"reads":[],"changes":[]}),
        );
        let sig = &rule.invoke.signature;
        let mut item = Observation {
            structural: slot.permit.is_some(),
            columns: slot
                .columns
                .iter()
                .filter(|(_, mode)| *mode == AccessMode::Write)
                .map(|(col, _)| *col)
                .collect(),
            resources: Vec::new(),
            before: Fields::default(),
            emitted: Vec::new(),
            commands: c
                .state
                .commands
                .iter()
                .filter(|m| sig.1.iter().any(|reader| reader.kind == m.kind()))
                .map(|m| {
                    (
                        m.send_identity(),
                        m.name(),
                        m.player.seat(),
                        m.value.read_fields(),
                    )
                })
                .collect(),
            answers: c.state.offers.pending_answers(),
            // Only a direct &A is passed as the acting player's control.
            // A separate Inputs<B> in the same function can look up any
            // seat or none, even if B is the same map as A.
            maps: sig
                .0
                .iter()
                .filter_map(|parameter| match parameter {
                    Parameter::Input(_, map, true) => Some(map.name),
                    _ => None,
                })
                .collect(),
            seats: Vec::new(),
            reads: BTreeSet::new(),
            level: crate::level::edits(sig).then(|| c.state.level.trace_pieces()),
            level3d: crate::level3d::edits(sig).then(|| c.state.level3d.trace_pieces()),
            transition: transition(c),
            offers: c.state.offers.clone(),
            roster: c.state.roster.clone(),
            controls: c.state.input.clone(),
            saves: c.save_requests.len(),
            inputs: matches::Inputs::count(sig, world, c),
        };
        for param in &sig.0 {
            if let Parameter::Exclusive(_, a) = param {
                if a.kind == Kind::Resource && a.write {
                    item.resources.push(a.id);
                }
                if a.kind == Kind::EventWriter {
                    let count = c
                        .events
                        .lengths()
                        .find(|(id, _)| *id == a.id)
                        .map_or(0, |(_, n)| n);
                    item.emitted.push((a.id, a.name, count));
                }
            }
        }
        item.before = item.fields(world, c, &slot.bindings);
        self.current = Some(item);
    }
    pub(crate) fn read(&mut self, map: &'static str, seat: usize) {
        if let Some(item) = &mut self.current {
            item.reads.insert((map, seat));
        }
    }

    pub(super) fn skip(&mut self, reason: &str) {
        if self.current.is_some() {
            self.rows.last_mut().expect("rule")["skip"] = json!(reason);
        }
    }
    pub(super) fn ran(&mut self, seat: Option<usize>) {
        if let Some(item) = &mut self.current {
            item.seats.extend(seat);
            let row = self.rows.last_mut().expect("rule");
            row["ran"] = json!(true);
            row["skip"] = Value::Null;
        }
    }

    pub(super) fn after(&mut self, world: &WorldRead<'_>, c: &Candidate, bindings: &Bindings) {
        let Some(item) = &self.current else { return };
        let row = self.rows.last_mut().expect("rule");
        if row["ran"] != true && item.reads.is_empty() {
            return;
        }
        let mut reads = Vec::new();
        for (id, name, seat, value) in &item.commands {
            if !c.state.commands.iter().any(|m| m.send_identity() == *id) {
                reads.push(json!({"kind":"Commands","type":name,"seat":seat,"fields":value}));
            }
        }
        let remaining = c.state.offers.pending_answers();
        for reply in &item.answers {
            if !remaining.contains(reply) {
                reads.push(json!({"kind":"Offers::accept","seat":reply.player.seat(),"offer":crate::Data::dev_read(&reply.key().1),"choice":reply.choice().read_fields()}));
            }
        }
        if let Some(entries) = self.actions.as_object() {
            for (key, after) in entries {
                let Some((seat, map)) = key.split_once('/') else {
                    continue;
                };
                let Ok(seat) = seat.parse::<usize>() else {
                    continue;
                };
                let control = item.maps.contains(&map) && item.seats.contains(&seat);
                for (kind, used) in [
                    ("control", control),
                    ("Inputs", item.reads.contains(&(map, seat))),
                ] {
                    if used {
                        reads.push(json!({"kind":kind,"seat":seat,"map":map,"changed":self.previous[key]!=*after}));
                    }
                }
            }
        }
        row["reads"] = Value::Array(reads);
        if row["ran"] == true {
            item.inputs.describe(row, &item.seats);
        }
        self.barrier(world, c, bindings);
    }

    pub(crate) fn barrier(&mut self, world: &WorldRead<'_>, c: &Candidate, bindings: &Bindings) {
        if let Some(item) = &self.current {
            let row = self.rows.last_mut().expect("rule");
            if row["ran"] == true {
                let changes = item.changes(&item.fields(world, c, bindings), c);
                row["why"] = if changes.is_empty() {
                    item.inputs.explain(&item.seats).into()
                } else {
                    Value::Null
                };
                row["changes"] = Value::Array(changes);
            }
        }
    }
}
