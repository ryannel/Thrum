//! The contribution that draws a sea of cloud over the finished scene, under all that hangs over it.
use std::sync::PoisonError;

use thrum_render::{
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
        EffectCadence, EffectGraph, SceneContribution, SceneDrawStage, SceneSurface,
    },
    memory::MemoryHeld,
    runtime::{FrameError, RenderPipeline},
    timing::{ContributedPass, PassOwners},
};

use super::{
    Sea, Shared,
    billows::{LEVELS, SIZE, picture},
};

pub(super) const PASS: &str = "sea of cloud";

pub(super) struct Drawer {
    shared: Shared,
    gpu: Option<Gpu>,
    /// Whether this picture shows it.
    shows: bool,
}

/// What a device holds.
struct Gpu {
    queue: wgpu::Queue,
    pipeline: RenderPipeline,
    sea: wgpu::Buffer,
    group: wgpu::BindGroup,
}

fn pass() -> AfterOpaquePass {
    AfterOpaquePass {
        name: PASS.into(),
        kind: AfterOpaqueKind::LitRender,
        cadence: EffectCadence::Skippable,
        accesses: Vec::new(),
        depth: true,
        write_depth: false,
        refraction: false,
        images: AfterOpaqueImages::None,
    }
}

/// The shader. The `lent` part is the scene's own.
pub(super) fn source(lent: &str) -> String {
    [lent, include_str!("sea.wgsl")].join("\n")
}

impl Drawer {
    pub(super) fn new(shared: Shared) -> Self {
        Self {
            shared,
            gpu: None,
            shows: false,
        }
    }

    fn prepare(surface: &SceneSurface<'_>) -> Result<Gpu, FrameError> {
        let (device, queue) = (surface.device, surface.queue);
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &[
                binding::uniform(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    size_of::<Sea>() as u64,
                ),
                binding::texture(
                    1,
                    fragment,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::sampler(2, fragment, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let light = surface.late_light_source().ok_or(FrameError::InvalidState(
            "a sea of cloud needs a scene with a sky",
        ))?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source(&light).into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(surface.light_layout),
                Some(&pass().input_layout(device)),
                Some(&layout),
            ],
            immediate_size: 0,
        });
        let [colour, motion, reactive] = surface.color_formats;
        let over = |format, write_mask| {
            Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask,
            })
        };
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("sea_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("sea_fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[
                    over(colour, wgpu::ColorWrites::COLOR),
                    over(motion, wgpu::ColorWrites::ALL),
                    over(reactive, wgpu::ColorWrites::ALL),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sea = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(PASS),
            size: size_of::<Sea>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(PASS),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let relief = relief(surface);
        let resources = [
            sea.as_entire_binding(),
            wgpu::BindingResource::TextureView(&relief),
            wgpu::BindingResource::Sampler(&sampler),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &layout,
            entries: &entries,
        });
        Ok(Gpu {
            queue: queue.clone(),
            pipeline,
            sea,
            group,
        })
    }
}

/// The picture of its billows, at every size.
fn relief(surface: &SceneSurface<'_>) -> wgpu::TextureView {
    let texture = surface.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("billows of a sea of cloud"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: LEVELS,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let bytes = picture();
    let mut rest = bytes.as_slice();
    for level in 0..LEVELS {
        let wide = SIZE >> level;
        let (here, after) = rest.split_at((wide * wide) as usize);
        rest = after;
        surface.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level: level,
                ..texture.as_image_copy()
            },
            here,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(wide),
                rows_per_image: Some(wide),
            },
            wgpu::Extent3d {
                width: wide,
                height: wide,
                depth_or_array_layers: 1,
            },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl SceneContribution for Drawer {
    fn pass_owners(&self, pass: ContributedPass) -> PassOwners {
        match pass {
            ContributedPass::Upload | ContributedPass::AfterOpaque(_) => PassOwners::system("sky"),
            // It draws in a pass of its own, never in the scene's.
            _ => PassOwners::none(),
        }
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn draw_stages(&self) -> Vec<SceneDrawStage> {
        Vec::new()
    }

    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            late_sun_visibility: true,
            after_opaque: vec![pass()],
            ..EffectGraph::default()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn supports_candidate_preparation(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_candidate(
        &self,
        surface: &SceneSurface<'_>,
    ) -> Result<thrum_render::contribution::ContributionCandidate, FrameError> {
        let gpu = Self::prepare(surface)?;
        Ok(thrum_render::contribution::ContributionCandidate::new(
            self.passes(),
            self.effect_graph(),
            move |drawer: &mut Self| drawer.gpu = Some(gpu),
        ))
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.gpu = Some(Self::prepare(surface)?);
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {
        let sea = *self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        self.shows = sea.is_some();
        if let (Some(gpu), Some(sea)) = (&self.gpu, sea) {
            gpu.queue
                .write_buffer(&gpu.sea, 0, bytemuck::bytes_of(&sea));
        }
    }

    fn after_opaque_runs(&self, _: usize, _: &ContributionFrame) -> bool {
        self.shows
    }

    fn draw_after_opaque(&self, _: usize, pass: &mut wgpu::RenderPass<'_>, _: &ContributionFrame) {
        if let Some(gpu) = &self.gpu {
            pass.set_pipeline(&gpu.pipeline);
            pass.set_bind_group(3, &gpu.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn memory(&self) -> Vec<MemoryHeld> {
        let texels = u64::from(SIZE * SIZE) * 4 / 3;
        let parts = self.gpu.iter().map(|_| ("billows".into(), texels));
        vec![MemoryHeld {
            owner: "sky".into(),
            parts: parts.collect(),
            missing: None,
        }]
    }
}
