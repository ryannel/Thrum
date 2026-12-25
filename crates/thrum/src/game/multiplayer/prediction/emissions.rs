use std::{
    any::TypeId,
    collections::{HashSet, VecDeque},
    sync::Arc,
};

use super::told::Told;
use crate::{Player, runtime::EventBuffers};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Emission {
    tick: u64,
    player: Player,
    invocation: usize,
    kind: TypeId,
    ordinal: usize,
}

pub(crate) struct Range {
    player: Player,
    invocation: usize,
    kind: TypeId,
    start: usize,
    end: usize,
}

impl Range {
    pub(crate) fn record(
        ranges: &mut Vec<Self>,
        player: Player,
        invocation: usize,
        before: &[(TypeId, usize)],
        events: &EventBuffers,
    ) {
        for (kind, end) in events.lengths() {
            let start = before
                .iter()
                .find(|(key, _)| *key == kind)
                .map_or(0, |(_, len)| *len);
            if start < end {
                ranges.push(Self {
                    player,
                    invocation,
                    kind,
                    start,
                    end,
                });
            }
        }
    }

    fn key(&self, tick: u64, index: usize) -> Emission {
        Emission {
            tick,
            player: self.player,
            invocation: self.invocation,
            kind: self.kind,
            ordinal: index - self.start,
        }
    }
}

pub(super) struct Batch {
    pub(super) tick: u64,
    pub(super) events: EventBuffers,
    pub(super) ranges: Vec<Range>,
}

/// The most batches kept for a screen that draws nothing.
const UNDRAWN: usize = 64;

#[derive(Default)]
pub(crate) struct ScreenEmissions {
    shown: HashSet<Emission>,
    queue: VecDeque<(u64, EventBuffers)>,
    serial: u64,
    /// The screen of a guest, which hears of some events before the match has borne them out.
    pub(crate) early: bool,
    /// What this screen heard of ticks that a world played ahead may still take back.
    pub(crate) told: Told,
    /// What the match has borne out, for the functions that wait for its word.
    certain: VecDeque<(u64, EventBuffers)>,
    certain_serial: u64,
}

impl ScreenEmissions {
    pub(super) fn predict(&mut self, batches: &VecDeque<Arc<Batch>>, confirmed: u64) {
        for batch in batches.iter().filter(|batch| batch.tick > confirmed) {
            let next = batch.events.select(|kind, index| {
                batch
                    .ranges
                    .iter()
                    .find(|entry| entry.kind == kind && (entry.start..entry.end).contains(&index))
                    .is_some_and(|entry| self.shown.insert(entry.key(batch.tick, index)))
            });
            self.deliver(next);
        }
    }

    /// Let the frame functions hear of these at their next picture.
    pub(crate) fn deliver(&mut self, news: EventBuffers) {
        if news.lengths().any(|(_, count)| count != 0) {
            self.serial += 1;
            self.queue.push_back((self.serial, news));
            if self.queue.len() > UNDRAWN {
                self.queue.pop_front();
            }
        }
    }

    /// The match has borne out all of these.
    pub(crate) fn certain(&mut self, events: &EventBuffers, skip: impl Fn(TypeId) -> usize) {
        if events.lengths().any(|(kind, count)| count > skip(kind)) {
            self.certain_serial += 1;
            let events = events.select(|kind, index| index >= skip(kind));
            self.certain.push_back((self.certain_serial, events));
            if self.certain.len() > UNDRAWN {
                self.certain.pop_front();
            }
        }
    }

    pub(crate) fn append_certain<E: crate::Event>(&self, after: &mut u64, output: &mut Vec<E>) {
        for (_, events) in self.certain.iter().filter(|(serial, _)| *serial > *after) {
            output.extend_from_slice(events.read::<E>());
        }
        *after = self.certain_serial;
    }

    pub(crate) fn confirmed(
        &mut self,
        tick: u64,
        events: &EventBuffers,
        ranges: &[Range],
        skip: impl Fn(TypeId) -> usize,
    ) -> EventBuffers {
        let delivered = events.select(|kind, index| {
            index >= skip(kind)
                && !ranges.iter().any(|entry| {
                    entry.kind == kind
                        && (entry.start..entry.end).contains(&index)
                        && self.shown.contains(&entry.key(tick, index))
                })
        });
        self.shown.retain(|entry| entry.tick > tick);
        delivered
    }

    pub(crate) fn append<E: crate::Event>(&self, after: &mut u64, output: &mut Vec<E>) {
        for (_, events) in self.queue.iter().filter(|(serial, _)| *serial > *after) {
            output.extend_from_slice(events.read::<E>());
        }
        *after = self.serial;
    }

    pub(crate) fn reset(&mut self) {
        self.shown.clear();
        self.queue.clear();
        self.told.forget();
        self.certain.clear();
        // Keep the presentation cursor monotone across baseline repair.
    }
}
