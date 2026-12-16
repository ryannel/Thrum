//! Per-library registration of `prefabs!` and `ids!` declarations.
//!
//! A single-binary game registers every constructor into set `0`. When a
//! persistent Mac development host loads a rebuilt game library with `dlopen`,
//! it opens a fresh set before the load and closes it when the load returns so
//! each build's declarations stay isolated from earlier libraries still loaded
//! in the process.

use std::{
    cell::Cell,
    sync::{LazyLock, Mutex, PoisonError},
};

use crate::{content::IdDeclaration, prefab::Declaration};

#[derive(Default)]
struct Declarations {
    prefabs: Vec<&'static Declaration>,
    ids: Vec<&'static IdDeclaration>,
}

struct Registry {
    sets: Vec<Declarations>,
}

impl Registry {
    fn new() -> Self {
        Self {
            sets: vec![Declarations::default()],
        }
    }
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(Registry::new()));

thread_local! {
    static CURRENT: Cell<usize> = const { Cell::new(0) };
    static LOADING: Cell<Option<usize>> = const { Cell::new(None) };
}

fn lock_registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn register_prefab(declaration: &'static Declaration) {
    let index = LOADING.with(Cell::get).unwrap_or(0);
    let mut registry = lock_registry();
    registry.sets[index].prefabs.push(declaration);
}

pub(crate) fn register_id(declaration: &'static IdDeclaration) {
    let index = LOADING.with(Cell::get).unwrap_or(0);
    let mut registry = lock_registry();
    registry.sets[index].ids.push(declaration);
}

pub(crate) fn begin_load() -> usize {
    let mut registry = lock_registry();
    let index = registry.sets.len();
    registry.sets.push(Declarations::default());
    drop(registry);
    LOADING.with(|cell| {
        assert!(
            cell.get().is_none(),
            "nested game library loads are not supported"
        );
        cell.set(Some(index));
    });
    index
}

pub(crate) fn end_load(index: usize) {
    LOADING.with(|cell| {
        assert_eq!(
            cell.get(),
            Some(index),
            "mismatched game library load scope"
        );
        cell.set(None);
    });
}

pub(crate) fn current() -> usize {
    CURRENT.with(Cell::get)
}

pub(crate) fn with_set<R>(set: usize, run: impl FnOnce() -> R) -> R {
    struct Guard(usize);
    impl Drop for Guard {
        fn drop(&mut self) {
            CURRENT.with(|cell| cell.set(self.0));
        }
    }
    let previous = CURRENT.with(|cell| cell.replace(set));
    let _guard = Guard(previous);
    run()
}

pub(crate) fn prefabs(set: usize) -> Vec<&'static Declaration> {
    let registry = lock_registry();
    registry
        .sets
        .get(set)
        .map(|entry| entry.prefabs.clone())
        .unwrap_or_default()
}

pub(crate) fn prefab_count(set: usize) -> usize {
    let registry = lock_registry();
    registry
        .sets
        .get(set)
        .map_or(0, |entry| entry.prefabs.len())
}

pub(crate) fn ids(set: usize) -> Vec<&'static IdDeclaration> {
    let registry = lock_registry();
    registry
        .sets
        .get(set)
        .map(|entry| entry.ids.clone())
        .unwrap_or_default()
}

/// Run a closure inside a fresh isolated per-library declaration scope.
///
/// ```
/// let value = thrum::__library_load_scope(|| 42);
/// assert_eq!(value, 42);
/// ```
#[doc(hidden)]
pub fn __library_load_scope<R>(run: impl FnOnce() -> R) -> R {
    struct Guard(usize);
    impl Drop for Guard {
        fn drop(&mut self) {
            end_load(self.0);
        }
    }
    let set = begin_load();
    let _guard = Guard(set);
    with_set(set, run)
}
