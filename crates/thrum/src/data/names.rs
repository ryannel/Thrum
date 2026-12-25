//! The names of a game's assets, by their identities.
//!
//! A world holds an asset by its identity, and so does its image. Whatever is read from an image, as
//! after a reload or in a replay, gets its name back here.

use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex, PoisonError},
};

use super::schema_id;
use crate::SoilAsset;

type Names = BTreeMap<u128, &'static str>;

/// The names in the catalogs that this program has read, and those of Thrum's own soils.
static NAMES: LazyLock<Mutex<Names>> = LazyLock::new(|| {
    let own = SoilAsset::MADE.iter().filter_map(|(soil, _)| soil.label());
    Mutex::new(own.map(|name| (schema_id(name, &[]), name)).collect())
});

/// Keep the name of an asset for as long as the program runs.
pub(crate) fn keep(id: u128, name: &str) {
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    names
        .entry(id)
        .or_insert_with(|| Box::leak(name.to_owned().into_boxed_str()));
}

/// The name of an asset, if a catalog had it.
pub(crate) fn of(id: u128) -> Option<&'static str> {
    let names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    names.get(&id).copied()
}
