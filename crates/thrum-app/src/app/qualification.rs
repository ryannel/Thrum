//! Opt-in Mac qualification observer; ordinary presentation remains the only producer.

mod transition;
pub use transition::{GovernorProof, ScaleReplay, TransitionArm, WindowTransitionProof};
pub(super) use transition::{TransitionProof, TransitionTicks};

use crate::{
    Game,
    offscreen::writer::{ImageWriter, SpoolEncoding},
};
use objc2_quartz_core::CACurrentMediaTime;
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, BufWriter, Write},
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use thrum_controls::{Controls, Value, macos::MacPanel};
use thrum_render::runtime::{
    AdvancedFrame, CaptureLimits, FrameError, FrameExtent, FrameHost, FrameSample, FrameWorld,
    SceneSource, SubmittedImage,
};
use thrum_render::synthetic::CaptureSource;

const RECORDS: usize = 4096;

/// One identified submission from the ordinary Mac window.
pub(super) struct ExtentCapture {
    fixed_clock: Option<(Duration, Duration)>,
    output: PathBuf,
    frames: VecDeque<(FrameExtent, [u32; 2])>,
    status: bool,
    resize: Option<[u32; 2]>,
    resize_requested: bool,
    scripted: bool,
    first_resized: Option<u64>,
}

/// Requested AppKit bounds for a one-submission extent proof.
#[derive(Clone, Copy)]
pub enum ExtentWindow {
    /// Content size in logical points.
    Points([u32; 2]),
    /// Fullscreen on the window's monitor.
    Fullscreen,
}

/// Inputs for one window extent capture.
pub struct WindowExtentCapture {
    /// Window size to prepare.
    pub window: ExtentWindow,
    /// Existing output directory for the image and its extent witnesses.
    pub output: PathBuf,
    /// Wait until the extent capture can see a resident interface publication.
    pub status: bool,
    /// Optional second window size, requested after the first image reaches the capture.
    pub resize: Option<[u32; 2]>,
    /// Keep the window running and capture one submission for each `capture.request` file.
    /// The file names the output pair. A caller supplies `<name>.world-<tick>.json`
    /// for the observed world before that tick's image is retained. No resize is requested.
    pub scripted: bool,
}

impl WindowExtentCapture {
    pub(super) fn attributes(&self) -> winit::window::WindowAttributes {
        let attributes = winit::window::Window::default_attributes();
        match self.window {
            ExtentWindow::Points([width, height]) => {
                attributes.with_inner_size(winit::dpi::LogicalSize::new(width, height))
            }
            ExtentWindow::Fullscreen => attributes,
        }
    }

    pub(super) fn prepare_window(&self, window: &winit::window::Window) -> Result<(), String> {
        use winit::platform::macos::WindowExtMacOS;
        match self.window {
            ExtentWindow::Points([width, height]) => {
                // An oversized qualification window can extend past the monitor.
                // AppKit otherwise clamps its height to the visible frame.
                let points = winit::dpi::LogicalSize::new(width, height);
                window.set_min_inner_size(Some(points));
                let _ = window.request_inner_size(points);
            }
            ExtentWindow::Fullscreen => {
                // Establish the fullscreen backing before preparing the surface and host.
                window.set_borderless_game(true);
                if !window.set_simple_fullscreen(true) {
                    return Err("could not enter fullscreen for the extent proof".to_owned());
                }
            }
        }
        Ok(())
    }

    pub(super) fn record_window(&self, window: &winit::window::Window) -> Result<(), String> {
        use winit::platform::macos::WindowExtMacOS;
        let backing = window.inner_size();
        let scale = window.scale_factor();
        let logical = backing.to_logical::<f64>(scale);
        let monitor = window.current_monitor().map(|monitor| {
            let size = monitor.size();
            [size.width, size.height]
        });
        #[cfg(feature = "interface")]
        let insets = super::display::safe_area(window);
        #[cfg(not(feature = "interface"))]
        let insets = [0.0; 4];
        let record = serde_json::json!({
            "backing": [backing.width, backing.height],
            "points": [logical.width, logical.height],
            "scale": scale,
            "insets": insets,
            "fullscreen": window.simple_fullscreen(),
            "monitor_backing": monitor,
        });
        std::fs::write(self.output.join("window.json"), record.to_string())
            .map_err(|error| error.to_string())
    }
}

impl ExtentCapture {
    pub(super) fn start<W: FrameWorld, V: SceneSource<W::Page>>(
        host: &mut FrameHost<W, V>,
        capture: WindowExtentCapture,
    ) -> Result<Self, String> {
        let fixed_clock = if capture.scripted {
            let receipt = capture.output.join("fixed-step-nanos");
            match std::fs::read_to_string(receipt) {
                Ok(step) => {
                    let step = step
                        .trim()
                        .parse::<u64>()
                        .ok()
                        .filter(|step| (1..=1_000_000_000).contains(step))
                        .ok_or("fixed-step-nanos must contain a step of 1 ns to 1 s")?;
                    Some((Duration::ZERO, Duration::from_nanos(step)))
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.to_string()),
            }
        } else {
            None
        };
        host.enable_submitted_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 2,
                cpu_buffers: 2,
                byte_allowance: 256 * 1024 * 1024,
            },
        )
        .map_err(|error| error.to_string())?;
        Ok(Self {
            output: capture.output,
            fixed_clock,
            frames: VecDeque::new(),
            status: capture.status,
            resize: capture.resize,
            resize_requested: false,
            first_resized: None,
            scripted: capture.scripted,
        })
    }

    pub(super) fn fixed_observation(&mut self) -> Option<Duration> {
        let (now, step) = self.fixed_clock.as_mut()?;
        *now = now.saturating_add(*step);
        Some(*now)
    }

    pub(super) fn frame(
        &mut self,
        frame: &FrameExtent,
        drawable: [u32; 2],
        generation: thrum_render::runtime::ExtentRequest,
    ) {
        if self.frames.len() == 64 {
            self.frames.pop_front();
        }
        if self.resize_requested
            && let Some([width, height]) = self.resize
        {
            // Identify the accepted window resize in points. The generation
            // itself supplies the output grid used for the capture.
            let [backing_width, backing_height] = generation.extent;
            let points = winit::dpi::PhysicalSize::new(backing_width, backing_height)
                .to_logical::<u32>(f64::from_bits(generation.backing_scale));
            if [points.width, points.height] == [width, height] {
                self.first_resized.get_or_insert(frame.submission);
            }
        }
        self.frames.push_back((*frame, drawable));
    }

    pub(super) fn collect<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
        recipe: &str,
        adapter: &str,
        wake: &winit::event_loop::EventLoopProxy<super::UserEvent>,
    ) -> Result<bool, FrameError> {
        while let Some(image) = host.try_submitted_image()? {
            let order = image.sample.submission_order;
            while self
                .frames
                .front()
                .is_some_and(|(frame, _)| frame.submission < order)
            {
                self.frames.pop_front();
            }
            let frame = self
                .frames
                .front()
                .filter(|(frame, _)| frame.submission == order)
                .copied();
            let paint = image.sample.interface.and_then(|interface| interface.stamp);
            let resized = self.resize_requested;
            let eligible = !resized || self.first_resized.is_some_and(|first| order >= first);
            let request = self.output.join("capture.request");
            let requested = self
                .scripted
                .then(|| std::fs::read_to_string(&request).ok())
                .flatten()
                .filter(|name| {
                    !name.is_empty()
                        && name.len() <= 80
                        && name
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                });

            let witness = requested.as_ref().is_some_and(|name| {
                self.output
                    .join(format!("{name}.world-{}.json", image.sample.tick))
                    .is_file()
            });
            if let Some((frame, drawable)) = frame
                && image.sample.surface_presented
                && eligible
                && (!self.scripted || witness)
                && (!self.status || paint.is_some())
            {
                if image.extent != frame.destination || drawable != frame.destination {
                    return Err(FrameError::InvalidState(
                        "extent capture does not match its submitted drawable",
                    ));
                }
                if resized && self.first_resized != Some(order) {
                    return Err(FrameError::InvalidState(
                        "the first resized submission was omitted",
                    ));
                }
                let record = serde_json::json!({
                    "mode": if self.fixed_clock.is_some() { "fixed" } else { "still" }, "first_resized_submission": self.first_resized, "recipe": recipe, "adapter": adapter, "submission": frame.submission,
                    "tick": image.sample.tick, "alpha": image.sample.presentation_alpha, "timing_requested": image.sample.timing_requested, "observed_seconds": image.sample.observation.as_secs_f64(),
                    "tick_cpu_ms": image.sample.tick_cpu.as_secs_f64() * 1e3,
                    "extract_cpu_ms": image.sample.extract_cpu.as_secs_f64() * 1e3,
                    "upload_cpu_ms": image.sample.upload_cpu.as_secs_f64() * 1e3,
                    "encode_cpu_ms": image.sample.encode_cpu.as_secs_f64() * 1e3,
                    "paint_scale": paint.map(|stamp| stamp.scale),
                    "capture_extent": image.extent, "render_extent": image.sample.render_extent,
                    "attachment_extents": frame.attachments, "source": frame.source,
                    "destination": frame.destination, "drawable": drawable, "viewport": frame.viewport,
                    "device_generation": image.device_generation,
                });
                let stem =
                    requested
                        .as_deref()
                        .unwrap_or(if resized { "resized" } else { "submitted" });
                std::fs::write(self.output.join(format!("{stem}.rgba")), &image.rgba)
                    .map_err(|error| FrameError::Scene(error.to_string()))?;
                if self.scripted {
                    std::fs::remove_file(&request)
                        .map_err(|error| FrameError::Scene(error.to_string()))?;
                }
                std::fs::write(self.output.join(format!("{stem}.json")), record.to_string())
                    .map_err(|error| FrameError::Scene(error.to_string()))?;
                if self.scripted {
                    host.recycle_submitted_image(image);
                    continue;
                }
                if !resized && let Some(next) = self.resize {
                    self.resize_requested = true;
                    wake.send_event(super::UserEvent::ExtentResize(next))
                        .map_err(|error| FrameError::Scene(error.to_string()))?;
                } else {
                    host.disable_submitted_capture();
                    if self.status {
                        wake.send_event(super::UserEvent::ExtentCaptured)
                            .map_err(|error| FrameError::Scene(error.to_string()))?;
                    }
                    return Ok(true);
                }
            }
            host.recycle_submitted_image(image);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests;

/// An opt-in observation of the ordinary window and render owner.
pub struct WindowQualification {
    /// Directory for the control, window and submitted-frame records.
    pub output: PathBuf,
    /// The game-declared numeric control to drive through the panel.
    pub control: &'static str,
    /// Name of the display-unit column in the qualification records.
    pub control_column: &'static str,
    /// Signpost boundaries in elapsed seconds; the last ends the run.
    pub boundaries: [f64; 4],
    /// Measure refreshes for this duration starting at the second signpost.
    /// The outer signposts calibrate the witness and leave room for bracketing submissions.
    pub refresh_measurement: Option<Duration>,
    /// Control value in display units at the given elapsed seconds.
    /// With no sample function, observe the control without driving the panel.
    pub sample: Option<fn(f64) -> f64>,
    /// Translate an accepted model value to the sweep's display units.
    pub accepted: fn(f32) -> f64,
    /// Record submitted images alongside submission records.
    pub capture: bool,
    /// Request per-pass GPU timestamps in addition to the window's normal timing policy.
    pub gpu_timestamps: bool,
    /// Exercise replacement with a readback pending.
    pub replace_surface: bool,
}

pub(super) struct Pan {
    pub(super) options: WindowQualification,
    start: Option<Instant>,
    rows: Vec<(u128, f64, f64, f64)>,
    requests: Vec<(u64, f64, f64, f64)>,
    signposts: Vec<(u32, f64, f64)>,
}
impl Pan {
    pub(super) fn new(options: WindowQualification) -> Self {
        Self {
            options,
            start: None,
            rows: Vec::with_capacity(RECORDS),
            requests: Vec::with_capacity(RECORDS),
            signposts: Vec::with_capacity(4),
        }
    }

    pub(super) fn measured_interval(&self) -> Option<(f64, f64)> {
        let length = self.options.refresh_measurement?.as_secs_f64();
        self.signposts
            .get(1)
            .map(|&(_, before, after)| (f64::midpoint(before, after), length))
    }

    pub(super) fn step(
        &mut self,
        panel: &mut MacPanel,
        controls: &mut Controls,
    ) -> Result<bool, String> {
        let now = Instant::now();
        let start = *self.start.get_or_insert(now);
        let elapsed = now.duration_since(start).as_secs_f64();
        let boundaries = self.options.boundaries;
        while self.signposts.len() < boundaries.len() && elapsed >= boundaries[self.signposts.len()]
        {
            let stage = u32::try_from(self.signposts.len()).expect("four signpost stages");
            let before = CACurrentMediaTime();
            #[cfg(native_qualification_signpost)]
            super::qualification_signpost::mark(stage);
            self.signposts.push((stage, before, CACurrentMediaTime()));
        }
        let id = controls
            .lookup(self.options.control)
            .map_err(|e| e.to_string())?;
        let requested = if let Some(sample) = self.options.sample {
            let requested = sample(elapsed);
            if !panel.simulate(id, requested) {
                return Err("qualification slider action unavailable".to_owned());
            }
            panel.apply_edits(controls);
            if !panel.take_refused().is_empty() {
                return Err("AppKit qualification action refused".to_owned());
            }
            Some(requested)
        } else {
            None
        };
        let Value::Number(accepted) = controls.value(id) else {
            return Err("qualification control is not numeric".to_owned());
        };
        let accepted = (self.options.accepted)(*accepted);
        if self.rows.len() == RECORDS {
            return Err("pan marker capacity exhausted".to_owned());
        }
        self.rows.push((
            unix_ns()?,
            CACurrentMediaTime(),
            requested.unwrap_or(accepted),
            accepted,
        ));
        let witness_tail = if self.options.refresh_measurement.is_some() {
            0.25
        } else {
            0.0
        };
        Ok(elapsed >= boundaries[3] + witness_tail)
    }
    pub(super) fn request(
        &mut self,
        sequence: u64,
        target: f64,
        controls: &Controls,
    ) -> Result<(), String> {
        let id = controls
            .lookup(self.options.control)
            .map_err(|e| e.to_string())?;
        let Value::Number(accepted) = controls.value(id) else {
            return Err("qualification control is not numeric".to_owned());
        };
        if self.requests.len() == RECORDS {
            return Err("request marker capacity exhausted".to_owned());
        }
        self.requests.push((
            sequence,
            CACurrentMediaTime(),
            target,
            (self.options.accepted)(*accepted),
        ));
        Ok(())
    }
    pub(super) fn finish(&self) -> Result<(), String> {
        let mut markers = BufWriter::new(
            File::create(self.options.output.join("signposts.tsv")).map_err(|e| e.to_string())?,
        );
        writeln!(markers, "stage\tmedia_before\tmedia_after").map_err(|e| e.to_string())?;
        for (stage, before, after) in &self.signposts {
            writeln!(markers, "{stage}\t{before:.9}\t{after:.9}").map_err(|e| e.to_string())?;
        }
        markers.flush().map_err(|e| e.to_string())?;
        let mut file = BufWriter::new(
            File::create(self.options.output.join("controls.tsv")).map_err(|e| e.to_string())?,
        );
        writeln!(
            file,
            "unix_ns\tmedia_seconds\trequested_{0}\taccepted_{0}",
            self.options.control_column,
        )
        .map_err(|e| e.to_string())?;
        for (unix, media, requested, accepted) in &self.rows {
            writeln!(file, "{unix}\t{media:.9}\t{requested:.9}\t{accepted:.9}")
                .map_err(|e| e.to_string())?;
        }
        file.flush().map_err(|e| e.to_string())?;
        let mut file = BufWriter::new(
            File::create(self.options.output.join("requests.tsv")).map_err(|e| e.to_string())?,
        );
        writeln!(
            file,
            "sequence\tmedia_seconds\ttarget_media_seconds\taccepted_{}",
            self.options.control_column,
        )
        .map_err(|e| e.to_string())?;
        for (seq, media, target, yaw) in &self.requests {
            writeln!(file, "{seq}\t{media:.9}\t{target:.9}\t{yaw:.9}")
                .map_err(|e| e.to_string())?;
        }
        file.flush().map_err(|e| e.to_string())
    }
}

type ImageMarker = (u64, u128, f64, u64, u64, u64, u64, f32);

struct Cue {
    ticks: [u64; 2],
    active: bool,
    // Collection attempts have no source tick until a map returns.
    pressure: Vec<(Option<u64>, usize, usize, u128)>,
}

impl Cue {
    fn write(&self, output: &std::path::Path) -> io::Result<()> {
        let mut sink = BufWriter::new(File::create(output.join("capture-pressure.tsv"))?);
        writeln!(sink, "boundary\ttick\tstaging\tcpu\torigin_ns")?;
        for &(tick, staging, cpu, time) in &self.pressure {
            if let Some(tick) = tick {
                writeln!(sink, "reserve\t{tick}\t{staging}\t{cpu}\t{time}")?;
            } else {
                writeln!(sink, "collect\t\t{staging}\t{cpu}\t{time}")?;
            }
        }
        sink.flush()
    }
}

pub(super) struct Observer {
    output: PathBuf,
    extent_markers: Option<BufWriter<File>>,
    status_markers: Option<BufWriter<File>>,
    writer: Option<ImageWriter>,
    cue: Option<Cue>,
    images: Vec<ImageMarker>,
    frames: Vec<(u64, u128, f64, u64, u64, bool, bool)>,
    refused: u64,
    origin: Instant,
    replace_surface: bool,
    replacement_pending: bool,
    session: u64,
    retired: usize,
    retirements: Vec<(u64, usize, usize, u128)>,
    stale_image: Option<SubmittedImage>,
    stale_recycle: Option<(usize, usize)>,
}
impl Observer {
    pub(super) fn start<W: FrameWorld, V: SceneSource<W::Page>>(
        host: &mut FrameHost<W, V>,
        origin: Instant,
        extent: [u32; 2],
        transition: Option<&WindowTransitionProof>,
        qualification: Option<&WindowQualification>,
    ) -> Result<Option<Self>, String> {
        let transition = transition.filter(|options| options.tap);
        let Some(output) = transition
            .map(|options| options.output.clone())
            .or_else(|| qualification.map(|options| options.output.clone()))
        else {
            return Ok(None);
        };
        let before = CACurrentMediaTime();
        let origin_elapsed = origin.elapsed().as_nanos();
        let unix = unix_ns()?;
        let after = CACurrentMediaTime();
        std::fs::write(output.join("clock-anchor.tsv"), format!("pid\torigin_elapsed_ns\tunix_ns\tmedia_before\tmedia_after\n{}\t{origin_elapsed}\t{unix}\t{before:.9}\t{after:.9}\n", std::process::id())).map_err(|e| e.to_string())?;
        let extent_markers = if transition.is_some() {
            let mut marks = BufWriter::new(
                File::create(output.join("extents.tsv")).map_err(|error| error.to_string())?,
            );
            writeln!(marks, "submission_id	width	height").map_err(|error| error.to_string())?;
            Some(marks)
        } else {
            None
        };
        let status_markers = if transition.is_some_and(|proof| proof.arm == TransitionArm::Status) {
            let file =
                File::create(output.join("status.jsonl")).map_err(|error| error.to_string())?;
            Some(BufWriter::new(file))
        } else {
            None
        };
        let capture = transition.is_some() || qualification.is_some_and(|options| options.capture);
        let writer = if capture {
            let fullscreen =
                transition.is_some_and(|options| options.arm == TransitionArm::Fullscreen);
            let max_bytes = 1024 * 1024 * 1024;
            // Reserve for six staging copies and row padding at the native backing size.
            let frame_bytes = u64::from(extent[0]) * u64::from(extent[1]) * 4;
            let fullscreen_buffers = usize::try_from(max_bytes / frame_bytes)
                .unwrap_or(0)
                .saturating_sub(7);
            // The qualification spool and its readers exchange RGBA8.
            // Request that engine stage without changing the window's display mode.
            let limits = CaptureLimits {
                staging_slots: 6,
                // The status sweep retains leases from both sides of a resize.
                cpu_buffers: if fullscreen {
                    fullscreen_buffers
                } else if status_markers.is_some() {
                    64
                } else {
                    96
                },
                byte_allowance: if status_markers.is_some() { 2 } else { 1 } * 1024 * 1024 * 1024,
            };
            host.enable_submitted_capture_from(
                1,
                transition
                    .and_then(|proof| proof.capture_cue)
                    .map_or(limits, |(_, cue_limits)| cue_limits),
                CaptureSource::Sdr,
            )
            .map_err(|e| e.to_string())?;
            let (name, encoding) = if transition.is_some() {
                ("frames.rgba", SpoolEncoding::Raw)
            } else {
                ("frames.zst", SpoolEncoding::ZstdDelta)
            };
            let file = File::create(output.join(name)).map_err(|e| e.to_string())?;
            Some(
                ImageWriter::start(
                    BufWriter::with_capacity(4 * 1024 * 1024, file),
                    96,
                    if fullscreen { 28 } else { 8 } * 1024 * 1024 * 1024,
                    encoding,
                )
                .map_err(|error| error.to_string())?,
            )
        } else {
            None
        };
        Ok(Some(Self {
            output,
            extent_markers,
            status_markers,
            writer,
            cue: transition
                .and_then(|proof| proof.capture_cue)
                .map(|(ticks, _)| Cue {
                    ticks,
                    active: false,
                    pressure: Vec::with_capacity(RECORDS),
                }),
            images: Vec::with_capacity(RECORDS),
            frames: Vec::with_capacity(RECORDS),
            refused: 0,
            origin,
            replace_surface: qualification.is_some_and(|options| options.replace_surface),
            replacement_pending: false,
            session: 1,
            retired: 0,
            retirements: Vec::with_capacity(1),
            stale_image: None,
            stale_recycle: None,
        }))
    }
    pub(super) fn gate<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        frame: &mut AdvancedFrame<'_, W, V>,
    ) {
        if let Some(cue) = &mut self.cue {
            let ticks = cue.ticks[0]..=cue.ticks[1];
            cue.active = false;
            if let Some((tick, staging, cpu)) = frame.gate_submitted_capture(ticks.clone()) {
                cue.active = ticks.contains(&tick);
                if cue.active {
                    cue.pressure
                        .push((Some(tick), staging, cpu, self.origin.elapsed().as_nanos()));
                }
            }
        }
    }
    pub(super) fn frame<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &FrameHost<W, V>,
        sequence: u64,
        surface_generation: u64,
        presented: bool,
    ) -> Result<(), String> {
        if self.frames.len() == RECORDS {
            return Err("frame marker capacity exhausted".to_owned());
        }
        self.frames.push((
            sequence,
            unix_ns()?,
            CACurrentMediaTime(),
            host.last_submission().ok_or("missing submission")?,
            surface_generation,
            presented,
            self.cue.as_ref().map_or_else(
                || host.submitted_capture_usage().is_some(),
                |cue| cue.active,
            ),
        ));
        Ok(())
    }
    pub(super) fn replace_after_present(&mut self) -> bool {
        if self.replace_surface && self.frames.len() == 360 && self.session == 1 {
            self.replacement_pending = true;
            return true;
        }
        false
    }
    pub(super) fn replace<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
    ) -> Result<(), FrameError> {
        if self.writer.is_none() {
            return Ok(());
        }
        self.retire_tap(host)?;
        self.stale_image = host.try_submitted_image()?;
        self.restart_tap(host)
    }
    /// A published device abandons old tap mailboxes without polling the old queue.
    pub(super) fn replace_device<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
    ) -> Result<(), FrameError> {
        if self.writer.is_none() {
            return Ok(());
        }
        self.retire_tap(host)?;
        self.stale_image = None;
        self.restart_tap(host)
    }
    fn retire_tap<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &FrameHost<W, V>,
    ) -> Result<(), FrameError> {
        let (pending, leases) = host
            .submitted_capture_usage()
            .ok_or(FrameError::InvalidState("missing old tap"))?;
        self.retirements.push((
            self.session,
            pending,
            leases,
            self.origin.elapsed().as_nanos(),
        ));
        self.retired = self.frames.len() - self.images.len();
        Ok(())
    }
    fn restart_tap<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
    ) -> Result<(), FrameError> {
        host.disable_submitted_capture();
        self.session += 1;
        host.enable_submitted_capture_from(
            self.session,
            CaptureLimits {
                staging_slots: 6,
                cpu_buffers: 96,
                byte_allowance: 1024 * 1024 * 1024,
            },
            CaptureSource::Sdr,
        )?;
        self.replacement_pending = false;
        Ok(())
    }
    pub(super) fn collect<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
    ) -> Result<(), FrameError> {
        if self.replacement_pending {
            return Ok(());
        }
        let Some(writer) = &self.writer else {
            return Ok(());
        };
        while let Some(image) = writer.recycled() {
            host.recycle_submitted_image(image);
        }
        loop {
            if let (Some(cue), Some((staging, cpu))) =
                (&mut self.cue, host.submitted_capture_usage())
                && staging != 0
            {
                cue.pressure
                    .push((None, staging, cpu, self.origin.elapsed().as_nanos()));
            }
            let Some(image) = host.try_submitted_image()? else {
                break;
            };
            if self.images.len() == RECORDS {
                return Err(FrameError::InvalidState("image marker capacity exhausted"));
            }
            if let Some(stale) = self.stale_image.take() {
                let before = host
                    .submitted_capture_usage()
                    .ok_or(FrameError::InvalidState("fresh tap missing"))?
                    .1;
                host.recycle_submitted_image(stale);
                let after = host
                    .submitted_capture_usage()
                    .ok_or(FrameError::InvalidState("fresh tap missing"))?
                    .1;
                self.stale_recycle = Some((before, after));
                if before == 0 || before != after {
                    return Err(FrameError::InvalidState(
                        "stale CPU image entered the replacement tap",
                    ));
                }
            }
            if let Some(marks) = &mut self.extent_markers {
                writeln!(
                    marks,
                    "{}	{}	{}",
                    image.sample.submission_order, image.extent[0], image.extent[1]
                )
                .map_err(|error| FrameError::Scene(error.to_string()))?;
            }
            if let Some(marks) = &mut self.status_markers {
                let interface = image.sample.interface;
                let record = serde_json::json!({
                    "submission": image.sample.submission_order, "tick": image.sample.tick,
                    "extent": image.extent, "surface_presented": image.sample.surface_presented,
                    "scale": interface.and_then(|stage| stage.stamp).map(|stamp| stamp.scale),
                    "extent_mismatch": interface.is_some_and(|stage| stage.extent_mismatch),
                    "stamp_mismatch": interface.is_some_and(|stage| stage.stamp_mismatch),
                    "dropped_rows": interface.map(|stage| stage.dropped_rows),
                });
                writeln!(marks, "{record}")
                    .map_err(|error| FrameError::Scene(error.to_string()))?;
            }
            self.images.push((
                image.sample.submission_order,
                image
                    .submitted_at
                    .saturating_duration_since(self.origin)
                    .as_nanos(),
                CACurrentMediaTime(),
                image.device_generation,
                image.presenter_generation,
                image.source.tick,
                image.history_epoch,
                image.sample.presentation_alpha,
            ));
            if let Some(image) = writer.submit(image) {
                self.refused += 1;
                host.recycle_submitted_image(image);
            }
        }
        Ok(())
    }
    pub(super) fn finish<G: Game>(
        &mut self,
        host: &mut FrameHost<G::World, G::Scene>,
    ) -> Result<(), String> {
        let expected = if self.cue.is_some() {
            self.frames.iter().filter(|row| row.5 && row.6).count()
        } else {
            self.frames.len() - self.retired
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.writer.is_some() && self.images.len() < expected && Instant::now() < deadline {
            host.poll_completed().map_err(|e| e.to_string())?;
            self.collect(host).map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(1));
        }
        if let Some(marks) = &mut self.status_markers {
            marks.flush().map_err(|error| error.to_string())?;
        }
        let mut file = BufWriter::new(
            File::create(self.output.join("surface.tsv")).map_err(|e| e.to_string())?,
        );
        writeln!(file,"sequence\tunix_ns\tmedia_seconds\tsubmission_id\tlease_generation\tpresented\ttap_enabled").map_err(|e| e.to_string())?;
        for (seq, unix, media, id, generation, presented, tap) in &self.frames {
            writeln!(
                file,
                "{seq}\t{unix}\t{media:.9}\t{id}\t{generation}\t{presented}\t{tap}"
            )
            .map_err(|e| e.to_string())?;
        }
        file.flush().map_err(|e| e.to_string())?;
        if let Some(cue) = &self.cue {
            cue.write(&self.output).map_err(|error| error.to_string())?;
        }
        let mut file = BufWriter::new(
            File::create(self.output.join("images.tsv")).map_err(|e| e.to_string())?,
        );
        writeln!(file,"submission_id\tsubmit_origin_ns\tobserved_media_seconds\tdevice_generation\tpresenter_generation\ttick\thistory_epoch\talpha").map_err(|e| e.to_string())?;
        for (id, unix, media, device, presenter, tick, history, alpha) in &self.images {
            writeln!(
                file,
                "{id}\t{unix}\t{media:.9}\t{device}\t{presenter}\t{tick}\t{history}\t{alpha}"
            )
            .map_err(|e| e.to_string())?;
        }
        file.flush().map_err(|e| e.to_string())?;
        let mut retirement = BufWriter::new(
            File::create(self.output.join("retirements.tsv")).map_err(|e| e.to_string())?,
        );
        writeln!(
            retirement,
            "session\tpending_staging\toutstanding_cpu\torigin_ns"
        )
        .map_err(|e| e.to_string())?;
        for (session, pending, leases, time) in &self.retirements {
            writeln!(retirement, "{session}\t{pending}\t{leases}\t{time}")
                .map_err(|e| e.to_string())?;
        }
        retirement.flush().map_err(|e| e.to_string())?;
        std::fs::write(
            self.output.join("stale-recycle.txt"),
            format!("{:?}\n", self.stale_recycle),
        )
        .map_err(|e| e.to_string())?;
        if self.replace_surface
            && (self.retirements.len() != 1
                || self.retirements[0].1 == 0
                || self.stale_recycle.is_none())
        {
            return Err("surface replacement did not retain a pending readback".to_owned());
        }
        if let Some(marks) = &mut self.extent_markers {
            marks.flush().map_err(|error| error.to_string())?;
        }
        if let Some(writer) = self.writer.take() {
            let report = writer
                .finish(Duration::from_secs(10))
                .map_err(|error| error.to_string())?;
            std::fs::write(
                self.output.join("hashes.txt"),
                report.frame_hashes.join("\n"),
            )
            .map_err(|e| e.to_string())?;
            if usize::try_from(report.frames).ok() != Some(expected)
                || self.refused != 0
                || host.submitted_capture_omissions() != 0
            {
                return Err(format!(
                    "incomplete real-window capture ({} presented, {} copied, {} written, {} writer refusals, {} tap omissions)",
                    expected,
                    self.images.len(),
                    report.frames,
                    self.refused,
                    host.submitted_capture_omissions()
                ));
            }
        }
        Ok(())
    }
}

/// Write what a qualification run saw of its window and of each picture, beside its other records.
#[expect(
    clippy::print_stderr,
    reason = "a record that could not be written is named beside the run's own result"
)]
pub(super) fn record_samples<G: super::WindowGame>(
    app: &super::App<G>,
    options: &WindowQualification,
) -> Result<(), String> {
    let output = &options.output;
    let [nominal, fair, serious, critical] = app.thermal_states;
    let window = std::fs::write(
        output.join("refresh-window.txt"),
        format!(
            "occluded_window_events={}\noccluded_surface_attempts={}\nthermal_nominal={nominal}\nthermal_fair={fair}\nthermal_serious={serious}\nthermal_critical={critical}\n",
            app.window_occlusions, app.occluded
        ),
    );
    let measured = options.refresh_measurement.is_some();
    let samples = if measured {
        write_cadence_samples(output, &app.samples)
    } else {
        std::fs::write(
            output.join("gpu-samples.txt"),
            format!("{:#?}\n", app.samples),
        )
    };
    if let Err(error) = &samples {
        eprintln!("{}: sample record: {error}", app.config.name);
    }
    window.map_err(|error| format!("refresh window: {error}"))?;
    if measured {
        samples.map_err(|error| format!("cadence samples: {error}"))?;
    }
    Ok(())
}

pub(super) fn write_cadence_samples(
    output: &std::path::Path,
    samples: &[FrameSample],
) -> io::Result<()> {
    let mut frames = BufWriter::new(File::create(output.join("cadence-frames.tsv"))?);
    let mut passes = BufWriter::new(File::create(output.join("cadence-passes.tsv"))?);
    let mut gpu = BufWriter::new(File::create(output.join("cadence-gpu.tsv"))?);
    writeln!(
        frames,
        "submission_id\ttick\tdisplay_phase\tpresented\ttiming_requested\ttiming_fault"
    )?;
    writeln!(passes, "submission_id\tpass\tnanoseconds")?;
    writeln!(gpu, "submission_id\tgpu_span_ns")?;
    for sample in samples {
        writeln!(
            frames,
            "{}\t{}\t{}\t{}\t{}\t{}",
            sample.submission_order,
            sample.tick,
            sample.display_phase,
            sample.surface_presented,
            sample.timing_requested,
            sample.timing_fault,
        )?;
        if let Some(timings) = &sample.gpu_pass_ns {
            if let Some(span_ns) = timings.timed_pass_span_nanoseconds() {
                writeln!(gpu, "{}\t{:.0}", sample.submission_order, span_ns)?;
            }
            for pass in timings.passes() {
                writeln!(
                    passes,
                    "{}\t{}\t{}",
                    sample.submission_order, pass.name, pass.nanoseconds,
                )?;
            }
        }
    }
    frames.flush()?;
    gpu.flush()?;
    passes.flush()
}

fn unix_ns() -> Result<u128, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .map_err(|e| e.to_string())
}
