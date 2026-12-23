//! Conservative cloud-in-cell projection of the incident ray grid.
//! All depths share one storage buffer. The render graph sees its producer
//! and each layer consumer, including on an off-cadence refresh.

use super::{
    BORDER_CELLS, FORMAT, HALF_RESOLUTION_START, QUARTER_RESOLUTION_START, RUNGS, SIDE, grid_scale,
    quality,
};
use thrum_render::{
    binding,
    contribution::{EffectAccess, EffectCadence, EffectGraph, EffectPass, SceneSurface},
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
    runtime::DeviceSite,
};

const NAME: &str = "water caustic flux";
const WORKGROUP: u32 = 8;
const BYTES: u64 = (SIDE * SIDE * RUNGS) as u64 * size_of::<u32>() as u64;
const _: () = assert!((SIDE + 8 * BORDER_CELLS).pow(2) <= u32::MAX / 4096);

pub(super) struct Flux {
    energy: wgpu::Buffer,
    clear: thrum_render::runtime::ComputePipeline,
    scatter: thrum_render::runtime::ComputePipeline,
    read: thrum_render::runtime::RenderPipeline,
    compute: wgpu::BindGroup,
    render: wgpu::BindGroup,
}

impl Flux {
    pub(super) fn supported(surface: &SceneSurface<'_>) -> bool {
        surface.limits.max_storage_buffer_binding_size >= BYTES
            && surface.limits.max_buffer_size >= BYTES
            && surface.limits.max_storage_buffers_per_shader_stage >= 2
            && surface
                .downlevel
                .is_none_or(|flags| flags.contains(wgpu::DownlevelFlags::FRAGMENT_STORAGE))
    }

    pub(super) fn new(
        device: &DeviceSite,
        frame: &wgpu::BindGroupLayout,
        rays: &wgpu::Buffer,
    ) -> Self {
        let energy = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(NAME),
            size: BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let stages = wgpu::ShaderStages::COMPUTE;
        let inputs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(NAME),
            entries: &[
                binding::storage(0, stages, true, rays.size()),
                binding::storage(1, stages, false, BYTES),
            ],
        });
        let compute = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(NAME),
            layout: &inputs,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: rays.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: energy.as_entire_binding(),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(NAME),
            bind_group_layouts: &[Some(&inputs), Some(frame)],
            immediate_size: 0,
        });
        let source = format!(
            "const HALF_RESOLUTION_START = {HALF_RESOLUTION_START}u;\nconst QUARTER_RESOLUTION_START = {QUARTER_RESOLUTION_START}u;\n{}",
            concat!(
                include_str!("frame.wgsl"),
                include_str!("rungs.wgsl"),
                include_str!("grid.wgsl"),
                include_str!("flux.wgsl"),
            ),
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(NAME),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = |entry| {
            device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some(NAME),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let (render, read) = reader(device, &energy);
        Self {
            energy,
            clear: pipeline("clear"),
            scatter: pipeline("accumulate"),
            compute,
            render,
            read,
        }
    }

    pub(super) fn declare(&self, graph: &mut EffectGraph, rays: EffectAccess) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: BYTES,
                usage: self.energy.usage(),
            },
            ResourceScope::Persistent {
                owner: 0x6366_6c78,
                epoch: 0,
                initialized: false,
            },
        ));
        let flux = EffectAccess {
            resource,
            range: 0..BYTES,
            kind: AccessKind::StorageWrite,
            view: None,
            history: None,
        };
        graph.passes.push(EffectPass {
            name: NAME.into(),
            cadence: EffectCadence::Skippable,
            async_eligible: false,
            accesses: vec![rays, flux.clone()],
        });
        EffectAccess {
            kind: AccessKind::StorageRead,
            ..flux
        }
    }

    pub(super) fn encode(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &wgpu::BindGroup,
        values: quality::Values,
    ) {
        pass.set_pipeline(&self.clear);
        pass.set_bind_group(0, &self.compute, &[]);
        pass.set_bind_group(1, frame, &[]);
        let groups = SIDE.div_ceil(WORKGROUP);
        pass.dispatch_workgroups(groups, groups, values.rungs);
        pass.set_pipeline(&self.scatter);
        let coarse = grid_scale(values.rungs - 1, values.cell_scale);
        let groups = (SIDE + ((2 * BORDER_CELLS) << coarse)).div_ceil(WORKGROUP);
        pass.dispatch_workgroups(groups, groups, values.rungs);
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, rung: u32) {
        pass.set_pipeline(&self.read);
        pass.set_bind_group(0, &self.render, &[]);
        pass.draw(0..3, rung..rung + 1);
    }

    pub(super) fn bytes(&self) -> u64 {
        self.energy.size()
    }
}

fn reader(
    device: &DeviceSite,
    energy: &wgpu::Buffer,
) -> (wgpu::BindGroup, thrum_render::runtime::RenderPipeline) {
    let inputs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(NAME),
        entries: &[binding::storage(
            0,
            wgpu::ShaderStages::FRAGMENT,
            true,
            BYTES,
        )],
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(NAME),
        layout: &inputs,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: energy.as_entire_binding(),
        }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(NAME),
        bind_group_layouts: &[Some(&inputs)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(NAME),
        source: wgpu::ShaderSource::Wgsl(include_str!("flux_resolve.wgsl").into()),
    });
    let read = device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(NAME),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vertex"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("moment"),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::RED,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    (group, read)
}
