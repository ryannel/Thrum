//! Final caustic irradiance at each depth and progressively larger footprints.

use super::{RUNGS, SIDE, mean::Mean};
use thrum_render::{
    binding,
    contribution::{EffectAccess, EffectCadence, EffectGraph, EffectPass},
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
    runtime::DeviceSite,
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const MIPS: u32 = SIDE.ilog2() + 1;
const MEAN_PASSES: u32 = 2;
pub(super) const PASSES: u32 = MIPS + MEAN_PASSES + 1;
const WORKGROUP: u32 = 8;
// Consecutive columns share a scratch texel. The vertical blur has
// identical coefficients and addressing for all four components.
const PACK: u32 = 4;
const _: () = assert!(SIDE.is_multiple_of(PACK));

pub(super) struct Filter {
    pub(super) texture: wgpu::Texture,
    scratch: wgpu::Texture,
    mean: Mean,
    horizontal: thrum_render::runtime::ComputePipeline,
    vertical: thrum_render::runtime::ComputePipeline,
    reduce: thrum_render::runtime::ComputePipeline,
    bindings: Vec<wgpu::BindGroup>,
}

impl Filter {
    pub(super) fn new(
        device: &DeviceSite,
        drawn: &wgpu::Texture,
        frame: &wgpu::BindGroupLayout,
        output: Option<&wgpu::Texture>,
    ) -> Self {
        let texture = output.cloned().unwrap_or_else(|| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("filtered water caustics"),
                size: drawn.size(),
                mip_level_count: MIPS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        });
        let scratch = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water caustic horizontal blur"),
            size: wgpu::Extent3d {
                width: SIDE / PACK,
                ..drawn.size()
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let mean = Mean::new(device, drawn);
        let stages = wgpu::ShaderStages::COMPUTE;
        let dimension = wgpu::TextureViewDimension::D2Array;
        let images = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water caustic filter images"),
            entries: &[
                binding::texture(
                    0,
                    stages,
                    wgpu::TextureSampleType::Float { filterable: true },
                    dimension,
                ),
                binding::sampler(1, stages, wgpu::SamplerBindingType::Filtering),
                binding::storage_texture(
                    2,
                    stages,
                    wgpu::StorageTextureAccess::WriteOnly,
                    FORMAT,
                    dimension,
                ),
                binding::storage(3, stages, true, mean.values.size()),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water caustic filter"),
            bind_group_layouts: &[Some(&images), Some(frame)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water caustic filter"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("rungs.wgsl"),
                    include_str!("frame.wgsl"),
                    include_str!("filter.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = |entry| {
            device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some("water caustic filter"),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bounded caustic filter"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let view = |image: &wgpu::Texture, mip| {
            image.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(dimension),
                base_mip_level: mip,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let bind = |input: wgpu::TextureView, output: wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("water caustic filter images"),
                layout: &images,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&input),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&output),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: mean.values.as_entire_binding(),
                    },
                ],
            })
        };
        let mut bindings = vec![
            bind(view(drawn, 0), view(&scratch, 0)),
            bind(view(&scratch, 0), view(&texture, 0)),
        ];
        bindings.extend((1..MIPS).map(|mip| bind(view(&texture, mip - 1), view(&texture, mip))));
        Self {
            texture,
            scratch,
            mean,
            horizontal: pipeline("blur_horizontal"),
            vertical: pipeline("blur_vertical"),
            reduce: pipeline("reduce"),
            bindings,
        }
    }

    pub(super) fn declare(&self, graph: &mut EffectGraph, drawn: usize) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::of_texture(&self.texture),
            ResourceScope::Persistent {
                owner: 0x6361_7566,
                epoch: 0,
                initialized: false,
            },
        ));
        let scratch = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::of_texture(&self.scratch),
            ResourceScope::Persistent {
                owner: 0x6361_7568,
                epoch: 0,
                initialized: false,
            },
        ));
        let access = |resource, mip, kind| EffectAccess {
            resource,
            range: u64::from(mip * RUNGS)..u64::from((mip + 1) * RUNGS),
            kind,
            view: Some(wgpu::TextureViewDimension::D2Array),
            history: None,
        };
        let first = graph.passes.len();
        let means = self
            .mean
            .declare(graph, access(drawn, 0, AccessKind::SampledRead));
        graph.passes.push(EffectPass {
            name: "blur water caustics horizontally".into(),
            cadence: EffectCadence::Skippable,
            async_eligible: false,
            accesses: vec![
                access(drawn, 0, AccessKind::SampledRead),
                access(scratch, 0, AccessKind::StorageWrite),
            ],
        });
        for mip in 0..MIPS {
            let input = if mip == 0 {
                (scratch, 0)
            } else {
                (resource, mip - 1)
            };
            let mut accesses = vec![
                access(input.0, input.1, AccessKind::SampledRead),
                access(resource, mip, AccessKind::StorageWrite),
            ];
            if mip == 0 {
                accesses.push(means.clone());
            }
            graph.passes.push(EffectPass {
                name: if mip == 0 {
                    "blur water caustics".into()
                } else {
                    format!("water caustic mip {mip}")
                },
                cadence: EffectCadence::Skippable,
                async_eligible: false,
                accesses,
            });
        }
        graph.chain_from(first);
        EffectAccess {
            resource,
            range: 0..u64::from(MIPS * RUNGS),
            kind: AccessKind::SampledRead,
            view: Some(wgpu::TextureViewDimension::D2Array),
            history: None,
        }
    }

    pub(super) fn encode(
        &self,
        step: u32,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &wgpu::BindGroup,
        rungs: u32,
    ) {
        if step < MEAN_PASSES {
            self.mean.encode(step, pass, rungs);
            return;
        }
        let filter_step = step - MEAN_PASSES;
        let pipeline = match filter_step {
            0 => &self.horizontal,
            1 => &self.vertical,
            _ => &self.reduce,
        };
        let mip = filter_step.saturating_sub(1);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bindings[filter_step as usize], &[]);
        pass.set_bind_group(1, frame, &[]);
        let groups = (SIDE >> mip).div_ceil(WORKGROUP);
        let width = if filter_step < 2 {
            SIDE / PACK
        } else {
            SIDE >> mip
        };
        pass.dispatch_workgroups(width.div_ceil(WORKGROUP), groups, rungs);
    }

    pub(super) fn bytes(&self) -> u64 {
        (0..MIPS)
            .map(|mip| u64::from(SIDE >> mip).pow(2))
            .sum::<u64>()
            * u64::from(RUNGS)
            * 8
            + u64::from(SIDE / PACK) * u64::from(SIDE) * u64::from(RUNGS) * 8
            + self.mean.bytes()
    }
}
