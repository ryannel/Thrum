//! Opt-in observations of the ordinary Mac render owner's surface changes.

use super::super::render_actor::{RenderOutcome, RenderReply};
use crate::offscreen::thread_policy::WorkClock;
use objc2_quartz_core::CACurrentMediaTime;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
use thrum_render::{
    capabilities::{configure_surface_once, drawable_extent},
    runtime::{ExtentRequest, FrameExtent, NumberedFrameAdmission, SurfaceSwitchRecord},
};

/// Arm of the ordinary window resize proof.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum TransitionArm {
    /// Keep the window at its original size.
    Baseline,
    /// Keep the window at its monitor's fullscreen extent.
    Fullscreen,
    /// Launch in simple fullscreen and record the scaled drawable and layer.
    OutputScaleFullscreen,
    /// Toggle native AppKit fullscreen in both directions during play.
    OutputScaleMode,
    /// Keep the window at its initial size during the presentation comparison.
    Route,
    /// Capture a status display across a series of real window sizes.
    Status,
    /// Sweep the window and inject a display backing-scale observation.
    Sweep,
    /// Force generation preparation and configuration on every size change.
    Synchronous,
    /// Cause one real configure failure and test restoration.
    Restore,
    /// Show the descriptor discrepancy when the restoring call is omitted.
    SkipRestore,
}

impl TransitionArm {
    pub(in crate::app) fn window_step(self, frame: usize) -> Option<[u32; 2]> {
        match (self, frame) {
            (Self::Status, 24) => Some([640, 360]),
            (Self::Status, 48) => Some([320, 568]),
            (Self::Status, 72) => Some([568, 320]),
            (Self::Status, 96) => Some([1280, 720]),
            (
                Self::Status
                | Self::Baseline
                | Self::Fullscreen
                | Self::Route
                | Self::OutputScaleFullscreen
                | Self::OutputScaleMode,
                _,
            ) => None,
            (_, 24..48) => {
                let step = u32::try_from(frame - 24).expect("resize sweep step fits u32");
                Some([960 - step * 8, 540 - step * 4])
            }
            _ => None,
        }
    }

    pub(in crate::app) fn backing_scale(self, actual: f64, frame: usize) -> f64 {
        if self == Self::Sweep && frame >= 100 {
            // Inject a changed scale observation while AppKit still supplies the real grid.
            actual * 0.75
        } else {
            actual
        }
    }
}

/// Inputs for a scripted transition in the real Mac window.
pub struct WindowTransitionProof {
    /// Existing directory for window and submission records.
    pub output: PathBuf,
    /// Scripted sequence or fault control.
    pub arm: TransitionArm,
    /// Retain the ordinary submitted T2 images with their extents.
    pub tap: bool,
    /// Record the worker policy clock and slot transitions.
    pub trace_policy: bool,
    /// Close a full-screen take after this world tick has presented.
    pub finish_after_tick: Option<u64>,
    /// Optional inclusive world-tick cue and its preallocated capture limits.
    pub capture_cue: Option<([u64; 2], thrum_render::runtime::CaptureLimits)>,
    /// Record governor samples and optionally inject a platform thermal excursion.
    pub governor: Option<GovernorProof>,
    /// Authored scale replay for a comparison, indexed by the published world tick.
    pub scale_replay: Option<ScaleReplay>,
    /// Substitute this value for the registry default in the fullscreen output policy.
    pub fullscreen_output_scale: Option<thrum_render::synthetic::RenderScale>,
    /// Stage this chart cadence for the presented proof arm.
    pub chart_cadence: Option<u32>,
}

/// Scale trace used in place of the live governor for a paired comparison.
#[derive(Clone, Copy)]
pub struct ScaleReplay {
    /// First tick of the authored route in the published world.
    pub origin: u64,
    /// Drawn scale at a tick relative to the route's origin.
    pub scale_at: fn(u64) -> thrum_render::synthetic::RenderScale,
}

/// Governor observations on the same real surface and display link as the transition proof.
#[derive(Clone, Copy)]
pub enum GovernorProof {
    /// Record the actual platform thermal state.
    Observed,
    /// Keep cadence and timing counters without serializing detailed completions.
    CadenceOnly,
    /// Supply serious pressure for this half-open range of display-link ticks.
    Thermal {
        /// First display-link tick with forced pressure.
        from: u64,
        /// First display-link tick with forced nominal state.
        until: u64,
    },
}

impl GovernorProof {
    /// Apply a proof's scoped thermal pressure to the platform record for this opportunity.
    #[must_use]
    pub fn display_record(
        self,
        mut display: thrum_render::governor::DisplayRecord,
        tick: u64,
    ) -> thrum_render::governor::DisplayRecord {
        use thrum_render::governor::ThermalState;
        if let Self::Thermal { from, until } = self {
            display.thermal = if (from..until).contains(&tick) {
                ThermalState::Serious
            } else {
                ThermalState::Nominal
            };
        }
        display
    }
}

pub(in crate::app) struct TransitionTicks(BufWriter<File>);

impl TransitionTicks {
    pub(in crate::app) fn start(options: &WindowTransitionProof) -> Result<Self, String> {
        let file = File::create(options.output.join("display.jsonl"))
            .map_err(|error| error.to_string())?;
        Ok(Self(BufWriter::new(file)))
    }

    pub(in crate::app) fn record(
        &mut self,
        sequence: u64,
        callback: u64,
        media: f64,
        target: f64,
        interval: crate::app::refresh_account::CallbackInterval,
        render_busy: bool,
    ) -> io::Result<()> {
        writeln!(
            self.0,
            "{}",
            json!({
                "sequence": sequence, "callback": callback, "media": media, "target": target,
                "dispatched": CACurrentMediaTime(), "render_busy": render_busy,
                "interval_start": interval.start, "first_interval_end": interval.first_end,
            })
        )?;
        self.0.flush()
    }
}

type Slots = [Option<thrum_render::runtime::FrameSlotObservation>; crate::frame::SAMPLE_SLOTS];

#[derive(Default)]
struct AdmissionTrace {
    target: f64,
    admission_target: f64,
    dispatched_at: Option<f64>,
    actor_arrived: f64,
    policy: Option<crate::offscreen::thread_policy::WorkCost>,
    extent_policy: Option<(bool, bool, bool)>,
    slots: Slots,
    wait_start: f64,
    wait_end: f64,
    pacing: f64,
    slot_admission_checked: Option<f64>,
    capacity: Option<NumberedFrameAdmission>,
    admitted: Option<f64>,
    present: Option<(f64, u64)>,
    submission: Option<u64>,
    submitted_slot: Option<usize>,
}

fn slots_record(slots: Slots) -> Value {
    json!(slots.map(|slot| slot.map(|slot| (slot.submission, slot.completion_observed))))
}

// Correlate the two monotonic clocks once. Keep the tightest bracket so a
// preemption between clock reads cannot move a retirement past admission.
struct MediaClock {
    instant: Instant,
    media: f64,
    uncertainty: f64,
}

impl MediaClock {
    fn observe() -> Self {
        let sample = || {
            let before = CACurrentMediaTime();
            let instant = Instant::now();
            let after = CACurrentMediaTime();
            Self {
                instant,
                media: f64::midpoint(before, after),
                uncertainty: (after - before) * 0.5,
            }
        };
        let mut best = sample();
        for _ in 0..4 {
            let next = sample();
            if next.uncertainty < best.uncertainty {
                best = next;
            }
        }
        best
    }

    fn media_at(&self, instant: Instant) -> f64 {
        if instant >= self.instant {
            self.media + (instant - self.instant).as_secs_f64()
        } else {
            self.media - (self.instant - instant).as_secs_f64()
        }
    }
}

struct PresentedClockBrackets {
    output: PathBuf,
    bounds: Vec<(f64, f64)>,
}

impl PresentedClockBrackets {
    fn observe(&mut self, sequence: u64) {
        // Keep the markers apart in the trace and finish calibration during
        // warm-up, without doing per-frame I/O on the measured route.
        const MARKER_SEQUENCES: [u64; 4] = [1, 16, 64, 128];
        let stage = self.bounds.len();
        if MARKER_SEQUENCES
            .get(stage)
            .is_some_and(|&target| sequence >= target)
        {
            let before = CACurrentMediaTime();
            super::super::qualification_signpost::mark(
                u32::try_from(stage).expect("four signpost stages"),
            );
            self.bounds.push((before, CACurrentMediaTime()));
        }
    }

    fn write(&self) -> io::Result<()> {
        let mut out = BufWriter::new(File::create(&self.output)?);
        writeln!(out, "stage\tmedia_before\tmedia_after")?;
        for (stage, (before, after)) in self.bounds.iter().enumerate() {
            writeln!(out, "{stage}\t{before:.9}\t{after:.9}")?;
        }
        out.flush()
    }
}

pub(in crate::app) struct TransitionProof {
    output: BufWriter<File>,
    configure_log: BufWriter<File>,
    final_samples: Option<PathBuf>,
    configure_error: Option<io::Error>,
    sequence: Option<u64>,
    work: Vec<(&'static str, f64, f64)>,
    stage: (&'static str, f64),
    present_media: Option<f64>,
    pub(in crate::app) trace_policy: bool,
    admission: Option<AdmissionTrace>,
    media_clock: Option<MediaClock>,
    presented_clock: Option<PresentedClockBrackets>,
    arm: TransitionArm,
    faulted: bool,
    governor: Option<GovernorProof>,
    drawable: Option<([u32; 2], [u32; 2])>,
    frame_extent: Option<FrameExtent>,
    switch: Option<Value>,
    build: Option<Value>,
    identity: Option<PathBuf>,
    #[cfg(feature = "creation-counters")]
    pub(in crate::app) creation_record: Option<PathBuf>,
    pub(in crate::app) scale_replay: Option<ScaleReplay>,
    pub(in crate::app) chart_cadence: Option<u32>,
}

impl TransitionProof {
    pub(in crate::app) fn start(options: &WindowTransitionProof) -> Result<Self, String> {
        let file =
            File::create(options.output.join("frames.jsonl")).map_err(|error| error.to_string())?;
        let configure = File::create(options.output.join("configure.jsonl"))
            .map_err(|error| error.to_string())?;
        let closing_route = matches!(
            options.arm,
            TransitionArm::Fullscreen
                | TransitionArm::Route
                | TransitionArm::OutputScaleFullscreen
                | TransitionArm::OutputScaleMode
        );
        let bracket_presented_clock = !options.tap
            && matches!(
                options.arm,
                TransitionArm::Route | TransitionArm::Fullscreen
            )
            && (matches!(options.governor, Some(GovernorProof::CadenceOnly))
                || options.trace_policy
                    && matches!(options.governor, Some(GovernorProof::Observed)));
        Ok(Self {
            identity: closing_route.then(|| options.output.join("prepared.json")),
            #[cfg(feature = "creation-counters")]
            creation_record: closing_route.then(|| options.output.join("creations.txt")),
            scale_replay: options.scale_replay,
            chart_cadence: options.chart_cadence,
            output: BufWriter::new(file),
            configure_log: BufWriter::new(configure),
            final_samples: (options.trace_policy
                || options
                    .governor
                    .is_some_and(|proof| !matches!(proof, GovernorProof::CadenceOnly)))
            .then(|| options.output.join("final-samples.json")),
            configure_error: None,
            sequence: None,
            work: Vec::new(),
            stage: ("idle", 0.0),
            present_media: None,
            trace_policy: options.trace_policy,
            admission: None,
            media_clock: options.trace_policy.then(MediaClock::observe),
            presented_clock: bracket_presented_clock.then(|| PresentedClockBrackets {
                output: options.output.join("signposts.tsv"),
                bounds: Vec::with_capacity(4),
            }),
            arm: options.arm,
            faulted: false,
            governor: options.governor,
            drawable: None,
            frame_extent: None,
            switch: None,
            build: None,
        })
    }

    pub(in crate::app) fn finish(
        &self,
        samples: &[thrum_render::runtime::FrameSample],
        last_submission: Option<u64>,
    ) -> Result<(), String> {
        if let Some(clock) = &self.presented_clock {
            clock.write().map_err(|error| error.to_string())?;
        }
        if let Some(path) = &self.final_samples {
            let records = samples.iter().map(sample_record).collect::<Vec<_>>();
            let receipt = json!({"last_submission": last_submission, "samples": records});
            std::fs::write(path, receipt.to_string()).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(in crate::app) fn begin_frame(
        &mut self,
        sequence: u64,
        target: f64,
        admission_target: f64,
        dispatched_at: Option<f64>,
        actor_arrived: f64,
    ) {
        self.sequence = Some(sequence);
        self.stage = ("frame policy and extent coordination", CACurrentMediaTime());
        if self.trace_policy {
            self.admission = Some(AdmissionTrace {
                target,
                admission_target,
                dispatched_at,
                actor_arrived,
                ..AdmissionTrace::default()
            });
        }
    }

    pub(in crate::app) fn begin_slot_admission(&mut self, slots: Slots, clock: Option<WorkClock>) {
        if let Some(trace) = &mut self.admission {
            trace.policy = clock.and_then(|clock| clock.finish().ok());
            trace.slots = slots;
            trace.wait_start = CACurrentMediaTime();
        }
    }

    pub(in crate::app) fn extent_policy(&mut self, current: bool, reused: bool, discarded: bool) {
        if let Some(trace) = &mut self.admission {
            trace.extent_policy = Some((current && !reused, reused, discarded));
        }
    }

    pub(in crate::app) fn end_slot_wait(&mut self) {
        if let Some(trace) = &mut self.admission {
            trace.wait_end = CACurrentMediaTime();
        }
    }

    pub(in crate::app) fn observed_target(&mut self, pacing: f64) {
        if let Some(trace) = &mut self.admission {
            trace.pacing = pacing;
        }
    }

    pub(in crate::app) fn slot_admission(
        &mut self,
        media_time: f64,
        capacity: Option<NumberedFrameAdmission>,
        accepted: bool,
    ) {
        if let Some(trace) = &mut self.admission {
            trace.slot_admission_checked = Some(media_time);
            trace.capacity = capacity;
            trace.admitted = accepted.then_some(media_time);
        }
    }

    pub(in crate::app) fn submitted(&mut self, submission: u64, slots: Slots) {
        if let Some(trace) = &mut self.admission {
            trace.submission = Some(submission);
            trace.submitted_slot = slots
                .iter()
                .position(|slot| slot.is_some_and(|slot| slot.submission == submission));
        }
    }

    pub(in crate::app) fn stage(&mut self, next: &'static str) {
        let now = CACurrentMediaTime();
        self.work.push((self.stage.0, self.stage.1, now));
        self.stage = (next, now);
    }

    pub(in crate::app) fn presented(&mut self, extent: Option<&FrameExtent>, call: (f64, u64)) {
        if let Some(trace) = &mut self.admission {
            trace.present = Some(call);
        }
        self.present_media = Some(CACurrentMediaTime());
        self.frame_extent = extent.copied();
    }

    pub(in crate::app) fn configure(
        proof: Option<&mut Self>,
        path: &'static str,
        surface: &wgpu::Surface<'_>,
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
    ) -> Result<(), wgpu::Error> {
        let Some(proof) = proof else {
            return configure_surface_once(surface, device, config);
        };
        let started = CACurrentMediaTime();
        let result = configure_surface_once(surface, device, config);
        let ended = CACurrentMediaTime();
        let write = writeln!(
            proof.configure_log,
            "{}",
            json!({
                "sequence": proof.sequence, "path": path, "extent": [config.width, config.height],
                "started": started, "ended": ended, "wall_ms": (ended - started) * 1000.0,
                "succeeded": result.is_ok(),
            })
        )
        .and_then(|()| proof.configure_log.flush());
        if let Err(error) = write {
            proof.configure_error = Some(error);
        }
        result
    }

    pub(in crate::app) fn synchronous(&self) -> bool {
        self.arm == TransitionArm::Synchronous
    }

    pub(in crate::app) fn skip_restore(&self) -> bool {
        self.arm == TransitionArm::SkipRestore
    }

    pub(in crate::app) fn fault_configure(&mut self, call: u32) -> bool {
        if call == 1
            && !self.faulted
            && matches!(
                self.arm,
                TransitionArm::Restore | TransitionArm::SkipRestore
            )
        {
            self.faulted = true;
            return true;
        }
        false
    }

    pub(in crate::app) fn build(&mut self, request: ExtentRequest) {
        self.build = Some(json!({
            "media": CACurrentMediaTime(),
            "backing": request.extent,
            "output_scale": request.output_scale.percent(),
            "extent": request.output_extent(),
        }));
    }

    pub(in crate::app) fn switch(
        &mut self,
        request: ExtentRequest,
        record: &SurfaceSwitchRecord,
        media_started: f64,
    ) {
        self.switch = Some(json!({
            "extent": request.output_extent(),
            "backing": request.extent,
            "output_scale": request.output_scale.percent(),
            "scale": f64::from_bits(request.backing_scale),
            "deferrals": record.deferrals,
            "configure_calls": record.configure_calls,
            "taken": record.generations_taken,
            "restores": if self.skip_restore() { 0 } else { record.restore_calls },
            "restored": if self.skip_restore() { None } else { record.restored },
            "restore_skipped": self.skip_restore(),
            "configure_error": record.configure_error,
            "restore_error": record.restore_error,
            "configure_started": media_started,
            "configure_ended": CACurrentMediaTime(),
            "configure_ms": record.configure_wall.as_secs_f64() * 1000.0,
            "restore_ms": record.restore_wall.as_secs_f64() * 1000.0,
        }));
    }

    pub(in crate::app) fn drawable(
        &mut self,
        texture: &wgpu::Texture,
    ) -> Result<bool, &'static str> {
        let size = [texture.width(), texture.height()];
        let metal = drawable_extent(texture).ok_or("acquired drawable has no Metal texture")?;
        self.drawable = Some((size, metal));
        Ok(self.skip_restore() && size != metal)
    }

    pub(in crate::app) fn display_record(
        &self,
        display: thrum_render::governor::DisplayRecord,
        tick: u64,
    ) -> thrum_render::governor::DisplayRecord {
        self.governor
            .map_or(display, |proof| proof.display_record(display, tick))
    }

    pub(in crate::app) fn frame<
        R,
        W: thrum_render::runtime::FrameWorld,
        V: thrum_render::runtime::SceneSource<W::Page>,
    >(
        &mut self,
        reply: &RenderReply<R>,
        request: ExtentRequest,
        display: thrum_render::governor::DisplayRecord,
        host: &mut thrum_render::runtime::FrameHost<W, V>,
    ) -> io::Result<()> {
        if let Some(error) = self.configure_error.take() {
            return Err(error);
        }
        if let Some(path) = self.identity.take() {
            let caps = host.device_capabilities();
            let graph = host.scene_graph().map_err(io::Error::other)?;
            std::fs::write(path, json!({
                "adapter": caps.adapter().name,
                "recipe": format!("{:?}", caps.recipe()),
                "registry_digest": caps.registry_digest(),
                "reconstruction": format!("{:?}", host.reconstruction()),
                "culling": format!("{:?}", host.camera_culling()),
                "numbered_frame_timing": host.numbered_frame_admission().is_some(),
                "registry_default_reconstructor": format!("{:?}", caps.reconstructor()),
                "storage": host.storage_report(),
                "graph_attachment_load_store_bytes": graph.declared_attachment_bytes().collect::<Vec<_>>(),
                "graph": format!("{graph:?}"),
            }).to_string())?;
        }
        self.stage("idle");
        self.sequence = None;
        let presented =
            matches!(&reply.outcome, RenderOutcome::Frame(Ok(report)) if report.surface_presented);
        if presented && let Some(clock) = &mut self.presented_clock {
            clock.observe(reply.sequence);
        }
        let governor = self.governor.map(|proof| {
            let samples = if matches!(proof, GovernorProof::CadenceOnly) {
                Vec::new()
            } else {
                reply.samples.iter().flatten().map(sample_record).collect::<Vec<_>>()
            };
            let timing = host.timing_stats();
            #[cfg(feature = "creation-counters")]
            let pipelines = {
                let report = host.creation_report();
                Some((
                    report
                        .pipelines
                        .iter()
                        .map(|row| row.render + row.compute + row.mesh)
                        .sum::<u64>(),
                    report.violations,
                ))
            };
            #[cfg(not(feature = "creation-counters"))]
            let pipelines: Option<(u64, u64)> = None;
            json!({
                "state": host.governor_frame().as_ref().map(governor_record),
                "platform_thermal": format!("{:?}", display.thermal),
                "missed_present_proxy": host.governor_missed_ticks(),
                "samples": samples,
                "shell_timing_requested": host.timing_requested(),
                "effective_scene_timing": host.timing_requested() || host.governor_frame().is_some(),
                "timing_batches": timing.published,
                "timing_batch_refusals": timing.total_refused(),
                "pending_frames": host.pending_frames(),
                "pipelines": pipelines,
            })
        });
        let admission = self.admission.take().zip(self.media_clock.as_ref()).map(
            |(trace, clock)| {
                let polls = host
                    .slot_polls()
                    .map(|poll| {
                        json!({
                            "start": clock.media_at(poll.start),
                            "end": clock.media_at(poll.end),
                            "before": slots_record(poll.before),
                            "after": slots_record(poll.after),
                        })
                    })
                    .collect::<Vec<_>>();
                let report_observed = CACurrentMediaTime();
                json!({
                    "target": trace.target,
                    "admission_target": trace.admission_target,
                    "dispatched_at": trace.dispatched_at,
                    "actor_arrived": trace.actor_arrived,
                    "dispatch_lead_seconds": trace.dispatched_at.map(|time| trace.admission_target - time),
                    "poll_clock_uncertainty_seconds": clock.uncertainty,
                    "retired_target": reply.platform.retire_target,
                    "policy_cpu_ns": trace.policy.as_ref().map(|cost| cost.cpu.as_nanos()),
                    "policy_wall_ns": trace.policy.as_ref().map(|cost| cost.wall.as_nanos()),
                    "extent_policy": trace.extent_policy.map(|(rebuilt, reused, discarded)| json!({
                        "rebuilt": rebuilt, "reused": reused, "discarded": discarded,
                    })),
                    "slots": slots_record(trace.slots),
                    "wait_start": trace.wait_start,
                    "wait_end": trace.wait_end,
                    "pacing_seconds": trace.pacing,
                    "polls": polls,
                    "slot_admission_checked": trace.slot_admission_checked,
                    "capacity": trace.capacity.map(|capacity| json!({
                        "pending_reports": capacity.pending_reports,
                        "busy_render_slots": capacity.rendering,
                        "render_slot_available": capacity.render_slot_available,
                        "report_capacity_available": capacity.report_capacity_available(),
                    })),
                    "admitted": trace.admitted,
                    "drawable_acquire_attempted": reply.acquire_wall.is_some(),
                    "submission": trace.submission,
                    "submitted_slot": trace.submitted_slot,
                    "present_call": trace.present,
                    "delivered_reports": reply.samples.iter().flatten().map(|sample| json!({
                        "submission": sample.submission_order,
                        "platform_target_ns": sample.platform_target.map(|target| target.as_nanos()),
                        "observed_media_seconds": report_observed,
                        "timing_fault": sample.timing_fault,
                        "gpu_timing": sample.gpu_pass_ns.is_some(),
                    })).collect::<Vec<_>>(),
                })
            },
        );
        let output = reply.platform.presented.map(|record| record.output);
        writeln!(
            self.output,
            "{}",
            json!({
                "sequence": reply.sequence,
                "device_generation": reply.device_generation,
                "window": request.extent,
                "requested_output": {
                    "extent": request.output_extent(),
                    "scale": request.output_scale.percent(),
                    "forced": request.output_scale_forced,
                },
                "backing_extent": output.map(|output| output.backing_extent),
                "output_extent": output.map(|output| output.output_extent),
                "output_scale": output.map(|output| output.output_scale.percent()),
                "output_scale_forced": output.map(|output| output.output_scale_forced),
                "scale": f64::from_bits(request.backing_scale),
                "surface": reply.surface_extent,
                "presented": presented,
                "present_media": self.present_media.take(),
                "status": format!("{:?}", reply.platform.surface_status),
                "transition_error": reply.platform.transition_error,
                "submission": host.last_submission(),
                "world_tick": host.world().source().tick,
                "governor": governor,
                "wall_ms": reply.platform.worker_wall.as_secs_f64() * 1000.0,
                "work": std::mem::take(&mut self.work),
                "admission": admission,
                "drawable": self.drawable.take(),
                "frame_extent": self.frame_extent.take().map(|frame| json!({
                    "submission": frame.submission,
                    "source": frame.source,
                    "destination": frame.destination,
                    "viewport": frame.viewport,
                    "reconstruction": frame.reconstruction,
                    "revision": frame.revision,
                    "attachment_extents": frame.attachments,
                })),
                "switch": self.switch.take(),
                "build": self.build.take(),
            })
        )?;
        self.output.flush()
    }
}

fn sample_record(sample: &thrum_render::runtime::FrameSample) -> Value {
    json!({
        "submission": sample.submission_order,
        "platform_target_ns": sample.platform_target.map(|target| target.as_nanos()),
        "tick": sample.tick, "alpha": sample.presentation_alpha,
        "observation_ns": sample.observation.as_nanos(),
        "render_extent": sample.render_extent,
        "gpu_ns": sample.gpu_pass_ns.as_ref().map(|gpu| gpu.sum() + sample.gpu_present_ns.unwrap_or_default()),
        "gpu_pass_ns": sample.gpu_pass_ns.as_ref().map(thrum_render::timing::SceneGpuTimings::values),
        "gpu_pass_order": sample.gpu_pass_ns.as_ref().map(|timing|
            timing.passes().iter().map(|pass| pass.name.as_ref()).collect::<Vec<_>>()),
        "gpu_present_ns": sample.gpu_present_ns,
        "gpu_not_run": sample.gpu_pass_ns.as_ref().map(thrum_render::timing::SceneGpuTimings::not_run_passes)
            .map(|names| names.iter().map(AsRef::as_ref).collect::<Vec<&str>>()),
        "timing_requested": sample.timing_requested, "timing_fault": sample.timing_fault,
        "presented": sample.surface_presented, "upload_bytes": sample.uploaded_bytes,
        "culling_counts": sample.camera_culling.map(|counts| [counts.active, counts.drawn, counts.prepass]),
        "native_segment": sample.native_segment.as_ref().map(|segment| json!({
            "pass": segment.pass_name(),
            "generation": segment.generation,
            "submission": segment.submission,
            "outcome": format!("{:?}", segment.outcome()),
        })),
        "command_recording": sample.command_recording.as_deref().map(recording_record),
        "gpu_span_ns": sample.gpu_pass_ns.as_ref().and_then(thrum_render::timing::SceneGpuTimings::timed_pass_span_nanoseconds),
        "tick_cpu_ns": sample.tick_cpu.as_nanos(),
        "extract_cpu_ns": sample.extract_cpu.as_nanos(),
        "upload_cpu_ns": sample.upload_cpu.as_nanos(),
        "encode_cpu_ns": sample.encode_cpu.as_nanos(),
        "wall_ns": sample.wall.as_nanos(),
        "render_cpu_ns": sample.render_cpu.as_nanos(),
        "culling": format!("{:?}", sample.culling_mode),
        "debug_load_ns": sample.gpu_pass_ns.as_ref().and_then(|gpu| gpu.passes().iter().find(|pass| pass.name.ends_with("debug load")).map(|pass| pass.nanoseconds)),
        "quality": sample.governor.as_ref().map(governor_record),
    })
}

fn recording_record(record: &thrum_render::runtime::CommandRecording) -> Value {
    let span = |s: thrum_render::runtime::RecordingSpan| json!([s.wall_ns, s.thread_ns]);
    json!({
        "prepare": span(record.prepare),
        "scene": span(record.scene),
        "output": span(record.output),
        "finish": span(record.finish),
        "submit": span(record.submit),
        "direct_commands": record.direct_commands,
        "prepared_draws": record.prepared_draws,
        "command_buffers": record.command_buffers,
        "native": record.native.as_ref().map(|native| json!({
            "preceding_finish": span(native.preceding_finish),
            "record": span(native.record),
            "finish": span(native.finish),
            "join": span(native.join),
            "helper": native.helper,
        })),
    })
}

fn governor_record(frame: &thrum_render::runtime::GovernorFrame) -> Value {
    json!({
        "scale": frame.state.scale.percent(),
        "tier": frame.state.tier,
        "reason": format!("{:?}", frame.state.reason),
        "source": frame.source.map(|source| format!("{source:?}")),
        "budget_ns": frame.budget.as_nanos(),
        "display_interval_ns": frame.display.interval.as_nanos(),
        "thermal": format!("{:?}", frame.display.thermal),
        "held": frame.mark.held(),
        "aerial_age": frame.aerial_age,
        "chart_update": frame.chart_update,
        "chart_position": frame.chart_position,
        "chart_change": frame.chart_change,
        "knobs": frame.knobs.iter().map(|knob| (&knob.name, knob.value)).collect::<std::collections::BTreeMap<_, _>>(),
    })
}
