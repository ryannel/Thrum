//! Read a live interval from the same immutable recording as a detailed trace.
//! Decode one commit at a time. The query needs no screen events, pictures
//! or world diffs, even across a recording rotation.
use super::{Error, Result, TestGame, Value, invalid_tick, json, unavailable};
use crate::game::recording::{Committed, trace};

// Reserve room for the envelope and up to 120 hexadecimal digests.
const FIELD_BYTES: usize = super::FRAGMENT - 4096;

fn charge(value: &Value, remaining: &mut usize) -> Result {
    *remaining = remaining
        .checked_sub(value.to_string().len().saturating_add(1))
        .ok_or_else(|| {
            Error::refused(
                "T0902",
                "input range",
                "the action values exceed the 256 KiB reply budget",
                "Request fewer ticks or trace one tick without a range.",
            )
        })?;
    Ok(())
}

impl TestGame {
    pub(super) fn inspect_loaded(
        &self,
        inspect: impl FnOnce(crate::Game) -> Result<Value>,
    ) -> Result<Value> {
        let entry = self.dev_entry.ok_or_else(unavailable)?;
        crate::library::with_set(self.authority.program.library_set, || {
            // The on-disk files or web input can contain an unaccepted edit.
            // Reuse immutable records from the loaded revision, never its world.
            let mut replay = entry();
            replay.description.active_content =
                Some(std::sync::Arc::clone(&self.authority.program.content));
            inspect(replay)
        })
    }

    pub(in crate::game) fn inspect_range(&self, tick: u64, ticks: u64) -> Result<Value> {
        let last = tick
            .checked_add(ticks.saturating_sub(1))
            .filter(|_| tick > 0 && (1..=120).contains(&ticks))
            .ok_or_else(|| invalid_tick(tick))?;
        let live = self.trace_live.as_ref().ok_or_else(unavailable)?;
        let (first, latest) = self.retained_range().ok_or_else(|| invalid_tick(tick))?;
        if tick < first || last > latest {
            return Err(invalid_tick(if tick < first { tick } else { last }));
        }

        // Start at the nearest retained root at or before tick - 1. A root
        // image already holds the admitted controls, including held buttons.
        let mut segments = live
            .previous
            .iter()
            .chain(&self.recording)
            .map(|r| &r.0)
            .skip_while(|r| r.ticks.last().is_none_or(|entry| entry.tick < tick))
            .peekable();
        self.inspect_loaded(|replay| {
            let root = *segments.peek().ok_or_else(|| invalid_tick(tick))?;
            if replay.__rules_digest() != Some(root.rules.as_str()) {
                return Err(trace::incompatible());
            }
            let mut game = replay.recording_root(
                root.start.clone(),
                root.image.clone(),
                true,
                root.initial_digest,
            )?;
            let mut entries = segments.flat_map(|r| &r.ticks).map(|entry| Committed {
                tick: entry.tick,
                digest: entry.digest,
                input: entry.input.clone(),
                tool_hold: entry.tool_hold,
                screen_events: Vec::new(),
            });
            while game.committed_tick().saturating_add(1) < tick {
                game.replay_entry(entries.next().ok_or_else(|| invalid_tick(tick))?, true)?;
            }
            let start =
                json!({"tick":game.committed_tick(),"digest":format!("{:016x}",game.digest())});
            let initial = game.authority.state.input.trace_fields();
            let mut budget = FIELD_BYTES;
            charge(&initial, &mut budget)?;
            let mut previous = initial.clone();
            let mut changes = Vec::new();
            let mut digests = Vec::new();
            for at in 0..ticks {
                let entry = entries.next().ok_or_else(|| invalid_tick(last))?;
                digests.push(format!("{:016x}", entry.digest));
                game.replay_entry(entry, true)?;
                let next = game.authority.state.input.trace_fields();
                if next != previous {
                    let change = json!({"at":at,"actions":trace::changes(&previous, &next)});
                    charge(&change, &mut budget)?;
                    changes.push(change);
                    previous = next;
                }
            }
            if game.committed_tick() != last {
                return Err(invalid_tick(last));
            }
            Ok(
                json!({"tick":tick,"ticks":ticks,"last_tick":last,"start":start,
                "initial":initial,"changes":changes,"digests":digests}),
            )
        })
    }
}
