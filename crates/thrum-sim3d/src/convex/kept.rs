//! The hulls that this program has met, each for good.
//!
//! This is the one thing here that lies outside the inputs of a rule. A number names the same
//! corners and faces on every machine, a hull is never changed or dropped, and nobody can ask which
//! there are. So what a rule gets for a number it holds is the same wherever it runs.
#![allow(
    clippy::disallowed_types,
    reason = "a hull follows from its number alone, whoever kept it and when"
)]

use std::{
    collections::BTreeMap,
    sync::{PoisonError, RwLock},
};

use super::ConvexHull;

static KEPT: RwLock<BTreeMap<u64, &'static ConvexHull>> = RwLock::new(BTreeMap::new());

pub(super) fn keep(hull: ConvexHull) -> &'static ConvexHull {
    let mut kept = KEPT.write().unwrap_or_else(PoisonError::into_inner);
    kept.entry(hull.id)
        .or_insert_with(|| Box::leak(Box::new(hull)))
}

pub(super) fn find(id: u64) -> Option<&'static ConvexHull> {
    let kept = KEPT.read().unwrap_or_else(PoisonError::into_inner);
    kept.get(&id).copied()
}
