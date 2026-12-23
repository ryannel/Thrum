//! The sky's mip chain and the few-tap filter that reads it for levels 1 to 6.

use super::{CUBE_SIZE, MIP_COUNT, ReflectionPrepared, SAMPLE_BYTES, texture};
use crate::binding;
use crate::error::RenderError;
use crate::shaders::{Shader, wgsl};

pub(super) const WORKGROUP_EDGE: u32 = 8;

#[derive(Clone)]
pub(super) struct ReflectionChain {
    texture: wgpu::Texture,
    build_pipeline: wgpu::ComputePipeline,
    build_groups: [wgpu::BindGroup; MIP_COUNT as usize],
    filter_pipeline: wgpu::ComputePipeline,
    filter_groups: [wgpu::BindGroup; MIP_COUNT as usize - 1],
}

impl ReflectionChain {
    pub(super) fn new(
        device: &crate::runtime::DeviceSite,
        reflection: &ReflectionPrepared,
        tags: Option<&wgpu::Buffer>,
    ) -> Self {
        let chain = texture(device, "atmosphere sky mip chain", CUBE_SIZE, 6, MIP_COUNT);
        let level = |texture: &wgpu::Texture, mip| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: mip,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let mips = || 0..MIP_COUNT;
        let (build_pipeline, build_layout) = pipeline(
            device,
            "atmosphere sky mip chain",
            "chain_main",
            Shader::AtmosphereReflectionChain,
            &build_bindings(),
        );
        let build_groups = groups(mips().map(|mip| {
            let input = if mip == 0 {
                level(&reflection.cube, 0)
            } else {
                level(&chain, mip - 1)
            };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere sky mip chain level"),
                layout: &build_layout,
                entries: &[view(0, &input), view(1, &level(&chain, mip))],
            })
        }));
        let (filter_pipeline, filter_layout) = pipeline(
            device,
            "atmosphere filtered specular prefilter",
            "filter_main",
            if tags.is_some() {
                Shader::AtmosphereOverlayReflectionFilter
            } else {
                Shader::AtmosphereReflectionFilter
            },
            &filter_bindings(tags.is_some()),
        );
        let source = chain.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let filter_groups = groups(mips().skip(1).map(|mip| {
            let output = level(&reflection.cube, mip);
            let entries = [
                view(0, &source),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&reflection.sampler),
                },
                view(2, &output),
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: reflection.samples.as_entire_binding(),
                },
            ]
            .into_iter()
            .chain(tags.map(|tags| wgpu::BindGroupEntry {
                binding: 4,
                resource: tags.as_entire_binding(),
            }))
            .collect::<Vec<_>>();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere filtered specular mip"),
                layout: &filter_layout,
                entries: &entries,
            })
        }));
        Self {
            texture: chain,
            build_pipeline,
            build_groups,
            filter_pipeline,
            filter_groups,
        }
    }

    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Reduce level 0 to the chain. Recorded in level 0's own pass, so the chain
    /// always holds the sky that level last published.
    pub(super) fn build(&self, pass: &mut wgpu::ComputePass<'_>) {
        pass.set_pipeline(&self.build_pipeline);
        for (group, mip) in self.build_groups.iter().zip(0..) {
            pass.set_bind_group(0, group, &[]);
            dispatch(pass, mip);
        }
    }

    /// Filter one of levels 1 to 6 from the chain.
    pub(super) fn filter(
        &self,
        mip: u32,
        pass: &mut wgpu::ComputePass<'_>,
    ) -> Result<(), RenderError> {
        let group = (mip as usize)
            .checked_sub(1)
            .and_then(|index| self.filter_groups.get(index))
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_pipeline(&self.filter_pipeline);
        pass.set_bind_group(0, group, &[]);
        dispatch(pass, mip);
        Ok(())
    }
}

fn dispatch(pass: &mut wgpu::ComputePass<'_>, mip: u32) {
    let edge = (CUBE_SIZE >> mip).div_ceil(WORKGROUP_EDGE);
    pass.dispatch_workgroups(edge, edge, 6);
}

fn groups<const N: usize>(groups: impl Iterator<Item = wgpu::BindGroup>) -> [wgpu::BindGroup; N] {
    groups
        .collect::<Vec<_>>()
        .try_into()
        .expect("one group for each prepared level")
}

fn view(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn pipeline(
    device: &crate::runtime::DeviceSite,
    label: &str,
    entry: &str,
    source: Shader,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> (
    wgpu::ComputePipeline,
    crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    });
    let pipeline = super::pipeline_with_group(device, label, entry, source, &layout);
    (pipeline, layout)
}

fn output(binding: u32) -> wgpu::BindGroupLayoutEntry {
    binding::storage_texture(
        binding,
        wgpu::ShaderStages::COMPUTE,
        wgpu::StorageTextureAccess::WriteOnly,
        wgpu::TextureFormat::Rgba16Float,
        wgpu::TextureViewDimension::D2Array,
    )
}

fn build_bindings() -> [wgpu::BindGroupLayoutEntry; 2] {
    [
        binding::texture(
            0,
            wgpu::ShaderStages::COMPUTE,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2Array,
        ),
        output(1),
    ]
}

fn filter_bindings(overlay: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    let compute = wgpu::ShaderStages::COMPUTE;
    let mut entries = vec![
        binding::texture(
            0,
            compute,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::Cube,
        ),
        binding::sampler(1, compute, wgpu::SamplerBindingType::Filtering),
        output(2),
        binding::storage(3, compute, true, SAMPLE_BYTES),
    ];
    if overlay {
        entries.push(binding::storage(
            4,
            compute,
            false,
            crate::atmosphere::overlay::REFLECTION_TAGS_BYTES,
        ));
    }
    entries
}

pub(crate) fn build_source() -> String {
    format!(
        "{}{}",
        super::chain_constants(),
        wgsl!("atmosphere/reflection_chain.wgsl")
    )
}

pub(crate) fn filter_source(overlay: bool) -> String {
    let encoding = if overlay {
        concat!(
            wgsl!("atmosphere/chart_lighting.wgsl"),
            "\n@group(0) @binding(4) var<storage, read_write> reflection_tags: ReflectionTags;\n",
            // A level holds the encoding of the sky it was filtered from.
            "fn publish_chain_encoding(mip: u32) { reflection_tags.tags[mip / 4u][mip % 4u] = reflection_tags.tags[0][0]; }\n",
        )
    } else {
        "fn publish_chain_encoding(mip: u32) {}\n"
    };
    format!(
        "{}{}{encoding}{}\n{}",
        super::shader_constants(),
        super::chain_constants(),
        wgsl!("atmosphere/cube_direction.wgsl"),
        wgsl!("atmosphere/reflection_filter.wgsl"),
    )
}
