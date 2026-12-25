//! The rows written in place since the last rule's edits became visible.

use crate::sim::registered_world::{RegisteredWorld, TentativeDirty};

/// One component's written slots, a bit each, and which words of those bits are not zero, so
/// that a tick that writes a few rows reads a few words.
struct Written {
    words: Vec<u64>,
    touched: Vec<u64>,
    any: bool,
}

pub(super) struct DirectDirty(Vec<Written>);

/// The numbers of the bits set, from the lowest up, which are cleared.
fn take_bits(words: &mut [u64], mut visit: impl FnMut(usize)) {
    for (index, word) in words.iter_mut().enumerate() {
        let mut bits = std::mem::take(word);
        while bits != 0 {
            visit(index * 64 + bits.trailing_zeros() as usize);
            bits &= bits - 1;
        }
    }
}

impl DirectDirty {
    pub(super) fn new(components: usize, capacity: usize) -> Self {
        let words = capacity.div_ceil(64);
        Self(
            (0..components)
                .map(|_| Written {
                    words: vec![0; words],
                    touched: vec![0; words.div_ceil(64)],
                    any: false,
                })
                .collect(),
        )
    }

    pub(super) fn clear(&mut self) {
        for written in self.0.iter_mut().filter(|written| written.any) {
            let words = &mut written.words;
            take_bits(&mut written.touched, |word| words[word] = 0);
            written.any = false;
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.0.iter().any(|written| written.any)
    }

    pub(super) fn mark_and_clear(&mut self, world: &mut RegisteredWorld, tick: u64) {
        for (component, written) in self.0.iter_mut().enumerate() {
            if !std::mem::take(&mut written.any) {
                continue;
            }
            let words = &mut written.words;
            take_bits(&mut written.touched, |word| {
                take_bits(&mut words[word..=word], |bit| {
                    let slot = u32::try_from(word * 64 + bit).expect("validated slot index");
                    world.mark_changed(component, world.handle_at(slot), tick);
                });
            });
        }
    }
}

impl TentativeDirty for DirectDirty {
    fn is_marked(&self, component: usize, slot: u32) -> bool {
        self.0[component].words[slot as usize / 64] & (1_u64 << (slot % 64)) != 0
    }

    fn mark_first(&mut self, component: usize, slot: u32) -> bool {
        let written = &mut self.0[component];
        let index = slot as usize / 64;
        let word = &mut written.words[index];
        let bit = 1_u64 << (slot % 64);
        if *word & bit != 0 {
            return false;
        }
        *word |= bit;
        written.touched[index / 64] |= 1 << (index % 64);
        written.any = true;
        true
    }
}
