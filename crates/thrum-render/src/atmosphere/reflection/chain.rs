//! The sky's mip chain and the few-tap filter that reads it for levels 1 to 6.

use super::{CUBE_SIZE, MIP_COUNT, ReflectionPrepared, SAMPLE_BYTES, texture};
use crate::binding;
use crate::error::RenderError;
use crate::shaders::{Shader, wgsl};

pub(super) const WORKGROUP_EDGE: u32 = 8;
pub(super) const FILTER_GROUP: u32 = 64;
/// Invocations that share a texel's taps, more where a level has fewer texels.
/// Each count divides the workgroup and leaves whole workgroups of texels a face.
pub(super) const LANES: [u32; MIP_COUNT as usize] = [64, 8, 8, 16, 64, 64, 64];
pub(in crate::atmosphere) const ENCODING_BYTES: u64 = 16;

#[derive(Clone)]
pub(super) struct ReflectionChain {
    texture: wgpu::Texture,
    /// The encoding of the sky the chain holds, when the sky has an overlay.
    encoding: Option<wgpu::Buffer>,
    build_pipeline: crate::runtime::ComputePipeline,
    build_groups: [wgpu::BindGroup; MIP_COUNT as usize],
    filter_pipeline: crate::runtime::ComputePipeline,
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
        let encoding = tags.map(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("atmosphere sky mip chain encoding"),
                size: ENCODING_BYTES,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        });
        let mips = || 0..MIP_COUNT;
        let (build_pipeline, build_layout) = pipeline(
            device,
            "atmosphere sky mip chain",
            "chain_main",
            if tags.is_some() {
                Shader::AtmosphereOverlayReflectionChain
            } else {
                Shader::AtmosphereReflectionChain
            },
            &build_bindings(tags.is_some()),
        );
        let build_groups = groups(mips().map(|mip| {
            let input = if mip == 0 {
                level(&reflection.cube, 0)
            } else {
                level(&chain, mip - 1)
            };
            let output = level(&chain, mip);
            let entries = [view(0, &input), view(1, &output)]
                .into_iter()
                .chain(encodings(tags, encoding.as_ref(), 2))
                .collect::<Vec<_>>();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere sky mip chain level"),
                layout: &build_layout,
                entries: &entries,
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
            .chain(encodings(tags, encoding.as_ref(), 4))
            .collect::<Vec<_>>();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere filtered specular mip"),
                layout: &filter_layout,
                entries: &entries,
            })
        }));
        Self {
            texture: chain,
            encoding: encoding.clone(),
            build_pipeline,
            build_groups,
            filter_pipeline,
            filter_groups,
        }
    }

    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    pub(super) fn encoding(&self) -> Option<&wgpu::Buffer> {
        self.encoding.as_ref()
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
        pass.dispatch_workgroups(filter_groups(mip), 6, 1);
        Ok(())
    }
}

/// Every level's tag, then the tag of the sky in the chain.
fn encodings<'a>(
    tags: Option<&'a wgpu::Buffer>,
    encoding: Option<&'a wgpu::Buffer>,
    first: u32,
) -> impl Iterator<Item = wgpu::BindGroupEntry<'a>> {
    tags.into_iter()
        .chain(encoding)
        .zip(first..)
        .map(|(buffer, binding)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        })
}

/// Workgroups that cover one face of a filtered level.
const fn filter_groups(mip: u32) -> u32 {
    let edge = CUBE_SIZE >> mip;
    let lanes = edge * edge * LANES[mip as usize];
    assert!(lanes.is_multiple_of(FILTER_GROUP));
    lanes / FILTER_GROUP
}

const _: () = {
    let mut mip = 1;
    while mip < MIP_COUNT {
        assert!(filter_groups(mip) > 0);
        mip += 1;
    }
};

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
    crate::runtime::ComputePipeline,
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

fn build_bindings(overlay: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = vec![
        binding::texture(
            0,
            wgpu::ShaderStages::COMPUTE,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2Array,
        ),
        output(1),
    ];
    if overlay {
        entries.extend(encoding_bindings(2));
    }
    entries
}

/// Layout entries for [`encodings`].
fn encoding_bindings(first: u32) -> [wgpu::BindGroupLayoutEntry; 2] {
    let tags = crate::atmosphere::overlay::REFLECTION_TAGS_BYTES;
    [(first, tags), (first + 1, ENCODING_BYTES)].map(|(binding, bytes)| {
        binding::storage(binding, wgpu::ShaderStages::COMPUTE, false, bytes)
    })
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
        entries.extend(encoding_bindings(4));
    }
    entries
}

fn encoding_source(overlay: bool, first: u32, level: &str, sky: &str) -> String {
    if !overlay {
        return format!("{level} {{}}\n");
    }
    format!(
        "{}
@group(0) @binding({first}) var<storage, read_write> reflection_tags: ReflectionTags;
@group(0) @binding({}) var<storage, read_write> chain_encoding: vec4<u32>;
{level} {{ {sky} }}
",
        wgsl!("atmosphere/chart_lighting.wgsl"),
        first + 1,
    )
}

pub(crate) fn build_source(overlay: bool) -> String {
    format!(
        "{}{}{}",
        super::chain_constants(),
        encoding_source(
            overlay,
            2,
            "fn keep_sky_encoding()",
            "chain_encoding.x = reflection_tags.tags[0][0];",
        ),
        wgsl!("atmosphere/reflection_chain.wgsl")
    )
}

pub(crate) fn filter_source(overlay: bool) -> String {
    format!(
        "{}{}{}{}\n{}",
        super::shader_constants(),
        super::chain_constants(),
        encoding_source(
            overlay,
            4,
            "fn publish_chain_encoding(mip: u32)",
            "reflection_tags.tags[mip / 4u][mip % 4u] = chain_encoding.x;",
        ),
        wgsl!("atmosphere/cube_direction.wgsl"),
        wgsl!("atmosphere/reflection_filter.wgsl"),
    )
}
