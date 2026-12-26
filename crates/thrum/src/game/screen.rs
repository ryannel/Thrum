use crate::{Frame, Key, PointerCapture, Result, Seconds, frame::events::EventRing};

use crate::data::Stored;

use super::{
    TestGame,
    screen_events::{Contact, ScreenEvent as Raw},
};
use crate::frame::{
    standing::{Source, Standing},
    ui::{Interface, TestActivation, TestTarget},
};

#[derive(Clone)]
pub(super) struct SceneView {
    pub(super) shader: Option<crate::ShaderAsset>,
    pub(super) camera: crate::Camera2d,
    pub(super) camera3d: Option<crate::Camera3d>,
    /// Whether the scene names its `Camera3d` or a frame function aims it. A 3D game shows any
    /// other scene over the sky.
    pub(super) aimed: bool,
    pub(super) sky: crate::Sky,
    pub(super) ground: Option<crate::Ground>,
    pub(super) acoustics: crate::Acoustics,
    pub(super) lens: Option<(crate::Lens, crate::frame::lens::Glass)>,
    pub(super) music: Option<crate::MusicAsset>,
    pub(super) background: crate::Color,
    pub(super) context: crate::InputContext,
    pub(super) lighting: Option<crate::Lighting2d>,
    /// Somebody plays here. Any pad works a scene that is all menus.
    pub(super) players: bool,
    pub(super) max_particles: usize,
    pub(super) has_max_particles: bool,
    pub(super) label: &'static str,
    /// The models it names, and the scenes its screen may ask for.
    pub(super) models: Vec<crate::ModelAsset>,
    pub(super) leads: Vec<usize>,
}

/// The ticks between two pictures of a display that shows fifteen a second.
#[cfg(all(
    feature = "dev",
    feature = "play",
    any(target_os = "macos", target_arch = "wasm32")
))]
pub(super) const MOST_UNSEEN: u32 = 4;

/// The pictures that build one up after a jump, for an agent that waits for it. Of the pixels of the
/// `3d` and `first-person` templates and of `examples/dale`, 1.1%, 0.9% and 0.1% are then more than 12
/// display codes from the same view after 300 pictures; 80 pictures leave 0.2%, 0.1% and none, and
/// take ten times as long (M3 Max, 24 December 2026). A paused game goes on building meanwhile, so
/// asking again later shows it finished.
#[cfg(all(
    feature = "dev",
    feature = "play",
    any(target_os = "macos", target_arch = "wasm32")
))]
const BUILT_UP: u32 = 8;

impl SceneView {
    /// How high level ground lies, or none where there are hills or nothing.
    pub(super) fn floor(&self) -> Option<f32> {
        self.ground.as_ref()?.level().map(|_| 0.0)
    }

    /// Give the screen what this scene starts with.
    fn start(&self, screen: &mut crate::frame::ScreenState, viewport: Option<[f32; 2]>) {
        let mut camera = self.camera;
        if let Some(viewport) = viewport {
            camera.observe_viewport(viewport);
        }
        screen.set_value(camera);
        screen.set_value(self.lighting.unwrap_or_default());
        if let Some(camera) = self.camera3d {
            screen.set_value(camera);
            screen.set_value(self.sky);
            screen.set_value(self.acoustics.clone());
            screen.set_value(self.lens.map_or_else(crate::Lens::clean, |(lens, _)| lens));
        }
        screen.speaker.get_mut().drop_travelling();
        let looks = screen.looks.get_mut();
        looks.particles = None;
        looks.drawn3d = None;
        looks.models.still();
        // A shader's values are this screen's, and a scene entered again starts at zero.
        if screen.with_value::<crate::ShaderInputs, _>(|slot| slot.is_some()) {
            screen.set_value(crate::ShaderInputs::default());
        }
        if let Some(track) = self.music {
            let mut music =
                screen.with_value::<crate::Music, _>(|music| music.cloned().unwrap_or_default());
            music.track = track;
            screen.set_value(music);
        }
    }
}

impl TestGame {
    /// Whether this game's scenes show a 3D world.
    pub(super) fn is_3d(&self) -> bool {
        !cfg!(thrum_flat) && self.views.iter().any(|view| view.camera3d.is_some())
    }

    /// The 3D camera the last picture was drawn through, in a scene that has one.
    #[cfg(all(feature = "play", feature = "dev"))]
    pub(super) fn seen_solid(&self) -> Option<crate::dev::costs::Seen> {
        let state = &self.authority.state;
        self.views[state.scene].camera3d?;
        let view = self
            .screen
            .view3d
            .filter(|_| self.shown_scene == Some(state.scene_entry))?;
        Some(crate::dev::costs::Seen::Solid {
            eye: view.eye,
            forward: view.forward(),
            up: view.up(),
            fov: view.fov,
        })
    }

    pub(super) fn sync_input_state(&mut self) {
        self.test_picture_discarded = false;
        let state = &self.authority.state;
        self.screen.input.paused(state.paused());
        let entry = state.scene_entry;
        if self.input_scene != Some(entry) {
            self.screen.requested_scene.get_mut().take();
            *self.screen.interface.get_mut() = Interface::default();
            let view = &self.views[state.scene];
            let context = view.context;
            self.screen.set_value(context);
            self.screen.input.context(context);
            // A recording has every look its player had.
            let camera = view.camera3d.filter(|_| !self.is_playing_back());
            self.screen
                .input
                .begin_scene(camera.and_then(crate::Camera3d::begins));
            self.input_scene = Some(entry);
            self.screen.seats.seating.enter_scene();
        }
        self.sync_touch_bindings();
    }

    /// Keep this screen's aims for every map a rule or a frame function reads, and the maps
    /// themselves for the menu that lists them.
    pub(super) fn watch_actions(&mut self) {
        let shared = self.authority.program.input.actions();
        let local = self
            .frames
            .iter()
            .flatten()
            .flat_map(|frame| &frame.actions);
        let input = &mut self.screen.input;
        input.maps.clear();
        for map in shared.chain(local.copied()) {
            if !input.maps.iter().any(|known| known.name == map.name) {
                input.maps.push(map);
            }
        }
        input.aims.watch(input.maps.iter().copied());
        input.zooms.watch(input.maps.iter().copied());
    }

    /// The platform took the pointer for this screen, or gave it back.
    pub(super) fn pointer_captured(&mut self, captured: bool) {
        let wanted = self.wants_pointer();
        self.screen.input.captured(captured, wanted);
    }

    /// Say what of the picture this game gives its player to change.
    pub(super) fn describe_window(&mut self) {
        let cameras = [
            std::any::TypeId::of::<crate::Camera2d>(),
            std::any::TypeId::of::<crate::Camera3d>(),
        ];
        let mut frames = self.frames.iter().flatten();
        let window = self.screen.window.get_mut();
        window.shakes = frames.any(|frame| cameras.iter().any(|kind| frame.takes_screen(*kind)));
        window.lit = self.views.iter().any(|view| view.camera3d.is_some());
    }

    /// Whether an aim holds the pointer, and so reads the mouse's raw movement.
    pub(super) fn wants_raw_pointer(&self) -> bool {
        self.wants_pointer() && self.screen.input.aim_holds_mouse()
    }

    pub(super) fn sync_touch_bindings(&mut self) {
        let scene = self.authority.state.scene;
        self.screen.sync_touch_bindings(
            &self.frames[scene],
            self.authority.state.input.touch_bindings(),
        );
    }

    #[cfg(feature = "ui")]
    pub(super) fn has_touch_bindings(&self) -> bool {
        self.authority
            .state
            .input
            .touch_bindings()
            .any(|(_, list)| !list.is_empty())
            || self
                .frames
                .iter()
                .flatten()
                .any(|frame| !frame.touch.is_empty())
    }

    /// Get the first player's screen in this test.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().advance(seconds(0.02)).unwrap();
    /// ```
    pub fn screen(&mut self) -> TestScreen<'_> {
        TestScreen(self)
    }

    pub(super) fn capture_request(&self) -> Option<PointerCapture> {
        self.screen.input.request(self.wants_pointer())
    }

    pub(super) fn wants_pointer(&self) -> bool {
        let scene = self.authority.state.scene;
        if self.screen.interface.borrow().modal() {
            return false;
        }
        self.screen.wants_capture(
            &self.frames[scene],
            self.authority.state.input.capture_bindings(),
        )
    }

    pub(crate) fn screen_key(&mut self, key: Key, pressed: bool) {
        let Some((place, down)) = self.hand_key(key, pressed) else {
            return;
        };
        self.observe_input_at(place, || Raw::Key(format!("{key:?}"), pressed));
        if down {
            self.menu_key(key);
        }
    }

    /// Work a modal with a key. In boxes the focus goes where a window's would, by where things stand.
    fn menu_key(&mut self, key: Key) {
        #[cfg(all(
            feature = "ui",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        ))]
        if let Some(to) = self.way(key) {
            self.screen.interface.get_mut().focus = Some(to);
            return;
        }
        self.screen.interface.get_mut().key(key);
    }

    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    fn way(&mut self, key: Key) -> Option<u64> {
        let way = [Key::Left, Key::Right, Key::Up, Key::Down];
        let way = way.iter().position(|way| *way == key)?;
        let interface = self.screen.interface.get_mut();
        let from = interface.focus.filter(|_| interface.goes_by_place(key))?;
        let ways = self.ways()?;
        let own = ways.iter().find(|(id, _)| *id == from);
        Some(own.and_then(|(_, ways)| ways[way]).unwrap_or(from))
    }

    /// Where the keys go from each control that a window of the usual size would have in sight.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    fn ways(&self) -> Option<Vec<(u64, [Option<u64>; 4])>> {
        use super::play::hosted::interface::Display;
        let interface = self.screen.interface.borrow();
        Display::ways(&self.theme, ([1280, 720], 1.0), &interface.submitted).ok()
    }

    /// Take a reading of this screen's pad, and work a modal with its new presses.
    pub(crate) fn screen_pad(&mut self, reading: crate::__derive::PadReading) {
        self.observe_pad(0, reading);
        for (intent, down) in self.screen.input.pad(reading) {
            if down {
                self.menu_key(intent.key());
            }
        }
    }

    /// The screen time of the next picture. With no display, and while a tool holds the game
    /// paused, each tick supplies one interval, and reading the same tick again advances neither
    /// effects nor shader clocks.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(super) fn picture_dt(&mut self, display: f32, viewport: [f32; 2]) -> f32 {
        let held = self.screen.tool_hold.is_some() && self.authority.state.paused();
        let Some(link) = &mut self.dev_link else {
            return display;
        };
        link.viewport = Some(viewport);
        let ticked = std::mem::take(&mut link.pending_screen_dt);
        self.screen.speaker.get_mut().stepped = ticked > 0.0;
        if ticked > 0.0 || link.has_no_display() || held {
            ticked
        } else {
            display
        }
    }

    /// The host draws the last tick of a batch. If another tick comes first,
    /// consume the previous tick's events and start its effect lifetimes here.
    #[cfg(all(feature = "dev", feature = "play"))]
    pub(super) fn finish_unseen_tick(&mut self) -> Result {
        let Some(link) = &mut self.dev_link else {
            return Ok(());
        };
        let dt = std::mem::take(&mut link.pending_screen_dt);
        #[cfg(target_os = "macos")]
        let viewport = link
            .offscreen_extent
            .map(|extent| extent.map(|v| v as f32))
            .or(link.viewport);
        #[cfg(not(target_os = "macos"))]
        let viewport = link.viewport;
        self.screen.speaker.get_mut().stepped = dt > 0.0;
        if dt > 0.0 {
            if !self.publish_screen_page() {
                return Err(crate::Error::invalid(
                    "screen",
                    "no current publication is available",
                ));
            }
            self.draw_sample(dt, Some(1.0), viewport)?;
            self.submit_screen_picture();
            #[cfg(target_os = "macos")]
            if let Some(link) = &mut self.dev_link {
                link.unseen_ticks += 1;
            }
        }
        Ok(())
    }

    /// A 3D picture is built up from the ones before it. With no display, and after more ticks than a
    /// slow one skips, what the last picture showed says nothing about this one, so start the build
    /// again, and keep a waiting picture until it is whole. A picture a few ticks on is drawn tick by
    /// tick instead, as a player sees it. A `fresh` one starts again on every device.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(super) fn cut_after_unseen_ticks(&mut self) -> Result {
        let solid = self.is_3d();
        // A picture whose costs were asked for is the one its ticks were run for, so it does not wait.
        let link = self
            .dev_link
            .as_mut()
            .filter(|link| solid && !link.costs.armed());
        let Some(link) = link else {
            return Ok(());
        };
        let alone = link.has_no_display();
        let fresh = link.picture.is_some() && std::mem::take(&mut link.fresh);
        if !alone && !fresh {
            return Ok(());
        }
        let builds_up = self.look.drawn().builds_up_over_frames();
        let far = link.picture_steps >= MOST_UNSEEN;
        if link.picture.is_some() && (far || fresh) && !link.walking {
            // The walkers' ways are drawn as the last of the ticks leaves them, so they are run first.
            link.walking = builds_up
                && !fresh
                && !link.shows().minds
                && link.picture_steps <= BUILT_UP
                && link.unseen_ticks == 0;
            if !link.walking {
                let steps = std::mem::take(&mut link.picture_steps);
                self.dev_step(steps)?;
            }
        }
        let link = self.dev_link.as_mut().expect("attached tool");
        if fresh || link.unseen_ticks >= MOST_UNSEEN {
            self.screen.view3d_cuts += 1;
            link.settling = if builds_up { BUILT_UP } else { 0 };
        }
        link.unseen_ticks = 0;
        Ok(())
    }

    pub(super) fn submit_screen_picture(&mut self) {
        self.commit_camera();
        self.screen.looks.get_mut().submitted(self.screen.seconds);
        self.observe_input(|| Raw::Submit);
        self.apply_screen_interface();
    }

    pub(super) fn submit_screen_interface(&mut self) {
        // A test screen's advance shows its picture to the rig as a window's
        // submission does: the damping carries on from it.
        self.commit_camera();
        self.observe_input(|| Raw::SubmitInterface);
        self.apply_screen_interface();
    }

    fn apply_screen_interface(&mut self) {
        self.screen.interface.get_mut().submit();
        // A window's own layout says what of a menu stands beyond the picture. Without one, this does.
        #[cfg(all(
            feature = "ui",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        ))]
        if !self.hosted
            && self.screen.interface.get_mut().strays()
            && let Some(ways) = self.ways()
        {
            let interface = self.screen.interface.get_mut();
            interface.laid_out(|id| ways.iter().any(|(own, _)| *own == id));
        }
        let screen = &mut self.screen;
        let interface = screen.interface.get_mut();
        let wish = interface.draft_pause;
        let changed = wish != interface.owns_pause;
        if changed {
            interface.owns_pause = wish;
            screen.input.paused(wish);
        }
        let context = if interface.modal() {
            crate::InputContext::MODAL
        } else {
            screen.value::<crate::InputContext>().unwrap_or_default()
        };
        screen.input.context(context);
        self.sync_touch_bindings();
        if self.ask_hold(wish, changed) {
            self.observe_input(|| Raw::Queued {
                command: None,
                replies: 0..0,
                scene: false,
                pause: None,
                hold: Some(wish),
            });
        }
    }

    /// The player whose modal this screen's hold is, where that player may pause.
    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(
            clippy::unnecessary_wraps,
            reason = "in a match not everybody may pause"
        )
    )]
    fn hold_player(&self) -> Option<crate::Player> {
        #[cfg(feature = "multiplayer")]
        if self.match_screen.is_some() {
            use super::multiplayer::Pausing;
            let player = self.my_player().ok()?;
            let pausing = self
                .multiplayer
                .as_ref()
                .map_or(Pausing::Nobody, |options| options.pausing);
            let may =
                pausing == Pausing::Anyone || (pausing == Pausing::Host && player.seat() == 0);
            return may.then_some(player);
        }
        Some(self.first_here())
    }

    /// Ask for this screen's modal hold while the world's record of it differs
    /// from what the picture shows: at once on a change, and again every
    /// `HOLD_ASK_TICKS` committed ticks, so a request lost to a reset or a
    /// reconnect, or a hold ended by a scene change, is made good.
    fn ask_hold(&mut self, wish: bool, changed: bool) -> bool {
        const HOLD_ASK_TICKS: u64 = 20;
        let Some(player) = self.hold_player() else {
            return false;
        };
        let held = self.authority.state.holds_pause(player);
        let tick = self.committed_tick();
        let ask = crate::runtime::PauseAsk::Hold(wish);
        let queued = self.inputs.pause.iter().any(|request| request.ask == ask);
        let interface = self.screen.interface.get_mut();
        if wish == held {
            interface.asked_hold = None;
            return false;
        }
        let due = changed
            || interface.asked_hold.is_none_or(|(asked, at)| {
                asked != wish || tick >= at.saturating_add(HOLD_ASK_TICKS)
            });
        if !due || queued {
            return false;
        }
        interface.asked_hold = Some((wish, tick));
        self.request_pause(ask);
        true
    }

    pub(super) fn draw(&mut self, dt: f32) -> Result {
        if !self.publish_screen_page() {
            return Err(crate::Error::invalid(
                "screen",
                "no current publication is available",
            ));
        }
        self.draw_sample(dt, None, None).map(drop)
    }

    #[expect(
        clippy::print_stderr,
        reason = "publish the game-maker diagnostic in the hosted game"
    )]
    fn record_pending_command_waits(&mut self) {
        let state = &self.authority.state;
        let screen = &mut self.screen;
        if !state.paused() {
            screen.warned_commands.clear();
            return;
        }
        for command in &state.commands {
            if self.authority.program.paused_command_reader(
                state.scene,
                state.phase,
                command.kind(),
            ) {
                continue;
            }
            // Keep the send's allocation alive while its identity is in this table.
            if let std::collections::hash_map::Entry::Vacant(entry) =
                screen.warned_commands.entry(command.send_identity())
            {
                entry.insert(command.clone());
                let message = format!(
                    "{}: the command is waiting for the game to resume. To read it during the pause, use .even_when_paused() on its rule.",
                    command.name()
                );
                if self.hosted {
                    eprintln!("{message}");
                }
                screen.diagnostics.push(message);
            }
        }
    }

    /// Tell the maker once that a blow which stops the world stops a match for everybody.
    #[cfg(feature = "multiplayer")]
    fn tell_of_hit_stop(&mut self) {
        let pause = self.authority.state.pause.as_ref();
        if self.match_screen.is_none()
            || self.screen.prediction.whole.on()
            || !pause.is_some_and(|pause| pause.still > 0 || pause.stood)
            || !self.screen.told.insert("hit stop")
        {
            return;
        }
        let message = "stop.hold(..) holds the world for everybody in this match, and the others see it a round trip late, as a jerk. In a match, use a kick and a flash on the screens of the two who fight.";
        if self.hosted {
            crate::notice::say(message);
        }
        self.screen.diagnostics.push(message.to_owned());
    }

    #[expect(
        clippy::print_stderr,
        reason = "publish the game-maker diagnostic in the hosted game"
    )]
    pub(super) fn record_offer_notices(&mut self) {
        use crate::input::offer::OfferNotice;
        for notice in self.candidate.offer_notices.drain(..) {
            let message = match notice {
                OfferNotice::Waiting(name) => format!(
                    "{name}: the answer is waiting for the game to resume. To read it during the pause, call accept on admission in an eligible rule marked .even_when_paused()."
                ),
                OfferNotice::LostUnread(name) => format!(
                    "{name}: the choice was lost unread. Call accept in an unfiltered scene rule on resume or in an eligible rule marked .even_when_paused() on admission. Phase blocks, during, every and when still apply with .even_when_paused()."
                ),
            };
            if self.hosted {
                eprintln!("{message}");
            }
            self.screen.diagnostics.push(message);
        }
    }

    /// Whether the screen has asked for something that only a tick can admit.
    #[cfg(any(
        feature = "dev",
        all(
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )
    ))]
    pub(super) fn screen_waits(&self) -> bool {
        self.screen.requested_scene.borrow().is_some()
            || self.restore.is_some()
            || !self.screen.outbox.borrow().is_empty()
            || !self.screen.replies.borrow().is_empty()
            || !self.inputs.roster.is_empty()
            || !self.inputs.settings.is_empty()
    }

    pub(super) fn publish_screen_page(&mut self) -> bool {
        self.runtime
            .publish_current_if_available(&mut self.authority, &mut self.candidate)
    }

    /// Pass on what the frame functions asked of the pause switch, unless a tool has the switch.
    fn ask_for_pause(&mut self) -> Option<bool> {
        let pause = self.screen.requested_pause.take()?;
        if let Some(own) = &mut self.screen.tool_hold {
            *own = pause;
            return None;
        }
        self.screen.input.paused(pause);
        self.request_pause(crate::runtime::PauseAsk::Switch(pause));
        Some(pause)
    }

    /// Write what the frame functions saved, and what the player chose.
    fn keep_what_was_asked(&mut self) -> Result {
        let saves = std::mem::take(self.screen.save_requests.get_mut());
        self.save_committed_requests(saves);
        #[cfg(feature = "multiplayer")]
        for (slot, reason) in self.screen.match_saves.refused.get_mut().drain(..) {
            self.storage.fail(slot.name(), reason);
        }
        self.persist_settings()?;
        self.persist_bindings();
        Ok(())
    }

    fn move_camera_on(&mut self, dt: f32) {
        if let Some(mut camera) = self.screen.value::<crate::Camera2d>() {
            camera.advance(dt);
            self.screen.set_value(camera);
        }
    }

    pub(super) fn draw_sample(
        &mut self,
        dt: f32,
        sample_alpha: Option<f32>,
        viewport: Option<[f32; 2]>,
    ) -> Result<f32> {
        self.observe_input(|| Raw::Draw {
            dt,
            alpha: sample_alpha,
            viewport,
            layout: None,
        });
        let queues = self.queues_before_frame();
        self.record_pending_command_waits();
        #[cfg(feature = "multiplayer")]
        self.tell_of_hit_stop();
        self.prepare_save_picture();
        self.screen.input.turn_sticks(dt);
        #[cfg(feature = "dev")]
        self.screen.input.reads.clear();
        self.screen.seats.seating.pass(dt);
        #[cfg(feature = "multiplayer")]
        self.prepare_lobby_picture();
        let state = &self.authority.state;
        let entry = state.scene_entry;
        let entering = self.shown_scene != Some(entry);
        let turn = if entering {
            self.camera_turn(self.views[state.scene].camera3d.as_ref())
        } else {
            self.camera_turn(self.screen.value().as_ref())
        };
        let world_is_theirs = self.changes_the_world();
        let world = self.runtime.read();
        let confirmed = self.screen.confirmed_state(&self.history);
        let screen = &mut self.screen;
        #[cfg(feature = "multiplayer")]
        screen.prediction.draw(dt);
        let looks = screen.looks.get_mut();
        // A clip or a flash outlasts its picture, so its slot is freed with its entity;
        // a slot only this picture dressed is freed at the next picture's start.
        looks.dressing.retain(|entity, dressing| {
            dressing.playing.is_none() && dressing.flash.is_none()
                || world.handle(entity.stable()).is_some()
        });
        // A scene can draw as many sprites in a picture as it can hold entities.
        looks.sprite_limit = world.capacity();
        let effective_viewport = viewport.or(screen.test_window);
        if entering {
            self.views[state.scene].start(screen, effective_viewport);
            self.shown_scene = Some(entry);
        } else if let Some(viewport) = effective_viewport
            && let Some(mut camera) = screen.value::<crate::Camera2d>()
            && camera.observe_viewport(viewport)
        {
            screen.set_value(camera);
        }
        let page = self.runtime.latest().expect("published SDK world");
        let committed = page.id().tick;
        if screen.last_page != Some((page.id(), page.timeline())) {
            screen.since_tick = 0.0;
        }
        screen.clocks_go_on(dt);
        let rate = self.authority.program.rate();
        let tick = state.shown_tick(committed, rate);
        let adjacent = !state.rules_wait() && page.previous_id().is_some();
        let alpha = sample_alpha.unwrap_or_else(|| screen.way_through(tick));
        let alpha = state.way_through(alpha);
        let frame = Frame::sample(tick, alpha, adjacent, screen.seconds, dt);
        // A test's picture stands for all of its tick, whatever time it is given, so it reads what the
        // tick told. A host says how far on the way its picture is.
        let behind = sample_alpha.map_or(0.0, |_| frame.behind.into());
        screen.shader_clocks = [frame.seconds(), frame.in_scene()];
        let empty = EventRing::default();
        let frame_scene = state.scene;
        #[cfg(feature = "multiplayer")]
        let frame_scene = if matches!(screen.session.state, crate::SessionState::Closed { .. }) {
            self.authority
                .program
                .names()
                .scene::<crate::Lobby>()
                .unwrap_or(frame_scene)
        } else {
            frame_scene
        };
        // The rig settles before the frame functions, so a centre or view read
        // in one is this picture's before any shake. A teleport stays pending
        // until a picture shows it.
        let level_bounds = Some(
            crate::Level2d::view(
                &state.level_built.0,
                &[],
                state.level.count(),
                None,
                crate::Num::ratio(1, u64::from(rate)),
            )
            .bounds(),
        );
        screen.pending_camera_cuts.extend(&screen.pending_pose_cuts);
        let alone = screen.snap_camera || entering;
        let went = screen.world_went(frame, page.timeline());
        let view = &self.views[state.scene];
        let picture3d = view.camera3d.map(|_| super::camera3d::Picture {
            state,
            runtime: &self.runtime,
            page: &page,
            rate,
            turn,
            alpha,
            dt,
            viewport: effective_viewport,
            ground: view.floor(),
            cut: alone,
            snap: alone || (dt <= 0.0 && !screen.keep_camera),
            went: went.filter(|_| !alone),
        });
        let settled = super::camera::settle_before_frame(
            screen,
            state,
            &self.runtime,
            &page,
            alpha,
            dt,
            entering,
            rate,
            effective_viewport,
            level_bounds,
        );
        let settled3d =
            picture3d.and_then(|picture| super::camera3d::settle_before_frame(screen, picture));
        screen
            .asked_options
            .get_mut()
            .clone_from(&self.inputs.settings);
        screen.draw(
            &mut self.frames[frame_scene],
            crate::frame::Picture {
                world: state,
                confirmed,
                names: self.authority.program.names(),
                events: self.frames_events.as_ref().unwrap_or(&empty),
                reached: crate::frame::events::reached(committed, behind),
                frame,
                runtime: &self.runtime,
                page: &page,
                alpha,
                saves: (
                    &self.storage,
                    &self.authority.program.content,
                    &self.authority.program.prefabs,
                ),
                offered: crate::frame::menu::Offered {
                    local: &self.local_settings,
                    shared: &self.shared_settings,
                    world_is_theirs,
                },
            },
        )?;
        // What the menu changed about the world goes to its next tick.
        self.inputs.settings = std::mem::take(self.screen.asked_options.get_mut());
        // A frame function that edited the rig, cut, retargeted or shook lands
        // in the picture that made the call.
        super::camera::finish_after_frame(
            settled,
            &mut self.screen,
            state,
            &self.runtime,
            &page,
            alpha,
            dt,
            rate,
            effective_viewport,
            level_bounds,
        );
        let space = picture3d.is_some();
        if let Some(mut picture) = picture3d {
            // A frame function can name another look.
            picture.turn = self.camera_turn(self.screen.value().as_ref());
            super::camera3d::finish_after_frame(settled3d, &mut self.screen, picture);
        }
        // Before anything that is drawn in a hand or beside one.
        #[cfg(feature = "play")]
        self.draw_figures(&page, alpha, tick.dt().float(), effective_viewport);
        let max_particles = self.views[frame_scene].max_particles;
        self.settle_drawn3d(&page, [alpha, dt], effective_viewport, max_particles);
        settle_drawing(
            &mut self.screen,
            effective_viewport,
            (!space).then_some(max_particles),
            &self.effects,
        );
        self.settle_labels(&page, [alpha, dt], effective_viewport);
        report_sprite_limit(&mut self.screen, self.hosted);
        self.screen.drawn_alpha = Some(alpha);
        let state = &self.authority.state;
        finish_sound(
            &mut self.screen,
            state,
            &self.runtime,
            &page,
            self.frames_events.as_ref(),
            [alpha, dt],
            self.hosted,
        );
        self.gather_lights(&page, alpha);
        self.gather_lamps(&page, alpha);
        if !self.hosted {
            self.gather_sprite_poses(&page, alpha);
        }
        self.tell_idle();
        self.keep_what_was_asked()?;
        self.move_camera_on(dt);
        self.grant_seat_wishes();
        let requested = self.ask_for_pause();
        if let Some(queues) = queues {
            self.observe_frame_outputs(&queues, requested);
        }
        Ok(alpha)
    }
}

/// The local screen of a windowless game.
///
/// ```
/// use thrum::prelude::*;
/// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
/// let _screen = game.screen();
/// ```
pub struct TestScreen<'t>(pub(super) &'t mut TestGame);

impl TestScreen<'_> {
    /// Offer a physical key transition to the screen.
    ///
    /// ```
    /// use thrum::{Game, Key, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().key(Key::D, true);
    /// ```
    pub fn key(&mut self, key: Key, pressed: bool) {
        self.0.screen_key(key, pressed);
    }

    /// Press and release a pad button, as one press, for example to work a modal by pad.
    ///
    /// ```
    /// use thrum::{Game, Pad, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pad(Pad::SOUTH);
    /// ```
    pub fn pad(&mut self, button: crate::Pad) {
        self.pad_hold(button, true);
        self.pad_hold(button, false);
    }

    /// Hold or release a pad button. A trigger held reads as fully pressed.
    ///
    /// ```
    /// use thrum::{Game, Pad, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pad_hold(Pad::NORTH, true);
    /// ```
    pub fn pad_hold(&mut self, button: crate::Pad, held: bool) {
        let mut reading = self.connected_pad();
        if let Some(axis) = button.axis().filter(|axis| *axis >= 4) {
            reading.axes[axis] = if held { 1.0 } else { 0.0 };
        }
        if let Some(index) = button.button() {
            reading.set(index, held);
        }
        self.0.screen_pad(reading);
    }

    /// Push a pad stick, `Pad::LEFT_STICK` or `Pad::RIGHT_STICK`, to `x` and `y` from −1 to 1, up positive.
    ///
    /// ```
    /// use thrum::{Game, Pad, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pad_stick(Pad::LEFT_STICK, 0.0, -1.0);
    /// ```
    pub fn pad_stick(&mut self, stick: crate::Pad, x: f32, y: f32) {
        let mut reading = self.connected_pad();
        let first = match stick.name() {
            "LEFT_STICK" => 0,
            "RIGHT_STICK" => 2,
            _ => return,
        };
        reading.axes[first] = x;
        reading.axes[first + 1] = y;
        self.0.screen_pad(reading);
    }

    /// Move one pad axis: a stick's axis from −1 to 1, or a trigger's travel from 0 to 1.
    ///
    /// ```
    /// use thrum::{Game, Pad, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pad_axis(Pad::RIGHT_TRIGGER, 0.75);
    /// ```
    pub fn pad_axis(&mut self, axis: crate::Pad, value: f32) {
        let mut reading = self.connected_pad();
        if let Some(axis) = axis.axis() {
            reading.axes[axis] = value;
        }
        self.0.screen_pad(reading);
    }

    /// Connect or disconnect this screen's pad.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pad_connected(true);
    /// ```
    pub fn pad_connected(&mut self, connected: bool) {
        let reading = crate::__derive::PadReading {
            connected,
            ..self.0.screen.input.pad.raw
        };
        self.0.screen_pad(if connected {
            reading
        } else {
            crate::__derive::PadReading::default()
        });
    }

    fn connected_pad(&self) -> crate::__derive::PadReading {
        crate::__derive::PadReading {
            connected: true,
            ..self.0.screen.input.pad.raw
        }
    }

    /// Take the rumble pulses this screen's pad received since the last call.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().rumbles().is_empty());
    /// ```
    pub fn rumbles(&mut self) -> Vec<crate::RumblePulse> {
        crate::frame::pad::take_rumble(&self.0.screen.input.remap)
    }

    /// The prompts in the current picture, each with the device whose glyph it shows.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().prompts().is_empty());
    /// ```
    pub fn prompts(&mut self) -> Vec<(crate::Device, String)> {
        use crate::frame::ui::Element;
        if self.observe_interface().is_err() {
            return Vec::new();
        }
        self.0
            .screen
            .interface
            .borrow()
            .submitted
            .iter()
            .flat_map(|group| &group.elements)
            .filter_map(|element| match element {
                Element::Prompt(prompt) => Some((prompt.device, prompt.label.clone())),
                _ => None,
            })
            .collect()
    }

    /// Make this screen one to touch, as a phone's is: it shows the touch controls, and its prompts
    /// say how to touch until the player uses something else.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().touch_screen();
    /// ```
    pub fn touch_screen(&mut self) {
        self.0.screen.input.show_touch();
    }

    /// Set the virtual touch viewport size and safe-area insets `[left, top, right, bottom]` in points.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().touch_viewport([393.0, 852.0], [0.0, 59.0, 0.0, 34.0]);
    /// ```
    pub fn touch_viewport(&mut self, size: [f32; 2], insets: [f32; 4]) {
        self.0.sync_touch_bindings();
        self.0.observe_input(|| Raw::Viewport(size, insets));
        self.0.screen.input.touch.set_viewport(size, insets);
    }

    /// Begin a touch contact at `(x, y)` in screen points.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().touch_down(1, 100.0, 500.0);
    /// ```
    pub fn touch_down(&mut self, id: u64, x: f32, y: f32) {
        self.0.sync_touch_bindings();
        self.0
            .observe_input(|| Raw::Down(Contact::Touch(id), [x, y].map(f64::from)));
        self.0.screen.input.touch_down(id, [x, y]);
    }

    /// Move an active touch contact to `(x, y)` in screen points.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().touch_down(1, 100.0, 500.0);
    /// game.screen().touch_move(1, 140.0, 500.0);
    /// ```
    pub fn touch_move(&mut self, id: u64, x: f32, y: f32) {
        self.0
            .observe_input(|| Raw::Move(Contact::Touch(id), [x, y].map(f64::from)));
        self.0.screen.input.touch_move(id, [x, y]);
    }

    /// End an active touch contact at `(x, y)` in screen points.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().touch_down(1, 100.0, 500.0);
    /// game.screen().touch_up(1, 100.0, 500.0);
    /// ```
    pub fn touch_up(&mut self, id: u64, x: f32, y: f32) {
        self.0
            .observe_input(|| Raw::Up(Contact::Touch(id), Some([x, y].map(f64::from))));
        self.0.screen.input.touch_up(id);
    }

    /// Cancel an active touch contact.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().touch_down(1, 100.0, 500.0);
    /// game.screen().touch_cancel(1);
    /// ```
    pub fn touch_cancel(&mut self, id: u64) {
        self.0.observe_input(|| Raw::Cancel(Contact::Touch(id)));
        self.0.screen.input.touch_cancel(id);
    }

    /// Read the active virtual stick's center in screen points, or `None` when hidden.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.screen().touch_stick_position(), None);
    /// ```
    pub fn touch_stick_position(&self) -> Option<[f32; 2]> {
        self.0.screen.input.touch.stick.map(|stick| stick.center)
    }

    /// Read the virtual stick's outer radius in screen points.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().touch_stick_radius() > 0.0);
    /// ```
    pub fn touch_stick_radius(&self) -> f32 {
        self.0.screen.input.touch.stick_radius()
    }

    /// Read the center of a drawn touch button in screen points.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.screen().touch_button_center("Jump"), None);
    /// ```
    pub fn touch_button_center(&mut self, label: &str) -> Option<[f32; 2]> {
        self.0.sync_touch_bindings();
        self.0.screen.input.touch.button_center(label)
    }

    /// Sample relative pointer motion.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().move_pointer(5.0, 0.0);
    /// ```
    pub fn move_pointer(&mut self, dx: f32, dy: f32) {
        self.0.observe_input(|| Raw::Motion([dx, dy]));
        self.0.screen.input.pointer([dx, dy], 0.0);
        self.0.screen.input.movement([dx, dy]);
    }

    /// Read where a heading or aim looks on this screen now, ahead of the tick that will admit it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] struct Walk { #[bind(Mouse::look())] look: Aim }
    /// fn read(_: Inputs<'_, Walk>) {}
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.rules(read)).test().unwrap();
    /// game.screen().pointer_captured(true);
    /// game.screen().move_pointer(0.0, -100.0);
    /// assert!(game.screen().look(Walk::LOOK).direction().y > 0);
    /// ```
    pub fn look<A: crate::__derive::ScreenActions, T: crate::__derive::Look>(
        &self,
        action: crate::Action<A, T>,
    ) -> crate::Aim {
        self.0.live_look(&crate::frame::aim::LiveLook::of(action))
    }

    /// Turn the wheel of this screen's mouse by so many notches, away from the player for a positive number, or
    /// move two fingers over its trackpad as far.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(LocalActions)] struct View { #[bind(Mouse::wheel())] zoom: Zoom }
    /// fn read(_: MyInput<'_, View>) {}
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(read)).test().unwrap();
    /// game.screen().wheel(3.0);
    /// assert!(game.screen().zoom(View::ZOOM).times() > num(1.3));
    /// ```
    pub fn wheel(&mut self, notches: f32) {
        let up = f64::from(notches) * crate::frame::zoom::NOTCH;
        self.0.observe_input(|| Raw::Scroll([0.0; 2], [0.0, up]));
        self.0.screen.input.wheel(up);
    }

    /// Move two fingers on this screen's trackpad apart to so many times as far, or together below 1. For the
    /// fingers on a touch screen, move two with [`Self::touch_move`].
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(LocalActions)] struct View { #[bind(Mouse::wheel())] zoom: Zoom }
    /// fn read(_: MyInput<'_, View>) {}
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(read)).test().unwrap();
    /// game.screen().pinch(0.5);
    /// assert_eq!(game.screen().zoom(View::ZOOM).times(), num(0.5));
    /// ```
    pub fn pinch(&mut self, times: f32) {
        self.0
            .observe_input(|| Raw::Pinch([0.0; 2], f64::from(times)));
        self.0.screen.input.pinch(f64::from(times));
    }

    /// Read how far in this screen's player has gone, ahead of the tick that will admit it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(LocalActions)] struct View { #[bind(Mouse::wheel())] zoom: Zoom }
    /// fn read(_: MyInput<'_, View>) {}
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(read)).test().unwrap();
    /// assert_eq!(game.screen().zoom(View::ZOOM), Zoom::default());
    /// ```
    pub fn zoom<A: crate::__derive::ScreenActions>(
        &self,
        action: crate::Action<A, crate::Zoom>,
    ) -> crate::Zoom {
        crate::frame::pad::field_of(action)
            .and_then(|field| {
                let map = crate::names::type_name::<A>();
                self.0.screen.input.zooms.value(map, field.name)
            })
            .unwrap_or_default()
    }

    /// Inspect the requested capture transition.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.screen().pointer_capture(), None);
    /// ```
    pub fn pointer_capture(&mut self) -> Option<PointerCapture> {
        self.0.capture_request()
    }

    /// Report a platform capture transition to the screen.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pointer_captured(true);
    /// ```
    pub fn pointer_captured(&mut self, captured: bool) {
        self.0.observe_input(|| Raw::Captured(captured));
        self.0.pointer_captured(captured);
    }

    /// Offer a pointer click, with the option for the platform to capture on that gesture.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().pointer_click(true);
    /// ```
    pub fn pointer_click(&mut self, gesture_capture: bool) {
        if gesture_capture && self.0.capture_request() == Some(PointerCapture::Acquire) {
            self.pointer_captured(true);
        } else {
            self.key(Key::MouseLeft, true);
            self.key(Key::MouseLeft, false);
        }
    }

    /// Read the sounds this screen's pictures started since the last read, in the order said.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().sounds().is_empty());
    /// ```
    pub fn sounds(&mut self) -> Vec<crate::PlayedSound> {
        self.0.screen.speaker.get_mut().take_played()
    }

    /// Read the sounds this screen's pictures played that were not heard since the last read, and
    /// why. A test without a mix knows which were out of range, past a limit of zero or on
    /// an entity with no place.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const HORN: SoundAsset = SoundAsset::new("sounds/horn");
    /// let mut game = Game::new("Sea")
    ///     .scene(|scene: &mut Scene| {
    ///         scene.each_frame(|mut audio: Audio| { audio.play(HORN).at(vec2(900, 0)); });
    ///     })
    ///     .test().unwrap();
    /// game.screen().advance(seconds(0.1)).unwrap();
    /// assert!(game.screen().sounds().is_empty());
    /// assert_eq!(game.screen().unheard()[0].why, Unheard::OutOfRange);
    /// ```
    pub fn unheard(&mut self) -> Vec<crate::UnheardSound> {
        self.0.screen.speaker.get_mut().take_unheard()
    }

    /// Read each entity's sound as this screen heard it in its last picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().sounding().is_empty());
    /// ```
    pub fn sounding(&mut self) -> Vec<crate::SoundingEntity> {
        self.0.screen.speaker.get_mut().sounding()
    }

    /// Read the music this screen said in its last picture, with each layer's volume.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert_eq!(game.screen().music().track, MusicAsset::SILENCE);
    /// ```
    pub fn music(&mut self) -> crate::PlayingMusic {
        self.0.screen.speaker.get_mut().music()
    }

    /// Give this screen a mix with no device, holding these cooked products by catalog name.
    /// Products whose name ends in `.music` are tracks; the suffix is not part of the name.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().__mix(Vec::new());
    /// ```
    #[doc(hidden)]
    #[cfg(feature = "sound")]
    pub fn __mix(&mut self, products: Vec<(String, Vec<u8>)>) {
        use crate::sound::output::{Given, Mixer, Output};
        let mixer = Mixer::buffer().expect("a mix with default limits");
        let deep = self.0.is_3d();
        self.0.screen.speaker.get_mut().output = Some(Output::new(
            Box::new(mixer),
            Box::new(Given::named(products)),
            &[],
            &[],
            deep,
        ));
    }

    /// Give this screen's mix more cooked products, as a saved file would.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().__mix(Vec::new());
    /// game.screen().__save_products(Vec::new());
    /// ```
    #[doc(hidden)]
    #[cfg(feature = "sound")]
    pub fn __save_products(&mut self, products: Vec<(String, Vec<u8>)>) {
        if let Some(output) = &mut self.0.screen.speaker.get_mut().output {
            output.give(crate::sound::output::Given::named(products).0);
        }
    }

    /// Pull this many 48 kHz frames from the screen's mix and read its record.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().__mix(Vec::new());
    /// assert_eq!(game.screen().__listen(480).samples.len(), 480);
    /// ```
    #[doc(hidden)]
    #[cfg(feature = "sound")]
    pub fn __listen(&mut self, frames: usize) -> crate::sound::output::Heard {
        let Some(output) = &mut self.0.screen.speaker.get_mut().output else {
            return crate::sound::output::Heard::default();
        };
        let samples = output.pull(frames).unwrap_or_default();
        let mut heard = output.heard();
        heard.samples = samples;
        self.0.screen.speaker.get_mut().settle();
        heard
    }

    /// Read the places where a burst is visible in this picture.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().bursts().is_empty());
    /// ```
    pub fn bursts(&self) -> Vec<crate::Vec2> {
        self.0
            .screen
            .looks
            .borrow()
            .bursts
            .iter()
            .map(|burst| burst.position)
            .collect()
    }

    /// Read how an entity's sprite looks in the last picture: what the frame functions
    /// dressed it with for that picture, over the entity's own colour and layer. `None`
    /// when the entity has no sprite.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room")
    ///     .component::<Sprite>()
    ///     .scene(|_: &mut Scene| {})
    ///     .test()
    ///     .unwrap();
    /// let hero = game
    ///     .spawn((Transform2d::ORIGIN, Sprite::named("hero/idle")))
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().sprite_look(hero).unwrap().alpha, 1.0);
    /// ```
    pub fn sprite_look(&self, entity: crate::Entity) -> Option<crate::SpriteLook> {
        let sprite = self.0.get::<crate::Sprite>(entity).ok()?;
        Some(self.0.screen.looks.borrow().sprite_look(entity, &sprite))
    }

    /// Read the world place, turn and scale an entity's sprite or 2D shape was drawn at in
    /// the last picture, after prediction and any turn or offset added by a frame function.
    /// `None` before a picture is drawn, or when the entity has no visible sprite or shape.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room")
    ///     .scene(|scene: &mut Scene| {
    ///         scene.camera(Camera2d::exactly(20.0, 10.0));
    ///     })
    ///     .test()
    ///     .unwrap();
    /// let hero = game
    ///     .spawn((Transform2d::at(2, 3), Sprite::named("hero/idle")))
    ///     .unwrap();
    /// game.step().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().sprite_pose(hero).unwrap().position, [2.0, 3.0]);
    /// ```
    pub fn sprite_pose(&self, entity: crate::Entity) -> Option<crate::Pose2d> {
        self.0
            .screen
            .looks
            .borrow()
            .entity_poses
            .get(&entity)
            .copied()
    }

    /// Read the sprites drawn with no entity that the last picture shows, in the order
    /// they were drawn.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// assert!(game.screen().drawn_sprites().is_empty());
    /// ```
    pub fn drawn_sprites(&self) -> Vec<crate::DrawnSprite> {
        self.0
            .screen
            .looks
            .borrow()
            .sprites
            .iter()
            .map(crate::frame::look::Drawn::reading)
            .collect()
    }

    /// Read the shapes drawn in the last picture, in the order they were drawn.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn mark(mut draw: Draw2d) {
    ///     let _ = draw.circle(Vec2::ZERO, 1.0);
    /// }
    /// let mut game = Game::new("Room")
    ///     .scene(|scene: &mut Scene| scene.each_frame(mark))
    ///     .test()
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().drawn_shapes().len(), 1);
    /// ```
    pub fn drawn_shapes(&self) -> Vec<crate::DrawnShape> {
        self.0.screen.looks.borrow().shapes.settled.clone()
    }

    /// Read the live particles settled for the last picture, with their closed-form
    /// positions, turns, sizes, colours, layers and ages.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert!(game.screen().particles().is_empty());
    /// ```
    pub fn particles(&self) -> Vec<crate::DrawnParticle> {
        self.0
            .screen
            .looks
            .borrow()
            .particles
            .as_ref()
            .map_or_else(Vec::new, |p| p.settled.clone())
    }

    /// Read the live particles of the last 3D picture, all of them, whether the camera sees them or
    /// not.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const DUST: EffectAsset = EffectAsset::new("effects/dust");
    /// let mut game = Game::new("Yard").scene(|scene: &mut Scene| {
    ///     scene.camera(Camera3d::default());
    ///     scene.each_frame(|mut draw: Draw3d| { draw.burst(DUST, vec3(0, 1, 0)); });
    /// }).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().particles3d()[0].at, [0.0, 1.0, 0.0]);
    /// ```
    pub fn particles3d(&self) -> Vec<crate::DrawnParticle3d> {
        let looks = self.0.screen.looks.borrow();
        let settled = looks.particles.iter().flat_map(|all| &all.settled3d);
        settled.map(|settled| settled.drawn.clone()).collect()
    }

    /// Read the bursts of the last 3D picture that still have a particle alive.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const DUST: EffectAsset = EffectAsset::new("effects/dust");
    /// let mut game = Game::new("Yard").scene(|scene: &mut Scene| {
    ///     scene.camera(Camera3d::default());
    ///     scene.each_frame(|mut draw: Draw3d| { draw.burst(DUST, vec3(0, 1, 0)); });
    /// }).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().bursts3d()[0].effect, DUST);
    /// ```
    pub fn bursts3d(&self) -> Vec<crate::DrawnBurst3d> {
        let looks = self.0.screen.looks.borrow();
        let groups = looks.particles.iter().flat_map(|all| &all.groups);
        groups
            .filter(|group| group.burst)
            .map(|group| crate::DrawnBurst3d {
                effect: group.effect,
                at: group.place.at,
            })
            .collect()
    }

    /// Read the tracers, trails and lines of the last 3D picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Lab").scene(|scene: &mut Scene| {
    ///     scene.camera(Camera3d::default());
    ///     scene.each_frame(|mut draw: Draw3d| { draw.line([0.0; 3], [0.0, 2.0, 0.0]); });
    /// }).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().lines3d()[0].points, [[0.0; 3], [0.0, 2.0, 0.0]]);
    /// ```
    pub fn lines3d(&self) -> Vec<crate::DrawnLine3d> {
        let looks = self.0.screen.looks.borrow();
        let drawn = looks.drawn3d.iter();
        drawn
            .flat_map(|drawn| drawn.ribbons.iter().map(|line| line.read(&drawn.joints)))
            .collect()
    }

    /// Read the decals of the last 3D picture, the oldest first.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");
    /// let mut game = Game::new("Range").scene(|scene: &mut Scene| {
    ///     scene.camera(Camera3d::default());
    ///     scene.each_frame(|mut draw: Draw3d| { draw.decal(HOLE, [0.0; 3], Vec3::UP); });
    /// }).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().decals()[0].normal, [0.0, 1.0, 0.0]);
    /// ```
    pub fn decals(&self) -> Vec<crate::DrawnDecal> {
        let looks = self.0.screen.looks.borrow();
        let shown = looks.drawn3d.iter().flat_map(|drawn| &drawn.shown_decals);
        shown.map(|decal| decal.drawn).collect()
    }

    /// Count of particle births skipped because the scene's `max_particles` limit was full.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().skipped_particles(), 0);
    /// ```
    pub fn skipped_particles(&self) -> u64 {
        self.0
            .screen
            .looks
            .borrow()
            .particles
            .as_ref()
            .map_or(0, |p| p.skipped_births)
    }

    /// Whether the screen has allocated particle storage (false for scenes that play no effect).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert!(!game.screen().__has_particle_storage());
    /// ```
    #[doc(hidden)]
    pub fn __has_particle_storage(&self) -> bool {
        self.0.screen.looks.borrow().particles.is_some()
    }

    /// CPU time in nanoseconds spent settling particles in the latest picture.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().__particles_cpu_ns(), 0);
    /// ```
    #[doc(hidden)]
    pub fn __particles_cpu_ns(&self) -> u64 {
        self.0
            .screen
            .looks
            .borrow()
            .particles
            .as_ref()
            .map_or(0, |p| p.last_settle_ns)
    }

    /// Read the last picture's ambient colour: the scene's own, or the one a frame function
    /// set through `Screen<Lighting2d>`. `None` when the scene is not lit.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room")
    ///     .scene(|scene: &mut Scene| scene.lighting(Lighting2d::ambient(Color::NIGHT)))
    ///     .test()
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().ambient(), Some(Color::NIGHT));
    /// ```
    pub fn ambient(&self) -> Option<crate::Color> {
        self.0.screen.looks.borrow().lights.ambient
    }

    /// Read the value the last picture gives a field of its sprite shader's `Inputs`: the
    /// last one a frame function set through `Screen<ShaderInputs>`, or zero when none was set
    /// since the scene was entered.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # mod art { pub mod dusk { pub const LEVEL: thrum::ShaderInput<f32> = thrum::__derive::shader_input("dusk", "level"); } }
    /// use art::dusk::LEVEL;
    /// fn dim(mut inputs: Screen<ShaderInputs>) {
    ///     inputs.set(LEVEL, 0.5);
    /// }
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(dim)).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// assert_eq!(game.screen().shader_input(LEVEL), 0.5);
    /// ```
    pub fn shader_input<T: crate::ShaderValue>(&self, input: crate::ShaderInput<T>) -> T {
        self.0
            .screen
            .with_value::<crate::ShaderInputs, _>(|inputs| {
                inputs.map_or_else(|| T::from_components([0.0; 4]), |inputs| inputs.get(input))
            })
    }

    /// Read the last picture's two clocks as its sprite shader reads them: `thrum.time`, this
    /// screen's seconds, which run through a pause, then `thrum.scene_time`, the scene's
    /// seconds at the picture's moment, which stand in a pause. They are
    /// [`Frame::seconds`](crate::Frame::seconds) and [`Frame::in_scene`](crate::Frame::in_scene).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn still(_: Frame) {}
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(still)).test().unwrap();
    /// game.screen().picture(true).unwrap();
    /// let [time, scene_time] = game.screen().shader_clocks();
    /// assert!(time >= 0.0 && scene_time >= 0.0);
    /// ```
    pub fn shader_clocks(&self) -> [f32; 2] {
        self.0.screen.shader_clocks
    }

    /// Read every light the last picture shows, where it shows it: each entity's
    /// [`Light2d`](crate::Light2d) at its pose between ticks, as a frame function dressed it,
    /// then the lights drawn with no entity, up to the scene's count. Empty when the scene is
    /// not lit.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room")
    ///     .scene(|scene: &mut Scene| {
    ///         scene.lighting(Lighting2d::ambient(Color::NIGHT));
    ///         scene.camera(Camera2d::exactly(16.0, 9.0));
    ///     })
    ///     .test()
    ///     .unwrap();
    /// let lamp = game
    ///     .spawn((Transform2d::at(2, 1), Light2d::point(Color::WHITE, 4)))
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// let lights = game.screen().lights();
    /// assert_eq!((lights[0].entity, lights[0].at), (Some(lamp), [2.0, 1.0]));
    /// ```
    pub fn lights(&self) -> Vec<crate::LightLook> {
        self.0.screen.looks.borrow().lights.lights.clone()
    }

    /// Read every lamp the last 3D picture shows, where it shows it: each entity's
    /// [`Light3d`](crate::Light3d) at its pose between ticks, as a frame function dressed it, up to
    /// the count of the game's [`Look`](crate::Look), and the lights that
    /// [`Draw3d::light`](crate::Draw3d::light) drew.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Street")
    ///     .scene(|scene: &mut Scene| scene.camera(Camera3d::default()))
    ///     .test()
    ///     .unwrap();
    /// let lamp = game
    ///     .spawn((Transform3d::at(2, 4, 0), Light3d::point(Color::WHITE, 12).lumens(3000)))
    ///     .unwrap();
    /// game.screen().picture(true).unwrap();
    /// let lamps = game.screen().lights3d();
    /// assert_eq!((lamps[0].entity, lamps[0].at), (Some(lamp), [2.0, 4.0, 0.0]));
    /// ```
    pub fn lights3d(&self) -> Vec<crate::LightLook3d> {
        self.0.screen.looks.borrow().lamps.lights.clone()
    }

    /// Read the picture-only tint and elapsed clip time for this entity.
    ///
    /// ```
    /// fn shown(screen: &thrum::TestScreen<'_>, entity: thrum::Entity) {
    ///     let _ = screen.__sprite_dressing(entity);
    /// }
    /// ```
    #[doc(hidden)]
    pub fn __sprite_dressing(&self, entity: crate::Entity) -> (Option<crate::Color>, Option<f32>) {
        let looks = self.0.screen.looks.borrow();
        let dressing = looks.dressing.get(&entity);
        (
            dressing.and_then(|value| value.tint),
            dressing
                .and_then(|value| value.playing)
                .map(|playing| self.0.screen.seconds - playing.since),
        )
    }

    /// Record that the picture was submitted.
    ///
    /// ```
    /// use thrum::{Game, Scene};
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().__picture_submitted();
    /// ```
    #[doc(hidden)]
    pub fn __picture_submitted(&mut self) {
        self.0.submit_screen_picture();
    }

    /// Draw a picture at the given interval on the screen's own clock and update the
    /// available controls. Picture effects still wait for an explicit submission.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// game.screen().advance(seconds(0.1)).unwrap();
    /// ```
    ///
    /// # Errors
    /// A frame parameter could not be read.
    pub fn advance(&mut self, time: Seconds) -> Result {
        self.0.draw(time.num().float())?;
        self.0.submit_screen_interface();
        self.0.test_picture_discarded = false;
        Ok(())
    }

    /// Draw and submit a picture, or draw and discard it.
    ///
    /// ```
    /// let mut game = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// game.screen().picture(false).unwrap();
    /// ```
    /// # Errors
    /// A frame parameter could not be read.
    pub fn picture(&mut self, submitted: bool) -> Result {
        self.0.draw(0.0)?;
        if submitted {
            self.0.submit_screen_picture();
        }
        // An explicitly discarded observation must keep the previous submitted controls.
        self.0.test_picture_discarded = !submitted;
        Ok(())
    }

    fn observe_interface(&mut self) -> Result {
        if !self.0.test_picture_discarded {
            // Frame-local values can change while a picture is being described. The
            // last description is not necessarily current even at the same tick.
            self.0.draw(0.0)?;
            self.0.submit_screen_interface();
        }
        Ok(())
    }

    /// Activate an enabled control by its label.
    ///
    /// ```
    /// fn resume(screen: &mut thrum::TestScreen) -> thrum::Result { screen.click("Resume") }
    /// ```
    /// # Errors
    /// The control is absent, blocked by a modal, ambiguous, or disabled, or the picture could not be drawn.
    pub fn click(&mut self, label: &str) -> Result {
        self.activate(TestTarget::Label(label.to_owned()))
    }

    /// Activate an enabled card by its key.
    ///
    /// ```
    /// fn select(screen: &mut thrum::TestScreen) -> thrum::Result { screen.choose("heal") }
    /// ```
    /// # Errors
    /// The keyed control is absent, blocked by a modal, ambiguous, or disabled, or the picture could not be drawn.
    pub fn choose(&mut self, key: impl std::fmt::Debug) -> Result {
        let key = format!("{key:?}");
        let id = crate::frame::ui::key_id(&key);
        self.activate(TestTarget::Key(key, id))
    }

    /// Work a card by the text of its key.
    #[cfg(feature = "dev")]
    pub(super) fn choose_named(&mut self, key: &str) -> Result {
        self.activate(TestTarget::Key(
            key.to_owned(),
            crate::frame::ui::key_id(key),
        ))
    }

    /// Give a slider, a toggle or a choice a value by the words a player reads: `"40%"`, `"Off"`,
    /// `"Very hard"`. A slider also takes its number, `"0.4"`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn menu(mut ui: Ui, mut mix: Screen<Mix>) { ui.slider("Music", &mut mix.music, 0.0..=1.0); }
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(menu)).test().unwrap();
    /// game.screen().set("Music", "40%").unwrap();
    /// assert_eq!(game.screen().shown("Music").as_deref(), Some("40%"));
    /// ```
    /// # Errors
    /// The control is absent, blocked by a modal, ambiguous, or disabled, it cannot have that value,
    /// or the picture could not be drawn.
    pub fn set(&mut self, label: &str, value: &str) -> Result {
        self.work(TestTarget::Label(label.to_owned()), Some(value))
    }

    /// The value a slider, a toggle or a choice shows, as a player reads it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn menu(mut ui: Ui, mut on: Screen<bool>) { ui.toggle("Subtitles", &mut on); }
    /// let mut game = Game::new("Room").scene(|scene: &mut Scene| scene.each_frame(menu)).test().unwrap();
    /// assert_eq!(game.screen().shown("Subtitles").as_deref(), Some("Off"));
    /// ```
    pub fn shown(&mut self, label: &str) -> Option<String> {
        self.observe_interface().ok()?;
        let interface = self.0.screen.interface.borrow();
        let mut controls = interface.controls();
        controls
            .find(|control| control.label == label)?
            .works
            .shown()
    }

    fn activate(&mut self, target: TestTarget) -> Result {
        self.work(target, None)
    }

    fn work(&mut self, target: TestTarget, value: Option<&str>) -> Result {
        self.observe_interface()?;
        let game = &mut *self.0;
        let interface = game.screen.interface.get_mut();
        let (id, edit) = target.resolve(interface, value)?;
        // The layout id is a hash of numbers that a page has smaller, so it cannot travel
        // between a native recording and a browser replay.
        game.observe_input(|| match (&target, value) {
            (TestTarget::Label(text), Some(value)) => Raw::SetValue(text.clone(), value.to_owned()),
            (TestTarget::Label(text), None) => Raw::ClickLabel(text.clone()),
            (TestTarget::Key(text, _), _) => Raw::ChooseKey(text.clone()),
        });
        game.screen.interface.get_mut().test_activation = Some(TestActivation {
            target,
            id,
            edit,
            consumed: false,
        });

        let drawn = game.draw(0.0);
        let interface = game.screen.interface.get_mut();
        let action = interface.test_activation.take().expect("named action");
        if !action.consumed {
            drawn?;
            return Err(crate::Error::invalid(
                action.target.label(),
                "the control did not take the action in this picture",
            ));
        }

        // A later frame function can fail after the press has already run.
        // Keep the last complete picture and report that separate failure.
        match drawn {
            Ok(()) => {
                game.submit_screen_picture();
                game.test_picture_discarded = false;
            }
            Err(error) => game.screen.diagnostics.push(error.to_string()),
        }
        Ok(())
    }

    /// Whether the current picture shows the text. After an explicit discard, this still reads
    /// the last submitted interface.
    ///
    /// ```
    /// fn ready(screen: &mut thrum::TestScreen) -> bool { screen.has_text("Ready") }
    /// ```
    pub fn has_text(&mut self, text: &str) -> bool {
        if self.observe_interface().is_err() {
            return false;
        }
        self.0
            .screen
            .interface
            .borrow()
            .submitted
            .iter()
            .flat_map(|group| &group.elements)
            .any(|element| element.says(text))
    }

    /// The texts of the current interface that a player could not read in a picture of `size`
    /// output pixels on a display with `density` pixels to a point: with a part outside the
    /// picture or under something else. A line wraps, a group moves and a crowded screen is set
    /// smaller first, so a text is only here when the screen says far too much at once. A game
    /// with touch buttons is held to a screen that shows them. Hold every screen of a game to this
    /// on the displays it is played on.
    ///
    /// ```
    /// use thrum::{Game, Scene, Ui};
    /// fn hint(mut ui: Ui) {
    ///     ui.bottom_center(|ui| { ui.text("Roll with WASD to the chequered flag"); });
    /// }
    /// let mut game = Game::new("Room")
    ///     .scene(|scene: &mut Scene| { scene.each_frame(hint); })
    ///     .test()?;
    /// for (size, density) in [([960, 540], 1.0), ([3840, 2160], 2.0), ([1170, 2532], 3.0)] {
    ///     assert!(game.screen().cut_text(size, density)?.is_empty());
    /// }
    /// # thrum::Result::Ok(())
    /// ```
    ///
    /// # Errors
    /// Reports a density that is not a positive number, a frame function that fails, or a theme
    /// whose font cannot be read.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub fn cut_text(&mut self, size: [u32; 2], density: f64) -> Result<Vec<String>> {
        use super::play::hosted::interface::{Display, whole_density};
        if !(density.is_finite() && density > 0.0) {
            return Err(crate::Error::invalid(
                "density",
                "expected a positive number",
            ));
        }
        self.observe_interface()?;
        self.0.sync_touch_bindings();
        let interface = self.0.screen.interface.borrow();
        let groups = &interface.submitted;
        let modal = interface.modal();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a picture's points fit the touch controls' f32"
        )]
        let points = size.map(|side| (f64::from(side) / f64::from(whole_density(density))) as f32);
        let touch = (!modal)
            .then(|| self.0.screen.input.touch.buttons_on(points))
            .flatten();
        let larger = self.0.screen.comfort().text_size.times();
        let theme = self.0.theme.scale(self.0.theme.scale * larger);
        Display::cut_text(&theme, (size, density), groups, touch.as_ref())
    }

    /// Each text, title and control's label in the current picture, with the look it is drawn in,
    /// in the order they are painted: what is described later is painted over what is described
    /// earlier, and a modal over everything else. After an explicit discard, this reads the last
    /// submitted interface.
    ///
    /// ```
    /// fn faded(screen: &mut thrum::TestScreen) -> bool { screen.texts().iter().any(|text| text.alpha < 1.0) }
    /// ```
    pub fn texts(&mut self) -> Vec<crate::ShownText> {
        use crate::frame::ui::{Element, Look, Works};
        if self.observe_interface().is_err() {
            return Vec::new();
        }
        let theme = &self.0.theme;
        let interface = self.0.screen.interface.borrow();
        let groups = interface.submitted.iter();
        let painted = groups
            .clone()
            .filter(|group| !group.exclusive())
            .chain(groups.filter(|group| group.exclusive()));
        let faded = |mut look: Look, alpha: f32| {
            look.alpha *= alpha;
            look
        };
        painted
            .flat_map(|group| group.within(theme))
            .filter_map(|(element, setting, alpha)| match element {
                Element::Text(words, rank, style) => Some(crate::ShownText::new(
                    &words.text,
                    rank.heading(),
                    false,
                    &faded(Look::of(style.as_ref(), *rank, setting), alpha),
                )),
                // A cell and a tile are drawn without the words they are called by.
                Element::Control(control)
                    if !matches!(control.works, Works::Slot(_) | Works::Tile) =>
                {
                    Some(crate::ShownText::new(
                        &control.label,
                        false,
                        true,
                        &faded(Look::label(theme), alpha),
                    ))
                }
                _ => None,
            })
            .collect()
    }

    /// Each element of the submitted interface, with any text's style left out, for tests that
    /// prove a style changes nothing but its texts.
    ///
    /// ```
    /// fn elements(screen: &mut thrum::TestScreen) -> usize { screen.__interface_elements().len() }
    /// ```
    #[doc(hidden)]
    pub fn __interface_elements(&mut self) -> Vec<String> {
        use crate::frame::ui::Element;
        if self.observe_interface().is_err() {
            return Vec::new();
        }
        let interface = self.0.screen.interface.borrow();
        interface
            .submitted
            .iter()
            .flat_map(|group| {
                group.elements.iter().map(move |element| match element {
                    Element::Text(words, rank, _) => {
                        format!("{:?} text {:?} {rank:?}", group.place, words.text)
                    }
                    other => format!("{:?} {other:?}", group.place),
                })
            })
            .collect()
    }

    /// Read diagnostics emitted by this screen.
    ///
    /// ```
    /// fn waiting(screen: &thrum::TestScreen) -> bool { !screen.diagnostics().is_empty() }
    /// ```
    pub fn diagnostics(&self) -> &[String] {
        &self.0.screen.diagnostics
    }

    /// Select the player whose offer and other local data the test picture reads.
    ///
    /// ```
    /// let mut game = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// game.screen().__view_as(thrum::Player::FIRST);
    /// ```
    #[doc(hidden)]
    pub fn __view_as(&mut self, player: crate::Player) {
        self.0.screen.player = Some(player);
        self.0.test_picture_discarded = false;
    }

    /// Offer an explicit reply through the same admission path as MyOffer.
    ///
    /// ```
    /// fn choose(screen: &mut thrum::TestScreen, id: thrum::OfferId) { screen.reply(id, 1_u32); }
    /// ```
    pub fn reply<T: crate::Data>(&mut self, id: crate::OfferId, choice: T) {
        let screen = &mut self.0.screen;
        let player = screen.player.unwrap_or(crate::Player::FIRST);
        self.reply_for(player, id, choice);
    }

    /// Offer a reply on another seated player's behalf in a windowless test.
    ///
    /// ```
    /// fn choose(screen: &mut thrum::TestScreen, player: thrum::Player, id: thrum::OfferId) {
    ///     screen.reply_for(player, id, 1_u32);
    /// }
    /// ```
    pub fn reply_for<T: crate::Data>(
        &mut self,
        player: crate::Player,
        id: crate::OfferId,
        choice: T,
    ) {
        self.0
            .screen
            .replies
            .get_mut()
            .push(crate::input::offer::Reply::new(player, id, choice));
    }

    /// Draw this screen's next pictures for a window of this many pixels across and down,
    /// which sets how much of the world a `fit` or `fit_height` camera shows.
    ///
    /// ```
    /// let mut game = thrum::Game::new("Room").scene(|_: &mut thrum::Scene| {}).test().unwrap();
    /// game.screen().window(1080.0, 1920.0);
    /// ```
    pub fn window(&mut self, width: f32, height: f32) {
        self.0.screen.test_window = Some([width, height]);
    }

    /// The running screen's current 2D camera.
    ///
    /// ```
    /// fn camera(screen: &thrum::TestScreen) -> thrum::Camera2d { screen.camera2d() }
    /// ```
    pub fn camera2d(&self) -> crate::Camera2d {
        self.0
            .screen
            .value()
            .unwrap_or(self.0.views[self.0.authority.state.scene].camera)
    }
}

impl TestGame {
    /// Gather the picture's ambient colour and lights, at the poses this picture shows, once
    /// its frame functions have dressed and drawn them.
    #[expect(
        clippy::print_stderr,
        reason = "publish the game-maker diagnostic in the hosted game"
    )]
    fn gather_lights(&mut self, page: &thrum_core::sim::PublicationPage, alpha: f32) {
        let state = &self.authority.state;
        let view = &self.views[state.scene];
        let screen = &mut self.screen;
        let ambient = screen
            .value::<crate::Lighting2d>()
            .unwrap_or_default()
            .ambient;
        let mut lights = std::mem::take(&mut screen.looks.get_mut().lights);
        let looks = screen.looks.borrow();
        let standing = screen.standing(state, &self.runtime, Source::Page(page));
        let showing = standing.showing(alpha, Some(&looks));
        let pose = |handle, entity| {
            let stood = (!state.tree.is_disabled(entity))
                .then(|| showing.place::<crate::Transform2d>(handle, entity))??;
            (!stood.hidden).then_some(stood.pose)
        };
        let mut diagnostics = Vec::new();
        lights.gather(
            &crate::frame::light::LightScene {
                scene: state.scene,
                label: view.label,
                declared: view.lighting,
                ambient,
                page,
                pose: &pose,
            },
            &mut diagnostics,
        );
        drop(looks);
        screen.looks.get_mut().lights = lights;
        for message in diagnostics {
            if self.hosted {
                eprintln!("{message}");
            }
            screen.diagnostics.push(message);
        }
    }

    /// Settle what `Draw3d` drew, now that the view and every pose are final.
    fn settle_drawn3d(
        &mut self,
        page: &thrum_core::sim::PublicationPage,
        [alpha, dt]: [f32; 2],
        viewport: Option<[f32; 2]>,
        most_particles: usize,
    ) {
        use crate::frame::{draw3d, particle::Particles};
        let screen = &mut self.screen;
        let looks = screen.looks.get_mut();
        let Some(mut drawn) = looks.drawn3d.take() else {
            return;
        };
        let mut particles = looks.particles.take().unwrap_or_default();
        let uses = screen.with_value::<draw3d::UsesDraw3d, _>(|uses| {
            uses.map(|uses| (uses.settle, uses.thrown.get(), uses.shapes.borrow().clone()))
        });
        if let (Some((settle, thrown, shapes)), Some(view)) = (uses, screen.view3d) {
            let looks = screen.looks.borrow();
            let standing =
                screen.standing(&self.authority.state, &self.runtime, Source::Page(page));
            let level = self.authority.state.level3d.view(None, crate::Num::ZERO);
            settle(
                &mut drawn,
                &mut particles,
                &draw3d::Settling {
                    now: screen.seconds_f64,
                    dt,
                    eye: view.eye,
                    showing: standing.showing(alpha, Some(&looks)),
                    events: self.frames_events.as_ref(),
                    most_particles,
                    amount: thrown * screen.with_value::<Particles, _>(Particles::share),
                    effects: &self.effects,
                    // A test reads all that there is, and a host draws what the picture shows.
                    sight: viewport
                        .filter(|_| self.hosted)
                        .map(|extent| draw3d::Settling::sight(view, extent)),
                    shapes: &shapes,
                    level,
                    roofs: self.hosted.then(|| draw3d::roof::Roofs::new(level)),
                },
            );
        }
        let looks = screen.looks.get_mut();
        for line in drawn.take_notices() {
            if self.hosted {
                crate::notice::say(&line);
            }
            screen.diagnostics.push(line);
        }
        looks.particles = Some(particles);
        looks.drawn3d = Some(drawn);
    }

    /// Gather a 3D picture's lamps, as [`Self::gather_lights`] does a 2D one's.
    #[expect(
        clippy::print_stderr,
        reason = "publish the game-maker diagnostic in the hosted game"
    )]
    fn gather_lamps(&mut self, page: &thrum_core::sim::PublicationPage, alpha: f32) {
        let state = &self.authority.state;
        if self.views[state.scene].camera3d.is_none() {
            return;
        }
        let screen = &mut self.screen;
        let mut lamps = std::mem::take(&mut screen.looks.get_mut().lamps);
        let looks = screen.looks.borrow();
        let standing = screen.standing(state, &self.runtime, Source::Page(page));
        let showing = standing.showing(alpha, Some(&looks));
        let place = |handle, entity| {
            (!state.tree.is_disabled(entity))
                .then(|| showing.shown::<crate::Transform3d>(handle, entity))?
        };
        let carrier = |entity| {
            let mut above =
                std::iter::successors(standing.parent(entity), |of| standing.parent(*of));
            above.find_map(|person| {
                let handle = standing.handle(person)?;
                let walks = page.component::<Stored<crate::Figure>>(handle).is_some()
                    || page.component::<Stored<crate::Walker3d>>(handle).is_some();
                let model = page
                    .component::<Stored<crate::Model>>(handle)
                    .filter(|_| walks)?;
                let stood = showing.shown::<crate::Transform3d>(handle, person)?;
                Some(crate::frame::light3d::Carrier::round(
                    person, &model.0, &stood,
                ))
            })
        };
        let drawn = looks.drawn3d.as_ref();
        let diagnostic = lamps.gather(
            &crate::frame::light3d::LightScene3d {
                label: self.views[state.scene].label,
                page,
                eye: screen.view3d.map_or([0.0; 3], |view| view.eye),
                limit: self.look.lamps as usize,
                models: &looks.models,
                level: &state.level3d.recipe,
                place: &place,
                carrier: &carrier,
                attached: &|carriers| standing.carried_by(carriers.iter().copied()),
                seconds: screen.seconds_f64,
            },
            drawn.map_or(&[], |drawn| &drawn.shown_lights),
        );
        drop(looks);
        screen.looks.get_mut().lamps = lamps;
        if let Some(message) = diagnostic {
            if self.hosted {
                eprintln!("{message}");
            }
            screen.diagnostics.push(message);
        }
    }

    /// Keep where a test's picture shows each sprite and shape.
    fn gather_sprite_poses(&mut self, page: &thrum_core::sim::PublicationPage, alpha: f32) {
        use crate::{Shape2d, Sprite, Transform2d};
        let state = &self.authority.state;
        let screen = &mut self.screen;
        let mut poses = std::mem::take(&mut screen.looks.get_mut().entity_poses);
        poses.clear();
        let looks = screen.looks.borrow();
        let standing = screen.standing(state, &self.runtime, Source::Page(page));
        let showing = standing.showing(alpha, Some(&looks));
        page.visit2::<Stored<Sprite>, Stored<Shape2d>>(|handle, stable, sprite, shape| {
            let entity = crate::Entity(stable.0);
            if sprite.is_none() && shape.is_none() || state.tree.is_disabled(entity) {
                return;
            }
            let stood = showing.shown::<Transform2d>(handle, entity);
            if let Some(stood) = stood.filter(|stood| !stood.hidden) {
                poses.insert(entity, stood.pose);
            }
        });
        drop(looks);
        screen.looks.get_mut().entity_poses = poses;
    }

    /// Where the world's entities stand in a picture of `page`, on this screen.
    pub(super) fn standing<'a>(
        &'a self,
        page: &'a thrum_core::sim::PublicationPage,
    ) -> Standing<'a> {
        let state = &self.authority.state;
        self.screen
            .standing(state, &self.runtime, Source::Page(page))
    }

    /// Where the committed world has its entities. It can be ahead of the last published page.
    pub(super) fn committed(&self) -> Standing<'_> {
        let source = Source::Committed(self.authority.program.bindings());
        self.screen
            .standing(&self.authority.state, &self.runtime, source)
    }
}
/// Settle the shapes a picture's frame functions drew, and a 2D picture's particles.
fn settle_drawing(
    screen: &mut crate::frame::ScreenState,
    viewport: Option<[f32; 2]>,
    max_particles: Option<usize>,
    effects: &std::collections::BTreeMap<u128, crate::frame::particle::EffectSpec>,
) {
    let camera = screen.value::<crate::Camera2d>().unwrap_or_default();
    let view = crate::frame::shape::ShapeView::from_camera(camera, viewport);
    let amount = screen.with_value(crate::frame::particle::Particles::share);
    let now = screen.seconds_f64;
    let looks = screen.looks.get_mut();
    let remaining = looks.sprite_limit.saturating_sub(looks.sprites.len());
    looks.shapes.settle(view, remaining);
    if let Some(max_particles) = max_particles {
        looks.settle_particles(now, max_particles, amount, effects);
    }
}

/// The doorways that a leaf stands in, and how much each muffles.
fn shut_doors(page: &thrum_core::sim::PublicationPage) -> Vec<(crate::doors3d::Doorway, f32)> {
    let mut doors = Vec::new();
    page.visit2::<Stored<crate::Door3d>, Stored<crate::Transform3d>>(|_, _, door, _| {
        let door = door.map(|door| &door.0);
        let shut = door.and_then(|door| Some((*door.doorway()?, door.muffles())));
        doors.extend(shut.filter(|(_, takes)| *takes > 0.0));
    });
    doors
}

/// Give the speaker what this picture's world and frame functions sound like.
pub(super) fn finish_sound(
    screen: &mut crate::frame::ScreenState,
    state: &crate::runtime::State,
    runtime: &thrum_core::sim::GameRuntime<crate::runtime::Authority>,
    page: &thrum_core::sim::PublicationPage,
    events: Option<&EventRing>,
    [alpha, dt]: [f32; 2],
    hosted: bool,
) {
    use crate::sound::{Ear, Place, Surroundings};
    let volumes = screen.with_value::<crate::Mix, _>(|mix| {
        let mix = mix.cloned().unwrap_or_default();
        [mix.master, mix.music, mix.effects]
    });
    let music = screen.with_value::<crate::Music, _>(|music| music.cloned().unwrap_or_default());
    let acoustics = screen
        .with_value::<crate::Acoustics, _>(|acoustics| acoustics.cloned().unwrap_or_default());
    let looks = screen.looks.borrow();
    let standing = screen.standing(state, runtime, Source::Page(page));
    let showing = standing.showing(alpha, Some(&looks));
    let deep = screen.heard3d.is_some();
    // Where this picture shows each entity, and through that what it is heard from.
    let stands = |handle, entity| {
        if deep {
            let stood = showing.place::<crate::Transform3d>(handle, entity)?;
            return Some(stood.pose.position);
        }
        let [x, y] = showing
            .place::<crate::Transform2d>(handle, entity)?
            .pose
            .position;
        Some([x, y, 0.0])
    };
    let doors = if deep { shut_doors(page) } else { Vec::new() };
    let place = match screen.heard3d {
        Some(view) => Place {
            doors: &doors,
            ear: Ear::deep(view),
            level: Some((state.level3d.view(None, crate::Num::ZERO), &acoustics)),
        },
        None => Place {
            doors: &doors,
            ear: Ear::flat(screen.value::<crate::Camera2d>().unwrap_or_default()),
            level: None,
        },
    };
    let around = Surroundings {
        place,
        volumes,
        seconds: screen.seconds_f64,
        dt,
        hosted,
    };
    let mut speaker = screen.speaker.borrow_mut();
    if deep {
        // What the player holds is nearer than any wall.
        let held: Vec<_> = looks.models.held().collect();
        let carried = showing.standing.carried_by(held.iter().copied());
        speaker.in_hand(held.into_iter().chain(carried));
    }
    speaker.find_spots(&|spot| {
        let spotted = showing.spot(spot, events)?;
        Some((spotted.at, spotted.held.is_some()))
    });
    speaker.finish(state, page, &stands, &music, around);
    for line in speaker.take_notices() {
        if hosted {
            crate::notice::say(&line);
        }
        screen.diagnostics.push(line);
    }
}

#[expect(
    clippy::print_stderr,
    reason = "publish the game-maker diagnostic in the hosted game"
)]
fn report_sprite_limit(screen: &mut crate::frame::ScreenState, hosted: bool) {
    let looks = screen.looks.get_mut();
    let limit = looks.sprite_limit;
    let unfit = looks.particles.as_mut();
    let unfit = unfit.map_or_else(Vec::new, |particles| particles.unfit_notices());
    for message in [
        looks.limit_diagnostic(),
        looks.shapes.limit_diagnostic(limit),
        looks.shapes.invalid_diagnostic(),
        looks
            .particles
            .as_mut()
            .and_then(|particles| particles.repeated_diagnostic()),
    ]
    .into_iter()
    .flatten()
    .chain(unfit)
    {
        if hosted {
            eprintln!("{message}");
        }
        screen.diagnostics.push(message);
    }
}
