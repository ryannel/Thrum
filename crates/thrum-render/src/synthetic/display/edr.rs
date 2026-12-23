//! Prepare and record the float present pass with the display headroom uniform.
use crate::{
    binding,
    graph::{CompiledPass, GraphColorAttachment},
    present::{PresentationBinding, SurfacePresenter},
    runtime::DeviceSite,
    synthetic::RenderError,
    timing::GpuTimings,
};
use wgpu::util::DeviceExt as _;

pub(crate) type Input<'a> = (u64, &'a wgpu::BindGroup, Option<&'a wgpu::RenderBundle>);

/// Prepared with the SDR stage so a display mode change needs no compilation.
#[derive(Clone)]
pub(crate) struct EdrTone {
    pipeline: crate::runtime::RenderPipeline,
    settings: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl EdrTone {
    pub(super) fn prepare_draw(
        &self,
        device: &wgpu::Device,
        input: &wgpu::BindGroup,
    ) -> wgpu::RenderBundle {
        crate::command_recording::fullscreen_bundle(
            device,
            "EDR tone draw",
            &[Some(wgpu::TextureFormat::Rgba16Float)],
            None,
            &self.pipeline,
            &[input, &self.group],
        )
    }

    pub(super) fn prepare(
        device: &DeviceSite,
        shader: &wgpu::ShaderModule,
        inputs: &wgpu::BindGroupLayout,
        vertex: &str,
        fragment: &str,
    ) -> Self {
        let label = Some("extended dynamic range present");
        let settings = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label,
            contents: bytemuck::cast_slice(&[1.0_f32; 2]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
        });
        let settings_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &[binding::uniform(0, wgpu::ShaderStages::FRAGMENT, 8)],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &settings_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: settings.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(inputs), Some(&settings_layout)],
            immediate_size: 0,
        });
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vertex),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba16Float.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            settings,
            group,
        }
    }

    pub(crate) fn write_headroom(&self, queue: &wgpu::Queue, headroom: f32) {
        let nearest = half::f16::from_f32(headroom);
        let limit = if nearest.to_f32() > headroom {
            half::f16::from_bits(nearest.to_bits() - 1)
        } else {
            nearest
        };
        queue.write_buffer(
            &self.settings,
            0,
            bytemuck::cast_slice(&[headroom, limit.to_f32()]),
        );
    }

    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        compiled: &CompiledPass,
        input: Input<'_>,
        output: GraphColorAttachment<'_>,
        timings: Option<&mut GpuTimings>,
        (presenter, binding): (&SurfacePresenter, &PresentationBinding),
        overlay: Option<&crate::sprite::interface::PreparedInterface>,
    ) -> Result<(), RenderError> {
        if output.view.texture().format() != wgpu::TextureFormat::Rgba16Float {
            return Err(RenderError::TargetExtent);
        }
        let (generation, group, draw) = input;
        let owners = timings.as_ref().and_then(|_| {
            overlay.map(|_| {
                crate::timing::PassOwners::of([
                    crate::timing::INTERFACE_SYSTEM,
                    crate::timing::RENDERER_SYSTEM,
                ])
            })
        });
        let mut pass = compiled
            .begin_render_with_owners(
                encoder,
                [Some(output)],
                None,
                generation,
                timings,
                owners.as_ref(),
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        presenter.set_viewport(&mut pass, binding);
        crate::command_recording::draw_fullscreen(
            &mut pass,
            &self.pipeline,
            &[group, &self.group],
            draw,
        );
        if let Some(overlay) = overlay {
            overlay.draw_float(&mut pass, presenter.profile().extent);
        }
        Ok(())
    }
}
