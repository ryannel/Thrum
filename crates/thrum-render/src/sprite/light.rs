//! Light and darkness in a 2D scene (RENDER-2D mechanism 10). A lit scene draws
//! its light buffer in the light pass before the sprite pass: the pass clears it
//! to the picture's ambient colour and adds each light in view as one instanced
//! quad. The sprite pass's lit variant multiplies what it draws by the buffer.
//! A scene that declares no lighting prepares none of this.

use super::SpriteView;
use crate::{
    error::RenderError,
    graph::{CompiledPass, GraphColorAttachment, PipelineKey, ResourceId},
    records::SpriteLight as GpuLight,
    timing::GpuTimings,
};

pub(crate) const PASS: &str = crate::pass_key::PassKey::SpriteLights.constant_name();

/// How many lights one picture may hold unless the scene says otherwise.
pub const DEFAULT_LIGHT_CAPACITY: u32 = 256;

/// The fraction of a cone's half angle that has the light's full brightness.
/// Its sides then fall as softly as the light falls with distance.
pub const CONE_FULL_FRACTION: f32 = 0.5;

/// A round light's cone: every angle up to a half turn lies inside it.
const ROUND: [f32; 2] = [4.0, 5.0];

/// A 2D scene's declaration that it is lit, made when the scene is prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteLighting {
    /// The light buffer at the view's own extent rather than half of it on each
    /// axis, for a scene that wants a cone's edge as sharp as its pixels.
    pub sharp: bool,
    /// How many lights one picture may hold. Lights past it are dropped and counted.
    pub capacity: u32,
}

impl Default for SpriteLighting {
    fn default() -> Self {
        Self {
            sharp: false,
            capacity: DEFAULT_LIGHT_CAPACITY,
        }
    }
}

/// The spread of a cone light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteCone {
    /// Counterclockwise angle of the cone's axis from world X, in radians.
    pub direction: f32,
    /// The whole angle between the cone's sides, in radians.
    pub angle: f32,
}

/// One light for one picture, where that picture shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteLight {
    /// World position of the light's centre.
    pub position: [f64; 2],
    /// Scene-linear colour at full brightness. Channels may be above one.
    pub colour: [f32; 3],
    /// World distance at which the light reaches zero.
    pub radius: f32,
    /// World distance within which the light has its full colour.
    pub inner: f32,
    /// A cone's axis and angle, or `None` for a round light.
    pub cone: Option<SpriteCone>,
}

impl SpriteLight {
    /// A round light whose brightness falls from its centre to zero at `radius`.
    #[must_use]
    pub const fn point(position: [f64; 2], colour: [f32; 3], radius: f32) -> Self {
        Self {
            position,
            colour,
            radius,
            inner: 0.0,
            cone: None,
        }
    }

    fn record(&self, centre: [f64; 2]) -> Option<GpuLight> {
        let valid = self.position.iter().all(|value| value.is_finite())
            && self
                .colour
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
            && self.radius.is_finite()
            && self.radius > 0.0
            && self.inner.is_finite()
            && self.inner >= 0.0
            && self.cone.is_none_or(|cone| {
                cone.direction.is_finite()
                    && cone.angle.is_finite()
                    && cone.angle > 0.0
                    && cone.angle <= std::f32::consts::TAU
            });
        if !valid {
            return None;
        }
        let (direction, cone) = self.cone.map_or(([1.0, 0.0], ROUND), |cone| {
            let half = 0.5 * cone.angle;
            let (sin, cos) = cone.direction.sin_cos();
            ([cos, sin], [CONE_FULL_FRACTION * half, half])
        });
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a light near the view keeps its view-relative place in f32"
        )]
        let relative = [0, 1].map(|axis| (self.position[axis] - centre[axis]) as f32);
        Some(GpuLight {
            colour: [self.colour[0], self.colour[1], self.colour[2], 0.0],
            centre: relative,
            direction,
            radius: self.radius,
            inner: self.inner.min(self.radius),
            cone,
        })
    }
}

/// A picture's ambient colour and its lights, given with its rows.
#[derive(Clone, Copy, Debug)]
pub struct SpritePictureLighting<'a> {
    /// Scene-linear colour of the light that falls everywhere. White leaves colours as authored.
    pub ambient: [f32; 3],
    /// This picture's lights, packed in this order up to the scene's capacity.
    pub lights: &'a [SpriteLight],
}

impl Default for SpritePictureLighting<'_> {
    fn default() -> Self {
        Self {
            ambient: [1.0; 3],
            lights: &[],
        }
    }
}

/// What one picture's packing did with its lights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LightCounts {
    pub(crate) packed: u32,
    pub(crate) dropped: u32,
    pub(crate) out_of_view: u32,
    /// Output pixels the packed lights' quads cover inside the view, summed over
    /// the lights, so overlapping quads count once for each light.
    pub(crate) covered_pixels: f64,
}

/// The CPU side of the light pass: a picture's lights, packed for the GPU in
/// storage reserved when the scene is prepared.
pub(crate) struct LightPacker {
    packed: Vec<GpuLight>,
    capacity: usize,
}

impl LightPacker {
    pub(crate) fn new(capacity: u32) -> Self {
        let capacity = capacity as usize;
        Self {
            packed: Vec::with_capacity(capacity),
            capacity,
        }
    }

    /// Pack the lights in view in the order given, up to the capacity. A light
    /// whose quad lies wholly outside the view costs nothing and is counted as
    /// out of view; one past the capacity, or not valid, is counted as dropped.
    pub(crate) fn pack(
        &mut self,
        lights: &[SpriteLight],
        view: SpriteView,
        extent: [u32; 2],
    ) -> LightCounts {
        self.packed.clear();
        let half = extent.map(|side| f64::from(side) / (2.0 * f64::from(view.pixels_per_unit)));
        let mut counts = LightCounts::default();
        for light in lights {
            let Some(record) = light.record(view.centre) else {
                counts.dropped = counts.dropped.saturating_add(1);
                continue;
            };
            let radius = f64::from(light.radius);
            if (0..2)
                .any(|axis| (light.position[axis] - view.centre[axis]).abs() - radius >= half[axis])
            {
                counts.out_of_view = counts.out_of_view.saturating_add(1);
                continue;
            }
            if self.packed.len() == self.capacity {
                counts.dropped = counts.dropped.saturating_add(1);
                continue;
            }
            self.packed.push(record);
            let pixels_per_unit = f64::from(view.pixels_per_unit);
            let [width, height] = [0, 1].map(|axis| {
                let near = (light.position[axis] - view.centre[axis] - radius).max(-half[axis]);
                let far = (light.position[axis] - view.centre[axis] + radius).min(half[axis]);
                (far - near).max(0.0) * pixels_per_unit
            });
            counts.covered_pixels += width * height;
        }
        counts.packed = u32::try_from(self.packed.len()).unwrap_or(u32::MAX);
        counts
    }

    pub(crate) fn packed(&self) -> &[GpuLight] {
        &self.packed
    }
}

/// The light pass's prepared pipeline and light storage.
pub(crate) struct LightPass {
    pub(crate) key: PipelineKey,
    pipeline: crate::runtime::RenderPipeline,
    buffer: wgpu::Buffer,
    packer: LightPacker,
    sharp: bool,
}

/// One target's light buffer, its light-pass inputs and this picture's values.
pub(crate) struct LightBindings {
    pub(crate) view: wgpu::TextureView,
    group: wgpu::BindGroup,
    ambient: [f32; 3],
    count: u32,
}

impl LightPass {
    pub(crate) fn prepare(
        device: &crate::runtime::DeviceSite,
        lighting: SpriteLighting,
        key: PipelineKey,
        max_binding: u64,
    ) -> Result<Self, RenderError> {
        let bytes = u64::from(lighting.capacity.max(1)) * size_of::<GpuLight>() as u64;
        if bytes > max_binding {
            return Err(RenderError::SpriteRowStorageLimit);
        }
        let shader = crate::shaders::Shader::SpriteLights.compile(device, PASS);
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: crate::render_config::SCENE_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite lights"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            key,
            pipeline,
            buffer,
            packer: LightPacker::new(lighting.capacity),
            sharp: lighting.sharp,
        })
    }

    pub(crate) fn target_inputs(&self) -> Self {
        Self {
            key: self.key,
            pipeline: self.pipeline.clone(),
            buffer: self.buffer.clone(),
            packer: LightPacker::new(0),
            sharp: self.sharp,
        }
    }

    /// Bytes of light storage reserved when the scene was prepared.
    pub(crate) fn bytes(&self) -> u64 {
        self.buffer.size()
    }

    /// The light buffer's extent for an output of `extent`.
    pub(crate) fn extent(&self, extent: [u32; 2]) -> [u32; 2] {
        if self.sharp {
            extent
        } else {
            extent.map(|side| side.div_ceil(2))
        }
    }

    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        view: &wgpu::Buffer,
        light_buffer: wgpu::TextureView,
    ) -> LightBindings {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.buffer.as_entire_binding(),
                },
            ],
        });
        LightBindings {
            view: light_buffer,
            group,
            ambient: [1.0; 3],
            count: 0,
        }
    }

    /// Pack this picture's lights and write them over the last picture's.
    pub(crate) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        lighting: SpritePictureLighting<'_>,
        view: SpriteView,
        extent: [u32; 2],
        bindings: &mut LightBindings,
    ) -> Result<(LightCounts, usize), RenderError> {
        if !lighting
            .ambient
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
        {
            return Err(RenderError::InvalidSpriteAmbient);
        }
        let mut counts = self.packer.pack(lighting.lights, view, extent);
        let bytes = bytemuck::cast_slice(self.packer.packed());
        if !bytes.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytes);
        }
        bindings.ambient = lighting.ambient;
        bindings.count = counts.packed;
        let buffer = self.extent(extent);
        let scale = [0, 1].map(|axis| f64::from(buffer[axis]) / f64::from(extent[axis].max(1)));
        counts.covered_pixels *= scale[0] * scale[1];
        Ok((counts, bytes.len()))
    }

    pub(crate) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        compiled: &CompiledPass,
        resource: &ResourceId,
        bindings: &LightBindings,
        timings: Option<&mut GpuTimings>,
    ) -> Result<(), RenderError> {
        let [r, g, b] = bindings.ambient.map(f64::from);
        let mut pass = compiled
            .begin_render(
                encoder,
                [Some(GraphColorAttachment {
                    resource,
                    range: 0..1,
                    view: &bindings.view,
                    clear: wgpu::Color { r, g, b, a: 1.0 },
                })],
                None,
                self.key.device_generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        if bindings.count != 0 {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bindings.group, &[]);
            pass.draw(0..4, 0..bindings.count);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
