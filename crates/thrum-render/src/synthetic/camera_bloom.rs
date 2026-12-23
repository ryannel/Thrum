//! Camera chain HDR lens bloom (Jimenez 2014): halving 13-tap downsample chain,
//! additive 9-tap tent upsample chain, and energy-preserving mix into scene-linear
//! colour at output extent, between reconstruction and the display pass.

use std::collections::BTreeSet;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use super::{GraphTextures, RenderError, SCENE_FORMAT};
use crate::binding;
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, GraphColorAttachment, PassBody, PassScope,
    PipelineKey, ResourceDescriptor, ResourceId, ResourceScope, TextureKind,
};
use crate::pass_key::{PassKey, PipelineRole};
use crate::runtime::{DeviceSite, PipelineInput};
use crate::shaders::Shader;
use crate::timing::GpuTimings;

/// Maximum halving mip levels in the bloom pyramid.
pub(crate) const MAX_MIPS: usize = 8;

const COMPOSITE_BYTES: u64 = size_of::<BloomCompositeParams>() as u64;

/// Uniform parameters for the bloom composite pass.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct BloomCompositeParams {
    pub intensity: f32,
    pub inv_weight: f32,
    pub padding0: f32,
    pub padding1: f32,
}

/// One pass of the bloom stage.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub(crate) enum BloomStage {
    /// 13-tap downsample into mip `level` (`0..MAX_MIPS`). Level 0 reads the full picture and
    /// limits each texel's light first.
    Downsample(u32),
    /// 9-tap tent upsample of the sum so far from `level + 1`, added to `level`.
    Upsample(u32),
    /// Energy-preserving mix of `mip[0]` with the input scene-linear image.
    Composite,
}

const DOWNSAMPLE_NAMES: [&str; MAX_MIPS] = [
    "camera bloom downsample 0",
    "camera bloom downsample 1",
    "camera bloom downsample 2",
    "camera bloom downsample 3",
    "camera bloom downsample 4",
    "camera bloom downsample 5",
    "camera bloom downsample 6",
    "camera bloom downsample 7",
];

const UPSAMPLE_NAMES: [&str; MAX_MIPS - 1] = [
    "camera bloom upsample 0",
    "camera bloom upsample 1",
    "camera bloom upsample 2",
    "camera bloom upsample 3",
    "camera bloom upsample 4",
    "camera bloom upsample 5",
    "camera bloom upsample 6",
];

impl BloomStage {
    /// Stable diagnostic and GPU-timing pass name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Downsample(level) => DOWNSAMPLE_NAMES[level as usize],
            Self::Upsample(level) => UPSAMPLE_NAMES[level as usize],
            Self::Composite => "camera bloom composite",
        }
    }

    /// Pipeline role slot within `PipelineRole::CameraBloom`.
    pub(crate) const fn slot(self) -> u32 {
        match self {
            Self::Downsample(0) => 3,
            Self::Downsample(_) => 0,
            Self::Upsample(_) => 1,
            Self::Composite => 2,
        }
    }
}

/// Halving mip extents for a given output extent (at least 1, at most [`MAX_MIPS`]).
pub(crate) fn mip_extents(output: [u32; 2]) -> Vec<[u32; 2]> {
    let mut extents = Vec::with_capacity(MAX_MIPS);
    let [mut w, mut h] = output;
    for _ in 0..MAX_MIPS {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        extents.push([w, h]);
        if w <= 2 && h <= 2 {
            break;
        }
    }
    extents
}

/// Scale that makes the levels' equal shares of the glow sum to one. Each level is twice as wide
/// and a quarter as bright as the one before, so equal shares fall with about the square of the
/// distance: strongest beside a highlight and faint across the picture. Shares that favour the
/// wide levels lift every shadow by an even haze instead.
fn inv_weight(levels: usize) -> f32 {
    1.0 / levels.max(1) as f32
}

/// Prepared device-lifetime pipelines and sampler for bloom.
#[derive(Clone)]
pub(crate) struct BloomPipelines {
    prefilter: crate::runtime::RenderPipeline,
    downsample: crate::runtime::RenderPipeline,
    upsample: crate::runtime::RenderPipeline,
    composite: crate::runtime::RenderPipeline,
    filter_layout: PipelineInput<wgpu::BindGroupLayout>,
    composite_layout: PipelineInput<wgpu::BindGroupLayout>,
    sampler: wgpu::Sampler,
}

impl BloomPipelines {
    pub(crate) fn new(device: &DeviceSite) -> Self {
        let shader = Shader::CameraBloom.compile(device, "camera bloom");
        let filter_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera bloom filter layout"),
            entries: &[
                binding::texture(
                    0,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::sampler(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::SamplerBindingType::Filtering,
                ),
            ],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera bloom composite layout"),
            entries: &[
                binding::texture(
                    0,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::sampler(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::SamplerBindingType::Filtering,
                ),
                binding::texture(
                    2,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::uniform(3, wgpu::ShaderStages::FRAGMENT, COMPOSITE_BYTES),
            ],
        });
        let filter_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("camera bloom filter"),
            bind_group_layouts: &[Some(&filter_layout)],
            immediate_size: 0,
        });
        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("camera bloom composite"),
            bind_group_layouts: &[Some(&composite_layout)],
            immediate_size: 0,
        });
        let prefilter = render_pipeline(
            device,
            &shader,
            &filter_pl,
            "camera bloom prefilter",
            "prefilter_fragment",
            None,
        );
        let downsample = render_pipeline(
            device,
            &shader,
            &filter_pl,
            "camera bloom downsample",
            "downsample_fragment",
            None,
        );
        let upsample = render_pipeline(
            device,
            &shader,
            &filter_pl,
            "camera bloom upsample",
            "upsample_fragment",
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::REPLACE,
            }),
        );
        let composite = render_pipeline(
            device,
            &shader,
            &composite_pl,
            "camera bloom composite",
            "composite_fragment",
            None,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("camera bloom linear sampler"),
            // Mirrored edges hand back exactly the light a symmetric filter would lose past the
            // picture's border; clamped ones do not.
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        Self {
            prefilter,
            downsample,
            upsample,
            composite,
            filter_layout,
            composite_layout,
            sampler,
        }
    }
}

/// Graph resource IDs owned by one compiled bloom stage.
pub(crate) struct BloomResources {
    /// The image the chain reads, on which effects before tone are drawn.
    pub input: ResourceId,
    pub mips: Vec<ResourceId>,
    pub output: ResourceId,
    pub composite_pass: usize,
}

impl BloomResources {
    /// Declare bloom's downsample, upsample and composite passes between `input`
    /// and the display pass. Returns the resources including `output` and `composite_pass`.
    pub(crate) fn append_graph(
        graph: &mut FrameGraph,
        prepared_keys: &mut BTreeSet<PipelineKey>,
        base_key: PipelineKey,
        input: &ResourceId,
        input_producer: usize,
        extent: [u32; 2],
    ) -> Result<Self, RenderError> {
        let extents = mip_extents(extent);
        let first_key = PipelineRole::CameraBloom(BloomStage::Downsample(0).slot()).key(base_key);
        let down_key = PipelineRole::CameraBloom(BloomStage::Downsample(1).slot()).key(base_key);
        let up_key = PipelineRole::CameraBloom(BloomStage::Upsample(0).slot()).key(base_key);
        let comp_key = PipelineRole::CameraBloom(BloomStage::Composite.slot()).key(base_key);
        prepared_keys.insert(first_key);
        if extents.len() > 1 {
            prepared_keys.insert(down_key);
            prepared_keys.insert(up_key);
        }
        prepared_keys.insert(comp_key);

        let mut mips = Vec::with_capacity(extents.len());
        for [w, h] in &extents {
            mips.push(graph.resource(
                ResourceDescriptor::Texture {
                    dimension: TextureKind::D2,
                    width: *w,
                    height: *h,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: SCENE_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                },
                ResourceScope::Transient,
            )?);
        }

        let output = graph.resource(
            ResourceDescriptor::Texture {
                dimension: TextureKind::D2,
                width: extent[0],
                height: extent[1],
                layers: 1,
                mips: 1,
                samples: 1,
                format: SCENE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            },
            ResourceScope::Transient,
        )?;

        // Downsample passes: input -> mip[0] -> mip[1] -> ... -> mip[M-1]
        let mut prev_pass = input_producer;
        for (level, mip) in mips.iter().enumerate() {
            let src = if level == 0 {
                input.clone()
            } else {
                mips[level - 1].clone()
            };
            let level_u32 = u32::try_from(level).map_err(|_| RenderError::GraphPassMismatch)?;
            let pass = graph.declare(
                PassKey::CameraBloom(BloomStage::Downsample(level_u32)),
                PassBody {
                    scope: PassScope::View(1),
                    pipeline: Some(if level == 0 { first_key } else { down_key }),
                    accesses: vec![
                        Access::new(src.clone(), 0..1, AccessKind::SampledRead),
                        Access::new(mip.clone(), 0..1, AccessKind::AttachmentClear),
                    ],
                    external_side_effect: false,
                },
            );
            if level == 0 {
                graph.select_producer(input_producer, pass, input)?;
            } else {
                graph.dependency(prev_pass, pass)?;
            }
            prev_pass = pass;
        }

        // Upsample passes: mip[M-1] -> mip[M-2] -> ... -> mip[0] (additive onto mip[level])
        for level in (0..mips.len().saturating_sub(1)).rev() {
            let src = mips[level + 1].clone();
            let dst = mips[level].clone();
            let level_u32 = u32::try_from(level).map_err(|_| RenderError::GraphPassMismatch)?;
            let pass = graph.declare(
                PassKey::CameraBloom(BloomStage::Upsample(level_u32)),
                PassBody {
                    scope: PassScope::View(1),
                    pipeline: Some(up_key),
                    accesses: vec![
                        Access::new(src, 0..1, AccessKind::SampledRead),
                        Access::new(dst, 0..1, AccessKind::AttachmentLoad),
                    ],
                    external_side_effect: false,
                },
            );
            graph.dependency(prev_pass, pass)?;
            prev_pass = pass;
        }

        // Composite pass: mix(input, tent(mip[0]) / levels, intensity) -> output
        let composite_pass = graph.declare(
            PassKey::CameraBloom(BloomStage::Composite),
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(comp_key),
                accesses: vec![
                    Access::new(input.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(mips[0].clone(), 0..1, AccessKind::SampledRead),
                    Access::new(output.clone(), 0..1, AccessKind::AttachmentClear),
                ],
                external_side_effect: false,
            },
        );
        graph.select_producer(input_producer, composite_pass, input)?;
        graph.dependency(prev_pass, composite_pass)?;

        Ok(Self {
            input: input.clone(),
            mips,
            output,
            composite_pass,
        })
    }
}

/// Extent-bound textures, bind groups and params buffer for bloom on one target.
pub(crate) struct BloomTarget {
    input_view: wgpu::TextureView,
    mip_views: Vec<wgpu::TextureView>,
    output_view: wgpu::TextureView,
    downsample_groups: Vec<wgpu::BindGroup>,
    upsample_groups: Vec<wgpu::BindGroup>,
    composite_group: wgpu::BindGroup,
    params_buffer: wgpu::Buffer,
    levels: usize,
}

impl BloomTarget {
    pub(crate) fn new(
        device: &wgpu::Device,
        pipelines: &BloomPipelines,
        textures: &GraphTextures,
        resources: &BloomResources,
        input_view: &wgpu::TextureView,
        initial_intensity: f32,
    ) -> Result<Self, RenderError> {
        let mut mip_views = Vec::with_capacity(resources.mips.len());
        for id in &resources.mips {
            let tex = textures.texture(id).ok_or(RenderError::GraphPassMismatch)?;
            mip_views.push(tex.create_view(&wgpu::TextureViewDescriptor::default()));
        }
        let output_tex = textures
            .texture(&resources.output)
            .ok_or(RenderError::GraphPassMismatch)?;
        let output_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let levels = mip_views.len();
        let initial = BloomCompositeParams {
            intensity: initial_intensity,
            inv_weight: inv_weight(levels),
            padding0: 0.0,
            padding1: 0.0,
        };
        let params_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera bloom composite params"),
            contents: bytemuck::bytes_of(&initial),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let make_filter_group = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("camera bloom filter"),
                layout: &pipelines.filter_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&pipelines.sampler),
                    },
                ],
            })
        };

        let mut downsample_groups = Vec::with_capacity(levels);
        for level in 0..levels {
            let src = if level == 0 {
                input_view
            } else {
                &mip_views[level - 1]
            };
            downsample_groups.push(make_filter_group(src));
        }

        let mut upsample_groups = Vec::with_capacity(levels.saturating_sub(1));
        for level in 0..levels.saturating_sub(1) {
            // Upsample(level) reads mip[level + 1] and blends onto mip[level].
            upsample_groups.push(make_filter_group(&mip_views[level + 1]));
        }

        let composite_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera bloom composite"),
            layout: &pipelines.composite_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&mip_views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipelines.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &params_buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(COMPOSITE_BYTES),
                    }),
                },
            ],
        });

        Ok(Self {
            input_view: input_view.clone(),
            mip_views,
            output_view,
            downsample_groups,
            upsample_groups,
            composite_group,
            params_buffer,
            levels,
        })
    }

    pub(crate) fn input_view(&self) -> &wgpu::TextureView {
        &self.input_view
    }

    pub(crate) fn output_view(&self) -> &wgpu::TextureView {
        &self.output_view
    }

    pub(crate) fn update(&self, queue: &wgpu::Queue, intensity: f32) {
        let params = BloomCompositeParams {
            intensity,
            inv_weight: inv_weight(self.levels),
            padding0: 0.0,
            padding1: 0.0,
        };
        queue.write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&params));
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors CompiledPass::begin_render encoding context"
    )]
    pub(crate) fn encode(
        &self,
        pipelines: &BloomPipelines,
        resources: &BloomResources,
        stage: BloomStage,
        encoder: &mut wgpu::CommandEncoder,
        generation: u64,
        pass: &CompiledPass,
        timings: Option<&mut GpuTimings>,
    ) -> Result<(), RenderError> {
        let (resource, view, pipeline, group) = match stage {
            BloomStage::Downsample(level) => {
                let idx = level as usize;
                (
                    resources
                        .mips
                        .get(idx)
                        .ok_or(RenderError::GraphPassMismatch)?,
                    self.mip_views
                        .get(idx)
                        .ok_or(RenderError::GraphPassMismatch)?,
                    if level == 0 {
                        &pipelines.prefilter
                    } else {
                        &pipelines.downsample
                    },
                    self.downsample_groups
                        .get(idx)
                        .ok_or(RenderError::GraphPassMismatch)?,
                )
            }
            BloomStage::Upsample(level) => {
                let idx = level as usize;
                (
                    resources
                        .mips
                        .get(idx)
                        .ok_or(RenderError::GraphPassMismatch)?,
                    self.mip_views
                        .get(idx)
                        .ok_or(RenderError::GraphPassMismatch)?,
                    &pipelines.upsample,
                    self.upsample_groups
                        .get(idx)
                        .ok_or(RenderError::GraphPassMismatch)?,
                )
            }
            BloomStage::Composite => (
                &resources.output,
                &self.output_view,
                &pipelines.composite,
                &self.composite_group,
            ),
        };
        let mut rpass = pass
            .begin_render(
                encoder,
                [Some(GraphColorAttachment {
                    resource,
                    range: 0..1,
                    view,
                    clear: wgpu::Color::BLACK,
                })],
                None,
                generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        rpass.set_pipeline(pipeline);
        rpass.set_bind_group(0, group, &[]);
        rpass.draw(0..3, 0..1);
        Ok(())
    }
}

/// The image before the camera chain's first stage: what effects drawn before tone land on, so
/// that every stage treats them as part of the picture.
pub(super) fn before_chain<'a>(
    ids: &'a super::TargetResources,
    target: &'a super::OffscreenTarget,
) -> (&'a ResourceId, &'a wgpu::TextureView) {
    match (&ids.bloom, &target.bloom) {
        (Some(resources), Some(bloom)) => (&resources.input, &bloom.input_view),
        _ => (&ids.pre_tone.colour, &target.display.colour),
    }
}

impl super::SceneContext<'_> {
    pub(super) fn camera_bloom(
        &mut self,
        stage: BloomStage,
        pass: &CompiledPass,
    ) -> Result<(), RenderError> {
        let pipelines = self
            .prepared
            .bloom
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let target = self
            .target
            .bloom
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let resources = self
            .graph_ids
            .bloom
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        target.encode(
            pipelines,
            resources,
            stage,
            self.encoder,
            self.generation,
            pass,
            self.timings.as_deref_mut(),
        )
    }
}

fn render_pipeline(
    device: &DeviceSite,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    label: &str,
    entry: &str,
    blend: Option<wgpu::BlendState>,
) -> crate::runtime::RenderPipeline {
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: SCENE_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod camera_chain_selection {
    use super::*;
    use crate::capabilities::{
        CameraChainRequest, CameraChainSelection, CameraEffects, CameraStage, DeviceCapabilities,
    };
    use crate::pass_key::SecondaryStage;
    use crate::runtime::FrameError;

    #[test]
    fn resolves_before_allocation_and_refuses_unnamed_stage_and_2d() {
        let off = CameraChainSelection::resolve(CameraChainRequest::NONE);
        assert!(!off.any());
        assert!(!off.bloom);

        let on = CameraChainSelection::resolve(CameraChainRequest::NONE.with_bloom());
        assert!(on.any());
        assert!(on.bloom);

        // Zero intensity is accepted even when bloom was not named.
        assert!(off.validate_effects(CameraEffects::default()).is_ok());

        // Non-zero intensity for an unnamed stage is refused with the stage's name.
        let active = CameraEffects::default().with_bloom_intensity(0.06).unwrap();
        let err = off
            .validate_effects(active)
            .expect_err("unnamed stage must be refused");
        assert!(matches!(
            err,
            RenderError::UnpreparedCameraStage(CameraStage::Bloom)
        ));
        assert!(
            err.to_string().contains("bloom"),
            "refusal error must name the stage, got: {err}"
        );

        // When bloom is named, valid intensity is accepted.
        assert!(on.validate_effects(active).is_ok());

        // Out-of-range and non-finite intensities are refused when set.
        for bad in [-0.01_f32, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(matches!(
                CameraEffects::default().with_bloom_intensity(bad),
                Err(RenderError::InvalidCameraEffects(_))
            ));
        }

        // A 2D scene accepts an empty request and refuses any named stage at preparation.
        assert!(DeviceCapabilities::no_camera_chain(CameraChainRequest::NONE).is_ok());
        let err_2d = DeviceCapabilities::no_camera_chain(CameraChainRequest::NONE.with_bloom())
            .expect_err("2D scene must refuse bloom stage");
        assert!(matches!(
            err_2d,
            FrameError::SpriteCameraChain(CameraStage::Bloom)
        ));
        let msg = err_2d.to_string();
        assert!(
            msg.contains("bloom") && msg.contains("2D"),
            "2D refusal must name the stage and 2D, got: {msg}"
        );
    }

    fn build_chain_graph(
        request: CameraChainRequest,
    ) -> (
        crate::graph::CompiledGraph,
        ResourceId,
        Option<ResourceId>,
        ResourceId,
    ) {
        let mut graph = FrameGraph::default();
        let mut keys = BTreeSet::new();
        let base_key = PipelineKey {
            device_generation: 1,
            revision: 1,
            role: 0,
        };
        let secondary_key = PipelineRole::Secondary {
            view: 0,
            stage: SecondaryStage::Opaque,
        }
        .key(base_key);
        let taau_key = PipelineRole::Taau.key(base_key);
        let display_key = PipelineRole::Display.key(base_key);
        keys.extend([secondary_key, taau_key, display_key]);

        let secondary_colour = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: TextureKind::D2,
                    width: 256,
                    height: 256,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: SCENE_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                },
                ResourceScope::Transient,
            )
            .unwrap();
        let _secondary_pass = graph.declare(
            PassKey::Secondary {
                view: 0,
                stage: SecondaryStage::Opaque,
            },
            PassBody {
                scope: PassScope::View(2),
                pipeline: Some(secondary_key),
                accesses: vec![Access::new(
                    secondary_colour.clone(),
                    0..1,
                    AccessKind::AttachmentClear,
                )],
                external_side_effect: true,
            },
        );

        let reconstructed = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: TextureKind::D2,
                    width: 1280,
                    height: 720,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: SCENE_FORMAT,
                    usage: wgpu::TextureUsages::STORAGE_BINDING
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                },
                ResourceScope::Transient,
            )
            .unwrap();
        let taau_pass = graph.declare(
            PassKey::Taau,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(taau_key),
                accesses: vec![Access::new(
                    reconstructed.clone(),
                    0..1,
                    AccessKind::StorageWrite,
                )],
                external_side_effect: false,
            },
        );

        let selection = CameraChainSelection::resolve(request);
        let (display_input, bloom_output, pre_tone_last) = if selection.bloom {
            let bloom = BloomResources::append_graph(
                &mut graph,
                &mut keys,
                base_key,
                &reconstructed,
                taau_pass,
                [1280, 720],
            )
            .unwrap();
            let out = bloom.output.clone();
            (out.clone(), Some(out), bloom.composite_pass)
        } else {
            (reconstructed.clone(), None, taau_pass)
        };

        let display_output = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: TextureKind::D2,
                    width: 1280,
                    height: 720,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: super::super::OUTPUT_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                },
                ResourceScope::Transient,
            )
            .unwrap();
        let display_pass = graph.declare(
            PassKey::Display,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(display_key),
                accesses: vec![
                    Access::new(display_input.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(display_output, 0..1, AccessKind::AttachmentClear),
                ],
                external_side_effect: true,
            },
        );
        if pre_tone_last != taau_pass {
            graph
                .select_producer(pre_tone_last, display_pass, &display_input)
                .unwrap();
        }
        let compiled = graph.compile(1, &keys).unwrap();
        // Verify every declared bloom pass has View(1) scope (presented view only, never secondary).
        for pass in graph.passes() {
            if pass.name.starts_with("camera bloom") {
                assert_eq!(
                    pass.scope,
                    PassScope::View(1),
                    "bloom pass must belong to presented view only"
                );
            }
        }
        (compiled, reconstructed, bloom_output, secondary_colour)
    }

    #[test]
    fn graph_declares_no_chain_passes_when_off_and_orders_bloom_between_reconstruction_and_display()
    {
        // Off: no bloom passes, display reads reconstructed directly.
        let (off_graph, off_reconstructed, _, _) = build_chain_graph(CameraChainRequest::NONE);
        let off_passes: Vec<&CompiledPass> = off_graph.pass_bindings().map(|(_, p)| p).collect();
        assert!(
            !off_passes
                .iter()
                .any(|pass| matches!(pass.key, Some(PassKey::CameraBloom(_)))),
            "off scene must declare no bloom passes"
        );
        let off_display = off_passes
            .iter()
            .find(|pass| pass.key == Some(PassKey::Display))
            .expect("display pass");
        assert!(
            off_display
                .reads
                .iter()
                .any(|a| a.resource == off_reconstructed && a.kind == AccessKind::SampledRead),
            "off display pass must read reconstructed image"
        );

        // On: bloom passes appear strictly between Taau and Display, in design order,
        // only for the presented view and never for the secondary view.
        let (on_graph, on_reconstructed, bloom_output, secondary_colour) =
            build_chain_graph(CameraChainRequest::NONE.with_bloom());
        let bloom_output = bloom_output.expect("bloom output resource");
        let on_passes: Vec<&CompiledPass> = on_graph.pass_bindings().map(|(_, p)| p).collect();
        let order: Vec<Option<PassKey>> = on_passes.iter().map(|p| p.key).collect();
        let taau_pos = order
            .iter()
            .position(|k| *k == Some(PassKey::Taau))
            .expect("taau pass");
        let display_pos = order
            .iter()
            .position(|k| *k == Some(PassKey::Display))
            .expect("display pass");
        let bloom_positions: Vec<(usize, BloomStage)> = on_passes
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match p.key {
                Some(PassKey::CameraBloom(stage)) => Some((i, stage)),
                _ => None,
            })
            .collect();
        assert_eq!(
            bloom_positions.len(),
            8 + 7 + 1,
            "8 down + 7 up + 1 composite"
        );
        let expected_stages = vec![
            BloomStage::Downsample(0),
            BloomStage::Downsample(1),
            BloomStage::Downsample(2),
            BloomStage::Downsample(3),
            BloomStage::Downsample(4),
            BloomStage::Downsample(5),
            BloomStage::Downsample(6),
            BloomStage::Downsample(7),
            BloomStage::Upsample(6),
            BloomStage::Upsample(5),
            BloomStage::Upsample(4),
            BloomStage::Upsample(3),
            BloomStage::Upsample(2),
            BloomStage::Upsample(1),
            BloomStage::Upsample(0),
            BloomStage::Composite,
        ];
        let actual_stages: Vec<BloomStage> = bloom_positions.iter().map(|(_, s)| *s).collect();
        assert_eq!(actual_stages, expected_stages);
        for &(pos, _) in &bloom_positions {
            assert!(
                pos > taau_pos && pos < display_pos,
                "bloom pass at {pos} must sit between taau ({taau_pos}) and display ({display_pos})"
            );
            let pass = on_passes[pos];
            assert!(
                !pass.reads.iter().any(|a| a.resource == secondary_colour),
                "bloom must not touch secondary view"
            );
        }
        let on_display = on_passes[display_pos];
        assert!(
            on_display
                .reads
                .iter()
                .any(|a| a.resource == bloom_output && a.kind == AccessKind::SampledRead),
            "display pass must read bloom output"
        );
        assert!(
            !on_display
                .reads
                .iter()
                .any(|a| a.resource == on_reconstructed),
            "display pass must not read raw reconstructed image when bloom is active"
        );
    }

    #[test]
    fn bloom_wgsl_uniform_layout_matches_rust_struct() {
        let source = include_str!("camera_bloom.wgsl");
        let module = wgpu::naga::front::wgsl::parse_str(source).expect("parse camera_bloom.wgsl");
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .expect("validate camera_bloom.wgsl");
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some("BloomCompositeParams"))
            .expect("BloomCompositeParams struct in WGSL");
        let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("BloomCompositeParams must be a struct");
        };
        assert_eq!(*span as usize, size_of::<BloomCompositeParams>());
        let offsets: Vec<(&str, u32)> = members
            .iter()
            .map(|m| (m.name.as_deref().unwrap_or(""), m.offset))
            .collect();
        assert_eq!(
            offsets,
            vec![
                (
                    "intensity",
                    u32::try_from(std::mem::offset_of!(BloomCompositeParams, intensity)).unwrap()
                ),
                (
                    "inv_weight",
                    u32::try_from(std::mem::offset_of!(BloomCompositeParams, inv_weight)).unwrap()
                ),
                (
                    "padding0",
                    u32::try_from(std::mem::offset_of!(BloomCompositeParams, padding0)).unwrap()
                ),
                (
                    "padding1",
                    u32::try_from(std::mem::offset_of!(BloomCompositeParams, padding1)).unwrap()
                ),
            ]
        );
    }
}
