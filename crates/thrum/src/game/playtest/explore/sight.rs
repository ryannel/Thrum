//! What an exploring player sees: where it is, and what the game says of itself.
//!
//! A game keeps what matters in named resources, components, scenes and phases, and all of it can be
//! read by name. A **word** is one such name with a value that can be counted: a yes or no, a phase,
//! a small number, whether an `Option` holds something, how many of a kind there are. A number that
//! has a fraction says how something moves and is left out.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

use serde_json::Value;
use thrum_core::profile::Digest;
use thrum_playtest::explore::Spot;

use super::player::Known;
use crate::{Entity, Player, Transform2d, Transform3d, game::TestGame, runtime::collect_entities};

/// The longest text that is a word's value and not a name made for one thing.
const LONGEST: usize = 28;
/// The most things of a kind whose own components are read. More are a crowd, which is counted.
const CROWD: usize = 12;
/// Numbers up to this are told apart. Beyond it, only each doubling is.
const EXACT: i64 = 8;

/// One thing the game says of itself.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Word {
    pub(super) path: String,
    pub(super) value: String,
    /// The path and both, as numbers.
    pub(super) name: u64,
    whole: u64,
}

impl Word {
    fn new(path: String, value: String) -> Self {
        let name = number(&[path.as_bytes()]);
        let whole = number(&[path.as_bytes(), value.as_bytes()]);
        Self {
            path,
            value,
            name,
            whole,
        }
    }
}

impl Word {
    /// The word with its value, as a number.
    pub(super) const fn whole(&self) -> u64 {
        self.whole
    }
}

fn number(parts: &[&[u8]]) -> u64 {
    let mut digest = Digest::default();
    for part in parts {
        digest.bytes(part);
        digest.bytes(&[0xff]);
    }
    digest.finish()
}

/// The least and the greatest corner of a level.
pub(super) type Bounds = [[f32; 3]; 2];

/// Everything the game says of itself at one tick.
#[derive(Clone, Debug, Default)]
pub(super) struct Reading {
    parts: Vec<Arc<[Word]>>,
    /// Where the level it is in lies, which is no word of the game.
    pub(super) bounds: Option<Bounds>,
}

/// An end the caller named: a word, and its value where one was given.
#[derive(Clone, Debug)]
pub(super) struct Aim {
    /// As it was written.
    pub(super) asked: String,
    pub(super) word: String,
    value: Option<String>,
}

impl Aim {
    pub(super) fn read(asked: &str) -> Self {
        let (word, value) = match asked.split_once('=') {
            Some((word, value)) => (word, Some(value.trim().to_owned())),
            None => (asked, None),
        };
        Self {
            asked: asked.to_owned(),
            word: word.trim().to_owned(),
            value,
        }
    }

    /// Whether a word with this value is the end. A word alone is once it holds anything.
    pub(super) fn is(&self, word: &str, value: &str) -> bool {
        self.word == word
            && match &self.value {
                Some(wanted) => wanted == value,
                None => !matches!(value, NONE | "false" | "0"),
            }
    }
}

impl Reading {
    pub(super) fn words(&self) -> impl Iterator<Item = &Word> {
        self.parts.iter().flat_map(|part| part.iter())
    }

    /// The state of the game as a number, without the words that say nothing of it.
    pub(super) fn state(&self, idle: &BTreeSet<u64>) -> u64 {
        let words = self.words().filter(|word| !idle.contains(&word.name));
        words.fold(1, |state: u64, word| {
            state.rotate_left(5).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ word.whole
        })
    }

    /// Add what the game's own scenarios and the caller call a goal, and whether it is reached.
    pub(super) fn add_goals<'a>(
        &mut self,
        goals: impl Iterator<Item = (&'a str, bool)>,
        asked: Option<&'a Aim>,
    ) {
        let asked = asked.map(|aim| {
            let met = self.words().any(|word| aim.is(&word.path, &word.value));
            (aim.asked.as_str(), met)
        });
        let met = asked.into_iter().chain(goals);
        let met: Vec<_> = met
            .map(|(name, met)| Word::new(format!("{GOAL}{name}"), met.to_string()))
            .collect();
        if !met.is_empty() {
            self.parts.push(met.into());
        }
    }

    /// Where in the game this is, as a number: its level, its scene and its phase.
    fn level(&self) -> u64 {
        let places = self.words().filter(|word| is_place(&word.path));
        places.fold(1, |level: u64, word| level.rotate_left(7) ^ word.whole)
    }

    /// The value of one word.
    pub(super) fn value(&self, path: &str) -> Option<&str> {
        let mut words = self.words().filter(|word| word.path == path);
        words.next().map(|word| word.value.as_str())
    }

    /// Words that are otherwise than in `before`, with what they were.
    pub(super) fn changed<'a>(&'a self, before: &'a Self) -> Vec<(&'a Word, Option<&'a Word>)> {
        let mut parts = self.parts.iter().zip(&before.parts);
        if self.parts.len() == before.parts.len() && parts.all(|(a, b)| Arc::ptr_eq(a, b)) {
            return Vec::new();
        }
        let known: HashMap<u64, &Word> = before.words().map(|word| (word.name, word)).collect();
        self.words()
            .filter_map(|word| {
                let before = known.get(&word.name).copied();
                (before.map(|before| before.whole) != Some(word.whole)).then_some((word, before))
            })
            .collect()
    }
}

/// Which thing of the world the player moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Body {
    /// The character the game gave its first player.
    Character,
    /// The first of this kind, which the controls were seen to move.
    Like(Kind),
}

/// What a thing is: the prefab it was made from, and which of the game's components it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Kind {
    prefab: Option<u128>,
    components: u64,
}

/// A component of the game's own, or one of the engine's that tells kinds apart.
struct Own {
    column: usize,
    /// Its name, for one of the game's.
    name: Option<&'static str>,
}

/// Reads a game's words, and remembers how it read what has not changed.
#[derive(Default)]
pub(super) struct Eyes {
    own: Option<Vec<Own>>,
    read: HashMap<(u64, u64), Arc<[Word]>>,
    counted: HashMap<u64, Arc<[Word]>>,
    entities: Vec<(Entity, thrum_core::Handle)>,
}

impl Eyes {
    /// What the game says of itself now.
    pub(super) fn read(&mut self, game: &TestGame, known: &Known) -> Reading {
        let state = &game.authority.state;
        let program = &game.authority.program;
        let mut parts = Vec::new();
        let place = (state.scene as u64) << 32 | state.phase.map_or(0, |phase| phase as u64 + 1);
        parts.push(self.keep((0, place), || {
            let place = program.dev_place(state.scene, state.phase);
            let mut words = vec![Word::new("scene".into(), plain(&place["name"]))];
            if state.phase.is_some() {
                words.push(Word::new(
                    "phase".into(),
                    plain(&place["phase"]["$variant"]),
                ));
            }
            words
        }));
        let bounds = game.level_lies();
        if let Some([low, high]) = bounds {
            // A game has no name for its levels that every game would have, so its size is one.
            let up = if high[2] > low[2] { 2 } else { 1 };
            let [across, up] = [0, up].map(|axis| (high[axis] - low[axis]).round());
            let level = format!("{across} by {up}");
            let key = (u64::MAX, number(&[level.as_bytes()]));
            parts.push(self.keep(key, || vec![Word::new(LEVEL.into(), level)]));
        }
        for (index, (value, _)) in state.dev_resources().enumerate() {
            // What the engine keeps for itself is no word of the game.
            if value.name().starts_with(ENGINE) {
                continue;
            }
            let mut digest = Digest::default();
            value.encode_value(&mut digest);
            let key = (
                index as u64 + 1,
                digest.finish() ^ number(&[value.name().as_bytes()]),
            );
            parts.push(self.keep(key, || {
                let mut words = Vec::new();
                flatten(short(value.name()), &value.read_fields(), &mut words);
                words
            }));
        }
        self.things(game, known, &mut parts);
        Reading { parts, bounds }
    }

    fn keep(&mut self, key: (u64, u64), read: impl FnOnce() -> Vec<Word>) -> Arc<[Word]> {
        // A resource that counts time is another each tick.
        if self.read.len() > 20_000 {
            self.read.clear();
        }
        Arc::clone(self.read.entry(key).or_insert_with(|| read().into()))
    }

    /// The player's own components, and how many there are of each kind of thing and what a few of
    /// them say.
    fn things(&mut self, game: &TestGame, known: &Known, parts: &mut Vec<Arc<[Word]>>) {
        let columns = &game.authority.program.columns;
        let own = self.own.get_or_insert_with(|| {
            let columns = columns.iter().enumerate();
            columns
                .filter_map(|(column, held)| {
                    let engine = held.name.starts_with(ENGINE);
                    (!engine).then(|| Own {
                        column,
                        name: Some(short(held.name)),
                    })
                })
                .take(64)
                .collect()
        });
        let world = game.runtime.read();
        collect_entities(&world, &mut self.entities);
        let mut kinds: BTreeMap<Kind, Vec<usize>> = BTreeMap::new();
        for (index, &(_, handle)) in self.entities.iter().enumerate() {
            kinds
                .entry(kind_of(game, &world, own, handle))
                .or_default()
                .push(index);
        }
        let player = game.body(&known.body, &self.entities, own);
        let mut digest = Digest::default();
        let mut said: Vec<Word> = Vec::new();
        for (kind, members) in &kinds {
            digest.bytes(&kind.prefab.unwrap_or(0).to_le_bytes());
            digest.bytes(&kind.components.to_le_bytes());
            digest.bytes(&members.len().to_le_bytes());
            if members.len() > CROWD {
                continue;
            }
            let mut counted: BTreeMap<(String, String), i64> = BTreeMap::new();
            for &member in members {
                let (entity, handle) = self.entities[member];
                let is_player = Some(entity) == player;
                for (bit, own) in own.iter().enumerate() {
                    let (Some(name), true) = (own.name, kind.components & (1 << bit) != 0) else {
                        continue;
                    };
                    let bindings = game.authority.program.spatial_bindings();
                    let read = (columns[own.column].inspect)(bindings, &world, handle, &[]);
                    let Some(Ok(fields)) = read else { continue };
                    let mut words = Vec::new();
                    flatten(name, &fields, &mut words);
                    if is_player {
                        said.extend(words);
                    } else {
                        for word in words {
                            *counted.entry((word.path, word.value)).or_default() += 1;
                        }
                    }
                }
            }
            // Several of a kind say one word together, whichever of them says it.
            for ((path, value), count) in counted {
                if members.len() == 1 {
                    said.push(Word::new(path, value));
                } else if value != SET && value != NONE {
                    said.push(Word::new(format!("{path} is {value}"), rounded(count)));
                }
            }
        }
        // Two of three keys are not the same two for everybody.
        for (kind, places) in &known.things {
            let there: Vec<_> = kinds
                .get(kind)
                .into_iter()
                .flatten()
                .filter_map(|&member| game.stands_at(self.entities[member].0))
                .collect();
            let left = places.iter().enumerate().filter(|(_, at)| {
                there
                    .iter()
                    .any(|now| (0..3).all(|axis| (now[axis] - at[axis]).abs() < 0.01))
            });
            let left: Vec<_> = left.map(|(index, _)| (index + 1).to_string()).collect();
            let name = game.name_of(*kind, own);
            said.push(Word::new(format!("{WHICH}{name}"), left.join(" ")));
        }
        if player.is_none() {
            said.push(Word::new("player".into(), "gone".into()));
        }
        let key = digest.finish();
        let counted = self.counted.entry(key).or_insert_with(|| {
            let kinds = kinds.iter().map(|(kind, members)| {
                let count = i64::try_from(members.len()).unwrap_or(i64::MAX);
                Word::new(
                    format!("count of {}", game.name_of(*kind, own)),
                    rounded(count),
                )
            });
            kinds.collect::<Vec<_>>().into()
        });
        parts.push(Arc::clone(counted));
        parts.push(said.into());
    }
}

/// Opens the full name of everything that is the engine's own.
const ENGINE: &str = "thrum::";

/// Opens the word that says whether an end was reached, by the end's name.
pub(super) const GOAL: &str = "goal ";

/// The word that tells one level from another.
pub(super) const LEVEL: &str = "level";

/// Opens the word that says which things of a kind are still there. It tells states apart and is no
/// milestone, because there are as many orders to take things in as there are players.
pub(super) const WHICH: &str = "which of ";

/// Close a value that stands for many. How far somebody counts by chance is no matter of reach.
const LESS: &str = " or less";
const MORE: &str = " or more";

/// Whether a value stands for many.
pub(super) fn is_many(value: &str) -> bool {
    value.ends_with(LESS) || value.ends_with(MORE)
}

/// Whether a word says where in the game a play is.
pub(super) fn is_place(path: &str) -> bool {
    matches!(path, LEVEL | "scene" | "phase")
}

/// Whether a word is never left out, however often it changes.
pub(super) fn is_kept(path: &str) -> bool {
    is_place(path) || path.starts_with(GOAL)
}

/// What a value that holds something is told as, and one that holds nothing.
pub(super) const SET: &str = "set";
pub(super) const NONE: &str = "none";

pub(super) fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn plain(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// A count, told exactly while it is small and by the last doubling it has passed when it is not.
fn rounded(count: i64) -> String {
    if count.abs() <= EXACT {
        return count.to_string();
    }
    let mut step = EXACT;
    while step.saturating_mul(2) <= count.abs() {
        step *= 2;
    }
    if count < 0 {
        format!("-{step}{LESS}")
    } else {
        format!("{step}{MORE}")
    }
}

fn flatten(path: &str, value: &Value, words: &mut Vec<Word>) {
    let mut say = |value: String| words.push(Word::new(path.to_owned(), value));
    match value {
        Value::Null => say(NONE.into()),
        Value::Bool(yes) => say(yes.to_string()),
        Value::Number(number) => say(number.as_i64().map_or_else(|| SET.into(), rounded)),
        Value::String(text) if text.len() <= LONGEST => say(text.clone()),
        Value::String(_) => {}
        Value::Array(items) => {
            say(format!(
                "{} long",
                rounded(i64::try_from(items.len()).unwrap_or(0))
            ));
            // A place or a colour is a list of fractions, which say nothing one by one.
            if items.len() <= 8 && !items.iter().all(Value::is_f64) {
                for (index, item) in items.iter().enumerate() {
                    flatten(&format!("{path}.{index}"), item, words);
                }
            }
        }
        Value::Object(fields) => {
            if is_timer(fields) || fields.values().all(Value::is_f64) {
                return;
            }
            if let Some(variant) = fields.get("$variant") {
                say(plain(variant));
            }
            for (name, field) in fields {
                if name != "$variant" {
                    // The only field of a type that wraps a value has no name of its own.
                    let one = name == "0" && fields.len() == 1;
                    let path = if one {
                        path.to_owned()
                    } else {
                        format!("{path}.{name}")
                    };
                    flatten(&path, field, words);
                }
            }
        }
    }
}

/// A timer runs and ends with every step and jump. That says how the player moves and not where
/// the game stands.
fn is_timer(fields: &serde_json::Map<String, Value>) -> bool {
    let window = |value: &Value| {
        value.as_object().is_some_and(|window| {
            window.len() == 2 && window.contains_key("start") && window.contains_key("end")
        })
    };
    fields.len() == 1
        && fields
            .get("0")
            .is_some_and(|held| window(held) || held.is_null())
}

fn kind_of(
    game: &TestGame,
    world: &thrum_core::sim::WorldRead<'_>,
    own: &[Own],
    handle: thrum_core::Handle,
) -> Kind {
    let columns = &game.authority.program.columns;
    let mut components = 0;
    for (bit, own) in own.iter().enumerate() {
        if world.has_component(handle, columns[own.column].key) {
            components |= 1 << bit;
        }
    }
    Kind {
        prefab: game.dev_origin(world, handle),
        components,
    }
}

impl TestGame {
    /// Where the level lies, if there is one.
    fn level_lies(&self) -> Option<Bounds> {
        let state = &self.authority.state;
        if self.level2d().piece_count() > 0 {
            let bounds = self.level2d().bounds();
            return Some([bounds.min, bounds.max].map(|at| [at.x.float(), at.y.float(), 0.0]));
        }
        if state.space3d && state.level3d.recipe.piece_count() > 0 {
            let bounds = self.level3d().bounds();
            let corners = [bounds.min, bounds.max];
            return Some(corners.map(|at| [at.x, at.y, at.z].map(crate::Num::float)));
        }
        None
    }

    /// The name of a kind of thing, unless it has none of its own.
    pub(super) fn telling_name(&self, kind: Kind, eyes: &Eyes) -> Option<String> {
        (kind.prefab.is_some() || kind.components != 0).then(|| self.kind_name(kind, eyes))
    }

    /// Every mark of the level, by name.
    pub(super) fn every_mark(&self) -> Vec<(String, [f32; 3])> {
        let flat = self.level2d().every_mark();
        let mut marks: Vec<_> = flat
            .map(|(mark, at)| (format!("{mark:?}"), [at.x.float(), at.y.float(), 0.0]))
            .collect();
        if self.authority.state.space3d {
            marks.extend(self.level3d().every_mark().iter().map(|(mark, at)| {
                (
                    format!("{mark:?}"),
                    [at.x.float(), at.y.float(), at.z.float()],
                )
            }));
        }
        marks
    }

    fn name_of(&self, kind: Kind, own: &[Own]) -> String {
        let program = &self.authority.program;
        let mut prefabs = program.prefabs.keys_and_names();
        if let Some((_, name)) = prefabs.find(|(key, _)| Some(*key) == kind.prefab) {
            return name.to_owned();
        }
        let held = own
            .iter()
            .enumerate()
            .filter(|(bit, _)| kind.components & (1 << bit) != 0);
        let names: Vec<_> = held.filter_map(|(_, own)| own.name).collect();
        if names.is_empty() {
            "things with no name".into()
        } else {
            names.join(" + ")
        }
    }

    fn body(
        &self,
        body: &Body,
        entities: &[(Entity, thrum_core::Handle)],
        own: &[Own],
    ) -> Option<Entity> {
        match body {
            Body::Character => self.players().character(Player::FIRST),
            Body::Like(kind) => {
                let world = self.runtime.read();
                let mut like = entities.iter();
                like.find(|(_, handle)| kind_of(self, &world, own, *handle) == *kind)
                    .map(|(entity, _)| *entity)
            }
        }
    }

    /// Where the player is, and which thing it is.
    pub(super) fn player_at(&self, body: &Body, eyes: &Eyes) -> Option<(Entity, [f32; 3])> {
        let own = eyes.own.as_deref().unwrap_or_default();
        let entity = self.body(body, &eyes.entities, own)?;
        Some((entity, self.stands_at(entity)?))
    }

    /// The player, for a game that nobody has looked at yet.
    pub(super) fn first_like(&self, known: &Known) -> Option<Entity> {
        let mut eyes = Eyes::default();
        let _read = eyes.read(self, known);
        self.player_at(&known.body, &eyes).map(|(entity, _)| entity)
    }

    /// What the player is called, for a game that nobody has looked at yet.
    pub(super) fn first_named(&self, known: &Known) -> Option<String> {
        let mut eyes = Eyes::default();
        let _read = eyes.read(self, known);
        let (player, _) = self.player_at(&known.body, &eyes)?;
        let placed = self.placed(&eyes).into_iter();
        let (_, kind, _) = placed.into_iter().find(|(entity, ..)| *entity == player)?;
        Some(self.kind_name(kind, &eyes))
    }

    /// Where everything is that is anywhere.
    pub(super) fn all_places(&self) -> impl Iterator<Item = [f32; 3]> {
        let world = self.runtime.read();
        let mut entities = Vec::new();
        collect_entities(&world, &mut entities);
        entities
            .into_iter()
            .filter_map(|(entity, _)| self.stands_at(entity))
    }

    /// Where a thing is, in the plane or in space.
    pub(super) fn stands_at(&self, entity: Entity) -> Option<[f32; 3]> {
        if let Ok(at) = self.get::<Transform2d>(entity) {
            return Some([at.position.x.float(), at.position.y.float(), 0.0]);
        }
        let at = self.get::<Transform3d>(entity).ok()?.position;
        Some([at.x.float(), at.y.float(), at.z.float()])
    }

    /// Everything that has a place, with what kind of thing it is.
    pub(super) fn placed(&self, eyes: &Eyes) -> Vec<(Entity, Kind, [f32; 3])> {
        let own = eyes.own.as_deref().unwrap_or_default();
        let world = self.runtime.read();
        let mut entities = Vec::new();
        collect_entities(&world, &mut entities);
        entities
            .into_iter()
            .filter_map(|(entity, handle)| {
                let at = self.stands_at(entity)?;
                Some((entity, kind_of(self, &world, own, handle), at))
            })
            .collect()
    }

    /// The name of something that stands at a place like this, if anything does.
    pub(super) fn somewhere_else(&self, like: impl Fn([f32; 3]) -> bool) -> Option<String> {
        let world = self.runtime.read();
        let mut entities = Vec::new();
        collect_entities(&world, &mut entities);
        let (entity, handle) = *entities
            .iter()
            .find(|(entity, _)| self.stands_at(*entity).is_some_and(&like))?;
        let prefab = self.dev_origin(&world, handle);
        let mut names = self.authority.program.prefabs.keys_and_names();
        let name = names.find(|(key, _)| Some(*key) == prefab);
        Some(name.map_or_else(|| format!("{entity:?}"), |(_, name)| name.to_owned()))
    }

    pub(super) fn kind_name(&self, kind: Kind, eyes: &Eyes) -> String {
        self.name_of(kind, eyes.own.as_deref().unwrap_or_default())
    }
}

/// The cell of the level a place is in.
pub(super) fn spot(reading: &Reading, at: Option<[f32; 3]>, known: &Known) -> Spot {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a place too far away for a number is in the last cell there is"
    )]
    let place = at.map_or([0; 3], |at| {
        at.map(|axis| (axis / known.cell).floor() as i32)
    });
    Spot {
        state: reading.state(&known.idle),
        level: reading.level(),
        place,
    }
}
