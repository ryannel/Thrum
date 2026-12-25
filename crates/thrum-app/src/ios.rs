//! UIKit shell shared by mobile games. The main thread forwards display
//! targets, touches and lifecycle; the world lane owns time and rules; the
//! render owner prepares, encodes, acquires late and presents.

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use thrum_core::sim::{WorldLaneFault, WorldLifecycle, WorldLifecyclePolicy};
use thrum_render::{
    capabilities::FIRST_DEVICE_GENERATION,
    governor::{DisplayRecord, ThermalState},
};
use winit::{
    application::ApplicationHandler,
    event::{TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowId},
};

use crate::GameError;
use crate::{
    ios_gesture::{Gesture, Phase},
    ios_lease::Take,
};

mod capture;
mod game;
#[cfg(feature = "interface")]
mod interface;
pub use game::{
    MobileControls, MobileGame, MobileHost, MobileOptions, MobilePrepared, SceneRequest,
};

mod render;
mod witness;

use render::{
    FrameRequest, Job, Lease, RecoverFault, Recovered, RenderWorker, Reply, Reported, Signals,
    StallPoint, Wakes,
};
use witness::Witness;

static SHELL: OnceLock<EventLoopProxy<ShellEvent>> = OnceLock::new();
static WORLD_THREAD: OnceLock<String> = OnceLock::new();
/// Qualification hold inside the render owner's lease section.
const STALL: Duration = Duration::from_secs(8);
/// Frame replies between routine witness writes.
const WITNESS_EVERY: u64 = 120;
/// Recently detached windows whose late touches are still recognised.
const RETIRED_WINDOWS: usize = 4;
/// Failed recovery attempts (not deferrals) before the shell gives up.
const RECOVER_ATTEMPTS: u32 = 3;

#[derive(Debug)]
enum ShellEvent {
    Target(DisplayTick),
    RenderDone,
    WorldAdvanced,
    /// Qualification only: the render owner is holding a stalled section.
    Stalling,
    /// wgpu reported this device generation lost.
    DeviceLost(u64),
    /// Qualification only: the render owner is holding a recovery.
    RecoverHeld,
    Command(Command),
    SceneConnected,
    SceneRequested(SceneRequest),
}

/// What the screen said as it asked for one picture.
#[derive(Clone, Copy, Debug)]
struct DisplayTick {
    /// When the picture will be shown, in media time.
    target: f64,
    headroom: f32,
    /// How long the picture is meant to stay up.
    interval: Duration,
    heat: ThermalState,
}

/// For how many refreshes each picture should stay up, as the last picture's governor asks.
static PICTURE_REFRESHES: AtomicU8 = AtomicU8::new(1);

/// Qualification commands admitted only by an app that enables the witness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Command {
    ReplaceSurface,
    HideView,
    ShowView,
    StallRender,
    StallPresent,
    SampleActor,
    LoseDevice,
    HoldRecover,
    ReleaseRecover,
    StaleWake,
    CaptureBegin,
    CaptureEnd,
    CaptureSaturate,
    CaptureSlow,
    CaptureStill,
    CaptureMove,
    CaptureRest,
    ForceHeadroom,
    HoldWorld,
    RunWorld,
    Game(u64),
}

#[expect(
    unsafe_code,
    reason = "Swift owns the UIKit display link and calls this C ABI forward"
)]
#[unsafe(no_mangle)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the display record uses bounded f32 headroom"
)]
extern "C" fn thrum_ios_display_target(
    target_media_seconds: f64,
    headroom: f64,
    interval: f64,
    heat: i32,
) -> i32 {
    if let Some(shell) = SHELL.get() {
        drop(shell.send_event(ShellEvent::Target(DisplayTick {
            target: target_media_seconds,
            headroom: headroom.clamp(1.0, 65_504.0) as f32,
            interval: Duration::try_from_secs_f64(interval).unwrap_or_default(),
            // ProcessInfo.ThermalState's own values.
            heat: match heat {
                0 => ThermalState::Nominal,
                1 => ThermalState::Fair,
                2 => ThermalState::Serious,
                _ => ThermalState::Critical,
            },
        })));
    }
    i32::from(PICTURE_REFRESHES.load(Ordering::Acquire))
}

#[expect(
    unsafe_code,
    reason = "Swift forwards qualification notifications through this C ABI"
)]
#[unsafe(no_mangle)]
extern "C" fn thrum_ios_shell_command(code: i32) {
    let command = match code {
        1 => Command::ReplaceSurface,
        2 => Command::HideView,
        3 => Command::ShowView,
        4 => Command::StallRender,
        5 => Command::StallPresent,
        6 => Command::SampleActor,
        7 => Command::LoseDevice,
        8 => Command::HoldRecover,
        9 => Command::ReleaseRecover,
        10 => Command::StaleWake,

        12 => Command::CaptureBegin,
        13 => Command::CaptureEnd,
        14 => Command::CaptureSaturate,
        15 => Command::CaptureSlow,
        16 => Command::CaptureMove,
        17 => Command::CaptureRest,
        18 => Command::ForceHeadroom,
        19 => Command::HoldWorld,
        20 => Command::RunWorld,
        21 => Command::CaptureStill,
        _ => Command::Game(u64::try_from(code).unwrap_or_default()),
    };
    if let Some(shell) = SHELL.get() {
        drop(shell.send_event(ShellEvent::Command(command)));
    }
}

#[expect(
    unsafe_code,
    reason = "Swift attaches Winit's borrowed UIView to the UIKit scene"
)]
unsafe extern "C" {
    fn thrum_ios_attach_view(view: *mut std::ffi::c_void);
    fn thrum_ios_detach_view(view: *mut std::ffi::c_void);
    fn thrum_ios_fit_layer(view: *mut std::ffi::c_void) -> i32;
    fn thrum_ios_live_detached_windows() -> i32;
    fn thrum_ios_start_display_link() -> i32;
    fn thrum_ios_stop_display_link();
}

#[expect(
    unsafe_code,
    reason = "UIKit owns this synchronous start bridge on its main thread"
)]
fn start_display_link() -> Result<(), String> {
    // SAFETY: UIKit owns the link on its main thread, which runs this event loop.
    (unsafe { thrum_ios_start_display_link() } != 0)
        .then_some(())
        .ok_or_else(|| "iOS display link has no connected scene".to_owned())
}

#[expect(
    unsafe_code,
    reason = "UIKit owns this synchronous stop bridge on its main thread"
)]
fn stop_display_link() {
    // SAFETY: Lifecycle callbacks run on UIKit's main thread.
    unsafe { thrum_ios_stop_display_link() };
}

#[expect(
    unsafe_code,
    reason = "the live main-thread Winit window owns this UIView for the call"
)]
fn attach_to_scene(window: &Window) -> Result<(), String> {
    let handle = window
        .window_handle()
        .map_err(|error| format!("iOS window handle: {error}"))?;
    let RawWindowHandle::UiKit(view) = handle.as_raw() else {
        return Err("iOS window has no UIKit view".into());
    };
    // SAFETY: Winit owns `window` and its UIView across this synchronous call
    // on UIKit's main thread; Swift does not retain the pointer.
    unsafe { thrum_ios_attach_view(view.ui_view.as_ptr()) };
    Ok(())
}

/// Keep the drawable's aspect while UIKit animates the layer's bounds through a
/// rotation; at rest the drawable matches the bounds and this changes nothing.
/// Returns how many Metal layers were set.
#[expect(
    unsafe_code,
    reason = "the live main-thread Winit window owns this UIView for the call"
)]
fn fit_layer(window: &Window) -> Result<i32, String> {
    let handle = window
        .window_handle()
        .map_err(|error| format!("iOS window handle: {error}"))?;
    let RawWindowHandle::UiKit(view) = handle.as_raw() else {
        return Err("iOS window has no UIKit view".into());
    };
    // SAFETY: Winit owns `window` and its UIView across this synchronous call
    // on UIKit's main thread; Swift does not retain the pointer.
    Ok(unsafe { thrum_ios_fit_layer(view.ui_view.as_ptr()) })
}

/// Close a window whose surface is gone: hide it, take it out of the scene
/// and remove the `CAMetalLayer` sublayer raw-window-metal added. Winit's iOS
/// window does not close its `UIWindow` on drop.
#[expect(
    unsafe_code,
    reason = "the live main-thread Winit window owns this UIView for the call"
)]
fn detach_window(window: Arc<Window>) {
    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::UiKit(view) = handle.as_raw()
    {
        // SAFETY: Winit owns `window` and its UIView across this synchronous
        // call on UIKit's main thread; Swift keeps only a weak reference.
        unsafe { thrum_ios_detach_view(view.ui_view.as_ptr()) };
    }
    drop(window);
}

#[expect(
    unsafe_code,
    reason = "Swift counts its weak references on UIKit's main thread"
)]
fn live_detached_windows() -> i32 {
    // SAFETY: Called from the event loop on UIKit's main thread.
    unsafe { thrum_ios_live_detached_windows() }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Starting,
    Active,
    Suspended,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent shell flags; lifecycle state is the State enum"
)]
struct Shell<G: MobileGame> {
    options: MobileOptions,
    game: Option<G>,
    route: bool,
    instance: wgpu::Instance,
    lease: Arc<Lease>,
    signals: Arc<Signals>,
    force_headroom: bool,
    origin: Instant,
    state: State,
    /// The device generation frames are requested under.
    device_generation: u64,
    /// The generation wgpu reported lost; frames wait for its recovery.
    lost_generation: Option<u64>,
    /// A `Recover` job is outstanding. At most one exists.
    recovering: bool,
    stale_request: bool,
    recover_failures: u32,
    /// A new window and surface whose install met the owner inside a section;
    /// retried on the next reply, attached to the scene only once installed.
    pending_install: Option<(Arc<Window>, wgpu::Surface<'static>)>,
    window: Option<Arc<Window>>,
    /// The surface's window is retained until its deferred release completes.
    releasing: Option<Arc<Window>>,
    /// A new window and surface wait for the deferred release.
    restore: bool,
    /// Detached windows whose late touches are routed to the gesture as stale.
    retired: Vec<WindowId>,
    render: Option<RenderWorker<G>>,
    in_flight: bool,
    stall_in_flight: bool,
    pending_target: Option<f64>,
    display: DisplayRecord,
    observed_extent: [u32; 2],
    hidden: bool,
    stall_next: Option<StallPoint>,
    /// The route asked for one committed actor position.
    sample_actor: bool,
    /// The render owner reported that it holds a stalled section.
    stalling: bool,
    controls: Option<G::Controls>,
    policy: WorldLifecyclePolicy,
    gesture: Gesture,
    #[cfg(feature = "interface")]
    interface_output: bool,
    input: Option<G::Input>,
    #[cfg(feature = "interface")]
    interface_scale: f64,
    #[cfg(feature = "interface")]
    voice: interface::Voice,
    pending_scene: Option<SceneRequest>,
    replacing_scene: bool,
    witness: Witness,
    error: Option<String>,
}

impl<G: MobileGame> Shell<G> {
    fn new(game: G, options: MobileOptions) -> Self {
        Self {
            route: options.witness.is_some(),
            options,
            game: Some(game),
            instance: thrum_render::capabilities::metal_instance(),
            lease: Arc::new(Lease::new()),
            signals: Arc::new(Signals::default()),
            force_headroom: false,
            origin: Instant::now(),
            state: State::Starting,
            device_generation: FIRST_DEVICE_GENERATION,
            lost_generation: None,
            recovering: false,
            stale_request: false,
            recover_failures: 0,
            pending_install: None,
            window: None,
            releasing: None,
            restore: false,
            retired: Vec::new(),
            render: None,
            in_flight: false,
            stall_in_flight: false,
            pending_target: None,
            display: DisplayRecord {
                interval: Duration::ZERO,
                thermal: ThermalState::Nominal,
            },
            observed_extent: [0; 2],
            hidden: false,
            stall_next: None,
            sample_actor: false,
            stalling: false,
            controls: None,
            policy: WorldLifecyclePolicy::default(),
            gesture: Gesture::new(),
            #[cfg(feature = "interface")]
            interface_output: false,
            input: None,
            #[cfg(feature = "interface")]
            interface_scale: 1.0,
            #[cfg(feature = "interface")]
            voice: interface::Voice::default(),
            pending_scene: None,
            replacing_scene: false,
            witness: Witness::new(),
            error: None,
        }
    }

    /// Create a fresh window and surface and install it under a new epoch.
    /// `None` means the owner held the slot for a moment (a section admitted
    /// under the old epoch): the pair waits and is retried on the next reply.
    /// The window joins the scene only once its surface is installed.
    fn attach_surface(&mut self, event_loop: &ActiveEventLoop) -> Result<Option<u64>, String> {
        let (window, surface) = if let Some(pending) = self.pending_install.take() {
            pending
        } else {
            let window = Arc::new(
                event_loop
                    .create_window(Window::default_attributes().with_title(self.options.title))
                    .map_err(|error| format!("iOS window: {error}"))?,
            );
            let surface = self
                .instance
                .create_surface(Arc::clone(&window))
                .map_err(|error| format!("iOS surface: {error}"))?;
            if fit_layer(&window)? != 1 {
                return Err("iOS surface did not add one Metal layer".into());
            }
            #[cfg(feature = "interface")]
            self.listen(&window);
            (window, surface)
        };
        let epoch = match self.lease.try_install(surface) {
            Ok(epoch) => epoch,
            Err(surface) => {
                self.pending_install = Some((window, surface));
                self.witness.install_retries += 1;
                return Ok(None);
            }
        };
        attach_to_scene(&window)?;
        if self.hidden {
            window.set_visible(false);
        }
        let size = layer_extent(&window);
        self.observed_extent = [size.width, size.height];
        self.lease.observe_extent(self.observed_extent);
        self.window = Some(window);
        self.restore = false;
        self.witness.installs += 1;
        Ok(Some(epoch))
    }

    /// Revoke the lease and release the surface without waiting. A section in
    /// progress defers the release, and the detach, to its reply. It drops its
    /// drawable at a later epoch check, or, if the revocation landed after its
    /// final check, presents that one drawable onto the still-attached old
    /// layer (`raced_presents`). No later section is admitted on this surface.
    fn release_surface(&mut self) {
        self.lease.invalidate();
        let window = self.window.take();
        match self.lease.try_take() {
            Take::Taken(surface) => {
                drop(surface);
                self.detach(window);
                self.witness.release_immediate += 1;
            }
            Take::Empty => self.detach(window),
            Take::Busy => {
                // The owner's section still borrows the surface; hide the view
                // now and detach it when the section's reply arrives.
                if let Some(window) = &window {
                    window.set_visible(false);
                }
                self.releasing = window.or(self.releasing.take());
                self.witness.release_deferred += 1;
            }
        }
    }

    fn detach(&mut self, window: Option<Arc<Window>>) {
        if let Some(window) = window {
            if self.retired.len() == RETIRED_WINDOWS {
                self.retired.remove(0);
            }
            self.retired.push(window.id());
            detach_window(window);
            self.witness.detached_windows += 1;
        }
    }

    fn finish_release(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if self.releasing.is_some() {
            match self.lease.try_take() {
                Take::Taken(surface) => {
                    drop(surface);
                    let window = self.releasing.take();
                    self.detach(window);
                    self.witness.release_completed += 1;
                }
                Take::Empty => {
                    let window = self.releasing.take();
                    self.detach(window);
                }
                Take::Busy => return Ok(()),
            }
        }
        if self.restore && self.releasing.is_none() {
            self.attach_surface(event_loop)?;
        }
        Ok(())
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        // No render owner exists yet, so nothing can hold the slot.
        let epoch = self
            .attach_surface(event_loop)?
            .ok_or("iOS surface slot is held before the render owner started")?;
        let wake = SHELL.get().ok_or("iOS shell proxy missing")?.clone();
        let stalling = wake.clone();
        let lost = wake.clone();
        let held = wake.clone();
        let game = self.game.take().ok_or("iOS game was already started")?;
        let render = render::start(
            game,
            Arc::clone(&self.lease),
            Arc::clone(&self.signals),
            &self.options,
            Wakes {
                reply: Box::new(move || {
                    drop(wake.send_event(ShellEvent::RenderDone));
                }),
                stalling: Box::new(move || {
                    drop(stalling.send_event(ShellEvent::Stalling));
                }),
                lost: Arc::new(move |generation| {
                    drop(lost.send_event(ShellEvent::DeviceLost(generation)));
                }),
                recover_held: Box::new(move || {
                    drop(held.send_event(ShellEvent::RecoverHeld));
                }),
            },
        )?;
        self.origin = Instant::now();
        let job = Job::Prepare {
            instance: self.instance.clone(),
            epoch,
            extent: self.observed_extent,
            origin: self.origin,
            scene: self.pending_scene.take(),
        };
        if render.try_send(job).is_err() {
            return Err("iOS render owner refused preparation".into());
        }
        self.render = Some(render);
        self.in_flight = true;
        self.witness.prepare_requested_on = thread_name();
        Ok(())
    }

    fn suspend(&mut self) -> Result<(), String> {
        if self.state == State::Suspended {
            return Ok(());
        }
        stop_display_link();
        self.signals.background.store(true, Ordering::Release);
        self.pending_target = None;
        self.release_surface();
        self.clear_input()?;
        self.policy.request(true);
        self.state = State::Suspended;
        self.tell_controls();
        self.witness.suspends += 1;
        self.witness.lifecycle_thread = thread_name();
        self.reconcile_world()?;
        self.write();
        Ok(())
    }

    fn resume(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if self.state != State::Suspended {
            return Ok(());
        }
        self.signals.resumes.fetch_add(1, Ordering::Release);
        self.signals.background.store(false, Ordering::Release);
        self.restore = true;
        self.finish_release(event_loop)?;
        self.policy.request(false);
        self.state = State::Active;
        self.tell_controls();
        self.witness.resumes += 1;
        self.reconcile_world()?;
        if self.controls.is_some() {
            start_display_link()?;
        }
        self.write();
        Ok(())
    }

    /// Tell the game whether it is on the screen, also when it was prepared while away.
    fn tell_controls(&self) {
        if let Some(controls) = &self.controls {
            controls.on_screen(self.state != State::Suspended);
        }
    }

    fn replace_surface(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if self.state != State::Active {
            return Ok(());
        }
        self.release_surface();
        self.clear_input()?;
        self.restore = true;
        self.finish_release(event_loop)?;
        self.witness.replacements += 1;
        self.write();
        Ok(())
    }

    fn clear_input(&mut self) -> Result<(), String> {
        #[cfg(feature = "interface")]
        self.interface_event(thrum_ui::Event::Interrupted)?;
        if let Some(axes) = self.gesture.clear() {
            self.send_axes(axes)?;
        }
        Ok(())
    }

    fn send_axes(&mut self, axes: [f32; 3]) -> Result<(), String> {
        if self.replacing_scene {
            return Ok(());
        }
        if let Some(controls) = &self.controls {
            controls.axes(axes).map_err(|error| error.to_string())?;
            self.witness.axes_sent += 1;
            self.witness.last_axes = axes;
            if axes.iter().any(|axis| axis.abs() > 0.0) {
                self.witness.axes_moving += 1;
            }
        }
        Ok(())
    }

    fn touch(
        &mut self,
        id: u64,
        phase: TouchPhase,
        location: [f64; 2],
        current_window: bool,
    ) -> Result<(), String> {
        if self.replacing_scene {
            return Ok(());
        }
        if self.route && self.witness.touch_thread.is_empty() {
            // Thread roles are recorded once, and only for the route.
            self.witness.touch_thread = thread_name();
        }
        let phase = match phase {
            TouchPhase::Started => Phase::Started,
            TouchPhase::Moved => Phase::Moved,
            TouchPhase::Ended => Phase::Ended,
            TouchPhase::Cancelled => Phase::Cancelled,
        };
        #[cfg(feature = "interface")]
        if current_window && self.input.as_ref().is_some_and(G::wants_input) {
            self.interface_touch(id, phase, location)?;
            return Ok(());
        }
        let _ = current_window;
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |window| window.scale_factor());
        let sent = self.gesture.touch(id, phase, location, scale);
        if let Some(axes) = sent {
            self.send_axes(axes)?;
        }
        // Touch transitions are rare; the route reads them promptly.
        if sent.is_some() || phase != Phase::Moved {
            self.write();
        }
        Ok(())
    }

    fn command(&mut self, event_loop: &ActiveEventLoop, command: Command) -> Result<(), String> {
        self.witness.commands += 1;
        if !self.route {
            self.witness.commands_refused += 1;
            return Ok(());
        }
        match command {
            Command::ReplaceSurface => self.replace_surface(event_loop)?,
            Command::HideView => {
                self.hidden = true;
                if let Some(window) = &self.window {
                    window.set_visible(false);
                }
            }
            Command::ShowView => {
                self.hidden = false;
                if let Some(window) = &self.window {
                    window.set_visible(true);
                }
            }
            Command::StallRender => self.stall_next = Some(StallPoint::AfterAcquire),
            Command::StallPresent => self.stall_next = Some(StallPoint::BeforePresent),
            Command::SampleActor => self.sample_actor = true,
            Command::LoseDevice => self.signals.lose_now.store(true, Ordering::Release),
            Command::HoldRecover => self.signals.hold_recover.store(true, Ordering::Release),
            Command::ReleaseRecover => self.signals.hold_recover.store(false, Ordering::Release),
            Command::StaleWake => {
                // An old-generation wake from the owner, and one request that
                // still carries the old generation: both must be refused.
                self.signals.stale_wake.store(true, Ordering::Release);
                self.stale_request = true;
            }
            Command::CaptureBegin
            | Command::CaptureSaturate
            | Command::CaptureSlow
            | Command::CaptureStill => {
                let mode = match command {
                    Command::CaptureSaturate => 2,
                    Command::CaptureSlow => 3,
                    Command::CaptureStill => capture::STILL,
                    _ => 1,
                };
                self.signals.capture.store(mode, Ordering::Release);
            }
            Command::CaptureEnd => self.signals.capture.store(4, Ordering::Release),
            Command::CaptureMove => self.send_axes([1.0, 0.0, 0.0])?,
            Command::CaptureRest => self.send_axes([0.0; 3])?,
            Command::ForceHeadroom => self.force_headroom = true,
            Command::Game(code) => {
                self.signals.game_command.store(code, Ordering::Release);
                if let Some(input) = &mut self.input {
                    G::command(input, code, self.origin.elapsed());
                }
                #[cfg(feature = "interface")]
                self.interface_input()?;
            }
            Command::HoldWorld | Command::RunWorld => {
                if self.state == State::Active {
                    self.policy.request(command == Command::HoldWorld);
                    self.reconcile_world()?;
                }
            }
        }
        self.witness.last_command = match command {
            Command::Game(code) => G::command_name(code).to_owned(),
            _ => format!("{command:?}"),
        };
        self.write();
        Ok(())
    }

    fn target(&mut self, target: f64) {
        if self.route {
            self.signals.capture_callbacks.observe(target);
        }
        self.witness.display_link_callbacks += 1;
        if self.route && self.witness.display_thread.is_empty() {
            // Thread roles are recorded once, and only for the route.
            self.witness.display_thread = thread_name();
        }
        if self.stall_in_flight {
            self.witness.stall_targets += 1;
        }
        if self.state != State::Active {
            self.witness.targets_ignored += 1;
            return;
        }
        if self.pending_target.replace(target).is_some() {
            self.witness.targets_coalesced += 1;
        }
    }

    /// An extent change revokes the current epoch at once: an in-flight section
    /// drops its old-extent drawable at its next check, and the next request
    /// configures the same surface at the new extent.
    fn resized(&mut self, extent: [u32; 2]) -> bool {
        if extent == self.observed_extent {
            return false;
        }
        self.lease.observe_extent(extent);
        self.lease.invalidate();
        self.observed_extent = extent;
        self.witness.resized(self.lease.epoch());
        true
    }

    fn dispatch(&mut self) -> Result<(), String> {
        if self.in_flight || self.controls.is_none() || self.state != State::Active {
            return Ok(());
        }
        if std::mem::take(&mut self.sample_actor) {
            // An explicit route witness; display callbacks never read the page.
            let render = self.render.as_ref().ok_or("iOS render owner missing")?;
            if render.try_send(Job::SampleActor).is_err() {
                return Err("bounded iOS render owner refused an actor sample".into());
            }
            self.in_flight = true;
            return Ok(());
        }
        if let Some(from) = self.lost_generation {
            // Frames wait while the device is lost; one recovery at a time.
            self.pending_target = None;
            if !self.recovering {
                let render = self.render.as_ref().ok_or("iOS render owner missing")?;
                if render.try_send(Job::Recover { from }).is_err() {
                    return Err("bounded iOS render owner refused a recovery".into());
                }
                self.in_flight = true;
                self.recovering = true;
                self.witness.recover_requests += 1;
                self.write();
            }
            return Ok(());
        }
        let Some(target) = self.pending_target.take() else {
            return Ok(());
        };
        // Backstop for a resize whose event has not been delivered yet.
        if let Some(window) = &self.window {
            let size = layer_extent(window);
            self.resized([size.width, size.height]);
        }
        if self.window.is_some()
            && !self.observed_extent.contains(&0)
            && let Some(scene) = self.pending_scene.take()
        {
            self.clear_input()?;
            let render = self.render.as_ref().ok_or("iOS render owner missing")?;
            if render.try_send(Job::ReplaceScene(scene)).is_err() {
                return Err("bounded iOS render owner refused a scene replacement".into());
            }
            self.in_flight = true;
            self.replacing_scene = true;
            return Ok(());
        }
        #[cfg(feature = "interface")]
        if let Some(input) = &mut self.input {
            G::tick(input, self.origin.elapsed());
            self.speak()?;
            self.interface_input()?;
        }
        // A stall request stays until a frame reaches the section and holds it.
        let stall = self.stall_next.map(|point| (point, STALL));
        let request = FrameRequest {
            sequence: self.witness.requests,
            surface_generation: self.lease.epoch(),
            device_generation: if std::mem::take(&mut self.stale_request) {
                self.device_generation.saturating_sub(1)
            } else {
                self.device_generation
            },
            target_media_seconds: target,
            extent: self.observed_extent,
            platform: render::FrameAdmission {
                present: !self.hidden && self.window.is_some(),
                display: self.display,
                display_tick: self.witness.display_link_callbacks,
                stall,
                #[cfg(feature = "interface")]
                interface: self
                    .interface_output
                    .then(|| {
                        self.window
                            .as_deref()
                            .and_then(|window| interface::output(window, self.observed_extent))
                    })
                    .flatten(),
            },
        };
        let render = self.render.as_ref().ok_or("iOS render owner missing")?;
        match render.try_send(Job::Frame(request)) {
            Ok(()) => {}
            Err(thrum_render::frame::SendFault::Busy(_)) => {
                return Err("bounded iOS render owner refused an idle request".into());
            }
            Err(thrum_render::frame::SendFault::Closed(_)) => {
                return Err("iOS render owner stopped".into());
            }
        }
        self.in_flight = true;
        self.witness.requests += 1;
        self.stall_in_flight = stall.is_some();
        Ok(())
    }

    fn render_done(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let render = self.render.as_ref().ok_or("iOS render owner missing")?;
        let Some(Reported { reply, thread }) = render.try_recv() else {
            if render.is_closed() {
                return Err("iOS render owner stopped before replying".into());
            }
            return Ok(());
        };
        self.in_flight = false;
        match reply {
            Reply::Prepared(prepared) => {
                let prepared = prepared?;
                self.witness.prepare_thread = thread.unwrap_or_default();
                self.witness.adapter = prepared.adapter;
                self.witness.format = format!("{:?}", prepared.format);
                self.install(prepared.scene)?;
                self.witness.device_generation = self.device_generation;
                if self.state == State::Starting {
                    self.state = State::Active;
                }
                // A resume during preparation found no controls and left the
                // link stopped; the link starts here for any active state.
                if self.state == State::Active {
                    start_display_link()?;
                }
                self.reconcile_world()?;
            }
            Reply::SceneReplaced { request, result } => {
                self.replacing_scene = false;
                match result {
                    Ok(Some(opened)) => {
                        let paused = self.policy.desired();
                        self.policy = WorldLifecyclePolicy::default();
                        self.policy.request(paused);
                        self.install(opened)?;
                    }
                    Ok(None) => {
                        // A newer request supersedes a deferred one.
                        if self.pending_scene.is_some() {
                            self.deliver_scene_request()?;
                        } else {
                            self.pending_scene = Some(request);
                        }
                    }
                    #[expect(
                        clippy::print_stderr,
                        reason = "report a nonfatal game scene preparation error"
                    )]
                    Err(error) => {
                        eprintln!("iOS could not replace the scene: {error}");
                        self.deliver_scene_request()?;
                    }
                }
                self.reconcile_world()?;
            }
            Reply::Recovered(result) => {
                self.recovering = false;
                self.recovered(result)?;
            }
            Reply::Actor(position) => {
                self.witness.actor_samples += 1;
                self.witness.actor_position = position;
                self.write();
            }
            Reply::Frame(frame) => {
                let frame = frame?;
                if self
                    .controls
                    .as_ref()
                    .and_then(MobileControls::world)
                    .is_none()
                {
                    (self.witness.overloads, self.witness.refused_ticks) =
                        frame.platform.inline_overloads;
                    if let Some(report) = frame.outcome {
                        self.witness.world_tick = report.tick;
                    }
                }
                if let Some(thread) = thread {
                    self.witness.frame_thread = thread;
                }
                self.stall_in_flight = false;
                let stall_ended = frame.platform.stalled;
                if stall_ended {
                    self.stall_next = None;
                    self.stalling = false;
                    self.witness.stalls += 1;
                    self.witness.stall_status = format!("{:?}", frame.platform.status);
                }
                self.witness.frame(&frame);
                if self.state == State::Active
                    && self.lease.is_current(frame.platform.epoch)
                    && let Some(shown) = &frame.platform.readback
                    && let Some(input) = &mut self.input
                {
                    #[cfg(feature = "interface")]
                    if let Some(viewport) = G::viewport(shown) {
                        self.interface_scale = f64::from(viewport.scale);
                        self.witness.interface_viewport = Some(serde_json::json!({
                            "extent": viewport.extent, "scale": viewport.scale, "insets": viewport.insets,
                        }));
                    }
                    let write =
                        G::submitted(input, shown, self.witness.presented, self.origin.elapsed());
                    #[cfg(feature = "interface")]
                    self.interface_input()?;
                    if write {
                        self.write();
                    }
                }
                if frame.platform.status == render::SurfaceStatus::DeviceLost
                    && frame.platform.acquired
                    && self.state == State::Active
                {
                    // wgpu cannot discard a drawable of a destroyed device, so
                    // the surface stays "acquired" for any device: replace it
                    // (revoke, detach, and a fresh window and surface below).
                    self.release_surface();
                    self.restore = true;
                    self.witness.loss_replacements += 1;
                }
                self.reconcile_world()?;
                if stall_ended {
                    // World wakes kept updating the tick on UIKit during the stall.
                    self.witness.stall_tick_end = self.witness.world_tick;
                }
                if stall_ended || self.witness.replies.is_multiple_of(WITNESS_EVERY) {
                    self.write();
                }
            }
        }
        self.finish_release(event_loop)?;
        self.dispatch()
    }

    /// wgpu reported a device generation lost. Revoke the lease (bump the
    /// epoch) so no section admitted before the loss presents, keep the world
    /// lane running, and let `dispatch` send the one recovery.
    fn device_lost(&mut self, generation: u64) -> Result<(), String> {
        if generation != self.device_generation || self.lost_generation.is_some() {
            self.witness.stale_loss_wakes += 1;
            self.write();
            return Ok(());
        }
        self.lease.invalidate();
        self.lost_generation = Some(generation);
        self.witness.losses += 1;
        self.witness.lost_generation = generation;
        self.write();
        self.dispatch()
    }

    fn recovered(&mut self, result: Result<Recovered, RecoverFault>) -> Result<(), String> {
        match result {
            Ok(recovered) if self.lost_generation == Some(recovered.from) => {
                self.device_generation = recovered.generation;
                self.lost_generation = None;
                self.recover_failures = 0;
                // The surface is configured afresh for the new device.
                self.lease.invalidate();
                self.witness.recovered(&recovered);
            }
            Ok(_) | Err(RecoverFault::Stale) => self.witness.recover_stale += 1,
            Err(RecoverFault::Deferred) => self.witness.recover_deferred += 1,
            Err(RecoverFault::CandidateLost) => {
                self.witness.recover_candidate_lost += 1;
                self.recover_failures += 1;
            }
            Err(RecoverFault::Failed(error)) => {
                self.witness.recover_failed += 1;
                self.witness.recover_error = error.replace([' ', '\n'], "_");
                self.recover_failures += 1;
            }
        }
        self.write();
        if self.recover_failures >= RECOVER_ATTEMPTS {
            return Err(format!(
                "iOS device recovery failed {} times; the world lane is still running",
                self.recover_failures
            ));
        }
        Ok(())
    }

    /// Consume one lifecycle reply, observe health, and send the next request.
    fn reconcile_world(&mut self) -> Result<(), String> {
        // The old world lane belongs to the owner until the scene-change reply.
        if self.replacing_scene {
            return Ok(());
        }
        let Some(controls) = self.controls.as_ref().and_then(MobileControls::world) else {
            return Ok(());
        };
        let mut acknowledged = false;
        if self.policy.needs_reply()
            && let Some(reply) = controls
                .poll_lifecycle_reply()
                .map_err(|error| error.to_string())?
        {
            self.policy
                .acknowledge(reply.request)
                .map_err(|error| error.to_string())?;
            self.witness
                .world_reply(reply.request, reply.id.epoch.0, reply.id.tick);
            acknowledged = true;
        }
        match controls.check_health() {
            Ok(tick) => self.witness.world_tick = tick,
            Err(WorldLaneFault::Overload(refused)) => self.policy.overloaded(refused),
            Err(error) => return Err(error.to_string()),
        }
        if let Some(request) = self.policy.next_request() {
            match controls.request_lifecycle(request) {
                Ok(()) => {
                    self.policy.accepted(request);
                    if request == WorldLifecycle::Pause {
                        self.witness.pause_requests += 1;
                    }
                }
                Err(WorldLaneFault::Busy) => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        if acknowledged {
            self.write();
        }
        Ok(())
    }

    /// Rewrite the witness file. Route runs only: an ordinary launch does no
    /// witness I/O on UIKit.
    fn write(&mut self) {
        if !self.route {
            return;
        }
        self.witness.state = format!("{:?}", self.state);
        self.witness.epoch = self.lease.epoch();
        self.witness.world_paused = self.policy.confirmed_paused();
        if self
            .controls
            .as_ref()
            .and_then(MobileControls::world)
            .is_some()
        {
            self.witness.overloads = self.policy.overload_count();
            self.witness.refused_ticks = self.policy.refused_ticks();
        }
        self.witness.gesture = self.gesture.counters();
        self.witness.input_epoch = self.gesture.epoch();
        self.witness.stall_active = self.stalling;
        self.witness.world_thread = WORLD_THREAD.get().cloned().unwrap_or_default();
        self.witness.live_detached_windows = live_detached_windows();
        let game = self.input.as_ref().map_or_else(String::new, G::witness);
        if let Some(name) = self.options.witness {
            self.witness.write(name, &game);
        }
    }

    fn install(&mut self, prepared: render::SceneReady<G>) -> Result<(), String> {
        self.origin = prepared.origin;
        self.controls = Some(prepared.controls);
        self.tell_controls();
        self.input = Some(prepared.input);
        #[cfg(feature = "interface")]
        {
            self.interface_output = prepared.output_metrics;
        }
        self.deliver_scene_request()
    }

    fn deliver_scene_request(&mut self) -> Result<(), String> {
        if !self.replacing_scene
            && let (Some(input), Some(request)) = (&mut self.input, &self.pending_scene)
            && G::scene_request(input, request, self.origin.elapsed())
        {
            self.pending_scene = None;
            #[cfg(feature = "interface")]
            self.interface_input()?;
            self.write();
        }
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: String) {
        if let Some(name) = self.options.witness {
            witness::write_fault(name, &error);
        }
        self.error = Some(error);
        event_loop.exit();
    }

    /// Time one UIKit callback; a long one would show UIKit waiting.
    /// Callbacks that create or detach windows (lifecycle, commands, or a
    /// frame reply completing a deferred replacement) are timed apart from
    /// per-frame and input callbacks.
    fn timed(
        &mut self,
        event_loop: &ActiveEventLoop,
        kind: &'static str,
        run: impl FnOnce(&mut Self, &ActiveEventLoop) -> Result<(), String>,
    ) {
        let start = Instant::now();
        // A held section or an outstanding recovery: a UIKit callback that
        // waited on the owner would show here.
        let stalled = self.stall_in_flight || self.recovering;
        let windows = (self.witness.installs, self.witness.detached_windows);
        let result = run(self, event_loop);
        let lifecycle = matches!(kind, "resumed" | "suspended" | "command")
            || windows != (self.witness.installs, self.witness.detached_windows);
        self.witness.main_callback(
            start.elapsed(),
            stalled || self.stall_in_flight || self.recovering,
            lifecycle,
            kind,
        );
        if let Err(error) = result {
            self.fail(event_loop, error);
        }
    }
}

impl<G: MobileGame> ApplicationHandler<ShellEvent> for Shell<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.timed(event_loop, "resumed", |shell, event_loop| {
            shell.resume(event_loop)
        });
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.timed(event_loop, "suspended", |shell, _| shell.suspend());
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: ShellEvent) {
        let kind = match event {
            ShellEvent::Target(..) => "target",
            ShellEvent::RenderDone => "render",
            ShellEvent::WorldAdvanced => "world",
            ShellEvent::Stalling => "stalling",
            ShellEvent::DeviceLost(_) => "device-lost",
            ShellEvent::RecoverHeld => "recover-held",
            ShellEvent::Command(_) => "command",
            ShellEvent::SceneConnected => "scene connected",
            ShellEvent::SceneRequested(_) => "scene requested",
        };
        self.timed(event_loop, kind, |shell, event_loop| match event {
            ShellEvent::Target(tick) => {
                let headroom = tick.headroom;
                shell.witness.screen_headroom = headroom;
                // The governor works from the screen's own refresh, which the link no longer
                // follows while pictures stay up for two.
                if PICTURE_REFRESHES.load(Ordering::Acquire) == 1 {
                    shell.display.interval = tick.interval;
                }
                shell.display.thermal = tick.heat;
                let effective = if shell.force_headroom {
                    2.0_f32
                } else {
                    headroom
                };
                shell
                    .signals
                    .headroom
                    .store(u64::from(effective.to_bits()), Ordering::Release);
                shell.target(tick.target);
                shell.dispatch()
            }
            ShellEvent::RenderDone => shell.render_done(event_loop),
            ShellEvent::WorldAdvanced => shell.reconcile_world(),
            ShellEvent::Stalling => {
                shell.stalling = true;
                shell.witness.stall_tick_start = shell.witness.world_tick;
                // The route waits for this before revoking the stalled surface.
                shell.write();
                Ok(())
            }
            ShellEvent::DeviceLost(generation) => shell.device_lost(generation),
            ShellEvent::RecoverHeld => {
                shell.witness.recover_held += 1;
                shell.write();
                Ok(())
            }
            ShellEvent::Command(command) => shell.command(event_loop, command),
            ShellEvent::SceneConnected if shell.render.is_none() => shell.start(event_loop),
            ShellEvent::SceneConnected => Ok(()),
            ShellEvent::SceneRequested(scene) => {
                shell.pending_scene = Some(scene);
                shell.deliver_scene_request()
            }
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().is_none_or(|window| window.id() != id) {
            // A touch held across replacement ends on its detached window. Its
            // revoked id makes the gesture count it stale.
            if let WindowEvent::Touch(touch) = event
                && touch.phase != TouchPhase::Started
                && self.retired.contains(&id)
            {
                self.witness.old_window_touches += 1;
                self.timed(event_loop, "touch", |shell, _| {
                    shell.touch(
                        touch.id,
                        touch.phase,
                        [touch.location.x, touch.location.y],
                        false,
                    )
                });
            }
            return;
        }
        self.timed(event_loop, "window", |shell, event_loop| match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                Ok(())
            }
            WindowEvent::Touch(touch) => shell.touch(
                touch.id,
                touch.phase,
                [touch.location.x, touch.location.y],
                true,
            ),
            #[cfg(feature = "interface")]
            WindowEvent::KeyboardInput { event, .. } => shell.keyboard(&event),
            WindowEvent::Resized(_) => {
                // winit also queues `Resized` at window creation and layout
                // with sizes that can lag the layer; read the one source.
                let Some(size) = shell.window.as_ref().map(|window| layer_extent(window)) else {
                    return Ok(());
                };
                if shell.resized([size.width, size.height]) {
                    shell.witness.resize_events += 1;
                    shell.write();
                }
                Ok(())
            }
            _ => Ok(()),
        });
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
    }
}

/// The surface's extent: the view's full bounds in pixels, which the Metal
/// layer tracks and `Resized` reports. winit's iOS `inner_size` is the safe
/// area, which would configure a smaller drawable stretched over the layer.
fn layer_extent(window: &Window) -> winit::dpi::PhysicalSize<u32> {
    window.outer_size()
}

/// The calling thread's role: `main` when the OS reports UIKit's main thread
/// (Rust leaves the iOS main thread unnamed), else the Rust thread name.
#[expect(
    unsafe_code,
    reason = "pthread_main_np reports whether the caller is the process main thread"
)]
fn thread_name() -> String {
    unsafe extern "C" {
        fn pthread_main_np() -> i32;
    }
    // SAFETY: pthread_main_np takes no arguments and only reads thread state.
    if unsafe { pthread_main_np() } != 0 {
        return "main".to_owned();
    }
    thread::current().name().unwrap_or("unnamed").to_owned()
}

fn notify_world() {
    WORLD_THREAD.get_or_init(thread_name);
    if let Some(shell) = SHELL.get() {
        drop(shell.send_event(ShellEvent::WorldAdvanced));
    }
}

/// Queue a game-specific request from the app's main-thread UIKit URL handler.
pub fn request_scene(request: SceneRequest) {
    if let Some(shell) = SHELL.get() {
        drop(shell.send_event(ShellEvent::SceneRequested(request)));
    }
}

#[expect(
    unsafe_code,
    reason = "the UIKit scene delegate forwards its connection through C"
)]
#[unsafe(no_mangle)]
extern "C" fn thrum_ios_scene_connected() {
    if let Some(shell) = SHELL.get() {
        drop(shell.send_event(ShellEvent::SceneConnected));
    }
}

/// Run a game from the shared Swift bootstrap on the UIKit main thread.
///
/// # Errors
/// Returns the event loop or game error when the app exits.
/// # Panics
/// Panics when called more than once per process.
pub fn run<G: MobileGame>(game: G, options: MobileOptions) -> Result<(), GameError> {
    let event_loop = EventLoop::<ShellEvent>::with_user_event()
        .build()
        .map_err(|error| GameError::Rejected(format!("iOS event loop: {error}")))?;
    SHELL
        .set(event_loop.create_proxy())
        .unwrap_or_else(|_| panic!("one iOS shell event loop"));
    let mut shell = Shell::new(game, options);
    if let Err(error) = event_loop.run_app(&mut shell) {
        shell.error = Some(format!("iOS event loop: {error}"));
    }
    match shell.error {
        Some(error) => {
            if let Some(name) = shell.options.witness {
                witness::write_fault(name, &error);
            }
            Err(GameError::Rejected(error))
        }
        None => Ok(()),
    }
}
