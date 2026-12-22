//! A block that walks the courtyard on the presentation clock, so a capture can show
//! whether the shade it leaves holds without a trail.
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use thrum_render::binding;
#[cfg(not(target_arch = "wasm32"))]
use thrum_render::contribution::{ContributionCandidate, EffectGraph};
use thrum_render::contribution::{
    ContributionFrame, ContributionPasses, SceneContribution, SceneSurface,
};

/// The block's path: along the courtyard's floor at x = 1.6, z = 1.5 +- 4.5.
fn position(seconds: f32, distance: f32) -> [f32; 3] {
    [1.6, 0.0, 1.5 + distance * (seconds * 0.45).sin()]
}

#[derive(Default)]
pub(super) struct Mover {
    pub(super) distance: Arc<AtomicU32>,
    main: Option<wgpu::RenderPipeline>,
    group: Option<(wgpu::BindGroup, wgpu::Buffer)>,
    queue: Option<wgpu::Queue>,
    previous: Option<[f32; 3]>,
}

impl SceneContribution for Mover {
    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<ContributionCandidate, thrum_render::runtime::FrameError> {
        let device = surface.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting mover"),
            entries: &[binding::uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, 0)],
        });
        let placement = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting mover"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting mover"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: placement.as_entire_binding(),
            }],
        });
        let main = pipeline(surface, &layout);
        let queue = surface.queue.clone();
        Ok(ContributionCandidate::new(
            self.passes(),
            EffectGraph::default(),
            move |mover: &mut Self| {
                mover.main = Some(main);
                mover.group = Some((group, placement));
                mover.queue = Some(queue);
                mover.previous = None;
            },
        ))
    }

    fn rebuild(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        let device = surface.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting mover"),
            entries: &[binding::uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, 0)],
        });
        let placement = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting mover"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting mover"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: placement.as_entire_binding(),
            }],
        });
        self.main = Some(pipeline(surface, &layout));
        self.group = Some((group, placement));
        self.queue = Some(surface.queue.clone());
        self.previous = None;
        Ok(())
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let (Some(queue), Some((_, placement))) = (&self.queue, &self.group) else {
            return;
        };
        let seconds = (frame.time.tick as f32 - 1.0 + frame.time.display_phase).max(0.0)
            * frame.time.tick_duration.as_secs_f32();
        let now = position(
            seconds,
            f32::from_bits(self.distance.load(Ordering::Relaxed)),
        );
        let previous = self.previous.unwrap_or(now);
        self.previous = Some(now);
        queue.write_buffer(
            placement,
            0,
            bytemuck::cast_slice(&[
                now[0],
                now[1],
                now[2],
                0.0,
                previous[0],
                previous[1],
                previous[2],
                0.0,
            ]),
        );
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let (Some(pipeline), Some((group, _))) = (&self.main, &self.group) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(2, group, &[]);
            pass.draw(0..72, 0..1);
        }
    }
}

fn pipeline(surface: &SceneSurface<'_>, layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let device = surface.device;
    let source = format!("{}\n{}", surface.shader_source, include_str!("mover.wgsl"));
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("lighting mover"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("lighting mover"),
        bind_group_layouts: &[
            Some(surface.view_layout),
            Some(surface.light_layout),
            Some(layout),
        ],
        immediate_size: 0,
    });
    let targets = surface
        .color_formats
        .iter()
        .map(|&format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        })
        .collect::<Vec<_>>();
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("lighting mover"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("mover_vertex"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: surface.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("mover_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}
