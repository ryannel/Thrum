//! Headless opportunities through the ordinary game, world lane and presenter.
//!
//! The output texture substitutes for an OS drawable. This adapter proves no
//! window, compositor, display-link or physical-display behavior.

use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};

use thrum_core::sim::{UnexpectedLifecycleReply, WorldLaneFault, WorldLifecyclePolicy};
use thrum_render::{
    capabilities::DeviceCapabilities,
    present::SurfaceProfile,
    runtime::{
        CaptureLimits, DriveReport, FrameError, FrameHost, FrameSample, SubmittedImage,
        SurfaceOutput,
    },
    synthetic::{CaptureSource, OUTPUT_FORMAT},
};

use crate::{Game, GameError, Gpu, WorldLink, game::apply_frame_edits};

pub mod clock;
#[cfg(feature = "dev-link")]
pub mod pixel;
pub mod thread_policy;
pub use crate::capture_writer as writer;

/// Open the Metal device that `game`'s window would open, with no window: its optional hardware
/// where the device offers it, and the Apple tile recipe when the game prefers it with that.
///
/// # Errors
/// Returns the adapter's or the device's failure, or names required hardware it lacks.
#[cfg(target_os = "macos")]
pub async fn open_device<G: Game>(
    game: &G,
) -> Result<thrum_render::capabilities::OpenedDevice, thrum_render::capabilities::HardwareLaunchError>
{
    open_metal(game.hardware_requests(), game.prefer_apple_tile_with()).await
}

#[cfg(target_os = "macos")]
pub(crate) async fn open_metal(
    hardware: &[thrum_render::capabilities::HardwareRequest],
    prefer_apple_tile_with: &[thrum_render::capabilities::HardwareFeature],
) -> Result<thrum_render::capabilities::OpenedDevice, thrum_render::capabilities::HardwareLaunchError>
{
    use thrum_render::capabilities::{DeviceRecipe, Recipe, metal_instance};

    let instance = metal_instance();
    let mut opened = DeviceRecipe {
        hardware,
        ..DeviceRecipe::default()
    }
    .open(&instance, None)
    .await?;
    if prefer_apple_tile_with
        .iter()
        .any(|&feature| opened.capabilities.hardware_enabled(feature))
    {
        opened.capabilities = opened.capabilities.with_preferred_recipe(Recipe::AppleTile);
    }
    Ok(opened)
}

/// How long one frame may take to come back from the GPU, which others on the machine may keep busy
/// for many seconds. A frame that is given up on ends the game for whoever plays it through a tool.
const FRAME_WAIT: Duration = Duration::from_secs(30);

/// Failure to prepare or drive an offscreen game.
#[derive(Debug)]
pub enum OffscreenError {
    /// The output dimensions contain a zero axis.
    EmptyExtent,
    /// The parameter file is invalid.
    Parameters(thrum_controls::ControlError),
    /// The file contains entries that were refused.
    RefusedParameters(thrum_controls::FileReport),
    /// The game has no world lifecycle to drive.
    MissingLifecycle,
    /// The world did not acknowledge a lifecycle request before the deadline.
    LifecycleTimeout,
    /// The world lane refused a request or failed.
    World(WorldLaneFault),
    /// The world acknowledged a different transition than the one requested.
    LifecycleReply(UnexpectedLifecycleReply),
    /// The game could not prepare or apply an edit.
    Game(GameError),
    /// The frame runtime failed.
    Frame(FrameError),
}

impl fmt::Display for OffscreenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyExtent => formatter.write_str("offscreen output extent must be nonzero"),
            Self::Parameters(error) => error.fmt(formatter),
            Self::RefusedParameters(report) => write!(formatter, "offscreen controls: {report}"),
            Self::MissingLifecycle => formatter.write_str("game has no world lifecycle"),
            Self::LifecycleTimeout => formatter.write_str("world lifecycle timeout"),
            Self::World(error) => error.fmt(formatter),
            Self::LifecycleReply(error) => error.fmt(formatter),
            Self::Game(error) => error.fmt(formatter),
            Self::Frame(error) => error.fmt(formatter),
        }
    }
}

impl Error for OffscreenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Parameters(error) => Some(error),
            Self::World(error) => Some(error),
            Self::LifecycleReply(error) => Some(error),
            Self::Game(error) => Some(error),
            Self::Frame(error) => Some(error),
            _ => None,
        }
    }
}

/// A prepared game on the calling render-owner thread, with its ordinary
/// autonomous world lane and an engine texture replacing the OS surface.
pub struct Offscreen<G: Game> {
    device: thrum_render::runtime::DeviceSite,
    game: G,
    host: FrameHost<G::World, G::Scene>,
    output: wgpu::Texture,
    view: wgpu::TextureView,
    extent: [u32; 2],
    format: wgpu::TextureFormat,
    origin: Instant,
    lifecycle: WorldLifecyclePolicy,
    replay_pending: bool,
    picture: crate::next_picture::NextPicture,
    /// Dropped with the host, after which no save compiles.
    #[cfg(live_shaders)]
    _engine_shaders: Option<crate::file_watch::FileWatch>,
}

/// Explicit boundary diagnostic, never enabled by the ordinary game loop.
#[derive(Clone, Copy, Debug)]
pub enum NativeFault {
    /// Uninterrupted control with the same history reset checkpoint.
    Control,
    /// Reject optional native work and select the prepared twin.
    Reject,
    /// Replace the engine presenter consumer after an extent refit/restore.
    Surface,
    /// Inject the raw command-buffer error observation after real native writes.
    CommandError,
    /// Destroy the old wgpu device after encoding; abandon without a flush.
    DeviceLoss,
}

impl<G: Game> Offscreen<G> {
    /// Exercise a labelled failure at a drained capture boundary. Capture is
    /// disabled before injected work; the caller restarts it after recovery.
    /// # Errors
    /// Refuses pending frames, missing diagnostic or unexpected error ordering.
    pub fn native_fault(&mut self, fault: NativeFault) -> Result<(), FrameError> {
        if self.host.pending_frames() != 0 {
            return Err(FrameError::InvalidState(
                "native fault needs a drained diagnostic",
            ));
        }
        if matches!(fault, NativeFault::CommandError) && self.host.native_witness_report().is_none()
        {
            return Err(FrameError::InvalidState(
                "command-error injection needs a native diagnostic",
            ));
        }
        self.host.disable_submitted_capture();
        match fault {
            NativeFault::Control => self.host.invalidate_history(),
            NativeFault::Reject => {
                self.host.reject_native_provider();
            }
            NativeFault::Surface => {
                let _transition = self.device.transition("headless surface replacement");
                self.host
                    .resize_surface([self.extent[0] - 16, self.extent[1]])?;
                self.host.resize_surface(self.extent)?;
                self.output = presenter_output(&self.device, self.extent, self.format);
                self.view = self
                    .output
                    .create_view(&wgpu::TextureViewDescriptor::default());
            }
            NativeFault::DeviceLoss => {
                let device = self.device.clone();
                let encoded = self.host.advance(self.origin.elapsed())?.encode_scene()?;
                device.destroy();
                encoded.abandon_lost_device();
            }
            NativeFault::CommandError => {
                self.host.inject_native_completion_error();
                self.host
                    .advance(self.origin.elapsed())?
                    .encode_scene()?
                    .submit(Some(&SurfaceOutput {
                        view: &self.view,
                        extent: self.extent,
                    }))?;
                self.device
                    .poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(Duration::from_secs(10)),
                    })
                    .map_err(|error| FrameError::gpu("native fault wait", error))?;
                if !matches!(
                    self.host.poll_completed(),
                    Err(FrameError::NativeCommandBuffer { .. })
                ) {
                    return Err(FrameError::InvalidState(
                        "native error failed to reach generation owner",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Rebuild GPU resources from the retained game/world after a native error
    /// or explicit device loss. The platform supplies the newer generation. The
    /// next step replays the game's presentation edits before encoding.
    /// # Errors
    /// Refuses stale generation or failed detached preparation before publishing.
    pub async fn recover_device(
        &mut self,
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
    ) -> Result<(), FrameError> {
        let mut candidate = self
            .host
            .device_prepare_inputs()?
            .prepare(
                capabilities,
                queue,
                Some(SurfaceProfile {
                    format: self.format,
                    extent: self.extent,
                }),
            )
            .await?;
        self.host.publish_device(&mut candidate)?;
        self.adopt_device(capabilities);
        Ok(())
    }

    /// Draw on the device the host now uses, starting with the game's whole presentation state.
    fn adopt_device(&mut self, capabilities: &DeviceCapabilities) {
        self.output = presenter_output(capabilities.site(), self.extent, self.format);
        self.view = self
            .output
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.device = capabilities.site().clone();
        self.replay_pending = true;
    }

    /// Prepare through `Game::prepare`, including its resident world lane.
    /// Call and drive this on the render-owner thread, without AppKit.
    /// # Errors
    /// Returns the game's preparation error or invalid output dimensions.
    pub fn new(
        game: G,
        device: &wgpu::Device,
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        extent: [u32; 2],
    ) -> Result<Self, OffscreenError> {
        Self::with_surface(
            game,
            device,
            capabilities,
            queue,
            SurfaceProfile {
                format: OUTPUT_FORMAT,
                extent,
            },
        )
    }

    /// As [`Self::new`], with an engine texture of the given format and extent in place of
    /// the OS surface, such as the format a platform's drawable would have.
    /// # Errors
    /// Returns the game's preparation error or invalid output dimensions.
    pub fn with_surface(
        mut game: G,
        device: &wgpu::Device,
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        surface: SurfaceProfile,
    ) -> Result<Self, OffscreenError> {
        let SurfaceProfile { format, extent } = surface;
        if extent.contains(&0) {
            return Err(OffscreenError::EmptyExtent);
        }
        #[cfg(live_shaders)]
        let engine_shaders = crate::engine_shaders::follow(&game.reload_files());
        let prepared = pollster::block_on(game.prepare(
            Gpu {
                device,
                queue,
                capabilities,
                surface,
            },
            Box::new(|| {}),
        ))
        .map_err(OffscreenError::Game)?;
        let output = presenter_output(capabilities.site(), extent, format);
        let view = output.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self {
            device: capabilities.site().clone(),
            game,
            host: prepared.host,
            output,
            view,
            extent,
            format,
            origin: prepared.origin.unwrap_or_else(Instant::now),
            lifecycle: WorldLifecyclePolicy::default(),
            replay_pending: false,
            picture: crate::next_picture::NextPicture::default(),
            #[cfg(live_shaders)]
            _engine_shaders: engine_shaders,
        })
    }

    /// Pixels across and down of the output.
    #[must_use]
    pub fn extent(&self) -> [u32; 2] {
        self.extent
    }

    /// Give the scene and the output another size, from the next frame on. A capture is enabled
    /// after it, because one keeps the size it began with.
    /// # Errors
    /// An empty size, or work of the frames before that did not end.
    pub fn resize(&mut self, extent: [u32; 2]) -> Result<(), OffscreenError> {
        if extent.contains(&0) {
            return Err(OffscreenError::EmptyExtent);
        }
        self.finish_frames()?;
        let _transition = self.device.transition("offscreen resize");
        let resized = self.host.resize_scene_surface(extent);
        if !resized.map_err(OffscreenError::Frame)? {
            return Err(OffscreenError::Frame(FrameError::InvalidState(
                "a frame is still under way at the size before",
            )));
        }
        self.output = presenter_output(&self.device, extent, self.format);
        self.view = self
            .output
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.extent = extent;
        Ok(())
    }

    /// The files the game reads again when they are saved.
    #[must_use]
    pub fn reload_files(&self) -> Vec<std::path::PathBuf> {
        self.game.reload_files()
    }

    /// Read the game's own files again, as the window does when one is saved. The next frames show
    /// what became of them.
    pub fn reload(&mut self) {
        self.game.reload();
    }

    /// The same monotonic origin supplied to the game's world lane.
    pub fn origin(&self) -> Instant {
        self.origin
    }

    /// The offscreen surface texture drawn by the presenter.
    #[must_use]
    pub fn surface_texture(&self) -> &wgpu::Texture {
        &self.output
    }

    /// The prepared game.
    pub fn game(&self) -> &G {
        &self.game
    }

    /// Drive the game's ordinary interface router for a headless capture.
    /// # Errors
    /// Returns a game input refusal.
    #[cfg(feature = "interface")]
    pub fn interface_input(
        &mut self,
        event: thrum_ui::Event<crate::KeyCode>,
    ) -> Result<(), OffscreenError> {
        self.game
            .interface_input(event, self.origin.elapsed())
            .map_err(OffscreenError::Game)?;
        Ok(())
    }

    /// Report the output's density and safe area to the game's interface, as a window does when
    /// it opens on a display.
    /// # Errors
    /// Returns a game refusal of the edits.
    #[cfg(feature = "interface")]
    pub fn interface_output(&mut self, output: crate::OutputMetrics) -> Result<(), OffscreenError> {
        if self.game.wants_interface_output() {
            let edits = self.game.interface_output(output);
            G::apply(&mut self.host, edits).map_err(OffscreenError::Game)?;
        }
        Ok(())
    }

    /// The game's accepted control values, in engine units, for provenance.
    pub fn controls(&self) -> &thrum_controls::Controls {
        self.game.controls()
    }

    /// Apply a validated parameter file through the game's normal semantic
    /// handler. Pause/resume acknowledges the existing world-lane barrier.
    /// # Errors
    /// Refuses invalid controls or a lifecycle acknowledgement timeout.
    pub fn parameters(&mut self, json: &str) -> Result<(), OffscreenError> {
        let report = self
            .game
            .controls_mut()
            .apply_file(json)
            .map_err(OffscreenError::Parameters)?;
        if !report.problems.is_empty() {
            return Err(OffscreenError::RefusedParameters(report));
        }
        self.apply_controls()
    }

    /// Apply one typed panel edit through the game's normal semantic handler. A number is in the
    /// control's display units, as a person enters it.
    /// # Errors
    /// Refuses an unknown key, an invalid value or a lifecycle acknowledgement timeout.
    pub fn edit_control(
        &mut self,
        key: &str,
        value: thrum_controls::Value,
    ) -> Result<bool, OffscreenError> {
        let controls = self.game.controls_mut();
        let id = controls.lookup(key).map_err(OffscreenError::Parameters)?;
        let changed = match value {
            thrum_controls::Value::Number(number) => controls.edit_display(id, number.into()),
            value => controls.edit_value(id, value),
        }
        .map_err(OffscreenError::Parameters)?;
        self.apply_controls()?;
        Ok(changed)
    }

    fn apply_controls(&mut self) -> Result<(), OffscreenError> {
        let (edits, paused) = self.game.take_edits();
        G::apply(&mut self.host, edits).map_err(OffscreenError::Game)?;
        if let Some(paused) = paused {
            let world = self.game.world().ok_or(OffscreenError::MissingLifecycle)?;
            self.lifecycle.request(paused);
            settle_world_lifecycle(world, &mut self.lifecycle)?;
            self.game.observe_paused(paused);
        }
        Ok(())
    }

    /// Reconcile a current overload through the world lifecycle policy and report its refused ticks.
    /// A render report can outlive an overload, so the current world status decides.
    /// # Errors
    /// Returns a world fault, refused transition or acknowledgement timeout.
    pub fn recover_world_overload(&mut self) -> Result<Option<u64>, OffscreenError> {
        let world = self.game.world().ok_or(OffscreenError::MissingLifecycle)?;
        let (episodes, refused) = (
            self.lifecycle.overload_count(),
            self.lifecycle.refused_ticks(),
        );
        settle_world_lifecycle(world, &mut self.lifecycle)?;
        Ok((self.lifecycle.overload_count() != episodes)
            .then_some(self.lifecycle.refused_ticks() - refused))
    }

    /// Enable the renderer's three-slot tap without creating another GPU owner.
    /// # Errors
    /// Returns an already-enabled capture error.
    pub fn enable_capture(&mut self, session: u64) -> Result<(), FrameError> {
        self.host.enable_submitted_capture(session)
    }

    /// Enable capture with a measured, explicitly bounded working-set profile.
    /// # Errors
    /// Refuses invalid capacities or a pixel-byte allowance overflow.
    pub fn enable_capture_with_limits(
        &mut self,
        session: u64,
        limits: CaptureLimits,
    ) -> Result<(), FrameError> {
        self.host
            .enable_submitted_capture_with_limits(session, limits)
    }

    /// Enable the same submitted-image tap at a declared prepared engine stage.
    /// # Errors
    /// Refuses pending frames during a stage change, invalid capture capacities
    /// or preparation failure. Drain ordinary frames before changing stages.
    pub fn enable_capture_from(
        &mut self,
        session: u64,
        limits: CaptureLimits,
        source: CaptureSource,
    ) -> Result<(), FrameError> {
        self.host
            .enable_submitted_capture_from(session, limits, source)
    }

    /// Submit from actual elapsed host time through the ordinary surface gate.
    /// # Errors
    /// Returns the ordinary world/render failure; no capture admission bypass.
    pub fn step(&mut self) -> Result<DriveReport, OffscreenError> {
        self.host.set_presentation_lead(Duration::ZERO);
        self.drive(self.origin.elapsed())
    }

    /// Advance the ordinary world clock without extracting or submitting a picture.
    /// # Errors
    /// Returns an authoritative world or clock failure.
    pub fn skip_draw(&mut self) -> Result<DriveReport, OffscreenError> {
        self.host
            .advance_without_rendering(self.origin.elapsed())
            .map_err(OffscreenError::Frame)
    }

    /// Consume a clock target using the native render actor's lead policy.
    /// Expired targets have zero lead; controls/render delay is included.
    /// # Errors
    /// Returns the ordinary world/render failure.
    pub fn step_for(
        &mut self,
        opportunity: &clock::Opportunity,
    ) -> Result<DriveReport, OffscreenError> {
        let observation = self.origin.elapsed();
        let lead = thrum_render::frame::display_target_lead(
            opportunity
                .target
                .saturating_duration_since(self.origin)
                .as_secs_f64(),
            observation.as_secs_f64(),
        );
        self.host.set_presentation_lead(lead.duration);
        self.host.set_presentation_target(
            opportunity.target.saturating_duration_since(self.origin),
            lead.status,
        );
        self.drive(observation)
    }

    fn drive(&mut self, observation: Duration) -> Result<DriveReport, OffscreenError> {
        #[cfg(live_shaders)]
        if let Some(opened) = crate::engine_shaders::remake(
            &mut self.host,
            self.game.hardware_requests(),
            Some(SurfaceProfile {
                format: self.format,
                extent: self.extent,
            }),
        )
        .map_err(OffscreenError::Frame)?
        {
            self.adopt_device(&opened.capabilities);
        }
        #[cfg(feature = "interface")]
        if self.game.wants_interface_input() {
            self.game.interface_tick(observation);
        }
        apply_frame_edits(&mut self.game, &mut self.host, self.replay_pending)
            .map_err(OffscreenError::Game)?;
        self.replay_pending = false;
        if let Some(requested) = self.game.frame_timing_demand() {
            self.host.set_timing_requested(requested);
        }
        let picture = self
            .picture
            .arm(&mut self.host, self.game.picture_request());
        let report = self
            .host
            .drive(
                observation,
                Some(&SurfaceOutput {
                    view: &self.view,
                    extent: self.extent,
                }),
            )
            .map_err(OffscreenError::Frame)?;
        let readback = G::readback(&self.host);
        #[cfg(feature = "interface")]
        if report.submitted
            && self.game.wants_interface_input()
            && let Some(index) = self.last_submission()
        {
            self.game.interface_submitted(&readback, index, observation);
        }
        self.game.observe(readback);
        if let Some((id, image)) = picture.or_else(|| self.picture.collect(&mut self.host)) {
            self.game.observe_picture(id, image);
        }
        Ok(report)
    }

    /// Submit at an explicit observation time on the world's clock, through the ordinary
    /// surface gate, for a capture that steps a fixed clock itself.
    /// # Errors
    /// Returns the ordinary world/render failure.
    pub fn step_at(&mut self, observation: Duration) -> Result<DriveReport, OffscreenError> {
        self.host.set_presentation_lead(Duration::ZERO);
        self.drive(observation)
    }

    /// The prepared game's frame host, for the game's own operations on it.
    pub fn host(&self) -> &FrameHost<G::World, G::Scene> {
        &self.host
    }

    /// The prepared game's frame host, for the game's own operations on it.
    pub fn host_mut(&mut self) -> &mut FrameHost<G::World, G::Scene> {
        &mut self.host
    }

    /// Submission ID associated with the last successful ordinary step.
    pub fn last_submission(&self) -> Option<u64> {
        self.host.last_submission()
    }

    /// Drain one normal completed frame, driving nonblocking device polling.
    /// # Errors
    /// Returns a GPU completion failure.
    pub fn completed(&mut self) -> Result<Option<FrameSample>, FrameError> {
        let sample = self.host.poll_completed()?;
        if let Some(sample) = &sample {
            self.game.observe_frame(sample);
        }
        Ok(sample)
    }

    /// Wait until the GPU has finished every submitted frame, give the game the picture it asked for
    /// if one of them holds it, and return the samples that came back, whose timestamps may be a
    /// frame behind.
    /// # Errors
    /// Returns a GPU completion failure, or a frame that never finishes.
    pub fn finish_frames(&mut self) -> Result<Vec<FrameSample>, OffscreenError> {
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(FRAME_WAIT),
            })
            .map_err(|error| {
                OffscreenError::Frame(FrameError::gpu("offscreen frame wait", error))
            })?;
        let samples = self.retire(|host| host.pending_frames() == 0)?;
        if let Some((id, image)) = self.picture.collect(&mut self.host) {
            self.game.observe_picture(id, image);
        }
        Ok(samples)
    }

    /// Wait only until the next frame can be prepared, while the GPU still draws the last one.
    /// # Errors
    /// Returns a GPU completion failure, or a frame that never finishes.
    pub fn wait_for_slot(&mut self) -> Result<Vec<FrameSample>, OffscreenError> {
        self.retire(FrameHost::has_free_slot)
    }

    fn retire(
        &mut self,
        enough: impl Fn(&FrameHost<G::World, G::Scene>) -> bool,
    ) -> Result<Vec<FrameSample>, OffscreenError> {
        let mut samples = Vec::new();
        let started = Instant::now();
        loop {
            while let Some(sample) = self.completed().map_err(OffscreenError::Frame)? {
                samples.push(sample);
            }
            if enough(&self.host) {
                return Ok(samples);
            }
            if started.elapsed() > FRAME_WAIT {
                return Err(OffscreenError::Frame(FrameError::InvalidState(
                    "the frame's GPU slot did not retire",
                )));
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    /// Number of ordinary GPU frames still in flight.
    pub fn pending_frames(&self) -> usize {
        self.host.pending_frames()
    }

    /// Prepared scene kind and target storage for capture diagnostics.
    pub fn scene_storage(&self) -> (thrum_render::runtime::SceneKind, u64, String) {
        let bytes = u64::from(self.output.width())
            * u64::from(self.output.height())
            * u64::from(self.output.format().block_copy_size(None).unwrap_or(0));
        (self.host.scene_kind(), bytes, self.host.storage_report())
    }

    /// Pass names compiled for an ordinary frame of the prepared scene.
    /// # Errors
    /// Returns a host graph inspection failure.
    pub fn scene_pass_names(&self) -> Result<Vec<String>, FrameError> {
        self.host
            .scene_graph()
            .map(|graph| graph.pass_names().map(str::to_owned).collect())
    }

    /// Outcomes of the optional labelled native composition diagnostic.
    #[must_use]
    pub fn native_witness_report(&self) -> Option<thrum_render::synthetic::NativeWitnessReport> {
        self.host.native_witness_report()
    }

    /// Reset submitted view correspondence before the next ordinary frame.
    pub fn invalidate_history(&mut self) {
        self.host.invalidate_history();
    }

    /// Drain one submitted image, without a GPU wait or endpoint redraw.
    /// # Errors
    /// Returns a mapping or old-session error.
    pub fn image(&mut self) -> Result<Option<SubmittedImage>, FrameError> {
        self.host.try_submitted_image()
    }

    /// Explicitly omitted readbacks; any omission invalidates continuous proof.
    pub fn omissions(&self) -> u64 {
        self.host.submitted_capture_omissions()
    }

    /// Current staging occupancy and CPU image leases for observer-cost records.
    pub fn capture_usage(&self) -> Option<(usize, usize)> {
        self.host.submitted_capture_usage()
    }

    /// Return an image only after its writer has released the CPU byte lease.
    pub fn recycle(&mut self, image: SubmittedImage) {
        self.host.recycle_submitted_image(image);
    }

    /// The final output used by the ordinary presenter, for correspondence tests.
    pub fn output(&self) -> &wgpu::Texture {
        &self.output
    }

    /// Collect optional GPU pass timings, which have their own resolve and readback.
    pub fn set_timing_requested(&mut self, requested: bool) {
        self.host.set_timing_requested(requested);
    }
}

fn settle_world_lifecycle(
    world: &dyn WorldLink,
    lifecycle: &mut WorldLifecyclePolicy,
) -> Result<(), OffscreenError> {
    wait_for_lifecycle(world, lifecycle)?;
    match world.check_health() {
        Ok(_) => {}
        Err(WorldLaneFault::Overload(refused)) => lifecycle.overloaded(refused),
        Err(error) => return Err(OffscreenError::World(error)),
    }
    while let Some(request) = lifecycle.next_request() {
        world
            .request_lifecycle(request)
            .map_err(OffscreenError::World)?;
        lifecycle.accepted(request);
        wait_for_lifecycle(world, lifecycle)?;
    }
    Ok(())
}

fn wait_for_lifecycle(
    world: &dyn WorldLink,
    lifecycle: &mut WorldLifecyclePolicy,
) -> Result<(), OffscreenError> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while lifecycle.needs_reply() {
        if let Some(reply) = world
            .poll_lifecycle_reply()
            .map_err(OffscreenError::World)?
        {
            return lifecycle
                .acknowledge(reply.request)
                .map_err(OffscreenError::LifecycleReply);
        }
        if Instant::now() >= deadline {
            return Err(OffscreenError::LifecycleTimeout);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

fn presenter_output(
    device: &thrum_render::runtime::DeviceSite,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    let _transition = device.transition("headless presenter output");
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("headless ordinary presenter output"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}
