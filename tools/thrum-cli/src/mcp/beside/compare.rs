//! What is watched on both sides: the first tick at which it reads otherwise, and what cannot be
//! compared.
//!
//! The answer is one difference, so nothing that is no difference may stand in its place. The same
//! thing can have another ID on either side, as in a version that spawns something before it, and a
//! field that only one version declares has nothing to be compared with.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::said;

/// The most that one answer lists of what differs in a watched value.
const MOST_FIELDS: usize = 8;
/// The most entities with a watched component that are compared, the oldest first.
pub(super) const MOST_WATCHED: usize = 10_000;
/// How far from its place a thing's pair is looked for, where one side has more things.
const NEAR: usize = 64;

/// Which things are the same on both sides: the first side's ID with the second's.
type Pairs = HashMap<String, String>;

#[derive(Default)]
pub(super) struct Watch {
    /// The requests that read each thing.
    pub(super) asks: Vec<Value>,
    pairs: Pairs,
    /// The pairs at the tick that `time` marked.
    marked: Pairs,
    lone: Lone,
    difference: Option<Value>,
    /// Why something watched is not compared, or not all of it, by its place in `asks`.
    uncompared: Vec<(usize, String)>,
    /// What to say so once a tick goes by at which a take has no reading of a thing.
    readings: Vec<(usize, String)>,
}

/// The fields of watched things that only one version declares.
#[derive(Default)]
struct Lone {
    /// Whether both sides said what their things hold. Without that, a field that is missing on one
    /// side is taken for one of these.
    declared: bool,
    fields: Vec<LoneField>,
}

#[derive(Debug, PartialEq, Eq)]
struct LoneField {
    ask: usize,
    side: usize,
    /// Its place, where `*` stands for any item of a list and any seat.
    at: Vec<String>,
}

impl Lone {
    /// Whether the field at `at` is declared on `side` alone.
    fn holds(&mut self, ask: usize, side: usize, at: &[String]) -> bool {
        let known = self.fields.iter().any(|field| {
            (field.ask, field.side) == (ask, side)
                && field.at.len() == at.len()
                && (field.at.iter().zip(at)).all(|(known, at)| known == "*" || known == at)
        });
        if !known && !self.declared {
            let at = at.to_vec();
            self.fields.push(LoneField { ask, side, at });
        }
        known || !self.declared
    }
}

impl Watch {
    pub(super) fn new(asks: Vec<Value>) -> Self {
        Self {
            asks,
            ..Self::default()
        }
    }

    pub(super) const fn has_parted(&self) -> bool {
        self.difference.is_some()
    }

    /// Say that a difference was found after ticks that nobody looked at one by one.
    pub(super) fn found_after(&mut self, offset: u64) {
        if let Some(difference) = &mut self.difference {
            difference["after_offset"] = offset.into();
        }
    }

    /// Learn from both catalogues what each version declares, once either was started or built anew.
    /// Whatever stood in for what before does no more.
    pub(super) fn learn(&mut self, catalogs: Option<[&Value; 2]>) {
        self.pairs.clear();
        self.lone = Lone {
            declared: catalogs.is_some(),
            fields: Vec::new(),
        };
        let Some(catalogs) = catalogs else { return };
        for (nth, ask) in self.asks.iter().enumerate() {
            for (shapes, mut at) in declared(ask, catalogs) {
                match shapes {
                    [Some(a), Some(b)] => lone_fields(nth, a, b, &mut at, &mut self.lone.fields),
                    [a @ Some(_), None] | [a @ None, Some(_)] if !at.is_empty() => {
                        let side = usize::from(a.is_none());
                        self.lone.fields.push(LoneField { ask: nth, side, at });
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn mark(&mut self) {
        self.marked.clone_from(&self.pairs);
    }

    /// Both went back to the mark, `offset` ticks after the start.
    pub(super) fn rewind(&mut self, offset: u64) {
        let parted = self.difference.as_ref();
        if parted.is_some_and(|parted| parted["offset"].as_u64() > Some(offset)) {
            // They have not parted yet.
            self.difference = None;
        }
        self.pairs.clone_from(&self.marked);
    }

    /// Compare what each side answered to every ask, and keep the first difference. A side that did
    /// not answer an ask reads as `None`.
    pub(super) fn compare(&mut self, [tick, offset]: [u64; 2], replies: [&[Option<Value>]; 2]) {
        for (nth, ask) in self.asks.iter().enumerate() {
            if self.difference.is_some() {
                return;
            }
            let reply = |side: usize| replies[side].get(nth).and_then(Option::as_ref);
            let (Some(left), Some(right)) = (reply(0), reply(1)) else {
                let of_this = |(ask, _): &mut (usize, String)| *ask == nth;
                self.uncompared
                    .extend(self.readings.extract_if(.., of_this));
                continue;
            };
            let mut parting = Parting {
                ask: nth,
                lone: &mut self.lone,
                of: Value::Null,
                fields: Vec::new(),
            };
            let lists = [left, right].map(|reply| reply["result"].as_array());
            match lists {
                [Some(left), Some(right)] if ask["request"] == "entities" => {
                    if left.len().max(right.len()) > MOST_WATCHED {
                        let why = format!(
                            "more than {MOST_WATCHED} things have it, and only the oldest {MOST_WATCHED} are compared"
                        );
                        if !self.uncompared.contains(&(nth, why.clone())) {
                            self.uncompared.push((nth, why));
                        }
                    }
                    let oldest = |list: &'_ [Value]| list.len().min(MOST_WATCHED);
                    let lists = [&left[..oldest(left)], &right[..oldest(right)]];
                    for [a, b] in paired(&mut self.pairs, lists, &mut parting) {
                        parting.entity(a, b);
                    }
                }
                _ => {
                    // A thing that has gone from one side reads as its refusal.
                    let [a, b] = [left, right].map(|reply| match reply.get("error") {
                        Some(error) => json!({"missing": said(error)}),
                        None => reply["result"].clone(),
                    });
                    let rows = [&a, &b].map(|row| row["components"].is_object().then_some(row));
                    if ask["request"] == "entity" && rows.iter().any(Option::is_some) {
                        parting.entity(rows[0], rows[1]);
                    } else {
                        parting.part(&a, &b, &mut Vec::new());
                    }
                }
            }
            let fields = parting.fields;
            if !fields.is_empty() {
                self.difference = Some(json!({
                    "tick": tick,
                    "offset": offset,
                    "watch": asked(ask),
                    "fields": fields,
                }));
            }
        }
    }

    /// Know that a take has a reading of this thing at these ticks alone, in the order it read them.
    pub(super) fn read_only_at(&mut self, ask: usize, offsets: &[u64]) {
        let runs = offsets.chunk_by(|a, b| a + 1 == *b).map(|run| match run {
            [first, .., last] => format!("+{first} to +{last}"),
            run => format!("+{}", run[0]),
        });
        let why = format!(
            "the take read it at {} ticks, and it is compared there alone",
            runs.collect::<Vec<_>>().join(", ")
        );
        self.readings.push((ask, why));
    }

    /// Add what is watched, where it first differs and what is not compared to an answer.
    pub(super) fn tell(&self, answer: &mut Value) {
        if self.asks.is_empty() {
            return;
        }
        answer["watch"] = self.asks.iter().map(asked).collect();
        answer["first_difference"] = self.difference.clone().unwrap_or_default();
        if !self.lone.fields.is_empty() {
            let row = |field: &LoneField| {
                json!({
                    "watch": asked(&self.asks[field.ask]),
                    "at": field.at.join("."),
                    "side": super::SIDES[field.side],
                })
            };
            answer["only_on_one_side"] = self.lone.fields.iter().map(row).collect();
        }
        if !self.uncompared.is_empty() {
            let row = |(ask, why): &(usize, String)| json!({"watch": asked(&self.asks[*ask]), "why": why});
            answer["not_compared"] = self.uncompared.iter().map(row).collect();
        }
    }
}

/// Where two values of one watched thing part.
struct Parting<'l> {
    ask: usize,
    lone: &'l mut Lone,
    /// The ID of the entity that is compared, on either side where they differ.
    of: Value,
    fields: Vec<Value>,
}

impl Parting<'_> {
    /// Compare what two rows hold. Their IDs, and the list of what else they have, are not watched.
    fn entity(&mut self, a: Option<&Value>, b: Option<&Value>) {
        let id = |row: Option<&Value>| row.map(|row| row["entity"].clone());
        self.of = match (id(a), id(b)) {
            (Some(a), Some(b)) if a == b => a,
            (a, b) => json!({"a": a, "b": b}),
        };
        let held = |row: Option<&Value>| row.map(|row| row["components"].clone());
        match (held(a), held(b)) {
            (Some(a), Some(b)) => self.part(&a, &b, &mut Vec::new()),
            (a, b) => self.push(&[], a.as_ref(), b.as_ref()),
        }
        self.of = Value::Null;
    }

    fn push(&mut self, at: &[String], a: Option<&Value>, b: Option<&Value>) {
        if self.fields.len() < MOST_FIELDS {
            let mut row = json!({"at": at.join("."), "a": a, "b": b});
            if !self.of.is_null() {
                row["entity"] = self.of.clone();
            }
            self.fields.push(row);
        }
    }

    fn part(&mut self, a: &Value, b: &Value, at: &mut Vec<String>) {
        // A number that an edit made a fraction reads as 3.0 where it was 3.
        let number =
            || a.as_f64().is_some_and(|a| Some(a) == b.as_f64()) && a.is_f64() != b.is_f64();
        if a == b || number() || self.fields.len() == MOST_FIELDS {
            return;
        }
        match (a, b) {
            (Value::Object(left), Value::Object(right)) => {
                for name in names(left, right) {
                    at.push(name.clone());
                    match (left.get(name), right.get(name)) {
                        (Some(a), Some(b)) => self.part(a, b, at),
                        (a, b) => {
                            if !self.lone.holds(self.ask, usize::from(a.is_none()), at) {
                                self.push(at, a, b);
                            }
                        }
                    }
                    at.pop();
                }
            }
            (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
                for (nth, (a, b)) in left.iter().zip(right).enumerate() {
                    at.push(nth.to_string());
                    self.part(a, b, at);
                    at.pop();
                }
            }
            _ => self.push(at, Some(a), Some(b)),
        }
    }

    /// Whether two rows read the same, but for what only one version declares.
    fn reads_the_same(&mut self, a: &Value, b: &Value) -> bool {
        let before = self.fields.len();
        self.part(&a["components"], &b["components"], &mut Vec::new());
        let same = self.fields.len() == before;
        self.fields.truncate(before);
        same
    }
}

fn names<'v>(
    left: &'v Map<String, Value>,
    right: &'v Map<String, Value>,
) -> impl Iterator<Item = &'v String> {
    let others = right.keys().filter(|name| !left.contains_key(*name));
    left.keys().chain(others)
}

/// The same thing on both sides, row by row, or alone where only one side has it. Once paired, two
/// things stay a pair. New ones pair in the order they came, and where one side has more of them,
/// those that read the same go first.
fn paired<'v>(
    pairs: &mut Pairs,
    [left, right]: [&'v [Value]; 2],
    parting: &mut Parting<'_>,
) -> Vec<[Option<&'v Value>; 2]> {
    let id = |row: &'v Value| row["entity"].as_str().unwrap_or_default();
    let of: HashMap<_, _> = right.iter().map(|row| (id(row), row)).collect();
    let mut rows = Vec::with_capacity(left.len());
    let mut fresh = Vec::new();
    for row in left {
        match pairs.get(id(row)) {
            Some(other) => rows.push([Some(row), of.get(other.as_str()).copied()]),
            None => fresh.push(row),
        }
    }
    let here: HashSet<_> = left.iter().map(id).collect();
    let taken: HashMap<_, _> = pairs
        .iter()
        .map(|(a, b)| (b.as_str(), a.as_str()))
        .collect();
    let mut others = Vec::new();
    for row in right {
        match taken.get(id(row)) {
            // Its pair has gone from the first side.
            Some(pair) if !here.contains(pair) => rows.push([None, Some(row)]),
            Some(_) => {}
            None => others.push(row),
        }
    }
    let mut new = Vec::new();
    if fresh.len() != others.len() {
        fresh.retain(|a| {
            let mut near = others.iter().take(NEAR);
            let same = near.position(|b| parting.reads_the_same(a, b));
            same.map(|same| new.push([*a, others.remove(same)]))
                .is_none()
        });
    }
    let both = fresh.len().min(others.len());
    let alone = fresh.split_off(both);
    let others_alone = others.split_off(both);
    new.extend(fresh.into_iter().zip(others).map(|(a, b)| [a, b]));
    for [a, b] in new {
        pairs.insert(id(a).to_owned(), id(b).to_owned());
        rows.push([Some(a), Some(b)]);
    }
    rows.extend(alone.into_iter().map(|row| [Some(row), None]));
    rows.extend(others_alone.into_iter().map(|row| [None, Some(row)]));
    rows
}

/// What both versions declare of an asked thing: the shape of each part of it, and where in the
/// answer that part stands. A side that does not know the part has no shape of it.
fn declared<'c>(
    ask: &Value,
    catalogs: [&'c Value; 2],
) -> Vec<([Option<&'c Value>; 2], Vec<String>)> {
    let shape = |section: &str, name: &str| {
        catalogs.map(|catalog| {
            let mut rows = catalog[section].as_array().into_iter().flatten();
            let row = rows.find(|row| {
                let known = row["name"].as_str().unwrap_or_default();
                known == name || known.rsplit("::").next() == Some(name)
            });
            row.map(|row| &row["fields"])
        })
    };
    let strings = |list: &Value| -> Vec<String> {
        let list = list.as_array().into_iter().flatten();
        list.filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let field = strings(&ask["field"]);
    if ask["request"] == "resource" {
        let whole = shape("resources", ask["name"].as_str().unwrap_or_default());
        return vec![(whole.map(|shape| inside(shape?, &field)), Vec::new())];
    }
    let named = strings(&ask["components"]);
    if let ([name], false) = (&*named, field.is_empty()) {
        let whole = shape("components", name);
        return vec![(whole.map(|shape| inside(shape?, &field)), Vec::new())];
    }
    let mut all = named;
    if all.is_empty() {
        let rows = catalogs.map(|catalog| catalog["components"].as_array().into_iter().flatten());
        let names = rows
            .into_iter()
            .flatten()
            .filter_map(|row| row["name"].as_str());
        all = names.map(str::to_owned).collect();
        all.sort();
        all.dedup();
    }
    all.into_iter()
        .map(|name| (shape("components", &name), vec![name]))
        .collect()
}

/// The shape inside an option, or of a list's items.
fn unwrapped(shape: &Value) -> Option<(&Value, bool)> {
    let fields = shape.as_object()?;
    match (fields.len(), fields.get("optional"), fields.get("list")) {
        (1, Some(inner), _) => Some((inner, false)),
        (2, _, Some(inner)) if fields.contains_key("most") || fields.contains_key("length") => {
            Some((inner, true))
        }
        _ => None,
    }
}

/// The part of a shape that a field path leads to.
fn inside<'s>(mut shape: &'s Value, field: &[String]) -> Option<&'s Value> {
    for step in field {
        while let Some((inner, false)) = unwrapped(shape) {
            shape = inner;
        }
        shape = match unwrapped(shape) {
            Some((inner, _)) => inner,
            None => shape
                .get(step)
                .or_else(|| shape.get("<seat>"))
                .or_else(|| shape.get(step.parse::<usize>().ok()?))?,
        };
    }
    Some(shape)
}

/// Find the fields that only one of two shapes has.
fn lone_fields(ask: usize, a: &Value, b: &Value, at: &mut Vec<String>, found: &mut Vec<LoneField>) {
    match (unwrapped(a), unwrapped(b)) {
        (Some((a, false)), None) => return lone_fields(ask, a, b, at, found),
        (None, Some((b, false))) => return lone_fields(ask, a, b, at, found),
        (Some((a, a_list)), Some((b, b_list))) => {
            if a_list == b_list {
                at.extend(a_list.then(|| "*".to_owned()));
                lone_fields(ask, a, b, at, found);
                if a_list {
                    at.pop();
                }
            }
            return;
        }
        _ => {}
    }
    match (a, b) {
        (Value::Object(left), Value::Object(right)) => {
            if let (Some(left), Some(right)) = (variants(left), variants(right)) {
                // A variant that only one version has is a value the other cannot hold, and differs.
                for a in left {
                    let same = right.iter().find(|b| b["$variant"] == a["$variant"]);
                    if let Some(b) = same {
                        lone_fields(ask, a, b, at, found);
                    }
                }
            }
            if [left, right].into_iter().any(is_an_enum) {
                return;
            }
            for name in names(left, right).filter(|name| *name != "$variant") {
                at.push(if name == "<seat>" {
                    "*".to_owned()
                } else {
                    name.clone()
                });
                match (left.get(name), right.get(name)) {
                    (Some(a), Some(b)) => lone_fields(ask, a, b, at, found),
                    (a, _) => {
                        let side = usize::from(a.is_none());
                        let at = at.clone();
                        let field = LoneField { ask, side, at };
                        if !found.contains(&field) {
                            found.push(field);
                        }
                    }
                }
                at.pop();
            }
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            // One shape alone is that of every item. More are those of a tuple.
            for (nth, (a, b)) in left.iter().zip(right).enumerate() {
                at.push(if left.len() == 1 {
                    "*".to_owned()
                } else {
                    nth.to_string()
                });
                lone_fields(ask, a, b, at, found);
                at.pop();
            }
        }
        _ => {}
    }
}

/// Whether this is the shape of an enum, and not of a struct or of one variant.
fn is_an_enum(shape: &Map<String, Value>) -> bool {
    shape.get("$variant").is_some_and(Value::is_array) || variants(shape).is_some()
}

/// The variants of an enum's shape, where any of them holds something.
fn variants(shape: &Map<String, Value>) -> Option<&Vec<Value>> {
    let variants = shape.get("one_of")?.as_array()?;
    let named = variants.iter().all(|one| one["$variant"].is_string());
    (shape.len() == 1 && named).then_some(variants)
}

/// A read as its caller wrote it.
pub(super) fn asked(request: &Value) -> Value {
    let mut asked = request.clone();
    if let Some(fields) = asked.as_object_mut() {
        if let Some(group) = fields.remove("group") {
            return json!({"component": group["name"]});
        }
        fields.remove("request");
        if let Some(name) = fields.remove("name") {
            fields.insert("resource".to_owned(), name);
        }
        fields.retain(|_, value| value.as_array().is_none_or(|list| !list.is_empty()));
    }
    asked
}

#[cfg(test)]
mod tests;
