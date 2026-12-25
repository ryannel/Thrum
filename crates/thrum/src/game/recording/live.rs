//! Retention is opt-in at the solo dev link. Commit production, the wire format
//! and replay stay with Recording. A query pins immutable bytes while the game
//! can continue committing, even across a segment boundary.
use super::{Error, FILE_LIMIT, FORMAT, RecordedRun, Recording, Result, TestGame};
use serde_json::{Value, json};

#[cfg(all(
    feature = "play",
    feature = "ui",
    any(target_os = "macos", target_arch = "wasm32")
))]
mod range;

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
    mark: Option<Mark>,
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(super) kept: Option<super::kept::Kept>,
}

struct Mark {
    tick: u64,
    digest: u64,
    observations: usize,
    tool_hold: Option<bool>,
    /// The screen's clock, so that the same ticks draw the same pictures.
    seconds: f64,
    pending: Vec<super::super::screen_events::Observation>,
    /// The bodies of the figures, so that the turn from here looks the same each time.
    bodies: super::super::figures::Bodies,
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
    // Marks are cursors in the existing undo window. No copy of the world,
    // new recording format or host replacement is involved. A reload starts
    // another recording and therefore retires its predecessor's mark.
    fn rewindable(&self) -> Result<usize> {
        #[cfg(feature = "multiplayer")]
        if !matches!(self.dev_access, super::super::dev::Access::Solo)
            || self.match_screen.is_some()
        {
            return Err(Error::invalid("rewind", "a match cannot rewind"));
        }
        #[cfg(all(feature = "play", target_os = "macos"))]
        if self.recorded_file.is_some() {
            return Err(Error::invalid("rewind", "cannot rewind a live recording"));
        }
        if self.trace_live.is_none() || self.playback.is_some() || self.replay_finished {
            return Err(Error::invalid("rewind", "start a solo development game"));
        }
        if !self.authority.state.paused() || !self.inputs.pause.is_empty() {
            return Err(Error::invalid(
                "rewind",
                "pause before marking or rewinding",
            ));
        }
        self.storage.check_rewind()?;
        if !self.captures.is_empty() {
            return Err(Error::invalid(
                "rewind",
                "a game with save callbacks cannot rewind through the dev link",
            ));
        }
        Ok(self.history_ticks.get().min(120))
    }

    pub(in crate::game) fn dev_mark(&mut self) -> Result<Value> {
        let limit = self.rewindable()?;
        if self.recording.is_none()
            || !self.pending_commands.is_empty()
            || !self.screen.outbox.get_mut().is_empty()
            || !self.screen.replies.get_mut().is_empty()
            || self.screen.requested_pause.get().is_some()
            || self.screen.requested_scene.get_mut().is_some()
            || self.screen.requested_restore.get_mut().is_some()
        {
            return Err(Error::invalid(
                "mark",
                "finish queued screen commands and check that input retention is active",
            ));
        }
        if self.dev_link.as_ref().is_some_and(|link| {
            !link.actions.is_empty() || !link.pending_actions.is_empty() || link.picture.is_some()
        }) {
            return Err(Error::invalid(
                "mark",
                "finish the picture or release controls and step once before marking",
            ));
        }
        let tick = self.committed_tick();
        let digest = self.digest();
        self.start_bodies();
        let bodies = self.copy_bodies();
        let live = self.trace_live.as_mut().expect("checked solo session");
        live.mark = Some(Mark {
            tick,
            digest,
            observations: live.observations,
            tool_hold: self.screen.tool_hold,
            seconds: self.screen.seconds_f64,
            // These observations belong to the approach. The next commit
            // will take them, so retain the bounded pending prefix only.
            pending: self.screen_events.clone(),
            bodies,
        });
        Ok(
            json!({"mark":format!("{tick}-{digest:016x}"),"digest":format!("{digest:016x}"),"limit":limit}),
        )
    }

    pub(in crate::game) fn dev_rewind(&mut self, mark: Option<&str>) -> Result<Value> {
        let limit = self.rewindable()?;
        let &Mark {
            tick,
            digest,
            observations,
            tool_hold,
            seconds,
            ..
        } = self
            .trace_live
            .as_ref()
            .and_then(|live| live.mark.as_ref())
            .ok_or_else(|| {
                Error::invalid(
                    "rewind",
                    "mark a paused tick after the last launch or reload",
                )
            })?;
        if mark.is_some_and(|key| key != format!("{tick}-{digest:016x}")) {
            return Err(Error::invalid("rewind", "the paused mark changed"));
        }
        let span = self
            .committed_tick()
            .checked_sub(tick)
            .and_then(|ticks| usize::try_from(ticks).ok())
            .filter(|&ticks| ticks <= limit)
            .ok_or_else(|| Error::invalid("rewind", "the mark is outside the rewind window"))?;
        self.rewind(span)?;
        self.screen.tool_hold = tool_hold;
        self.screen.set_clock(seconds);
        let mark = self.trace_live.as_mut().and_then(|live| live.mark.take());
        let mark = mark.expect("checked mark");
        self.take_bodies(&mark.bodies);
        if let Some(link) = &mut self.dev_link {
            link.actions.clear();
            link.pending_actions.clear();
        }
        self.screen.outbox.get_mut().clear();
        self.screen.replies.get_mut().clear();
        self.screen.requested_pause.set(None);
        let live = self.trace_live.as_mut().expect("checked solo session");
        self.screen_events.clone_from(&mark.pending);
        live.mark = Some(mark);
        // A step can rotate the live recording across this mark. Restore
        // the prior segment when it contains ticks on the discarded branch.
        if live
            .previous
            .as_ref()
            .is_some_and(|run| run.0.ticks.last().is_some_and(|last| last.tick > tick))
        {
            self.recording = live.previous.take();
            if let Some(recording) = &mut self.recording {
                recording.truncate(tick);
            }
        }
        live.observations = observations;
        live.transfer = None;
        #[cfg(all(feature = "play", target_os = "macos"))]
        {
            live.kept = None;
            self.keep_run();
        }
        if self.committed_tick() != tick || self.digest() != digest {
            return Err(Error::invalid(
                "rewind",
                "restored world does not match the marked tick and digest",
            ));
        }
        Ok(json!({"digest":format!("{digest:016x}"),"rewound":span}))
    }

    /// This is distinct from a game author's TestGame::start_recording.
    /// The file writer (if requested) still receives every commit, unchanged.
    pub(in crate::game) fn retain_inputs(&mut self) -> Result {
        if self.recording.is_none() {
            self.start_recording()?;
        }
        self.trace_live = Some(Box::default());
        #[cfg(all(feature = "play", target_os = "macos"))]
        self.keep_run();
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
        let moved = self.moved_settings().ok();
        let next = self.take_reload_handoff().ok().map(|handoff| {
            Recording(RecordedRun {
                format: FORMAT,
                rules: self.rules_digest.expect("recording has rules").into(),
                start: None,
                image: Some(handoff.image),
                ended_at_reload: false,
                actions: self.authority.program.input.frame_layout(),
                restart: None,
                moved,
                initial_digest: self.digest(),
                tool_hold: self.screen.tool_hold,
                ticks: Vec::new(),
                cut_off: false,
            })
        });
        let live = self.trace_live.as_mut().expect("retaining");
        // A second rotation can evict the mark even within 120 ticks
        // under a flood of screen events. Never rewind into a trace gap.
        if let Some(mark) = &live.mark
            && let Some(previous) = &live.previous
            && previous
                .0
                .ticks
                .last()
                .is_some_and(|last| last.tick > mark.tick)
        {
            live.mark = None;
        }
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
        let run = Recording(self.retained_run(tick)?.into_owned());
        let mut report =
            self.inspect_loaded(|replay| replay.trace_report(run, tick, input, viewport))?;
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

    /// The retained run that holds the world at `from` and every commit after it through `tick`.
    /// `from` may be the root of a segment that has no commit yet, as just after a code reload.
    fn retained_span(&self, from: u64, tick: u64) -> Result<std::borrow::Cow<'_, RecordedRun>> {
        use std::borrow::Cow;
        let live = self.trace_live.as_ref().ok_or_else(unavailable)?;
        let last = |run: &RecordedRun| {
            run.ticks
                .last()
                .map_or(run.initial_tick(), |entry| entry.tick)
        };
        let current = self.recording.as_ref().map(|run| &run.0);
        let previous = live.previous.as_ref().map(|run| &run.0);
        if from > tick {
            return Err(invalid_tick(from));
        }
        if let Some(run) = [current, previous]
            .into_iter()
            .flatten()
            .find(|run| run.initial_tick() <= from && last(run) >= tick)
        {
            return Ok(Cow::Borrowed(run));
        }
        // The span crosses a rotation, so neither segment alone can replay it.
        if let (Some(previous), Some(current)) = (previous, current)
            && previous.initial_tick() <= from
            && last(previous) == current.initial_tick()
            && last(current) >= tick
        {
            let mut run = previous.clone();
            run.ticks.extend_from_slice(&current.ticks);
            return Ok(Cow::Owned(run));
        }
        Err(invalid_tick(
            if current.is_some_and(|run| last(run) < tick) {
                tick
            } else {
                from
            },
        ))
    }

    fn segment_text(&self, tick: u64, from: Option<u64>) -> Result<String> {
        let run = match from {
            Some(from) => self.retained_span(from, tick)?,
            None => self.retained_run(tick)?,
        };
        let text = serde_json::to_string(run.as_ref())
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
        from: Option<u64>,
    ) -> Result<Value> {
        let fresh = if offset == 0 {
            Some(self.segment_text(tick, from)?)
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
        let screen = super::super::trace::Screen::new(&replay.theme, [640, 480], Assets::default());
        let prepared = Prepared::new(&mut replay, input, screen?, 78, None, &mut |_| {}, None)?;
        assert_eq!(replay.committed_tick(), 77);
        assert_eq!(replay.authority.profile.as_ref().unwrap().work(), 0);
        let (observed, _) = prepared.finish(&mut replay)?;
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
    fn one_input_range_matches_detailed_ticks_across_a_segment_boundary() -> crate::Result {
        use crate::{RulesModule, prelude::*};
        use serde_json::json;

        #[derive(Actions)]
        struct Driving {
            #[bind(Key::Space)]
            go: Button,
        }

        fn read(_: Inputs<'_, Driving>) {}

        fn describe() -> Game {
            Game::new("Live input")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::active_assets",
                    Some("live"),
                    None,
                    (None, None, "thrum", None),
                ))
                .scene(|scene: &mut Scene| scene.rules(read))
        }

        let mut game = describe().test()?;
        game.retain_inputs()?;
        game.dev_entry = Some(describe);
        game.step()?;
        let root = game.digest();
        game.hold(Driving::GO);
        game.step()?;
        game.trace_live.as_mut().unwrap().observations = super::MAX_OBSERVATIONS;
        game.step_ticks(3)?;
        game.release(Driving::GO);
        game.step_ticks(2)?;
        let end = game.digest();
        assert_eq!(game.retained_range(), Some((1, 7)));
        let full = game.inspect_range(2, 6)?;
        assert_eq!(
            full["start"],
            json!({"tick":1,"digest":format!("{root:016x}")})
        );
        assert_eq!(full["last_tick"], 7);
        let mut expected = Vec::new();
        for (at, tick) in (2..=7).enumerate() {
            let one = game.inspect_input(tick, None, [320, 240])?;
            assert_eq!(one["digest"], full["digests"][at]);
            let actions = &one["routing"]["actions"];
            if !actions.as_array().unwrap().is_empty() {
                expected.push(json!({"at":at,"actions":actions}));
            }
        }
        assert_eq!(full["changes"], json!(expected));
        assert_eq!(
            expected
                .iter()
                .map(|row| row["at"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [0, 1, 4, 5]
        );
        // A query starting mid-hold must carry its initial state even if
        // there are no transitions before the end of the requested span.
        let held = game.inspect_range(4, 2)?;
        let map = expected[0]["actions"][0]["path"].as_str().unwrap();
        assert_eq!(held["initial"][map]["go"]["held"], true);
        assert_eq!(held["changes"], json!([]));
        assert_eq!(
            game.inspect_range(7, 1)?["digests"],
            json!([format!("{end:016x}")])
        );
        for (tick, ticks) in [(0, 1), (2, 0), (1, 121), (2, 7), (u64::MAX, 2)] {
            assert_eq!(game.inspect_range(tick, ticks).unwrap_err().code(), "T0901");
        }
        assert_eq!(game.committed_tick(), 7);
        assert_eq!(game.digest(), end);
        game.step_ticks(113)?;
        let long = game.inspect_range(1, 120)?;
        assert_eq!(long["digests"].as_array().unwrap().len(), 120);
        assert_eq!(long["digests"][119], format!("{:016x}", game.digest()));
        assert!(game.inspect_range(1, 121).is_err());
        let before = game.digest();
        let segment = game.trace_live.as_mut().unwrap().previous.as_mut().unwrap();
        segment.0.ticks[0].digest ^= 1;
        assert!(game.inspect_range(2, 6).is_err());
        assert_eq!(game.digest(), before);
        Ok(())
    }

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
        let range = game.inspect_range(1, 3)?;
        assert_eq!(range["digests"][2], report["digest"]);
        assert_eq!(before, game.digest());
        assert_eq!(game.committed_tick(), 3);
        Ok(())
    }
}

#[cfg(test)]
mod retention {
    #[test]
    fn a_paused_mark_restores_the_same_branch_across_recording_rotation() -> crate::Result {
        use crate::{Game, RulesModule, Scene};
        let game = || {
            Game::new("Time")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::retention",
                    Some("time"),
                    None,
                    (None, None, "thrum", None),
                ))
                .scene(|_: &mut Scene| {})
        };
        let mut live = game().test()?;
        live.retain_inputs()?;
        assert!(live.dev_mark().is_err());
        live.pause();
        live.step()?;
        assert!(live.dev_rewind(None).is_err());
        live.screen.requested_pause.set(Some(false));
        assert!(live.dev_mark().is_err());
        live.screen.requested_pause.set(None);
        live.observe_input(|| crate::game::screen_events::ScreenEvent::Hover([1., 2.]));
        live.screen.set_clock(4.5);
        let mark = live.dev_mark()?;
        let before = live.digest();
        live.trace_live.as_mut().unwrap().observations = super::MAX_OBSERVATIONS;
        live.step_ticks(3)?;
        let after = live.digest();
        live.screen.set_clock(4.75);
        live.observe_input(|| crate::game::screen_events::ScreenEvent::Hover([3., 4.]));
        assert!(live.dev_rewind(Some("another mark")).is_err());
        assert_eq!(live.digest(), after);
        assert_eq!(live.dev_rewind(mark["mark"].as_str())?["rewound"], 3);
        assert_eq!(live.retained_range(), Some((1, 1)));
        assert_eq!(live.screen_events.len(), 1);
        assert_eq!(
            live.screen_events[0].event,
            crate::game::screen_events::ScreenEvent::Hover([1., 2.])
        );
        assert_eq!(live.digest(), before);
        // What moves by the screen's clock is where it was, and a save leaves it there.
        assert_eq!(live.screen.seconds_f64, 4.5);
        let (next, _) = game().start_for_reload(live.take_reload_handoff()?)?;
        assert_eq!(next.screen.seconds_f64, 4.5);
        assert!(live.recording_fragment(2, 0, None).is_err());
        live.step_ticks(3)?;
        assert_eq!(live.digest(), after);
        let run = live.finish_recording().unwrap();
        assert_eq!(game().play_run(run)?.digest(), after);
        Ok(())
    }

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
        replay.prepare_trace(0, 1, None, [640, 480], false)?;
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
        // The plate of the button in focus, and each letter on it.
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b);
        assert_eq!(changed.count(), 1 + "Pick".len());
        Ok(())
    }

    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    #[test]
    fn a_turn_replays_from_its_own_start_at_a_root_and_across_a_rotation() -> crate::Result {
        use crate::{Game, Recording, RulesModule, Scene, game::assets::Assets};
        fn room() -> Game {
            under("room")
        }
        fn under(rules: &'static str) -> Game {
            Game::new("Turn")
                .add(RulesModule::declared(
                    module_path!(),
                    "crate::game::recording::live::retention",
                    Some(rules),
                    None,
                    (None, None, "thrum", None),
                ))
                .scene(|_: &mut Scene| {})
        }
        let export = |game: &mut crate::TestGame, from: u64, tick: u64| -> crate::Result<_> {
            let reply = game.recording_fragment(tick, 0, Some(from))?;
            assert_eq!(reply["complete"], true);
            Recording::from_bytes(reply["fragment"].as_str().expect("fragment").as_bytes())
        };
        let digests = |replay: &mut crate::TestGame, tick| -> crate::Result<_> {
            replay.park_trace(Assets::default());
            let reply = replay.prepare_trace(0, tick, None, [64, 48], true)?;
            Ok(reply["digests"].as_array().expect("digests").len())
        };
        let mut old = room().test()?;
        old.step_ticks(2)?;
        let (mut game, ..) = room().__start_for_reload(&old.__take_reload_handoff()?)?;
        game.retain_inputs()?;
        // Nothing has committed since the reload, and the world is still there to keep.
        let still = game.__take_reload_handoff()?;
        assert!(game.recording_fragment(2, 0, None).is_err());
        let run = export(&mut game, 2, 2)?.__starting_from(&still)?;
        assert_eq!(run.digests().count(), 1);
        let text = serde_json::to_vec(&run.0).expect("recording");
        let mut changed = under("changed").open_recording(Recording::from_bytes(&text)?)?;
        let refused = digests(&mut changed, 2)
            .expect_err("other rules")
            .to_string();
        assert!(
            refused.contains("recorded under the rule set room"),
            "{refused}"
        );
        assert_eq!(
            room()
                .play_run(Recording::from_bytes(&text)?)?
                .committed_tick(),
            2
        );
        let mut replay = room().open_recording(run)?;
        assert_eq!(digests(&mut replay, 2)?, 1);
        assert_eq!(replay.digest(), game.digest());
        assert!(replay.commit_trace().is_err());

        game.step()?;
        let start = game.__take_reload_handoff()?;
        game.trace_live.as_mut().expect("retaining").observations = super::MAX_OBSERVATIONS;
        game.step_ticks(3)?;
        assert_eq!(game.recording.as_ref().expect("segment").first_tick(), 4);
        let run = export(&mut game, 3, 6)?.__starting_from(&start)?;
        assert_eq!(
            run.digests().map(|(tick, _)| tick).collect::<Vec<_>>(),
            [3, 4, 5, 6]
        );
        let mut replay = room().open_recording(run)?;
        assert_eq!(digests(&mut replay, 6)?, 3);
        replay.commit_trace()?;
        assert_eq!(replay.digest(), game.digest());
        assert!(replay.prepare_trace(0, 6, None, [64, 48], true).is_err());

        // One session goes on from tick to tick, and never back.
        let mut replay =
            room().open_recording(export(&mut game, 3, 6)?.__starting_from(&start)?)?;
        let run: std::collections::BTreeMap<_, _> = export(&mut game, 3, 6)?
            .__starting_from(&start)?
            .digests()
            .collect();
        assert_eq!(digests(&mut replay, 4)?, 1);
        replay.commit_trace()?;
        for tick in [5, 6] {
            replay.prepare_trace(0, tick, None, [64, 48], true)?;
            replay.commit_trace()?;
            assert_eq!(replay.digest(), run[&tick]);
        }
        let back = replay.prepare_trace(0, 5, None, [64, 48], true);
        assert!(back.is_err_and(|why| why.code() == "T0901"));
        assert!(export(&mut game, 1, 6).is_err());
        assert!(export(&mut game, 3, 7).is_err());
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
        let reply = game.recording_fragment(3, 0, None)?;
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
