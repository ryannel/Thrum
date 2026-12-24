//! A map from a tile or a polygon to a number, by open addressing.

use crate::PolyRef;

/// What a [`Table`] is keyed by.
pub(crate) trait Key: Copy + Eq {
    fn mix(self) -> u64;
}

fn blend(a: u64, b: u64) -> u64 {
    let mixed = (a ^ b).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed ^ (mixed >> 29)
}

impl Key for [i32; 2] {
    fn mix(self) -> u64 {
        let [x, z] = self.map(|axis| u64::from(axis.cast_unsigned()));
        blend(x | z << 32, 0)
    }
}

impl Key for PolyRef {
    fn mix(self) -> u64 {
        blend(self.tile.mix(), u64::from(self.poly) + 1)
    }
}

/// Numbers by key. Nothing walks it, so the order its slots have shows in no answer.
#[derive(Clone, Debug)]
pub(crate) struct Table<K> {
    slots: Vec<Option<(K, u32)>>,
    count: usize,
}

impl<K> Default for Table<K> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            count: 0,
        }
    }
}

impl<K: Key> Table<K> {
    /// The slot that holds the key, or the free one where it would go.
    fn slot(&self, key: K) -> usize {
        let mask = self.slots.len() - 1;
        let mut at = usize::try_from(key.mix() & 0xffff_ffff).unwrap_or(0) & mask;
        while self.slots[at].is_some_and(|(held, _)| held != key) {
            at = (at + 1) & mask;
        }
        at
    }

    pub(crate) fn get(&self, key: K) -> Option<usize> {
        if self.slots.is_empty() {
            return None;
        }
        self.slots[self.slot(key)].map(|(_, value)| value as usize)
    }

    /// Hold a number under a key, in place of the one it had.
    pub(crate) fn put(&mut self, key: K, value: usize) {
        if 2 * (self.count + 1) > self.slots.len() {
            let room = (4 * (self.count + 1)).next_power_of_two().max(16);
            let held = std::mem::replace(&mut self.slots, vec![None; room]);
            for entry in held.into_iter().flatten() {
                let at = self.slot(entry.0);
                self.slots[at] = Some(entry);
            }
        }
        let at = self.slot(key);
        self.count += usize::from(self.slots[at].is_none());
        self.slots[at] = Some((key, u32::try_from(value).unwrap_or(u32::MAX)));
    }
}
