//! What the ticks told the screen, and which of it a picture has reached.
//!
//! A tick's events belong to its end: a hammer that lands in a tick is still falling in the pictures on
//! the way there. So a picture reads them once it shows the end of their tick. Only what a rule sends in
//! answer to a press is read at once, because a hand hears a late answer.

use std::collections::{HashMap, VecDeque};

use super::FrameEvents;
use crate::{Event, runtime::EventBuffers};

/// When a tick's answers to a press are read: in its first picture.
pub(crate) const fn at_once(tick: u64) -> u64 {
    tick.saturating_mul(2)
}

/// When the rest of a tick's events are read: in the first picture that shows the tick's end.
pub(crate) const fn at_the_end(tick: u64) -> u64 {
    at_once(tick).saturating_add(1)
}

pub(super) type EventCounts = HashMap<std::any::TypeId, u64>;

/// The last moment a picture has reached that shows a tick and is this much of it `behind` its end.
/// One within a fiftieth of a tick shows the end: the next one is most of a picture late.
pub(crate) fn reached(tick: u64, behind: f64) -> u64 {
    if behind < 0.02 {
        at_the_end(tick)
    } else {
        at_once(tick)
    }
}

/// Some of the events of one tick, in a type and between two places in its buffer.
pub(crate) type Answer = (std::any::TypeId, std::ops::Range<usize>);

/// When the screen reads this event of a tick.
pub(crate) fn moment_of(
    tick: u64,
    answers: &[Answer],
    kind: std::any::TypeId,
    index: usize,
) -> u64 {
    let answers = answers
        .iter()
        .any(|(answer, within)| *answer == kind && within.contains(&index));
    if answers {
        at_once(tick)
    } else {
        at_the_end(tick)
    }
}

/// Both moments of a tick.
#[cfg(feature = "multiplayer")]
pub(crate) const fn moments(tick: u64) -> [u64; 2] {
    [at_once(tick), at_the_end(tick)]
}

/// Which of a tick's events the ring keeps.
#[derive(Clone, Copy)]
pub(crate) enum Keep<'a> {
    /// All but this many at the head of each type's buffer.
    After(&'a dyn Fn(std::any::TypeId) -> usize),
    /// Those that this says yes to, by type and place.
    #[cfg(feature = "multiplayer")]
    News(&'a dyn Fn(std::any::TypeId, usize) -> bool),
}

#[derive(Default)]
pub(crate) struct EventRing {
    /// In the order a screen reads them. A tick always has its end here.
    moments: VecDeque<EventMoment>,
    /// How many of the moments are ends of ticks.
    ticks: usize,
    overwritten_through: Option<u64>,
    overwritten: EventCounts,
}

/// What one tick told the screen at one time.
#[derive(Default)]
struct EventMoment {
    moment: u64,
    events: EventBuffers,
    /// Where each entity that went in the tick last stood, for as long as an event can name it.
    departed: Vec<(crate::Entity, crate::Transform3d)>,
}

impl EventRing {
    /// Where an entity that is gone last stood in the world.
    pub(crate) fn departed(&self, entity: crate::Entity) -> Option<crate::Transform3d> {
        let moments = self.moments.iter().rev();
        moments
            .flat_map(|recorded| &recorded.departed)
            .find_map(|&(gone, at)| (gone == entity).then_some(at))
    }

    /// How many events of each type there were to the end of this tick.
    pub(crate) fn counts_through(&self, tick: Option<u64>) -> std::sync::Arc<EventCounts> {
        let mut counts = self.overwritten.clone();
        for recorded in self
            .moments
            .iter()
            .take_while(|recorded| tick.is_some_and(|tick| recorded.moment <= at_the_end(tick)))
        {
            recorded.count_into(&mut counts);
        }
        std::sync::Arc::new(counts)
    }

    /// Whether there is an event after one moment and as far as another.
    pub(super) fn tells_between(&self, after: Option<u64>, through: u64) -> bool {
        self.moments.iter().any(|recorded| {
            after.is_none_or(|after| recorded.moment > after)
                && recorded.moment <= through
                && recorded.events.lengths().any(|(_, count)| count != 0)
        })
    }

    /// The events after one moment and as far as another: their type, its name and how many.
    #[cfg(feature = "sound")]
    fn sent(
        &self,
        after: Option<u64>,
        through: u64,
    ) -> impl Iterator<Item = (std::any::TypeId, &'static str, usize)> + '_ {
        self.moments
            .iter()
            .filter(move |own| after.is_none_or(|after| own.moment > after))
            .take_while(move |own| own.moment <= through)
            .flat_map(|own| own.events.named())
            .filter(|&(_, _, count)| count != 0)
    }

    /// Keep a tick's events, of which the `answers` are read in the tick's first picture.
    pub(crate) fn push(
        &mut self,
        tick: u64,
        capacity: usize,
        events: &EventBuffers,
        answers: &[Answer],
        departed: &[(crate::Entity, crate::Transform3d)],
        keep: Keep<'_>,
    ) {
        while self
            .moments
            .back()
            .is_some_and(|latest| latest.moment >= at_once(tick))
        {
            let again = self.moments.pop_back().expect("the tick's own moment");
            self.ticks -= usize::from(again.is_end());
        }
        let mut reusable = EventMoment::default();
        while self.ticks >= capacity {
            let oldest = self.moments.pop_front().expect("full event ring");
            self.overwritten_through = Some(oldest.moment);
            oldest.count_into(&mut self.overwritten);
            self.ticks -= usize::from(oldest.is_end());
            reusable = oldest;
        }
        let kept = |kind, index| match keep {
            Keep::After(skip) => index >= skip(kind),
            #[cfg(feature = "multiplayer")]
            Keep::News(news) => news(kind, index),
        };
        reusable.moment = at_the_end(tick);
        departed.clone_into(&mut reusable.departed);
        if answers.is_empty() {
            match keep {
                Keep::After(skip) => reusable.events.copy_events(events, skip),
                #[cfg(feature = "multiplayer")]
                Keep::News(_) => reusable.events = events.select(kept),
            }
        } else {
            let answers = |kind, index| moment_of(tick, answers, kind, index) == at_once(tick);
            self.moments.push_back(EventMoment {
                moment: at_once(tick),
                events: events.select(|kind, index| kept(kind, index) && answers(kind, index)),
                // An answer can name what went in the tick too.
                departed: departed.to_vec(),
            });
            reusable.events =
                events.select(|kind, index| kept(kind, index) && !answers(kind, index));
        }
        self.ticks += 1;
        self.moments.push_back(reusable);
    }

    /// Note where what went in a tick last stood. The tick may have been played before.
    #[cfg(feature = "multiplayer")]
    pub(crate) fn note_departed(
        &mut self,
        tick: u64,
        capacity: usize,
        departed: &[(crate::Entity, crate::Transform3d)],
    ) {
        let end = at_the_end(tick);
        let place = self.moments.partition_point(|known| known.moment < end);
        if let Some(known) = self.moments.get_mut(place)
            && known.moment == end
        {
            departed.clone_into(&mut known.departed);
        } else if !departed.is_empty() && place == self.moments.len() {
            let none = EventBuffers::default();
            self.push(tick, capacity, &none, &[], departed, Keep::After(&|_| 0));
        } else if !departed.is_empty() {
            let went = EventMoment {
                moment: end,
                events: EventBuffers::default(),
                departed: departed.to_vec(),
            };
            self.moments.insert(place, went);
            self.ticks += 1;
        }
    }

    pub(super) fn read<E: Event>(
        &self,
        after: Option<u64>,
        through: u64,
        scratch: &mut FrameEvents<E>,
    ) -> u32 {
        scratch.events.clear();
        if scratch.moment == after && after == Some(through) {
            return 0;
        }
        let first = after.map_or(0, |moment| moment.saturating_add(1));
        let mutable_cursor = scratch.moment != after;
        let mut previous = if mutable_cursor {
            self.overwritten
                .get(&std::any::TypeId::of::<E>())
                .copied()
                .unwrap_or(0)
        } else {
            scratch.read
        };
        let mut through_count = self
            .overwritten
            .get(&std::any::TypeId::of::<E>())
            .copied()
            .unwrap_or(0);
        for EventMoment { moment, events, .. } in self
            .moments
            .iter()
            .take_while(|recorded| recorded.moment <= through)
        {
            let values = events.read::<E>();
            through_count = through_count.saturating_add(values.len() as u64);
            if *moment >= first {
                scratch.events.extend_from_slice(values);
            } else if mutable_cursor {
                previous = through_count;
            }
        }
        scratch.moment = Some(through);
        scratch.read = through_count;
        let missed = through_count
            .saturating_sub(previous)
            .saturating_sub(scratch.events.len() as u64);
        u32::try_from(missed).unwrap_or(u32::MAX)
    }

    // Returns whether the rewind predates the cumulative counts we can restore.
    pub(crate) fn truncate(&mut self, tick: u64) -> bool {
        self.moments
            .retain(|recorded| recorded.moment <= at_the_end(tick));
        self.ticks = self.moments.iter().filter(|kept| kept.is_end()).count();
        if self
            .overwritten_through
            .is_some_and(|last| at_the_end(tick) < last)
        {
            self.overwritten_through = None;
            self.overwritten.clear();
            return true;
        }
        false
    }
}

/// Which of a game's events a frame function played a sound for, while somebody listens to it.
#[cfg(feature = "sound")]
#[derive(Default)]
pub(crate) struct Sounded {
    /// The last moment that is counted.
    through: Option<u64>,
    of: HashMap<std::any::TypeId, Sent>,
}

#[cfg(feature = "sound")]
struct Sent {
    name: &'static str,
    times: u32,
    /// A frame function that read some played a sound.
    played: bool,
}

#[cfg(feature = "sound")]
impl Sounded {
    /// Count what the game sent up to the moment of a picture.
    pub(super) fn count(&mut self, events: &EventRing, reached: u64) {
        for (kind, name, count) in events.sent(self.through, reached) {
            // What the engine sends of its own accord is no cue that a game forgot.
            if name.starts_with("thrum::") {
                continue;
            }
            let sent = self.of.entry(kind).or_insert(Sent {
                name,
                times: 0,
                played: false,
            });
            let count = u32::try_from(count).unwrap_or(u32::MAX);
            sent.times = sent.times.saturating_add(count);
        }
        self.through = self.through.max(Some(reached));
    }

    /// A frame function played a sound in a picture in which it read these.
    pub(super) fn played(
        &mut self,
        callback: &super::FrameCallback,
        events: &EventRing,
        through: u64,
    ) {
        for (kind, ..) in events.sent(callback.cursor.last, through) {
            let reads = |need: &super::Need| need.kind == super::NeedKind::Event && need.id == kind;
            if let Some(sent) = self.of.get_mut(&kind)
                && callback.needs.iter().any(reads)
            {
                sent.played = true;
            }
        }
    }

    /// The events that nothing was played for, and how often each was sent.
    pub(crate) fn unsounded(&self) -> Vec<(String, u32)> {
        let silent = self.of.values().filter(|sent| !sent.played);
        let mut told: Vec<_> = silent
            .map(|sent| {
                let bare = sent.name.split('<').next().unwrap_or(sent.name);
                let bare = bare.rsplit("::").next().unwrap_or(bare);
                (bare.to_owned(), sent.times)
            })
            .collect();
        told.sort_unstable();
        told
    }
}

impl EventMoment {
    const fn is_end(&self) -> bool {
        self.moment % 2 == 1
    }

    fn count_into(&self, counts: &mut EventCounts) {
        for (kind, count) in self.events.lengths().filter(|(_, count)| *count != 0) {
            let total = counts.entry(kind).or_default();
            *total = total.saturating_add(count as u64);
        }
    }
}
