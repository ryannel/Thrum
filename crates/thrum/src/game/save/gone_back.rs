//! The slots of a game that was sent back to a tick it played already. While it goes over the same
//! ticks again its slots keep what they hold, which is from later. Once it plays on another way it
//! saves as ever, and what came later stays beside the new slot.
use std::collections::BTreeSet;

use super::{Aside, SaveStatus, Slot, State, Storage};

#[derive(Default)]
pub(super) struct GoneBack {
    /// The last tick that was gone over again, until one is played another way.
    over: Option<u64>,
    /// Slots that hold what a later tick saved of a play that was left.
    later: BTreeSet<String>,
}

impl GoneBack {
    /// Take over from the game that ran before in the same play.
    pub(super) fn follow(&mut self, from: &mut Self) {
        self.later.append(&mut from.later);
    }
}

impl Storage {
    /// Stand at a tick that was played already, or go over it again, and write nothing.
    pub(in crate::game) fn go_over(&mut self, state: &State, tick: u64) {
        self.gone_back.over = Some(tick);
        self.observe(state);
    }

    /// Leave the play that was gone over, if there is one, at the last tick of it.
    pub(in crate::game) fn play_on(&mut self) {
        if self.gone_back.over.is_some() {
            self.gone_back.later = self.saved_later();
            self.gone_back.over = None;
        }
    }

    /// The slots that hold something from after the tick this game stands at.
    pub(in crate::game) fn saved_later(&self) -> BTreeSet<String> {
        let mut slots = self.gone_back.later.clone();
        if let Some(over) = self.gone_back.over {
            let written = self.status.iter().filter_map(|(slot, status)| {
                let tick = match status {
                    SaveStatus::Written { at } => Some(at),
                    _ => self.write_ticks.get(slot),
                };
                tick.filter(|tick| **tick > over).map(|_| slot.clone())
            });
            slots.extend(written);
        }
        slots
    }

    /// Go on from an earlier tick in the game's next build, whose `later` slots are from after it.
    pub(in crate::game) fn go_on_with(&mut self, later: BTreeSet<String>, state: &State) {
        if !later.is_empty() {
            self.gone_back.later = later;
            self.observe(state);
        }
    }

    /// Before a slot's first write after going back, keep what a later tick had saved in it.
    pub(super) fn keep_what_came_later(&mut self, slot: Slot) {
        self.play_on();
        if self.gone_back.later.remove(slot.name())
            && let Some(kept) = self.backend.keep_aside(slot, Aside::Later)
        {
            self.notices.push(format!(
                "save slot \"{}\" held progress from after the tick this game went back to. It is kept as {kept}, and the slot goes on from here",
                slot.name()
            ));
        }
    }
}
