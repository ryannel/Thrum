//! GPU completion polling: completed renders release their frame slots, and
//! their optional reports move to report storage or publish in submission order.

use super::{
    COMPLETED_REPORTS, FrameError, FrameHost, FrameSample, FrameSlot, FrameWorld, Ordering,
    SceneSource, SlotState, VecDeque, admission_trace,
};

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    pub(super) fn poll_gpu(&mut self) -> Result<(), FrameError> {
        #[cfg(target_os = "macos")]
        let before = self.slot_poll_start();
        self.check_native_completion()?;
        self.device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| FrameError::gpu("GPU poll", error))?;
        // Inspect every completed native segment before resolving any slot's
        // queries: a later failed slot must also forbid earlier readback work.
        self.check_native_completion()?;
        self.collect_frame_timings();
        let numbered = self.numbered_frame_timing;
        // A browser target is released once its render completes; its optional
        // report moves to the slot's independent storage, or is counted
        // unavailable when that storage still holds an earlier report.
        let release = self.admission.release_targets_before_reports
            && !numbered
            && self.governor_display_tick.is_none();
        let can_defer = numbered
            || release
            || (self.governor.is_some() && self.governor_display_tick.is_none());
        let mut ready_refusal = false;
        let current = self.slots.len();
        let mut outstanding = self
            .slots
            .iter()
            .chain(&self.retired_slots)
            .map(FrameSlot::stored_reports)
            .sum::<usize>();
        for (index, slot) in self
            .slots
            .iter_mut()
            .chain(&mut self.retired_slots)
            .enumerate()
        {
            let state = std::mem::replace(&mut slot.state, SlotState::Free);
            match state {
                SlotState::Free => {}
                SlotState::Rendering(mut sample) => {
                    if !slot.render_done.load(Ordering::Acquire) {
                        slot.state = SlotState::Rendering(sample);
                        continue;
                    }
                    // Counts never hold the slot: take them if their mapping
                    // has settled, keeping any an earlier pass took.
                    let counted = sample.camera_culling.is_some();
                    let taking = self.admission_trace.as_ref().map(|trace| trace.now());
                    sample.camera_culling = sample
                        .camera_culling
                        .or_else(|| slot.target.take_culling_counts_if_3d());
                    let generation = self.generation;
                    let trace = &mut self.admission_trace;
                    admission_trace::collected(trace, generation, &sample, counted, taking);
                    let mut refusal = None;
                    if release && slot.report_storage_exhausted() {
                        let Some(refused) = slot.refuse_report_capacity(
                            &mut sample,
                            generation,
                            &mut self.timing_stats,
                            &self.device,
                        ) else {
                            slot.state = SlotState::Rendering(sample);
                            continue;
                        };
                        refusal = Some(refused);
                        admission_trace::refused(trace, generation, &sample, outstanding);
                    } else if slot.timing.queries.pending_frame().is_some() {
                        let mut encoder = self
                            .device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                        match slot
                            .timing
                            .queries
                            .resolve_if_ready(generation, &mut encoder)
                        {
                            Ok(true) => {
                                self.queue.submit([encoder.finish()]);
                                let submission = sample.submission_order;
                                let free = usize::from(slot.report_storage_free());
                                if can_defer {
                                    slot.defer_timing(sample);
                                } else {
                                    slot.state = SlotState::Resolving(sample);
                                }
                                let held = matches!(slot.state, SlotState::Resolving(_));
                                admission_trace::stored(
                                    trace,
                                    generation,
                                    submission,
                                    held,
                                    [free, outstanding],
                                    (!held && index < current).then_some(index),
                                );
                                outstanding += 1;
                                continue;
                            }
                            Ok(false) => {
                                slot.state = SlotState::Rendering(sample);
                                continue;
                            }
                            Err(error) => {
                                refusal = Some(slot.timing.refuse_timing(
                                    &mut sample,
                                    &mut self.timing_stats,
                                    error,
                                ));
                                slot.timing.queries.recover_readback(&self.device);
                            }
                        }
                    }
                    let submission = sample.submission_order;
                    if numbered {
                        // Queue the outcome even if there was no timestamp batch.
                        // Timing requested without a batch is unavailable, not a
                        // failed batch in the timestamp ledger.
                        slot.defer_timing(sample);
                        ready_refusal = true;
                    } else {
                        if let Some(governor) = &mut self.governor {
                            let observed = governor.observe(&sample);
                            admission_trace::governor_observed(
                                trace, generation, &sample, observed,
                            );
                        }
                        let supported = slot.timing.queries.is_enabled();
                        let pair = slot.timing.refused_pair.take();
                        let pass = slot.timing.refused_pass.take();
                        admission_trace::published(
                            trace,
                            generation,
                            &sample,
                            admission_trace::report_timing(&sample, supported, refusal),
                            (pair, pass),
                        );
                        retain_sample(&mut self.completed, &mut self.dropped_reports, sample);
                    }
                    if index < current && matches!(slot.state, SlotState::Free) {
                        admission_trace::released(trace, generation, submission, index);
                    }
                }
                SlotState::Resolving(_) => slot.state = state,
            }
        }
        if ready_refusal {
            // Report refusals without a batch also take the ordered path.
            self.collect_frame_timings();
        }
        #[cfg(target_os = "macos")]
        self.record_slot_poll(before);
        self.retired_slots.retain(FrameSlot::is_pending);
        self.sync_sprite_capture_stage();
        Ok(())
    }
}

pub(super) fn retain_sample(
    queue: &mut VecDeque<FrameSample>,
    dropped: &mut u64,
    sample: FrameSample,
) {
    if queue.len() == COMPLETED_REPORTS {
        // A measured report outranks an untimed one: a stored report published
        // late, behind later untimed frames, must not be the one dropped.
        let untimed = queue
            .iter()
            .rposition(|queued| queued.gpu_pass_ns.is_none());
        if sample.gpu_pass_ns.is_some()
            && let Some(index) = untimed
        {
            queue.remove(index);
            *dropped += 1;
        } else if queue
            .front()
            .is_some_and(|oldest| sample.submission_order <= oldest.submission_order)
        {
            *dropped += 1;
            return;
        } else {
            queue.pop_front();
            *dropped += 1;
        }
    }
    let insert = queue
        .iter()
        .position(|prior| prior.submission_order > sample.submission_order)
        .unwrap_or(queue.len());
    queue.insert(insert, sample);
}

pub(super) fn pop_report_before_pending(
    queue: &mut VecDeque<FrameSample>,
    oldest_pending: Option<u64>,
) -> Option<FrameSample> {
    queue
        .front()
        .is_some_and(|sample| {
            oldest_pending.is_none_or(|pending| sample.submission_order < pending)
        })
        .then(|| queue.pop_front())
        .flatten()
}
