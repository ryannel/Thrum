//! The interface's glyph page: one coverage texture, its share of the frame table, and the rows
//! that draw glyphs and plates from them.

use super::{FrameInput, GpuRect, GpuRow, SpritePass, SpriteSampling, pack};
use crate::sprite::{
    GlyphSheet, PaintClip, PaintList, SPRITE_GLYPH_KIND, SPRITE_PLATE_KIND, SpriteRow,
    world::valid_colour,
};
use bytemuck::Zeroable;

pub(super) const VERTEX: &str = "vertex_interface";
pub(super) const FRAGMENT: &str = "fragment_interface";
/// Where a row's sheet begins to name its clip, as in the shader.
const CLIP_SHIFT: u32 = 8;
/// The clips' records follow the plate's and the glyphs'.
const FIRST_CLIP: usize = 1 + GlyphSheet::TILES;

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
    clips: Vec<PaintClip>,
}

/// Make the page's texture and reserve its frames.
pub(super) fn page(
    device: &wgpu::Device,
    table: &mut Vec<GpuRect>,
) -> (wgpu::Texture, wgpu::TextureView) {
    table.push(PLATE);
    table.resize(
        table.len() + GlyphSheet::TILES + PaintList::CLIPS,
        GpuRect::zeroed(),
    );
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
    SpritePass::row_pipeline(device, format, label, None, &shader, FRAGMENT, &[])
}

impl GlyphPage {
    pub(super) const fn new(base: u32, slot: usize) -> Self {
        Self {
            base,
            slot,
            epoch: None,
            tiles: Vec::new(),
            clips: Vec::new(),
        }
    }

    /// Have a packed row drawn inside the clip it names, or say that there is none such.
    pub(super) fn clip(&self, clip: i32, row: &mut GpuRow) -> bool {
        let Ok(clip) = usize::try_from(clip) else {
            return false;
        };
        if clip == 0 {
            return true;
        }
        if clip > self.clips.len() {
            return false;
        }
        let record = self.base as usize + FIRST_CLIP + clip - 1;
        row.sheet |= u32::try_from(record).expect("a small frame table") << CLIP_SHIFT;
        true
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
            && row.rotation.is_finite()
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
        let swept = row.sort.take().filter(|_| row.frame == 0).unwrap_or(0.0);
        let mut gpu = pack(input, row, row.into());
        // Nothing here moves between two pictures. A plate has how far a clock's hand has swept it.
        gpu.rotation_delta = narrow(swept.clamp(0.0, 1.0));
        Some(gpu)
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a share of one fits f32")]
const fn narrow(share: f64) -> f32 {
    share as f32
}

/// The texels of a picture whose edges keep their width, and how many output pixels cover one.
pub(super) fn edges(row: &SpriteRow) -> Option<([f32; 4], f32)> {
    let sound = |value: f32| value.is_finite() && value >= 0.0;
    (row.additive > 0.0 && row.additive.is_finite() && row.flash.into_iter().all(sound))
        .then_some((row.flash, row.additive))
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
        let table = self.cooked.buffer.as_ref().unwrap_or(&self.frames);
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
            let start = page.base as usize + 1 + first;
            // A table built anew for other cooked sheets starts from these.
            self.embedded_frames[start..start + records.len()].copy_from_slice(&records);
            queue.write_buffer(
                table,
                (start * size_of::<GpuRect>()) as u64,
                bytemuck::cast_slice(&records),
            );
            bytes += size_of_val(records.as_slice());
        }
        bytes
    }

    /// Have the table hold a paint list's clips, and say how many bytes that took.
    pub(in crate::sprite) fn upload_clips(
        &mut self,
        queue: &wgpu::Queue,
        clips: &[PaintClip],
    ) -> usize {
        let clips = &clips[..clips.len().min(PaintList::CLIPS)];
        let Some(page) = self.glyphs.as_mut().filter(|page| page.clips != clips) else {
            return 0;
        };
        page.clips = clips.to_vec();
        let start = page.base as usize + FIRST_CLIP;
        let records = &mut self.embedded_frames[start..start + clips.len()];
        for (record, clip) in records.iter_mut().zip(clips) {
            // Its corners may be off the picture, so they are signed.
            *record = GpuRect {
                origin: clip.low.map(i32::cast_unsigned),
                size: clip.high.map(i32::cast_unsigned),
                page: clip.radius.max(0.0).to_bits(),
                kind: 0,
                tile: clip.fade.max(0.0).to_bits(),
                padding: 0,
            };
        }
        let bytes = bytemuck::cast_slice(records);
        if !bytes.is_empty() {
            let table = self.cooked.buffer.as_ref().unwrap_or(&self.frames);
            queue.write_buffer(table, (start * size_of::<GpuRect>()) as u64, bytes);
        }
        bytes.len()
    }
}
