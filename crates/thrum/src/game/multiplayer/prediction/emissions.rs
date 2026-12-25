use std::{
    any::TypeId,
    collections::{HashSet, VecDeque},
    sync::Arc,
};

use super::told::Told;
use crate::{
    Entity, Player,
    frame::events::{Answer, at_the_end, moment_of, moments},
    runtime::EventBuffers,
};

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

/// What one tick of a world played ahead has for the screen to hear of.
pub(crate) struct Happened {
    pub(crate) tick: u64,
    /// The match itself says so.
    pub(crate) confirmed: bool,
    pub(crate) events: EventBuffers,
    /// The events that answer a press, which the screen reads at once.
    pub(crate) answered: Vec<Answer>,
    /// How many of each type, at the head of its buffer, are not for this scene's screen.
    pub(crate) skip: Vec<(TypeId, usize)>,
    /// What went to another place at once.
    pub(crate) cuts: Vec<Entity>,
}

impl Happened {
    pub(crate) fn is_for(&self, kind: TypeId, index: usize) -> bool {
        !(self.skip.iter()).any(|&(skipped, count)| skipped == kind && index < count)
    }
}

pub(super) struct Batch {
    pub(super) tick: u64,
    pub(super) events: EventBuffers,
    pub(super) ranges: Vec<Range>,
    /// The events that answer a press, which the screen reads at once.
    pub(super) answers: Vec<Answer>,
}

/// The most batches kept for a screen that draws nothing.
const UNDRAWN: usize = 64;

#[derive(Default)]
pub(crate) struct ScreenEmissions {
    shown: HashSet<Emission>,
    /// What this machine ran ahead, until its picture reaches it.
    ahead: VecDeque<(u64, EventBuffers)>,
    queue: VecDeque<(u64, EventBuffers)>,
    serial: u64,
    /// The screen of a guest, which hears of some events before the match has borne them out.
    pub(crate) early: bool,
    /// What this screen heard of ticks that a world played ahead may still take back.
    pub(crate) told: Told,
    /// The ticks played again so far, which are told once the world is back where it was.
    pub(crate) again: Vec<Happened>,
    /// How far the picture has come in a world played ahead.
    reached: u64,
    /// What the match has borne out, for the functions that wait for its word.
    certain: VecDeque<(u64, EventBuffers)>,
    certain_serial: u64,
}

impl ScreenEmissions {
    pub(super) fn predict(&mut self, batches: &VecDeque<Arc<Batch>>, confirmed: u64) {
        for batch in batches.iter().filter(|batch| batch.tick > confirmed) {
            for moment in moments(batch.tick) {
                let next = batch.events.select(|kind, index| {
                    moment_of(batch.tick, &batch.answers, kind, index) == moment
                        && batch
                            .ranges
                            .iter()
                            .find(|entry| {
                                entry.kind == kind && (entry.start..entry.end).contains(&index)
                            })
                            .is_some_and(|entry| self.shown.insert(entry.key(batch.tick, index)))
                });
                self.deliver(moment, next);
            }
        }
    }

    /// Let the frame functions hear of these in the first picture that reaches this moment.
    pub(crate) fn deliver(&mut self, moment: u64, news: EventBuffers) {
        if news.lengths().any(|(_, count)| count != 0) {
            self.ahead.push_back((moment, news));
        }
    }

    /// The world is played ahead from the end of this tick on.
    pub(crate) const fn play_ahead(&mut self, tick: u64) {
        self.early = true;
        self.reached = at_the_end(tick);
    }

    /// Every tick after this one is about to be played again, and what no picture has reached of them is told anew.
    pub(crate) fn play_again(&mut self, after: u64) {
        self.told.play_again(after, self.reached);
        self.ahead
            .retain(|(moment, _)| *moment <= at_the_end(after));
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

    /// Whether the match bore something out that a function may not have read yet.
    pub(crate) fn has_certain(&self) -> bool {
        self.early && !self.certain.is_empty()
    }

    /// The picture shows what this machine ran ahead this far. What happened by then is there to read, and
    /// this answers whether that is anything new.
    pub(crate) fn reach(&mut self, moment: u64) -> bool {
        let before = self.serial;
        self.reached = self.reached.max(moment);
        let mut index = 0;
        while let Some((at, _)) = self.ahead.get(index) {
            if *at > moment {
                index += 1;
                continue;
            }
            let (_, events) = self.ahead.remove(index).expect("an event in the list");
            self.serial += 1;
            self.queue.push_back((self.serial, events));
            if self.queue.len() > UNDRAWN {
                self.queue.pop_front();
            }
        }
        self.serial != before
    }

    pub(crate) fn append_certain<E: crate::Event>(&self, after: &mut u64, output: &mut Vec<E>) {
        for (_, events) in self.certain.iter().filter(|(serial, _)| *serial > *after) {
            output.extend_from_slice(events.read::<E>());
        }
        *after = self.certain_serial;
    }

    /// Whether this machine has not run an event of a tick ahead, so that the match is first to tell
    /// of it.
    pub(crate) fn is_news(&self, tick: u64, ranges: &[Range], kind: TypeId, index: usize) -> bool {
        !ranges.iter().any(|entry| {
            entry.kind == kind
                && (entry.start..entry.end).contains(&index)
                && self.shown.contains(&entry.key(tick, index))
        })
    }

    /// The match has told of this tick, so nothing before it is run ahead again.
    pub(crate) fn confirm(&mut self, tick: u64) {
        self.shown.retain(|entry| entry.tick > tick);
    }

    pub(crate) fn append<E: crate::Event>(&self, after: &mut u64, output: &mut Vec<E>) {
        for (_, events) in self.queue.iter().filter(|(serial, _)| *serial > *after) {
            output.extend_from_slice(events.read::<E>());
        }
        *after = self.serial;
    }

    pub(crate) fn reset(&mut self) {
        self.shown.clear();
        self.ahead.clear();
        self.queue.clear();
        self.told.forget();
        self.again.clear();
        self.certain.clear();
        // Keep the presentation cursor monotone across baseline repair.
    }
}
