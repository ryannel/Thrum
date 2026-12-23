//! One refracted ray per node and caustic grid spacing.
use thrum_render::{
    binding,
    contribution::{EffectAccess, EffectCadence, EffectGraph, EffectPass, SceneSurface},
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

pub(super) const NAME: &str = "water caustic rays";
const GROUP: u32 = 64;
const MAX_GROUPS_PER_ROW: u32 = 1024;

pub(super) struct Rays {
    pub(super) buffer: wgpu::Buffer,
    render: wgpu::BindGroup,
    compute: wgpu::BindGroup,
    field: wgpu::BindGroup,
    pipeline: thrum_render::runtime::ComputePipeline,
}

impl Rays {
    const NODES: [u32; 3] = [545 * 545, 289 * 289, 161 * 161];
    const COUNT: u32 = Self::NODES[0] + Self::NODES[1] + Self::NODES[2];
    pub(super) const BYTES: u64 = Self::COUNT as u64 * size_of::<[f32; 4]>() as u64;

    pub(super) fn render_layout(
        device: &thrum_render::runtime::DeviceSite,
    ) -> thrum_render::runtime::PipelineInput<wgpu::BindGroupLayout> {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(NAME),
            entries: &[binding::storage(40, wgpu::ShaderStages::VERTEX, true, 0)],
        })
    }

    pub(super) fn new(
        surface: &SceneSurface<'_>,
        shader: &wgpu::ShaderModule,
        frame: &wgpu::BindGroupLayout,
        view: &wgpu::BindGroupLayout,
        render: &wgpu::BindGroupLayout,
        (entries, bindings): (&[wgpu::BindGroupLayoutEntry], &[wgpu::BindGroupEntry<'_>]),
    ) -> Result<Self, String> {
        let device = surface.device;
        let size = Self::BYTES;
        if size > surface.limits.max_storage_buffer_binding_size
            || size > surface.limits.max_buffer_size
        {
            return Err("the caustic rays exceed the prepared storage limit".into());
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(NAME),
            size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let group = |slot, layout| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(NAME),
                layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: slot,
                    resource: buffer.as_entire_binding(),
                }],
            })
        };
        let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(NAME),
            entries: &[binding::storage(41, wgpu::ShaderStages::COMPUTE, false, 0)],
        });
        let render = group(40, render);
        let compute = group(41, &compute_layout);
        let field_entries: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry.visibility.contains(wgpu::ShaderStages::VERTEX)
                    && entry.binding < 33
                    && entry.binding != 13
            })
            .map(|entry| wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::COMPUTE,
                ..*entry
            })
            .collect();
        let field_bindings: Vec<_> = bindings
            .iter()
            .filter(|binding| {
                field_entries
                    .iter()
                    .any(|entry| entry.binding == binding.binding)
            })
            .cloned()
            .collect();
        let field_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(NAME),
            entries: &field_entries,
        });
        let field = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(NAME),
            layout: &field_layout,
            entries: &field_bindings,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(NAME),
            bind_group_layouts: &[
                Some(view),
                Some(frame),
                Some(&compute_layout),
                Some(&field_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(NAME),
            layout: Some(&layout),
            module: shader,
            entry_point: Some("prepare_caustic_rays"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Ok(Self {
            buffer,
            render,
            compute,
            field,
            pipeline,
        })
    }

    pub(super) fn declare(&self, graph: &mut EffectGraph, field: &[EffectAccess]) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: self.buffer.size(),
                usage: self.buffer.usage(),
            },
            ResourceScope::Persistent {
                owner: 0x6372_6179,
                epoch: 0,
                initialized: false,
            },
        ));
        let rays = EffectAccess {
            resource,
            range: 0..self.buffer.size(),
            kind: AccessKind::StorageRead,
            view: None,
            history: None,
        };
        let mut accesses = field.to_vec();
        accesses.push(EffectAccess {
            kind: AccessKind::StorageWrite,
            ..rays.clone()
        });
        graph.passes.push(EffectPass {
            name: NAME.into(),
            cadence: EffectCadence::Skippable,
            async_eligible: false,
            accesses,
        });
        rays
    }

    pub(super) fn encode(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &wgpu::BindGroup,
        view: &wgpu::BindGroup,
        offset: u32,
        first: u32,
        last: u32,
    ) {
        let bounds = usize::try_from(first).expect("caustic grid")
            ..=usize::try_from(last).expect("caustic grid");
        let groups = Self::NODES[bounds].iter().sum::<u32>().div_ceil(GROUP);
        let width = groups.min(MAX_GROUPS_PER_ROW);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, view, &[offset]);
        pass.set_bind_group(1, frame, &[]);
        pass.set_bind_group(2, &self.compute, &[]);
        pass.set_bind_group(3, &self.field, &[]);
        pass.dispatch_workgroups(width, groups.div_ceil(width), 1);
    }

    pub(super) fn render(&self) -> &wgpu::BindGroup {
        &self.render
    }

    pub(super) fn bytes(&self) -> u64 {
        self.buffer.size()
    }
}
