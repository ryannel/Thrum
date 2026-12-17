//! Retention is opt-in at the solo dev link. Commit production, the wire format
//! and replay stay with Recording. A query pins immutable bytes while the game
//! can continue committing, even across a segment boundary.
use super::{Error, FILE_LIMIT, Recording, Result, TestGame};
use serde_json::{Value, json};

fn invalid_tick(tick: u64) -> Error {
    Error::refused(
        "T0901",
        format!("tick {tick}"),
        "outside the retained recording",
        "Select a committed tick after the most recent launch or reload.",
    )
}
const MAX_TICKS: usize = 4096;
const MAX_OBSERVATIONS: usize = 65_536;
pub(in crate::game) const MAX_PENDING: usize = 4096;
const FRAGMENT: usize = 256 * 1024;

#[derive(Default)]
pub(in crate::game) struct Live {
    previous: Option<Recording>,
    observations: usize,
    transfer: Option<(u64, String)>,
}

fn unavailable() -> Error {
    Error::refused(
        "T0902",
        "trace",
        "no compatible recording in this session",
        "Start a solo dev session or choose a saved recording.",
    )
}

impl TestGame {
    /// This is distinct from a game author's TestGame::start_recording.
    /// The file writer (if requested) still receives every commit, unchanged.
    pub(in crate::game) fn retain_inputs(&mut self) -> Result {
        if self.recording.is_none() {
            self.start_recording()?;
        }
        self.trace_live = Some(Box::default());
        Ok(())
    }

    pub(in crate::game) fn rotate_history(&mut self, observations: usize) {
        let Some(live) = &mut self.trace_live else {
            return;
        };
        live.observations += observations;
        if live.observations < MAX_OBSERVATIONS
            && self
                .recording
                .as_ref()
                .is_none_or(|r| r.0.ticks.len() < MAX_TICKS)
        {
            return;
        }
        // Keep the just-completed segment queryable, including the boundary
        // tick. A failed image must never turn a successful game tick into an error.
        let next = None;
        let live = self.trace_live.as_mut().expect("retaining");
        live.previous = std::mem::replace(&mut self.recording, next);
        live.observations = 0;
        // A stream still needs the ordinary capture path even if the image
        // was too large. Discard its in-memory mirror, never its writer.
        #[cfg(all(feature = "play", target_os = "macos"))]
        if self.recording.is_none() && self.recorded_file.is_some() {
            self.recording = live.previous.take();
            self.trace_live = None;
        }
    }

    pub(in crate::game) fn recording_fragment(
        &mut self,
        tick: u64,
        offset: usize,
    ) -> Result<Value> {
        let live = self.trace_live.as_mut().ok_or_else(unavailable)?;
        if offset == 0 {
            let recording = self
                .recording
                .iter()
                .chain(&live.previous)
                .find(|r| {
                    r.0.ticks.first().is_some_and(|entry| entry.tick <= tick)
                        && r.0.ticks.last().is_some_and(|entry| entry.tick >= tick)
                })
                .ok_or_else(|| invalid_tick(tick))?;
            let text = serde_json::to_string(&recording.0)
                .map_err(|why| Error::invalid("recording", why.to_string()))?;
            if text.len() as u64 > FILE_LIMIT {
                return Err(unavailable());
            }
            live.transfer = Some((tick, text));
        }
        let (_, text) = live
            .transfer
            .as_ref()
            .filter(|(t, _)| *t == tick)
            .ok_or_else(unavailable)?;
        let end = text.floor_char_boundary(offset.saturating_add(FRAGMENT));
        let fragment = text.get(offset..end).ok_or_else(unavailable)?;
        let complete = end == text.len();
        let reply = json!({"fragment":fragment,"complete":complete});
        if complete {
            live.transfer = None;
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod clock_control {
    // Keep an actual counter installed even when no profiler subscribes.
    // The last run is a positive control on the same rule and the same slot.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    #[test]
    fn only_a_profile_subscription_reads_the_rule_clock() -> crate::Result {
        use crate::game::{assets::Assets, recording::trace::Prepared};
        use crate::{Game, RulesModule, Scene, dev::Profile};

        fn observed_rule() {}

        fn description() -> Game {
            Game::new("Clock")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::clock_control",
                    Some("clock"),
                    None,
                    (None, None, "thrum", None),
                ))
                .scene(|scene: &mut Scene| {
                    scene.rules(observed_rule);
                })
        }

        let clock = |game: &crate::TestGame| {
            let mut profile = Profile::new(game.authority.program.profile_slots());
            profile.active = false;
            profile
        };
        let mut game = description().test()?;
        game.authority.profile = Some(clock(&game));
        game.start_recording()?;
        game.step_ticks(78)?;
        assert_eq!(game.authority.profile.as_ref().unwrap().work(), 0);
        let recording = game.finish_recording().unwrap();
        let mut replay = description().open_recording(recording)?;
        replay.authority.profile = Some(clock(&replay));
        let input = replay.playback.take().unwrap();
        let prepared = Prepared::new(&mut replay, input, Assets::default(), 78, None, [640, 480])?;
        assert_eq!(replay.committed_tick(), 77);
        assert_eq!(replay.authority.profile.as_ref().unwrap().work(), 0);
        let observed = prepared.finish(&mut replay)?;
        assert_eq!(observed["rules"][0]["ran"], true);
        assert_eq!(replay.authority.profile.as_ref().unwrap().work(), 0);
        assert_eq!(game.digest(), replay.digest());
        game.authority.profile.as_mut().unwrap().active = true;
        game.step()?;
        assert_eq!(game.authority.profile.as_ref().unwrap().work(), 2);
        Ok(())
    }
}
