use thrum_render::{
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, EffectAccess,
        EffectCadence, EffectGraph, SceneSurface,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

const PASS: &str = "water overlay depth";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const SAMPLE_BINDING: u32 = 5;

pub(crate) struct Depth {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    pipeline: thrum_render::runtime::ComputePipeline,
    destination: wgpu::BindGroup,
    #[cfg(not(target_arch = "wasm32"))]
    destination_layout: wgpu::BindGroupLayout,
}

impl Depth {
    pub(crate) fn new(surface: &SceneSurface<'_>) -> Option<Self> {
        let extent = surface.render_capacity?;
        let device = surface.device;
        let destination_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(PASS),
                entries: &[binding::storage_texture(
                    0,
                    wgpu::ShaderStages::COMPUTE,
                    wgpu::StorageTextureAccess::WriteOnly,
                    FORMAT,
                    wgpu::TextureViewDimension::D2,
                )],
            });
        let inputs = Self::declaration().input_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&inputs),
                Some(&destination_layout),
            ],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(include_str!("depth.wgsl").into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some("save_depth"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Some(Self::target(
            device,
            extent,
            pipeline,
            &destination_layout.into_raw(),
        ))
    }

    fn target(
        device: &thrum_render::runtime::DeviceSite,
        [width, height]: [u32; 2],
        pipeline: thrum_render::runtime::ComputePipeline,
        destination_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(PASS),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let destination = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: destination_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Self {
            texture,
            view,
            pipeline,
            destination,
            #[cfg(not(target_arch = "wasm32"))]
            destination_layout: destination_layout.clone(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize(
        &self,
        [width, height]: [u32; 2],
    ) -> impl FnOnce(&thrum_render::runtime::DeviceSite) -> Self + use<> {
        let extent = [
            width.max(self.texture.width()),
            height.max(self.texture.height()),
        ];
        let pipeline = self.pipeline.clone();
        let layout = self.destination_layout.clone();
        move |device| Self::target(device, extent, pipeline, &layout)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn descriptor(&self) -> ResourceDescriptor {
        ResourceDescriptor::of_texture(&self.texture)
    }

    pub(crate) fn layout() -> wgpu::BindGroupLayoutEntry {
        binding::texture(
            SAMPLE_BINDING,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2,
        )
    }

    pub(crate) fn entry(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: SAMPLE_BINDING,
            resource: wgpu::BindingResource::TextureView(&self.view),
        }
    }

    fn declaration() -> AfterOpaquePass {
        AfterOpaquePass {
            name: PASS.into(),
            kind: AfterOpaqueKind::Compute,
            cadence: EffectCadence::EveryFrame,
            accesses: Vec::new(),
            depth: true,
            write_depth: false,
            refraction: false,
            images: AfterOpaqueImages::None,
        }
    }

    pub(crate) fn declare(&self, graph: &mut EffectGraph) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::of_texture(&self.texture),
            ResourceScope::Persistent {
                owner: 0x7764_6570,
                epoch: 0,
                initialized: false,
            },
        ));
        let read = EffectAccess {
            resource,
            range: 0..1,
            kind: AccessKind::SampledRead,
            view: Some(wgpu::TextureViewDimension::D2),
            history: None,
        };
        let mut pass = Self::declaration();
        pass.accesses.push(EffectAccess {
            kind: AccessKind::StorageWrite,
            ..read.clone()
        });
        graph.after_opaque.push(pass);
        read
    }

    pub(crate) fn encode(&self, pass: &mut wgpu::ComputePass<'_>, frame: &ContributionFrame) {
        let [width, height] = frame.render_extent;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, &self.destination, &[]);
        pass.dispatch_workgroups(
            width.min(self.texture.width()).div_ceil(8),
            height.min(self.texture.height()).div_ceil(8),
            1,
        );
    }

    pub(crate) fn needs_capacity(&self, [width, height]: [u32; 2]) -> bool {
        width > self.texture.width() || height > self.texture.height()
    }

    pub(crate) fn bytes(&self) -> u64 {
        u64::from(self.texture.width()) * u64::from(self.texture.height()) * 4
    }
}
