//! A recorded turn played as a turn of this game: the world it started from, brought over as a
//! saved rule brings one over, and its inputs by the name of each action.
//!
//! This is no replay. A replay reproduces a world, and refuses rules that would make another. Here
//! the other world is the point: it shows what a changed rule makes of the same hands.

use serde_json::{Value, json};

use super::{Committed, Recording, Terms, unchecked};
use crate::{
    Error, Players, Result,
    game::{Game, TestGame, reload::ReloadHandoff},
    input::frame::carry::{Before, Carry, Part},
};

/// The most sentences kept about what these rules cannot take over.
const MOST_LEFT: usize = 16;

pub(in crate::game) struct Carried {
    entries: Vec<Committed>,
    /// The tick this game began the turn at, and the one the recording did.
    started: u64,
    recorded: u64,
    same_rules: bool,
    /// Why the turn's world was not kept, when its scene was entered again instead.
    world: Option<String>,
    carry: Carry,
    root: Option<Part>,
    /// The next tick to play, and every seat's last sample before it.
    before: (usize, Before),
    /// Whether the run says which actions its frames hold.
    names_actions: bool,
    left: Vec<String>,
    /// The settings the turn does not start as these rules would: each with its value in the turn
    /// and the one the rules start it with.
    settings: Vec<(String, [Value; 2])>,
    /// The first tick whose world is not the recorded one.
    parted: Option<u64>,
    /// Whether the world waits for a tool between ticks.
    held: bool,
}

impl Carried {
    fn at(&self, tick: u64) -> Option<usize> {
        let at = usize::try_from(tick.checked_sub(self.started)?).ok()?;
        (at < self.entries.len()).then_some(at)
    }

    fn leave(&mut self, tick: u64, why: impl IntoIterator<Item = String>) {
        for why in why {
            // A cause that comes back each tick is said once, with the first tick it came at.
            let known = self.left.iter().any(|left| left.starts_with(&why));
            if !known && self.left.len() < MOST_LEFT {
                self.left.push(format!("{why}, from tick {tick}"));
            }
        }
    }

    fn status(&self, tick: u64) -> Value {
        json!({
            "same_rules": self.same_rules,
            "world": self.world.as_ref().map_or_else(|| "kept".to_owned(), |why| format!("entered again: {why}")),
            "started": self.started,
            "recorded_from": self.recorded,
            "ticks": self.entries.len(),
            "played": tick.saturating_sub(self.started).min(self.entries.len() as u64),
            "left_out": self.left,
            "settings": self.settings.iter().map(|(key, [turn, rules])| {
                (key.clone(), json!({"turn": turn, "rules": rules}))
            }).collect::<serde_json::Map<_, _>>(),
            "names_actions": self.names_actions,
            "parted_from_recording": self.parted,
        })
    }
}

impl Game {
    /// Start this game in the world of a recorded turn, with the turn's inputs still to be played.
    /// The world waits for a tool, which steps it.
    pub(in crate::game) fn carry(self, Recording(run): Recording) -> Result<TestGame> {
        let same_rules = self.__rules_digest().ok_or_else(unchecked)? == run.rules;
        let recorded = run.initial_tick();
        let root = run.image.as_ref().and_then(|image| image.input.clone());
        let (mut game, world) = match (run.start, run.image) {
            (None, Some(image)) if !same_rules => {
                let handoff = ReloadHandoff::of_turn(image, run.restart);
                let (game, outcome) = self.start_for_reload(handoff)?;
                let why = outcome.diagnostic.unwrap_or_default();
                (game, (!outcome.kept_world).then_some(why))
            }
            (start, image) => (
                self.recording_root(start, image, same_rules, run.initial_digest)?,
                None,
            ),
        };
        let current = game.authority.program.input.frame_layout();
        let actions = if run.actions.is_empty() {
            &current
        } else {
            &run.actions
        };
        let carry = Carry::between(actions, &current)
            .ok_or_else(|| Error::invalid("recording", "its actions do not fit an input frame"))?;
        game.carried = Some(Carried {
            started: game.runtime.tick(),
            entries: run.ticks,
            recorded,
            same_rules,
            world,
            carry,
            before: (0, Before::root(root.as_ref())),
            root,
            names_actions: same_rules || !run.actions.is_empty(),
            left: Vec::new(),
            settings: game.settings_moved()?,
            parted: None,
            held: true,
        });
        Ok(game)
    }
}

impl TestGame {
    /// Whether a recorded turn still has inputs for the next tick.
    pub(in crate::game) fn is_carrying(&self) -> bool {
        self.carried
            .as_ref()
            .is_some_and(|carried| carried.at(self.runtime.tick()).is_some())
    }

    /// Whether the world stands between two ticks of a recorded turn until a tool steps it.
    pub(in crate::game) fn carry_waits(&self) -> bool {
        self.is_carrying() && self.carried.as_ref().is_some_and(|carried| carried.held)
    }

    /// Hold or let go of a recorded turn. False when there is none to play.
    pub(in crate::game) fn hold_carried(&mut self, held: bool) -> bool {
        let carrying = self.is_carrying();
        if let Some(carried) = &mut self.carried {
            carried.held = held;
        }
        carrying
    }

    pub(in crate::game) fn carried_status(&self) -> Option<Value> {
        let carried = self.carried.as_ref()?;
        Some(carried.status(self.runtime.tick()))
    }

    /// Add the recorded turn's next inputs to what the coming tick admits. Its hands stand in for
    /// the devices of this machine, and a tool's own actions come on top.
    pub(in crate::game) fn admit_carried(&mut self) -> Result<bool> {
        let tick = self.runtime.tick();
        let Some(mut carried) = self.carried.take() else {
            return Ok(false);
        };
        let admitted = carried
            .at(tick)
            .map(|at| self.admit_recorded(&mut carried, at));
        self.carried = Some(carried);
        admitted.transpose().map(|admitted| admitted.is_some())
    }

    fn admit_recorded(&mut self, carried: &mut Carried, at: usize) -> Result {
        let mut entry = carried.entries[at].clone();
        let tick = self.runtime.tick() + 1;
        if carried.before.0 != at {
            // The world was rewound, so the samples before this tick are read again.
            let mut before = Before::root(carried.root.as_ref());
            for earlier in &carried.entries[..at] {
                before.pass(&earlier.input.frames);
            }
            carried.before = (at, before);
        }
        let maps = &self.authority.state.input;
        let (next, before) = &mut carried.before;
        let gone = before.carry(&carried.carry, &mut entry.input.frames, maps);
        *next += 1;
        let gone = gone.iter();
        carried.leave(
            tick,
            gone.map(|name| format!("these rules have no action {name}")),
        );
        let frames = entry.input.frames.clone();
        let edit = entry.input.edit.clone();
        let mut left = Vec::new();
        let input = entry.input.decode_on(self, Terms(Some(&mut left)))?;
        carried.leave(tick, left);

        // A new rule may have let go of the pause that the turn was stepped under.
        self.inputs.time_step = input.time_step && self.authority.state.paused();
        self.inputs.pause.extend(input.pause);
        self.inputs.roster.extend(input.roster);
        self.inputs.settings.extend(input.settings);
        self.inputs.cancel_restore |= input.cancel_restore;
        #[cfg(feature = "multiplayer")]
        {
            self.inputs.lobby_continue |= input.lobby_continue;
        }
        if input.restore.is_some() {
            self.inputs.restore = input.restore;
        }
        let asked = self.screen.requested_scene.get_mut();
        if asked.is_none() {
            *asked = input.scene;
        }
        if input.edit.is_some() && self.inputs.edit.is_none() {
            self.inputs.edit = input.edit;
            self.inputs.recorded_edit = edit;
        }
        self.pending_commands.extend(input.commands);
        self.screen.replies.get_mut().extend(input.replies);
        let roster = self.input_roster();
        for player in Players(&roster).iter() {
            self.sampler.stand_in(player, &frames[player.seat()])?;
        }
        Ok(())
    }

    /// Note where the world that a recorded input made is not the one that was recorded.
    pub(in crate::game) fn follow_carried(&mut self) {
        let (tick, digest) = (self.runtime.tick(), self.digest());
        if let Some(carried) = &mut self.carried
            && let Some(at) = tick.checked_sub(1).and_then(|tick| carried.at(tick))
        {
            if carried.entries[at].digest != digest {
                carried.parted.get_or_insert(tick);
            } else if carried.parted.is_some_and(|parted| parted >= tick) {
                // The world was rewound past the tick they parted at.
                carried.parted = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;
