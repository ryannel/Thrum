//! Reconstruct local presentation independently of authoritative tick admission.
mod picture;
mod probe;
mod solids;
use super::{Game, Playback, Recording, TestGame, TickInputs, verify};
use crate::game::assets::Assets;
use crate::{
    Error, Result,
    game::{
        play::hosted::interface::{Display, trace::Painted},
        screen_events::{Observation, ScreenEvent as Raw},
    },
    runtime::{PauseAsk, PauseRequest},
    scene::RuleTrace,
};
pub(super) use picture::changes;
use serde_json::{Value, json};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

/// How often a replay to a traced tick reports the tick it has reached.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

pub(in crate::game) struct Screen {
    assets: Assets,
    display: Display,
    extent: [u32; 2],
    endpoint: Option<[u32; 2]>,
    drew: bool,
    recorded_draws: bool,
    draft: Option<Painted>,
    submitted: Option<Painted>,
    now: Duration,
    routes: Vec<Value>,
}

fn invalid_tick(tick: u64) -> Error {
    Error::refused(
        "T0901",
        format!("tick {tick}"),
        "outside the committed recording",
        "Select a committed tick after the recording root.",
    )
}

/// A tick the recording does not hold. Its first tick is the root the replay starts from, so the
/// ticks a trace can commit run from the one after it to its last.
fn outside_recording(tick: u64, first: u64, last: u64) -> Error {
    let range = if last > first {
        format!("; a trace can commit ticks {} to {last}", first + 1)
    } else {
        String::new()
    };
    Error::refused(
        "T0901",
        format!("tick {tick}"),
        format!(
            "outside the committed recording, whose first tick is {first} and last is {last}{range}"
        ),
        "Choose a tick after the recording's first tick and no later than its last.",
    )
}

/// A recording made under other rules: a replay reproduces digests only under the rules that
/// made it.
pub(super) fn other_rules(recorded: &str, current: &str) -> Error {
    Error::refused(
        "T0902",
        "recording",
        format!(
            "it was recorded under the rule set {recorded}, and this game's rule set is {current}"
        ),
        "Record the run again under these rules, or replay its inputs under the new rules with \
         play_recording in a test.",
    )
}

pub(super) fn incompatible() -> Error {
    Error::refused(
        "T0902",
        "recording",
        "incompatible rules digest",
        "Trace with the matching game build.",
    )
}

/// A tick this replay reached and the digest it computed there.
fn reached(game: &TestGame) -> Value {
    json!({"tick":game.committed_tick(),"digest":format!("{:016x}",game.digest())})
}

fn prepared_reply(game: &TestGame, digests: Option<Vec<Value>>) -> Value {
    let mut reply = reached(game);
    if let Some(digests) = digests {
        reply["digests"] = digests.into();
    }
    reply
}

impl Game {
    /// Explain a recorded tick as JSON. An unmatched probe replaces the local
    /// device sample in an isolated replay. The original recording is unchanged.
    ///
    /// ```
    /// fn inspect(game: thrum::Game, run: thrum::Recording) -> thrum::Result<String> {
    ///     game.trace_input(run, 1, Some("key:Space"), [960, 540])
    /// }
    /// ```
    /// # Errors
    /// The recording, requested tick, viewport or probe is invalid, or the game refused the step.
    pub fn trace_input(
        self,
        run: Recording,
        tick: u64,
        input: Option<&str>,
        viewport: [u32; 2],
    ) -> Result<String> {
        let report = self.trace_report(run, tick, input, viewport)?;
        Ok(report.to_string())
    }

    pub(in crate::game) fn trace_report(
        self,
        run: Recording,
        tick: u64,
        input: Option<&str>,
        viewport: [u32; 2],
    ) -> Result<Value> {
        let current = self.__rules_digest().unwrap_or("unchecked");
        if current != run.0.rules {
            return Err(other_rules(&run.0.rules, current));
        }
        if !run.0.ticks.iter().any(|entry| entry.tick == tick) {
            let last = run
                .0
                .ticks
                .last()
                .map_or(run.0.initial_tick(), |entry| entry.tick);
            return Err(outside_recording(tick, run.0.initial_tick(), last));
        }
        let assets = self
            .description
            .rules_module
            .map(Assets::load)
            .transpose()?
            .unwrap_or_default();
        let mut game = self.open_recording(run)?;
        let replay = game.playback.take().ok_or_else(|| invalid_tick(tick))?;
        let screen = Screen::new(&game.theme, viewport, assets)?;
        let prepared = Prepared::new(&mut game, replay, screen, tick, input, &mut |_| {}, None)?;
        Ok(prepared.finish(&mut game)?.0)
    }
}

/// A trace pauses here for an optional submission of T - 1. The input and
/// original digest belong to the same entry in the ordinary D1 replay.
pub(in crate::game) struct Prepared {
    screen: Screen,
    input: TickInputs,
    expected: u64,
    tool_hold: Option<bool>,
    events: Vec<Observation>,
    split: usize,
    probe: Option<Vec<Raw>>,
    before: Value,
    /// What follows the tick, for a session that goes on to a later one.
    rest: Playback,
}

/// A replay stopped after a tick it has committed.
pub(in crate::game) struct Stopped {
    screen: Screen,
    /// The inputs of that tick and what follows it. A tick with an input of its own put in, and a
    /// recording with no commit, have nothing after them.
    rest: Option<(TickInputs, Playback)>,
}

/// Tidy what one replayed tick leaves for the next.
fn after_tick(game: &mut TestGame, admitted: &TickInputs) {
    game.sampler.resume(&game.authority.state.input);
    if !game.authority.state.paused() || admitted.time_step {
        game.screen.input.finish_tick();
    }
    if game
        .screen
        .outbox
        .get_mut()
        .front()
        .is_some_and(|m| admitted.frames[m.player.seat()].fresh())
    {
        game.screen.outbox.get_mut().pop_front();
    }
    game.screen.replies.get_mut().clear();
    game.inputs.pause.clear();
}

impl Prepared {
    /// Commit the tick and explain it. The replay stops there, and can go on.
    pub(in crate::game) fn finish(mut self, game: &mut TestGame) -> Result<(Value, Stopped)> {
        let (report, said) = crate::fault::said::kept(|| {
            self.screen.target(
                game,
                &mut self.input,
                (self.expected, self.tool_hold),
                &self.events[self.split..],
                self.probe.as_deref(),
                &self.before,
            )
        });
        let mut report = report?;
        if !said.is_empty() {
            report["log"] = json!(said);
        }
        let rest = self.probe.is_none().then_some((self.input, self.rest));
        let screen = self.screen;
        Ok((report, Stopped { screen, rest }))
    }

    /// Bring the replay to the tick before this one. It says again what was said before, to nobody.
    pub(in crate::game) fn new(
        game: &mut TestGame,
        replay: Playback,
        screen: Screen,
        tick: u64,
        input: Option<&str>,
        progress: &mut dyn FnMut(u64),
        digests: Option<&mut Vec<Value>>,
    ) -> Result<Self> {
        crate::fault::said::quietly(|| {
            Self::reach(game, replay, screen, tick, input, progress, digests)
        })
    }

    fn reach(
        game: &mut TestGame,
        mut replay: Playback,
        mut screen: Screen,
        tick: u64,
        input: Option<&str>,
        progress: &mut dyn FnMut(u64),
        mut digests: Option<&mut Vec<Value>>,
    ) -> Result<Self> {
        if !replay.compare {
            return Err(other_rules(
                &replay.rules,
                game.rules_digest.unwrap_or("unchecked"),
            ));
        }
        let first = replay.first.max(game.committed_tick());
        if !(first < tick && tick <= replay.last) {
            return Err(outside_recording(tick, first, replay.last));
        }
        let viewport = screen.extent;
        let probe = input.map(|s| probe::parse(s, viewport)).transpose()?;
        game.screen()
            .touch_viewport(viewport.map(|n| n as f32), [0.0; 4]);
        // However long the replay takes, the tool hears the tick it has reached at this interval,
        // and gives up only on a silence.
        let mut reported = Instant::now();
        while let Some(entry) = replay.remaining.next() {
            if reported.elapsed() >= PROGRESS_INTERVAL {
                progress(game.committed_tick());
                reported = Instant::now();
            }
            if game.committed_tick().checked_add(1) != Some(entry.tick) {
                return Err(invalid_tick(entry.tick));
            }
            let admitted = entry.input.decode(game)?;
            if entry.tick == tick {
                let events = entry.screen_events;
                // Replay the historical viewport changes through the prefix.
                // At the queried tick both CPU projection and the submitted
                // images share the requested physical viewport.
                screen.endpoint = Some(viewport);
                if screen.extent != viewport {
                    screen.extent = viewport;
                    screen.set_touch_metrics(game);
                }
                let split = screen.before(game, &events)?;
                return Ok(Prepared {
                    before: screen.snapshot(game),
                    screen,
                    input: admitted,
                    expected: entry.digest,
                    tool_hold: entry.tool_hold,
                    events,
                    split,
                    probe,
                    rest: replay,
                });
            }
            screen.events(game, &entry.screen_events, false, None)?;
            game.step_admitted(&admitted)?;
            game.screen.tool_hold = entry.tool_hold;
            verify(game, true, entry.tick, entry.digest)?;
            if let Some(digests) = &mut digests {
                digests.push(reached(game));
            }
            after_tick(game, &admitted);
        }
        Err(invalid_tick(tick))
    }
}

impl Screen {
    pub(in crate::game) fn new(
        theme: &crate::Theme,
        extent: [u32; 2],
        assets: Assets,
    ) -> Result<Self> {
        if !extent.iter().all(|n| (1..=16384).contains(n)) {
            return Err(probe::bad());
        }
        Ok(Self {
            assets,
            display: Display::replay(theme)?,
            extent,
            endpoint: None,
            drew: false,
            recorded_draws: false,
            draft: None,
            submitted: None,
            now: Duration::ZERO,
            routes: Vec::new(),
        })
    }

    fn set_touch_metrics(&self, game: &mut TestGame) {
        let (size, insets) = self.display.touch_metrics(self.extent);
        game.screen().touch_viewport(size, insets);
    }

    fn draw(&mut self, game: &mut TestGame, dt: f32, alpha: Option<f32>) -> Result {
        if !game.publish_screen_page() {
            return Err(Error::invalid("trace", "missing publication"));
        }
        game.draw_sample(dt, alpha, Some(self.extent.map(|v| v as f32)))?;
        self.drew = true;
        self.draft = Some(self.display.draw_layout(game, self.extent, false)?);
        Ok(())
    }

    fn picture(&mut self, game: &mut TestGame) -> Result {
        // The trace's own picture has no screen time. In a recording with
        // pictures of its own the rig stays where the last one left it, so the
        // report shows only what the tick moved; with none, it is on target.
        game.screen.keep_camera = self.recorded_draws;
        self.draw(game, 0.0, Some(1.0))?;
        self.submit(game, true);
        Ok(())
    }

    fn submit(&mut self, game: &mut TestGame, full: bool) {
        if full {
            game.screen().__picture_submitted();
        } else {
            // TestScreen::advance publishes controls without starting burst lifetimes.
            game.submit_screen_interface();
        }
        self.display.submit_layout(game, self.now);
        if let Some(paint) = self.draft.take() {
            self.submitted = Some(paint);
        }
    }

    fn events(
        &mut self,
        game: &mut TestGame,
        events: &[Observation],
        observe: bool,
        selected: Option<&Raw>,
    ) -> Result {
        for event in events {
            self.now = Duration::try_from_secs_f64(event.time).map_err(|_| probe::bad())?;
            game.replay_hands_of(event.place.min(crate::player::SEAT_COUNT - 1));
            match &event.event {
                Raw::Draw {
                    dt,
                    alpha,
                    viewport,
                    layout,
                } => {
                    if let Some(size) = viewport {
                        self.resize(*size)?;
                    }
                    if let Some(m) = layout
                        && (!(1..=3).contains(&m.scale)
                            || m.insets.iter().any(|v| !(0.0..=16384.0).contains(v)))
                    {
                        return Err(probe::bad());
                    }
                    if viewport.is_some() || layout.is_some() {
                        self.display.replay_layout(self.extent, *layout);
                        self.set_touch_metrics(game);
                    }
                    self.recorded_draws = true;
                    self.draw(game, *dt, *alpha)?;
                }
                Raw::Queued { .. } => {}
                Raw::Submit => self.submit(game, true),
                Raw::SubmitInterface => self.submit(game, false),
                Raw::Viewport(size, insets) => {
                    self.resize(*size)?;
                    game.screen()
                        .touch_viewport(self.extent.map(|v| v as f32), *insets);
                }
                raw => {
                    let observe =
                        observe && selected.is_none_or(|first| probe::same_contact(first, raw));
                    let mask = selected.and_then(probe::pad_mask);
                    let routes = game.pressed_by_player(|game| {
                        self.display
                            .route_recorded(game, raw, self.now, observe, mask)
                    });
                    self.routes.extend(routes?);
                }
            }
        }
        if !observe && !events.is_empty() {
            Self::clear_requests(game);
        }
        Ok(())
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "finite viewport bounded before conversion"
    )]
    fn resize(&mut self, size: [f32; 2]) -> Result {
        if !size.iter().all(|n| (1.0..=16384.0).contains(n)) {
            return Err(probe::bad());
        }
        self.extent = self.endpoint.unwrap_or_else(|| size.map(|v| v as u32));
        Ok(())
    }

    // The test speaker and pad collect one-shot requests until read.
    // Only voices still playing are part of the before picture.
    fn clear_requests(game: &mut TestGame) {
        drop(game.screen.speaker.get_mut().take_played());
        crate::frame::pad::clear_pulses(&game.screen.input.remap);
    }

    fn before(&mut self, game: &mut TestGame, events: &[Observation]) -> Result<usize> {
        let split = events
            .iter()
            .position(|o| {
                !matches!(
                    o.event,
                    Raw::Draw { .. }
                        | Raw::Submit
                        | Raw::SubmitInterface
                        | Raw::Viewport(..)
                        | Raw::Queued { .. }
                )
            })
            .unwrap_or(events.len());
        self.events(game, &events[..split], false, None)?;
        // The last submission may be several ticks old. Running an extra
        // handler here would make a discarded modal interactive. A headless
        // recording has no such submission, so build its initial interface.
        if !self.drew {
            self.picture(game)?;
            Self::clear_requests(game);
        } else if self
            .submitted
            .as_ref()
            .is_some_and(|paint| paint.list.extent != self.extent)
        {
            self.draft = None;
            self.submitted = Some(self.display.draw_layout(game, self.extent, true)?);
            self.display.submit_layout(game, self.now);
        }
        Ok(split)
    }

    fn target(
        &mut self,
        game: &mut TestGame,
        input: &mut TickInputs,
        (expected, tool_hold): (u64, Option<bool>),
        recorded: &[Observation],
        probe: Option<&[Raw]>,
        before: &Value,
    ) -> Result<Value> {
        game.screen.trace = Some(Box::default());
        let own = game.screen.tool_hold;
        let selected =
            probe.and_then(|p| probe::select(p, recorded, game.screen.input.pad.reading.buttons));
        let injected = probe.is_some() && selected.is_none();
        if !injected {
            self.events(game, recorded, true, selected)?;
        }
        let source = if injected {
            let prior_replies = probe::replace_outputs(game, input, recorded)?;
            let captured = [Raw::Captured(true)];
            let events = if matches!(
                probe,
                Some([
                    Raw::Down(crate::game::screen_events::Contact::Pointer(0), _),
                    ..
                ])
            ) && game.capture_request() == Some(crate::PointerCapture::Acquire)
            {
                captured.as_slice()
            } else {
                probe.unwrap_or_default()
            };
            game.replay_hands_of(0);
            for event in events {
                let combined = probe::with_held(event, game.screen.input.pad.raw);
                let press = combined.as_ref().unwrap_or(event);
                let mask = probe::pad_mask(event);
                let routes = game.pressed_by_player(|game| {
                    self.display
                        .route_recorded(game, press, self.now, true, mask)
                });
                self.routes.extend(routes?);
            }
            self.picture(game)?;
            Self::inject(game, input, prior_replies);
            "probe"
        } else if recorded.is_empty() {
            "admitted_recording"
        } else {
            "screen_events"
        };
        let handlers = game
            .screen
            .trace
            .take()
            .expect("frame trace")
            .into_inner()
            .expect("frame trace");
        let commands = input
            .commands
            .iter()
            .map(|m| json!({"seat":m.player.seat(),"type":m.name(),"fields":m.value.read_fields()}))
            .collect::<Vec<_>>();
        let mut replies=input.replies.iter().map(|r|{
            use crate::Data;
            json!({"seat":r.player.seat(),"offer":r.key().1.dev_read(),"choice":r.choice().read_fields(),
                "choice_key":self.routes.iter().rev().find(|row| row["disposition"]=="activated").map(|row|&row["choice_key"])})
        }).collect::<Vec<_>>();
        // While a tool holds the clock, the switch that the tick admits is the tool's, and what the
        // screen asked for moved only the game's own.
        let now = game.screen.tool_hold;
        let tools = own.or(tool_hold).is_some();
        let asked =
            |request: &&PauseRequest| !(tools && matches!(request.ask, PauseAsk::Switch(_)));
        let moved = own.zip(now).filter(|(own, now)| own != now);
        let pause: Vec<_> = moved
            .map(|(_, on)| PauseRequest {
                player: crate::Player::FIRST,
                ask: PauseAsk::Switch(on),
            })
            .into_iter()
            .chain(input.pause.iter().filter(asked).copied())
            .map(PauseRequest::describe)
            .collect();
        let previous = game.authority.state.input.trace_fields();
        let mut trace = Box::<RuleTrace>::default();
        trace.previous = previous;
        game.candidate.trace = Some(trace);
        let tick = game.committed_tick() + 1;
        game.step_admitted(input)?;
        // A probe's own press stands instead of the one recorded.
        game.screen.tool_hold = tool_hold.map(|on| now.filter(|_| injected).unwrap_or(on));
        if !injected {
            verify(game, true, tick, expected)?;
        }
        let mut trace = game.candidate.trace.take().expect("rule observation");
        if probe.is_some() || !self.routes.is_empty() {
            self.match_readers(&mut trace.rows);
        }
        let waiting = game.authority.state.offers.pending_answers();
        for (row, offered) in replies.iter_mut().zip(&input.replies) {
            row["state"] = json!(if waiting.contains(offered) {
                "waiting"
            } else {
                "immediate"
            });
        }
        let actions = changes(&trace.previous, &trace.actions);
        self.picture(game)?;
        let after = self.snapshot(game);
        Ok(json!({
            "profile_work":game.authority.profile.as_ref().map_or(0,crate::dev::Profile::work),
            "tick":tick,"digest":format!("{:016x}",game.digest()),"recorded_digest":format!("{expected:016x}"),
            "routing":{"source":source,"events":self.routes,"handlers":handlers,"commands":commands,"replies":replies,
                "pause":(!pause.is_empty()).then_some(pause),"scene":input.scene.as_ref().map(|s|s.name()),"actions":actions},
            "rules":trace.rows,"screen":{"fraction":1.0,"extent":self.extent,"changes":changes(before,&after)}
        }))
    }

    // A parameter reads an entire typed action map. Expose which of its fields
    // the selected physical contact can drive, without claiming Rust field access.
    fn match_readers(&self, rows: &mut [Value]) {
        for row in rows {
            for read in row["reads"].as_array_mut().expect("read list") {
                if read["map"].is_null() {
                    continue;
                }
                let fields = self
                    .routes
                    .iter()
                    .filter(|event| event["sampling"] == "sampled")
                    .flat_map(|event| event["bindings"].as_array().into_iter().flatten())
                    .filter(|binding| {
                        read["seat"] == 0
                            && read["map"] == binding["map"]
                            && binding["enabled"] == true
                    })
                    .filter_map(|binding| binding["field"].as_str())
                    .collect::<std::collections::BTreeSet<_>>();
                read["bound_fields"] = json!(fields);
            }
        }
    }

    fn inject(game: &mut TestGame, input: &mut TickInputs, prior_replies: usize) {
        if game.screen.input.physical
            && (input.time_step
                || !game
                    .authority
                    .state
                    .paused_after(if game.inputs.pause.is_empty() {
                        &input.pause
                    } else {
                        &game.inputs.pause
                    }))
        {
            let first = game.first_here();
            game.sampler.poll_devices(first, &game.screen.input);
            input.frames[first.seat()] = game.sampler.frames(&game.input_roster())[first.seat()];
        }
        if let Some(command) = game.screen.outbox.get_mut().pop_front()
            && input.frames[command.player.seat()].fresh()
        {
            input.commands.push(command);
        }
        input.replies.extend(
            game.screen
                .replies
                .get_mut()
                .iter()
                .skip(prior_replies)
                .cloned(),
        );
        if !game.inputs.pause.is_empty() {
            input.pause.clone_from(&game.inputs.pause);
        }
        if let Some(scene) = game.screen.requested_scene.get_mut().take() {
            input.scene = Some(scene);
        }
    }
}

impl crate::TestSetup {
    /// Trace a recorded input with this test setup's in-memory content fixtures.
    ///
    /// ```
    /// fn inspect(setup: thrum::TestSetup, run: thrum::Recording) -> thrum::Result<String> {
    ///     setup.trace_input(run, 1, None, [640, 480])
    /// }
    /// ```
    /// # Errors
    /// The game cannot replay the recording or the tick or probe is invalid.
    pub fn trace_input(
        self,
        run: Recording,
        tick: u64,
        input: Option<&str>,
        viewport: [u32; 2],
    ) -> Result<String> {
        self.game.trace_input(run, tick, input, viewport)
    }
}

pub(in crate::game) enum Session {
    Waiting(Box<(Option<Playback>, Assets)>),
    Before(Box<Prepared>),
    /// The replay stands still after a tick. `None` when it could not get there.
    Frozen(Option<Box<Stopped>>),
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
    pub(in crate::game) fn trace_paint(&self) -> Option<&thrum_ui::PaintList> {
        match self.trace_session.as_ref()? {
            Session::Before(query) => Some(&query.screen.submitted.as_ref()?.list),
            Session::Frozen(stopped) => Some(&stopped.as_ref()?.screen.submitted.as_ref()?.list),
            Session::Waiting(_) => None,
        }
    }

    /// The display that laid out [`Self::trace_paint`].
    pub(in crate::game) fn trace_display(&self) -> Option<&Display> {
        match self.trace_session.as_ref()? {
            Session::Before(query) => Some(&query.screen.display),
            Session::Frozen(stopped) => Some(&stopped.as_ref()?.screen.display),
            Session::Waiting(_) => None,
        }
    }

    /// Keep a private replay stopped before the first tick. Neither the host
    /// clock nor the launcher's ordinary pause command may commit it.
    pub(in crate::game) fn park_trace(&mut self, assets: Assets) {
        self.trace_session = Some(Session::Waiting(Box::new((self.playback.take(), assets))));
        self.replay_finished = true;
    }

    /// Replay to the tick before `tick`, telling the tool on request `id` the tick reached as it
    /// goes. A replay that has committed a tick goes on from there, in the viewport it began with.
    pub(in crate::game) fn prepare_trace(
        &mut self,
        id: u64,
        tick: u64,
        input: Option<&str>,
        viewport: [u32; 2],
        digests: bool,
    ) -> Result<Value> {
        let session = self.trace_session.replace(Session::Frozen(None));
        let mut computed = digests.then(|| vec![reached(self)]);
        let (replay, mut screen) = match session {
            Some(Session::Waiting(waiting)) => {
                let (replay, assets) = *waiting;
                let replay = replay.ok_or_else(|| invalid_tick(tick))?;
                (replay, Screen::new(&self.theme, viewport, assets)?)
            }
            Some(Session::Frozen(Some(stopped))) if stopped.rest.is_some() => {
                let Stopped { mut screen, rest } = *stopped;
                let (admitted, replay) = rest.ok_or_else(unavailable)?;
                after_tick(self, &admitted);
                Screen::clear_requests(self);
                screen.routes.clear();
                (replay, screen)
            }
            session => {
                self.trace_session = session;
                return Err(unavailable());
            }
        };
        // A recording with no commit holds one picture, the world at its root.
        if replay.first == replay.last && tick == replay.first && input.is_none() {
            if !replay.compare {
                return Err(other_rules(
                    &replay.rules,
                    self.rules_digest.unwrap_or("unchecked"),
                ));
            }
            screen.endpoint = Some(viewport);
            screen.set_touch_metrics(self);
            screen.before(self, &[])?;
            let stopped = Stopped { screen, rest: None };
            self.trace_session = Some(Session::Frozen(Some(Box::new(stopped))));
            return Ok(prepared_reply(self, computed));
        }
        let mut link = self.dev_link.take();
        let prepared = Prepared::new(
            self,
            replay,
            screen,
            tick,
            input,
            &mut |reached| {
                if let Some(link) = &mut link {
                    link.send(&json!({"id": id, "tick": reached, "progress": {"tick": reached, "asked": tick}}));
                    link.flush();
                }
            },
            computed.as_mut(),
        );
        self.dev_link = link;
        let prepared = prepared?;
        self.trace_session = Some(Session::Before(Box::new(prepared)));
        Ok(prepared_reply(self, computed))
    }

    pub(in crate::game) fn commit_trace(&mut self) -> Result<Value> {
        let session = self.trace_session.replace(Session::Frozen(None));
        let Some(Session::Before(prepared)) = session else {
            self.trace_session = session;
            return Err(unavailable());
        };
        let (report, stopped) = prepared.finish(self)?;
        self.trace_session = Some(Session::Frozen(Some(Box::new(stopped))));
        Ok(report)
    }
}
