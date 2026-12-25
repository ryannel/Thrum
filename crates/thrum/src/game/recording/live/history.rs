//! What a live game remembers of its own play: one stretch after another, each from an image of the
//! world. Any tick of a stretch is found again by playing the inputs from its image.
//!
//! An image costs a moment of one tick, so a game whose world is dear to copy takes one seldom.
use std::{borrow::Cow, collections::VecDeque, time::Duration};

use super::{FORMAT, RecordedRun, Recording, Result, TestGame, invalid_tick, unavailable};
use crate::{
    dev::Instant,
    game::{
        reload::{ReloadHandoff, ReloadImage},
        restart::Restart,
    },
};

/// The most ticks of one stretch.
const LONGEST: usize = 4096;
/// The time between two images of a world that is quick to copy, in seconds.
const OFTEN: usize = 10;
/// An image takes at most one part in this many of a play: one that holds its tick up for 4 ms is
/// taken every ten seconds, and one of 16 ms every forty.
const SHARE: f64 = 2500.0;
/// What is remembered in all: at 60 ticks a second, five minutes.
const MOST_TICKS: usize = 18_000;
const MOST_IMAGE_BYTES: usize = 128 * 1024 * 1024;
/// What the screen of one stretch may have noted.
pub(super) const MOST_OBSERVATIONS: usize = 65_536;
/// How far back a query about the screen begins to replay.
const SCREEN_TICKS: usize = 2 * LONGEST;

/// The world a stretch begins with, beside what its recording says of it.
#[derive(Clone, Default)]
pub(super) struct Root {
    /// The world, for a recording that begins at the entry of a scene and so holds none.
    pub(super) image: Option<ReloadImage>,
    pub(super) restart: Option<Restart>,
    /// The clock of the screen.
    pub(super) seconds: f64,
}

pub(super) struct Stretch {
    pub(super) run: Recording,
    pub(super) root: Root,
}

/// A stretch as it is read, whether it is over or under way.
#[derive(Clone, Copy)]
pub(super) struct Played<'a> {
    pub(super) run: &'a RecordedRun,
    pub(super) root: &'a Root,
}

impl Played<'_> {
    pub(super) fn last(self) -> u64 {
        last(self.run)
    }

    /// The world this stretch begins with, for a game that is to go on from it.
    pub(super) fn handoff(self) -> Option<ReloadHandoff> {
        let image = self.run.image.as_ref().or(self.root.image.as_ref())?;
        let restart = self.root.restart.clone();
        Some(ReloadHandoff::at(image.clone(), restart, self.root.seconds))
    }
}

pub(super) fn last(run: &RecordedRun) -> u64 {
    let entry = run.ticks.last();
    entry.map_or(run.initial_tick(), |entry| entry.tick)
}

/// What is remembered before the recording under way, and after it.
#[derive(Default)]
pub(super) struct History {
    pub(super) earlier: VecDeque<Stretch>,
    /// Where the recording under way begins.
    root: Root,
    /// Everything from the tick that this game was sent back to, until it is played differently.
    ahead: Vec<Stretch>,
    /// The ticks after which the next image is taken.
    length: usize,
    /// What the screen noted in the stretch under way.
    pub(super) observations: usize,
}

impl History {
    fn trim(&mut self) {
        let over = |history: &Self| {
            let ticks: usize = history
                .earlier
                .iter()
                .map(|part| part.run.0.ticks.len())
                .sum();
            let images = history
                .earlier
                .iter()
                .filter_map(|part| part.run.0.image.as_ref());
            let bytes: usize = images.map(|image| image.bytes.len()).sum();
            ticks > MOST_TICKS || bytes > MOST_IMAGE_BYTES
        };
        while self.earlier.len() > 1 && over(self) {
            self.earlier.pop_front();
        }
    }
}

impl TestGame {
    /// Begin to remember, from the recording that just began.
    pub(super) fn begin_history(&mut self) -> History {
        let begun = Instant::now();
        let at_entry = self
            .recording
            .as_ref()
            .is_some_and(|run| run.0.image.is_none());
        let root = Root {
            image: at_entry
                .then(|| self.world_image("recording").ok())
                .flatten(),
            restart: Restart::record_struct(self),
            seconds: self.screen.seconds_f64,
        };
        History {
            root,
            length: self.next_length(begun.elapsed()),
            ..History::default()
        }
    }

    fn next_length(&self, image: Duration) -> usize {
        stretch_length(image, self.authority.program.rate())
    }

    /// Everything that is remembered, in order: what was played before, and what is under way or,
    /// in a game that was sent back, what was played from there.
    pub(super) fn stretches(&self) -> impl DoubleEndedIterator<Item = Played<'_>> {
        let history = self.trace_live.as_ref().map(|live| &live.history);
        let ahead = history.map_or(&[][..], |history| &history.ahead);
        let from = ahead.first().map(|stretch| stretch.run.0.initial_tick());
        let earlier = history.into_iter().flat_map(|history| &history.earlier);
        let under_way = history.zip(self.recording.as_ref());
        earlier
            .filter(move |part| from.is_none_or(|from| part.run.0.initial_tick() < from))
            .chain(ahead)
            .map(|part| Played {
                run: &part.run.0,
                root: &part.root,
            })
            .chain(
                under_way
                    .filter(move |_| from.is_none())
                    .map(|(history, run)| Played {
                        run: &run.0,
                        root: &history.root,
                    }),
            )
    }

    /// The first tick that can be asked about, and the last.
    pub(in crate::game) fn retained_range(&self) -> Option<(u64, u64)> {
        self.trace_live.as_ref()?;
        let mut entries = self.stretches().flat_map(|part| &part.run.ticks);
        let first = entries.next()?.tick;
        Some((first, entries.next_back().map_or(first, |last| last.tick)))
    }

    /// The remembered run that made `tick`, from the nearest image, or from further back when the
    /// screen had noted something by then. An image has no screen.
    pub(super) fn retained_run(&self, tick: u64) -> Result<Cow<'_, RecordedRun>> {
        self.trace_live.as_ref().ok_or_else(unavailable)?;
        let parts: Vec<_> = self.stretches().collect();
        let holds = |part: &Played<'_>| {
            let first = part.run.ticks.first();
            first.is_some_and(|entry| entry.tick <= tick) && part.last() >= tick
        };
        let at = parts
            .iter()
            .position(holds)
            .ok_or_else(|| invalid_tick(tick))?;
        let mut from = at;
        let mut ticks = parts[at].run.ticks.len();
        for before in (0..at).rev() {
            ticks += parts[before].run.ticks.len();
            if ticks > SCREEN_TICKS || parts[before].last() != parts[before + 1].run.initial_tick()
            {
                break;
            }
            if parts[before]
                .run
                .ticks
                .iter()
                .any(|entry| !entry.screen_events.is_empty())
            {
                from = before;
            }
        }
        Ok(joined(&parts[from..=at]))
    }

    /// The remembered run that holds the world at `from` and every commit after it through `tick`.
    /// `from` may be the root of a stretch that has no commit yet, as just after a code reload.
    pub(super) fn retained_span(&self, from: u64, tick: u64) -> Result<Cow<'_, RecordedRun>> {
        self.trace_live.as_ref().ok_or_else(unavailable)?;
        if from > tick {
            return Err(invalid_tick(from));
        }
        let parts: Vec<_> = self.stretches().collect();
        let first = parts
            .iter()
            .rposition(|part| part.run.initial_tick() <= from);
        let first = first.filter(|&at| parts[at].last() >= from);
        let first = first.ok_or_else(|| invalid_tick(from))?;
        let mut end = first;
        while parts[end].last() < tick {
            let next = parts.get(end + 1);
            next.filter(|next| next.run.initial_tick() == parts[end].last())
                .ok_or_else(|| invalid_tick(tick))?;
            end += 1;
        }
        Ok(joined(&parts[first..=end]))
    }

    /// The stretch whose image is the last at or before `tick`.
    pub(super) fn stretch_of(&self, tick: u64) -> Result<Played<'_>> {
        self.trace_live.as_ref().ok_or_else(unavailable)?;
        let part = self
            .stretches()
            .rfind(|part| part.run.initial_tick() <= tick);
        part.filter(|part| part.last() >= tick)
            .ok_or_else(|| invalid_tick(tick))
    }

    /// The stretch to keep a moment from: the last whose image is at or before `from`, or the
    /// earliest that leads up to `tick` without a gap.
    pub(super) fn stretch_before(&self, from: u64, tick: u64) -> Result<Played<'_>> {
        let mut found = self.stretch_of(tick)?;
        let parts = self.stretches().rev();
        for part in parts.skip_while(|part| part.run.initial_tick() >= found.run.initial_tick()) {
            if found.run.initial_tick() <= from || part.last() != found.run.initial_tick() {
                break;
            }
            found = part;
        }
        Ok(found)
    }

    /// Follow a commit: forget what was played after a tick that has now been played differently,
    /// and begin another stretch once this one is long.
    pub(in crate::game) fn rotate_history(&mut self, observations: usize) {
        let tick = self.runtime.tick();
        let strayed = self.strayed_from_recording();
        let Some(live) = &mut self.trace_live else {
            return;
        };
        let history = &mut live.history;
        history.observations += observations;
        if strayed
            || history
                .ahead
                .last()
                .is_some_and(|part| tick > last(&part.run.0))
        {
            history.ahead.clear();
        }
        let ticks = self.recording.as_ref().map_or(0, |run| run.0.ticks.len());
        if ticks == 0 || history.observations < MOST_OBSERVATIONS && ticks < history.length {
            return;
        }
        // Keep the just-completed stretch queryable, including the boundary
        // tick. A failed image must never turn a successful game tick into an error.
        let moved = self.moved_settings().ok();
        let begun = Instant::now();
        let image = self.world_image("recording").ok();
        let length = self.next_length(begun.elapsed());
        let root = Root {
            image: None,
            restart: Restart::record_struct(self),
            seconds: self.screen.seconds_f64,
        };
        let live = self.trace_live.as_mut().expect("retaining");
        if image.is_none() && ticks < LONGEST && live.history.observations < MOST_OBSERVATIONS {
            live.history.length = LONGEST;
            return;
        }
        let next = image.map(|image| {
            Recording(RecordedRun {
                format: FORMAT,
                rules: self.rules_digest.expect("recording has rules").into(),
                start: None,
                image: Some(image),
                ended_at_reload: false,
                actions: self.authority.program.input.frame_layout(),
                restart: root.restart.clone(),
                moved,
                initial_digest: self.digest(),
                tool_hold: self.screen.tool_hold,
                ticks: Vec::new(),
                cut_off: false,
                sent: None,
            })
        });
        let live = self.trace_live.as_mut().expect("retaining");
        let root = std::mem::replace(&mut live.history.root, root);
        if let Some(run) = std::mem::replace(&mut self.recording, next) {
            live.history.earlier.push_back(Stretch { run, root });
        }
        live.history.trim();
        live.history.length = length;
        live.history.observations = 0;
        // Never rewind into a gap: a flood of screen events can push out what the mark needs.
        let first = live
            .history
            .earlier
            .front()
            .map(|part| part.run.0.initial_tick());
        live.mark
            .take_if(|mark| first.is_some_and(|first| first > mark.tick));
        // A stream still needs the ordinary capture path even if the image
        // was too large. Discard its in-memory mirror, never its writer.
        #[cfg(all(feature = "play", target_os = "macos"))]
        if self.recording.is_none() && self.recorded_file.is_some() {
            self.recording = live.history.earlier.pop_back().map(|part| part.run);
            self.trace_live = None;
        }
    }

    /// Whether the inputs of a recording no longer make the world they made.
    fn strayed_from_recording(&self) -> bool {
        self.carried
            .as_ref()
            .is_some_and(super::super::carried::Carried::strayed)
    }

    /// Take up the recording again as it was at a tick this game was rewound to.
    pub(super) fn rewind_history(&mut self, tick: u64) {
        let Some(live) = &mut self.trace_live else {
            return;
        };
        let after = |part: &Stretch| last(&part.run.0) > tick;
        while live.history.earlier.back().is_some_and(after) {
            let part = live.history.earlier.pop_back().expect("a later stretch");
            live.history.root = part.root;
            self.recording = Some(part.run);
        }
        if let Some(recording) = &mut self.recording {
            recording.truncate(tick);
        }
    }

    /// Give what this game remembers to `next`, which stands at `tick` of it and still knows what
    /// came after.
    pub(super) fn hand_history_on(&mut self, next: &mut Self, tick: u64) -> Result {
        let mut live = self.trace_live.take().ok_or_else(unavailable)?;
        let mut parts = std::mem::take(&mut live.history.earlier);
        if live.history.ahead.is_empty() {
            let run = self.recording.take().ok_or_else(unavailable)?;
            let root = std::mem::take(&mut live.history.root);
            parts.push_back(Stretch { run, root });
        } else {
            let from = live.history.ahead[0].run.0.initial_tick();
            parts.retain(|part| part.run.0.initial_tick() < from);
            parts.extend(live.history.ahead.drain(..));
        }
        let holds = |part: &Stretch| part.run.0.initial_tick() <= tick;
        let at = parts
            .iter()
            .rposition(holds)
            .ok_or_else(|| invalid_tick(tick))?;
        let ahead: Vec<_> = parts.drain(at..).collect();
        let mut run = Recording(ahead[0].run.0.clone());
        run.truncate(tick);
        let entries = ahead.iter().flat_map(|part| &part.run.0.ticks);
        let entries = entries.filter(|entry| entry.tick > tick).cloned().collect();
        let observations = run.0.ticks.iter().map(|entry| entry.screen_events.len());
        let history = History {
            earlier: parts,
            root: ahead[0].root.clone(),
            length: live.history.length,
            observations: observations.sum(),
            ahead,
        };
        next.recording = Some(run);
        next.stand_before(entries)?;
        let live = next.trace_live.as_mut().ok_or_else(unavailable)?;
        live.history = history;
        Ok(())
    }

    /// Know what comes after the first tick of a recorded turn that this game starts at, so that it
    /// can be sent anywhere in it.
    pub(super) fn know_the_turn(&mut self) {
        let Some((entries, recording)) = self.carried_entries().zip(self.recording.as_ref()) else {
            return;
        };
        let mut run = recording.0.clone();
        run.ticks = entries;
        if let Some(live) = &mut self.trace_live {
            let root = live.history.root.clone();
            let run = Recording(run);
            live.history.ahead = vec![Stretch { run, root }];
        }
    }

    /// Forget what was played after this tick, and stand here with nothing to follow.
    pub(super) fn forget_ahead(&mut self) {
        if let Some(live) = &mut self.trace_live {
            live.history.ahead.clear();
        }
    }
}

/// The ticks between two images, for a game at `rate` whose last image took this long.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a time in ticks is small and positive"
)]
fn stretch_length(image: Duration, rate: u32) -> usize {
    let apart = (image.as_secs_f64() * SHARE * f64::from(rate)) as usize;
    apart.max(OFTEN * rate as usize).min(LONGEST)
}

/// Stretches that follow one another, as one run from the image of the first.
fn joined<'a>(parts: &[Played<'a>]) -> Cow<'a, RecordedRun> {
    let [first, rest @ ..] = parts else {
        unreachable!("a query names a stretch")
    };
    if rest.is_empty() {
        return Cow::Borrowed(first.run);
    }
    let mut run = first.run.clone();
    for part in rest {
        run.ticks.extend_from_slice(&part.run.ticks);
    }
    Cow::Owned(run)
}

#[cfg(test)]
mod tests;
