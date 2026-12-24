//! Per-view cascade uniforms reuse the scene's caster pipelines and global
//! caster bounds. The distant height map keeps the main scene's fit.
use std::sync::{Arc, Mutex};

use super::kept::{Kept, Patch};
use super::{
    CASTER_VIEW_RANGE, Cascade, FitInputs, RenderError, SAMPLE_BYTES, SECONDARY_CASCADES,
    SECONDARY_LAYERS, ShadowBounds, ShadowPrepared, ShadowTarget, SyntheticView,
};

impl ShadowPrepared {
    pub(in crate::synthetic) fn secondary(
        &self,
        device: &crate::runtime::DeviceSite,
        maps: ShadowTarget,
    ) -> Self {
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
                Cascade { buffer, view_group }
            })
            .collect();
        Self {
            store: self.store,
            pipelines: self.pipelines.clone(),
            cut: None,
            blank: self.blank.clone(),
            member_layout: self.member_layout.clone(),
            cascades,
            refracted: None,
            queue: self.queue.clone(),
            view_layout: self.view_layout.clone(),
            inputs: FitInputs {
                refraction: None,
                ..self.inputs
            },
            maps,
            // A view is drawn whole each time it is drawn.
            kept: Arc::new(Mutex::new(Kept::new(&[], None))),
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

    /// Upload a view's own maps, and give each drawing's matrix with the part of the map it draws.
    pub(in crate::synthetic) fn write_secondary(
        &self,
        world: &Self,
        camera: &SyntheticView,
        profile: (u32, f32),
        bounds: Option<ShadowBounds>,
    ) -> Result<[(super::Mat4, Patch); SECONDARY_LAYERS as usize], RenderError> {
        let world = world.inputs();
        let bounds = bounds.filter(|bounds| world.fit(Some(*bounds)).is_ok());
        let mut fitted = world.for_secondary(camera, profile).fit(bounds)?;
        let world_fit = world.fit(bounds)?;
        fitted.matrices[super::HEIGHT_LAYER] = world_fit.matrices[super::HEIGHT_LAYER];
        fitted.samples.height_view_proj = world_fit.samples.height_view_proj;
        fitted.samples.horizon = world_fit.samples.horizon;
        fitted.samples.profile[3] = SECONDARY_CASCADES as f32;
        let active_drawings =
            SECONDARY_CASCADES + super::outline_count(profile.0, profile.1) * super::OUTLINE_EXTRA;
        let mut drawings = [(super::Mat4::IDENTITY, Patch::WHOLE); SECONDARY_LAYERS as usize];
        for (index, drawing) in self
            .cascades
            .iter()
            .take(active_drawings as usize)
            .enumerate()
        {
            let mut view = fitted.caster_view(index, SECONDARY_CASCADES as usize);
            let matrix = super::Mat4::from_cols_array_2d(&view.light_view_proj);
            // No later picture reads it, so nothing waits round the part that this one does.
            let (cascade, _) = super::layer_sample(index, SECONDARY_CASCADES as usize);
            let part = fitted.read_part(fitted.matrices[cascade]);
            view.drawn_part = part.corners();
            drawings[index] = (matrix, part);
            self.queue
                .write_buffer(&drawing.buffer, 0, bytemuck::bytes_of(&view));
        }
        self.queue
            .write_buffer(&self.sample_buffer, 0, bytemuck::bytes_of(&fitted.samples));
        Ok(drawings)
    }
}
