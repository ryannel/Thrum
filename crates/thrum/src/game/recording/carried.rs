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
    settings: Vec<Setting>,
    /// The first tick whose world is not the recorded one.
    parted: Option<u64>,
    /// Whether the world waits for a tool between ticks.
    held: bool,
}

/// A setting that stands elsewhere in the turn's first world than these rules start it.
struct Setting {
    key: String,
    turn: Value,
    rules: Value,
    /// The rules' start was edited since, and the turn had it where they put it. So it starts where
    /// they put it now, or the edit would not show.
    anew: bool,
}

impl Carried {
    fn at(&self, tick: u64) -> Option<usize> {
        let at = usize::try_from(tick.checked_sub(self.started)?).ok()?;
        (at < self.entries.len()).then_some(at)
    }

    /// The tick that the turn's last input makes.
    const fn end(&self) -> u64 {
        self.started + self.entries.len() as u64
    }

    /// Whether what was done since makes another world than the recorded one.
    pub(super) const fn strayed(&self) -> bool {
        self.parted.is_some()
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
            "settings": self.settings.iter().map(|setting| {
                let starts = if setting.anew { &setting.rules } else { &setting.turn };
                let row = json!({"recorded": setting.turn, "rules": setting.rules, "starts": starts});
                (setting.key.clone(), row)
            }).collect::<serde_json::Map<_, _>>(),
            "names_actions": self.names_actions,
            "parted_from_recording": self.parted,
        })
    }
}

impl Game {
    /// Start this game in the world of a recorded turn, with the turn's inputs still to be played.
    /// The world waits for a tool, which steps it.
    #[cfg_attr(
        not(any(test, all(feature = "play", target_os = "macos"))),
        expect(
            dead_code,
            reason = "a tool starts such a game on the Mac, with no window"
        )
    )]
    pub(in crate::game) fn carry(self, Recording(run): Recording) -> Result<TestGame> {
        let same_rules = self.__rules_digest().ok_or_else(unchecked)? == run.rules;
        let recorded = run.initial_tick();
        let root = run.image.as_ref().and_then(|image| image.input.clone());
        let (mut game, world) = match (run.start, run.image) {
            (None, Some(image)) if !same_rules => {
                let handoff = ReloadHandoff::of_turn(image, run.restart);
                let (mut game, outcome) = self.start_for_reload(handoff)?;
                let why = outcome.diagnostic.unwrap_or_default();
                let stepped = run.ticks.first().is_some_and(|tick| tick.input.time_step);
                if !outcome.kept_world && stepped {
                    // The turn's world stood paused and was stepped, and a scene begins unpaused.
                    // It would take a tick of its own to pause once the turn has ended.
                    game.pause();
                    game.step()?;
                }
                (game, (!outcome.kept_world).then_some(why))
            }
            (start, image) => (
                self.recording_root(start, image, same_rules, run.initial_digest)?,
                None,
            ),
        };
        game.screen.tool_hold = run.tool_hold;
        let current = game.authority.program.input.frame_layout();
        let actions = if run.actions.is_empty() {
            &current
        } else {
            &run.actions
        };
        let carry = Carry::between(actions, &current)
            .ok_or_else(|| Error::invalid("recording", "its actions do not fit an input frame"))?;
        let settings = game
            .settings_moved()?
            .into_iter()
            .map(|(key, [turn, rules])| {
                let anew = run
                    .moved
                    .as_ref()
                    .is_some_and(|moved| !moved.contains(&key));
                Setting {
                    key,
                    turn,
                    rules,
                    anew,
                }
            });
        let settings: Vec<_> = settings.collect();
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
            settings,
            parted: None,
            held: true,
        });
        game.start_settings_anew()?;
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

    /// Whether the world stands before a tick of a recorded turn, or at its end, until a tool steps
    /// it. It takes no tick to stand there, not even one to pause in.
    pub(in crate::game) fn carry_waits(&self) -> bool {
        let tick = self.runtime.tick();
        self.carried.as_ref().is_some_and(|carried| {
            carried.held && (carried.at(tick).is_some() || carried.end() == tick)
        })
    }

    /// Whether the tick just made was made before, by the same input and with the same world.
    pub(in crate::game) fn went_as_it_did(&self) -> bool {
        let before = self.runtime.tick().checked_sub(1);
        before.is_some_and(|before| self.goes_over(before))
    }

    /// Whether what this game made of its last tick is known already, and what comes next too.
    pub(in crate::game) fn stands_in_the_past(&self) -> bool {
        self.goes_over(self.runtime.tick())
    }

    /// Whether the input after `tick` is one that was played already, under these rules.
    fn goes_over(&self, tick: u64) -> bool {
        self.carried.as_ref().is_some_and(|carried| {
            carried.same_rules && !carried.strayed() && carried.at(tick).is_some()
        })
    }

    /// Whether the world stands at the end of a recorded turn, with nothing more to play.
    pub(in crate::game) fn stands_at_the_end(&self) -> bool {
        self.carry_waits() && !self.is_carrying()
    }

    /// Stand here until a tool says otherwise, before inputs that were played already.
    pub(super) fn stand_before(&mut self, entries: Vec<Committed>) -> Result {
        let layout = self.authority.program.input.frame_layout();
        let carry = Carry::between(&layout, &layout)
            .ok_or_else(|| Error::invalid("recording", "its actions do not fit an input frame"))?;
        let root = Some(Part::of(
            &self.authority.state.input,
            &self.authority.state.roster,
        ));
        let tick = self.runtime.tick();
        self.carried = Some(Carried {
            entries,
            started: tick,
            recorded: tick,
            same_rules: true,
            world: None,
            carry,
            before: (0, Before::root(root.as_ref())),
            root,
            names_actions: true,
            left: Vec::new(),
            settings: Vec::new(),
            parted: None,
            held: true,
        });
        Ok(())
    }

    /// What this game is still to play of a turn that these same rules made.
    pub(super) fn carried_entries(&self) -> Option<Vec<Committed>> {
        let carried = self.carried.as_ref().filter(|carried| carried.same_rules)?;
        let at = carried.at(self.runtime.tick())?;
        Some(carried.entries[at..].to_vec())
    }

    /// Leave out what is still to come of a recorded turn, and stand here if the turn did.
    pub(super) fn leave_turn(&mut self) {
        let tick = self.runtime.tick();
        if let Some(carried) = &mut self.carried
            && let Some(at) = carried.at(tick)
        {
            carried.entries.truncate(at);
        }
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

    /// Queue the starts that were edited since the turn, for its first tick to admit.
    fn start_settings_anew(&mut self) -> Result {
        let settings = self.carried.iter().flat_map(|carried| &carried.settings);
        let anew = settings.filter(|setting| setting.anew);
        let anew: Vec<_> = anew
            .map(|setting| (setting.key.clone(), setting.rules.clone()))
            .collect();
        for (key, value) in anew {
            self.panel_edit(&key, &value)?;
        }
        Ok(())
    }

    /// Commit what a tool changed. A recorded turn that waits has no tick to spare for it, so there
    /// it comes with the turn's next one. Says whether it waits.
    pub(in crate::game) fn commit_change(&mut self) -> Result<Value> {
        if self.carry_waits() {
            return Ok(json!({"waits_for_the_next_tick": true}));
        }
        self.step()?;
        Ok(Value::Null)
    }

    /// Add the recorded turn's next inputs to what the coming tick admits. Its hands stand in for
    /// the devices of this machine, and a tool's own actions come on top.
    pub(in crate::game) fn admit_carried(&mut self) -> Result<bool> {
        let tick = self.runtime.tick();
        let Some(mut carried) = self.carried.take() else {
            return Ok(false);
        };
        let at = carried.at(tick);
        let from_the_start_again = at == Some(0) && carried.before.0 > 0;
        let admitted = at.map(|at| self.admit_recorded(&mut carried, at));
        self.carried = Some(carried);
        if from_the_start_again {
            self.start_settings_anew()?;
        }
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
        let tick = self.runtime.tick();
        let at = |carried: &Carried| tick.checked_sub(1).and_then(|tick| carried.at(tick));
        let Some(at) = self.carried.as_ref().and_then(at) else {
            return;
        };
        let digest = self.digest();
        if let Some(carried) = &mut self.carried {
            // The screen shows the player's own pause, and not that of a tool that stepped the turn.
            self.screen.tool_hold = carried.entries[at].tool_hold;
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
