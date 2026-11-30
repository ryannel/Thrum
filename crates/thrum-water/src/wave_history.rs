//! Displacement inputs from the view accepted by reconstruction.
use crate::records::Parameters;
use thrum_render::{binding, runtime::DeviceSite};

const FIRST_BINDING: u32 = 33;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sample {
    parameters: Parameters,
    camera: [f32; 4],
}

pub(super) struct WaveHistory {
    fields: [(wgpu::Texture, u32); 2],
    views: [wgpu::TextureView; 2],
    parameters: wgpu::Buffer,
    recorded: Option<Sample>,
    accepted: Option<Sample>,
    copy_pending: bool,
}

impl WaveHistory {
    pub(super) fn new(device: &DeviceSite, ambient: &thrum_sea::Ambient, rain: bool) -> Self {
        let fields = std::array::from_fn(|index| {
            let mip = if rain && index == 0 {
                u32::from(thrum_sea::rain::WIND_BASE_MIP)
            } else {
                0
            };
            let source = ambient.filtered_texture(index).expect("wave field");
            let size = source.size();
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("accepted water displacement"),
                size: wgpu::Extent3d {
                    width: size.width >> mip,
                    height: size.height >> mip,
                    depth_or_array_layers: if index == 0 {
                        15
                    } else {
                        size.depth_or_array_layers
                    },
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: source.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            (texture, mip)
        });
        let views = fields
            .each_ref()
            .map(|(texture, _)| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let parameters = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("accepted water parameters"),
            size: size_of::<Sample>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            fields,
            views,
            parameters,
            recorded: None,
            accepted: None,
            copy_pending: false,
        }
    }

    pub(super) fn layout() -> [wgpu::BindGroupLayoutEntry; 3] {
        let stages = wgpu::ShaderStages::VERTEX;
        let texture = |slot| {
            binding::texture(
                slot,
                stages,
                wgpu::TextureSampleType::Float { filterable: true },
                wgpu::TextureViewDimension::D2Array,
            )
        };
        [
            binding::uniform(FIRST_BINDING, stages, 0),
            texture(FIRST_BINDING + 1),
            texture(FIRST_BINDING + 2),
        ]
    }

    pub(super) fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 3] {
        std::array::from_fn(|index| wgpu::BindGroupEntry {
            binding: [FIRST_BINDING, FIRST_BINDING + 1, FIRST_BINDING + 2][index],
            resource: if index == 0 {
                self.parameters.as_entire_binding()
            } else {
                wgpu::BindingResource::TextureView(&self.views[index - 1])
            },
        })
    }

    pub(super) fn record(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        ambient: &thrum_sea::Ambient,
        parameters: &Parameters,
        [x, y, z]: [f32; 3],
    ) {
        if let Some(accepted) = &self.accepted {
            queue.write_buffer(&self.parameters, 0, bytemuck::bytes_of(accepted));
        }
        if self.copy_pending {
            // Copy before this encoder can replace any of the accepted wave
            // planes. A discarded encoder leaves the copy pending.
            for (index, (target, mip_level)) in self.fields.iter().enumerate() {
                let source = ambient.filtered_texture(index).expect("wave field");
                encoder.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        mip_level: *mip_level,
                        ..source.as_image_copy()
                    },
                    target.as_image_copy(),
                    target.size(),
                );
            }
        }
        self.recorded = Some(Sample {
            parameters: *parameters,
            camera: [x, y, z, 0.0],
        });
    }

    pub(super) fn submitted(&mut self, history_advanced: bool) {
        if history_advanced {
            self.accepted = self.recorded.take();
        }
        // A fixed capture can overwrite the current wave planes. Its encoder
        // has preserved the last accepted input if the copy was pending.
        self.copy_pending = history_advanced;
    }

    pub(super) fn resource_bytes(&self) -> impl Iterator<Item = (String, u64)> + '_ {
        self.fields
            .iter()
            .zip(["wind", "long"])
            .map(|((texture, _), name)| {
                let extent = texture.size();
                (
                    format!("accepted water {name} displacement"),
                    u64::from(extent.width)
                        * u64::from(extent.height)
                        * u64::from(extent.depth_or_array_layers)
                        * 8,
                )
            })
            .chain(std::iter::once((
                "accepted water parameters".into(),
                self.parameters.size(),
            )))
    }
}
