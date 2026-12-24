//! The names of types and functions, as a game writes them.
//!
//! The compiler spells an item out with the crate that defines it, and the engine's is
//! `thrum_engine`. A game reaches it as `thrum`. These names are more than text for a person: a
//! save, a recording and the digest of a world hold them. So the engine's own items are always
//! `thrum`'s, whichever crate they are in.

use std::{
    collections::BTreeMap,
    sync::{PoisonError, RwLock},
};

/// How the compiler spells the engine's own crate, and what a game calls it.
const OWN: &str = "thrum_engine::";
const REACHED: &str = "thrum::";

/// The name of a type or a function.
pub(crate) fn type_name<T: ?Sized>() -> &'static str {
    /// Each name once, for as long as the program runs.
    static NAMED: RwLock<BTreeMap<&str, &str>> = RwLock::new(BTreeMap::new());
    let spelled = std::any::type_name::<T>();
    if !spelled.contains(OWN) {
        return spelled;
    }
    let known = NAMED.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(name) = known.get(spelled) {
        return name;
    }
    drop(known);
    let mut named = NAMED.write().unwrap_or_else(PoisonError::into_inner);
    named
        .entry(spelled)
        .or_insert_with(|| spelled.replace(OWN, REACHED).leak())
}

/// Text that may name the engine's own items, with the names a game gives them.
pub(crate) fn as_reached(text: String) -> String {
    if text.contains(OWN) {
        text.replace(OWN, REACHED)
    } else {
        text
    }
}

/// What a game calls an item that `text` starts with, in two parts to be read one after the other.
pub(crate) const fn reached(text: &str) -> (&[u8], &[u8]) {
    let (text, own) = (text.as_bytes(), OWN.as_bytes());
    let mut index = 0;
    while index < own.len() {
        if index == text.len() || text[index] != own[index] {
            return (&[], text);
        }
        index += 1;
    }
    (REACHED.as_bytes(), text.split_at(own.len()).1)
}

#[cfg(test)]
mod tests {
    use super::{as_reached, reached, type_name};
    use crate::{Data, Entity};

    #[test]
    fn the_engines_items_have_the_names_a_game_gives_them() {
        assert_eq!(type_name::<u8>(), "u8");
        let named = type_name::<Vec<Entity>>();
        assert!(named.starts_with("alloc::vec::Vec<thrum::"), "{named}");
        assert_eq!(named.as_ptr(), type_name::<Vec<Entity>>().as_ptr());

        assert_eq!(as_reached(type_name::<u8>().into()), "u8");
        assert_eq!(as_reached(Entity::SCHEMA.into()).find("thrum::"), Some(0));
        assert_eq!(
            reached("thrum_engine::Angle"),
            (&b"thrum::"[..], &b"Angle"[..])
        );
        assert_eq!(reached("thrum_engine"), (&b""[..], &b"thrum_engine"[..]));
    }
}
