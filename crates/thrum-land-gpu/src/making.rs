//! The pictures of soils on a device, for the ground and for the shapes that stand on it.
use thrum_render::{
    runtime::{ComputePipeline, DeviceSite},
    synthetic::laid::{MakePictures, NOISE_WGSL, PicturePair},
};
use wgpu::ShaderStages as S;

use crate::{
    feed::{Pictures, SheetPicture, SoilPictures},
    gpu::{PAIR, PLAIN, TEXEL, bound, buffer, compute, texture, written},
};

/// Mips of a soil's picture, the last of which is one pixel.
const MIPS: u32 = SoilPictures::SIDE.ilog2() + 1;

pub(crate) fn made_source() -> String {
    include_str!("made.wgsl").to_owned() + NOISE_WGSL
}

/// The programs that make the pictures of soils.
pub(crate) struct Making {
    device: DeviceSite,
    make: wgpu::BindGroupLayout,
    shrink: wgpu::BindGroupLayout,
    raise: ComputePipeline,
    light: ComputePipeline,
    halve: ComputePipeline,
    lay: ComputePipeline,
    sheet: wgpu::BindGroupLayout,
}

impl Making {
    pub(crate) fn new(device: &DeviceSite) -> Self {
        let plain: &wgpu::Device = device;
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            plain.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let mut heights = buffer(2, S::COMPUTE, false);
        heights.ty = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let make = layout(
            "ground soil",
            &[buffer(0, S::COMPUTE, true), written(1), heights],
        );
        let shrink = layout(
            "ground halving",
            &[texture(0, S::COMPUTE, PLAIN), written(1)],
        );
        let sheet = layout(
            "picture in a sheet",
            &[
                buffer(0, S::COMPUTE, true),
                texture(1, S::COMPUTE, PLAIN),
                written(2),
            ],
        );
        let program =
            |label, source, layout, entry| compute(device, label, source, &[layout], entry);
        Self {
            raise: program("ground soil heights", made_source(), &make, "raise"),
            light: program("ground soil normals", made_source(), &make, "light"),
            halve: program(
                "ground halving",
                include_str!("mips.wgsl").to_owned(),
                &shrink,
                "halve",
            ),
            lay: program(
                "picture in a sheet",
                include_str!("lay.wgsl").to_owned(),
                &sheet,
                "lay",
            ),
            sheet,
            device: device.clone(),
            make,
            shrink,
        }
    }

    /// Make a pair of layers, unless the game sent it, and halve it down to a pixel.
    pub(crate) fn encode(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        texture: &wgpu::Texture,
        layer: u32,
        pictures: &Pictures,
    ) {
        match pictures {
            Pictures::Made(made) => self.make(pass, texture, *made as u32, layer),
            Pictures::Sheet(picture) => self.lay(pass, texture, picture, layer),
            Pictures::None | Pictures::Held(_) => {}
        }
        self.halve_all(pass, texture, layer);
    }

    /// Copy a picture out of a sheet to a pair of layers.
    fn lay(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        texture: &wgpu::Texture,
        picture: &SheetPicture,
        layer: u32,
    ) {
        use wgpu::util::DeviceExt;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a sheet has a few thousand texels a side"
        )]
        let texels = |[x, y]: [u32; 2]| [x as f32, y as f32];
        let [[origin, size], [trim, whole]] =
            [picture.held, picture.whole].map(|pair| pair.map(texels));
        let mut numbers = Vec::with_capacity(48);
        numbers.extend_from_slice(bytemuck::cast_slice(&[origin, size, trim, whole]));
        numbers.extend_from_slice(bytemuck::cast_slice(&[picture.page, 0, 0, 0]));
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("picture in a sheet"),
                contents: &numbers,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let view = pair_view(texture, layer, 0);
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture in a sheet"),
            layout: &self.sheet,
            entries: &[
                bound(0, uniform.as_entire_binding()),
                bound(1, wgpu::BindingResource::TextureView(&picture.sheet)),
                bound(2, wgpu::BindingResource::TextureView(&view)),
            ],
        });
        pass.set_pipeline(&self.lay);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(SoilPictures::SIDE / 8, SoilPictures::SIDE / 8, 1);
    }

    /// Make a pair of layers.
    pub(crate) fn make(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        texture: &wgpu::Texture,
        kind: u32,
        layer: u32,
    ) {
        use wgpu::util::DeviceExt;
        let side = SoilPictures::SIDE;
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ground soil"),
                contents: bytemuck::cast_slice(&[kind, 0, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let heights = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground soil heights"),
            size: u64::from(side) * u64::from(side) * TEXEL,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let view = pair_view(texture, layer, 0);
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground soil"),
            layout: &self.make,
            entries: &[
                bound(0, uniform.as_entire_binding()),
                bound(1, wgpu::BindingResource::TextureView(&view)),
                bound(2, heights.as_entire_binding()),
            ],
        });
        pass.set_bind_group(0, &group, &[]);
        for program in [&self.raise, &self.light] {
            pass.set_pipeline(program);
            pass.dispatch_workgroups(side / 8, side / 8, 1);
        }
    }

    /// Halve a pair of layers down to a pixel.
    pub(crate) fn halve_all(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        texture: &wgpu::Texture,
        layer: u32,
    ) {
        for mip in 1..MIPS {
            self.halve(pass, texture, [layer, mip], SoilPictures::SIDE);
        }
    }

    /// Make a mip of a pair of layers from the one before it.
    pub(crate) fn halve(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        texture: &wgpu::Texture,
        [layer, mip]: [u32; 2],
        side: u32,
    ) {
        let [above, under] = [mip - 1, mip].map(|mip| pair_view(texture, layer, mip));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground halving"),
            layout: &self.shrink,
            entries: &[
                bound(0, wgpu::BindingResource::TextureView(&above)),
                bound(1, wgpu::BindingResource::TextureView(&under)),
            ],
        });
        let count = (side >> mip).max(1).div_ceil(8);
        pass.set_pipeline(&self.halve);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(count, count, 1);
    }
}

/// One mip of a pair of layers.
pub(crate) fn pair_view(texture: &wgpu::Texture, layer: u32, mip: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        base_mip_level: mip,
        mip_level_count: Some(1),
        base_array_layer: layer,
        array_layer_count: Some(2),
        ..Default::default()
    })
}

impl Pictures {
    /// Send the pictures that a game brings to a pair of layers.
    pub(crate) fn send(&self, queue: &wgpu::Queue, texture: &wgpu::Texture, layer: u32) {
        let side = SoilPictures::SIDE;
        let Self::Held(held) = self else {
            return;
        };
        for (layer, bytes) in (layer..).zip(held.bytes()) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

/// Pictures that lie on shapes: soils, and what a game brings. The picture at place `n` is layer
/// `2 * n` of what they make.
#[derive(Clone, Debug, PartialEq)]
pub struct PicturesOnShapes(pub Vec<Pictures>);

impl MakePictures for PicturesOnShapes {
    fn make(&self, device: &DeviceSite, queue: &wgpu::Queue) -> PicturePair {
        let layers = u32::try_from(2 * self.0.len()).unwrap_or(2).max(2);
        let side = SoilPictures::SIDE;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pictures on shapes"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: layers,
            },
            mip_level_count: MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PAIR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let making = Making::new(device);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("pictures on shapes"),
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("pictures on shapes"),
            timestamp_writes: None,
        });
        for (place, pictures) in (0_u32..).zip(&self.0) {
            pictures.send(queue, &texture, 2 * place);
            making.encode(&mut pass, &texture, 2 * place, pictures);
        }
        drop(pass);
        queue.submit([encoder.finish()]);
        // Both arrays are the one texture, the second a layer on.
        [0, 1].map(|first| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_array_layer: first,
                ..Default::default()
            })
        })
    }
}
