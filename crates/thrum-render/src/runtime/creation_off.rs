//! Default build: the proof counters' call sites compile to direct wgpu calls.
//! Enable the `creation-counters` feature for the diagnostic in `creation.rs`.

/// The pipeline creation authority of one device generation. In default
/// builds [`render`](Self::render) and [`compute`](Self::compute) call
/// wgpu directly unless the Mac launch selects offline Metal stages.
#[derive(Clone, Debug)]
pub struct DeviceSite(
    wgpu::Device,
    #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
    Option<std::sync::Arc<crate::capabilities::metallib::PipelinePreparation>>,
);

impl DeviceSite {
    #[inline]
    pub(crate) fn mint(device: &wgpu::Device, _generation: u64) -> Self {
        Self(
            device.clone(),
            #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
            None,
        )
    }

    /// A site for a raw device. Identical to a minted one in default builds.
    #[inline]
    #[must_use]
    pub fn untracked(device: wgpu::Device) -> Self {
        Self(
            device,
            #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
            None,
        )
    }

    #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
    pub(crate) fn set_metal_preparation(
        &mut self,
        preparation: Option<crate::capabilities::metallib::PipelinePreparation>,
    ) {
        self.1 = preparation.map(std::sync::Arc::new);
    }

    #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
    pub(crate) fn metal_preparation(
        &self,
    ) -> Option<&crate::capabilities::metallib::PipelinePreparation> {
        self.1.as_deref()
    }

    /// `create_render_pipeline`.
    #[inline]
    pub fn render(&self, desc: &wgpu::RenderPipelineDescriptor<'_>) -> wgpu::RenderPipeline {
        let create = || self.0.create_render_pipeline(desc);
        #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
        if let Some(metal) = &self.1 {
            return metal.render(&self.0, desc, |desc| self.0.create_render_pipeline(desc));
        }
        create()
    }

    /// `create_compute_pipeline`.
    #[inline]
    pub fn compute(&self, desc: &wgpu::ComputePipelineDescriptor<'_>) -> wgpu::ComputePipeline {
        let create = || self.0.create_compute_pipeline(desc);
        #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
        if let Some(metal) = &self.1 {
            return metal.compute(&self.0, desc, |desc| self.0.create_compute_pipeline(desc));
        }
        create()
    }

    /// `create_mesh_pipeline` when diagnostics are disabled.
    pub fn mesh(&self, desc: &wgpu::MeshPipelineDescriptor<'_>) -> wgpu::RenderPipeline {
        let create = || self.0.create_mesh_pipeline(desc);
        #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
        if let Some(metal) = &self.1 {
            return metal.mesh(&self.0, desc, |desc| self.0.create_mesh_pipeline(desc));
        }
        create()
    }

    #[cfg(all(target_os = "macos", feature = "pinned-metal"))]
    pub(crate) fn pipeline_worker_scope(&self) -> Option<(CreationPhase, &'static str)> {
        self.1
            .as_ref()?
            .parallel()
            .then_some((CreationPhase::Build, "pipeline preparation"))
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub(crate) fn native_prepared(&self, _counted: bool, _elapsed: std::time::Duration) {
        let _ = &self.0;
    }

    /// Declare a transition on the calling thread. Nothing in default builds.
    #[inline]
    #[expect(
        clippy::unused_self,
        reason = "mirrors the tracked site's transition call"
    )]
    pub fn transition(&self, _label: &'static str) -> CreationRegion {
        CreationRegion
    }

    #[inline]
    #[expect(
        clippy::unused_self,
        reason = "mirrors the tracked site's ledger handle"
    )]
    pub(crate) fn ledger(&self) -> Ledger {
        Ledger
    }
}

impl std::ops::Deref for DeviceSite {
    type Target = wgpu::Device;

    #[inline]
    fn deref(&self) -> &wgpu::Device {
        &self.0
    }
}

/// Phase of an observation window.
#[derive(Clone, Copy)]
pub(crate) enum CreationPhase {
    Build,
    Transition,
    Recovery,
    #[cfg(not(target_arch = "wasm32"))]
    GenerationBuild,
}

/// No ledger: holds no device, lock or report.
#[derive(Clone)]
pub(crate) struct Ledger;

impl Drop for Ledger {
    fn drop(&mut self) {}
}

/// No region.
#[must_use = "the region closes when dropped"]
pub struct CreationRegion;

impl Drop for CreationRegion {
    fn drop(&mut self) {}
}

/// No detached handle.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Detached;

impl Ledger {
    #[inline]
    #[expect(clippy::unused_self, reason = "mirrors the tracked region call")]
    pub(crate) fn region(&self, _phase: CreationPhase, _label: &'static str) -> CreationRegion {
        CreationRegion
    }

    #[inline]
    #[expect(
        clippy::unused_self,
        reason = "mirrors the tracked ledger's readiness call"
    )]
    pub(crate) fn ready(&self) {}

    #[inline]
    #[expect(
        clippy::unused_self,
        reason = "mirrors the tracked ledger's per-frame call"
    )]
    pub(crate) fn frame(&self) {}

    #[cfg(not(target_arch = "wasm32"))]
    #[inline]
    #[expect(
        clippy::unused_self,
        reason = "mirrors the tracked ledger's detach call"
    )]
    pub(crate) fn detach(&self) -> Detached {
        Detached
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Detached {
    #[inline]
    #[expect(clippy::unused_self, reason = "mirrors the tracked region call")]
    pub(crate) fn region(&self, _phase: CreationPhase, _label: &'static str) -> CreationRegion {
        CreationRegion
    }
}
