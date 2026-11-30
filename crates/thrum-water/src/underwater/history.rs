//! Lens coverage and optical-path rejection for the accepted view.
use crate::optics::OpticsBodies;
use bytemuck::{Pod, Zeroable};
use thrum_render::{
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, EffectAccess,
        EffectCadence, EffectGraph, SceneSurface,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

const COVERAGE: u32 = 37;
pub(super) const OUTPUT: u32 = 26;
const HULLS: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct HullHistory {
    pub(crate) low: [f32; 4],
    pub(crate) high: [f32; 4],
    pub(crate) before_from_world: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Parameters {
    before_projection: [[f32; 4]; 4],
    before_extent: [u32; 2],
    extent: [u32; 2],
    // Current side, current lens admitted, prior lens admitted, history valid.
    state: [u32; 4],
    hull_count: [u32; 4],
    hulls: [HullHistory; HULLS],
}

#[derive(Clone, Copy)]
struct Sample {
    projection: [[f32; 4]; 4],
    extent: [u32; 2],
    admitted: bool,
}

pub(crate) struct History {
    texture: wgpu::Texture,
    image: wgpu::TextureView,
    buffer: wgpu::Buffer,
    capacity: [u32; 2],
    accepted: Option<Sample>,
    recorded: Option<Sample>,
    side: u32,
    compare: bool,
}

impl History {
    pub(super) const PARAMETERS: u32 = 36;
    pub(crate) fn new(surface: &SceneSurface<'_>) -> Self {
        let capacity = surface.render_capacity.unwrap_or([1; 2]);
        let device = surface.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water lens coverage history"),
            size: wgpu::Extent3d {
                width: capacity[0],
                height: capacity[1],
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let image = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water lens history inputs"),
            size: size_of::<Parameters>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            texture,
            image,
            buffer,
            capacity,
            accepted: None,
            recorded: None,
            side: 0,
            compare: false,
        }
    }

    pub(crate) fn needs_capacity(&self, extent: [u32; 2]) -> bool {
        extent[0] > self.capacity[0] || extent[1] > self.capacity[1]
    }

    pub(crate) fn bytes(&self) -> u64 {
        8 * u64::from(self.capacity[0]) * u64::from(self.capacity[1]) + self.buffer.size()
    }

    pub(crate) fn layout() -> [wgpu::BindGroupLayoutEntry; 2] {
        [
            // Lens, foam and wake share the surface pipeline on the portable recipe.
            binding::storage(
                Self::PARAMETERS,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                true,
                size_of::<Parameters>() as u64,
            ),
            binding::texture(
                COVERAGE,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2Array,
            ),
        ]
    }

    pub(crate) fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 2] {
        [
            wgpu::BindGroupEntry {
                binding: Self::PARAMETERS,
                resource: self.buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: COVERAGE,
                resource: wgpu::BindingResource::TextureView(&self.image),
            },
        ]
    }

    pub(super) fn output_layout() -> wgpu::BindGroupLayoutEntry {
        binding::storage_texture(
            OUTPUT,
            wgpu::ShaderStages::COMPUTE,
            wgpu::StorageTextureAccess::WriteOnly,
            wgpu::TextureFormat::R32Float,
            wgpu::TextureViewDimension::D2Array,
        )
    }

    pub(super) fn output_entry(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: OUTPUT,
            resource: wgpu::BindingResource::TextureView(&self.image),
        }
    }

    pub(crate) fn resolve_pass() -> AfterOpaquePass {
        AfterOpaquePass {
            name: "water lens coverage".into(),
            kind: AfterOpaqueKind::Compute,
            cadence: EffectCadence::Skippable,
            accesses: Vec::new(),
            depth: false,
            write_depth: false,
            refraction: false,
            images: AfterOpaqueImages::None,
        }
    }

    pub(crate) fn compare_pass() -> AfterOpaquePass {
        AfterOpaquePass {
            name: "water lens medium rejection".into(),
            kind: AfterOpaqueKind::Render,
            cadence: EffectCadence::Skippable,
            depth: true,
            ..Self::resolve_pass()
        }
    }

    pub(crate) fn declare(
        &self,
        graph: &mut EffectGraph,
        lens_inputs: &[EffectAccess],
    ) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::of_texture(&self.texture),
            ResourceScope::Persistent {
                owner: 0x6c65_6e63,
                epoch: 0,
                initialized: true,
            },
        ));
        let read = EffectAccess {
            resource,
            range: 0..2,
            kind: AccessKind::SampledRead,
            view: Some(wgpu::TextureViewDimension::D2Array),
            history: None,
        };
        let mut resolve = Self::resolve_pass();
        resolve.accesses.extend_from_slice(lens_inputs);
        resolve.accesses.push(EffectAccess {
            kind: AccessKind::StorageWrite,
            ..read.clone()
        });
        graph.after_opaque.push(resolve);
        read
    }

    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        admitted: bool,
        view_reset: bool,
        opaque: &OpticsBodies,
    ) {
        let current = Sample {
            projection: frame.view_proj,
            extent: frame.render_extent,
            admitted,
        };
        let before = self.accepted.filter(|_| !view_reset);
        self.compare = before.is_some_and(|before| before.admitted || current.admitted);
        let mut inputs = Parameters::zeroed();
        inputs.extent = frame.render_extent;
        inputs.state = [
            1 - self.side,
            u32::from(admitted),
            0,
            u32::from(self.compare),
        ];
        if let Some(before) = before {
            inputs.before_extent = before.extent;
            inputs.before_projection = before.projection;
            inputs.state[2] = u32::from(before.admitted);
        }
        if self.compare {
            inputs.hull_count[0] = opaque.copy_hull_history(&mut inputs.hulls);
        }
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&inputs));
        self.recorded = Some(current);
    }

    pub(crate) fn compares(&self) -> bool {
        self.compare
    }

    pub(crate) fn submitted(&mut self, history_advanced: bool) {
        if history_advanced {
            self.accepted = self.recorded.take();
            self.side = 1 - self.side;
        }
    }
}
