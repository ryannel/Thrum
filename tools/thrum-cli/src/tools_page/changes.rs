//! What somebody changed by hand in the running game, for the page and every agent alike.
//!
//! Every change passes through the broker, whoever makes it. So this is where one list of them is kept:
//! what was changed, by whom, from what to what and where the source says it. A change can be undone,
//! step by step, or kept, which writes it into the maker's own file.

mod keeper;

use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::Arc,
};

use serde_json::{Value, json};

use crate::written::Spot;
pub(super) use keeper::{Errand, keep_on};

/// The most changes that stand at once, and the most kept ones that are still told of.
const MOST: usize = 256;
const TOLD: usize = 32;
/// How many of them the game is asked about for one list, in turn, so that its link stays free.
const LOOKS: usize = 16;

/// One value of the running game that a person or an agent can change.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum What {
    Setting(String),
    /// A number of a scene's sky, camera or look.
    Scene {
        key: String,
        scene: Option<String>,
    },
    Component {
        entity: String,
        name: String,
        field: Vec<String>,
    },
    Resource {
        name: String,
        field: Vec<String>,
    },
}

impl What {
    /// What a request of the link would change, if it changes a value.
    pub(super) fn of(request: &Value) -> Option<Self> {
        let text = |name: &str| request[name].as_str().map(str::to_owned);
        let field = || {
            let parts = request["field"].as_array()?;
            Some(
                parts
                    .iter()
                    .filter_map(|part| part.as_str().map(str::to_owned))
                    .collect(),
            )
        };
        match request["request"].as_str()? {
            "set_setting" => Some(Self::Setting(text("key")?)),
            "set_scene_value" => Some(Self::Scene {
                key: text("key")?,
                scene: text("scene"),
            }),
            "set_component" => Some(Self::Component {
                entity: text("entity")?,
                name: text("name")?,
                field: field()?,
            }),
            "set_resource" => Some(Self::Resource {
                name: text("name")?,
                field: field()?,
            }),
            _ => None,
        }
    }

    /// The request that gives it this value.
    fn set(&self, value: &Value) -> Value {
        match self {
            Self::Setting(key) => json!({"request": "set_setting", "key": key, "value": value}),
            Self::Scene { key, scene } => {
                json!({"request": "set_scene_value", "key": key, "scene": scene, "value": value})
            }
            Self::Component {
                entity,
                name,
                field,
            } => {
                json!({"request": "set_component", "entity": entity, "name": name, "field": field, "value": value})
            }
            Self::Resource { name, field } => {
                json!({"request": "set_resource", "name": name, "field": field, "value": value})
            }
        }
    }

    /// The request that reads what holds it, whole.
    fn read(&self) -> Value {
        match self {
            Self::Setting(_) => json!({"request": "settings"}),
            Self::Scene { .. } => json!({"request": "scene_values"}),
            Self::Component { entity, name, .. } => {
                json!({"request": "entity", "entity": entity, "components": [name]})
            }
            Self::Resource { name, .. } => json!({"request": "resource", "name": name}),
        }
    }

    /// The request that says which line of the source made it, where the game knows.
    fn made(&self) -> Option<Value> {
        match self {
            Self::Scene { .. } => Some(json!({"request": "made"})),
            Self::Component { entity, .. } => Some(json!({"request": "made", "entity": entity})),
            Self::Setting(_) | Self::Resource { .. } => None,
        }
    }

    /// What holds it, and the value itself, in what [`Self::read`] brought. A game that has no such thing
    /// says no value, which is not the same as one that is `null`.
    fn held(&self, read: &Value) -> (Value, Option<Value>) {
        let control = |key: &str| {
            let mut rows = read["controls"].as_array().into_iter().flatten();
            rows.find(|row| row["key"] == key)
                .cloned()
                .unwrap_or_default()
        };
        let within = |whole: &Value, field: &[String]| {
            let mut at = whole;
            for part in field {
                at = match at {
                    Value::Array(all) => all.get(part.parse::<usize>().ok()?)?,
                    other => other.get(part)?,
                };
            }
            (!whole.is_null()).then(|| at.clone())
        };
        match self {
            Self::Setting(key) => {
                let control = control(key);
                let value = control.get("value").cloned();
                (control, value)
            }
            // Another scene runs, and says nothing of this one.
            Self::Scene {
                scene: Some(scene), ..
            } if read["scene"] != scene.as_str() => (Value::Null, None),
            Self::Scene { key, .. } => {
                let group = key.split('.').next().unwrap_or_default();
                let rows = read["controls"].as_array().into_iter().flatten();
                let mut whole: serde_json::Map<_, _> = rows
                    .filter_map(|row| {
                        let (of, field) = row["key"].as_str()?.split_once('.')?;
                        (of == group).then(|| (field.to_owned(), row["value"].clone()))
                    })
                    .collect();
                let control = control(key);
                whole.insert("set_by".into(), control["set_by"].clone());
                (whole.into(), control.get("value").cloned())
            }
            Self::Component { name, field, .. } => {
                let whole = read["components"][name.as_str()].clone();
                let value = within(&whole, field);
                (whole, value)
            }
            Self::Resource { field, .. } => (read.clone(), within(read, field)),
        }
    }

    fn json(&self) -> Value {
        match self {
            Self::Setting(key) => json!({"setting": key}),
            Self::Scene { key, scene } => json!({"scene_value": key, "scene": scene}),
            Self::Component {
                entity,
                name,
                field,
            } => json!({"entity": entity, "component": name, "field": field}),
            Self::Resource { name, field } => json!({"resource": name, "field": field}),
        }
    }

    fn name(&self) -> String {
        let of = |name: &str, field: &[String]| {
            let short = name.rsplit("::").next().unwrap_or(name);
            std::iter::once(short)
                .chain(field.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(".")
        };
        match self {
            Self::Setting(key) | Self::Scene { key, .. } => key.clone(),
            Self::Component { name, field, .. } | Self::Resource { name, field } => of(name, field),
        }
    }
}

/// One turn of one hand on a value.
#[derive(Clone, Debug)]
struct Step {
    by: String,
    from: Value,
    to: Value,
}

/// A value that is not what the source gives it.
#[derive(Clone, Debug)]
pub(super) struct Change {
    /// Another one with every step, so that nobody undoes or keeps what he has not seen.
    id: u64,
    what: What,
    steps: Vec<Step>,
    /// What held it before the first step, whole, and the line that made that.
    held: Value,
    made: Value,
    /// What it is in the game now, where that is not what it was set to.
    now: Option<Value>,
    /// Whether the game has no such entity, component or resource any more.
    gone: bool,
    /// What the source said when it was changed.
    said: Option<Arc<Spot>>,
    /// What keeping it was put off for, so that the next time it is meant.
    warned: Option<String>,
}

impl Change {
    fn last(&self) -> &Step {
        self.steps.last().expect("a change has a step")
    }

    /// Who it was, as somebody else reads it.
    fn told(&self, reader: &str, source: Option<&Result<Spot, String>>) -> Value {
        let Step { by, to, .. } = self.last();
        let mut row = self.what.json();
        row["change"] = self.id.into();
        row["name"] = self.what.name().into();
        row["from"] = self.steps[0].from.clone();
        row["to"] = to.clone();
        row["by"] = who(by, reader).into();
        if let Some(prefab) = self.made["prefab"].as_str() {
            row["prefab"] = prefab.into();
        }
        if self.steps.len() > 1 {
            let step = |step: &Step| json!({"by": who(&step.by, reader), "from": step.from, "to": step.to});
            row["steps"] = self.steps.iter().map(step).collect();
        }
        if let Some(now) = &self.now {
            row["now"] = now.clone();
        }
        if self.gone {
            row["gone"] = true.into();
        }
        if self.held["set_by"].is_array() {
            row["set_by"] = self.held["set_by"].clone();
        }
        match source {
            Some(Ok(spot)) => {
                row["at"] = spot.at().into();
                row["source_says"] = if spot.says.is_empty() {
                    Value::Null
                } else {
                    spot.says.clone().into()
                };
                if let Some(also) = &spot.also {
                    row["also"] = also.clone().into();
                }
            }
            Some(Err(why)) => row["cannot_keep"] = why.clone().into(),
            None => {}
        }
        row
    }
}

pub(super) fn who(client: &str, reader: &str) -> &'static str {
    if client == reader {
        "you"
    } else if client == "mcp" || client.starts_with("mcp-") {
        "an agent"
    } else {
        "the tools page"
    }
}

/// A change that the source has now.
#[derive(Clone, Debug)]
struct Kept {
    what: What,
    by: String,
    from: String,
    to: String,
    at: String,
}

/// A set that the game has not answered yet, and what was read for it before.
struct Taking {
    token: u64,
    what: What,
    client: String,
    to: Value,
    held: Value,
    /// Nothing until it is read, and for a value that the game does not have.
    from: Option<Value>,
    made: Value,
    undoes: bool,
}

/// What an answer of the game is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reading {
    /// What a value was before it is set, and who made it.
    Before(u64),
    Made(u64),
    /// Whether the set was taken.
    Set(u64),
    /// What a change is by now, for the list with this token.
    Now(u64, u64),
    /// Something that needs no answer.
    Nothing,
}

struct Listing {
    token: u64,
    client: String,
    id: u64,
    left: usize,
}

#[derive(Default)]
pub(super) struct Changes {
    stand: Vec<Change>,
    kept: VecDeque<Kept>,
    /// What was changed while no more could stand, so that no list has it.
    unlisted: HashSet<What>,
    taking: Vec<Taking>,
    listing: Vec<Listing>,
    /// The change that the next list asks the game about first.
    looks_from: usize,
    next: u64,
    /// What the keeper's thread has still to do.
    pub(super) errands: VecDeque<Errand>,
    /// Where the game's own files are. A copy of the game that is thrown away has none.
    pub(super) game: Option<PathBuf>,
}

impl Changes {
    fn token(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn at(&self, id: u64) -> Option<usize> {
        self.stand.iter().position(|change| change.id == id)
    }

    /// Why a change that somebody names cannot be found.
    fn gone(&self, id: u64) -> String {
        if id > self.next || self.next == 0 {
            return format!("there is no change {id}. List them first");
        }
        format!(
            "change {id} is not as it was: somebody changed, kept or undid it since. List them again"
        )
    }

    /// Somebody sets a value. Gives the requests that must reach the game before it, and the token that its own answer has.
    pub(super) fn take(
        &mut self,
        client: &str,
        what: What,
        to: Value,
        undoes: bool,
    ) -> (Vec<(Value, Reading)>, Reading) {
        let token = self.token();
        let known = self.stand.iter().any(|change| change.what == what);
        let mut before = Vec::new();
        // What is taken back may be of something that is gone, which this tells.
        if !known || undoes {
            before.push((what.read(), Reading::Before(token)));
        }
        if !known {
            before.extend(what.made().map(|request| (request, Reading::Made(token))));
        }
        self.taking.push(Taking {
            token,
            what,
            client: client.to_owned(),
            to,
            held: Value::Null,
            from: None,
            made: Value::Null,
            undoes,
        });
        (before, Reading::Set(token))
    }

    /// The step before the last one, for whoever takes the last one back.
    pub(super) fn undo(&self, id: u64) -> Result<(What, Value, Value), String> {
        let at = self.at(id).ok_or_else(|| self.gone(id))?;
        let change = &self.stand[at];
        let from = change.last().from.clone();
        let mut request = change.what.set(&from);
        if change.steps.len() == 1 && matches!(change.what, What::Scene { .. }) {
            // The scene has it from the source again.
            request["hold"] = false.into();
        }
        Ok((change.what.clone(), request, from))
    }

    /// Take an answer of the game, before whoever asked has it. Gives an event for everybody else when a
    /// value has changed.
    pub(super) fn answered(
        &mut self,
        reading: Reading,
        answer: &mut Value,
    ) -> Option<(String, Value)> {
        let result = &answer["result"];
        match reading {
            Reading::Nothing => {}
            Reading::Before(token) => {
                if let Some(taking) = self.taking.iter_mut().find(|taking| taking.token == token) {
                    (taking.held, taking.from) = taking.what.held(result);
                }
            }
            Reading::Made(token) => {
                if let Some(taking) = self.taking.iter_mut().find(|taking| taking.token == token) {
                    taking.made = result.clone();
                }
            }
            Reading::Set(token) => {
                let at = self
                    .taking
                    .iter()
                    .position(|taking| taking.token == token)?;
                let mut taking = self.taking.swap_remove(at);
                if taking.undoes && taking.from.is_none() && answer.get("error").is_some() {
                    // There is nothing left to give the value back to, so this is all there is to undo.
                    self.stand.retain(|change| change.what != taking.what);
                    if let Some(answer) = answer.as_object_mut() {
                        answer.retain(|field, _| field == "id" || field == "tick");
                        let result = json!({"undone": taking.what.name(), "gone": true});
                        answer.insert("result".into(), result);
                    }
                    return None;
                }
                if answer.get("error").is_none() {
                    // A scene says what it took of the value.
                    if let (What::Scene { .. }, Some(took)) = (&taking.what, result.get("value")) {
                        taking.to = took.clone();
                    }
                    let what = taking.what.clone();
                    let changed = self.changed(taking);
                    if self.unlisted.contains(&what) {
                        answer["unlisted"] = full().into();
                    }
                    return changed;
                }
            }
            Reading::Now(listing, id) => {
                if let Some(at) = self.at(id) {
                    let change = &mut self.stand[at];
                    let now = change.what.held(result).1;
                    // Another scene may run now, and this one's numbers wait for it.
                    change.gone = now.is_none() && !matches!(change.what, What::Scene { .. });
                    change.now = now.filter(|now| !same(now, &change.last().to));
                }
                if let Some(list) = self.listing.iter_mut().find(|list| list.token == listing) {
                    list.left -= 1;
                }
                self.list_when_read();
            }
        }
        None
    }

    fn changed(&mut self, taking: Taking) -> Option<(String, Value)> {
        let Taking {
            what,
            client,
            mut to,
            held,
            from,
            made,
            undoes,
            ..
        } = taking;
        let id = self.token();
        let at = self.stand.iter().position(|change| change.what == what);
        if let What::Setting(_) = what {
            let control = at.map_or(&held, |at| &self.stand[at].held);
            to = taken(control, to);
        }
        let mut row = what.json();
        let Some(at) = at else {
            // What the value was is not known, so there is nothing to go back to.
            let from = from.filter(|from| !undoes && !same(from, &to))?;
            if self.stand.len() >= MOST {
                self.unlisted.insert(what);
                return None;
            }
            row["from"] = from.clone();
            row["to"] = to.clone();
            self.stand.push(Change {
                id,
                what,
                steps: vec![Step {
                    by: client.clone(),
                    from,
                    to,
                }],
                held,
                made,
                now: None,
                gone: false,
                said: None,
                warned: None,
            });
            self.errands.push_back(Errand::Note(id));
            return Some((client, row));
        };
        let change = &mut self.stand[at];
        if !undoes && same(&change.last().to, &to) {
            return None;
        }
        change.id = id;
        (change.now, change.warned) = (None, None);
        row["from"] = change.last().to.clone();
        row["to"] = to.clone();
        if undoes {
            // Somebody else's step may have come between, which goes with it.
            let to = change.steps.iter().rposition(|step| same(&step.from, &to));
            change.steps.truncate(to.unwrap_or(0));
        } else if change.last().by == client {
            change.steps.last_mut().expect("a step").to = to;
        } else {
            let from = change.last().to.clone();
            change.steps.push(Step {
                by: client.clone(),
                from,
                to,
            });
        }
        // Back where it began, by whatever way.
        if change
            .steps
            .last()
            .is_none_or(|last| same(&change.steps[0].from, &last.to))
        {
            self.stand.remove(at);
        }
        if undoes {
            row["undone"] = true.into();
        }
        Some((client, row))
    }

    /// Somebody asks for the list. Gives the reads that say what each value is by now.
    pub(super) fn list(&mut self, client: &str, id: u64, ready: bool) -> Vec<(Value, Reading)> {
        let token = self.token();
        let mut reads: Vec<(Value, Reading)> = Vec::new();
        if ready {
            let (before, first) = self.stand.split_at(self.looks_from.min(self.stand.len()));
            let each = first.iter().chain(before).take(LOOKS);
            reads.extend(each.map(|change| (change.what.read(), Reading::Now(token, change.id))));
            self.looks_from += LOOKS;
            if self.looks_from >= self.stand.len() {
                self.looks_from = 0;
            }
        }
        self.listing.push(Listing {
            token,
            client: client.to_owned(),
            id,
            left: reads.len(),
        });
        self.list_when_read();
        reads
    }

    fn list_when_read(&mut self) {
        for list in self.listing.extract_if(.., |list| list.left == 0) {
            self.errands.push_back(Errand::List {
                client: list.client,
                id: list.id,
            });
        }
    }

    /// Somebody keeps a change.
    pub(super) fn keep(&mut self, client: &str, id: u64, change: u64) -> Result<(), String> {
        self.at(change).ok_or_else(|| self.gone(change))?;
        self.errands.push_back(Errand::Keep {
            client: client.to_owned(),
            id,
            change,
        });
        Ok(())
    }

    /// The game went away with whatever it was asked.
    pub(super) fn lost(&mut self) {
        self.taking.clear();
        for list in &mut self.listing {
            list.left = 0;
        }
        self.list_when_read();
    }

    /// Why the list is not all that was changed, where it is not.
    fn unlisted(&self) -> Option<String> {
        let many = self.unlisted.len();
        (many > 0).then(|| format!("{}. It misses {many} so far", full()))
    }

    /// The changes that no source has, in words, for somebody who closes the game.
    pub(super) fn left(&self) -> Vec<String> {
        let each = self.stand.iter().map(|change| {
            format!(
                "{} {} -> {}",
                change.what.name(),
                change.steps[0].from,
                change.last().to
            )
        });
        each.chain(self.unlisted()).collect()
    }
}

/// What is said of a change that comes when no more can stand.
fn full() -> String {
    format!(
        "The list holds {MOST} changes and is full. Undo or keep some to have the next ones in it"
    )
}

/// What a setting makes of a number that it is given: it stays in its range, and on its steps.
fn taken(control: &Value, to: Value) -> Value {
    let number = |name: &str| control[name].as_f64();
    let (Some(min), Some(max), Some(given)) = (number("min"), number("max"), to.as_f64()) else {
        return to;
    };
    let step = number("step").filter(|step| *step > 0.0);
    let on = step.map_or(given, |step| min + ((given - min) / step).round() * step);
    let on = on.clamp(min, max);
    if same(&json!(on), &to) { to } else { json!(on) }
}

/// A fixed-point number and a slider's do not end alike.
fn same(one: &Value, other: &Value) -> bool {
    if one.is_i64() && other.is_i64() {
        return one == other;
    }
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => crate::written::near(one, other),
        _ => one == other,
    }
}

#[cfg(test)]
mod tests;
