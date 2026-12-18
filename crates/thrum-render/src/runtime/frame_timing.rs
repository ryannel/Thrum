//! Frame-slot ownership and publication of delayed GPU timestamp batches.

use super::completion::{pop_report_before_pending, retain_sample};
use super::{
    AdmissionEvent, FrameHost, FrameSample, FrameSlot, FrameTarget, FrameTimingBatch, FrameWorld,
    IN_FLIGHT, PreparedRenderer, SceneSource, SlotState,
};
use std::sync::Arc;

const NUMBERED_REPORT_LIMIT: usize = 3;

/// Numbered-frame capacity at the most recent host poll, before drawable acquisition.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NumberedFrameAdmission {
    /// Submitted frames without a published report, including retiring surfaces.
    pub pending_reports: usize,
    /// Active and retiring submissions whose rendering has not been retired.
    pub rendering: usize,
    /// A current target is reusable and the render bound allows another submission.
    pub render_slot_available: bool,
}

impl NumberedFrameAdmission {
    fn from_occupancy(pending_reports: usize, rendering: usize, free_target: bool) -> Self {
        Self {
            pending_reports,
            rendering,
            render_slot_available: free_target && rendering < IN_FLIGHT,
        }
    }

    /// Whether a report can be reserved, independent of target availability.
    #[must_use]
    pub const fn report_capacity_available(self) -> bool {
        self.pending_reports < NUMBERED_REPORT_LIMIT
    }

    /// Whether both a render slot and report capacity are available.
    #[must_use]
    pub const fn can_submit(self) -> bool {
        self.render_slot_available && self.report_capacity_available()
    }
}
use crate::{
    sprite::graph::validate_sprite_timings,
    synthetic::{SceneTimingLayout, validate_pass_timings},
    timing::{FrameCounters, TimingError, TimingFrame, TimingRecords, TimingRefusal, TimingStats},
};

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Select bounded report admission for the governed Mac 3D numbered window.
    /// Select before submitting frames. Returns false without a governed presenter
    /// or if old submissions are pending. The selection survives replacement.
    #[cfg(target_os = "macos")]
    pub fn enable_numbered_frame_timing(&mut self) -> bool {
        if self.numbered_frame_timing {
            return true;
        }
        if self.governor.is_none() || self.presenter.is_none() || self.pending_frames() != 0 {
            return false;
        }
        // Even successive extent switches can retain at most one slot per pending
        // report. Prepare room now rather than grow the list on a busy switch.
        self.retired_slots.reserve(NUMBERED_REPORT_LIMIT);
        self.numbered_frame_timing = true;
        true
    }

    /// Hold a submitted report at its map delivery boundary for a Mac host test.
    /// Call after the host has observed render completion and started mapping.
    #[doc(hidden)]
    #[cfg(all(target_os = "macos", feature = "test-support"))]
    pub fn hold_numbered_report_for_test(
        &mut self,
        submission: u64,
    ) -> Option<crate::timing::held_mapping::HeldMapping> {
        (self.numbered_frame_timing).then_some(())?;
        self.slots.iter_mut().find_map(|slot| {
            let deferred = slot.deferred_timing.as_mut()?;
            (deferred.sample.as_ref()?.submission_order == submission)
                .then(|| crate::timing::held_mapping::hold_mapping(&mut deferred.batch.queries))
        })
    }

    /// Current capacity and refusal causes for the selected numbered path.
    /// Does not poll or reserve a drawable.
    #[must_use]
    pub fn numbered_frame_admission(&self) -> Option<NumberedFrameAdmission> {
        self.numbered_frame_timing
            .then(|| self.numbered_admission())
    }

    fn numbered_admission(&self) -> NumberedFrameAdmission {
        let mut pending_reports = 0;
        let mut rendering = 0;
        for slot in self.slots.iter().chain(&self.retired_slots) {
            pending_reports += slot.samples().count();
            rendering += usize::from(matches!(slot.state, SlotState::Rendering(_)));
        }
        NumberedFrameAdmission::from_occupancy(pending_reports, rendering, self.has_free_slot())
    }

    // Both serial entry points use this before recording. Their exclusive host
    // borrow holds that slot and report reservation until submit or cancellation.
    pub(super) fn admissible_slot(&self) -> Option<usize> {
        if self.repreparation != super::governor::Repreparation::Ready {
            return None;
        }
        let numbered = self.numbered_frame_admission();
        if numbered.is_some_and(|capacity| !capacity.can_submit()) {
            return None;
        }
        let mut free = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| matches!(slot.state, SlotState::Free));
        if numbered.is_some() {
            // Prefer a free slot that can release its next target as soon as
            // rendering ends. At the hard cap a third report may resolve in place.
            free.min_by_key(|(_, slot)| slot.deferred_sample().is_some())
                .map(|(index, _)| index)
        } else {
            free.next().map(|(index, _)| index)
        }
    }

    /// Take the oldest published report without polling. Both active and retired
    /// slots can still own an earlier submission whose report is unavailable.
    pub fn take_completed(&mut self) -> Option<FrameSample> {
        let oldest_pending = self
            .slots
            .iter()
            .chain(&self.retired_slots)
            .flat_map(FrameSlot::samples)
            .map(|sample| sample.submission_order)
            .min();
        pop_report_before_pending(&mut self.completed, oldest_pending)
    }

    /// Release each completed render's target at the next poll, moving its
    /// optional timing report to the slot's independent storage, or counting it
    /// unavailable ([`TimingRefusal::ReportCapacity`]) while that storage holds
    /// an earlier report. On by default in the browser. A numbered Mac host and
    /// a display-link governor keep their own report bounds.
    pub fn set_release_targets_before_reports(&mut self, release: bool) {
        self.admission.release_targets_before_reports = release;
    }

    /// Request timestamps for subsequently encoded frames. In-flight frames finish as
    /// encoded; prepared query resources are retained. Survives device replacement.
    pub fn set_timing_requested(&mut self, requested: bool) {
        self.timing_requested = requested;
    }

    /// Current demand; defaults to true for report and offscreen consumers.
    #[must_use]
    pub fn timing_requested(&self) -> bool {
        self.timing_requested
    }

    /// GPU timestamp outcomes, including active batches on this device.
    #[must_use]
    pub fn timing_stats(&self) -> TimingStats {
        let mut stats = self.timing_stats;
        stats.pending = self
            .slots
            .iter()
            .chain(&self.retired_slots)
            .flat_map(FrameSlot::pending_timing_batches)
            .count();
        stats
    }

    pub(super) fn retire_device_timings(&mut self) {
        for _ in self
            .slots
            .iter()
            .chain(&self.retired_slots)
            .flat_map(FrameSlot::pending_timing_batches)
        {
            self.timing_stats.refuse(TimingRefusal::RetiredDevice);
        }
        self.frame_counters.reset();
    }

    pub(super) fn track_frame_counters(&mut self, slot_index: usize, order: u64) {
        let mut oldest_floor: Option<u64> = None;
        let mut pending_capacity = 0;
        for (frame, batch) in self
            .slots
            .iter()
            .chain(&self.retired_slots)
            .flat_map(FrameSlot::pending_timing_batches)
        {
            pending_capacity += batch.queries.capacity() as usize;
            if frame.submission_order != order {
                oldest_floor = Some(
                    oldest_floor
                        .map_or(batch.counter_floor, |floor| floor.min(batch.counter_floor)),
                );
            }
        }
        self.slots[slot_index].timing.counter_floor =
            self.frame_counters
                .submit(order, oldest_floor, pending_capacity);
    }

    pub(super) fn collect_frame_timings(&mut self) {
        // The queue submits frames in order. Callback delivery and slot order
        // can differ. Validate the earlier batch first so that if a pair
        // appears twice, it is the later submission that refuses it.
        let numbered = self.numbered_frame_timing;
        let current = self.slots.len();
        if self.admission.report_collection_held {
            return;
        }
        while let Some((_, deferred, (index, slot))) = self
            .slots
            .iter_mut()
            .chain(&mut self.retired_slots)
            .enumerate()
            .filter_map(|(index, slot)| {
                let (order, deferred) = slot.oldest_report(numbered)?;
                Some((order, deferred, (index, slot)))
            })
            .min_by_key(|(order, _, _)| *order)
        {
            let current_index = (index < current).then_some(index);
            let (batch, sample) = if deferred {
                let deferred = slot.deferred_timing.as_mut().expect("deferred timing");
                (
                    &mut deferred.batch,
                    deferred.sample.as_mut().expect("deferred sample"),
                )
            } else {
                let SlotState::Resolving(sample) = &mut slot.state else {
                    // The oldest render has not completed yet.
                    break;
                };
                sample.camera_culling = sample
                    .camera_culling
                    .or_else(|| slot.target.take_culling_counts_if_3d());
                (&mut slot.timing, sample)
            };
            let before = self.timing_stats;
            batch.refused_pair = None;
            batch.refused_pass = None;
            self.frame_counters.last_repeat = None;
            if batch.queries.pending_frame().is_some()
                && !batch.collect_or_refuse(
                    &self.device,
                    self.generation,
                    &slot.target,
                    &mut slot.timing_records,
                    sample,
                    &mut self.timing_stats,
                    &mut self.frame_counters,
                )
            {
                break;
            }
            let mut refused_pair = batch.refused_pair.take();
            let refused_pass = batch.refused_pass.take();
            if let (Some(pair), Some((index, previous))) = (
                refused_pair.as_mut(),
                self.frame_counters.last_repeat.take(),
            ) {
                // A pair repeated from an earlier submission: in place of the
                // floor, the first repeated pass, how many of the batch's
                // pairs repeated, and the earlier submission.
                let counters = &self.frame_counters;
                pair[2] = (u64::from(index) << 48)
                    | (u64::from(counters.repeats.min(0xff)) << 40)
                    | (u64::from(counters.pair.min(0xff)) << 32)
                    | (previous & 0xffff_ffff);
            }
            let sample = if deferred {
                let sample = slot
                    .deferred_timing
                    .as_mut()
                    .and_then(|timing| timing.sample.take())
                    .expect("collected deferred sample");
                if numbered {
                    slot.defer_waiting_report();
                }
                sample
            } else {
                let SlotState::Resolving(sample) =
                    std::mem::replace(&mut slot.state, SlotState::Free)
                else {
                    unreachable!();
                };
                sample
            };
            if let Some(governor) = &mut self.governor {
                let observed = governor.observe(&sample);
                super::admission_trace::governor_observed(
                    &mut self.admission_trace,
                    self.generation,
                    &sample,
                    observed,
                );
            }
            if let Some(trace) = &mut self.admission_trace {
                let at = trace.now();
                let generation = self.generation;
                if !deferred && let Some(index) = current_index {
                    trace.push(AdmissionEvent::Released {
                        at,
                        generation,
                        submission: sample.submission_order,
                        slot: index,
                    });
                }
                trace.push(AdmissionEvent::Published {
                    at,
                    generation,
                    submission: sample.submission_order,
                    timing: super::admission_trace::report_timing(
                        &sample,
                        true,
                        self.timing_stats.refusal_since(&before),
                    ),
                    refused_pair,
                    refused_pass,
                    draw_counts: sample.camera_culling.is_some(),
                });
            }
            retain_sample(&mut self.completed, &mut self.dropped_reports, sample);
        }
    }
}

impl FrameSlot {
    pub(super) fn prepare_submitted_readbacks(
        &mut self,
        prepared: &PreparedRenderer,
        timed: bool,
        readback: bool,
        presented: bool,
    ) {
        self.timing.readback = readback;
        if let (PreparedRenderer::ThreeD(scene), FrameTarget::ThreeD(target)) =
            (prepared, &mut self.target)
        {
            target.map_culling_stats(scene.camera_culling(), scene.active_instance_count());
            if timed {
                self.timing.layout =
                    Some(SceneTimingLayout::from(&**scene).for_target(target, readback));
                if let Some(metadata) = &mut self.timing.metadata {
                    metadata.capture(target, readback, presented);
                }
            }
        }
    }

    fn pending_timing_batches(&self) -> impl Iterator<Item = (TimingFrame, &FrameTimingBatch)> {
        std::iter::once(&self.timing)
            .chain(
                self.deferred_timing
                    .as_ref()
                    .map(|deferred| &deferred.batch),
            )
            .filter_map(|batch| Some((batch.queries.pending_frame()?, batch)))
    }

    fn oldest_report(&self, numbered: bool) -> Option<(u64, bool)> {
        let active = if numbered {
            self.active_sample().map(|sample| sample.submission_order)
        } else {
            self.timing
                .queries
                .pending_frame()
                .map(|frame| frame.submission_order)
        };
        let deferred = self
            .deferred_sample()
            .map(|sample| (sample.submission_order, true));
        active
            .map(|order| (order, false))
            .into_iter()
            .chain(deferred)
            .min()
    }

    // Render and native completion are already known. Rotate the prepared
    // readback batches so mapping can finish independently of target reuse.
    pub(super) fn defer_timing(&mut self, sample: FrameSample) {
        if let Some(deferred) = &mut self.deferred_timing
            && deferred.sample.is_none()
        {
            self.timing
                .queries
                .swap_readback(&mut deferred.batch.queries);
            std::mem::swap(&mut self.timing.layout, &mut deferred.batch.layout);
            std::mem::swap(&mut self.timing.metadata, &mut deferred.batch.metadata);
            std::mem::swap(&mut self.timing.readback, &mut deferred.batch.readback);
            std::mem::swap(
                &mut self.timing.counter_floor,
                &mut deferred.batch.counter_floor,
            );
            std::mem::swap(
                &mut self.timing.refused_pair,
                &mut deferred.batch.refused_pair,
            );
            std::mem::swap(
                &mut self.timing.refused_pass,
                &mut deferred.batch.refused_pass,
            );
            deferred.sample = Some(sample);
        } else {
            self.state = SlotState::Resolving(sample);
        }
    }

    // The preceding deferred report just drained. A completed render that
    // was waiting for this batch can now free its target, even if its own map
    // or an earlier submission on another slot still blocks publication.
    fn defer_waiting_report(&mut self) {
        if matches!(self.state, SlotState::Resolving(_)) {
            let SlotState::Resolving(mut sample) =
                std::mem::replace(&mut self.state, SlotState::Free)
            else {
                unreachable!();
            };
            sample.camera_culling = sample
                .camera_culling
                .or_else(|| self.target.take_culling_counts_if_3d());
            self.defer_timing(sample);
        }
    }

    /// A rendered timing batch needs storage that exists but is still taken.
    pub(super) fn report_storage_exhausted(&self) -> bool {
        self.timing.queries.pending_frame().is_some()
            && self.deferred_timing.is_some()
            && !self.report_storage_free()
    }

    /// Count a completed render's optional report unavailable without resolving
    /// it, so the target can be reused. `None` until its render callback has run.
    pub(super) fn refuse_report_capacity(
        &mut self,
        sample: &mut FrameSample,
        generation: u64,
        stats: &mut TimingStats,
        device: &wgpu::Device,
    ) -> Option<TimingRefusal> {
        match self.timing.queries.abandon_rendered(generation) {
            Ok(false) => None,
            Ok(true) => {
                self.timing
                    .reject_sample(sample, stats, TimingRefusal::ReportCapacity);
                Some(TimingRefusal::ReportCapacity)
            }
            Err(error) => {
                let reason = self.timing.refuse_timing(sample, stats, error);
                self.timing.queries.recover_readback(device);
                Some(reason)
            }
        }
    }

    /// Independent report storage exists and holds no report.
    pub(super) fn report_storage_free(&self) -> bool {
        self.deferred_timing
            .as_ref()
            .is_some_and(|deferred| deferred.sample.is_none())
    }

    /// Reports this slot stores apart from its target or holds with it.
    pub(super) fn stored_reports(&self) -> usize {
        usize::from(self.deferred_sample().is_some())
            + usize::from(matches!(self.state, SlotState::Resolving(_)))
    }

    pub(super) fn deferred_sample(&self) -> Option<&FrameSample> {
        self.deferred_timing.as_ref()?.sample.as_ref()
    }

    pub(super) fn active_sample(&self) -> Option<&FrameSample> {
        match &self.state {
            SlotState::Rendering(sample) | SlotState::Resolving(sample) => Some(sample),
            SlotState::Free => None,
        }
    }

    pub(super) fn samples(&self) -> impl Iterator<Item = &FrameSample> {
        self.active_sample()
            .into_iter()
            .chain(self.deferred_sample())
    }

    pub(super) fn is_pending(&self) -> bool {
        self.active_sample().is_some() || self.deferred_sample().is_some()
    }

    pub(super) fn discard_timing(
        &mut self,
        generation: u64,
        stats: &mut TimingStats,
    ) -> Result<(), TimingError> {
        if self.timing.queries.discard_recorded(generation)? {
            stats.gathered += 1;
            stats.refuse(TimingRefusal::Discarded);
        }
        Ok(())
    }
}

// Target reuse or a surface rebind can change the graph before timing resolves.
// Retain the submitted graph's metadata using prepared storage and shared names.
pub(super) struct FrameTimingMetadata {
    unmeasured: Vec<Arc<str>>,
    skippable: Vec<Arc<str>>,
    first_late_pass: Option<Arc<str>>,
}

impl FrameTimingMetadata {
    pub(super) fn new(graph_passes: usize) -> Self {
        Self {
            unmeasured: Vec::with_capacity(graph_passes),
            skippable: Vec::with_capacity(graph_passes),
            first_late_pass: None,
        }
    }

    fn capture(
        &mut self,
        target: &crate::synthetic::OffscreenTarget,
        readback: bool,
        presented: bool,
    ) {
        self.unmeasured.clear();
        self.unmeasured
            .extend(target.untimed_pass_names(readback, presented));
        self.skippable.clear();
        self.skippable.extend(target.skippable_pass_names(readback));
        self.first_late_pass = target.first_late_pass().cloned();
    }
}

impl FrameTimingBatch {
    #[expect(
        clippy::too_many_arguments,
        reason = "publication uses the slot metadata and host counter history"
    )]
    fn collect_or_refuse(
        &mut self,
        device: &wgpu::Device,
        generation: u64,
        target: &FrameTarget,
        records: &mut TimingRecords,
        sample: &mut FrameSample,
        stats: &mut TimingStats,
        counters: &mut FrameCounters,
    ) -> bool {
        match self.collect_timing(generation, target, records, sample, stats, counters) {
            Ok(ready) => ready,
            Err(error) => {
                self.refuse_timing(sample, stats, error);
                if !matches!(error, TimingError::InvalidTimestamp { .. }) {
                    self.queries.recover_readback(device);
                }
                true
            }
        }
    }

    pub(super) fn refuse_timing(
        &mut self,
        sample: &mut FrameSample,
        stats: &mut TimingStats,
        error: TimingError,
    ) -> TimingRefusal {
        let reason = match error {
            TimingError::InvalidTimestamp { reason, start, end } => {
                self.refused_pair = Some([start, end, self.counter_floor]);
                self.refused_pass = self.queries.take_refused_pass();
                reason
            }
            TimingError::StaleGeneration => TimingRefusal::RetiredDevice,
            _ => TimingRefusal::Readback,
        };
        self.reject_sample(sample, stats, reason);
        reason
    }

    pub(super) fn reject_sample(
        &mut self,
        sample: &mut FrameSample,
        stats: &mut TimingStats,
        reason: TimingRefusal,
    ) {
        self.queries.clear_frame();
        stats.refuse(reason);
        sample.timing_fault = true;
    }

    fn collect_timing(
        &mut self,
        generation: u64,
        target: &FrameTarget,
        records: &mut TimingRecords,
        sample: &mut FrameSample,
        stats: &mut TimingStats,
        counters: &mut FrameCounters,
    ) -> Result<bool, TimingError> {
        let frame = self.queries.pending_frame();
        if self
            .queries
            .collect_in_submission_order(
                generation,
                counters,
                self.counter_floor,
                sample.submission_order,
            )?
            .is_none()
        {
            return Ok(false);
        }
        let (passes, cleared) = self.queries.collected().expect("collected a timed batch");
        let presented = sample.surface_presented;
        let durations = match target {
            FrameTarget::ThreeD(_) => self
                .layout
                .and_then(|layout| validate_pass_timings(passes, cleared, presented, layout)),
            FrameTarget::TwoD(target) => cleared
                .is_empty()
                .then(|| validate_sprite_timings(passes, presented, target.is_float()))
                .flatten(),
        };
        let Some((present, contribution)) = durations else {
            self.reject_sample(sample, stats, TimingRefusal::Layout);
            return Ok(true);
        };
        if frame
            != Some(TimingFrame {
                device_generation: generation,
                submission_order: sample.submission_order,
            })
        {
            self.reject_sample(sample, stats, TimingRefusal::Layout);
            return Ok(true);
        }
        let timing = records.publish(|record| match (target, self.metadata.as_mut()) {
            (_, Some(metadata)) => {
                let boundary = metadata
                    .first_late_pass
                    .as_deref()
                    .and_then(|name| self.queries.effect_boundary(name));
                self.queries.move_frame_results(record);
                record.skippable_passes(metadata.skippable.drain(..));
                record.set_effect_boundary(boundary);
                record.unmeasured(metadata.unmeasured.drain(..));
            }
            (FrameTarget::ThreeD(target), None) => {
                let boundary = target
                    .first_late_pass()
                    .and_then(|name| self.queries.effect_boundary(name));
                self.queries.move_frame_results(record);
                record.skippable_passes(target.skippable_pass_names(self.readback));
                record.set_effect_boundary(boundary);
                record.unmeasured(target.untimed_pass_names(self.readback, presented));
            }
            (FrameTarget::TwoD(target), None) => {
                self.queries.move_frame_results(record);
                target.timing_metadata(record, self.readback, presented);
            }
        });
        if let Some(timing) = timing {
            stats.published += 1;
            sample.gpu_pass_ns = Some(timing);
            sample.gpu_present_ns = present;
            sample.gpu_contribution_ns = contribution;
        } else {
            self.reject_sample(sample, stats, TimingRefusal::ReportsHeld);
        }
        Ok(true)
    }
}

/// The current occupant of a reusable presentation slot on the Mac.
#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameSlotObservation {
    /// Queue submission occupying this slot.
    pub submission: u64,
    /// The queue completion callback has been observed. Its delivery can lag
    /// the GPU and must not be read as a device timestamp.
    pub completion_observed: bool,
}

/// A poll that observed a completion or retired an occupied Mac frame slot.
#[cfg(target_os = "macos")]
pub struct FrameSlotPoll {
    /// Start of the host observation.
    pub start: std::time::Instant,
    /// End of the host observation.
    pub end: std::time::Instant,
    /// Slots inspected before polling.
    pub before: [Option<FrameSlotObservation>; IN_FLIGHT],
    /// Slots inspected after retirement and timing readback processing.
    pub after: [Option<FrameSlotObservation>; IN_FLIGHT],
}

#[cfg(target_os = "macos")]
impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Enable bounded, opt-in host slot diagnostics for the active device.
    pub fn observe_slot_polls(&mut self) {
        self.slot_polls = Some(Vec::with_capacity(8));
    }

    /// Current drawable slot occupants, excluding timing reports and old generations.
    #[must_use]
    pub fn frame_slot_observations(&self) -> [Option<FrameSlotObservation>; IN_FLIGHT] {
        std::array::from_fn(|index| {
            let slot = self.slots.get(index)?;
            let sample = slot.active_sample()?;
            Some(FrameSlotObservation {
                submission: sample.submission_order,
                completion_observed: slot.render_done.load(std::sync::atomic::Ordering::Acquire),
            })
        })
    }

    /// Drain the slot changes observed since the previous request's receipt.
    pub fn slot_polls(&mut self) -> impl Iterator<Item = FrameSlotPoll> + '_ {
        self.slot_polls.iter_mut().flat_map(|polls| polls.drain(..))
    }

    pub(super) fn slot_poll_start(&self) -> Option<FrameSlotPoll> {
        self.slot_polls.as_ref()?;
        let start = std::time::Instant::now();
        let before = self.frame_slot_observations();
        Some(FrameSlotPoll {
            start,
            end: start,
            before,
            after: before,
        })
    }

    pub(super) fn record_slot_poll(&mut self, before: Option<FrameSlotPoll>) {
        let Some(mut observation) = before else {
            return;
        };
        observation.after = self.frame_slot_observations();
        observation.end = std::time::Instant::now();
        let polls = self.slot_polls.as_mut().expect("active slot observation");
        if observation.before != observation.after && polls.len() < polls.capacity() {
            polls.push(observation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NumberedFrameAdmission;

    #[test]
    fn numbered_timing_reports_require_both_capacities() {
        let both_rendering = NumberedFrameAdmission::from_occupancy(2, 2, true);
        assert!(both_rendering.report_capacity_available());
        assert!(
            !both_rendering.can_submit(),
            "a replacement target cannot add a third render"
        );
        let first_deferred = NumberedFrameAdmission::from_occupancy(2, 1, true);
        assert!(first_deferred.can_submit());
        let oldest_held = NumberedFrameAdmission::from_occupancy(3, 0, true);
        assert!(oldest_held.render_slot_available);
        assert!(
            !oldest_held.can_submit(),
            "a free target cannot add a fourth report"
        );
        assert!(!NumberedFrameAdmission::from_occupancy(1, 0, false).can_submit());
    }
}
