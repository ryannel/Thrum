//! Exclusive tokens for late drawable acquisition and cancellation.

use super::{
    DriveReport, FrameError, FrameHost, FrameWorld, Instant, RecordedScene, SceneSource,
    SurfaceOutput,
};
use std::time::Duration;

/// One admitted simulation callback awaiting optional presentation. Consuming
/// it once keeps a delayed surface acquisition tied to the exact world step.
pub struct AdvancedFrame<'a, W: FrameWorld, V: SceneSource<W::Page>> {
    pub(super) host: Option<&'a mut FrameHost<W, V>>,
    pub(super) report: Option<DriveReport>,
    pub(super) tick_cpu: Duration,
    pub(super) wall_start: Instant,
    pub(super) recovered_publication: bool,
}

impl<'a, W: FrameWorld, V: SceneSource<W::Page>> AdvancedFrame<'a, W, V> {
    /// Numbered capacity after this request's GPU poll and world advance.
    /// This does not claim a slot or reserve a report.
    #[cfg(target_os = "macos")]
    #[must_use]
    pub fn numbered_frame_admission(&self) -> Option<super::NumberedFrameAdmission> {
        self.host.as_deref()?.numbered_frame_admission()
    }

    /// Gate capture for this published tick while preserving the prepared tap
    /// and any images still draining. Returns staging and CPU occupancy before encode.
    pub fn gate_submitted_capture(
        &mut self,
        ticks: std::ops::RangeInclusive<u64>,
    ) -> Option<(u64, usize, usize)> {
        let host = self.host.as_deref_mut()?;
        let tick = host.world.source().tick;
        host.set_submitted_capture_accepting(ticks.contains(&tick));
        let (staging, cpu) = host.submitted_capture_usage()?;
        Some((tick, staging, cpu))
    }

    /// Whether the admitted world has a current publication, independently of view capacity.
    #[cfg(target_os = "macos")]
    #[must_use]
    pub fn has_world_page(&self) -> bool {
        self.host
            .as_deref()
            .is_some_and(|host| host.world.has_current_page())
    }

    /// Whether a serial frame can use a drawable after world admission.
    /// Native extraction may finish later and remains separately scheduled.
    pub fn can_acquire_serial(&self) -> bool {
        let Some(host) = self.host.as_deref() else {
            return false;
        };
        let Some(report) = self.report.as_ref() else {
            return false;
        };
        report.overload.is_none()
            && host.world.has_current_page()
            && host.presenter.is_some()
            && host.admissible_slot().is_some()
    }

    /// Skip the optional view after committing the world update and asking for
    /// tick work. This never extracts a scene or claims a frame slot.
    ///
    /// # Errors
    /// Returns an invalid-state error if the token has no world report.
    pub fn skip(mut self) -> Result<DriveReport, FrameError> {
        self.skip_view();
        let mut report = self
            .report
            .take()
            .ok_or(FrameError::InvalidState("advanced frame already consumed"))?;
        report.wall = self.wall_start.elapsed();
        Ok(report)
    }

    fn skip_view(&mut self) {
        if let Some((host, report)) = self.host.as_deref_mut().zip(self.report.as_mut()) {
            host.discard_tick_timing_without_view();
            host.skip_advance(report, self.recovered_publication);
        }
    }

    /// Encode and submit the admitted frame once, with an optional acquired surface.
    /// # Errors
    /// Returns a presentation fault after simulation admission; committed ticks
    /// remain committed even when optional rendering fails.
    pub fn submit(
        mut self,
        surface: Option<&SurfaceOutput<'_>>,
    ) -> Result<DriveReport, FrameError> {
        let report = self
            .report
            .take()
            .ok_or(FrameError::InvalidState("advanced frame already consumed"))?;
        let host = self
            .host
            .take()
            .ok_or(FrameError::InvalidState("advanced host already consumed"))?;
        let result = host.finish_advance(
            report,
            self.tick_cpu,
            self.wall_start,
            self.recovered_publication,
            surface,
        );
        host.discard_tick_timing_without_view();
        result
    }

    /// Encode the serial scene while the platform has not yet acquired its
    /// drawable. A stale publication returns a dropped report in the token.
    /// # Errors
    /// Returns an extraction or GPU encoding fault; a failed optional view
    /// never rolls back an admitted world update.
    pub fn encode_scene(self) -> Result<EncodedFrame<'a, W, V>, FrameError> {
        self.encode_scene_at_scale(|_| None)
    }

    /// Encode with a replay scale sampled at the tick of the extracted publication.
    /// # Errors
    /// Returns an extraction, scale selection or GPU encoding fault.
    pub fn encode_scene_with_scale(
        self,
        scale_for_tick: impl FnOnce(u64) -> crate::synthetic::RenderScale,
    ) -> Result<EncodedFrame<'a, W, V>, FrameError> {
        self.encode_scene_at_scale(|tick| Some(scale_for_tick(tick)))
    }

    fn encode_scene_at_scale(
        mut self,
        scale_for_tick: impl FnOnce(u64) -> Option<crate::synthetic::RenderScale>,
    ) -> Result<EncodedFrame<'a, W, V>, FrameError> {
        if !self.can_acquire_serial() {
            return Err(FrameError::InvalidState(
                "serial scene is not ready for encoding",
            ));
        }
        let host = self
            .host
            .as_deref_mut()
            .ok_or(FrameError::InvalidState("advanced host consumed"))?;
        let slot_index = host
            .admissible_slot()
            .ok_or(FrameError::InvalidState("no free scene slot"))?;
        let report = self
            .report
            .as_mut()
            .ok_or(FrameError::InvalidState("advanced report consumed"))?;
        let frame =
            host.extract_serial(self.tick_cpu, report.completed_ticks, report.queued_ticks)?;
        if let Some(scale) = scale_for_tick(frame.source.tick) {
            host.set_render_scale(scale)?;
        }
        let ready = match host.prepare_extracted(slot_index, report, frame) {
            Ok(Some(prepared)) => Some(host.encode_scene_only(slot_index, prepared)?),
            Ok(None) => None,
            Err(error) => {
                host.flush_staged_uploads()?;
                return Err(error);
            }
        };
        let host = self
            .host
            .take()
            .ok_or(FrameError::InvalidState("advanced host consumed"))?;
        if ready.is_some() {
            host.ticks.timing_slot = None;
        } else {
            host.discard_tick_timing_without_view();
        }
        Ok(EncodedFrame {
            ready: ready.map(|recorded| ReadyFrame { host, recorded }),
            report: self
                .report
                .take()
                .ok_or(FrameError::InvalidState("advanced report consumed"))?,
            wall_start: self.wall_start,
            encoded_at: Instant::now(),
        })
    }
}

impl<W: FrameWorld, V: SceneSource<W::Page>> Drop for AdvancedFrame<'_, W, V> {
    fn drop(&mut self) {
        self.skip_view();
    }
}

/// The result of attempting to encode before drawable acquisition.
/// Dropping a ready frame discards its unsubmitted encoder and timing reservations.
pub struct EncodedFrame<'a, W: FrameWorld, V: SceneSource<W::Page>> {
    ready: Option<ReadyFrame<'a, W, V>>,
    report: DriveReport,
    wall_start: Instant,
    /// When the scene was encoded. What passes until it is submitted is the platform's wait for
    /// the display to hand over a drawable.
    encoded_at: Instant,
}

struct ReadyFrame<'a, W: FrameWorld, V: SceneSource<W::Page>> {
    host: &'a mut FrameHost<W, V>,
    recorded: RecordedScene,
}

impl<W: FrameWorld, V: SceneSource<W::Page>> EncodedFrame<'_, W, V> {
    /// Copy the caster view uniforms from this recording, in map order.
    /// Used by offline geometry diagnostics on a separate untimed submission.
    #[cfg(feature = "creation-counters")]
    pub fn copy_shadow_view_witness(&mut self, output: &wgpu::Buffer) -> Option<u64> {
        let ready = self.ready.as_mut()?;
        let views = ready.host.prepared.three_d()?.shadow_view_witness()?;
        let bytes = views.iter().map(|view| view.size()).sum();
        if bytes > output.size() || !output.usage().contains(wgpu::BufferUsages::COPY_DST) {
            return None;
        }
        let mut offset = 0;
        for view in views {
            ready
                .recorded
                .encoder
                .copy_buffer_to_buffer(view, 0, output, offset, view.size());
            offset += view.size();
        }
        Some(bytes)
    }

    /// Whether a scene is ready for the platform to acquire a drawable.
    pub fn can_acquire_surface(&self) -> bool {
        self.ready.is_some()
    }

    /// Diagnostic copy of the main draw's camera and instance rows, visibility
    /// lists and indirect arguments, and Sun cascade inputs and caster lists.
    /// The caller supplies a prepared COPY_DST buffer and reads the range after
    /// submission. Returns its length, or None for disabled counters, no ready
    /// frame or insufficient output capacity.
    #[cfg_attr(
        not(feature = "creation-counters"),
        expect(
            clippy::unused_self,
            reason = "disabled instrumentation retains the frame method"
        )
    )]
    pub fn copy_main_draw_witness(&mut self, output: &wgpu::Buffer) -> Option<u64> {
        #[cfg(not(feature = "creation-counters"))]
        {
            let _ = output;
            None
        }
        #[cfg(feature = "creation-counters")]
        {
            let ready = self.ready.as_mut()?;
            let target = ready.host.slots[ready.recorded.slot_index]
                .target
                .three_d()?;
            let buffers = ready.host.prepared.three_d()?.main_draw_witness(target);
            let bytes = buffers.iter().map(|item| item.2).sum();
            if bytes > output.size() || !output.usage().contains(wgpu::BufferUsages::COPY_DST) {
                return None;
            }
            let mut destination = 0;
            for (buffer, offset, size) in buffers {
                ready.recorded.encoder.copy_buffer_to_buffer(
                    buffer,
                    offset,
                    output,
                    destination,
                    size,
                );
                destination += size;
            }
            Some(bytes)
        }
    }

    /// The motion attachment from this exact recording, for a reconstruction input witness.
    #[doc(hidden)]
    pub fn reconstruction_motion_witness(&self) -> Option<&wgpu::Texture> {
        let ready = self.ready.as_ref()?;
        let target = ready.host.slots[ready.recorded.slot_index]
            .target
            .three_d()?;
        let motion = target.reconstruction_motion();
        motion
            .usage()
            .contains(wgpu::TextureUsages::COPY_SRC)
            .then_some(motion)
    }

    /// Candidate/predecessor identity packed for this exact encoded token.
    pub fn history_identity(&self) -> Option<[u64; 2]> {
        Some(
            self.ready
                .as_ref()?
                .recorded
                .prepared
                .sample
                .history_identity,
        )
    }

    /// Inspect the resources and matrix used by this exact encoded token.
    pub fn frame_extent(&self) -> Option<super::FrameExtent> {
        let ready = self.ready.as_ref()?;
        let host = &ready.host;
        let presenter = host.presenter.as_ref()?;
        let binding = host.slots[ready.recorded.slot_index]
            .presentation
            .as_ref()?;
        let (source, viewport) = presenter.source_viewport(binding);
        if let super::FrameTarget::TwoD(target) = &host.slots[ready.recorded.slot_index].target {
            let (target_textures, target_bytes) = target.allocation();
            return Some(super::FrameExtent {
                attachments: [[0; 2], target.extent, [0; 2], target.extent],
                target_textures,
                target_bytes,
                view_projection: target.camera_relative_projection().to_cols_array_2d(),
                previous_view_projection: [[0.0; 4]; 4],
                source,
                destination: presenter.extent(),
                viewport,
                submission: host.next_submission_order,
                revision: host.presenter_generation,
                forward_rect: [0, 0, target.extent[0], target.extent[1]],
                reconstruction: None,
                history: None,
            });
        }
        let target = &host.slots[ready.recorded.slot_index].target;
        let (target_textures, target_bytes) = target.texture_allocation();
        Some(super::FrameExtent {
            target_textures,
            target_bytes,
            attachments: target.attachment_extents(),
            forward_rect: target.forward_rect(),
            reconstruction: target.reconstruction_extent(),
            history: host.prepared.temporal_history_key().map(|key| key.extent),
            view_projection: host.scene.view.view_proj_columns(),
            previous_view_projection: host.prepared.submitted_view_projection(),
            source,
            destination: presenter.extent(),
            viewport,
            submission: host.next_submission_order,
            revision: host.presenter_generation,
        })
    }

    /// Drop optional presentation and return the admitted world progress.
    /// Pending uploads are flushed without a scene or history submission.
    pub fn skip(mut self) -> DriveReport {
        self.report.dropped_view = true;
        self.report.wall = self.wall_start.elapsed();
        self.report
    }

    /// Cancel a frame whose foreground lease was revoked. No queue work is
    /// permitted in the background; resume must reset temporal correspondence.
    pub fn cancel_background(mut self) -> DriveReport {
        self.report.dropped_view = true;
        if let Some(host) = self.discard_recording(false) {
            host.invalidate_history();
        }
        self.report.wall = self.wall_start.elapsed();
        self.report
    }

    /// Discard this frame after the platform observes loss of its device.
    ///
    /// Committed world progress is retained. The recorded encoder and timing
    /// reservation are released without flushing staged writes to the lost
    /// queue. Use [Self::skip] for a healthy device so later frames can reuse
    /// the uploaded data.
    pub fn abandon_lost_device(mut self) {
        if let Some(host) = self.discard_recording(false) {
            host.invalidate_history();
        }
    }

    /// Submit the recorded scene and optional surface pass once, or return
    /// the dropped report if the publication was stale.
    /// # Errors
    /// Returns a GPU submission fault or a permanent surface encode refusal.
    /// A surface encode refusal can report that the scene itself was submitted.
    pub fn submit(
        mut self,
        surface: Option<&SurfaceOutput<'_>>,
    ) -> Result<DriveReport, FrameError> {
        if let Some(mut ready) = self.ready.take() {
            ready.recorded.surface_wait = self.encoded_at.elapsed();
            ready.host.finish_encoded(
                ready.recorded,
                &mut self.report,
                surface,
                self.wall_start,
            )?;
        } else {
            self.report.wall = self.wall_start.elapsed();
        }
        Ok(self.report)
    }

    /// Refuse queue admission after recording, exercising the real submission
    /// discard path without destroying the present device.
    /// # Errors
    /// Returns the injected admission refusal.
    #[cfg(feature = "creation-counters")]
    pub fn refuse_submission_for_probe(
        mut self,
        surface: Option<&SurfaceOutput<'_>>,
    ) -> Result<DriveReport, FrameError> {
        if let Some(ready) = self.ready.take() {
            ready.host.finish_encoded_with(
                ready.recorded,
                &mut self.report,
                surface,
                self.wall_start,
                || Err(FrameError::InvalidState("injected submission refusal")),
            )?;
        }
        Ok(self.report)
    }

    fn discard_recording(&mut self, healthy: bool) -> Option<&mut FrameHost<W, V>> {
        let ReadyFrame { host, recorded } = self.ready.take()?;
        drop(recorded.encoder);
        drop(recorded.segments);
        if let Some(native) = recorded.native
            && healthy
            && host.check_native_completion().is_ok()
        {
            native.refuse_acquisition();
        }
        if let Some(index) = recorded.capture_slot
            && let Some(tap) = host.submitted_capture.as_mut()
        {
            tap.abandon(index);
        }
        let discarded =
            host.slots[recorded.slot_index].discard_timing(host.generation, &mut host.timing_stats);
        debug_assert!(discarded.is_ok(), "unsubmitted scene timing state changed");
        host.dropped_views = host.dropped_views.saturating_add(1);
        if host.presenter.is_some() {
            host.dropped_surface = host.dropped_surface.saturating_add(1);
        }
        Some(host)
    }
}

impl<W: FrameWorld, V: SceneSource<W::Page>> Drop for EncodedFrame<'_, W, V> {
    fn drop(&mut self) {
        if let Some(host) = self.discard_recording(true) {
            // Queue::write_buffer stages bytes until submit. Release that staging
            // even when this encoder is discarded without a scene submission.
            // Drop cannot return an error. A native failure stays latched for
            // the platform's next report/tap poll, without flushing its queue.
            drop(host.flush_staged_uploads());
        }
    }
}

#[cfg(not(test))]
pub(super) mod staging_flush {
    pub(in crate::runtime) fn flush(queue: &wgpu::Queue) {
        queue.submit([]);
    }
}

#[cfg(test)]
pub(super) mod staging_flush {
    use std::cell::Cell;

    thread_local! {
        static ATTEMPTS: Cell<u64> = const { Cell::new(0) };
    }

    pub(in crate::runtime) fn attempts() -> u64 {
        ATTEMPTS.get()
    }

    pub(in crate::runtime) fn flush(queue: &wgpu::Queue) {
        // Count the attempt before wgpu can silently discard a lost-device submit.
        ATTEMPTS.set(ATTEMPTS.get() + 1);
        queue.submit([]);
    }
}
