//! The bindings of the trace, kept so that a new size can bind its own textures.
use super::{TRACE, temporal};

#[derive(Clone)]
enum FixedResource {
    Buffer(wgpu::Buffer, wgpu::BufferAddress, Option<wgpu::BufferSize>),
    View(wgpu::TextureView),
    Sampler(wgpu::Sampler),
}

impl FixedResource {
    fn binding(&self) -> wgpu::BindingResource<'_> {
        match self {
            Self::Buffer(buffer, offset, size) => {
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: *offset,
                    size: *size,
                })
            }
            Self::View(view) => wgpu::BindingResource::TextureView(view),
            Self::Sampler(sampler) => wgpu::BindingResource::Sampler(sampler),
        }
    }
}

const FRESH_BINDINGS: [u32; 2] = [3, 4];

/// The trace's bindings that the pass before it uses: the layer's parameters, this frame's stops,
/// the light of the sky, which the air under an open sky shows, the ground's frame and the list of
/// land.
pub(super) const SURFACE: [u32; 6] = [
    0,
    FRESH_BINDINGS[0],
    FRESH_BINDINGS[1],
    10,
    crate::ground::lighting::FIRST + 1,
    temporal::REJECTED,
];

/// What the trace reads and writes.
pub(super) struct TraceGroups {
    /// The weather, its light, this frame's stops and the list of land to trace.
    /// The sky overlay and the light cache's fill read these too.
    pub(super) weather: wgpu::BindGroup,
    /// What the pass before it reads and writes, by history side, where land keeps its stops.
    pub(super) surface: Option<[wgpu::BindGroup; 2]>,
}

#[derive(Clone)]
pub(super) struct TraceBindings {
    weather: wgpu::BindGroupLayout,
    /// The layout of the pass that keeps or lists land, and which of the entries it shares.
    surface: Option<(wgpu::BindGroupLayout, Vec<u32>)>,
    fixed: Vec<(u32, FixedResource)>,
}

impl TraceBindings {
    /// Keep every entry but those of the textures that a new size replaces.
    pub(super) fn new(
        weather: &wgpu::BindGroupLayout,
        surface: Option<(&wgpu::BindGroupLayout, Vec<u32>)>,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) -> Self {
        let fixed = entries
            .iter()
            .map(|entry| {
                let resource = match &entry.resource {
                    wgpu::BindingResource::Buffer(binding) => {
                        FixedResource::Buffer(binding.buffer.clone(), binding.offset, binding.size)
                    }
                    wgpu::BindingResource::TextureView(view) => {
                        FixedResource::View((*view).clone())
                    }
                    wgpu::BindingResource::Sampler(sampler) => {
                        FixedResource::Sampler((*sampler).clone())
                    }
                    _ => unreachable!(
                        "cloud trace uses only individual textures, buffers and samplers"
                    ),
                };
                (entry.binding, resource)
            })
            .collect();
        Self {
            weather: weather.clone(),
            surface: surface.map(|(layout, shared)| (layout.clone(), shared)),
            fixed,
        }
    }

    pub(super) fn bind(
        &self,
        device: &wgpu::Device,
        fresh: &[wgpu::Texture; 2],
        history: &temporal::Targets,
    ) -> TraceGroups {
        let views = fresh.each_ref().map(super::stop_view);
        let mut entries: Vec<_> = self
            .fixed
            .iter()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: resource.binding(),
            })
            .collect();
        entries.extend(
            FRESH_BINDINGS
                .into_iter()
                .zip(&views)
                .map(|(binding, view)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                }),
        );
        entries.extend(history.rejected());
        let bind = |layout, entries: &[wgpu::BindGroupEntry<'_>]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(TRACE),
                layout,
                entries,
            })
        };
        TraceGroups {
            weather: bind(&self.weather, &entries),
            surface: self.surface.as_ref().map(|(layout, shared)| {
                entries.retain(|entry| shared.contains(&entry.binding));
                std::array::from_fn(|side| {
                    bind(layout, &[&entries[..], &history.kept(side)].concat())
                })
            }),
        }
    }
}
