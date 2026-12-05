//! Per-view cascade uniforms reuse the scene's caster pipelines and global
//! caster bounds. The distant height map keeps the main scene's fit.
use super::{
    CASTER_VIEW_RANGE, Cascade, FitInputs, RenderError, SAMPLE_BYTES, SECONDARY_CASCADES,
    SECONDARY_LAYERS, ShadowBounds, ShadowPrepared, SyntheticView,
};

impl ShadowPrepared {
    pub(in crate::synthetic) fn secondary(&self, device: &crate::runtime::DeviceSite) -> Self {
        let cascades = (0..SECONDARY_LAYERS)
            .map(|_| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("secondary Sun caster view"),
                    size: CASTER_VIEW_RANGE,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let view_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("secondary Sun caster view"),
                    layout: &self.view_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                });
                Cascade {
                    buffer,
                    view_group,
                    recording_volume: std::cell::Cell::new(None),
                }
            })
            .collect();
        Self {
            pipeline: self.pipeline.clone(),
            pipeline_two_sided: self.pipeline_two_sided.clone(),
            members: self.members.clone(),
            cascades,
            queue: self.queue.clone(),
            view_layout: self.view_layout.clone(),
            inputs: FitInputs { ..self.inputs },
            fitted: self.fitted.clone(),
            filter_sampler: self.filter_sampler.clone(),
            sample_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("secondary Sun samples"),
                size: SAMPLE_BYTES as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    pub(in crate::synthetic) fn write_secondary(
        &self,
        world: &Self,
        camera: &SyntheticView,
        profile: (u32, f32),
        bounds: Option<ShadowBounds>,
    ) -> Result<[super::Mat4; SECONDARY_LAYERS as usize], RenderError> {
        let bounds = bounds.filter(|bounds| world.inputs.fit(Some(*bounds)).is_ok());
        let inputs = FitInputs {
            camera: super::Vec3::from_array(camera.camera_position()),
            profile: Some(profile),
            ..world.inputs
        };
        let mut fitted = inputs.fit(bounds)?;
        let world_fit = world.inputs.fit(bounds)?;
        fitted.matrices[super::HEIGHT_LAYER] = world_fit.matrices[super::HEIGHT_LAYER];
        fitted.samples.height_view_proj = world_fit.samples.height_view_proj;
        fitted.samples.horizon = world_fit.samples.horizon;
        fitted.samples.profile[3] = SECONDARY_CASCADES as f32;
        let active_drawings =
            SECONDARY_CASCADES + super::outline_count(profile.0, profile.1) * super::OUTLINE_EXTRA;
        let mut drawing_matrices = [super::Mat4::IDENTITY; SECONDARY_LAYERS as usize];
        for (index, cascade) in self
            .cascades
            .iter()
            .take(active_drawings as usize)
            .enumerate()
        {
            let view = fitted.caster_view(index, SECONDARY_CASCADES as usize);
            drawing_matrices[index] = super::Mat4::from_cols_array_2d(&view.light_view_proj);
            self.queue
                .write_buffer(&cascade.buffer, 0, bytemuck::bytes_of(&view));
        }
        self.queue
            .write_buffer(&self.sample_buffer, 0, bytemuck::bytes_of(&fitted.samples));
        Ok(drawing_matrices)
    }
}
