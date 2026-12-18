//! Opt-in admission trace and profiler delivery record for frame-slot diagnosis.
//!
//! The host's admission trace and this shell's profiler intake record are kept
//! apart: the trace says which submissions had report storage, the intake
//! record says which samples the live profiler actually received.

use super::{InlineWorld, SceneSource, WebShell};
use thrum_render::runtime::{AdmissionEvent, FrameSample};

/// One completed sample offered to the live profiler window, before eviction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProfileIntake {
    /// Device generation the shell was on when the sample was drained.
    pub generation: u64,
    /// The sample's submission order.
    pub submission: u64,
    /// The profiler window took the sample.
    pub accepted: bool,
    /// The sample requested timestamps.
    pub timing_requested: bool,
    /// The sample's timing batch was refused.
    pub timing_fault: bool,
    /// Resolved timed passes, their sum and span in nanoseconds.
    pub timing: Option<(u32, f64, Option<f64>)>,
    /// The device generation and submission recorded in the resolved batch.
    pub timing_frame: Option<(u64, u64)>,
}

pub(super) fn record_intake(
    intake: &mut Vec<ProfileIntake>,
    sample: &FrameSample,
    accepted: bool,
    generation: u64,
) {
    if intake.len() == intake.capacity() {
        return;
    }
    let timings = sample.gpu_pass_ns.as_ref();
    intake.push(ProfileIntake {
        generation,
        submission: sample.submission_order,
        accepted,
        timing_requested: sample.timing_requested,
        timing_fault: sample.timing_fault,
        timing: timings.map(|timings| {
            (
                u32::try_from(timings.passes().len()).unwrap_or(u32::MAX),
                timings.passes().iter().map(|pass| pass.nanoseconds).sum(),
                timings.timed_pass_span_nanoseconds(),
            )
        }),
        timing_frame: timings
            .and_then(thrum_render::timing::SceneGpuTimings::frame)
            .map(|frame| (frame.device_generation, frame.submission_order)),
    });
}

impl<W: InlineWorld, V: SceneSource<W::Page>> WebShell<W, V> {
    /// Start, or with zero stop, a bounded admission trace of `capacity`
    /// host events and as many profiler intake records.
    pub fn trace_admission(&mut self, capacity: usize) {
        self.host.trace_admission(capacity);
        self.profile_intake = (capacity > 0).then(|| Vec::with_capacity(capacity));
    }

    /// Take the host's traced events, the count it dropped at capacity, and
    /// the profiler intake records since the last call.
    pub fn take_admission_trace(
        &mut self,
    ) -> Option<(Vec<AdmissionEvent>, u64, Vec<ProfileIntake>)> {
        let (events, dropped) = self.host.take_admission_trace()?;
        let intake = self
            .profile_intake
            .as_mut()
            .map_or_else(Vec::new, |intake| {
                let capacity = intake.capacity();
                std::mem::replace(intake, Vec::with_capacity(capacity))
            });
        Some((events, dropped, intake))
    }

    /// Copy and map camera draw counts with each culled frame (the default),
    /// or record no count copies or maps.
    pub fn set_draw_counts_requested(&mut self, requested: bool) {
        self.host.set_draw_counts_requested(requested);
    }

    /// Delay optional timing report collection, as a late map would, until
    /// released. For delayed-delivery controls only.
    #[doc(hidden)]
    pub fn hold_report_collection(&mut self, held: bool) {
        self.host.hold_report_collection(held);
    }
}
