//! Where in the game's own Rust a thing was made, for the tool that is asked about it.
//!
//! Only a game built with `dev` keeps it. It is not part of the world: two things that differ in
//! nothing else are the same thing, so no digest, save or comparison sees it.

use std::panic::Location;
#[cfg(feature = "dev")]
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
};

#[cfg(feature = "dev")]
use serde::{Deserialize, Serialize};

#[cfg(feature = "dev")]
use crate::{Entity, runtime::State};

/// How many entities that have gone are still known, for a rewind that brings them back.
#[cfg(feature = "dev")]
const GONE: usize = 4096;

/// The line that made something, where a `dev` build knows it. A refused value keeps one, and two that differ
/// in their lines alone are equal.
/// ```
/// use thrum::Error;
/// let made = |error| match error {
///     Error::Invalid { made, .. } => made,
///     Error::Refused(_) => panic!("a value was refused"),
/// };
/// let here = made(Error::invalid("speed", "too high"));
/// let there = made(Error::invalid("speed", "too high"));
/// assert!(here == there);
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Default)]
pub struct Made(#[cfg(feature = "dev")] Option<Line>);

/// A line of Rust, in the code that ran it.
#[cfg(feature = "dev")]
#[derive(Clone, Copy)]
struct Line {
    file: &'static str,
    number: u32,
    /// None for a line that an image gives back.
    column: Option<u32>,
    /// Whether the game's code has been loaded again since, so that the line may stand elsewhere.
    earlier: bool,
}

#[cfg(feature = "dev")]
impl From<&'static Location<'static>> for Line {
    fn from(caller: &'static Location<'static>) -> Self {
        Self {
            file: caller.file(),
            number: caller.line(),
            column: Some(caller.column()),
            earlier: false,
        }
    }
}

impl PartialEq for Made {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Made {
    // What prints a world prints the same in every build.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Made")
    }
}

impl Made {
    /// The line that called the function this is in, which has to track its caller.
    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn here() -> Self {
        Self(
            #[cfg(feature = "dev")]
            Some(Location::caller().into()),
        )
    }
}

impl From<&'static Location<'static>> for Made {
    #[cfg_attr(
        not(feature = "dev"),
        expect(unused_variables, reason = "only dev keeps it")
    )]
    fn from(caller: &'static Location<'static>) -> Self {
        Self(
            #[cfg(feature = "dev")]
            Some(caller.into()),
        )
    }
}

#[cfg(feature = "dev")]
impl Made {
    /// The line, or nothing for what the SDK itself made.
    fn own(self) -> Option<Line> {
        self.0.filter(|line| is_the_games(line.file))
    }

    /// The game's own file and line, or nothing for what the SDK itself made.
    pub(crate) fn line(self) -> Option<(&'static str, u32)> {
        self.own().map(|line| (line.file, line.number))
    }

    #[cfg(feature = "play")]
    pub(crate) fn json(self) -> Option<serde_json::Value> {
        let line = self.own()?;
        let mut told = serde_json::json!({"file": line.file, "line": line.number});
        if line.earlier {
            told["before_reload"] = true.into();
        }
        Some(told)
    }

    /// The game's own file, line and column, for a message about the code that runs now.
    pub(crate) fn written(self) -> Option<String> {
        let line = self.own().filter(|line| !line.earlier)?;
        let column = line.column?;
        Some(format!("{}:{}:{column}", line.file, line.number))
    }
}

/// Whether this file is the game's own, and not one of the engine, the standard library or a package.
#[cfg(feature = "dev")]
pub(crate) fn is_the_games(file: &str) -> bool {
    // The engine's packages lie side by side, and each is named after it.
    let own = file!().trim_end_matches("thrum/src/made.rs");
    let engine = file
        .strip_prefix(own)
        .is_some_and(|file| file.starts_with("thrum") && !file.contains("/tests/"));
    let borrowed = [
        "/rustc/",
        "/library/core/",
        "/library/std/",
        "/.cargo/registry/",
    ]
    .iter()
    .any(|other| file.contains(other));
    !borrowed && (cfg!(test) || !engine)
}

/// The line that spawned each entity.
#[cfg(feature = "dev")]
#[derive(Default)]
pub(crate) struct Makers {
    of: HashMap<Entity, Made>,
    gone: VecDeque<Entity>,
}

#[cfg(feature = "dev")]
impl Makers {
    /// Room for a full world and those that have gone, so that a spawn allocates nothing.
    pub(crate) fn make_room(&mut self, entities: usize) {
        self.of
            .reserve((entities + GONE).saturating_sub(self.of.len()));
    }

    pub(crate) fn spawned(&mut self, entity: Entity, made: Made) {
        if made.line().is_some() {
            self.of.insert(entity, made);
        }
    }

    pub(crate) fn retired(&mut self, entity: Entity) {
        if self.of.contains_key(&entity) {
            self.gone.push_back(entity);
            if self.gone.len() > GONE
                && let Some(oldest) = self.gone.pop_front()
            {
                self.of.remove(&oldest);
            }
        }
    }

    pub(crate) fn of(&self, entity: Entity) -> Made {
        self.of.get(&entity).copied().unwrap_or_default()
    }

    fn all(&self) -> impl Iterator<Item = (Entity, Made)> + '_ {
        self.of.iter().map(|(entity, made)| (*entity, *made))
    }
}

/// What the lines of an image made. An image of the world has none of them, and what goes on from it
/// is another world, or the same one under other code.
#[cfg(feature = "dev")]
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Carried(Vec<Of>);

/// Everything that one line made: entities, pieces of a 2D level and pieces of a 3D one.
#[cfg(feature = "dev")]
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Of {
    file: String,
    line: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    before_reload: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    entities: Vec<u128>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pieces: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pieces3d: Vec<u64>,
}

#[cfg(feature = "dev")]
impl Carried {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Say that the code of the game that goes on is not the code of these lines.
    pub(crate) fn before_reload(&mut self) {
        for of in &mut self.0 {
            of.before_reload = true;
        }
    }

    /// Note what made everything that stands in a world.
    pub(crate) fn of(state: &State, makers: &Makers, lives: impl Fn(Entity) -> bool) -> Self {
        let mut lines: BTreeMap<_, Of> = BTreeMap::new();
        let mut note = |made: Made, thing: &dyn Fn(&mut Of)| {
            let Some(line) = made.own() else { return };
            let key = (line.file, line.number, line.earlier);
            let of = lines.entry(key).or_insert_with(|| Of {
                file: line.file.to_owned(),
                line: line.number,
                before_reload: line.earlier,
                ..Of::default()
            });
            thing(of);
        };
        let mut entities: Vec<_> = makers.all().filter(|(entity, _)| lives(*entity)).collect();
        entities.sort_unstable_by_key(|(entity, _)| entity.0);
        for (entity, made) in entities {
            note(made, &|of| of.entities.push(entity.0));
        }
        for (piece, made) in state.level.made_by() {
            note(made, &|of| of.pieces.push(piece));
        }
        for (piece, made) in state.level3d.recipe.made_by() {
            note(made, &|of| of.pieces3d.push(piece));
        }
        Self(lines.into_values().collect())
    }

    /// Give the lines to a world that was read from their image.
    pub(crate) fn give(&self, state: &mut State, makers: &mut Makers) {
        if self.is_empty() {
            return;
        }
        let (mut flat, mut deep) = (HashMap::new(), HashMap::new());
        for of in &self.0 {
            let made = Made(Some(Line {
                file: kept(&of.file),
                number: of.line,
                column: None,
                earlier: of.before_reload,
            }));
            for &entity in &of.entities {
                makers.of.insert(Entity(entity), made);
            }
            flat.extend(of.pieces.iter().map(|piece| (*piece, made)));
            deep.extend(of.pieces3d.iter().map(|piece| (*piece, made)));
        }
        if !flat.is_empty() {
            Arc::make_mut(&mut state.level).give_makers(&flat);
        }
        if !deep.is_empty() {
            Arc::make_mut(&mut state.level3d.recipe).give_makers(&deep);
        }
    }
}

/// A file's name for as long as the program runs, once for each file.
#[cfg(feature = "dev")]
fn kept(file: &str) -> &'static str {
    static FILES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = files.get(file) {
        return known;
    }
    let file: &'static str = Box::leak(file.to_owned().into_boxed_str());
    files.insert(file);
    file
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use super::{GONE, Made, Makers};
    use crate::Entity;

    #[track_caller]
    fn made() -> Made {
        Made::here()
    }

    #[test]
    fn a_maker_is_the_callers_line_and_is_forgotten_long_after_its_entity_went() {
        let (first, line) = (made(), line!());
        assert_eq!(first.line(), Some((file!(), line)));
        assert_eq!(first, Made::default(), "it is no part of what it is on");

        let mut makers = Makers::default();
        makers.spawned(Entity(1), first);
        makers.retired(Entity(1));
        assert_eq!(makers.of(Entity(1)).line(), first.line());
        for entity in 2..=GONE as u128 + 1 {
            makers.spawned(Entity(entity), first);
            makers.retired(Entity(entity));
        }
        assert!(makers.of(Entity(1)).line().is_none());
        assert!(makers.of(Entity(2)).line().is_some());
    }
}
