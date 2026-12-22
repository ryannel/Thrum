//! Lens coverage and optical-path rejection for the accepted view.
use super::cut_gpu::{BED_COLUMNS, Buffers, COVER};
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

/// Optional view of the same coverage image that the submitted water read.
/// Request before preparation. This neither schedules a transfer nor waits.
#[derive(Clone, Default)]
pub struct LensTap(std::sync::Arc<std::sync::Mutex<Option<(wgpu::Texture, u32)>>>);

impl LensTap {
    /// Texture and array layer of the last accepted coverage pass. The
    /// active view occupies the top-left rectangle of the texture. A
    /// positive sample is under water. When the cut slept there is no image.
    /// # Panics
    /// If a prior observer panicked while holding the tap.
    #[must_use]
    pub fn latest(&self) -> Option<(wgpu::Texture, u32)> {
        self.0.lock().expect("water lens tap").clone()
    }

    pub(crate) fn clear(&self) {
        *self.0.lock().expect("water lens tap") = None;
    }
}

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
    // The lens draw consumes the first two words as a vertex. The cut writes
    // them atomically after this upload clears them.
    cut: [u32; 4],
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
    valid: bool,
    tap: Option<LensTap>,
}

impl History {
    pub(super) const PARAMETERS: u32 = 36;
    // The portable surface has no free fragment storage slot for displaced
    // faces. Read the cut header, frame inputs and bed light through the lens
    // history slot already available to every draw. Faces start after this range.
    pub(super) const PREFIX_BYTES: u64 =
        size_of::<Parameters>() as u64 + (BED_COLUMNS * COVER) as u64 * 16;
    pub(crate) fn new(surface: &SceneSurface<'_>, tap: Option<&LensTap>, cut: &Buffers) -> Self {
        Self::target(
            surface.device,
            surface.render_capacity.unwrap_or([1; 2]),
            cut.output.clone(),
            tap.cloned(),
        )
    }

    fn target(
        device: &thrum_render::runtime::DeviceSite,
        capacity: [u32; 2],
        buffer: wgpu::Buffer,
        tap: Option<LensTap>,
    ) -> Self {
        let observation = if tap.is_some() {
            wgpu::TextureUsages::COPY_SRC
        } else {
            wgpu::TextureUsages::empty()
        };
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
            usage: observation
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let image = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            image,
            buffer,
            capacity,
            accepted: None,
            recorded: None,
            side: 0,
            compare: false,
            tap,
            valid: false,
        }
    }

    pub(crate) fn history_valid(&self) -> bool {
        self.valid
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize(
        &self,
        extent: [u32; 2],
    ) -> impl FnOnce(&thrum_render::runtime::DeviceSite) -> Self + use<> {
        let capacity = std::array::from_fn(|i| self.capacity[i].max(extent[i]));
        let tap = self.tap.clone();
        let buffer = self.buffer.clone();
        move |device| Self::target(device, capacity, buffer, tap)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn descriptor(&self) -> ResourceDescriptor {
        ResourceDescriptor::of_texture(&self.texture)
    }

    pub(crate) fn needs_capacity(&self, extent: [u32; 2]) -> bool {
        extent[0] > self.capacity[0] || extent[1] > self.capacity[1]
    }

    pub(crate) fn bytes(&self) -> u64 {
        // Cut::resource_bytes counts the shared buffer.
        8 * u64::from(self.capacity[0]) * u64::from(self.capacity[1])
    }

    pub(crate) fn layout() -> [wgpu::BindGroupLayoutEntry; 2] {
        [
            // Lens, foam and wake share the surface pipeline on the portable recipe.
            binding::storage(
                Self::PARAMETERS,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                true,
                Self::PREFIX_BYTES,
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
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &self.buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(Self::PREFIX_BYTES),
                }),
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
        self.valid = before.is_some();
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
            if let Some(tap) = &self.tap {
                *tap.0.lock().expect("water lens tap") = self
                    .accepted
                    .filter(|frame| frame.admitted)
                    .map(|_| (self.texture.clone(), self.side));
            }
        }
    }
}
