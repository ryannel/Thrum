use std::{
    cell::{Cell, RefCell},
    num::NonZeroU32,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_app::{Edits, Game, GameError, Gpu, InlineWorld, PointerEvent, Prepared};
use thrum_asset_gpu::CookedSource;
use thrum_controls::Controls;
use thrum_core::{
    ClockConfig, ClockState, TickClock,
    sim::{PublicationPage, WorldAdvance, WorldPublication},
};
use thrum_render::{
    abi::MaterialRecord,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource, SpriteSceneRequests},
    solid::Solid,
    sprite::{
        SpriteAppearanceChange, SpriteFrame, SpriteLight, SpritePicture, SpritePose, SpriteRow,
        SpriteSink, SpriteView,
    },
    synthetic::{FrameLighting, PictureRows, SyntheticPointLight},
};

use super::{
    super::assets::Assets,
    hosted_assets::{AssetReader, sprite_pose},
};

use crate::{
    Camera2d, Color, Entity, Key, Player, Shape2d, Sprite, TestGame, Transform2d, data::Stored,
};

mod lands;
mod level_models;
pub(super) mod loading;
mod look;
mod meshes;
mod outdoors;
mod picture;
#[cfg(all(feature = "dev", target_os = "macos"))]
mod pixel;
pub(in crate::game) mod props;
pub(super) mod scene_state;
mod shapes;
mod solids;
use scene_state::SceneState;
use shapes::{push_drawn_shapes, push_particles, shape_row, shape_sprite_scene};

#[cfg(any(target_os = "macos", target_os = "ios"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

#[cfg(feature = "multiplayer")]
use super::super::multiplayer::live::RunningGame;
#[cfg(not(feature = "multiplayer"))]
type RunningGame = TestGame;

#[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
pub(super) mod content;
mod extraction;
#[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
mod frame_costs;
#[cfg(feature = "ui")]
pub(in crate::game) mod interface;
#[cfg(feature = "dev")]
mod pictures;
#[cfg(all(feature = "dev", target_os = "macos"))]
mod reload;
mod shader_inputs;
#[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
pub(super) mod shaders;
use extraction::Retained;

#[cfg(all(feature = "ui", target_os = "macos"))]
type WindowInterface = Arc<Mutex<Option<serde_json::Value>>>;

#[cfg(feature = "dev")]
#[derive(Default)]
struct DevFrames {
    active: std::sync::atomic::AtomicBool,
    latest: Mutex<Option<thrum_render::runtime::FrameSample>>,
    pictures: Mutex<pictures::Pictures>,
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    costs: Mutex<frame_costs::Mail>,
}

#[cfg(feature = "dev")]
impl DevFrames {
    fn active(&self) -> bool {
        self.active.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn set_active(&self, active: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        if self.active.swap(active, Relaxed) && !active {
            self.latest.lock().expect("frame timing").take();
        }
    }
}

#[cfg(all(feature = "dev", target_os = "macos"))]
struct FocusOnOpen;

#[expect(
    clippy::struct_excessive_bools,
    reason = "the window's last readings are independent of one another"
)]
pub(super) struct Hosted {
    game: Option<RunningGame>,
    /// Optional hardware a 3D game's look draws with, asked for when its device opens.
    hardware: Vec<thrum_render::capabilities::HardwareRequest>,
    /// Draw at the picture's own size whatever it costs, where nobody plays to feel the rate.
    #[cfg(target_os = "macos")]
    offscreen: bool,
    /// Draw all of a picture before it is taken, with nothing that would come a moment later.
    #[cfg(target_os = "macos")]
    still: bool,
    prefer_apple_tile_with: &'static [thrum_render::capabilities::HardwareFeature],
    assets: Assets,
    cooked: Option<CookedSource>,
    input: SharedInput,
    controls: Controls,
    settings_revision: u64,
    settings_count: usize,
    seen_reload_generation: u64,
    #[cfg(feature = "dev")]
    tools_key: Option<(Key, bool)>,
    #[cfg(feature = "dev")]
    dev_frames: Option<Arc<DevFrames>>,
    #[cfg(all(feature = "dev", target_os = "macos"))]
    dev_front: Option<FocusOnOpen>,
    #[cfg(all(feature = "dev", target_arch = "wasm32"))]
    tools_url: Option<String>,
    #[cfg(feature = "ui")]
    has_interface: bool,
    capture: bool,
    raw_pointer: bool,
    queue_pointer: bool,
    scene_entry: Option<super::scene_entry::Report>,
    #[cfg(target_os = "macos")]
    proof_input: Option<std::path::PathBuf>,
    #[cfg(target_os = "macos")]
    window_witness: Option<WindowWitness>,
    #[cfg(all(feature = "ui", target_os = "macos"))]
    interface_script: Option<thrum_app::InterfaceScript>,
    #[cfg(all(feature = "ui", target_os = "macos"))]
    window_interface: WindowInterface,
    #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
    ticket_clipboard: TicketClipboard,
    pad: Option<Box<dyn PadRoute>>,
    /// The cost rows of completed pictures, while the page's `window.thrum.costs` records them.
    #[cfg(target_arch = "wasm32")]
    costs: Option<Vec<serde_json::Value>>,
    #[cfg(target_arch = "wasm32")]
    last_particles: std::rc::Rc<Cell<(u64, usize)>>,
}

/// A shell's gamepad route: the pad's current reading each frame, and the sink for rumble.
pub(super) trait PadRoute: Send {
    /// The pad as it reads now; a disconnected reading when no pad is connected.
    fn read(&mut self) -> crate::__derive::PadReading;
    /// Play a rumble pulse the game asked for while a pad was connected.
    fn rumble(&mut self, pulse: crate::frame::RumblePulse);
}

#[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
type TicketClipboard = Arc<Mutex<ClipboardExchange>>;

#[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
#[derive(Default)]
struct ClipboardExchange {
    copy: Option<String>,
    written: Option<bool>,
}

#[cfg(target_os = "macos")]
struct WindowWitness {
    file: std::fs::File,
    taps_remaining: u8,
}

fn mouse_key(button: usize) -> Option<Key> {
    [Key::MouseLeft, Key::MouseRight, Key::MouseMiddle]
        .get(button)
        .copied()
}

pub(super) type SharedInput = Arc<Mutex<Vec<DeviceEvent>>>;

pub(super) enum DeviceEvent {
    Key(Key, bool),
    Pointer(PointerEvent),
    #[cfg(feature = "ui")]
    Interface(thrum_ui::Event<thrum_app::KeyCode>),
    FocusLost,
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    Rewind(usize),
    #[cfg(all(feature = "dev", target_os = "macos"))]
    OpenTools,
}

impl Hosted {
    pub(super) fn input(&self) -> SharedInput {
        Arc::clone(&self.input)
    }

    pub(super) fn new(
        game: TestGame,
        assets: Assets,
        cooked: Option<CookedSource>,
    ) -> crate::Result<Self> {
        #[cfg(feature = "multiplayer")]
        let game = RunningGame::Solo(Box::new(game));
        Self::with_game(game, assets, cooked)
    }

    /// Draw for a file or an agent rather than a window. A 3D game's picture then keeps its size:
    /// other work on the machine would otherwise shrink it, and nobody plays to feel the rate.
    #[cfg(target_os = "macos")]
    pub(super) fn offscreen(mut self) -> Self {
        self.offscreen = true;
        self
    }

    /// Draw for whoever looks at one picture at a time. Ground that would come up in the next
    /// moments of play is there in this one.
    #[cfg(target_os = "macos")]
    pub(super) fn still(mut self) -> Self {
        self.still = true;
        self.offscreen()
    }

    pub(super) fn with_game(
        mut game: RunningGame,
        assets: Assets,
        cooked: Option<CookedSource>,
    ) -> crate::Result<Self> {
        game.hosted = true;
        game.authority.events.clear();
        game.screen.figures.know(&assets);
        if !assets.effects.is_empty() {
            game.install_effects(assets.effects.clone());
        }
        #[cfg(feature = "sound")]
        let deep = game.is_3d();
        #[cfg(all(feature = "sound", any(target_os = "macos", target_os = "ios")))]
        {
            game.screen.speaker.get_mut().hearer = assets.hearer.clone();
            crate::sound::output::attach(
                game.screen.speaker.get_mut(),
                &assets.sounds,
                &assets.tracks,
                assets.store.as_deref(),
                deep,
            );
        }
        #[cfg(all(feature = "sound", target_arch = "wasm32"))]
        crate::sound::output::attach(
            game.screen.speaker.get_mut(),
            &assets.sounds,
            &assets.tracks,
            cooked.as_ref(),
            deep,
        );
        let mut controls = game.settings_panel(true)?.controls;
        let settings_count = controls.specs().len();
        if settings_count != 0 {
            thrum_app::profile::declare(&mut controls)
                .map_err(|error| crate::Error::invalid("game panel", error.to_string()))?;
        }
        let look = if game.is_3d() {
            game.look.drawn()
        } else {
            thrum_render::look::Look::reference()
        };
        Ok(Self {
            hardware: hardware(&look),
            prefer_apple_tile_with: look.prefer_apple_tile_with(),
            #[cfg(target_os = "macos")]
            offscreen: false,
            #[cfg(target_os = "macos")]
            still: false,
            #[cfg(feature = "ui")]
            has_interface: assets.has_pictures()
                || game.frames.iter().flatten().any(|frame| frame.uses_ui)
                || game.has_touch_bindings(),
            #[cfg(feature = "dev")]
            tools_key: game
                .dev_link
                .is_some()
                .then_some(game.dev_key)
                .flatten()
                .map(|key| (key, false)),
            #[cfg(all(feature = "dev", target_os = "macos"))]
            dev_front: None,
            #[cfg(all(feature = "dev", target_arch = "wasm32"))]
            tools_url: None,
            #[cfg(feature = "dev")]
            dev_frames: game.dev_link.is_some().then(Arc::default),
            game: Some(game),
            assets,
            cooked,
            input: Arc::default(),
            settings_revision: controls.revision(),
            controls,
            settings_count,
            seen_reload_generation: 0,
            capture: false,
            raw_pointer: false,
            queue_pointer: true,
            scene_entry: None,
            #[cfg(target_os = "macos")]
            proof_input: None,
            #[cfg(target_os = "macos")]
            window_witness: None,
            #[cfg(all(feature = "ui", target_os = "macos"))]
            interface_script: None,
            #[cfg(all(feature = "ui", target_os = "macos"))]
            window_interface: Arc::default(),
            #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
            ticket_clipboard: Arc::default(),
            pad: None,
            #[cfg(target_arch = "wasm32")]
            costs: None,
            #[cfg(target_arch = "wasm32")]
            last_particles: std::rc::Rc::new(Cell::new((0, 0))),
        })
    }

    /// Start or stop recording cost rows, with GPU timing, and hand back the rows recorded since
    /// the last call.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn record_costs(&mut self, on: bool) -> Vec<serde_json::Value> {
        let rows = self.costs.take().unwrap_or_default();
        if on {
            self.costs = Some(Vec::new());
        }
        rows
    }

    /// Read the shell's gamepad route each frame and send it the game's rumble.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn use_pad(&mut self, pad: Box<dyn PadRoute>) {
        self.pad = Some(pad);
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn request_window_focus(&mut self) {
        self.dev_front = Some(FocusOnOpen);
    }

    #[cfg(all(feature = "dev", target_arch = "wasm32"))]
    pub(super) fn tools_url(&mut self, url: Option<String>) {
        self.tools_url = url;
    }

    #[cfg(feature = "dev")]
    pub(super) fn is_tools_key(&self, code: thrum_app::KeyCode) -> bool {
        self.tools_key
            .is_some_and(|(binding, _)| key(code) == Some(binding))
    }

    #[cfg(feature = "dev")]
    fn tools_key(&mut self, code: thrum_app::KeyCode, pressed: bool) -> bool {
        key(code).is_some_and(|key| self.tools_press(key, pressed))
    }

    #[cfg(feature = "dev")]
    pub(super) fn tools_pointer(&mut self, button: usize, pressed: bool) -> bool {
        mouse_key(button).is_some_and(|key| self.tools_press(key, pressed))
    }

    #[cfg(feature = "dev")]
    fn tools_press(&mut self, key: Key, pressed: bool) -> bool {
        let Some((binding, held)) = &mut self.tools_key else {
            return false;
        };
        if key != *binding {
            return false;
        }
        let opens = pressed && !*held;
        *held = pressed;
        if opens {
            #[cfg(target_os = "macos")]
            self.input
                .lock()
                .expect("platform input")
                .push(DeviceEvent::OpenTools);
            #[cfg(target_arch = "wasm32")]
            if let Some(window) = web_sys::window()
                && let Some(url) = &self.tools_url
            {
                drop(window.open_with_url_and_target_and_features(
                    url,
                    "_blank",
                    "popup,noopener,width=760,height=760",
                ));
            }
        }
        true
    }

    pub(super) fn report_entries(&mut self, entry: super::scene_entry::Report) {
        self.scene_entry = Some(entry);
    }

    #[cfg(target_os = "macos")]
    pub(super) fn proof_input(&mut self, path: std::path::PathBuf) {
        self.proof_input = Some(path);
    }

    #[cfg(target_os = "macos")]
    pub(super) fn rate(&self) -> u32 {
        self.game
            .as_ref()
            .expect("unprepared game")
            .authority
            .program
            .rate()
    }
    #[cfg(target_os = "ios")]
    pub(super) async fn prepare_ios(
        &mut self,
        gpu: Gpu<'_>,
    ) -> Result<FrameHost<World, Source>, GameError> {
        Ok(Box::pin(self.prepare_scene(gpu, |source| source))
            .await?
            .host)
    }

    async fn prepare_scene<V: SceneSource<Arc<PublicationPage>>>(
        &mut self,
        gpu: Gpu<'_>,
        map_source: impl FnOnce(Source) -> V,
    ) -> Result<Prepared<World, V>, GameError> {
        let game = self
            .game
            .take()
            .ok_or_else(|| GameError::Rejected("game was already prepared".into()))?;
        let capacity = u32::try_from(game.runtime.read().capacity()).unwrap_or(u32::MAX);
        let settings = ClockConfig {
            tick_hz: NonZeroU32::new(game.authority.program.rate()).expect("validated tick rate"),
            max_queued_ticks: NonZeroU32::new(32).expect("nonzero queue"),
            max_ticks_per_call: NonZeroU32::new(32).expect("nonzero callback limit"),
        };
        let game = SceneState::new(game);
        #[cfg(feature = "dev")]
        if let Some(link) = &mut game.borrow_mut().dev_link {
            let adapter = gpu.capabilities.adapter();
            #[cfg(target_os = "macos")]
            let pid = Some(std::process::id());
            #[cfg(not(target_os = "macos"))]
            let pid = None::<u32>;
            link.adapter = Some(serde_json::json!({
                "name":adapter.name,
                "backend":format!("{:?}",adapter.backend),
                "device_type":format!("{:?}",adapter.device_type),
                "fallback":adapter.device_type==wgpu::DeviceType::Cpu,
                "generation":gpu.capabilities.generation(),
                "pid":pid,
            }));
        }
        #[cfg(feature = "ui")]
        let interface = self
            .has_interface
            .then(|| interface::Display::new(&game.borrow_mut().theme))
            .transpose()?
            .map(SceneState::new);
        let clock = {
            let mut clock = TickClock::new(settings, Duration::ZERO).map_err(rejected)?;
            if game.borrow_mut().presentation_paused() {
                clock.pause();
            }
            clock
        };
        let mut world = World {
            #[cfg(feature = "ui")]
            interface: interface.clone(),
            #[cfg(all(feature = "ui", target_os = "macos"))]
            window_interface: self
                .interface_script
                .as_ref()
                .map(|_| Arc::clone(&self.window_interface)),
            #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
            pointer_position: [0.0; 2],
            #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
            pointer_buttons: [false; 3],
            scene_entry: self.scene_entry.take(),
            #[cfg(target_os = "macos")]
            proof_input: self.proof_input.take(),
            #[cfg(target_os = "macos")]
            window_record: self
                .window_witness
                .as_ref()
                .map(|witness| witness.file.try_clone())
                .transpose()
                .map_err(rejected)?,

            game: game.clone(),
            input: Arc::clone(&self.input),
            clock,
            host_paused: false,
            #[cfg(feature = "dev")]
            dev_frames: self.dev_frames.clone(),
            #[cfg(feature = "dev")]
            next_dev_frame: None,
            overload: None,
            pad: self.pad.take(),
            loading: None,
            held: false,
        };
        if let Some(entry) = &mut world.scene_entry {
            entry.publish(&game.borrow_mut());
        }
        // A game can put a shape and a cooked sprite on the same entity.
        // Keep their renderer slots distinct without growing shape-only hosts.
        let sprite_capacity = if self.assets.frames.is_empty() {
            0
        } else {
            capacity
        };
        let frame_capacity = capacity
            .saturating_add(2048)
            .saturating_add(game.borrow_mut().max_particle_capacity());
        let tile_capacity = if self.assets.tiles.values().any(|tiles| !tiles.is_empty()) {
            frame_capacity
        } else {
            0
        };
        let mut scene = shape_sprite_scene(frame_capacity);
        scene.set_lighting(scene_lighting(&game.borrow_mut().views));
        if !self.assets.shaders.is_empty() {
            let game = game.borrow_mut();
            self.assets.shaders.retain(|name, _| {
                game.views
                    .iter()
                    .any(|view| view.shader.is_some_and(|asset| asset.0 == name))
            });
        }
        scene.world_capacity = capacity
            .checked_add(sprite_capacity)
            .and_then(|total| total.checked_add(tile_capacity))
            .ok_or_else(|| rejected("too many world sprite slots"))?;
        let cooked = self.cooked.clone();
        let (assets, contribution) = AssetReader::prepare(
            std::mem::take(&mut self.assets),
            self.cooked.take(),
            &mut scene,
            (&game.borrow_mut(), true),
        )?;
        world.loading.clone_from(&assets.loading);
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        if let Some(link) = &mut game.borrow_mut().dev_link {
            link.cooked = contribution
                .as_ref()
                .map(thrum_asset_gpu::CookedAssets::stats);
            if let Some(frames) = &self.dev_frames {
                frames.costs.lock().expect("frame costs").lease = contribution
                    .as_ref()
                    .map(thrum_asset_gpu::CookedAssets::lease);
            }
        }
        let solids = {
            let game = game.borrow_mut();
            game.is_3d().then(|| {
                Solid::new(solids::Solids::new(
                    &game,
                    capacity,
                    gpu.capabilities,
                    cooked,
                ))
            })
        };
        let source = Source {
            game,
            solids,
            clouds: None,
            clock: Cell::new(Duration::ZERO),
            drawn: Cell::new(false),
            picture: None,
            rows: Vec::with_capacity(capacity as usize + 32),
            changes: Vec::new(),
            lights: Vec::new(),
            shader_values: Vec::new(),
            prior_submission: Cell::new(None),
            #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
            ticket_clipboard: Arc::clone(&self.ticket_clipboard),
            #[cfg(feature = "ui")]
            interface,
            #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
            interface_output: None,
            assets,
            retained: RefCell::new(Retained::new(capacity, sprite_capacity, tile_capacity)),
            reload_generation: 0,
            dropped_drawn: 0,
            #[cfg(target_arch = "wasm32")]
            last_particles: std::rc::Rc::clone(&self.last_particles),
        };
        #[cfg(target_os = "macos")]
        world.record(gpu.capabilities)?;
        #[cfg(target_os = "macos")]
        let governed = !self.offscreen;
        #[cfg(not(any(target_os = "macos", thrum_flat)))]
        let governed = true;
        #[cfg(target_os = "macos")]
        let still = self.still;
        #[cfg(not(target_os = "macos"))]
        let still = false;
        let hills = lands::ground(source.solids.as_deref(), still);
        let (mut host, sky) = if source.solids.is_some() {
            #[cfg(thrum_flat)]
            return Err(FrameError::InvalidState("this program holds 2D scenes only").into());
            #[cfg(not(thrum_flat))]
            Box::pin(picture::prepare3d(gpu, world, source, governed, map_source)).await?
        } else {
            let host = FrameHost::new_2d_preparing(
                gpu.capabilities,
                gpu.queue,
                picture::config(&gpu),
                world,
                map_source(source),
                scene,
                SpriteSceneRequests::default(),
            )
            .await?;
            (host, None)
        };
        outdoors::attach(&mut host, contribution, hills, sky)?;
        host.finish_preparation();
        Ok(Prepared::inline(host))
    }

    #[cfg(all(feature = "ui", target_os = "macos"))]
    pub(super) fn script_window(&mut self, input: std::path::PathBuf) {
        let output = input.with_extension("record.json");
        self.interface_script = Some(thrum_app::InterfaceScript { input, output });
    }

    #[cfg(target_os = "macos")]
    pub(super) fn watch_window(
        &mut self,
        path: &std::path::Path,
        prove_pointer: bool,
    ) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(path)?;
        writeln!(file, "pid {}", std::process::id())?;
        self.window_witness = Some(WindowWitness {
            file,
            taps_remaining: if prove_pointer { 2 } else { 0 },
        });
        Ok(())
    }
}

/// The optional hardware to open a game's device with.
fn hardware(look: &thrum_render::look::Look) -> Vec<thrum_render::capabilities::HardwareRequest> {
    #[cfg_attr(
        not(native_pinned_metal),
        expect(unused_mut, reason = "only pinned Metal asks for more")
    )]
    let mut requests = look.hardware_requests().to_vec();
    #[cfg(native_pinned_metal)]
    {
        use thrum_render::capabilities::{HardwareFeature, HardwareRequest};
        requests.extend(
            [
                HardwareFeature::MetalShaderPassthrough,
                HardwareFeature::MetalPipelineArchive,
            ]
            .map(|feature| HardwareRequest {
                feature,
                required: false,
            }),
        );
    }
    requests
}

#[derive(Clone, Default)]
pub(super) struct ScreenEdits {
    settings: Vec<(String, serde_json::Value)>,
    #[cfg(feature = "ui")]
    output: Option<thrum_app::OutputMetrics>,
}

impl Edits for ScreenEdits {
    fn merge(self, newer: Self) -> Self {
        let mut settings = self.settings;
        settings.extend(newer.settings);
        Self {
            settings,
            #[cfg(feature = "ui")]
            output: newer.output.or(self.output),
        }
    }

    fn is_empty(&self) -> bool {
        #[cfg(feature = "ui")]
        {
            self.output.is_none() && self.settings.is_empty()
        }
        #[cfg(not(feature = "ui"))]
        {
            self.settings.is_empty()
        }
    }
}

impl Game for Hosted {
    type World = World;
    type Scene = Source;
    type Edits = ScreenEdits;
    type Readback = Readback;

    fn hardware_requests(&self) -> &[thrum_render::capabilities::HardwareRequest] {
        &self.hardware
    }

    fn prefer_apple_tile_with(&self) -> &[thrum_render::capabilities::HardwareFeature] {
        self.prefer_apple_tile_with
    }

    #[cfg(target_os = "macos")]
    fn mac_scene_kind(&self) -> thrum_render::runtime::SceneKind {
        if matches!(&self.game, Some(game) if game.is_3d()) {
            thrum_render::runtime::SceneKind::ThreeD
        } else {
            thrum_render::runtime::SceneKind::TwoD
        }
    }

    #[cfg(target_os = "macos")]
    fn inline_world(
        world: &mut World,
    ) -> Option<&mut dyn InlineWorld<Page = <World as FrameWorld>::Page>> {
        Some(world)
    }

    async fn prepare<'a>(
        &'a mut self,
        gpu: Gpu<'a>,
        _: Box<dyn Fn() + Send>,
    ) -> Result<Prepared<World, Source>, GameError> {
        Box::pin(self.prepare_scene(gpu, std::convert::identity)).await
    }

    fn controls(&self) -> &Controls {
        &self.controls
    }
    fn controls_mut(&mut self) -> &mut Controls {
        &mut self.controls
    }

    #[cfg(feature = "dev")]
    fn shortcut_key(&mut self, code: thrum_app::KeyCode, pressed: bool, repeat: bool) -> bool {
        if repeat {
            self.is_tools_key(code)
        } else {
            self.tools_key(code, pressed)
        }
    }

    fn key(
        &mut self,
        code: thrum_app::KeyCode,
        pressed: bool,
    ) -> Result<thrum_app::KeyResponse, GameError> {
        #[cfg(feature = "dev")]
        if self.tools_key(code, pressed) {
            return Ok(thrum_app::KeyResponse::Input);
        }
        #[cfg(feature = "ui")]
        if self.has_interface {
            self.interface_input(
                thrum_app::interface_key(code, pressed, false, false),
                Duration::ZERO,
            )?;
            return Ok(thrum_app::KeyResponse::Input);
        }
        if let Some(key) = key(code) {
            self.input
                .lock()
                .expect("platform input")
                .push(DeviceEvent::Key(key, pressed));
            Ok(thrum_app::KeyResponse::Input)
        } else {
            Ok(thrum_app::KeyResponse::Ignored)
        }
    }

    fn pointer_capture(&self) -> Option<bool> {
        self.queue_pointer.then_some(self.capture)
    }

    fn raw_pointer(&self) -> bool {
        self.raw_pointer
    }

    fn pointer_event(&mut self, event: PointerEvent) {
        #[cfg(all(feature = "dev", target_os = "macos"))]
        if let PointerEvent::Button(button, pressed) = event
            && self.tools_pointer(button, pressed)
        {
            return;
        }
        let mut input = self.input.lock().expect("platform input");
        input.push(DeviceEvent::Pointer(event));
        #[cfg(target_os = "macos")]
        if let PointerEvent::Captured(captured) = event
            && let Some(witness) = &mut self.window_witness
        {
            use std::io::Write;
            drop(writeln!(witness.file, "pointer {captured}"));
            // Advance from the window's acknowledgement of a requested grab or release.
            // A release caused by loss of focus must not advance the proof.
            if captured == self.capture
                && matches!((witness.taps_remaining, captured), (2, true) | (1, false))
            {
                witness.taps_remaining -= 1;
                input.extend([
                    DeviceEvent::Key(Key::Tab, true),
                    DeviceEvent::Key(Key::Tab, false),
                ]);
                drop(writeln!(witness.file, "input Tab"));
            }
        }
    }

    fn focus_lost(&mut self) -> Result<(), GameError> {
        #[cfg(feature = "dev")]
        if let Some((_, held)) = &mut self.tools_key {
            *held = false;
        }
        self.input
            .lock()
            .expect("platform input")
            .push(DeviceEvent::FocusLost);
        Ok(())
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    fn wants_window_focus(&self) -> bool {
        self.dev_front.is_some()
    }

    #[cfg(any(feature = "dev", target_arch = "wasm32"))]
    fn frame_timing_demand(&self) -> Option<bool> {
        #[cfg(target_arch = "wasm32")]
        if self.costs.is_some() {
            return Some(true);
        }
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        return self
            .dev_frames
            .as_deref()
            .map(|frames| frames.active() || frames.costs.lock().expect("frame costs").gpu);
        #[cfg(all(feature = "dev", target_os = "ios"))]
        return self.dev_frames.as_deref().map(DevFrames::active);
        #[cfg(not(feature = "dev"))]
        None
    }

    #[cfg(any(feature = "dev", target_arch = "wasm32"))]
    fn observe_frame(&mut self, sample: &thrum_render::runtime::FrameSample) {
        #[cfg(target_arch = "wasm32")]
        if let Some(rows) = &mut self.costs {
            let mut row = super::costs::row(sample);
            let (ns, alive) = self.last_particles.get();
            if let Some(map) = row.as_object_mut() {
                map.insert("particles_cpu_ns".into(), serde_json::json!(ns));
                map.insert("particles_alive".into(), serde_json::json!(alive));
            }
            rows.push(row);
        }
        #[cfg(feature = "dev")]
        if let Some(frames) = &self.dev_frames {
            if frames.active() && sample.timing_requested {
                *frames.latest.lock().expect("frame timing") = Some(sample.clone());
            }
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            frames.costs.lock().expect("frame costs").observe(sample);
        }
    }

    #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
    fn picture_request(&self) -> Option<u64> {
        let frames = self.dev_frames.as_ref()?;
        if frames.pictures.lock().expect("dev pictures").too_early() {
            return None;
        }
        let request = frames.pictures.lock().expect("dev pictures").request;
        frames.costs.lock().expect("frame costs").armed_picture = request;
        request
    }

    #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
    fn observe_picture(
        &mut self,
        id: u64,
        image: Result<thrum_render::runtime::SubmittedImage, FrameError>,
    ) {
        if let Some(frames) = &self.dev_frames {
            pictures::receive(&frames.pictures, id, image);
        }
    }

    fn take_edits(&mut self) -> (ScreenEdits, Option<bool>) {
        (self.frame_edits(), None)
    }

    #[cfg_attr(
        not(feature = "ui"),
        expect(
            clippy::needless_update,
            reason = "without the interface, settings is the only field"
        )
    )]
    fn frame_edits(&mut self) -> ScreenEdits {
        let changes = self
            .controls
            .changed_since(self.settings_revision)
            .filter(|id| id.index() < self.settings_count)
            .filter_map(|id| {
                let spec = &self.controls.specs()[id.index()];
                let value = match (spec.kind(), self.controls.value(id)) {
                    (
                        thrum_controls::Kind::Slider { display, .. },
                        thrum_controls::Value::Number(n),
                    ) => serde_json::json!(display.to_display(*n)),
                    (thrum_controls::Kind::Toggle, thrum_controls::Value::Flag(on)) => {
                        serde_json::json!(on)
                    }
                    _ => return None,
                };
                Some((spec.key().to_owned(), value))
            })
            .collect();
        self.settings_revision = self.controls.revision();
        ScreenEdits {
            settings: changes,
            ..ScreenEdits::default()
        }
    }
    fn replay(&self) -> ScreenEdits {
        ScreenEdits::default()
    }

    #[cfg(feature = "ui")]
    fn wants_interface_input(&self) -> bool {
        self.has_interface
    }

    #[cfg(feature = "ui")]
    fn wants_interface_output(&self) -> bool {
        // A live edit can introduce the first UI while the window stays put.
        #[cfg(all(feature = "dev", target_os = "macos"))]
        if self.dev_frames.is_some() {
            return true;
        }
        self.has_interface
    }

    #[cfg(feature = "ui")]
    fn interface_output(&mut self, output: thrum_app::OutputMetrics) -> ScreenEdits {
        ScreenEdits {
            output: Some(output),
            ..ScreenEdits::default()
        }
    }

    #[cfg(feature = "ui")]
    fn interface_input(
        &mut self,
        event: thrum_ui::Event<thrum_app::KeyCode>,
        _: Duration,
    ) -> Result<thrum_app::KeyResponse, GameError> {
        #[cfg(feature = "dev")]
        {
            use thrum_ui::{Contact, Event};
            let consumed = match &event {
                Event::Press {
                    contact: Contact::Key(code),
                    ..
                }
                | Event::Repeat(Contact::Key(code)) => self.tools_key(*code, true),
                Event::Release(Contact::Key(code), _) | Event::Cancel(Contact::Key(code)) => {
                    self.tools_key(*code, false)
                }
                Event::Press {
                    contact: Contact::Pointer(button),
                    ..
                } => self.tools_pointer(usize::from(*button), true),
                Event::Release(Contact::Pointer(button), _)
                | Event::Cancel(Contact::Pointer(button)) => {
                    self.tools_pointer(usize::from(*button), false)
                }
                Event::Interrupted => {
                    if let Some((_, held)) = &mut self.tools_key {
                        *held = false;
                    }
                    false
                }
                _ => false,
            };
            if consumed {
                return Ok(thrum_app::KeyResponse::Input);
            }
        }
        self.input
            .lock()
            .expect("platform input")
            .push(DeviceEvent::Interface(event));
        Ok(thrum_app::KeyResponse::Input)
    }

    #[cfg(all(feature = "ui", target_os = "macos"))]
    fn interface_script(&self) -> Option<&thrum_app::InterfaceScript> {
        self.interface_script.as_ref()
    }

    #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
    fn take_clipboard_copy(&mut self) -> Option<String> {
        self.ticket_clipboard
            .lock()
            .expect("ticket clipboard")
            .copy
            .take()
    }

    #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
    fn clipboard_result(&mut self, access: thrum_app::ClipboardAccess, allowed: bool) {
        if matches!(access, thrum_app::ClipboardAccess::Write) {
            self.ticket_clipboard
                .lock()
                .expect("ticket clipboard")
                .written = Some(allowed);
        }
    }

    #[cfg(all(feature = "ui", target_os = "macos"))]
    fn interface_witness(&self) -> Option<String> {
        self.window_interface
            .lock()
            .expect("window interface witness")
            .as_ref()
            .map(serde_json::Value::to_string)
    }

    fn apply(host: &mut FrameHost<World, Source>, edits: ScreenEdits) -> Result<(), GameError> {
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        content::apply(host);
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        shaders::apply(host);
        #[cfg(all(feature = "dev", target_os = "macos"))]
        reload::apply_pending(host)?;
        #[cfg(feature = "dev")]
        picture::report_look(host);
        if let Some(why) = host.device_capabilities().take_ray_failure() {
            crate::notice::say(&format!(
                "thrum: this picture goes on without rays, because they could not be made ready: {why}"
            ));
        }
        let prior = host.last_submission();
        let source = host.continuous_source_mut();
        source.begin_frame(prior);
        if !edits.settings.is_empty() {
            let mut game = source.game.borrow_mut();
            for (key, value) in edits.settings {
                game.panel_edit_from_screen(&key, &value)
                    .map_err(rejected)?;
            }
        }
        #[cfg(feature = "ui")]
        if let Some(output) = edits.output {
            #[cfg(all(feature = "dev", target_os = "macos"))]
            {
                source.interface_output = Some(output);
            }
            if let Some(interface) = &source.interface {
                interface.borrow_mut().output(output);
            }
        }
        Ok(())
    }

    fn readback(host: &FrameHost<World, Source>) -> Readback {
        let latest = host.last_submission();
        let source = host.source();
        let reload_generation = source.reload_generation;
        let mut game = source.game.borrow_mut();
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        if let Some(frames) = &host.world().dev_frames {
            let mut mail = frames.costs.lock().expect("frame costs");
            if let Some((session, submission)) = mail.captured(latest)
                && game.dev_link.is_some()
            {
                let bound = frame_costs::bound(
                    session,
                    submission,
                    game.digest(),
                    mail.call.take(),
                    thrum_app::frame_costs::declared(host),
                    mail.sheets(),
                    frame_costs::row_storage(host),
                    game.seen_solid().or_else(|| {
                        let view = source.picture.as_ref()?.view;
                        Some(crate::dev::costs::Seen::Flat(
                            view.centre,
                            view.pixels_per_unit,
                        ))
                    }),
                    game.is_3d()
                        .then(|| thrum_app::frame_costs::scene(host, &game.look.drawn())),
                );
                let link = game.dev_link.as_mut().expect("attached tool");
                link.costs.bind(bound);
                mail.join(&mut link.costs);
            }
        }
        #[cfg_attr(
            not(target_os = "macos"),
            expect(unused_variables, reason = "only the Mac window records submissions")
        )]
        let submitted = source.commit_submission(&mut game, latest);
        let wants_pointer = game.wants_pointer();
        let raw_pointer = game.wants_raw_pointer();
        let settings = game.has_settings().then(|| {
            game.settings_panel_clamping(true)
                .map(|(panel, _)| panel.controls)
        });
        drop(game);
        #[cfg(target_os = "macos")]
        if submitted && let Some(mut file) = host.world().window_record.as_ref() {
            use std::io::Write;
            drop(writeln!(file, "picture {}", host.world().witness()));
        }
        #[cfg(all(feature = "ui", target_os = "macos"))]
        if submitted && let Some(record) = &host.world().window_interface {
            let world = host.world().witness();
            let shown = &world["interface"];
            let boxes = shown["layout"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| serde_json::json!([row["node"], row["origin"], row["size"]]))
                .collect::<Vec<_>>();
            *record.lock().expect("window interface witness") = Some(serde_json::json!({
                "drawn": latest,
                "scale": shown["scale"],
                "boxes": boxes,
                "world": world,
                "wants_pointer": wants_pointer,
            }));
        }
        Readback {
            #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
            has_interface: source.interface.is_some(),
            wants_pointer,
            raw_pointer,
            settings: settings.and_then(crate::Result::ok),
            reload_generation,
        }
    }

    fn observe(&mut self, readback: Readback) {
        self.capture = readback.wants_pointer;
        self.raw_pointer = readback.raw_pointer;
        if readback.reload_generation != self.seen_reload_generation {
            self.seen_reload_generation = readback.reload_generation;
            #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
            {
                self.has_interface = readback.has_interface;
            }
            let profiler_on = self.controls.find("profiler.enabled").is_some_and(|id| {
                matches!(self.controls.value(id), thrum_controls::Value::Flag(true))
            });
            let mut next = readback.settings.unwrap_or_default();
            self.settings_count = next.specs().len();
            if self.settings_count != 0 {
                drop(thrum_app::profile::declare(&mut next));
                if profiler_on && let Some(id) = next.find("profiler.enabled") {
                    drop(next.edit_value(id, thrum_controls::Value::Flag(true)));
                }
            }
            self.controls.replace_from(next);
            self.settings_revision = self.controls.revision();
            return;
        }
        if let Some(settings) = readback.settings
            && !self
                .controls
                .changed_since(self.settings_revision)
                .any(|id| id.index() < self.settings_count)
        {
            self.controls.publish_from(&settings);
            self.settings_revision = self.controls.revision();
        }
    }
}

pub(super) struct Readback {
    #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
    has_interface: bool,
    wants_pointer: bool,
    raw_pointer: bool,
    settings: Option<Controls>,
    reload_generation: u64,
}

fn rejected(error: impl std::fmt::Display) -> GameError {
    GameError::Rejected(error.to_string())
}

impl TestGame {
    #[cfg_attr(
        not(all(feature = "dev", feature = "ui")),
        expect(
            clippy::unused_self,
            reason = "only a replay query has a frozen presentation"
        )
    )]
    fn frozen_trace(&self) -> bool {
        #[cfg(all(feature = "dev", feature = "ui"))]
        {
            self.trace_session.is_some()
        }
        #[cfg(not(all(feature = "dev", feature = "ui")))]
        {
            false
        }
    }

    fn presentation_paused(&self) -> bool {
        self.frozen_trace() || self.authority.state.paused()
    }
}

fn sync_clock_pause(clock: &mut TickClock, paused: bool, now: Duration) -> Result<(), FrameError> {
    if paused {
        clock.pause();
    } else if clock.state() != ClockState::Active {
        clock
            .resume(now)
            .map_err(|error| FrameError::World(error.to_string()))?;
    }
    Ok(())
}

/// Follow the game's loading, and say whether its scene has yet to begin.
fn opens(loading: Option<&SceneState<loading::Loading>>, game: &TestGame) -> bool {
    loading.is_some_and(|loading| {
        let mut loading = loading.borrow_mut();
        loading.follow(game);
        loading.opens()
    })
}

pub(super) struct World {
    #[cfg(feature = "ui")]
    interface: Option<SceneState<interface::Display>>,
    #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
    pointer_position: [f64; 2],
    #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
    pointer_buttons: [bool; 3],
    scene_entry: Option<super::scene_entry::Report>,
    #[cfg(target_os = "macos")]
    proof_input: Option<std::path::PathBuf>,
    #[cfg(target_os = "macos")]
    window_record: Option<std::fs::File>,
    #[cfg(all(feature = "ui", target_os = "macos"))]
    window_interface: Option<WindowInterface>,
    game: SceneState<RunningGame>,
    input: SharedInput,
    clock: TickClock,
    host_paused: bool,
    #[cfg(feature = "dev")]
    dev_frames: Option<Arc<DevFrames>>,
    #[cfg(feature = "dev")]
    next_dev_frame: Option<Instant>,
    overload: Option<u64>,
    pad: Option<Box<dyn PadRoute>>,
    /// What the pictures wait for, shared with the scene source.
    loading: Option<SceneState<loading::Loading>>,
    /// The clock stands still while the scene's models load.
    held: bool,
}

impl World {
    /// Write the device's capabilities to a run's record of its window, if it keeps one.
    #[cfg(target_os = "macos")]
    fn record(
        &self,
        capabilities: &thrum_render::capabilities::DeviceCapabilities,
    ) -> Result<(), GameError> {
        use std::io::Write;
        let Some(mut file) = self.window_record.as_ref() else {
            return Ok(());
        };
        let admitted: Vec<_> = capabilities
            .hardware()
            .iter()
            .filter(|selection| selection.declined.is_none())
            .map(|selection| selection.request.feature.name())
            .collect();
        let record = serde_json::json!({
            "generation": capabilities.generation(),
            "adapter": capabilities.adapter().name,
            "backend": format!("{:?}", capabilities.adapter().backend),
            "admitted": admitted,
        });
        writeln!(file, "capabilities {record}").map_err(rejected)
    }

    /// Whether the game stands still because its scene cannot be shown yet.
    #[cfg(target_arch = "wasm32")]
    pub(super) const fn opens(&self) -> bool {
        self.held
    }

    /// Whether a picture taken now would lack something that it should show.
    #[cfg(target_os = "macos")]
    pub(super) fn waits(&self) -> bool {
        let waits = |loading: &SceneState<loading::Loading>| loading.borrow_mut().waits();
        self.held || self.loading.as_ref().is_some_and(waits)
    }

    /// The committed world's digest, as a test game's `digest` reads it.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn digest(&self) -> u64 {
        self.game.borrow_mut().digest()
    }

    /// Keep the rules of this advance's committed ticks for the frame it submits.
    #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
    fn keep_cost_call(&self, game: &TestGame) {
        if let Some(frames) = &self.dev_frames
            && let Some(call) = game.__dev_cost_call()
        {
            frames.costs.lock().expect("frame costs").call = Some(call);
        }
    }

    #[cfg_attr(
        not(target_os = "macos"),
        expect(
            clippy::unused_self,
            reason = "only the macOS shell writes proof witnesses; the frame loop calls this everywhere"
        )
    )]
    fn write_witness(&self, tick: u64) {
        #[cfg(not(target_os = "macos"))]
        let _ = tick;
        #[cfg(target_os = "macos")]
        if let Some(folder) = &self.proof_input {
            let mut witness = None;
            for request in ["capture.request", "trace.request"] {
                if let Some(path) = super::scene_entry::witness_path(folder, request, tick) {
                    let row = witness.get_or_insert_with(|| self.witness().to_string());
                    super::scene_entry::write(&path, row);
                }
            }
        }
    }

    #[cfg(feature = "multiplayer")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the fraction is clamped to 0..=1"
    )]
    fn match_alpha(&self, lead: Duration) -> Option<f32> {
        let game = self.game.borrow_mut();
        if !game.is_match() {
            return None;
        }
        let tick = game.committed_tick();
        let observed = game.screen.observed.saturating_add(lead);
        let alpha = game.playout(observed).map_or(1.0, |sample| {
            (sample.position - tick.saturating_sub(1) as f64).clamp(0.0, 1.0) as f32
        });
        Some(alpha)
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn dev_attached(&self) -> bool {
        self.game.borrow_mut().dev_link.is_some()
    }

    #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
    fn publish_picture(&self, game: &mut TestGame) {
        if let Some(frames) = &self.dev_frames {
            frames.pictures.lock().expect("dev pictures").publish(game);
        }
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn wait_for_dev_input(&self, interval: Duration) -> std::io::Result<()> {
        let mut game = self.game.borrow_mut();
        self.publish_picture(&mut game);
        if let Some(link) = &game.dev_link {
            link.wait_for_input(interval)?;
        }
        Ok(())
    }

    /// Whether a tool's request waits for more pictures, though the clock stands.
    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn tool_waits(&self) -> bool {
        let game = self.game.borrow_mut();
        game.dev_link
            .as_ref()
            .is_some_and(|link| link.hands.is_some() || link.picture.is_some() && link.settling > 0)
    }

    /// The pixel an agent asked about since the last look.
    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn asked_pixel(&self) -> Option<pixel::AskedPixel> {
        pixel::AskedPixel::of(&self.game)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn paused(&self) -> bool {
        self.game.borrow_mut().presentation_paused()
    }

    #[cfg(all(target_os = "macos", feature = "dev", feature = "multiplayer"))]
    pub(super) fn in_match(&self) -> bool {
        self.game.borrow_mut().in_match()
    }

    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn wants_pointer(&self) -> bool {
        self.game.borrow_mut().wants_pointer()
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn wants_raw_pointer(&self) -> bool {
        self.game.borrow_mut().wants_raw_pointer()
    }

    #[cfg(all(feature = "dev", target_arch = "wasm32"))]
    pub(super) fn exchange_dev(&self, input: &str) -> String {
        let mut game = self.game.borrow_mut();
        self.publish_picture(&mut game);
        let Some(link) = &mut game.dev_link else {
            return String::new();
        };
        link.browser_receive(input);
        link.browser_send()
    }

    #[cfg(target_os = "ios")]
    pub(super) fn push_event(&self, event: DeviceEvent) {
        self.input.lock().expect("iOS platform input").push(event);
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn set_touch_visible(&self, visible: bool) {
        if visible {
            self.game.borrow_mut().screen.input.show_touch();
        }
    }

    /// Whether the game draws 3D scenes.
    #[cfg(target_os = "macos")]
    pub(super) fn is_3d(&self) -> bool {
        self.game.borrow_mut().is_3d()
    }

    /// Land the next picture on the camera's target with no ease: a shot's
    /// picture stands alone, with no picture before it in its run.
    #[cfg(target_os = "macos")]
    pub(super) fn snap_camera(&self) {
        self.game.borrow_mut().screen.snap_camera = true;
    }

    pub(super) fn witness(&self) -> serde_json::Value {
        let game = self.game.borrow_mut();
        let state = &game.authority.state;
        let tick = game.runtime.tick();
        let previous = game
            .runtime
            .latest()
            .and_then(|page| page.previous_id().map(|id| id.tick));
        let character = game.character(Player::FIRST).ok();
        let page = game.runtime.latest();
        let pose = character.and_then(|entity| game.committed().stands::<Transform2d>(entity));
        let ends = character.zip(page.as_ref()).and_then(|(entity, page)| {
            let handle = game.runtime.handle(entity.stable())?;
            let standing = game.standing(page);
            standing.read::<Transform2d>(handle)?;
            let from = standing.ends::<Transform2d>(handle, entity).from;
            Some((from, standing.cut(entity)))
        });
        let active = character.and_then(|entity| {
            game.screen
                .looks
                .borrow()
                .dressing
                .get(&entity)
                .and_then(|dressing| dressing.playing)
        });
        let camera = game.screen.value::<Camera2d>().unwrap_or_default();
        let shown_view = {
            let view = camera.view();
            [view.min.x, view.min.y, view.max.x, view.max.y].map(crate::Num::float)
        };
        #[cfg(feature = "dev")]
        let view3d = game.seen_solid().map(crate::dev::costs::Seen::told);
        #[cfg(not(feature = "dev"))]
        let view3d: Option<()> = None;
        let mut scene_references = Vec::new();
        let content = &game.authority.program.content;
        let scene_type = state.scene_value.as_ref().map(|value| {
            value.0.visit_content_ids(&mut |kind, key| {
                if let Some(name) = content.reference_name(kind, key) {
                    scene_references.push(name);
                }
            });
            value.0.name()
        });
        let (set, _) = game.authority.program.level(state.scene);
        let looks = game.screen.looks.borrow();
        let tile_sheets: std::collections::BTreeSet<_> = state
            .level
            .drawn_layers(set)
            .map(|(_, layer)| layer.sheet)
            .collect();
        let proof = state.entry_counts.is_some().then(|| {
            let world = game.runtime.read();
            let ids: Vec<_> = (0..u32::try_from(world.capacity()).unwrap_or_default())
                .filter_map(|slot| world.live_at_slot(slot))
                .map(|slot| format!("Entity({})", slot.stable_id().0))
                .collect();
            serde_json::json!({
                "value": state.scene_value.as_ref().map(|value| value.0.describe()),
                "alive": ids,
                "pieces": state.level.describe_pieces(),
                "seated": state.roster.iter().map(|seat| {
                    serde_json::json!({ "player": format!("{:?}", seat.player), "status": format!("{:?}", seat.status) })
                }).collect::<Vec<_>>(),
            })
        });
        #[cfg(feature = "ui")]
        let interface = self
            .interface
            .as_ref()
            .map(|view| view.borrow_mut().witness());
        #[cfg(not(feature = "ui"))]
        let interface: Option<()> = None;
        let shown = game.screen.interface.borrow();
        let ui_text = shown
            .submitted
            .iter()
            .flat_map(|group| &group.elements)
            .filter_map(|element| match element {
                crate::frame::ui::Element::Text(text, ..) => Some(text.as_str()),
                crate::frame::ui::Element::Control(control) => Some(control.label.as_str()),
                crate::frame::ui::Element::Prompt(prompt) => Some(prompt.label.as_str()),
                crate::frame::ui::Element::Bar(_) => None,
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let prompts = shown
            .submitted
            .iter()
            .flat_map(|group| &group.elements)
            .filter_map(|element| match element {
                crate::frame::ui::Element::Prompt(prompt) => Some(serde_json::json!({
                    "device": format!("{:?}", prompt.device),
                    "label": prompt.label,
                    "caption": prompt.caption,
                })),
                _ => None,
            })
            .collect::<Vec<_>>();
        let input = &game.screen.input;
        let pad = serde_json::json!({
            "device": format!("{:?}", input.device),
            "connected": input.pad.connected(),
            "prompts": prompts,
        });
        #[cfg(feature = "multiplayer")]
        let table = game.match_witness();
        #[cfg(not(feature = "multiplayer"))]
        let table: Option<()> = None;
        serde_json::json!({
            "interface": interface,
            "ui_text": ui_text,
            "pad": pad,
            "match": table,
            "commit_tick": tick,
            "digest": (game.replay_finished || game.playback.is_some() || game.recording.is_some()).then(|| format!("{:016x}", game.digest())),
            "timeline": game.runtime.timeline(),
            "previous_tick": previous,
            "game_tick": state.tick_number(tick),
            "paused": state.paused(),
            "cut": ends.is_some_and(|(_, cut)| cut),
            "pose": pose.map(|at| [at.position.x.float(), at.position.y.float()]),
            "previous_pose": ends.map(|(at, _)| [at.position.x.float(), at.position.y.float()]),
            "clip": active.map(|playing| playing.clip.label.unwrap_or("clip")),
            "camera": camera.centre,
            "damping": camera.damping.num().float(),
            "view": shown_view,
            "view3d": view3d,
            "bursts": looks.bursts.len(),
            "burst_effects": looks.bursts.iter().map(|burst| burst.effect.label).collect::<Vec<_>>(),
            "tile_sheets": tile_sheets,
            "scene_type": scene_type,
            "scene_references": scene_references,
            "scene": state.scene,
            "restart_proof": proof,
        })
    }
}

impl FrameWorld for World {
    type Page = Arc<PublicationPage>;

    fn source(&self) -> SourceTick {
        let game = self.game.borrow_mut();
        SourceTick {
            epoch: game.runtime.epoch().0,
            timeline: game.runtime.timeline(),
            tick: game.runtime.tick(),
        }
    }

    fn has_current_page(&self) -> bool {
        self.game.borrow_mut().runtime.has_current_publication()
    }

    fn is_threaded(&self) -> bool {
        false
    }

    #[expect(
        clippy::too_many_lines,
        reason = "drain device and tool input before advancing the chosen live or replay clock"
    )]
    fn advance(&mut self, now: Duration) -> Result<WorldAdvance, FrameError> {
        #[cfg(target_os = "macos")]
        if let Some(folder) = &self.proof_input {
            super::scene_entry::input(folder, &self.input);
        }
        let started = Instant::now();
        let mut running = self.game.borrow_mut();
        let game: &mut TestGame = &mut running;
        game.screen.observed = now;
        let was_paused = game.presentation_paused();
        for event in self.input.lock().expect("platform input").drain(..) {
            let input = &mut game.screen.input;
            match event {
                DeviceEvent::Key(key, pressed) => {
                    #[cfg(feature = "ui")]
                    if let Some(interface) = &self.interface
                        && let Some(code) = key_code(key)
                    {
                        let event = thrum_app::interface_key(code, pressed, false, false);
                        interface.borrow_mut().route(event, now, game);
                        continue;
                    }
                    game.screen_key(key, pressed);
                }
                DeviceEvent::Pointer(PointerEvent::Captured(captured)) => {
                    game.screen().pointer_captured(captured);
                }
                DeviceEvent::Pointer(PointerEvent::Position(at)) => {
                    #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
                    if let Some(interface) = &self.interface {
                        use thrum_ui::{Contact, Event};
                        let position = at.map(f64::from);
                        self.pointer_position = position;
                        let mut display = interface.borrow_mut();
                        if self.pointer_buttons.iter().any(|down| *down) {
                            for (button, down) in (0_u16..).zip(self.pointer_buttons) {
                                if down {
                                    display.route(
                                        Event::Move(Contact::Pointer(button), position),
                                        now,
                                        game,
                                    );
                                }
                            }
                        } else {
                            display.route(Event::Hover(position), now, game);
                        }
                        continue;
                    }
                    game.observe_input(|| {
                        super::super::screen_events::ScreenEvent::Hover(at.map(f64::from))
                    });
                    game.screen.input.pointer(at, 0.0);
                }
                DeviceEvent::Pointer(PointerEvent::Motion(delta)) => {
                    game.observe_input(|| super::super::screen_events::ScreenEvent::Motion(delta));
                    game.screen.input.movement(delta);
                }
                DeviceEvent::Pointer(PointerEvent::Button(button, pressed)) => {
                    #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
                    if let Some(interface) = &self.interface {
                        use thrum_ui::{Contact, Event};
                        let Some(held) = self.pointer_buttons.get_mut(button) else {
                            continue;
                        };
                        *held = pressed;
                        let contact = Contact::Pointer(u16::try_from(button).unwrap_or_default());
                        let position = Some(self.pointer_position);
                        let event = if pressed {
                            Event::Press {
                                contact,
                                position,
                                intent: None,
                            }
                        } else {
                            Event::Release(contact, position)
                        };
                        interface.borrow_mut().route(event, now, game);
                        continue;
                    }
                    if let Some(key) = mouse_key(button) {
                        game.observe_input(|| {
                            super::super::screen_events::ScreenEvent::Key(
                                format!("{key:?}"),
                                pressed,
                            )
                        });
                        game.screen.input.key(key, pressed);
                    }
                }
                DeviceEvent::FocusLost => {
                    input.release_all();
                    #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
                    {
                        self.pointer_buttons.fill(false);
                    }
                    #[cfg(feature = "ui")]
                    if let Some(interface) = &self.interface {
                        interface
                            .borrow_mut()
                            .route(thrum_ui::Event::Interrupted, now, game);
                    }
                }
                #[cfg(feature = "ui")]
                DeviceEvent::Interface(event) => {
                    #[cfg(feature = "multiplayer")]
                    if let thrum_ui::Event::Text(text, thrum_ui::TextSource::Paste) = &event
                        && game.screen.session.enabled
                        && (text.trim().starts_with("listen/")
                            || text.trim().starts_with("serve/")
                            || (game.screen.session.service.is_some()
                                && crate::game::multiplayer::service::code_in(text).is_some()))
                    {
                        *game.screen.session.dropped_ticket.get_mut() =
                            Some(text.trim().to_owned());
                        continue;
                    }
                    if let Some(interface) = &self.interface {
                        interface.borrow_mut().route(event, now, game);
                    }
                }
                #[cfg(all(feature = "dev", target_os = "macos"))]
                DeviceEvent::OpenTools => game.dev_open_tools(),
                #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
                DeviceEvent::Rewind(ticks) => {
                    #[cfg(feature = "multiplayer")]
                    if game.match_screen.is_some() {
                        continue;
                    }
                    game.rewind(ticks)
                        .map_err(|error| FrameError::World(error.to_string()))?;
                }
            }
        }
        if let Some(pad) = &mut self.pad {
            let reading = pad.read();
            #[cfg(feature = "dev")]
            let reading = game.tool_pad(reading);
            #[cfg(feature = "ui")]
            if let Some(interface) = &self.interface {
                game.observe_pad(reading);
                let intents = game.screen.input.pad(reading);
                let mut display = interface.borrow_mut();
                for (intent, down) in intents {
                    display.route_pad(intent, down, now, game);
                }
            } else {
                game.screen_pad(reading);
            }
            #[cfg(not(feature = "ui"))]
            game.screen_pad(reading);
            for pulse in crate::frame::pad::take_rumble(&game.screen.input.remap) {
                pad.rumble(pulse);
            }
        }
        #[cfg(feature = "dev")]
        if let Some(frames) = &self.dev_frames {
            {
                let mut pictures = frames.pictures.lock().expect("dev pictures");
                pictures.publish(game);
                game.__dev_pump();
                #[cfg(target_os = "macos")]
                game.cut_after_unseen_ticks()
                    .map_err(|error| FrameError::World(error.to_string()))?;
                let missing = self.loading.as_ref().map(SceneState::borrow_mut);
                let missing = missing.filter(|loading| loading.waits());
                let request = game.dev_link.as_ref().and_then(|link| {
                    #[cfg(target_os = "macos")]
                    if link.settling > 0 {
                        return None;
                    }
                    link.picture
                });
                pictures.ask(request, missing.map(|loading| loading.missing()));
                if pictures.request.is_none() {
                    pictures.endpoints.clear();
                }
            }
            #[cfg(feature = "ui")]
            if let Some(interface) = &self.interface {
                game.work_hands(
                    &mut interface::hands::Reach {
                        display: &mut interface.borrow_mut(),
                        now,
                    },
                    now,
                );
            } else {
                game.work_hands(&mut crate::game::dev::hands::Bare, now);
            }
            #[cfg(not(feature = "ui"))]
            game.work_hands(&mut crate::game::dev::hands::Bare, now);
            game.keep_tool_hold()
                .map_err(|error| FrameError::World(error.to_string()))?;
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            {
                let mut mail = frames.costs.lock().expect("frame costs");
                if let Some(link) = &mut game.dev_link {
                    let (armed, gpu) = (link.costs.armed(), link.costs.wants_gpu());
                    if mail.armed && !armed {
                        mail.disarm();
                    }
                    (mail.armed, mail.gpu) = (armed, gpu);
                    mail.join(&mut link.costs);
                }
                let armed = mail.armed_picture;
                drop(mail);
                game.run_picture_steps(armed)
                    .map_err(|error| FrameError::World(error.to_string()))?;
            }
            let active = game
                .dev_link
                .as_ref()
                .is_some_and(|link| !link.profiles.is_empty());
            frames.set_active(active);
            if active {
                let observer_now = Instant::now();
                if self.next_dev_frame.is_none_or(|next| observer_now >= next)
                    && let Some(frame) = frames.latest.lock().expect("frame timing").take()
                {
                    game.publish_dev_frame(&frame);
                    self.next_dev_frame = Some(observer_now + Duration::from_millis(200));
                }
            } else {
                self.next_dev_frame = None;
            }
        }
        #[cfg(feature = "multiplayer")]
        let was_in_match = running.is_match();
        #[cfg(feature = "multiplayer")]
        if let Some(completed) = running
            .advance_match(now)
            .map_err(|why| FrameError::World(why.to_string()))?
        {
            if let Some(entry) = &mut self.scene_entry {
                entry.publish(&running);
            }
            opens(self.loading.as_ref(), &running);
            let recovered_publication =
                !running.runtime.has_current_publication() && running.publish_screen_page();
            #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
            self.keep_cost_call(&running);
            let tick = running.runtime.tick();
            drop(running);
            self.write_witness(tick);
            return Ok(WorldAdvance {
                tick,
                completed_ticks: completed,
                recovered_publication,
                tick_cpu: started.elapsed(),
                overload: None,
                queued_ticks: 0,
                projected_changes: 0,
                projection_lost_ticks: 0,
                skipped_publications: 0,
            });
        }
        #[cfg(feature = "multiplayer")]
        if was_in_match {
            self.clock.pause();
            sync_clock_pause(&mut self.clock, running.authority.state.paused(), now)?;
        }
        let game: &mut TestGame = &mut running;
        let paused = game.presentation_paused();
        // A game played alone does not run before its scene can be shown.
        let opens_now = opens(self.loading.as_ref(), game);
        if opens_now {
            self.clock.pause();
        } else if !self.host_paused
            && (self.held || game.playback.is_none() && paused != was_paused)
        {
            sync_clock_pause(&mut self.clock, paused, now)?;
        }
        self.held = opens_now;
        #[cfg(feature = "dev")]
        let tool_steps = game.hands_step();
        #[cfg(not(feature = "dev"))]
        let tool_steps = false;
        let request = !game.inputs.pause.is_empty();
        let mut completed = 0;
        let mut queued = 0;
        if opens_now {
            // The next opportunity looks again.
        } else if game.playback.is_some() {
            let report = self
                .clock
                .advance(now, u32::MAX, || game.replay_commit())
                .map_err(|error| FrameError::World(error.to_string()))?;
            if let Some(error) = report.step_error {
                return Err(FrameError::World(error.to_string()));
            }
            completed = report.completed;
            queued = report.queued;
        } else if !game.replay_finished
            && !self.host_paused
            && !tool_steps
            && (request || (paused && game.screen_waits()))
        {
            game.step()
                .map_err(|error| FrameError::World(error.to_string()))?;
            #[cfg(feature = "dev")]
            game.keep_tool_hold()
                .map_err(|error| FrameError::World(error.to_string()))?;
            completed = 1;
            sync_clock_pause(&mut self.clock, game.authority.state.paused(), now)?;
        } else if !paused && !game.replay_finished {
            let report = self
                .clock
                .advance(now, u32::MAX, || game.step())
                .map_err(|error| FrameError::World(error.to_string()))?;
            if let Some(error) = report.step_error {
                return Err(FrameError::World(error.to_string()));
            }
            completed = report.completed;
            queued = report.queued;
            if report.state == ClockState::Overloaded {
                self.overload.get_or_insert(report.refused_on_overload);
            }
        }
        if let Some(entry) = &mut self.scene_entry {
            entry.publish(game);
        }
        opens(self.loading.as_ref(), game);
        let recovered_publication =
            !game.runtime.has_current_publication() && game.publish_screen_page();
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        self.keep_cost_call(game);
        let tick = game.runtime.tick();
        drop(running);
        self.write_witness(tick);
        Ok(WorldAdvance {
            tick,
            overload: self.overload,
            completed_ticks: completed,
            queued_ticks: queued,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication,
            tick_cpu: started.elapsed(),
        })
    }

    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        let page = self
            .game
            .borrow_mut()
            .runtime
            .latest()
            .ok_or(FrameError::InvalidState("SDK world has no publication"))?;
        #[cfg(feature = "dev")]
        if let Some(frames) = &self.dev_frames {
            frames
                .pictures
                .lock()
                .expect("dev pictures")
                .remember(&page);
        }
        Ok(WorldPublication {
            id: page.id(),
            timeline: page.timeline(),
            page,
        })
    }

    fn presentation_alpha_at(&self, lead: Duration) -> f32 {
        #[cfg(feature = "multiplayer")]
        if let Some(alpha) = self.match_alpha(lead) {
            return alpha;
        }
        self.clock.presentation_alpha_at(lead)
    }

    fn display_phase_at(&self, lead: Duration) -> f32 {
        #[cfg(feature = "multiplayer")]
        if let Some(alpha) = self.match_alpha(lead) {
            return alpha;
        }
        self.clock.display_phase_at(lead)
    }

    fn is_interpolating(&self) -> bool {
        self.clock.presentation_sample().is_interpolating()
    }

    fn tick_due_time(&self) -> Option<Duration> {
        self.clock.presentation_sample().tick_due_time()
    }
}

impl InlineWorld for World {
    fn pause(&mut self) -> Result<(), GameError> {
        self.host_paused = true;
        self.clock.pause();
        Ok(())
    }

    fn resume(&mut self, now: Duration) -> Result<(), GameError> {
        self.host_paused = false;
        self.overload = None;
        if !self.held && !self.game.borrow_mut().authority.state.paused() {
            self.clock.resume(now).map_err(rejected)?;
        }
        Ok(())
    }
}

pub(super) struct Source {
    game: SceneState<RunningGame>,
    solids: Option<Solid<solids::Solids>>,
    /// Where the weather of a 3D game's pictures is posted, when any of its scenes has some.
    clouds: Option<outdoors::Clouds>,
    /// The screen's clock at the last picture.
    clock: Cell<Duration>,
    /// This host frame has drawn a picture.
    drawn: Cell<bool>,
    picture: Option<Picture>,
    rows: Vec<SpriteRow>,
    changes: Vec<SpriteAppearanceChange>,
    lights: Vec<SpriteLight>,
    shader_values: Vec<thrum_render::sprite::SpriteShaderValue<'static>>,
    prior_submission: Cell<Option<u64>>,
    // The shell only reports changes. Keep the last observation across game libraries,
    // including the interval between removing and reintroducing a UI.
    #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
    interface_output: Option<thrum_app::OutputMetrics>,
    #[cfg(feature = "ui")]
    interface: Option<SceneState<interface::Display>>,
    #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
    ticket_clipboard: TicketClipboard,
    assets: AssetReader,
    retained: RefCell<Retained>,
    reload_generation: u64,
    /// Sprites drawn with no entity that the scene's limit refused, over the run.
    dropped_drawn: u64,
    #[cfg(target_arch = "wasm32")]
    last_particles: std::rc::Rc<Cell<(u64, usize)>>,
}

struct Picture {
    view: SpriteView,
    rows: Vec<SpriteRow>,
    changes: Vec<SpriteAppearanceChange>,
    /// The picture's ambient colour, or `None` when its scene is not lit.
    ambient: Option<[f32; 3]>,
    lights: Vec<SpriteLight>,
    /// The picture's clocks and the values for its scene's sprite shader.
    clocks: [f32; 2],
    shader_values: Vec<thrum_render::sprite::SpriteShaderValue<'static>>,
}

impl Source {
    /// Sprites drawn with no entity that the scene's limit refused, over the run.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(super) const fn dropped_drawn(&self) -> u64 {
        self.dropped_drawn
    }

    #[cfg(all(feature = "ui", target_os = "ios"))]
    pub(super) fn set_interface_output(&self, output: thrum_app::OutputMetrics) {
        if let Some(interface) = &self.interface {
            interface.borrow_mut().output(output);
        }
    }

    /// Start a host frame: forget the last frame's picture and remember the
    /// latest submission, so [`Self::commit_submission`] sees only this frame's.
    pub(super) fn begin_frame(&mut self, prior: Option<u64>) {
        self.prior_submission.set(prior);
        self.drawn.set(false);
        self.recycle_picture();
    }

    /// Commit the picture this frame drew once the host has submitted it:
    /// the screen's interface swaps in (pauses and input contexts take effect),
    /// burst lifetimes start, and the camera rig keeps its damping. Every host
    /// (Mac, web and iOS) calls this after its frame; returns whether a new
    /// picture was committed.
    pub(super) fn commit_submission(&self, game: &mut RunningGame, latest: Option<u64>) -> bool {
        let submitted = latest != self.prior_submission.get() && self.drawn.get();
        if submitted {
            self.prior_submission.set(latest);
            if game.frozen_trace() {
                return true;
            }
            game.screen().__picture_submitted();
            #[cfg(feature = "dev")]
            if let Some(link) = &mut game.dev_link {
                #[cfg(target_os = "macos")]
                {
                    link.settling = link.settling.saturating_sub(1);
                }
                if let Some(hands) = &mut link.hands {
                    hands.picture_shown();
                }
            }
            #[cfg(feature = "ui")]
            if let Some(interface) = &self.interface {
                interface.borrow_mut().submitted(game.screen.observed);
            }
        }
        submitted
    }

    /// Lock the running game and commit the frame's submission (iOS host).
    #[cfg(target_os = "ios")]
    pub(super) fn commit_latest(&self, latest: Option<u64>) -> bool {
        let mut game = self.game.borrow_mut();
        self.commit_submission(&mut game, latest)
    }
}

impl SceneSource<Arc<PublicationPage>> for Source {
    #[cfg(feature = "ui")]
    fn interface_config(&self) -> Option<thrum_ui::InterfaceConfig> {
        self.interface
            .as_ref()
            .map(|_| interface::Display::config())
    }

    #[cfg(feature = "ui")]
    #[expect(
        clippy::print_stderr,
        reason = "report a refused game interface to the platform log"
    )]
    fn paint_list(&mut self, extent: [u32; 2]) -> Option<thrum_ui::PaintList> {
        let interface = self.interface.as_ref()?;
        let mut game = self.game.borrow_mut();
        #[cfg(feature = "dev")]
        if game.frozen_trace() {
            // Only the replay's router saw these contacts. Repainting here
            // would erase focus and pressed feedback, including at T-1.
            return game.trace_paint().cloned();
        }
        let mut interface = interface.borrow_mut();
        if game.recording.is_some()
            && let Some(layout) = interface.recorded_layout()
        {
            game.observe_layout(layout);
        }
        let (viewport_pts, insets_pts) = interface.touch_metrics(extent);
        game.screen
            .input
            .touch
            .set_viewport(viewport_pts, insets_pts);
        game.sync_touch_bindings();
        let draft = game.screen.interface.borrow();
        let cover = self.assets.loading.as_ref();
        let cover = cover.and_then(|loading| loading.borrow_mut().cover(&game.name));
        let groups = cover
            .as_ref()
            .map_or(&draft.draft[..], std::slice::from_ref);
        let modal = groups.iter().any(|group| group.place.exclusive());
        let touch = (!modal)
            .then(|| game.screen.input.touch.overlay())
            .flatten();
        match interface.paint(extent, groups, touch, |_| {}) {
            Ok(paint) => {
                interface.error = None;
                Some(paint)
            }
            Err(error) => {
                let error = error.to_string();
                if interface.error.as_ref() != Some(&error) {
                    eprintln!("interface layout refused: {error}");
                    interface.error = Some(error);
                }
                None
            }
        }
    }

    fn extract(&self, into: &mut RenderExtractor, page: &Arc<PublicationPage>) -> ExtractReport {
        self.solids
            .as_ref()
            .map_or_else(ExtractReport::default, |solids| {
                let mut game = self.game.borrow_mut();
                let report = solids.extract(into, page, &game);
                game.storage.notices.extend(solids.take_notice());
                report
            })
    }

    fn frame(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        self.frame3d(source, alpha, extent)
    }

    fn scene_view(
        &self,
        _: SourceTick,
        _: f32,
        extent: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        self.view3d(extent)
    }

    fn sample_materials(&self, _: SourceTick, _: f32, table: &mut [MaterialRecord]) {
        if let Some(solids) = &self.solids {
            solids.materials(&self.game.borrow_mut(), table);
        }
    }

    fn sample_local_lights(&self, _: SourceTick, _: f32, lights: &mut [SyntheticPointLight]) {
        if self.solids.is_some() {
            solids::Solids::lamps(&self.game.borrow_mut(), lights);
        }
    }

    fn sample_rows(&self, source: SourceTick, alpha: f32, rows: &mut PictureRows<'_>) {
        if let Some(solids) = &self.solids {
            solids.rows(&self.game.borrow_mut(), source, alpha, rows);
        }
    }

    fn extract_sprites(&self, sink: &mut SpriteSink<'_>, page: &Arc<PublicationPage>) {
        let mut game = self.game.borrow_mut();
        if let Some(shader) = game.views[game.authority.state.scene].shader {
            sink.shader(
                self.assets
                    .shader_names
                    .binary_search_by(|name| name.as_str().cmp(shader.0))
                    .ok(),
            );
        }
        let mut retained = self.retained.borrow_mut();
        retained.extract(sink, page, &game, &self.assets);
        game.storage.notices.extend(retained.take_tile_notice());
    }

    fn sprite_view(
        &self,
        _: SourceTick,
        _: f32,
        extent: [u32; 2],
    ) -> Result<SpriteView, FrameError> {
        let game = self.game.borrow_mut();
        let state = &game.authority.state;
        let camera = if game.shown_scene == Some(state.scene_entry) {
            game.screen.value::<Camera2d>().unwrap_or_default()
        } else {
            game.views[state.scene].camera
        };
        Ok(camera_view(camera, extent))
    }

    fn sprite_picture(
        &mut self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpritePicture<'_>, FrameError> {
        self.recycle_picture();
        let next = self
            .picture(source, alpha, extent)
            .map_err(FrameError::Scene)?;
        let picture = self.picture.insert(next);
        Ok(SpritePicture {
            frame: SpriteFrame {
                view: picture.view,
                rows: &picture.rows,
            },
            changes: &picture.changes,
            lighting: picture.ambient.map_or_else(
                thrum_render::sprite::SpritePictureLighting::default,
                |ambient| thrum_render::sprite::SpritePictureLighting {
                    ambient,
                    lights: &picture.lights,
                },
            ),
            shader: thrum_render::sprite::SpritePictureShader {
                time: picture.clocks[0],
                scene_time: picture.clocks[1],
                inputs: &picture.shader_values,
            },
        })
    }
}

impl Source {
    fn recycle_picture(&mut self) {
        if let Some(mut picture) = self.picture.take() {
            picture.rows.clear();
            self.rows = picture.rows;
            picture.changes.clear();
            self.changes = picture.changes;
            picture.lights.clear();
            self.lights = picture.lights;
            picture.shader_values.clear();
            self.shader_values = picture.shader_values;
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
    fn picture(
        &mut self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<Picture, String> {
        self.draw(source, alpha, extent)?;
        let game = self.game.borrow_mut();
        let page = Self::page(&game, source)?;
        let extent = extent.map(|axis| axis as f32);
        // `draw_sample` settled the rig before the frame functions. A frozen
        // trace's picture shows the rig as the trace's own draw left it.
        let camera = game.screen.value::<Camera2d>().unwrap_or_default();
        let (density, exact) = camera.bounds(extent);
        let shown = camera.shown();
        let centre = shown.map(f64::from);
        let mut rows = std::mem::take(&mut self.rows);
        let world_extent = extent.map(|axis| axis / density);
        rows.push(rectangle(
            shown,
            world_extent,
            game.views[game.authority.state.scene].background,
            i32::MIN,
        ));
        if let Some([width, height]) = exact {
            for axis in 0..2 {
                let region = [width, height];
                let bar = (world_extent[axis] - region[axis]) / 2.0;
                if bar > 0.0 {
                    for sign in [-1.0, 1.0] {
                        let mut middle = shown;
                        middle[axis] += sign * (world_extent[axis] + region[axis]) / 4.0;
                        let mut size = world_extent;
                        size[axis] = bar;
                        // The bars are no part of the scene, so no light reaches them.
                        rows.push(SpriteRow {
                            unlit: 1.0,
                            ..rectangle(middle, size, Color::rgb(0.006, 0.009, 0.018), i32::MAX)
                        });
                    }
                }
            }
        }
        let state = &game.authority.state;
        let looks = game.screen.looks.borrow();
        let game_time = crate::Seconds::from_ticks(
            state.tick_number(page.id().tick),
            game.authority.program.rate(),
        )
        .num()
        .float();
        let mut changes = std::mem::take(&mut self.changes);
        let retained = self.retained.borrow();
        let showing = game.standing(&page).showing(alpha, Some(&looks));
        let places = retained.picture_places(&page, &state.tree, showing);
        let place = |entity: Entity| {
            let handle = game.runtime.handle(entity.stable())?;
            showing.place::<Transform2d>(handle, entity)
        };
        for &entity in &places {
            let Some(handle) = game.runtime.handle(entity.stable()) else {
                continue;
            };
            let Some(shape) = page.component::<Stored<Shape2d>>(handle) else {
                continue;
            };
            let Some(stood) = place(entity) else {
                continue;
            };
            changes.push(SpriteAppearanceChange {
                slot: handle.slot,
                generation: handle.generation,
                identity: entity.0,
                frame: None,
                tint: None,
                flash: None,
                pose: Some(SpritePose {
                    position: stood.pose.position.map(f64::from),
                    rotation: stood.pose.turn,
                    scale: [
                        shape.0.size.x.float() * stood.scale[0],
                        shape.0.size.y.float() * stood.scale[1],
                    ],
                }),
                scale_multiplier: None,
                pivot_offset: None,
                turn: None,
                flip_x: false,
                flip_y: false,
                hidden: stood.hidden,
            });
        }
        for sprite in retained.picture_sprites(&game, &looks, &places) {
            let dressing = looks.dressing.get(&sprite.entity);
            let placed = places.binary_search(&sprite.entity).is_ok();
            let stood = placed.then(|| place(sprite.entity)).flatten();
            let pose = stood.map(|stood| SpritePose {
                position: stood.pose.position.map(f64::from),
                rotation: stood.pose.turn,
                scale: stood.scale,
            });
            if pose.is_none() && dressing.is_none() && sprite.clip.is_none() {
                continue;
            }
            let frame = if let Some(playing) = dressing.and_then(|value| value.playing) {
                self.assets
                    .clip_frame(playing.clip, (game.screen.seconds - playing.since).max(0.0))
            } else {
                sprite
                    .clip
                    .and_then(|clip| self.assets.clip_frame(clip, game_time))
            };
            changes.push(SpriteAppearanceChange {
                slot: sprite.slot,
                generation: sprite.generation,
                identity: sprite.entity.0,
                frame,
                pose,
                tint: dressing
                    .and_then(|value| value.shown_tint(sprite.tint))
                    .map(|color| color.0.map(crate::Num::float)),
                flash: dressing
                    .and_then(|value| value.flash_until)
                    .filter(|&until| until > game.screen.seconds)
                    .map(|_| [1.0; 4]),
                scale_multiplier: dressing.and_then(|value| value.scale),
                pivot_offset: dressing.and_then(|value| value.offset),
                turn: dressing.and_then(|value| value.turn),
                flip_x: dressing.is_some_and(|value| value.flip),
                flip_y: dressing.is_some_and(|value| value.flip_y),
                hidden: dressing.is_some_and(|value| value.hidden)
                    || stood.is_some_and(|stood| stood.hidden),
            });
        }
        self.dropped_drawn +=
            u64::from(looks.dropped_sprites) + u64::from(looks.shapes.dropped_total());
        push_drawn_sprites(&self.assets, &looks, &mut rows);
        push_drawn_shapes(&mut rows, &looks.shapes.settled, camera, extent, density);
        push_particles(&self.assets, &looks, &mut rows);
        #[cfg(target_arch = "wasm32")]
        {
            let info = looks
                .particles
                .as_deref()
                .map_or((0, 0), |p| (p.last_settle_ns, p.settled.len()));
            self.last_particles.set(info);
        }
        let mut lights = std::mem::take(&mut self.lights);
        let ambient = picture_lights(&looks.lights, &mut lights);
        Ok(Picture {
            view: SpriteView {
                centre,
                pixels_per_unit: density,
            },
            rows,
            changes,
            ambient,
            lights,
            clocks: game.screen.shader_clocks,
            shader_values: shader_inputs::fill(&game, &mut self.shader_values),
        })
    }
}

/// Append frame rows for drawn sprites and bursts of this picture.
fn push_drawn_sprites(
    assets: &AssetReader,
    looks: &crate::frame::look::Looks,
    rows: &mut Vec<SpriteRow>,
) {
    for drawn in &looks.sprites {
        let Some(frame) = assets.catalog.frames.get(&drawn.asset.id) else {
            continue;
        };
        let position = [drawn.position.x.float(), drawn.position.y.float()].map(f64::from);
        if let Some(mut row) = assets.frame(frame, position) {
            let mirror = |flip: bool| if flip { -1.0 } else { 1.0 };
            row.rotation = drawn.turn;
            row.scale = [
                drawn.scale[0] * mirror(drawn.flip[0]),
                drawn.scale[1] * mirror(drawn.flip[1]),
            ];
            row.tint = drawn.shown_tint().0.map(crate::Num::float);
            row.layer = drawn.layer;
            row.unlit = if drawn.unlit { 1.0 } else { 0.0 };
            row.additive = drawn.glow;
            rows.push(row);
        }
    }
    for burst in &looks.bursts {
        let (center, size) = burst.quad();
        rows.push(SpriteRow {
            unlit: if burst.unlit { 1.0 } else { 0.0 },
            ..rectangle(center, size, burst.color, 2)
        });
    }
}

/// The picture's ambient colour and lights as the renderer takes them, or `None` with no
/// lights when the scene is not lit.
fn picture_lights(
    screen: &crate::frame::light::ScreenLights,
    lights: &mut Vec<SpriteLight>,
) -> Option<[f32; 3]> {
    let [r, g, b, _] = screen.ambient?.0.map(crate::Num::float);
    lights.extend(screen.lights.iter().map(|light| SpriteLight {
        position: light.at.map(f64::from),
        colour: light.linear(),
        radius: light.radius,
        inner: light.inner,
        cone: light.cone.map(|cone| thrum_render::sprite::SpriteCone {
            direction: cone.direction,
            angle: cone.angle,
        }),
    }));
    Some([r, g, b])
}

/// The light pass a game's scenes need, prepared once for the game: lit when any scene is
/// lit, at the view's own extent when any lit scene is sharp, holding the most lights any lit
/// scene declares. A scene that is not lit gives each picture white ambient light and none.
fn scene_lighting(
    views: &[super::super::screen::SceneView],
) -> Option<thrum_render::sprite::SpriteLighting> {
    views.iter().filter_map(|view| view.lighting).fold(
        None,
        |prepared: Option<thrum_render::sprite::SpriteLighting>, lit| {
            Some(thrum_render::sprite::SpriteLighting {
                sharp: prepared.is_some_and(|prepared| prepared.sharp) || lit.sharp,
                capacity: prepared
                    .map_or(0, |prepared| prepared.capacity)
                    .max(lit.lights),
            })
        },
    )
}

#[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
fn camera_view(camera: Camera2d, extent: [u32; 2]) -> SpriteView {
    SpriteView {
        centre: camera.shown().map(f64::from),
        pixels_per_unit: camera.bounds(extent.map(|axis| axis as f32)).0,
    }
}

fn rectangle(centre: [f32; 2], size: [f32; 2], color: Color, layer: i32) -> SpriteRow {
    SpriteRow {
        layer,
        scale: size,
        tint: color.0.map(crate::Num::float),
        ..SpriteRow::new(
            0,
            [
                f64::from(centre[0] - size[0] / 2.0),
                f64::from(centre[1] + size[1] / 2.0),
            ],
        )
    }
}

fn key(code: thrum_app::KeyCode) -> Option<Key> {
    use thrum_app::KeyCode as K;
    Some(match code {
        K::KeyA => Key::A,
        K::KeyB => Key::B,
        K::KeyC => Key::C,
        K::KeyD => Key::D,
        K::KeyE => Key::E,
        K::KeyF => Key::F,
        K::KeyG => Key::G,
        K::KeyH => Key::H,
        K::KeyI => Key::I,
        K::KeyJ => Key::J,
        K::KeyK => Key::K,
        K::KeyL => Key::L,
        K::KeyM => Key::M,
        K::KeyN => Key::N,
        K::KeyO => Key::O,
        K::KeyP => Key::P,
        K::KeyQ => Key::Q,
        K::KeyR => Key::R,
        K::KeyS => Key::S,
        K::KeyT => Key::T,
        K::KeyU => Key::U,
        K::KeyV => Key::V,
        K::KeyW => Key::W,
        K::KeyX => Key::X,
        K::KeyY => Key::Y,
        K::KeyZ => Key::Z,
        K::Space => Key::Space,
        K::Enter => Key::Enter,
        K::ArrowLeft => Key::Left,
        K::ArrowRight => Key::Right,
        K::ArrowUp => Key::Up,
        K::ArrowDown => Key::Down,
        K::Escape => Key::Escape,
        K::Tab => Key::Tab,
        K::F1 => Key::F1,
        K::F2 => Key::F2,
        K::F3 => Key::F3,
        K::F4 => Key::F4,
        K::F5 => Key::F5,
        K::F6 => Key::F6,
        K::F7 => Key::F7,
        K::F8 => Key::F8,
        K::F9 => Key::F9,
        K::F10 => Key::F10,
        K::F11 => Key::F11,
        K::F12 => Key::F12,
        _ => return None,
    })
}

#[cfg(feature = "ui")]
fn key_code(key: Key) -> Option<thrum_app::KeyCode> {
    use thrum_app::KeyCode as K;
    Some(match key {
        Key::A => K::KeyA,
        Key::B => K::KeyB,
        Key::C => K::KeyC,
        Key::D => K::KeyD,
        Key::E => K::KeyE,
        Key::F => K::KeyF,
        Key::G => K::KeyG,
        Key::H => K::KeyH,
        Key::I => K::KeyI,
        Key::J => K::KeyJ,
        Key::K => K::KeyK,
        Key::L => K::KeyL,
        Key::M => K::KeyM,
        Key::N => K::KeyN,
        Key::O => K::KeyO,
        Key::P => K::KeyP,
        Key::Q => K::KeyQ,
        Key::R => K::KeyR,
        Key::S => K::KeyS,
        Key::T => K::KeyT,
        Key::U => K::KeyU,
        Key::V => K::KeyV,
        Key::W => K::KeyW,
        Key::X => K::KeyX,
        Key::Y => K::KeyY,
        Key::Z => K::KeyZ,
        Key::Space => K::Space,
        Key::Enter => K::Enter,
        Key::Left => K::ArrowLeft,
        Key::Right => K::ArrowRight,
        Key::Up => K::ArrowUp,
        Key::Down => K::ArrowDown,
        Key::Escape => K::Escape,
        Key::Tab => K::Tab,
        Key::F1 => K::F1,
        Key::F2 => K::F2,
        Key::F3 => K::F3,
        Key::F4 => K::F4,
        Key::F5 => K::F5,
        Key::F6 => K::F6,
        Key::F7 => K::F7,
        Key::F8 => K::F8,
        Key::F9 => K::F9,
        Key::F10 => K::F10,
        Key::F11 => K::F11,
        Key::F12 => K::F12,
        _ => return None,
    })
}

#[cfg(test)]
mod appearance_tests;
#[cfg(test)]
mod attached_tests;
#[cfg(test)]
mod culling_tests;
#[cfg(test)]
mod draw_shapes_tests;
#[cfg(all(test, feature = "dev", feature = "ui"))]
mod hands_tests;
#[cfg(all(test, feature = "dev"))]
mod kept_tests;
#[cfg(test)]
mod lights_tests;
#[cfg(test)]
mod particle_effects_tests;
#[cfg(all(test, feature = "dev", feature = "sound"))]
mod sound_tests;
#[cfg(test)]
mod sprite_looks_tests;
