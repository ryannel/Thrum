//! Plays the whole world ahead of the host, on guesses that are taken back when the truth differs.
//!
//! A client's own input reaches the host after a trip there, and comes back in a set after a trip here. Until
//! then a world that is cheap enough to step again is stepped on what this player did and what the others were last
//! known to do. A set that says just what was guessed is kept at no cost. For any other the world goes back to the
//! last confirmed tick, takes the set, and is guessed anew as far as the picture had got.
use std::collections::VecDeque;

use thrum_core::sim::InputFrame;

use super::{Client, ClientState, Replica};
use crate::{
    input_batch::ActionWire,
    session::{
        CorrectionCause, MATCH_EPOCH, PlayedAhead, PredictedController, PredictionEvent, SLOTS,
        Settings, World,
        clock::{Playout, Stall},
        frame,
    },
};

/// The shares of a tick's time that playing ahead may take: it starts below the first and stops above the second.
const STARTS_BELOW: f64 = 0.25;
const STOPS_ABOVE: f64 = 0.5;
/// How long the world must have cost too much before the client stops, in microseconds.
const TOO_DEAR_FOR: u64 = 500_000;
/// How long the client then waits before it plays ahead again. Each further stop doubles it, up to the second, and as
/// long again without trouble halves it.
const FIRST_WAIT: u64 = 10_000_000;
const LONGEST_WAIT: u64 = 160_000_000;
/// The picture follows the player's input line this much faster or slower for each tick between them, up to the most.
const FOLLOWS: f64 = 0.05;
const MOST_HASTE: f64 = 0.1;
/// A picture further from its line than this many ticks goes there at once.
const LEAPS: f64 = 8.0;

pub(super) struct Ahead<A> {
    /// Whether the world is now played ahead.
    on: bool,
    /// The player's own input for ticks the host has not confirmed, as the wire rounds it, in tick order.
    own: VecDeque<InputFrame<A>>,
    /// What each guess was stepped with, oldest first. The world stands this many ticks past the confirmed one.
    guesses: VecDeque<Box<[InputFrame<A>; SLOTS]>>,
    spare: Vec<Box<[InputFrame<A>; SLOTS]>>,
    /// The tick of the newest own input, and when it was written.
    written: (u64, u64),
    /// Where the picture is on the tick line, and how fast it goes.
    position: f64,
    rate: f64,
    at: u64,
    stalled: Option<Stall>,
    /// When the world began to cost too much, when it may be tried again, and how long the next wait is.
    dear_since: Option<u64>,
    waits_until: u64,
    wait: u64,
    /// Since when the world has been played ahead with no trouble, or when that last shortened the wait.
    well_since: u64,
}

impl<A> Default for Ahead<A> {
    fn default() -> Self {
        Self {
            on: false,
            own: VecDeque::new(),
            guesses: VecDeque::new(),
            spare: Vec::new(),
            written: (0, 0),
            position: 0.0,
            rate: 1.0,
            at: 0,
            stalled: None,
            dear_since: None,
            waits_until: 0,
            wait: FIRST_WAIT,
            well_since: 0,
        }
    }
}

impl<A> Ahead<A> {
    pub(super) const fn on(&self) -> bool {
        self.on
    }

    /// The ticks the world stands past the last one confirmed.
    pub(super) fn guessed(&self) -> u64 {
        self.guesses.len() as u64
    }

    pub(super) fn wrote(&mut self, frame: InputFrame<A>, now: u64, span: usize) {
        self.written = (frame.tick, now);
        self.own.push_back(frame);
        while self.own.len() > span {
            self.own.pop_front();
        }
    }

    /// Where the picture should be: a tick behind the newest input as it is written, and at it when the next is due.
    fn line(&self, now: u64, settings: Settings) -> f64 {
        let (tick, at) = self.written;
        let since = now.saturating_sub(at) as f64 / f64::from(settings.tick_us);
        tick.saturating_sub(1) as f64 + since.min(1.0)
    }

    pub(super) fn sample(&self, now: u64, world: u64, settings: Settings) -> Playout {
        let elapsed = now.saturating_sub(self.at) as f64 / f64::from(settings.tick_us);
        Playout {
            position: (self.position + elapsed * self.rate).min(world as f64),
            rate: self.rate,
        }
    }

    /// Move the picture on, and return the tick the world must have reached to draw it.
    fn follow(&mut self, now: u64, confirmed: u64, settings: Settings) -> u64 {
        let line = self.line(now, settings);
        let elapsed = now.saturating_sub(self.at);
        let next = self.position + elapsed as f64 / f64::from(settings.tick_us) * self.rate;
        let off = line - next;
        self.position = if off.abs() > LEAPS {
            line
        } else {
            next.min(self.written.0 as f64)
        };
        self.rate = 1.0 + (off * FOLLOWS).clamp(-MOST_HASTE, MOST_HASTE);
        self.at = now.max(self.at);
        // With no word from the host for this long, whatever is guessed is wrong. The picture waits.
        let farthest = (confirmed + settings.prediction_ticks() as u64).max(1);
        if self.position >= farthest as f64 {
            self.position = farthest as f64;
            let position = self.position;
            self.stalled
                .get_or_insert(Stall {
                    position,
                    duration_us: 0,
                    work_cap: false,
                })
                .duration_us += elapsed;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a position is a tick that is not negative"
        )]
        let from = self.position as u64;
        (from + 1).min(farthest).min(self.written.0)
    }

    /// Whether the world may be played ahead, by what a tick of it costs and how many are guessed.
    fn choose(&mut self, now: u64, cost: Option<f64>, ticks: u64, settings: Settings) -> bool {
        let Some(cost) = cost else {
            return false;
        };
        let share = bill(cost, ticks) / f64::from(settings.tick_us);
        if !self.on {
            self.well_since = now;
            return now >= self.waits_until && share <= STARTS_BELOW;
        }
        if share <= STOPS_ABOVE {
            self.dear_since = None;
            if now - self.well_since >= self.wait {
                self.wait = (self.wait / 2).max(FIRST_WAIT);
                self.well_since = now;
            }
            return true;
        }
        self.well_since = now;
        let since = *self.dear_since.get_or_insert(now);
        if now - since < TOO_DEAR_FOR {
            return true;
        }
        self.dear_since = None;
        self.waits_until = now + self.wait;
        self.wait = (self.wait * 2).min(LONGEST_WAIT);
        false
    }

    fn forget(&mut self) {
        self.on = false;
        self.stalled = None;
        self.dear_since = None;
        while let Some(frames) = self.guesses.pop_front() {
            self.spare.push(frames);
        }
    }
}

/// The time a set costs that says something else than was guessed: its own tick and every guess after it.
fn bill(cost: f64, ticks: u64) -> f64 {
    cost * (ticks + 1) as f64
}

impl<W: World, Codec: ActionWire<W::Action>, P: PredictedController<W>> Client<W, Codec, P> {
    /// What this client plays ahead of the host and what it goes by, once it has a match.
    pub fn played_ahead(&self) -> Option<PlayedAhead> {
        let settings = self.settings?;
        Some(PlayedAhead {
            world: self.ahead.on,
            ticks: self.last_target.saturating_sub(self.stepped()),
            tick_cost: self.replica.world.step_cost(),
            allowance: f64::from(settings.tick_us)
                * if self.ahead.on {
                    STOPS_ABOVE
                } else {
                    STARTS_BELOW
                },
        })
    }

    /// The last tick this client's world has from the host. A world played ahead stands past it.
    pub fn stepped(&self) -> u64 {
        self.world().tick() - self.ahead.guessed()
    }

    /// Take back everything guessed, so that the world is as the host last confirmed it. The next advance guesses
    /// again.
    pub fn settle(&mut self) {
        let guessed = self.ahead.guessed();
        if guessed == 0 {
            return;
        }
        // A world that cannot go back over its own guesses is of no more use than one that differs from the host's.
        if self.replica.world.take_back(guessed).is_err() {
            self.replica.fault = Some(super::Fault {
                tick: self.world().tick(),
                actual: None,
                parts: Vec::new(),
            });
        }
        while let Some(frames) = self.ahead.guesses.pop_front() {
            self.ahead.spare.push(frames);
        }
    }

    /// Stop playing ahead, and give the player's own character back to the rule that runs it alone.
    pub(super) fn stop_ahead(&mut self) {
        if !self.ahead.on {
            return;
        }
        self.settle();
        self.ahead.forget();
        if let Some(prediction) = &mut self.prediction {
            prediction.install(
                self.replica.world.tick(),
                P::read(&self.replica.world, self.slot),
                self.replica.axes[self.slot],
            );
        }
    }

    /// Choose whether the world is played ahead now. Only a seated player's is, and one that keeps up.
    pub(super) fn plays_ahead(&mut self, now: u64, settings: Settings) -> bool {
        let stepped = self.stepped();
        let able = self.replica.own_present
            && self.ending.is_none()
            && self.lead.is_some()
            && self.last_target > stepped
            && self.held - stepped <= u64::from(settings.behind);
        let ticks = self.last_target.saturating_sub(self.held.max(stepped));
        let cost = self.replica.world.step_cost();
        let on = able && self.ahead.choose(now, cost, ticks, settings);
        if on && !self.ahead.on {
            self.ahead.on = true;
            self.ahead.rate = 1.0;
            self.ahead.at = now;
            self.ahead.position = self.ahead.line(now, settings);
            self.clock = None;
            if let Some(prediction) = &mut self.prediction {
                prediction.suspend(false);
            }
        } else if !on {
            self.stop_ahead();
        }
        on
    }

    /// Take every set there is, and guess on from the last to the picture's tick.
    pub(super) fn step_ahead(
        &mut self,
        now: u64,
        display_at: u64,
        settings: Settings,
        observe: &mut impl FnMut(PredictionEvent<P::State>),
    ) {
        let slot = self.slot;
        while self.ahead.guessed() > 0
            && self.stepped() < self.held
            && self
                .replica
                .guessed_right(&self.ahead.guesses[0], self.stepped() + 1, slot)
            && self.replica.world.keep(self.stepped() + 1)
        {
            let tick = self.stepped() + 1;
            self.replica.accept(tick);
            let frames = self.ahead.guesses.pop_front().expect("checked guess");
            self.ahead.spare.push(frames);
            observe(PredictionEvent::Compared {
                tick,
                admitted: true,
                equal: true,
            });
        }
        if self.stepped() < self.held {
            let first = self.stepped() + 1;
            let ticks = self.ahead.guessed();
            let cause = self
                .ahead
                .guesses
                .front()
                .and_then(|guess| self.replica.mistaken(guess, first, slot));
            self.settle();
            for _ in 0..settings.catch_up {
                if self.replica.fault.is_some() || !self.replica.commit(slot, &mut |_, _, _| {}) {
                    break;
                }
            }
            if let Some(cause) = cause {
                observe(PredictionEvent::Replayed {
                    tick: first,
                    ticks,
                    cause,
                });
            }
        }
        if self.replica.fault.is_some() {
            return;
        }
        let stepped = self.stepped();
        while self
            .ahead
            .own
            .front()
            .is_some_and(|own| own.tick <= stepped)
        {
            self.ahead.own.pop_front();
        }
        if self.held - stepped > u64::from(settings.behind) {
            self.stop_ahead();
            self.state = ClientState::Behind;
            return;
        }
        self.state = ClientState::Playing;
        let head = self.ahead.follow(display_at.max(now), stepped, settings);
        while self.world().tick() < head {
            if !self.guess() {
                break;
            }
        }
    }

    /// Step once on this player's input and on what the others were last known to do.
    fn guess(&mut self) -> bool {
        let tick = self.world().tick() + 1;
        let mut frames = self.ahead.spare.pop().unwrap_or_else(|| {
            Box::new(std::array::from_fn(|slot| {
                frame(slot, MATCH_EPOCH, tick, tick, [0.0; 3])
            }))
        });
        for (slot, frame) in frames.iter_mut().enumerate() {
            frame.tick = tick;
            frame.origin.sequence = tick;
            frame.axes = self.replica.axes[slot];
            frame.actions.clear();
            if slot != self.slot {
                frame.actions.extend(self.replica.hands[slot].clone());
            } else if let Some(last) = self.ahead.guesses.back() {
                frame.axes = last[slot].axes;
            }
        }
        if let Ok(index) = self.ahead.own.binary_search_by_key(&tick, |own| own.tick) {
            let own = &self.ahead.own[index];
            frames[self.slot].axes = own.axes;
            frames[self.slot].actions.clone_from(&own.actions);
        }
        // A rule that refuses a guess has done nothing. The next set may give it something it can step.
        let stepped = self.replica.world.guess(&frames).is_ok();
        if stepped {
            self.ahead.guesses.push_back(frames);
        } else {
            self.ahead.spare.push(frames);
        }
        stepped
    }

    /// Where the picture is while the world is played ahead.
    pub(super) fn sample_ahead(&self, now: u64) -> Option<Playout> {
        let settings = self.settings.filter(|_| self.ahead.on)?;
        Some(self.ahead.sample(now, self.world().tick(), settings))
    }

    pub(super) fn take_stall_ahead(&mut self) -> Option<Stall> {
        let ended = self.ahead.position
            < (self.stepped() + self.settings?.prediction_ticks() as u64) as f64;
        self.ahead.stalled.take_if(|_| ended)
    }
}

impl<W: World, Codec: ActionWire<W::Action>> Replica<W, Codec> {
    /// Whether the set for this tick says what it was guessed from and asks for nothing more.
    fn guessed_right(&self, guess: &[InputFrame<W::Action>; SLOTS], tick: u64, own: usize) -> bool {
        self.set(tick).is_some_and(|set| {
            set.digest.is_none()
                && set.events == crate::session::RosterEvents::default()
                && (0..SLOTS).all(|slot| same(&guess[slot], &set.frames[slot], slot == own))
        })
    }

    /// What the guess for this tick got wrong, or `None` when only its digest is wanted.
    fn mistaken(
        &self,
        guess: &[InputFrame<W::Action>; SLOTS],
        tick: u64,
        slot: usize,
    ) -> Option<CorrectionCause> {
        let set = self.set(tick)?;
        let changed = set.events != crate::session::RosterEvents::default();
        if !same(&guess[slot], &set.frames[slot], true) {
            Some(if set.results[slot].commands != 0 {
                CorrectionCause::Command
            } else {
                CorrectionCause::HeldFrame
            })
        } else if changed
            || (0..SLOTS).any(|other| !same(&guess[other], &set.frames[other], other == slot))
        {
            Some(CorrectionCause::Others)
        } else {
            None
        }
    }

    fn set(&self, tick: u64) -> Option<&crate::session::wire::Set<W::Action>> {
        let index = usize::try_from(tick % self.sets.len() as u64).expect("bounded backlog");
        self.sets[index]
            .as_ref()
            .filter(|stored| stored.tick == tick && stored.ready)
            .map(|stored| &*stored.set)
    }

    /// Let go of the set for a tick whose guess is kept.
    fn accept(&mut self, tick: u64) {
        let index = usize::try_from(tick % self.sets.len() as u64).expect("bounded backlog");
        let stored = self.sets[index].take().expect("checked ready set");
        self.spare.push(stored.set);
    }
}

/// Whether a guess steps the world as what was admitted does. Another player is guessed to go on as they were, which
/// is also what the host makes of a frame that did not come.
fn same<A: PartialEq>(guess: &InputFrame<A>, admitted: &InputFrame<A>, own: bool) -> bool {
    guess.axes.map(f32::to_bits) == admitted.axes.map(f32::to_bits)
        && (guess.actions == admitted.actions || !own && admitted.actions.is_empty())
}
