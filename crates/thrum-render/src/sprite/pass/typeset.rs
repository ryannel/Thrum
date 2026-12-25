//! The interface's glyph page: one coverage texture, its share of the frame table, and the rows
//! that draw glyphs and plates from them.

use super::{FrameInput, GpuRect, GpuRow, SpritePass, SpriteSampling, pack};
use crate::sprite::{
    GlyphSheet, SPRITE_GLYPH_KIND, SPRITE_PLATE_KIND, SpriteRow, world::valid_colour,
};
use bytemuck::Zeroable;

/// Frame 0 of the page's share of the table, a unit square scaled to the plate's box.
const PLATE: GpuRect = GpuRect {
    origin: [0; 2],
    size: [1; 2],
    page: 0,
    kind: SPRITE_PLATE_KIND,
    tile: 0,
    padding: 0,
};

pub(super) struct GlyphPage {
    /// Where the page's frames start in the table.
    base: u32,
    /// The page's place among the pass's sheets.
    slot: usize,
    epoch: Option<u64>,
    /// Sizes of the uploaded tiles, in frame order.
    tiles: Vec<[u32; 2]>,
}

/// Make the page's texture and reserve its frames.
pub(super) fn page(
    device: &wgpu::Device,
    table: &mut Vec<GpuRect>,
) -> (wgpu::Texture, wgpu::TextureView) {
    table.push(PLATE);
    table.resize(table.len() + GlyphSheet::TILES, GpuRect::zeroed());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("interface glyphs"),
        size: wgpu::Extent3d {
            width: GlyphSheet::PAGE,
            height: GlyphSheet::PAGE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (texture, view)
}

/// The sprite pipeline whose fragments also know plates and glyphs.
pub(super) fn pipeline(
    device: &crate::runtime::DeviceSite,
    format: wgpu::TextureFormat,
    label: &str,
) -> crate::runtime::RenderPipeline {
    let shader = crate::shaders::Shader::SpriteInterface.compile(device, label);
    SpritePass::row_pipeline(
        device,
        format,
        label,
        None,
        &shader,
        "fragment_interface",
        &[],
    )
}

impl GlyphPage {
    pub(super) const fn new(base: u32, slot: usize) -> Self {
        Self {
            base,
            slot,
            epoch: None,
            tiles: Vec::new(),
        }
    }

    /// The place of each frame in the table, and its size.
    pub(super) fn sizes(&self) -> impl Iterator<Item = (u32, [u32; 2])> {
        let tiles = std::iter::once([1; 2]).chain(self.tiles.iter().copied());
        (self.base..).zip(tiles)
    }

    /// The packed row of a plate or an uploaded glyph, or none for one that cannot be drawn.
    pub(super) fn row(&self, mut row: SpriteRow) -> Option<GpuRow> {
        let size = if row.frame == 0 {
            [1; 2]
        } else {
            *self.tiles.get(row.frame as usize - 1)?
        };
        row.tint = row.tint.map(|value| value.clamp(0.0, 1.0));
        row.flash = row.flash.map(|value| value.clamp(0.0, 1.0));
        let drawable = valid_colour(row.tint)
            && valid_colour(row.flash)
            && row.unlit >= 0.0
            && row.unlit.is_finite()
            && row.additive.is_finite()
            && row.position.iter().all(|value| value.is_finite())
            && row
                .scale
                .iter()
                .all(|&value| value > 0.0 && value.is_finite());
        if !drawable {
            return None;
        }
        // Pixel positions start at the top left. The sprite pass uses Y-up world
        // coordinates and measures its camera from the centre.
        row.position[1] = -row.position[1];
        let input = FrameInput {
            index: self.base + row.frame,
            size,
            offset: [0.0; 2],
            density: 1.0,
            sampling: SpriteSampling::Pixel,
            tile: row.frame != 0,
        };
        Some(pack(input, row, row.into()))
    }
}

impl SpritePass {
    /// Bring the page up to date with a paint list's glyphs, and say how many bytes that took.
    pub(in crate::sprite) fn upload_glyphs(
        &mut self,
        queue: &wgpu::Queue,
        sheet: &GlyphSheet,
    ) -> usize {
        let Some(page) = &mut self.glyphs else {
            return 0;
        };
        if page.epoch != Some(sheet.epoch) {
            page.epoch = Some(sheet.epoch);
            page.tiles.clear();
        }
        let first = page.tiles.len();
        let texture = &self.sheets[page.slot].0;
        let mut records = Vec::new();
        let mut bytes = 0;
        for tile in sheet.tiles.iter().take(GlyphSheet::TILES).skip(first) {
            page.tiles.push(tile.size);
            records.push(GpuRect {
                origin: tile.origin,
                size: tile.size,
                page: 0,
                kind: SPRITE_GLYPH_KIND,
                tile: 1,
                padding: 0,
            });
            bytes += tile.coverage.len();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: tile.origin[0],
                        y: tile.origin[1],
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &tile.coverage,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(tile.size[0]),
                    rows_per_image: Some(tile.size[1]),
                },
                wgpu::Extent3d {
                    width: tile.size[0],
                    height: tile.size[1],
                    depth_or_array_layers: 1,
                },
            );
        }
        if !records.is_empty() {
            let start = (page.base as usize + 1 + first) * size_of::<GpuRect>();
            queue.write_buffer(&self.frames, start as u64, bytemuck::cast_slice(&records));
            bytes += size_of_val(records.as_slice());
        }
        bytes
    }
}
