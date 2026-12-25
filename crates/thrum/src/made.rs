//! Where in the game's own Rust a thing was made, for the tool that is asked about it.
//!
//! Only a game built with `dev` keeps it. It is not part of the world: two things that differ in
//! nothing else are the same thing, so no digest, save or comparison sees it.

#[cfg(feature = "dev")]
use std::collections::{HashMap, VecDeque};
use std::panic::Location;

#[cfg(feature = "dev")]
use crate::Entity;

/// How many entities that have gone are still known, for a rewind that brings them back.
#[cfg(feature = "dev")]
const GONE: usize = 4096;

/// The line that made something, where a `dev` build knows it.
#[derive(Clone, Copy, Default)]
pub struct Made(#[cfg(feature = "dev")] Option<&'static Location<'static>>);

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
            Some(Location::caller()),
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
            Some(caller),
        )
    }
}

#[cfg(feature = "dev")]
impl Made {
    /// The game's own file and line, or nothing for what the SDK itself made.
    pub(crate) fn line(self) -> Option<(&'static str, u32)> {
        let caller = self.0?;
        is_the_games(caller).then(|| (caller.file(), caller.line()))
    }

    #[cfg(feature = "play")]
    pub(crate) fn json(self) -> Option<serde_json::Value> {
        let (file, line) = self.line()?;
        Some(serde_json::json!({"file": file, "line": line}))
    }
}

impl Made {
    /// The game's own file, line and column, for a message.
    pub(crate) fn written(self) -> Option<String> {
        #[cfg(feature = "dev")]
        return self
            .0
            .filter(|caller| is_the_games(caller))
            .map(ToString::to_string);
        #[cfg(not(feature = "dev"))]
        None
    }
}

/// Whether this line is the game's own, and not one of the engine, the standard library or a package.
#[cfg(feature = "dev")]
pub(crate) fn is_the_games(place: &Location<'_>) -> bool {
    // The engine's packages lie side by side, and each is named after it.
    let own = file!().trim_end_matches("thrum/src/made.rs");
    let engine = place
        .file()
        .strip_prefix(own)
        .is_some_and(|file| file.starts_with("thrum") && !file.contains("/tests/"));
    let borrowed = [
        "/rustc/",
        "/library/core/",
        "/library/std/",
        "/.cargo/registry/",
    ]
    .iter()
    .any(|other| place.file().contains(other));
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

    /// Keep what an earlier build of the game made, for the entities a reload carries over.
    #[cfg(feature = "play")]
    pub(crate) fn inherit(&mut self, earlier: &Self) {
        for (entity, made) in &earlier.of {
            self.of.entry(*entity).or_insert(*made);
        }
    }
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
