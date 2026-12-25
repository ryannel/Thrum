//! Ticks that were played already: what a tool keeps of the last of them, and a game sent back to
//! one. A game stands there as it did then, with the same digest, and takes no tick until it is told
//! whether to play on as it went or from its own hands.
use super::{Error, Result, TestGame, Value, invalid_tick, json, unavailable};
use crate::game::{Game, reload::ReloadHandoff};

/// The longest a kept moment can reach back, in seconds.
const LONGEST: u32 = 300;

impl TestGame {
    /// The world some seconds before `tick`, or the nearest that is remembered before that, for a
    /// tool that keeps what was played from there.
    pub(in crate::game) fn moment(&self, tick: Option<u64>, seconds: u32) -> Result<Value> {
        if !(1..=LONGEST).contains(&seconds) {
            let why = format!("keep from 1 to {LONGEST} seconds");
            return Err(Error::invalid("moment", why));
        }
        let tick = tick.unwrap_or_else(|| self.committed_tick());
        let rate = self.authority.program.rate();
        let want = tick.saturating_sub(u64::from(seconds) * u64::from(rate));
        let part = self.stretch_before(want, tick)?;
        let handoff = part.handoff().ok_or_else(|| {
            Error::invalid(
                "moment",
                "this world is too large to copy, so none of it is kept",
            )
        })?;
        let handoff = serde_json::to_string(&handoff)
            .map_err(|error| Error::invalid("moment", error.to_string()))?;
        Ok(json!({
            "from": part.run.initial_tick(),
            "to": tick,
            "digest": format!("{:016x}", part.run.initial_digest),
            "seed": self.authority.state.seed,
            "tick_rate": rate,
            "handoff": handoff,
        }))
    }

    /// Play what is remembered up to `tick` again, in `game`, and take the world from there. The
    /// game that is running, its saves and its screen know nothing of it.
    pub(in crate::game) fn world_at(&self, game: Game, tick: u64) -> Result<ReloadHandoff> {
        self.check_can_go()?;
        let part = self.stretch_of(tick)?;
        if game.__rules_digest() != Some(part.run.rules.as_str()) {
            return Err(unavailable());
        }
        let first = part.run.initial_tick();
        let mut handoff = part.handoff().ok_or_else(unavailable)?;
        if tick > first {
            let digest = part.run.initial_digest;
            let mut game = game.recording_root(None, Some(handoff.image), true, digest)?;
            for entry in part.run.ticks.iter().take_while(|entry| entry.tick <= tick) {
                game.replay_entry(entry.clone(), true)?;
            }
            if game.committed_tick() != tick {
                return Err(invalid_tick(tick));
            }
            let ticks = u32::try_from(tick - first).unwrap_or(u32::MAX);
            let passed = f64::from(ticks) / f64::from(self.authority.program.rate());
            handoff = game
                .take_reload_handoff()?
                .at_seconds(part.root.seconds + passed);
        }
        Ok(handoff)
    }

    /// Stand `next`, which was started from [`Self::world_at`], where this game was at `tick`, and
    /// give it everything this one remembers.
    pub(in crate::game) fn stand_at(&mut self, next: &mut Self, tick: u64) -> Result<Value> {
        let (digest, tool_hold) = self.recorded_at(tick)?;
        if next.committed_tick() != tick || next.digest() != digest {
            let why = "the world found again is not the one that was played";
            return Err(Error::invalid(format!("tick {tick}"), why));
        }
        self.hand_history_on(next, tick)?;
        next.storage.go_over(&next.authority.state, tick);
        next.screen.tool_hold = tool_hold;
        Ok(next.where_it_stands())
    }

    /// Forget what was played after this tick, and stand here until there is something to play.
    pub(in crate::game) fn take_over(&mut self) -> Result<Value> {
        self.check_can_go()?;
        self.leave_turn();
        self.forget_ahead();
        self.storage.play_on();
        Ok(self.where_it_stands())
    }

    /// Where a game that was sent to a tick stands.
    pub(in crate::game) fn where_it_stands(&self) -> Value {
        let (first, latest) = self.retained_range().unzip();
        json!({
            "tick": self.committed_tick(),
            "digest": format!("{:016x}", self.digest()),
            "first_tick": first,
            "latest_tick": latest,
        })
    }

    /// The digest of a remembered tick, and the game's own pause under a tool's hold there.
    fn recorded_at(&self, tick: u64) -> Result<(u64, Option<bool>)> {
        let run = self.stretch_of(tick)?.run;
        let entry = run.ticks.iter().find(|entry| entry.tick == tick);
        Ok(entry.map_or((run.initial_digest, run.tool_hold), |entry| {
            (entry.digest, entry.tool_hold)
        }))
    }

    /// Whether this game can be sent to another tick.
    fn check_can_go(&self) -> Result {
        #[cfg(feature = "multiplayer")]
        if !matches!(self.dev_access, crate::game::dev::Access::Solo) || self.match_screen.is_some()
        {
            let why = "a match runs on every machine in it at once, so it can't go to another tick";
            return Err(Error::invalid("go", why));
        }
        #[cfg(all(feature = "play", target_os = "macos"))]
        if self.recorded_file.is_some() {
            let why = "`thrum run --record <file>` writes one play from its start to its end. Open the game without it to go to another tick";
            return Err(Error::invalid("go", why));
        }
        if self.trace_live.is_none() || self.playback.is_some() || self.replay_finished {
            return Err(unavailable());
        }
        Ok(())
    }
}
