//! Private typed slot columns and reusable spawn bundles. Registration resolves
//! type erasure once; queries and sparse accesses use checked slot indices.

use std::any::Any;

use super::ComponentRegistry;
use super::undo::{TypedUndo, UndoColumn};

pub(super) trait StorageColumn: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn active_presence(&self) -> Option<&[u64]>;
    fn present(&self, row: usize) -> bool;
    /// A bit for each row that holds a value.
    fn presence(&self) -> &[u64];
    /// Whether no row holds a value.
    fn is_empty(&self) -> bool;
    /// How often a value was put in or taken out. It never goes back.
    fn revision(&self) -> u64;
    fn swap_rows(&mut self, first: usize, second: usize);
    fn clear_slot(&mut self, slot: usize);
    fn clear_all(&mut self);
    fn take_into_undo(&mut self, slot: u32, row: usize, undo: &mut dyn UndoColumn);
}

pub(super) struct TypedStore<T> {
    /// As many rows as the last one that held a value needs, so a component of a few entities
    /// takes their room and not the world's.
    values: Vec<Option<T>>,
    capacity: usize,
    presence: Vec<u64>,
    /// How many rows hold a value.
    held: usize,
    revision: u64,
    /// Moves on when a value comes to a row that had none, or goes from one, or moves.
    members: u64,
    active: Option<ActiveIndex<T>>,
}

/// Disjoint borrows of one store for a chunked in-place kernel.
pub(super) struct StoreParts<'a, T> {
    pub(super) values: &'a mut [Option<T>],
    pub(super) presence: &'a [u64],
    pub(super) active: Option<ActiveParts<'a, T>>,
}

/// Mutable active-index words and the predicate that refreshes them.
pub(super) type ActiveParts<'a, T> = (&'a mut [u64], fn(&T) -> bool);

struct ActiveIndex<T> {
    predicate: fn(&T) -> bool,
    words: Vec<u64>,
}

impl<T> TypedStore<T> {
    pub(super) fn allocation_bytes(capacity: usize, indexed: bool) -> Option<usize> {
        let words = capacity.div_ceil(64) * (1 + usize::from(indexed));
        size_of::<Option<T>>()
            .checked_mul(capacity)?
            .checked_add(words * size_of::<u64>())?
            .checked_add(size_of::<Self>())
    }

    pub(super) fn new(capacity: usize) -> Self {
        Self {
            values: Vec::new(),
            capacity,
            presence: vec![0; capacity.div_ceil(64)],
            held: 0,
            revision: 0,
            members: 0,
            active: None,
        }
    }

    pub(super) fn new_indexed(capacity: usize, predicate: fn(&T) -> bool) -> Self {
        Self {
            active: Some(ActiveIndex {
                predicate,
                words: vec![0; capacity.div_ceil(64)],
            }),
            ..Self::new(capacity)
        }
    }

    pub(super) fn get(&self, slot: usize) -> Option<&T> {
        self.values.get(slot)?.as_ref()
    }

    /// See the field.
    pub(super) fn members(&self) -> u64 {
        self.members
    }

    pub(super) fn held(&self) -> usize {
        self.held
    }

    pub(super) fn rows_present(&self) -> impl Iterator<Item = usize> + '_ {
        self.presence.iter().enumerate().flat_map(|(word, &bits)| {
            std::iter::successors((bits != 0).then_some(bits), |&bits| {
                let bits = bits & (bits - 1);
                (bits != 0).then_some(bits)
            })
            .map(move |bits| word * 64 + bits.trailing_zeros() as usize)
        })
    }

    fn make_rows(&mut self, count: usize) {
        const FEWEST: usize = 64;
        if self.values.len() < count {
            assert!(count <= self.capacity, "a row of the world");
            let count = count.next_power_of_two().max(FEWEST).min(self.capacity);
            self.values.reserve_exact(count - self.values.len());
            self.values.resize_with(count, || None);
        }
    }

    /// Reevaluate an indexed value after direct mutable access, before any
    /// active-presence query can observe the store. Ordinary columns do no work.
    pub(super) fn refresh_active(&mut self, slot: usize) {
        if let Some(active) = &mut self.active {
            let bit = 1_u64 << (slot % 64);
            let word = &mut active.words[slot / 64];
            let value = self.values.get(slot).and_then(Option::as_ref);
            if value.is_some_and(active.predicate) {
                *word |= bit;
            } else {
                *word &= !bit;
            }
        }
    }

    pub(super) fn swap_rows(&mut self, first: usize, second: usize) {
        self.members += 1;
        if self.get(first).is_none() && self.get(second).is_none() {
            return;
        }
        self.make_rows(first.max(second) + 1);
        self.values.swap(first, second);
        for row in [first, second] {
            let bit = 1_u64 << (row % 64);
            let presence = &mut self.presence[row / 64];
            if self.values[row].is_some() {
                *presence |= bit;
            } else {
                *presence &= !bit;
            }
            self.refresh_active(row);
        }
    }

    /// Present slots satisfying the registered predicate, when indexing was
    /// selected. Direct writes must call `refresh_active` before reading this.
    pub(super) fn active_presence(&self) -> Option<&[u64]> {
        self.active.as_ref().map(|active| active.words.as_slice())
    }

    pub(super) fn insert(&mut self, slot: usize, value: T) -> Option<T> {
        self.make_rows(slot + 1);
        let prior = self.values[slot].replace(value);
        self.revision += 1;
        if prior.is_none() {
            self.held += 1;
            self.members += 1;
        }
        self.presence[slot / 64] |= 1_u64 << (slot % 64);
        self.refresh_active(slot);
        prior
    }

    pub(super) fn remove(&mut self, slot: usize) -> Option<T> {
        let prior = self.values.get_mut(slot)?.take();
        if prior.is_some() {
            self.revision += 1;
            self.held -= 1;
            self.members += 1;
            self.presence[slot / 64] &= !(1_u64 << (slot % 64));
        }
        if let Some(active) = &mut self.active {
            active.words[slot / 64] &= !(1_u64 << (slot % 64));
        }
        prior
    }

    /// Split values, presence and any active index for word-aligned chunked
    /// kernels. Callers must refresh the active words of every visited row.
    pub(super) fn split_for_chunks(&mut self) -> StoreParts<'_, T> {
        self.make_rows(self.capacity);
        StoreParts {
            values: &mut self.values,
            presence: &self.presence,
            active: self
                .active
                .as_mut()
                .map(|active| (active.words.as_mut_slice(), active.predicate)),
        }
    }

    /// The addresses of a column's rows and presence. The rows are only there to read where the
    /// presence says so, and no value is added while a rule holds the addresses. A row that the
    /// column has not made yet has no presence.
    pub(super) fn rule_addresses(
        &mut self,
    ) -> (std::ptr::NonNull<()>, std::ptr::NonNull<u64>, usize) {
        let values = std::ptr::NonNull::new(self.values.as_mut_ptr())
            .expect("Vec storage has a non-null address");
        let presence = std::ptr::NonNull::from(self.presence.as_slice()).cast();
        (values.cast(), presence, self.capacity)
    }

    pub(super) fn presence(&self) -> &[u64] {
        &self.presence
    }
}

impl<T: Send + Sync + 'static> StorageColumn for TypedStore<T> {
    fn present(&self, row: usize) -> bool {
        self.get(row).is_some()
    }

    fn presence(&self) -> &[u64] {
        &self.presence
    }

    fn is_empty(&self) -> bool {
        self.held == 0
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn active_presence(&self) -> Option<&[u64]> {
        Self::active_presence(self)
    }

    fn swap_rows(&mut self, first: usize, second: usize) {
        Self::swap_rows(self, first, second);
    }

    fn clear_slot(&mut self, slot: usize) {
        self.remove(slot);
    }

    fn clear_all(&mut self) {
        for value in &mut self.values {
            *value = None;
        }
        self.held = 0;
        self.revision += 1;
        self.members += 1;
        self.presence.fill(0);
        if let Some(active) = &mut self.active {
            active.words.fill(0);
        }
    }

    fn take_into_undo(&mut self, slot: u32, row: usize, undo: &mut dyn UndoColumn) {
        let prior = self.remove(row);
        undo.as_any_mut()
            .downcast_mut::<TypedUndo<T>>()
            .expect("registered undo column type")
            .push_structural(slot, prior);
    }
}

pub(super) trait PendingValue: Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn is_set(&self) -> bool;
    fn clear(&mut self);
    fn commit(&mut self, column: &mut dyn StorageColumn, slot: usize);
}

pub(super) struct Pending<T> {
    pub(super) value: Option<T>,
}

impl<T: Send + Sync + 'static> PendingValue for Pending<T> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn is_set(&self) -> bool {
        self.value.is_some()
    }

    fn clear(&mut self) {
        self.value = None;
    }

    fn commit(&mut self, column: &mut dyn StorageColumn, slot: usize) {
        if let Some(value) = self.value.take() {
            let typed = column
                .as_any_mut()
                .downcast_mut::<TypedStore<T>>()
                .expect("registered bundle column type");
            assert!(typed.insert(slot, value).is_none(), "vacant spawn slot");
        }
    }
}

pub(super) struct EntityBundle {
    values: Vec<Box<dyn PendingValue>>,
}

impl EntityBundle {
    pub(super) fn new(registry: &ComponentRegistry) -> Self {
        Self {
            values: registry
                .entries
                .iter()
                .map(|entry| (entry.pending)())
                .collect(),
        }
    }

    pub(super) fn clear(&mut self) {
        for value in &mut self.values {
            value.clear();
        }
    }

    pub(super) fn add<T: Send + Sync + 'static>(&mut self, index: usize, value: T) -> bool {
        let cell = self.values[index]
            .as_any_mut()
            .downcast_mut::<Pending<T>>()
            .expect("registered bundle value type");
        if cell.is_set() {
            return false;
        }
        cell.value = Some(value);
        true
    }

    pub(super) fn commit(&mut self, columns: &mut [Box<dyn StorageColumn>], slot: usize) {
        for (value, column) in self.values.iter_mut().zip(columns) {
            value.commit(column.as_mut(), slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{StorageColumn, TypedStore, TypedUndo, UndoColumn};

    #[test]
    fn predicate_index_tracks_presence_replacement_and_direct_mutation_across_words() {
        let mut store = TypedStore::new_indexed(130, |value: &u32| *value != 0);
        assert_eq!(store.active_presence(), Some(&[0, 0, 0][..]));
        assert_eq!(store.insert(0, 1), None);
        assert_eq!(store.insert(64, 0), None);
        assert_eq!(store.insert(129, 9), None);
        assert_eq!(store.presence(), &[1, 1, 2]);
        assert_eq!(store.active_presence(), Some(&[1, 0, 2][..]));
        assert_eq!(store.insert(0, 0), Some(1));
        assert_eq!(store.insert(64, 3), Some(0));
        assert_eq!(store.active_presence(), Some(&[0, 1, 2][..]));
        *store.values[0].as_mut().expect("present inactive value") = 5;
        store.refresh_active(0);
        *store.values[64].as_mut().expect("present active value") = 0;
        store.refresh_active(64);
        let erased: &dyn StorageColumn = &store;
        assert_eq!(erased.active_presence(), Some(&[1, 0, 2][..]));
        assert_eq!(store.remove(129), Some(9));
        assert_eq!(store.remove(129), None);
        assert_eq!(store.presence(), &[1, 1, 0]);
        assert_eq!(store.active_presence(), Some(&[1, 0, 0][..]));
        store.clear_all();
        store.refresh_active(0);
        assert_eq!(store.presence(), &[0, 0, 0]);
        assert_eq!(store.active_presence(), Some(&[0, 0, 0][..]));
    }

    #[test]
    fn row_swap_carries_values_presence_and_activity_together() {
        let mut store = TypedStore::new_indexed(65, |value: &u32| *value != 0);
        store.insert(0, 7);
        store.insert(64, 0);
        store.swap_rows(0, 64);
        assert_eq!(store.get(0), Some(&0));
        assert_eq!(store.get(64), Some(&7));
        assert_eq!(store.presence(), &[1, 1]);
        assert_eq!(store.active_presence(), Some(&[0, 1][..]));
        store.swap_rows(0, 1);
        assert_eq!(store.get(0), None);
        assert_eq!(store.get(1), Some(&0));
        assert_eq!(store.presence(), &[2, 1]);
        store.swap_rows(0, 0);
        assert_eq!(store.active_presence(), Some(&[0, 1][..]));
    }

    #[test]
    fn undo_removal_and_restore_maintain_the_predicate_index() {
        let mut store = TypedStore::new_indexed(65, |value: &u32| *value >= 10);
        store.insert(64, 12);
        let mut undo = TypedUndo::<u32>::new();
        store.take_into_undo(64, 64, &mut undo);
        assert_eq!(store.get(64), None);
        assert_eq!(store.active_presence(), Some(&[0, 0][..]));
        undo.restore_into(&mut store, &mut [0; 65], 0, 1, None);
        assert_eq!(store.get(64), Some(&12));
        assert_eq!(store.active_presence(), Some(&[0, 1][..]));
        undo.clear();
        undo.push_component(64, Some(2), 0);
        undo.restore_into(&mut store, &mut [0; 65], 0, 1, None);
        assert_eq!(store.get(64), Some(&2));
        assert_eq!(store.active_presence(), Some(&[0, 0][..]));
    }

    #[test]
    fn a_store_has_the_rows_that_its_values_need() {
        let mut store = TypedStore::<u32>::new(16_000);
        assert_eq!((store.values.len(), store.get(15_999)), (0, None));
        store.insert(3, 7);
        assert_eq!(store.values.len(), 64);
        store.insert(200, 8);
        assert_eq!(store.values.len(), 256);
        assert_eq!(store.rows_present().collect::<Vec<_>>(), [3, 200]);
        assert_eq!((store.held(), store.remove(200)), (2, Some(8)));
        assert_eq!((store.held(), store.get(3)), (1, Some(&7)));
        store.insert(15_999, 9);
        assert_eq!(store.values.len(), 16_000);
    }

    #[test]
    fn ordinary_store_has_no_index_and_an_index_never_selects_absent_values() {
        let mut ordinary = TypedStore::new(1);
        ordinary.insert(0, 3_u32);
        *ordinary.values[0].as_mut().expect("ordinary value") = 4;
        ordinary.refresh_active(0);
        assert_eq!(ordinary.get(0), Some(&4));
        assert_eq!(ordinary.active_presence(), None);
        ordinary.remove(0);
        ordinary.clear_all();
        assert_eq!(ordinary.active_presence(), None);
        let mut indexed = TypedStore::new_indexed(1, |_: &u32| true);
        indexed.refresh_active(0);
        assert_eq!(indexed.active_presence(), Some(&[0][..]));
        indexed.insert(0, 0);
        assert_eq!(indexed.active_presence(), Some(&[1][..]));
        indexed.clear_slot(0);
        assert_eq!(indexed.active_presence(), Some(&[0][..]));
    }
}
