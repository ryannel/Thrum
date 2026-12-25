//! The views of a plant that stand in for it far off, drawn once from its own model in its own
//! materials when the device first holds it. Nobody has to make them, for a model of a file or for a
//! shape, and a model that is saved again gets new ones.

use thrum_render::memory::MemoryTally;
use thrum_render::runtime::DeviceSite;

use super::programs::Bakers;

/// Views along each side of the half sky they are spread over.
pub(super) const VIEWS: u32 = 6;
/// Texels along a side of a view.
pub(super) const SIDE: u32 = 256;
/// Sizes of a view, each half the one before.
const SIZES: u32 = 6;
pub(super) const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Colour and share, and the shape: `card.wgsl` says what is in either.
pub(super) struct Pictures {
    textures: [wgpu::Texture; 2],
    /// All of either, as a card reads it.
    pub(super) views: [wgpu::TextureView; 2],
}

fn texture(
    device: &DeviceSite,
    label: &str,
    side: u32,
    format: wgpu::TextureFormat,
    whole: bool,
) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if format == PICTURE {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: if whole { VIEWS * VIEWS } else { 1 },
        },
        mip_level_count: if whole { SIZES } else { 1 },
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn one(texture: &wgpu::Texture, layer: u32, size: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: layer,
        array_layer_count: Some(1),
        base_mip_level: size,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

impl Pictures {
    pub(super) fn new(device: &DeviceSite) -> Self {
        let textures = ["wood colours", "wood shapes"]
            .map(|label| texture(device, label, SIDE, PICTURE, true));
        let views = textures.each_ref().map(|texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        });
        Self { textures, views }
    }

    /// Record every view. `model` draws the plant for the view of this number.
    ///
    /// Each is drawn at twice its size first, so a texel knows how much of it is plant.
    pub(super) fn draw(
        &self,
        device: &DeviceSite,
        bakers: &Bakers,
        encoder: &mut wgpu::CommandEncoder,
        model: impl Fn(&mut wgpu::RenderPass<'_>, u32),
    ) {
        let large = ["wood view colour", "wood view shape"]
            .map(|label| texture(device, label, 2 * SIDE, PICTURE, false));
        let depth = texture(device, "wood view depth", 2 * SIDE, Bakers::DEPTH, false);
        let large = large.map(|texture| one(&texture, 0, 0));
        let depth = one(&depth, 0, 0);
        let halved = |from: [&wgpu::TextureView; 2]| {
            let bound = |binding: u32| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(from[binding as usize]),
            };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("wood halving"),
                layout: &bakers.halve_group,
                entries: &[bound(0), bound(1)],
            })
        };
        let first = halved(large.each_ref());
        for layer in 0..VIEWS * VIEWS {
            let mut pass = begin(encoder, large.each_ref(), Some(&depth));
            model(&mut pass, layer);
            drop(pass);
            let mut group = first.clone();
            for size in 0..SIZES {
                let views = self.textures.each_ref().map(|all| one(all, layer, size));
                let mut pass = begin(encoder, views.each_ref(), None);
                pass.set_pipeline(bakers.halve());
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..3, 0..1);
                drop(pass);
                group = halved(views.each_ref());
            }
        }
    }

    pub(super) fn memory(&self, held: &mut MemoryTally) {
        for texture in &self.textures {
            held.texture("views of far plants", texture);
        }
    }
}

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    pictures: [&wgpu::TextureView; 2],
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'e> {
    let colours = pictures.map(|view| {
        Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })
    });
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("wood views"),
        color_attachments: &colours,
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}
