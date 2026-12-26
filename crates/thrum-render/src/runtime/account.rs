//! What a running host can say about itself: what its scene's requests became on this device, what it
//! left out, what it stores and what it has created.

#[cfg(feature = "creation-counters")]
use super::CreationReport;
use super::{
    CullMode, CullingReason, CullingSelection, FrameError, FrameHost, FrameTarget, FrameWorld,
    OffscreenTarget, PreparedRenderer, PreparedSynthetic, RenderError, SceneSource,
};
use crate::{
    atmosphere::ViewVolumeStorage,
    capabilities::{
        AmbientOcclusionSelection, CameraChainSelection, GlobalIlluminationSelection,
        HitRadianceSelection, RayStructureSelection, ReflectionsSelection, ShadowSelection,
    },
    graph::CompiledGraph,
    look::ResolvedLook,
};

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// The camera culling mode the prepared renderer runs; it survives
    /// surface resize and device replacement.
    pub fn camera_culling(&self) -> CullMode {
        self.prepared
            .three_d()
            .map_or(CullMode::Direct, PreparedSynthetic::camera_culling)
    }
    /// Capability decision belonging to the currently published generation.
    pub fn culling_selection(&self) -> CullingSelection {
        self.prepared.three_d().map_or(
            CullingSelection {
                requested: CullMode::Direct,
                resolved: CullMode::Direct,
                reason: CullingReason::NoCameraCulling,
            },
            PreparedSynthetic::culling_selection,
        )
    }

    /// Global illumination selected by the live scene generation: what was
    /// asked, what it resolved to and why.
    #[must_use]
    pub fn global_illumination_selection(&self) -> GlobalIlluminationSelection {
        self.prepared.three_d().map_or_else(
            GlobalIlluminationSelection::default,
            PreparedSynthetic::global_illumination_selection,
        )
    }

    /// Camera chain selection resolved when the prepared 3D scene was created.
    #[must_use]
    pub fn camera_chain_selection(&self) -> CameraChainSelection {
        self.prepared.three_d().map_or_else(
            CameraChainSelection::default,
            PreparedSynthetic::camera_chain_selection,
        )
    }

    /// Screen-space reflections selected by the live scene generation: what was
    /// asked and what it resolved to.
    #[must_use]
    pub fn reflections_selection(&self) -> ReflectionsSelection {
        self.prepared.three_d().map_or_else(
            ReflectionsSelection::default,
            PreparedSynthetic::reflections_selection,
        )
    }

    /// Shadow methods of the Sun and of local lights in the live scene generation.
    #[must_use]
    pub fn shadow_selection(&self) -> ShadowSelection {
        self.prepared.three_d().map_or_else(
            ShadowSelection::default,
            PreparedSynthetic::shadow_selection,
        )
    }

    /// What the live scene generation's rendering requests became on this device, with the
    /// reason for each fallback.
    #[must_use]
    pub fn resolved_look(&self) -> ResolvedLook {
        ResolvedLook {
            recipe: self.device_capabilities().recipe().ok(),
            reconstruction: self.reconstruction(),
            ambient_occlusion: self.ambient_occlusion_selection(),
            global_illumination: self.global_illumination_selection(),
            reflections: self.reflections_selection(),
            shadows: self.shadow_selection(),
            camera_chain: self.camera_chain_selection(),
            refusal: self.ray_refusal.clone(),
        }
    }

    /// Rays traced per frame and GPU bytes held by the probe volume, when active.
    #[must_use]
    pub fn probe_volume_stats(&self) -> Option<(u32, u64)> {
        self.prepared
            .three_d()
            .and_then(PreparedSynthetic::probe_volume_stats)
    }

    /// Ambient occlusion selected by the live scene generation.
    #[must_use]
    pub fn ambient_occlusion_selection(&self) -> AmbientOcclusionSelection {
        self.prepared.three_d().map_or_else(
            AmbientOcclusionSelection::default,
            PreparedSynthetic::ambient_occlusion_selection,
        )
    }

    /// Requested and resolved ray-structure admission of the active 3D scene.
    #[must_use]
    pub fn ray_structure_selection(&self) -> RayStructureSelection {
        self.prepared.three_d().map_or(
            RayStructureSelection::NotRequested,
            PreparedSynthetic::ray_structure_selection,
        )
    }

    /// Requested and resolved radiance-at-a-hit selection of the active 3D scene.
    #[must_use]
    pub fn hit_radiance_selection(&self) -> HitRadianceSelection {
        self.prepared.three_d().map_or_else(
            HitRadianceSelection::default,
            PreparedSynthetic::hit_radiance_selection,
        )
    }

    /// Bytes of Sun visibility history shared by this host's active frame slots.
    #[must_use]
    pub fn sun_penumbra_history_bytes(&self) -> u64 {
        self.slots
            .first()
            .and_then(|slot| slot.target.three_d())
            .map_or(0, OffscreenTarget::sun_penumbra_history_bytes)
    }

    /// Number of optional views skipped because all GPU packet slots were held.
    pub fn dropped_views(&self) -> u64 {
        self.dropped_views
    }

    /// Completed native views discarded after their source or visual generation expired.
    pub fn dropped_stale_views(&self) -> u64 {
        self.dropped_stale_views
    }

    /// Profiler reports discarded by the bounded queue or device replacement.
    /// Replacement includes abandoned pending reports, without claiming GPU
    /// completion. This never changes authoritative ticks.
    pub fn dropped_reports(&self) -> u64 {
        self.dropped_reports
    }

    /// Presentation rows omitted while refreshing an explicit capture.
    pub fn dropped_capture_rows(&self) -> u64 {
        self.dropped_capture_rows
    }

    /// Optional surface views omitted because acquisition or encode was unavailable.
    pub fn dropped_surface(&self) -> u64 {
        self.dropped_surface
    }

    /// Inspect prepared ordinary slot texture storage without allocating GPU objects.
    #[must_use]
    pub fn storage_report(&self) -> String {
        let slots = self
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| format!("slot={index}\n{}", slot.target.storage_report()))
            .collect::<Vec<_>>()
            .join("\n");
        match &self.prepared {
            PreparedRenderer::ThreeD(_) => slots,
            PreparedRenderer::TwoD(scene) => format!("{}\n{slots}", scene.storage_report()),
        }
    }

    /// GPU memory by the part of the engine that made it: the frame targets, the scene's own
    /// meshes, lighting and air, and each contribution. Allocates nothing on the GPU.
    #[must_use]
    pub fn memory(&self) -> Vec<crate::memory::MemoryHeld> {
        let Some(scene) = self.prepared.three_d() else {
            return Vec::new();
        };
        let mut targets = crate::memory::MemoryTally::default();
        for slot in &self.slots {
            if let Some(target) = slot.target.three_d() {
                target.tally(&mut targets);
            }
        }
        if let Some(between) = &self.making_up.by {
            between.tally(&mut targets);
        }
        // MetalFX keeps its history inside the framework.
        let hidden = scene
            .native
            .is_some()
            .then_some("the platform's own reconstruction does not say what it holds");
        let contributed = self
            .contribution
            .as_deref()
            .map_or_default(crate::contribution::SceneContribution::memory);
        crate::memory::join(
            std::iter::once(targets.finish("targets", hidden))
                .chain(scene.memory())
                .chain(contributed),
        )
    }

    /// Resident bytes of the prepared forward wetness texture, when selected.
    #[must_use]
    pub fn wetness_bytes(&self) -> Option<u64> {
        self.prepared.three_d()?.wetness_bytes()
    }

    /// Resident view-volume bytes, when declared by the prepared 3D scene.
    #[must_use]
    pub fn view_volume_storage(&self) -> Option<ViewVolumeStorage> {
        self.prepared.three_d()?.view_volume_storage()
    }

    /// Prepared main 3D forward shader, available for diagnostics.
    #[must_use]
    pub fn scene_shader_source(&self) -> Option<&str> {
        Some(self.prepared.three_d()?.scene_shader_source())
    }
    /// Slots in the latest extracted 2D world's retained back-to-front order.
    /// Frame rows are excluded. A 3D scene has no sprite order.
    #[must_use]
    pub fn sprite_world_order(&self) -> Option<&[u32]> {
        match &self.prepared {
            PreparedRenderer::TwoD(scene) => Some(scene.world_order()),
            PreparedRenderer::ThreeD(_) => None,
        }
    }

    /// Inspect the prepared slot's graph without encoding or allocating GPU work.
    /// # Errors
    /// Refuses a stale target during an incomplete scene transition.
    pub fn scene_graph(&self) -> Result<CompiledGraph, FrameError> {
        self.scene_graph_variant(false)
    }

    /// Inspect the prepared graph with its optional submitted-image copy.
    /// # Errors
    /// Refuses a stale target during a scene transition.
    pub fn scene_graph_variant(&self, capture: bool) -> Result<CompiledGraph, FrameError> {
        if let FrameTarget::TwoD(target) = &self.slots[0].target {
            return Ok(target
                .inspection_plan(capture, self.sprite_sdr_capture_enabled())
                .clone());
        }
        if let Some(graph) = self
            .slots
            .iter()
            .find_map(|slot| self.prepared.graph(&slot.target, capture).ok())
        {
            return Ok(graph);
        }
        // Before the first ordinary submission, a detached residency draw can
        // advance the renderer revision without changing the installed plan.
        // Once frames have submitted, a stale slot may hold a different graph
        // variant, so its preparation identity alone is not enough.
        if self.last_submission().is_none() {
            return self
                .prepared
                .inspect_owned_graph(&self.slots[0].target, capture)
                .map_err(|error| FrameError::gpu("graph inspection", error));
        }
        Err(FrameError::gpu(
            "graph inspection",
            RenderError::StaleTarget,
        ))
    }
    /// Read-only reconstruction witness of the latest submitted frame, before report retirement.
    /// This texture is queue ordered after that frame. With reconstruction enabled, select
    /// [`crate::synthetic::DisplayOverlay::TemporalInputs`] to declare the diagnostic reader.
    #[must_use]
    pub fn submitted_temporal_witness(&self) -> Option<&wgpu::Texture> {
        self.latest_submitted_target()?.temporal_witness()
    }

    /// Queue-ordered depth layers of the latest submitted diagnostic frame.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn submitted_shadow_witness(&self) -> Option<&wgpu::Texture> {
        self.latest_submitted_target()?.shadow_witness()
    }

    /// Raw Sun disc ray results from the newest in-flight submitted frame.
    #[cfg(feature = "creation-counters")]
    #[must_use]
    pub fn submitted_sun_disc_witness(&self) -> Option<&wgpu::Texture> {
        self.latest_submitted_target()?.sun_disc_witness()
    }

    fn latest_submitted_target(&self) -> Option<&OffscreenTarget> {
        self.slots
            .iter()
            .filter_map(|slot| {
                let sample = slot.active_sample().or_else(|| slot.deferred_sample())?;
                Some((sample.submission_order, &slot.target))
            })
            .max_by_key(|(order, _)| *order)
            .and_then(|(_, target)| target.three_d())
    }

    /// Pipeline creation events in this generation, when creation instrumentation is enabled.
    /// A runtime cadence change must leave this count unchanged.
    #[cfg_attr(
        feature = "creation-counters",
        expect(
            clippy::unnecessary_wraps,
            reason = "the same instrumentation API returns None when counters are disabled"
        )
    )]
    #[cfg_attr(
        not(feature = "creation-counters"),
        expect(
            clippy::unused_self,
            reason = "the counters-disabled build preserves the generation instrumentation API without gathering data"
        )
    )]
    pub fn pipeline_creation_count(&self) -> Option<u64> {
        #[cfg(feature = "creation-counters")]
        {
            Some(
                self.creations
                    .report()
                    .pipelines
                    .iter()
                    .map(|row| row.render + row.compute + row.mesh)
                    .sum(),
            )
        }
        #[cfg(not(feature = "creation-counters"))]
        {
            None
        }
    }

    /// GPU object creations on the current device generation by thread and
    /// phase, with any pipeline built in play after readiness. Native-object
    /// sites are reported absent; an uninstrumented backend reports so.
    #[cfg(feature = "creation-counters")]
    pub fn creation_report(&self) -> CreationReport {
        self.creations.report()
    }

    /// Sample live-object deltas through this boundary on the render owner.
    /// Keep this off the frame path; ordinary readers use `creation_report`.
    #[cfg(feature = "creation-counters")]
    pub fn creation_checkpoint(&self) -> CreationReport {
        self.creations.checkpoint()
    }

    /// The final creation report of the device generation the last device
    /// replacement retired, if any.
    #[cfg(feature = "creation-counters")]
    pub fn retired_creation_report(&self) -> Option<&CreationReport> {
        self.retired_creations.as_ref()
    }
}
