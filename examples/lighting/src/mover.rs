//! A moving load and a courtyard lamp. The cargo visit gets poses from the committed
//! body step. The original lighting study travels on the presentation clock.
use super::cargo::{Motion, Pose};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use thrum_render::binding;
use thrum_render::contribution::{
    CasterChanges, CasterTargets, ContributionFrame, ContributionPasses, SceneContribution,
    SceneShadowSurface, SceneSurface, SecondaryShadowCascade, ShadowBounds,
};
#[cfg(not(target_arch = "wasm32"))]
use thrum_render::contribution::{ContributionCandidate, EffectGraph};

struct Prepared {
    main: thrum_render::runtime::RenderPipeline,
    sun: CasterTargets<thrum_render::runtime::RenderPipeline>,
    group: wgpu::BindGroup,
    placement: wgpu::Buffer,
    queue: wgpu::Queue,
}

#[derive(Default)]
pub(super) struct Mover {
    pub(super) distance: Arc<AtomicU32>,
    pub(super) load: Option<Motion>,
    lamp_base: [f32; 3],
    gpu: Option<Prepared>,
    previous: Option<Pose>,
    /// Where the last submitted picture drew the cargo's shadow from.
    cast: Option<(Pose, ShadowBounds)>,
}

impl Mover {
    pub(super) fn new([x, y, z]: [f32; 3]) -> Self {
        Self {
            lamp_base: [x, y - 0.15, z],
            ..Self::default()
        }
    }

    fn prepare(&self, surface: &SceneSurface<'_>) -> Prepared {
        let device = surface.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting mover"),
            entries: &[binding::uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, 0)],
        });
        let placement = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting mover"),
            size: 80,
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
        let sun = if self.load.is_some() {
            CasterTargets::new(surface, |shadow| {
                sun_pipeline(surface.device, shadow, &layout)
            })
        } else {
            CasterTargets::default()
        };
        Prepared {
            main: pipeline(surface, &layout),
            sun,
            group,
            placement,
            queue: surface.queue.clone(),
        }
    }

    fn install(&mut self, gpu: Prepared) {
        self.gpu = Some(gpu);
        self.previous = None;
        self.cast = None;
    }
}

impl SceneContribution for Mover {
    fn pass_owners(
        &self,
        _: thrum_render::timing::ContributedPass,
    ) -> thrum_render::timing::PassOwners {
        thrum_render::timing::PassOwners::system("moving block")
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<ContributionCandidate, thrum_render::runtime::FrameError> {
        let gpu = self.prepare(surface);
        Ok(ContributionCandidate::new(
            self.passes(),
            EffectGraph::default(),
            move |mover: &mut Self| mover.install(gpu),
        ))
    }

    fn rebuild(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        self.install(self.prepare(surface));
        Ok(())
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(gpu) = &self.gpu else { return };
        let now = if let Some(load) = &self.load {
            load.sample(frame.time.display_phase)
        } else {
            let seconds = (frame.time.tick as f32 - 1.0 + frame.time.display_phase).max(0.0)
                * frame.time.tick_duration.as_secs_f32();
            let distance = f32::from_bits(self.distance.load(Ordering::Relaxed));
            Pose::upright([1.6, 0.0, 1.5 + distance * (seconds * 0.45).sin()])
        };
        let previous = self.previous.unwrap_or(now);
        self.previous = Some(now);
        let [x, y, z] = self.lamp_base;
        gpu.queue.write_buffer(
            &gpu.placement,
            0,
            bytemuck::cast_slice(&[
                now.base,
                previous.base,
                now.turn,
                previous.turn,
                [x, y, z, 0.0],
            ]),
        );
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(gpu) = &self.gpu {
            pass.set_pipeline(&gpu.main);
            pass.set_bind_group(2, &gpu.group, &[]);
            let vertices = if self.load.is_some() { 36 } else { 72 };
            pass.draw(0..vertices, 0..1);
        }
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        if !self.gpu.as_ref()?.sun.any() {
            return None;
        }
        let [x, y, z, side] = self.previous?.base;
        let r = side * 0.5 * 3_f32.sqrt();
        ShadowBounds::new([x - r, y - r, z - r], [x + r, y + r, z + r])
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        let (Some(now), Some(bounds)) = (self.previous, self.shadow_bounds()) else {
            return;
        };
        match self.cast {
            Some((was, before)) => changes.moved(before.union(bounds), now.moved(&was)),
            None => changes.replaced(bounds),
        }
    }

    fn submitted(&mut self, _: bool) {
        self.cast = self.previous.zip(self.shadow_bounds());
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.shadow(None, pass);
    }

    fn draw_main_shadow(&self, layer: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.shadow(Some(layer), pass);
    }
}

impl Mover {
    fn shadow(&self, layer: Option<&SecondaryShadowCascade>, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(gpu) = &self.gpu
            && let Some(sun) = gpu.sun.get(layer)
        {
            pass.set_pipeline(sun);
            pass.set_bind_group(1, &gpu.group, &[]);
            pass.draw(0..36, 0..1);
        }
    }
}

fn sun_pipeline(
    device: &thrum_render::runtime::DeviceSite,
    shadow: &SceneShadowSurface<'_>,
    placement: &wgpu::BindGroupLayout,
) -> thrum_render::runtime::RenderPipeline {
    let label = Some("cargo sun caster");
    let source = concat!(
        include_str!("mover_geometry.wgsl"),
        r#"
@group(0) @binding(0) var<uniform> caster_view: mat4x4<f32>;
@group(1) @binding(0) var<uniform> cargo: MoverPlacement;
@vertex fn cargo_shadow(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    return caster_view * vec4(mover_point(mover_corner(vertex), cargo.now, cargo.turn), 1.0);
}
"#
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label,
        bind_group_layouts: &[Some(shadow.view_layout), Some(placement)],
        immediate_size: 0,
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("cargo_shadow"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState {
            unclipped_depth: shadow.unclipped_depth,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: shadow.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}

fn pipeline(
    surface: &SceneSurface<'_>,
    layout: &wgpu::BindGroupLayout,
) -> thrum_render::runtime::RenderPipeline {
    let device = surface.device;
    let source = format!(
        "{}\n{}\n{}",
        surface.shader_source,
        include_str!("mover_geometry.wgsl"),
        include_str!("mover.wgsl")
    );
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
