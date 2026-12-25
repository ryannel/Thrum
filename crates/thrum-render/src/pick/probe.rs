//! The private pictures a pick draws into, and the few bytes it reads back.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use super::{QUERIES, Thing};
use crate::render_config::{DEPTH_FORMAT, SCENE_FORMAT};

/// One pixel's place in the buffer that is read back.
const PIXEL: u64 = 16;
/// Room for each layer twice, the interface's among them, and the solid colour and place.
const ROOM: u64 = PIXEL * (4 * super::MOST_LAYERS as u64 + 2);

const COLOUR: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::COPY_SRC);

/// Pictures as large as the frame's own, so that a fragment finds itself where the frame had it.
/// They hold no frame, and go when nobody has asked for a while.
pub(crate) struct Scratch {
    extent: [u32; 2],
    colour: Vec<wgpu::Texture>,
    /// The solid things' depth, and a second one for a layer that writes its own.
    depth: Vec<wgpu::Texture>,
}

impl Scratch {
    const fn new(extent: [u32; 2]) -> Self {
        Self {
            extent,
            colour: Vec::new(),
            depth: Vec::new(),
        }
    }

    fn texture(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pick"),
            size: wgpu::Extent3d {
                width: self.extent[0],
                height: self.extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    }

    /// A colour picture of this format, made the first time it is asked for.
    pub(crate) fn colour(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        let known = self.colour.iter().find(|known| known.format() == format);
        if let Some(texture) = known {
            return texture.clone();
        }
        let texture = self.texture(device, format, COLOUR);
        self.colour.push(texture.clone());
        texture
    }

    /// The solid things' depth, or the copy of it that a layer may write.
    pub(crate) fn depth(&mut self, device: &wgpu::Device, copy: bool) -> wgpu::Texture {
        while self.depth.len() <= usize::from(copy) {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST;
            self.depth.push(self.texture(device, DEPTH_FORMAT, usage));
        }
        self.depth[usize::from(copy)].clone()
    }
}

/// How a pixel that was read back is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stored {
    /// Four halves, in linear light.
    Half,
    /// Four bytes, whose colours are encoded for a display.
    Srgb,
}

impl Stored {
    pub(crate) fn of(format: wgpu::TextureFormat) -> Self {
        if format == SCENE_FORMAT {
            Self::Half
        } else {
            Self::Srgb
        }
    }

    fn read(self, bytes: &[u8]) -> [f32; 4] {
        match self {
            Self::Half => std::array::from_fn(|channel| {
                let at = channel * 2;
                half(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
            }),
            Self::Srgb => std::array::from_fn(|channel| {
                let value = f32::from(bytes[channel]) / 255.0;
                if channel == 3 || value <= 0.040_45 {
                    if channel == 3 { value } else { value / 12.92 }
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            }),
        }
    }
}

/// A half as a float.
fn half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
    let (exponent, mantissa) = (i32::from(bits >> 10 & 0x1f), f32::from(bits & 0x3ff));
    sign * match exponent {
        0 => mantissa * 2.0_f32.powi(-24),
        31 => f32::MAX,
        _ => (1.0 + mantissa / 1024.0) * 2.0_f32.powi(exponent - 15),
    }
}

/// One thing in front of the solid ones, drawn alone.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub(crate) thing: Thing,
    pub(crate) bounds: Option<[f32; 4]>,
    pub(crate) stored: Stored,
    /// Where it lies over nothing, with what it leaves of nothing's own alpha.
    over_nothing: u64,
    /// Where it lies over white, for one whose alpha says nothing.
    over_white: Option<u64>,
    /// Whether it is painted over the picture after the scene is developed.
    pub(crate) painted: bool,
}

/// What a layer did to the pixel, in its own light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Laid {
    pub(crate) colour: [f32; 3],
    pub(crate) covers: f32,
}

/// The recording of one pick.
pub(crate) struct Probes<'e> {
    pub(crate) device: &'e wgpu::Device,
    pub(crate) encoder: &'e mut wgpu::CommandEncoder,
    scratch: &'e mut Vec<Scratch>,
    /// Which of the scratch pictures is drawn on, and where on them the pixel is.
    on: usize,
    pub(crate) pixel: [u32; 2],
    read: wgpu::Buffer,
    next: u64,
    /// What each window of queries saw.
    queries: Vec<wgpu::Buffer>,
    pub(crate) layers: Vec<Layer>,
}

impl<'e> Probes<'e> {
    pub(crate) fn new(
        device: &'e wgpu::Device,
        encoder: &'e mut wgpu::CommandEncoder,
        scratch: &'e mut Vec<Scratch>,
    ) -> Self {
        Self {
            device,
            encoder,
            scratch,
            on: 0,
            pixel: [0; 2],
            read: landing_buffer(device, ROOM),
            next: 0,
            queries: Vec::new(),
            layers: Vec::new(),
        }
    }

    /// Draw on pictures of this size from now on, at this pixel of them.
    pub(crate) fn on(&mut self, extent: [u32; 2], pixel: [u32; 2]) {
        let known = self.scratch.iter().position(|held| held.extent == extent);
        self.on = known.unwrap_or_else(|| {
            self.scratch.push(Scratch::new(extent));
            self.scratch.len() - 1
        });
        self.pixel = pixel;
    }

    pub(crate) fn colour(&mut self, format: wgpu::TextureFormat) -> wgpu::Texture {
        self.scratch[self.on].colour(self.device, format)
    }

    pub(crate) fn depth(&mut self, copy: bool) -> wgpu::Texture {
        self.scratch[self.on].depth(self.device, copy)
    }

    fn place(&mut self) -> Option<u64> {
        let at = self.next;
        self.next += PIXEL;
        (self.next <= ROOM).then_some(at)
    }

    /// Read the pixel of a scratch picture.
    pub(crate) fn copy(&mut self, texture: &wgpu::Texture) -> Option<u64> {
        let at = self.place()?;
        self.encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: self.pixel[0],
                    y: self.pixel[1],
                    z: 0,
                },
                ..texture.as_image_copy()
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: at,
                    // Metal copies nothing from a row that has no length.
                    bytes_per_row: Some(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        Some(at)
    }

    /// Read back the first bytes of a buffer that a shader wrote.
    pub(crate) fn copy_buffer(&mut self, buffer: &wgpu::Buffer) -> Option<u64> {
        let at = self.place()?;
        self.encoder
            .copy_buffer_to_buffer(buffer, 0, &self.read, at, PIXEL);
        Some(at)
    }

    /// Read back what the next queries saw.
    pub(crate) fn resolve(&mut self, queries: &wgpu::QuerySet, count: u32) {
        let bytes = u64::from(count.max(1)) * 8;
        let resolved = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pick queries"),
            size: bytes,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = landing_buffer(self.device, bytes);
        if count > 0 {
            self.encoder
                .resolve_query_set(queries, 0..count, &resolved, 0);
            self.encoder
                .copy_buffer_to_buffer(&resolved, 0, &read, 0, bytes);
        }
        self.queries.push(read);
    }

    /// Draw one layer alone over nothing. Its pipeline writes alpha as it covers.
    pub(crate) fn paint(
        &mut self,
        format: wgpu::TextureFormat,
        thing: Thing,
        bounds: Option<[f32; 4]>,
        painted: bool,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let texture = self.colour(format);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        {
            let mut pass = self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pick layer"),
                color_attachments: &[Some(attachment(&view, wgpu::Color::TRANSPARENT, true))],
                ..wgpu::RenderPassDescriptor::default()
            });
            pass.set_scissor_rect(self.pixel[0], self.pixel[1], 1, 1);
            draw(&mut pass);
        }
        if let Some(over_nothing) = self.copy(&texture) {
            self.layers.push(Layer {
                thing,
                bounds,
                stored: Stored::of(format),
                over_nothing,
                over_white: None,
                painted,
            });
        }
    }

    /// Keep a layer that was drawn over black and over white.
    pub(crate) fn layer(&mut self, thing: Thing, bounds: Option<[f32; 4]>, places: [u64; 2]) {
        self.layers.push(Layer {
            thing,
            bounds,
            stored: Stored::Half,
            over_nothing: places[0],
            over_white: Some(places[1]),
            painted: false,
        });
    }

    /// Ask for the bytes once the submission is done.
    pub(crate) fn finish(self) -> (Landing, Vec<Layer>) {
        let mut buffers = self.queries;
        buffers.push(self.read);
        let failed = Arc::new(AtomicBool::new(false));
        let left = Arc::new(AtomicUsize::new(buffers.len()));
        for buffer in &buffers {
            let (failed, left) = (Arc::clone(&failed), Arc::clone(&left));
            self.encoder
                .map_buffer_on_submit(buffer, wgpu::MapMode::Read, .., move |mapped| {
                    if mapped.is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                    left.fetch_sub(1, Ordering::Release);
                });
        }
        (
            Landing {
                buffers,
                left,
                failed,
            },
            self.layers,
        )
    }
}

fn landing_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pick answer"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(crate) const fn attachment(
    view: &wgpu::TextureView,
    clear: wgpu::Color,
    keep: bool,
) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear),
            store: if keep {
                wgpu::StoreOp::Store
            } else {
                wgpu::StoreOp::Discard
            },
        },
    }
}

/// The bytes on their way back.
pub(crate) struct Landing {
    buffers: Vec<wgpu::Buffer>,
    left: Arc<AtomicUsize>,
    failed: Arc<AtomicBool>,
}

impl Landing {
    /// The bytes, once they are here, or `Err` when the device lost them.
    pub(crate) fn take(&mut self) -> Option<Result<Bytes, ()>> {
        if self.left.load(Ordering::Acquire) != 0 {
            return None;
        }
        if self.failed.load(Ordering::Relaxed) {
            return Some(Err(()));
        }
        let mut held = Vec::with_capacity(self.buffers.len());
        for buffer in self.buffers.drain(..) {
            let Ok(view) = buffer.slice(..).get_mapped_range() else {
                return Some(Err(()));
            };
            held.push(view.to_vec());
            drop(view);
            buffer.unmap();
        }
        let values = held.pop()?;
        Some(Ok(Bytes {
            queries: held,
            values,
        }))
    }
}

/// What came back.
pub(crate) struct Bytes {
    queries: Vec<Vec<u8>>,
    values: Vec<u8>,
}

impl Bytes {
    /// Whether anything of a query's draw passed.
    pub(crate) fn passed(&self, query: usize) -> bool {
        let at = query % QUERIES * 8;
        let window = self.queries.get(query / QUERIES);
        window
            .and_then(|window| window.get(at..at + 8))
            .is_some_and(|count| count.iter().any(|&byte| byte != 0))
    }

    pub(crate) fn float(&self, at: u64) -> f32 {
        let at = usize::try_from(at).unwrap_or(0);
        f32::from_le_bytes([
            self.values[at],
            self.values[at + 1],
            self.values[at + 2],
            self.values[at + 3],
        ])
    }

    pub(crate) fn colour(&self, at: u64, stored: Stored) -> [f32; 4] {
        stored.read(&self.values[usize::try_from(at).unwrap_or(0)..])
    }

    /// What a layer did to the pixel.
    pub(crate) fn laid(&self, layer: &Layer) -> Laid {
        let [r, g, b, a] = self.colour(layer.over_nothing, layer.stored);
        let covers = layer.over_white.map_or(a, |at| {
            // What is left of the white is what it lets through.
            let white = self.colour(at, layer.stored);
            1.0 - ((white[0] - r) + (white[1] - g) + (white[2] - b)) / 3.0
        });
        Laid {
            colour: [r, g, b],
            covers: covers.clamp(0.0, 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_says_what_it_adds_and_what_it_hides() {
        // The powers of two that are used here, as halves.
        let half_of = |value: f32| -> [u8; 2] {
            let known = [
                (0.0_f32, 0_u16),
                (0.25, 13),
                (0.5, 14),
                (1.0, 15),
                (2.0, 16),
            ];
            let of = known
                .iter()
                .find(|(known, _)| known.to_bits() == value.to_bits());
            (of.expect("a known half").1 << 10).to_le_bytes()
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
        let row = |values: [f32; 4]| {
            let mut bytes: Vec<u8> = values.into_iter().flat_map(half_of).collect();
            bytes.resize(16, 0);
            bytes
        };
        let layer = |stored, over_white| Layer {
            thing: Thing::Sky,
            bounds: None,
            stored,
            over_nothing: 0,
            over_white,
            painted: false,
        };
        let of = |values| Bytes {
            queries: Vec::new(),
            values,
        };
        // Half red glass: a quarter of red, and half of the white still there.
        let glass = [row([0.25, 0.0, 0.0, 0.0]), row([0.5, 0.5, 0.5, 0.0])].concat();
        let glass = of(glass).laid(&layer(Stored::Half, Some(16)));
        assert!(near(glass.colour, [0.25, 0.0, 0.0]), "{glass:?}");
        assert!((glass.covers - 0.583).abs() < 0.01, "{glass:?}");
        // A glow adds and hides nothing.
        let glow = [row([1.0; 4]), row([2.0; 4])].concat();
        let glow = of(glow).laid(&layer(Stored::Half, Some(16)));
        assert!(glow.covers.abs() < 0.01 && near(glow.colour, [1.0; 3]));
        let paint = of(vec![255, 0, 0, 128]).laid(&layer(Stored::Srgb, None));
        assert!((paint.covers - 0.5).abs() < 0.01 && near(paint.colour, [1.0, 0.0, 0.0]));
    }
}
