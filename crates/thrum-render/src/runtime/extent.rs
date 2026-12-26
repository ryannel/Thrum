//! Coherent target-ring and surface transitions on the render owner.

use super::{
    FrameError, FrameHost, FrameOutput, FrameWorld, SceneSource, creation::CreationPhase,
    preparation,
};
use crate::present::SurfacePresenter;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use {
    super::{
        FrameSlot,
        creation::Ledger,
        submitted_capture::{Tap, TapSpec},
    },
    crate::{
        contribution::{ExtentResizeJob, SecondaryResize, SecondaryViewSlot},
        present::PresenterInputs,
        synthetic::{CaptureSource, secondary::SecondarySet},
    },
    std::sync::atomic::{AtomicBool, Ordering},
};

/// Detached preparation for a new render and output extent. The inputs
/// retain handles to the current device's pipelines and extent-independent
/// resources, and own no world, queue submission state or surface.
#[cfg(not(target_arch = "wasm32"))]
pub struct ExtentPrepareInputs {
    extent: [u32; 2],
    output: Option<FrameOutput>,
    format: wgpu::TextureFormat,
    device: wgpu::Device,
    queue: wgpu::Queue,
    creations: Ledger,
    targets: preparation::TargetPreparation,
    presenter: PresenterInputs,
    owner: Arc<()>,
    generation: u64,
    source: CaptureSource,
    capture: Option<TapSpec>,
    capture_owner: Option<Arc<()>>,
    contribution: Option<(Option<Vec<[u32; 2]>>, ExtentResizeJob)>,
}

/// A fully bound generation that can be taken after the surface configures.
#[cfg(not(target_arch = "wasm32"))]
pub struct PreparedExtent {
    capture: Option<Tap>,
    capture_owner: Option<Arc<()>>,
    contribution: Option<(Option<SecondarySet>, SecondaryResize)>,
    extent: [u32; 2],
    output: Option<FrameOutput>,
    slots: Vec<FrameSlot>,
    presenter: SurfacePresenter,
    owner: Arc<()>,
    generation: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl ExtentPrepareInputs {
    /// Build entirely on the preparation thread. Cancellation discards the
    /// detached resources there while the host may keep presenting.
    /// # Errors
    /// Returns a preparation, allocation or validation fault for this request.
    pub fn build(mut self, cancel: &AtomicBool) -> Result<Option<PreparedExtent>, FrameError> {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let _region = self
            .creations
            .region(CreationPhase::GenerationBuild, "prepare scene extent");
        let allocation = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = (|| {
            let contribution = self
                .contribution
                .map(|(extents, job)| self.targets.resize_contribution(extents.as_deref(), job))
                .transpose()?;
            let presenter = self
                .presenter
                .prepare_format(self.extent, self.extent, self.format)
                .map_err(|error| FrameError::gpu("scene presenter extent", error))?
                .with_whole(self.output.is_some_and(|output| output.always_whole()));
            self.targets = self.targets.shown_on((&presenter).into());
            let mut slots = self.targets.prepare_slots(
                &self.queue,
                self.extent,
                self.source,
                Some(cancel),
                None,
            )?;
            if cancel.load(Ordering::Acquire) {
                return Ok(None);
            }
            self.targets.bind_presenter(&mut slots, &presenter)?;
            let capture = self
                .capture
                .map(|spec| {
                    let source = spec.source_for_format(Some(self.format));
                    let extent = super::submitted_capture::capture_extent(
                        source,
                        &slots[0].target,
                        Some(&presenter),
                    );
                    Tap::prepare_extent(spec, self.format, self.generation, extent)
                })
                .transpose()?;
            Ok(Some(PreparedExtent {
                capture,
                capture_owner: self.capture_owner,
                contribution,
                extent: self.extent,
                output: self.output,
                slots,
                presenter,
                owner: self.owner,
                generation: self.generation,
            }))
        })();
        let validation_error = pollster::block_on(validation.pop());
        let allocation_error = pollster::block_on(allocation.pop());
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        if let Some(error) = validation_error.or(allocation_error) {
            return Err(FrameError::gpu("extent preparation", error));
        }
        result
    }
}

/// Resource and camera state of one encoded frame, without GPU readback.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameExtent {
    /// Depth, scene, motion and output resource dimensions.
    pub attachments: [[u32; 2]; 4],
    /// Unique graph textures per slot, including fixed-size shadow maps.
    pub target_textures: u32,
    /// Unpadded texture bytes per slot, excluding driver padding and buffers.
    pub target_bytes: u64,
    /// Matrix packed for the scene's vertex shader, column major.
    pub view_projection: [[f32; 4]; 4],
    /// Previous unjittered matrix, from the same submitted state used for packing.
    pub previous_view_projection: [[f32; 4]; 4],
    /// Presenter source grid.
    pub source: [u32; 2],
    /// Presenter destination grid.
    pub destination: [u32; 2],
    /// Viewport actually selected by the presentation recorder.
    pub viewport: [u32; 4],
    /// Forward-pass viewport and scissor, which share the same pixel rectangle.
    pub forward_rect: [u32; 4],
    /// The reconstruction provider's actual output texture, if enabled.
    pub reconstruction: Option<[u32; 2]>,
    /// Output grid in the prepared history validity key.
    pub history: Option<[u32; 2]>,
    /// Submission that this encoded token will receive on success.
    pub submission: u64,
    /// Presenter/target transition identity, stable between resizes.
    pub revision: u64,
}

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Resolved output policy for the installed generation.
    #[must_use]
    pub fn frame_output(&self) -> FrameOutput {
        self.surface_output_policy.unwrap_or_else(|| {
            FrameOutput::native(
                self.presenter
                    .as_ref()
                    .map_or(self.render_extent, SurfacePresenter::extent),
            )
        })
    }

    /// Bind the policy of a surface already installed at attach or device recovery.
    /// # Errors
    /// Refuses a request that does not match the installed surface and device.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_surface_output(&mut self, request: super::ExtentRequest) -> Result<(), FrameError> {
        // An empty window has no presentable policy. Device recovery can
        // prepare a placeholder surface until the window is restored.
        if request.extent.contains(&0) {
            self.surface_output_policy = None;
            return Ok(());
        }
        if request.device != self.generation
            || !self.presenter.as_ref().is_some_and(|presenter| {
                let profile = presenter.profile();
                profile.format == request.format && profile.extent == request.output_extent()
            })
        {
            return Err(FrameError::InvalidState(
                "output policy does not match installed surface",
            ));
        }
        self.surface_output_policy = Some(request.output());
        Ok(())
    }

    /// Retain the preparation inputs for the current scene and device.
    /// # Errors
    /// Refuses a host without a presenter.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn extent_prepare_inputs(
        &self,
        extent: [u32; 2],
    ) -> Result<ExtentPrepareInputs, FrameError> {
        let presenter = self
            .presenter
            .as_ref()
            .ok_or(FrameError::InvalidState("host has no surface presenter"))?;
        self.extent_prepare_inputs_for_format(extent, presenter.profile().format)
    }

    /// Retain detached preparation inputs for a platform generation request.
    /// # Errors
    /// Refuses a host without a compatible presenter.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn extent_prepare_request(
        &self,
        request: super::ExtentRequest,
    ) -> Result<ExtentPrepareInputs, FrameError> {
        let mut inputs =
            self.extent_prepare_inputs_for_format(request.output_extent(), request.format)?;
        inputs.output = Some(request.output());
        Ok(inputs)
    }

    /// Retain detached preparation inputs for an extent and an optional EDR upgrade.
    /// # Errors
    /// Refuses a host without a compatible presenter.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn extent_prepare_inputs_for_format(
        &self,
        extent: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> Result<ExtentPrepareInputs, FrameError> {
        let presenter = self
            .presenter
            .as_ref()
            .ok_or(FrameError::InvalidState("host has no surface presenter"))?;
        if format != presenter.profile().format && format != wgpu::TextureFormat::Rgba16Float {
            return Err(FrameError::InvalidState(
                "incompatible display mode transition",
            ));
        }
        let mut replacement = None;
        if let (Some(scene), Some(contribution)) = (self.prepared.three_d(), &self.contribution) {
            let slots = contribution.secondary_view_slots();
            SecondaryViewSlot::validate(&slots, extent, self.prepared.capabilities().limits())
                .map_err(FrameError::SecondaryView)?;
            let extents: Vec<_> = slots.iter().map(|slot| slot.extent(extent)).collect();
            let resize_secondary = extents.iter().copied().ne(scene.secondary_extents());
            if contribution.needs_render_capacity(extent) {
                let job = contribution
                    .extent_resize_job(extent, resize_secondary)?
                    .ok_or(FrameError::InvalidState(
                        "missing contribution extent resize job",
                    ))?;
                replacement = Some((resize_secondary.then_some(extents), job));
            } else if resize_secondary {
                // A secondary-only resize keeps the original admission rules,
                // including a list whose members have no private replacements.
                let secondary =
                    contribution
                        .secondary_resize_job()?
                        .ok_or(FrameError::InvalidState(
                            "missing secondary view resize job",
                        ))?;
                let job: ExtentResizeJob = Box::new(move |views| {
                    secondary(
                        views.ok_or(FrameError::InvalidState("missing resized secondary views"))?,
                    )
                });
                replacement = Some((Some(extents), job));
            }
        }
        Ok(ExtentPrepareInputs {
            extent,
            output: None,
            format,
            device: self.device.clone(),
            queue: self.queue.clone(),
            creations: self.creations.clone(),
            targets: preparation::TargetPreparation::new(&self.prepared),
            presenter: presenter.inputs(),
            owner: Arc::clone(&self.visual_owner),
            generation: self.generation,
            source: if self.scene_kind() == super::SceneKind::TwoD {
                self.sprite_capture_source_for_format(format)
            } else {
                self.slots[0].target.capture_source()
            },
            capture: self
                .submitted_capture
                .as_ref()
                .and_then(|tap| tap.spec_for_generation(self.generation)),
            capture_owner: self.submitted_capture.as_ref().map(Tap::owner),
            contribution: replacement,
        })
    }

    /// Validate a finished generation before the platform enters configure.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn admits_extent(&self, candidate: &PreparedExtent) -> bool {
        candidate.generation == self.generation
            && Arc::ptr_eq(&self.visual_owner, &candidate.owner)
            && match (&self.submitted_capture, &candidate.capture_owner) {
                (Some(tap), Some(owner)) => tap.owns(owner),
                (None, None) => true,
                _ => false,
            }
    }

    /// Take a generation after the matching configure succeeds. The old
    /// ring remains alive until its submission and timestamp work is collected.
    /// Returns false for a stale device or scene preparation.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn publish_extent(&mut self, candidate: PreparedExtent) -> bool {
        self.take_extent(candidate, true)
    }

    /// Adverse control for the generation transition proof. At the same output
    /// grid, carry both the old reconstruction textures and submitted history
    /// state into the replacement generation.
    #[doc(hidden)]
    #[cfg(all(target_os = "macos", feature = "creation-counters"))]
    pub fn publish_extent_keeping_history_for_test(
        &mut self,
        mut candidate: PreparedExtent,
    ) -> bool {
        if candidate.extent != self.render_extent || !self.admits_extent(&candidate) {
            return false;
        }
        if let Some(prepared) = self.prepared.three_d() {
            let inputs = prepared.target_inputs();
            for slot in &mut candidate.slots {
                slot.target
                    .share_view_history(&inputs, &self.slots[0].target);
            }
        }
        self.take_extent(candidate, false)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn take_extent(&mut self, candidate: PreparedExtent, reset_history: bool) -> bool {
        if !self.admits_extent(&candidate) {
            return false;
        }
        let previous = std::mem::replace(&mut self.slots, candidate.slots);
        self.retired_slots
            .extend(previous.into_iter().filter(FrameSlot::is_pending));
        self.presenter = Some(candidate.presenter);
        self.surface_output_policy = candidate.output;
        if let Some((views, replacement)) = candidate.contribution {
            if let Some(views) = views {
                self.prepared.publish_secondary_extent(views);
            }
            let contribution = self
                .contribution
                .as_deref_mut()
                .expect("extent contribution owner");
            let graph = replacement.publish(contribution);
            let owners = crate::timing::ContributionOwners::of(contribution, &graph);
            self.prepared.set_contribution_owners(owners);
            self.prepared.set_effect_graph(graph);
        }
        self.switch_capture_extent(candidate.capture);
        self.render_extent = candidate.extent;
        self.presenter_generation += 1;
        self.visual_owner = Arc::new(());
        if reset_history {
            self.reset_replacement_history();
        }
        true
    }

    /// Change the scene grid and surface together between completed frames.
    /// Zero extents and occupied slots defer with `false`. Retry with the latest
    /// extent after normal completion polling. Identical extents reuse resources.
    /// Camera policy, content, world and device remain owned by this host.
    /// # Errors
    /// Refuses an absent presenter, invalid extent or failed preparation before
    /// publishing either targets or presenter. The prior grid remains coherent.
    pub fn resize_scene_surface(&mut self, extent: [u32; 2]) -> Result<bool, FrameError> {
        self.resize_scene_surface_if(extent, || true)
    }

    /// As [`Self::resize_scene_surface`], with a platform epoch check immediately
    /// before publication. Stale preparations drop without changing the host.
    /// # Errors
    /// Returns the same preparation faults as [`Self::resize_scene_surface`].
    pub fn resize_scene_surface_if(
        &mut self,
        extent: [u32; 2],
        current: impl FnOnce() -> bool,
    ) -> Result<bool, FrameError> {
        if extent.contains(&0) {
            return Ok(false);
        }
        let presenter = self
            .presenter
            .as_ref()
            .ok_or(FrameError::InvalidState("host has no surface presenter"))?;
        if extent == self.render_extent && extent == presenter.extent() {
            return Ok(true);
        }
        if self.pending_frames() != 0 {
            return Ok(false);
        }
        let _region = self
            .creations
            .region(CreationPhase::Transition, "resize-scene-surface");
        #[cfg(not(target_arch = "wasm32"))]
        if self.prepared.traces() && self.prepared.secondary_view_count() != 0 {
            let presenter = presenter
                .refit(extent, extent)
                .map_err(|error| FrameError::gpu("scene presenter resize", error))?;
            let capabilities = self.prepared.capabilities().clone();
            let queue = self.queue.clone();
            let frame = self.replacement_frame(extent, self.visual_lighting)?;
            let staged = self.stage_attached_3d_transition(
                crate::capabilities::RayStructureSelection::Enabled,
                None,
                preparation::TransitionInputs {
                    capabilities: &capabilities,
                    queue: &queue,
                    extent,
                    presenter: Some(&presenter),
                    frame: &frame,
                    exposure: self.prepared.fallback_exposure(),
                },
            )?;
            let contribution_prepared = staged.contribution.is_some();
            if !self.commit_3d_transition(staged, current) {
                return Ok(false);
            }
            self.presenter = Some(presenter);
            self.render_extent = extent;
            self.surface_output_policy = None;
            self.resize_drawable_capture();
            self.presenter_generation += 1;
            self.visual_owner = Arc::new(());
            self.reset_replacement_history();
            if !contribution_prepared {
                self.rebuild_contribution();
            }
            return Ok(true);
        }
        let view = if self.scene_kind() == super::SceneKind::ThreeD {
            Some(
                self.source
                    .scene_view(
                        self.world.source(),
                        self.presentation_alpha(),
                        extent,
                        self.visual_lighting,
                    )?
                    .view,
            )
        } else {
            self.source
                .sprite_view(self.world.source(), self.presentation_alpha(), extent)?
                .clip_scale(extent)
                .map_err(FrameError::Render)?;
            None
        };
        let presenter = presenter
            .refit(extent, extent)
            .map_err(|error| FrameError::gpu("scene presenter resize", error))?;
        let profile = presenter.profile();
        let mut slots = if self.scene_kind() == super::SceneKind::TwoD && self.is_edr() {
            preparation::prepare_capture_slots(
                &self.prepared,
                &self.queue,
                extent,
                (&presenter).into(),
                self.sprite_capture_source_for_format(profile.format),
            )?
        } else {
            preparation::prepare_slots(&self.prepared, &self.queue, extent, (&presenter).into())?
        };
        preparation::bind_presenter(&self.prepared, &mut slots, Some(&presenter))?;
        if !current() {
            return Ok(false);
        }
        self.slots = slots;
        self.presenter = Some(presenter);
        self.render_extent = extent;
        self.surface_output_policy = None;
        self.resize_drawable_capture();
        if let Some(view) = view {
            self.scene.view = view;
        }
        self.presenter_generation += 1;
        self.visual_owner = Arc::new(());
        self.reset_replacement_history();
        if self
            .prepared
            .three_d()
            .is_some_and(|scene| scene.secondary_view_count() != 0)
            || self
                .contribution
                .as_ref()
                .is_some_and(|effect| effect.needs_render_capacity(extent))
        {
            self.rebuild_contribution();
        }
        Ok(true)
    }
}
