//! Pipelines as a device site returns them.

use super::DeviceSite;

/// A render pipeline made by [`DeviceSite::render`] or [`DeviceSite::mesh`]. It is wgpu's own type
/// except in a build that [reloads shaders](crate::live_shaders), where it follows its shaders.
#[cfg(not(live_shaders))]
pub type RenderPipeline = wgpu::RenderPipeline;
/// A compute pipeline made by [`DeviceSite::compute`]. It is wgpu's own type except in a build that
/// [reloads shaders](crate::live_shaders), where it follows its shaders.
#[cfg(not(live_shaders))]
pub type ComputePipeline = wgpu::ComputePipeline;
/// A render pipeline made by [`DeviceSite::render`] or [`DeviceSite::mesh`].
#[cfg(live_shaders)]
pub type RenderPipeline = crate::live_shaders::Live<wgpu::RenderPipeline>;
/// A compute pipeline made by [`DeviceSite::compute`].
#[cfg(live_shaders)]
pub type ComputePipeline = crate::live_shaders::Live<wgpu::ComputePipeline>;

impl DeviceSite {
    /// Create a render pipeline, and record it where this build counts creations.
    #[inline]
    pub fn render(&self, desc: &wgpu::RenderPipelineDescriptor<'_>) -> RenderPipeline {
        let pipeline = self.create_render(desc);
        #[cfg(live_shaders)]
        let pipeline = crate::live_shaders::render(self, desc, pipeline);
        pipeline
    }

    /// Create a compute pipeline, and record it where this build counts creations.
    #[inline]
    pub fn compute(&self, desc: &wgpu::ComputePipelineDescriptor<'_>) -> ComputePipeline {
        let pipeline = self.create_compute(desc);
        #[cfg(live_shaders)]
        let pipeline = crate::live_shaders::compute(self, desc, pipeline);
        pipeline
    }

    /// Create a mesh pipeline, and record it where this build counts creations.
    #[inline]
    pub fn mesh(&self, desc: &wgpu::MeshPipelineDescriptor<'_>) -> RenderPipeline {
        let pipeline = self.create_mesh(desc);
        #[cfg(live_shaders)]
        let pipeline = crate::live_shaders::mesh(self, desc, pipeline);
        pipeline
    }
}
