//! Retention is opt-in at the solo dev link. Commit production, the wire format
//! and replay stay with Recording. A query pins immutable bytes while the game
//! can continue committing, even across a segment boundary.
use super::{Error, FILE_LIMIT, FORMAT, RecordedRun, Recording, Result, TestGame};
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
        let next = self.take_reload_handoff().ok().map(|handoff| {
            Recording(RecordedRun {
                format: FORMAT,
                rules: self.rules_digest.expect("recording has rules").into(),
                start: None,
                image: Some(handoff.image),
                ended_at_reload: false,
                initial_digest: self.digest(),
                ticks: Vec::new(),
            })
        });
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

    /// Recreate the isolated playback with the *loaded* revision. No live
    /// scene, callback, device or tool subscription is handed to the replay.
    #[cfg(all(
        feature = "play",
        feature = "ui",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(in crate::game) fn inspect_input(
        &self,
        tick: u64,
        input: Option<&str>,
        viewport: [u32; 2],
    ) -> Result<Value> {
        let entry = self.dev_entry.ok_or_else(unavailable)?;
        let run = Recording(self.retained_run(tick)?.into_owned());
        let mut report = crate::library::with_set(self.authority.program.library_set, || {
            // The on-disk files or web input can contain an unaccepted edit.
            // Reuse immutable records from the loaded revision, never its world.
            let mut replay = entry();
            replay.description.active_content =
                Some(std::sync::Arc::clone(&self.authority.program.content));
            replay.trace_report(run, tick, input, viewport)
        })?;
        if let Some(adapter) = self
            .dev_link
            .as_ref()
            .and_then(|link| link.adapter.as_ref())
        {
            report["adapter"] = adapter.clone();
        }
        Ok(report)
    }

    pub(in crate::game) fn retained_range(&self) -> Option<(u64, u64)> {
        let live = self.trace_live.as_ref()?;
        let mut entries = live
            .previous
            .iter()
            .chain(&self.recording)
            .flat_map(|run| &run.0.ticks);
        let first = entries.next()?.tick;
        Some((first, entries.next_back().map_or(first, |last| last.tick)))
    }

    fn retained_run(&self, tick: u64) -> Result<std::borrow::Cow<'_, RecordedRun>> {
        use std::borrow::Cow;
        let live = self.trace_live.as_ref().ok_or_else(unavailable)?;
        let contains = |run: &&Recording| {
            run.0.ticks.first().is_some_and(|entry| entry.tick <= tick)
                && run.0.ticks.last().is_some_and(|entry| entry.tick >= tick)
        };
        if let Some(run) = live.previous.as_ref().filter(contains) {
            return Ok(Cow::Borrowed(&run.0));
        }
        let current = self
            .recording
            .as_ref()
            .filter(contains)
            .ok_or_else(|| invalid_tick(tick))?;
        // A world image has no local screen. If a retained drawing or
        // contact preceded rotation, replay that prefix too. Only a query
        // joins the two segments. Neither live segment is modified.
        if let Some(prior) = live.previous.as_ref()
            && prior
                .0
                .ticks
                .iter()
                .any(|entry| !entry.screen_events.is_empty())
        {
            let mut run = prior.0.clone();
            run.ticks.extend_from_slice(&current.0.ticks);
            return Ok(Cow::Owned(run));
        }
        Ok(Cow::Borrowed(&current.0))
    }

    fn segment_text(&self, tick: u64) -> Result<String> {
        let text = serde_json::to_string(self.retained_run(tick)?.as_ref())
            .map_err(|why| Error::invalid("recording", why.to_string()))?;
        if text.len() as u64 > FILE_LIMIT {
            return Err(unavailable());
        }
        Ok(text)
    }

    pub(in crate::game) fn recording_fragment(
        &mut self,
        tick: u64,
        offset: usize,
    ) -> Result<Value> {
        let fresh = if offset == 0 {
            Some(self.segment_text(tick)?)
        } else {
            None
        };
        let live = self.trace_live.as_mut().ok_or_else(unavailable)?;
        if let Some(text) = fresh {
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

#[cfg(test)]
mod active_assets {
    #[cfg(all(feature = "ui", target_os = "macos"))]
    #[test]
    fn inspect_replays_the_running_catalog_after_a_refused_save() -> crate::Result {
        use crate::{Game, RulesModule, Scene};
        fn describe(source: &'static str) -> Game {
            Game::new("Live catalog")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::active_assets",
                    Some("live"),
                    None,
                    (None, Some(source), "thrum", None),
                ))
                .scene(|_: &mut Scene| {})
        }
        let mut game = describe("{}").test()?;
        game.retain_inputs()?;
        game.step_ticks(3)?;
        let before = game.digest();
        assert!(describe("?").test().is_err());
        game.dev_entry = Some(|| describe("?"));
        let report = game.inspect_input(3, None, [320, 240])?;
        assert_eq!(report["digest"], format!("{before:016x}"));
        assert_eq!(before, game.digest());
        assert_eq!(game.committed_tick(), 3);
        Ok(())
    }
}

#[cfg(test)]
mod retention {
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    #[test]
    fn frozen_paint_keeps_the_submitted_focus_through_a_discarded_draw() -> crate::Result {
        use crate::{Game, RulesModule, Scene, Ui};
        fn menu() -> Game {
            Game::new("Focus")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::retention",
                    Some("menu"),
                    None,
                    (None, None, "thrum", None),
                ))
                .scene(|scene: &mut Scene| {
                    scene.each_frame(|mut ui: Ui<'_>| {
                        ui.modal("Counter", |ui| {
                            let _clicked = ui.button("Pick").clicked();
                        });
                    });
                })
        }
        let mut game = menu().test()?;
        game.start_recording()?;
        game.screen().picture(true)?;
        // Submitting the modal opens a focus scope. The next paint shows
        // the highlight, but that picture never reaches the screen.
        game.screen().picture(false)?;
        game.step()?;
        let mut replay = menu().open_recording(game.finish_recording().expect("recorded tick"))?;
        replay.park_trace(crate::game::assets::Assets::default());
        replay.prepare_trace(1, None, [640, 480])?;
        let tints = |game: &crate::TestGame| {
            game.trace_paint()
                .expect("submitted rows")
                .rows
                .iter()
                .map(|row| row.tint.map(f32::to_bits))
                .collect::<Vec<_>>()
        };
        let before = tints(&replay);
        replay.commit_trace()?;
        let after = tints(&replay);
        assert_eq!(before.len(), after.len());
        assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 1);
        Ok(())
    }

    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    #[test]
    fn a_query_just_after_rotation_still_routes_against_the_submitted_menu() -> crate::Result {
        use crate::{Game, Recording, RulesModule, Scene, Screen, Ui};
        fn menu() -> Game {
            Game::new("Live menu")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::retention",
                    Some("menu"),
                    None,
                    (None, None, "thrum", None),
                ))
                .scene(|scene: &mut Scene| {
                    scene.each_frame(|mut ui: Ui<'_>, mut count: Screen<'_, u32>| {
                        *count += 1;
                        ui.modal("Counter", |ui| {
                            let _clicked = ui.button(format!("Pick {}", *count)).clicked();
                        });
                    });
                })
        }
        let mut game = menu().test()?;
        game.retain_inputs()?;
        game.screen().picture(true)?;
        game.step()?;
        game.screen().picture(true)?;
        // Force the regular rotation at the next commit.
        game.trace_live.as_mut().expect("retaining").observations = super::MAX_OBSERVATIONS;
        game.step()?;
        assert!(
            game.recording
                .as_ref()
                .expect("new segment")
                .starts_from_image()
        );
        game.step()?;
        let initial = game.digest();
        let reply = game.recording_fragment(3, 0)?;
        assert_eq!(reply["complete"], true);
        let recording =
            Recording::from_bytes(reply["fragment"].as_str().expect("live prefix").as_bytes())?;
        let trace = menu().trace_report(recording, 3, Some("key:Enter"), [640, 480])?;
        assert_eq!(trace["routing"]["events"][0]["label"], "Pick 2");
        assert_eq!(game.digest(), initial);
        assert_eq!(game.committed_tick(), 3);
        Ok(())
    }
}
