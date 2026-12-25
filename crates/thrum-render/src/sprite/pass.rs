//! Sprite sheet bindings, changed-row uploads and the single ordered sprite draw.

use super::{
    SHEET_GUTTER, SpriteFrameStats, SpritePicture, SpriteRow, SpriteSampling, SpriteScene,
    world::{self, OrderedRow, SpritePose, SpriteWorld, WorldRow},
};
use crate::error::RenderError;
use crate::{
    capabilities::DeviceCapabilities,
    extract::SourceTick,
    graph::{CompiledPass, GraphColorAttachment, PipelineKey, ResourceId},
    records::{SpriteFrameRecord as GpuRect, SpriteRow as GpuRow, SpriteView as GpuView},
    runtime::Instant,
    timing::GpuTimings,
};
use bytemuck::Zeroable;
use coverage::coverage_at;

mod cooked;
mod coverage;
mod picture;
use cooked::{CookedFrames, Missing};
use picture::PictureRows;
mod sheet;
mod typeset;
use wgpu::util::DeviceExt;

pub(crate) const PASS: &str = crate::pass_key::PassKey::Sprites.constant_name();
pub(super) const SHEET_SLOTS: usize = 8;

fn row_storage(world: u32, frame: u32, max_binding: u64) -> Result<(u32, u64), RenderError> {
    let total = world
        .checked_add(frame)
        .ok_or(RenderError::SpriteRowCapacity)?;
    if total == 0 {
        return Err(RenderError::EmptySpriteRowCapacity);
    }
    let bytes = u64::from(total) * size_of::<GpuRow>() as u64;
    if bytes > max_binding {
        return Err(RenderError::SpriteRowStorageLimit);
    }
    Ok((total, bytes))
}

#[cfg(test)]
mod tests;

pub(super) struct SpritePass {
    pub(super) key: PipelineKey,
    pub(super) pipeline: crate::runtime::RenderPipeline,
    pub(super) hooks: Option<Box<super::hook::Pipelines>>,
    pub(super) lights: Option<super::light::LightPass>,
    pub(super) rows: wgpu::Buffer,
    pub(super) order: wgpu::Buffer,
    pub(super) frames: wgpu::Buffer,
    pub(super) sheets: Vec<(wgpu::Texture, wgpu::TextureView)>,
    sampler: wgpu::Sampler,
    frame_bases: Vec<u32>,
    embedded_frames: Vec<GpuRect>,
    embedded_picture_extents: [f64; 2],
    cooked: CookedFrames,
    /// The interface's glyph page, for a scene that declares one.
    glyphs: Option<typeset::GlyphPage>,
    world_capacity: usize,
    row_capacity: usize,
    world_source: Option<SourceTick>,
    world_revision: u64,
    cpu_rows: Vec<GpuRow>,
    picture: PictureRows,
    frame_keys: Vec<OrderedRow>,
    frame_order: Vec<u32>,
    current_order: Vec<u32>,
    visible_world: Vec<u32>,
    uploaded_order: Vec<u32>,
}

pub(super) struct SpriteBindings {
    pub(super) view: wgpu::Buffer,
    pub(super) group: wgpu::BindGroup,
    pub(super) count: u32,
    sheet_revision: u64,
    /// A lit scene's light buffer and its light pass inputs for this target.
    pub(super) light: Option<super::light::LightBindings>,
}

pub(super) const VIEW_BYTES: u64 = size_of::<GpuView>() as u64;

impl SpritePass {
    pub(super) fn target_inputs(&self) -> Self {
        // Target preparation binds the resident buffers without owning their upload state.
        Self {
            key: self.key,
            pipeline: self.pipeline.clone(),
            hooks: None,
            lights: self
                .lights
                .as_ref()
                .map(super::light::LightPass::target_inputs),
            rows: self.rows.clone(),
            order: self.order.clone(),
            frames: self.frames.clone(),
            sheets: self.sheets.clone(),
            sampler: self.sampler.clone(),
            frame_bases: Vec::new(),
            embedded_frames: Vec::new(),
            embedded_picture_extents: [0.0; 2],
            cooked: CookedFrames::default(),
            glyphs: None,
            world_capacity: self.world_capacity,
            row_capacity: self.row_capacity,
            world_source: None,
            world_revision: 0,
            cpu_rows: Vec::new(),
            picture: PictureRows::default(),
            frame_keys: Vec::new(),
            frame_order: Vec::new(),
            current_order: Vec::new(),
            visible_world: Vec::new(),
            uploaded_order: Vec::new(),
        }
    }

    pub(super) fn prepare(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        key: PipelineKey,
        format: wgpu::TextureFormat,
        label: &str,
    ) -> Result<Self, RenderError> {
        if let Some(excess) = scene.sheets.get(SHEET_SLOTS) {
            return Err(RenderError::SpriteSheetLimit {
                name: excess.name.clone(),
                limit: SHEET_SLOTS,
            });
        }
        let limits = capabilities.limits();
        let max_binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let (total, rows_bytes) =
            row_storage(scene.world_capacity, scene.row_capacity, max_binding)?;
        if scene
            .cooked
            .iter()
            .enumerate()
            .any(|(index, sheet)| sheet.slot as usize != scene.first_cooked() + index)
        {
            return Err(RenderError::InvalidSpriteSheet(
                "embedded sheet slots changed after cooked sheet registration".into(),
            ));
        }
        if scene.sheets.is_empty() && scene.cooked.is_empty() && !scene.glyphs {
            return Err(RenderError::MissingSpriteSheets);
        }
        if !scene.order_band.is_finite() || scene.order_band < 0.0 {
            return Err(RenderError::InvalidSpriteOrderBand);
        }
        let frame_count: usize = scene
            .sheets
            .iter()
            .map(|entry| entry.sheet.frames.len())
            .sum();
        if frame_count as u64 > max_binding / size_of::<GpuRect>() as u64 {
            return Err(RenderError::SpriteFrameCapacity);
        }
        for entry in &scene.sheets {
            let source = &entry.sheet;
            let [width, height] = source.extent;
            if source
                .extent
                .into_iter()
                .any(|side| side == 0 || side > limits.max_texture_dimension_2d)
                || (u64::from(width) * u64::from(height)).checked_mul(4)
                    != Some(source.rgba.len() as u64)
                || !source.texels_per_unit.is_finite()
                || source.texels_per_unit <= 0.0
                || source.frames.is_empty()
                || source.frames.iter().any(|rect| {
                    (0..2).any(|axis| {
                        rect.size[axis] == 0
                            || rect.origin[axis]
                                .checked_add(rect.size[axis])
                                .is_none_or(|end| end > source.extent[axis])
                    })
                })
            {
                return Err(RenderError::InvalidSpriteSheet(entry.name.clone()));
            }
        }
        let device = capabilities.site();
        let mut table = Vec::with_capacity(frame_count);
        let mut frame_bases = Vec::with_capacity(scene.sheets.len());
        let mut sheets = Vec::with_capacity(SHEET_SLOTS);
        for entry in &scene.sheets {
            frame_bases
                .push(u32::try_from(table.len()).map_err(|_| RenderError::SpriteFrameCapacity)?);
            sheets.push(sheet::upload(device, queue, entry, &mut table)?);
        }
        let glyphs = scene.glyphs.then(|| {
            let base = u32::try_from(table.len()).expect("validated frame count");
            sheets.push(typeset::page(device, &mut table));
            typeset::GlyphPage::new(base, sheets.len() - 1)
        });
        if sheets.len() < SHEET_SLOTS {
            sheets.push(sheet::placeholder(device));
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite filtering"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let frames = frame_buffer(device, &mut table);
        let mut embedded_picture_extents = [0.0; 2];
        for (slot, entry) in scene.sheets.iter().enumerate() {
            let first = frame_bases[slot] as usize;
            for (index, frame) in table[first..first + entry.sheet.frames.len()]
                .iter()
                .enumerate()
            {
                include_picture_frame(
                    &mut embedded_picture_extents,
                    frame.size,
                    entry.pivot_offset(
                        u32::try_from(index).expect("validated frame count"),
                        frame.size,
                    ),
                    entry.sheet.texels_per_unit,
                    frame.tile != 0,
                );
            }
        }
        let rows = buffer(
            device,
            "sprite rows",
            rows_bytes,
            wgpu::BufferUsages::STORAGE,
        );
        let order = buffer(
            device,
            "sprite order",
            u64::from(total) * 4,
            wgpu::BufferUsages::STORAGE,
        );
        let hooks = (!scene.shaders.is_empty()).then(|| {
            Box::new(super::hook::Pipelines::prepare(
                device, format, label, scene,
            ))
        });
        let lit = scene.lighting.is_some();
        let pipeline = hooks.as_ref().map_or_else(
            || {
                if scene.glyphs {
                    typeset::pipeline(device, format, label)
                } else {
                    Self::hook_pipeline(device, format, label, None, None, lit).0
                }
            },
            |hooks| hooks.active().clone(),
        );
        let lights = scene
            .lighting
            .map(|lighting| {
                super::light::LightPass::prepare(
                    device,
                    lighting,
                    crate::pass_key::PipelineRole::SpriteLights.key(key),
                    max_binding,
                )
            })
            .transpose()?;
        Ok(Self {
            key,
            pipeline,
            hooks,
            lights,
            rows,
            order,
            frames,
            sheets,
            sampler,
            frame_bases,
            embedded_frames: table,
            embedded_picture_extents,
            cooked: CookedFrames::default(),
            glyphs,
            world_capacity: scene.world_capacity as usize,
            row_capacity: scene.row_capacity as usize,
            world_source: None,
            world_revision: 0,
            cpu_rows: vec![GpuRow::zeroed(); total as usize],
            picture: PictureRows::default(),
            frame_keys: Vec::with_capacity(scene.row_capacity as usize),
            frame_order: Vec::with_capacity(scene.row_capacity as usize),
            current_order: Vec::with_capacity(total as usize),
            visible_world: Vec::with_capacity(scene.world_capacity as usize),
            uploaded_order: Vec::with_capacity(total as usize),
        })
    }

    /// The pipeline of an interface's rows: the sprite shader's own, or the one that also
    /// draws plates and glyphs when the scene has a glyph page.
    pub(super) fn pipeline(
        glyphs: bool,
        device: &crate::runtime::DeviceSite,
        format: wgpu::TextureFormat,
        label: &str,
    ) -> crate::runtime::RenderPipeline {
        if glyphs {
            typeset::pipeline(device, format, label)
        } else {
            Self::hook_pipeline(device, format, label, None, None, false).0
        }
    }

    pub(super) fn hook_pipeline(
        device: &crate::runtime::DeviceSite,
        format: wgpu::TextureFormat,
        label: &str,
        layout: Option<&wgpu::PipelineLayout>,
        hook: Option<(&super::SpriteShader, u32)>,
        lit: bool,
    ) -> (
        crate::runtime::RenderPipeline,
        crate::runtime::PipelineInput<wgpu::ShaderModule>,
    ) {
        // A lit scene's variant adds an entry point and the light buffer's binding;
        // a scene that is not lit compiles the module and entry it always did.
        let shader = match (hook, lit) {
            (None, false) => crate::shaders::Shader::Sprite.compile(device, label),
            (None, true) => crate::shaders::Shader::SpriteLit.compile(device, label),
            (Some((hook, _)), lit) => crate::shaders::compile_sprite_hook(device, label, hook, lit),
        };
        // Retained world slots precede the per-frame rows even when their
        // draw order interleaves. Specialize only the optional hook pipeline.
        let constants = hook.map(|(_, slots)| ("thrum_world_slots", f64::from(slots)));
        let entry = match (hook.is_some(), lit) {
            (true, false) => "shade_world_sprite",
            (true, true) => "shade_world_sprite_lit",
            (false, false) => "fragment",
            (false, true) => "fragment_lit",
        };
        let pipeline = Self::row_pipeline(
            device,
            format,
            label,
            layout,
            &shader,
            entry,
            constants.as_slice(),
        );
        (pipeline, shader)
    }

    /// The pipeline that draws rows as quads with one fragment entry of a sprite module.
    fn row_pipeline(
        device: &crate::runtime::DeviceSite,
        format: wgpu::TextureFormat,
        label: &str,
        layout: Option<&wgpu::PipelineLayout>,
        shader: &crate::runtime::PipelineInput<wgpu::ShaderModule>,
        entry: &str,
        constants: &[(&str, f64)],
    ) -> crate::runtime::RenderPipeline {
        // The interface's module has a vertex entry of its own beside its fragments.
        let vertex = if entry == typeset::FRAGMENT {
            typeset::VERTEX
        } else {
            "vertex"
        };
        device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout,
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vertex),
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
                module: shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    pub(super) fn forget_world_source(&mut self) {
        self.world_source = None;
    }

    /// Bindings for one target. A lit scene's target supplies its light buffer.
    pub(super) fn bind(
        &self,
        device: &wgpu::Device,
        light_buffer: Option<wgpu::TextureView>,
    ) -> SpriteBindings {
        let view = buffer(
            device,
            "sprite view",
            VIEW_BYTES,
            wgpu::BufferUsages::UNIFORM,
        );
        // A lit scene's pipeline layout has the light buffer at binding 13, so its one
        // group is built with it; a group without it would be invalid for that layout.
        let light = match (&self.lights, light_buffer) {
            (Some(lights), Some(light_buffer)) => Some(lights.bind(device, &view, light_buffer)),
            (None, None) => None,
            (Some(_), None) => panic!("a lit sprite scene is bound with its light buffer"),
            (None, Some(_)) => panic!("only a lit sprite scene is bound with a light buffer"),
        };
        SpriteBindings {
            group: self.bind_group(
                device,
                &view,
                light.as_ref().map(|light| &light.view),
                0,
                &self.pipeline,
            ),
            view,
            count: 0,
            sheet_revision: 0,
            light,
        }
    }

    /// Bindings for another pipeline of an unlit scene's layout, such as the interface's float stage.
    pub(super) fn bind_for_pipeline(
        &self,
        device: &wgpu::Device,
        pipeline: &crate::runtime::RenderPipeline,
    ) -> SpriteBindings {
        assert!(
            self.lights.is_none(),
            "a lit sprite scene binds through `bind` with its light buffer"
        );
        let view = buffer(
            device,
            "sprite view",
            VIEW_BYTES,
            wgpu::BufferUsages::UNIFORM,
        );
        SpriteBindings {
            group: self.bind_group(device, &view, None, 0, pipeline),
            view,
            count: 0,
            sheet_revision: 0,
            light: None,
        }
    }

    fn bind_group(
        &self,
        device: &wgpu::Device,
        view: &wgpu::Buffer,
        light_buffer: Option<&wgpu::TextureView>,
        cooked_slots: usize,
        pipeline: &crate::runtime::RenderPipeline,
    ) -> wgpu::BindGroup {
        let frames = self.table();
        let placeholder = &self.sheets.last().expect("at least one bound sheet").1;
        let embedded_slots = self.sheets.len().saturating_sub(1);
        let mut entries = Vec::with_capacity(5 + SHEET_SLOTS);
        for (binding, source) in [view, &self.rows, frames, &self.order]
            .into_iter()
            .enumerate()
        {
            entries.push(wgpu::BindGroupEntry {
                binding: u32::try_from(binding).expect("sprite buffer binding"),
                resource: source.as_entire_binding(),
            });
        }
        for slot in 0..SHEET_SLOTS {
            let texture = if cooked_slots != 0 && slot >= embedded_slots {
                self.cooked
                    .view(slot - embedded_slots)
                    .unwrap_or(placeholder)
            } else {
                self.sheets.get(slot).map_or(placeholder, |(_, view)| view)
            };
            entries.push(wgpu::BindGroupEntry {
                binding: 4 + u32::try_from(slot).expect("bounded sheet slot"),
                resource: wgpu::BindingResource::TextureView(texture),
            });
        }
        entries.push(wgpu::BindGroupEntry {
            binding: 12,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        });
        if let Some(light_buffer) = light_buffer {
            entries.push(wgpu::BindGroupEntry {
                binding: 13,
                resource: wgpu::BindingResource::TextureView(light_buffer),
            });
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }

    pub(super) fn sync_sheets(
        &mut self,
        capabilities: &DeviceCapabilities,
        scene: &SpriteScene,
        world: &mut SpriteWorld,
        bindings: &mut SpriteBindings,
    ) -> Result<std::time::Duration, RenderError> {
        if scene.cooked.is_empty() {
            return Ok(std::time::Duration::ZERO);
        }
        let changed = self.cooked.update(
            scene,
            capabilities.site(),
            capabilities.generation(),
            &self.embedded_frames,
        )?;
        if bindings.sheet_revision != self.cooked.revision {
            bindings.group = self.bind_group(
                capabilities.site(),
                &bindings.view,
                bindings.light.as_ref().map(|light| &light.view),
                scene.cooked.len(),
                &self.pipeline,
            );
            bindings.sheet_revision = self.cooked.revision;
        }
        let same_tick = self.world_source == world.source();
        if changed || !same_tick {
            world.refresh_bounds(scene, same_tick, changed, self.picture_extents(), |row| {
                self.resolve(scene, row).ok()
            });
            let start = Instant::now();
            world.order_tick(scene.order_band);
            let ordering = start.elapsed();
            // Repack retained rows if a publication changes their table indices or density.
            if changed {
                self.forget_world_source();
            }
            return Ok(ordering);
        }
        Ok(std::time::Duration::ZERO)
    }

    pub(super) fn picture_extents(&self) -> [f64; 2] {
        [0, 1]
            .map(|axis| self.embedded_picture_extents[axis].max(self.cooked.picture_extents[axis]))
    }

    fn resolve(&self, scene: &SpriteScene, row: SpriteRow) -> Result<FrameInput, Missing> {
        if (row.sheet as usize) < scene.sheets.len() {
            embedded(scene, &self.frame_bases, row).ok_or(Missing::Frame)
        } else {
            let slot = (row.sheet as usize).checked_sub(scene.first_cooked());
            self.cooked.frame(slot.ok_or(Missing::Sheet)?, row.frame)
        }
    }

    /// The frame table the bindings read now.
    fn table(&self) -> &wgpu::Buffer {
        self.cooked.buffer.as_ref().unwrap_or(&self.frames)
    }

    pub(super) fn sync_paint_sheets(
        &mut self,
        capabilities: &DeviceCapabilities,
        scene: &SpriteScene,
    ) -> Result<Option<super::PaintStamp>, RenderError> {
        self.cooked.update(
            scene,
            capabilities.site(),
            capabilities.generation(),
            &self.embedded_frames,
        )?;
        Ok(self.cooked.paint_stamp())
    }

    pub(super) fn bind_paint_sheets(
        &self,
        device: &wgpu::Device,
        scene: &SpriteScene,
        bindings: &mut SpriteBindings,
        pipeline: &crate::runtime::RenderPipeline,
    ) -> bool {
        if bindings.sheet_revision == self.cooked.revision {
            return false;
        }
        bindings.group = self.bind_group(
            device,
            &bindings.view,
            bindings.light.as_ref().map(|light| &light.view),
            scene.cooked.len(),
            pipeline,
        );
        bindings.sheet_revision = self.cooked.revision;
        true
    }

    pub(super) fn initialize_paint_order(&self, queue: &wgpu::Queue) {
        let order: Vec<u32> =
            (0..u32::try_from(self.row_capacity).expect("prepared row capacity")).collect();
        queue.write_buffer(&self.order, 0, bytemuck::cast_slice(&order));
    }

    pub(super) fn upload_paint_rows(
        &mut self,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        rows: &[SpriteRow],
        bindings: &mut SpriteBindings,
    ) -> (usize, u32) {
        let mut bytes = 0;
        let mut count = 0;
        let mut changed = None;
        for &row in rows.iter().take(self.row_capacity) {
            let typeset = self
                .glyphs
                .as_ref()
                .filter(|_| row.sheet as usize == scene.sheets.len());
            let clip = row.layer;
            let mut gpu = if let Some(glyphs) = typeset {
                let Some(gpu) = glyphs.row(row) else {
                    continue;
                };
                gpu
            } else {
                let edges = self.glyphs.as_ref().and_then(|_| typeset::edges(&row));
                let Some(row) = paint_row(row) else {
                    continue;
                };
                if world::describe(scene, row, true, 0).is_none() {
                    continue;
                }
                let Ok(input) = self.resolve(scene, row) else {
                    continue;
                };
                let mut gpu = pack(input, row, row.into());
                if let Some((texels, stretch)) = edges {
                    (gpu.flash, gpu.additive) = (texels, stretch);
                    // Its corners say how large it is. A trimmed margin would move them.
                    gpu.trim_from_pivot = [0.0; 2];
                }
                gpu
            };
            if let Some(glyphs) = &self.glyphs
                && !glyphs.clip(clip, &mut gpu)
            {
                continue;
            }
            if bytemuck::bytes_of(&self.cpu_rows[count]) == bytemuck::bytes_of(&gpu) {
                if let Some(first) = changed.take() {
                    bytes += write_rows(queue, &self.rows, &self.cpu_rows, first, count);
                }
            } else {
                self.cpu_rows[count] = gpu;
                changed.get_or_insert(count);
            }
            count += 1;
        }
        if let Some(first) = changed {
            bytes += write_rows(queue, &self.rows, &self.cpu_rows, first, count);
        }
        bindings.count = u32::try_from(count).expect("prepared row capacity");
        let dropped = u32::try_from(rows.len() - count).unwrap_or(u32::MAX);
        (bytes, dropped)
    }

    pub(super) fn write_view(
        queue: &wgpu::Queue,
        bindings: &SpriteBindings,
        view: super::SpriteView,
        clip_scale: [f32; 2],
        alpha: f32,
    ) {
        let [x, y, x_low, y_low] = split(view.centre);
        queue.write_buffer(
            &bindings.view,
            0,
            bytemuck::bytes_of(&GpuView {
                clip_per_world: clip_scale,
                centre_high: [x, y],
                centre_low: [x_low, y_low],
                alpha,
                pixels_per_unit: view.pixels_per_unit,
            }),
        );
    }

    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        world: &SpriteWorld,
        picture: SpritePicture<'_>,
        extent: [u32; 2],
        alpha: f32,
        measure_coverage: bool,
        bindings: &mut SpriteBindings,
    ) -> Result<crate::sprite::graph::SpriteUpload, RenderError> {
        let frame = picture.frame;
        let clip_scale = frame.view.clip_scale(extent)?;
        let mut stats = SpriteFrameStats {
            sheet_generation: self.cooked.generation(),
            view_centre: frame.view.centre,
            ..SpriteFrameStats::default()
        };
        let mut moving = 0;
        let mut dropped = world.dropped;
        let new_tick = self.world_source != world.source();
        let patch = self
            .world_source
            .and_then(|_| world.patch_slots(self.world_revision));
        self.apply_appearance(
            queue,
            scene,
            world,
            picture.changes,
            new_tick && patch.is_none(),
            &mut stats,
        );
        dropped = dropped.saturating_add(stats.dropped_appearance_changes);
        if new_tick {
            self.upload_world(queue, scene, world, patch, &mut stats);
            self.world_source = world.source();
            self.world_revision = world.revision();
        }

        self.frame_keys.clear();
        self.frame_order.clear();
        let mut coverage = 0.0;
        self.visible_world.clear();
        for &slot in &world.order {
            let row = world.row(slot);
            let Some(art) = self.world_art(scene, slot, row) else {
                continue;
            };
            let Ok(input) = art
                .input
                .inspect_err(|reason| count_missing(&mut stats, *reason))
            else {
                dropped = dropped.saturating_add(1);
                continue;
            };
            let gpu = &self.cpu_rows[slot as usize];
            let Some(area) = coverage_at(input, gpu, frame.view, extent, alpha, measure_coverage)
            else {
                dropped = dropped.saturating_add(1);
                continue;
            };
            self.visible_world.push(slot);
            moving += u32::from(row.moving);
            coverage += area;
        }

        let mut frame_bytes = 0;
        let mut frame_run = None;
        for (index, &row) in frame.rows.iter().enumerate() {
            if self.frame_keys.len() == self.row_capacity {
                break;
            }
            let Some(key) = world::describe(scene, row, true, index as u128) else {
                continue;
            };
            let Ok(input) = self
                .resolve(scene, row)
                .inspect_err(|reason| count_missing(&mut stats, *reason))
            else {
                continue;
            };
            let gpu = pack(input, row, row.into());
            let Some(area) = coverage_at(input, &gpu, frame.view, extent, 1.0, measure_coverage)
            else {
                continue;
            };
            let slot = self.world_capacity + self.frame_keys.len();
            if bytemuck::bytes_of(&self.cpu_rows[slot]) != bytemuck::bytes_of(&gpu) {
                self.cpu_rows[slot] = gpu;
                frame_run.get_or_insert(slot);
            } else if let Some(first) = frame_run.take() {
                frame_bytes += write_rows(queue, &self.rows, &self.cpu_rows, first, slot);
            }
            self.frame_order
                .push(u32::try_from(slot).map_err(|_| RenderError::SpriteRowCapacity)?);
            self.frame_keys.push(key);
            coverage += area;
        }
        let count = self.frame_keys.len();
        dropped =
            dropped.saturating_add(u32::try_from(frame.rows.len() - count).unwrap_or(u32::MAX));
        if let Some(first) = frame_run {
            frame_bytes += write_rows(
                queue,
                &self.rows,
                &self.cpu_rows,
                first,
                self.world_capacity + count,
            );
        }
        let uploaded_frame_rows = u32::try_from(frame_bytes / size_of::<GpuRow>())
            .map_err(|_| RenderError::SpriteRowCapacity)?;

        let start = Instant::now();
        let key = |slot: u32| {
            let index = slot as usize;
            if index < self.world_capacity {
                world.row(slot).ordered.key
            } else {
                self.frame_keys[index - self.world_capacity].key
            }
        };
        self.frame_order
            .sort_unstable_by(|left, right| key(*left).compare(key(*right)));
        self.current_order.clear();
        world::merge_order(
            &self.visible_world,
            &self.frame_order,
            &mut self.current_order,
            |left, right| key(*left).compare(key(*right)),
        );
        stats.order_cpu = start.elapsed();
        if (new_tick || self.current_order != self.uploaded_order) && !self.current_order.is_empty()
        {
            let bytes = bytemuck::cast_slice(&self.current_order);
            queue.write_buffer(&self.order, 0, bytes);
            stats.order_upload_bytes = bytes.len();
        }
        self.uploaded_order.clone_from(&self.current_order);
        Self::write_view(queue, bindings, frame.view, clip_scale, alpha);
        let value_bytes = self
            .hooks
            .as_mut()
            .map_or(0, |hooks| hooks.upload(queue, picture.shader, scene));
        let mut light_bytes = 0;
        if let (Some(lights), Some(light)) = (&mut self.lights, &mut bindings.light) {
            let (counts, bytes) =
                lights.upload(queue, picture.lighting, frame.view, extent, light)?;
            stats.lights = counts.packed;
            stats.dropped_lights = counts.dropped;
            stats.lights_out_of_view = counts.out_of_view;
            stats.light_pixels = counts.covered_pixels;
            stats.light_draws = u32::from(counts.packed != 0);
            stats.light_buffer = lights.extent(extent);
            light_bytes = bytes;
        }

        bindings.count =
            u32::try_from(self.current_order.len()).map_err(|_| RenderError::SpriteRowCapacity)?;
        stats.world_rows =
            u32::try_from(self.visible_world.len()).map_err(|_| RenderError::SpriteRowCapacity)?;
        stats.frame_rows = u32::try_from(count).map_err(|_| RenderError::SpriteRowCapacity)?;
        stats.shaded_pixels = coverage;
        Ok(crate::sprite::graph::SpriteUpload {
            rows: stats.world_upload_rows + uploaded_frame_rows,
            bytes: size_of::<GpuView>()
                + value_bytes
                + light_bytes
                + frame_bytes
                + stats.world_upload_bytes
                + stats.order_upload_bytes,
            dropped,
            moving,
            clip_scale,
            stats,
        })
    }

    fn upload_world(
        &mut self,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        world: &SpriteWorld,
        indices: Option<&[u32]>,
        stats: &mut SpriteFrameStats,
    ) {
        // These buffers belong to the queue rather than a frame slot. The
        // host's exclusive frame token serializes encoder preparation, writes
        // and submission; earlier submissions see their earlier queue contents.
        let mut run = None;
        let capacity = self.world_capacity;
        let mut visit = |index: usize| {
            if let Some((first, end)) = run
                && index != end
            {
                stats.world_upload_bytes +=
                    write_rows(queue, &self.rows, &self.cpu_rows, first, end);
                run = None;
            }
            let updated = world.slots[index]
                .filter(|row| world.is_live(row))
                .and_then(|row| {
                    let slot = u32::try_from(index).expect("prepared world capacity");
                    self.world_art(scene, slot, &row)?.pack(row.previous)
                });
            let changed = updated
                .filter(|row| bytemuck::bytes_of(row) != bytemuck::bytes_of(&self.cpu_rows[index]));
            if let Some(row) = changed {
                self.cpu_rows[index] = row;
                let first = run.map_or(index, |(first, _)| first);
                run = Some((first, index + 1));
                stats.world_upload_rows += 1;
            } else if let Some((first, end)) = run.take() {
                stats.world_upload_bytes +=
                    write_rows(queue, &self.rows, &self.cpu_rows, first, end);
            }
        };
        if let Some(indices) = indices {
            for &index in indices {
                visit(index as usize);
            }
        } else {
            for index in 0..capacity {
                visit(index);
            }
        }
        if let Some((first, end)) = run {
            stats.world_upload_bytes += write_rows(queue, &self.rows, &self.cpu_rows, first, end);
        }
    }

    pub(super) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        compiled: &CompiledPass,
        resource: &ResourceId,
        view: &wgpu::TextureView,
        bindings: &SpriteBindings,
        timings: Option<&mut GpuTimings>,
    ) -> Result<u32, RenderError> {
        let mut pass = compiled
            .begin_render(
                encoder,
                [Some(GraphColorAttachment {
                    resource,
                    range: 0..1,
                    view,
                    clear: wgpu::Color::BLACK,
                })],
                None,
                self.key.device_generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        if let Some(group) = self.hooks.as_ref().and_then(|hooks| hooks.value_group()) {
            pass.set_bind_group(1, group, &[]);
        }
        Self::draw_rows(&mut pass, &self.pipeline, &bindings.group, bindings.count);
        Ok(1)
    }

    pub(super) fn draw_rows(
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &crate::runtime::RenderPipeline,
        group: &wgpu::BindGroup,
        count: u32,
    ) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..4, 0..count);
    }
}

fn include_picture_frame(
    extents: &mut [f64; 2],
    size: [u32; 2],
    offset: [f32; 2],
    density: f32,
    tile: bool,
) {
    let margin = if tile { 0.0 } else { f64::from(SHEET_GUTTER) };
    for axis in 0..2 {
        let first = f64::from(offset[axis]);
        let last = first + f64::from(size[axis]);
        let farthest = (first.abs().max(last.abs()) + margin) / f64::from(density);
        extents[axis] = extents[axis].max(farthest);
    }
}

fn paint_row(mut row: SpriteRow) -> Option<SpriteRow> {
    if !row.tint.into_iter().all(f32::is_finite)
        || !row.flash.into_iter().all(f32::is_finite)
        || !row.additive.is_finite()
        || row.sort.is_some_and(|value| !value.is_finite())
    {
        return None;
    }
    // Pixel positions start at the top left. The sprite pass uses Y-up world
    // coordinates and measures its camera from the centre.
    row.position[1] = -row.position[1];
    row.sort = Some(0.0);
    row.tint = row.tint.map(|value| value.clamp(0.0, 1.0));
    row.flash = [0.0; 4];
    row.additive = 0.0;
    row.unlit = 0.0;
    Some(row)
}

fn buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn write_rows(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    rows: &[GpuRow],
    first: usize,
    end: usize,
) -> usize {
    let bytes = bytemuck::cast_slice(&rows[first..end]);
    if !bytes.is_empty() {
        queue.write_buffer(buffer, (first * size_of::<GpuRow>()) as u64, bytes);
    }
    bytes.len()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "split f64 supplies two f32 components at the GPU boundary"
)]
fn split([x, y]: [f64; 2]) -> [f32; 4] {
    let high = [x as f32, y as f32];
    [
        high[0],
        high[1],
        (x - f64::from(high[0])) as f32,
        (y - f64::from(high[1])) as f32,
    ]
}

#[derive(Clone, Copy)]
pub(super) struct FrameInput {
    index: u32,
    pub(super) size: [u32; 2],
    pub(super) offset: [f32; 2],
    pub(super) density: f32,
    sampling: SpriteSampling,
    tile: bool,
}

fn embedded(scene: &SpriteScene, bases: &[u32], row: SpriteRow) -> Option<FrameInput> {
    let slot = row.sheet as usize;
    let sheet = scene.sheets.get(slot)?;
    let rect = sheet.sheet.frames.get(row.frame as usize)?;
    Some(FrameInput {
        index: bases[slot] + row.frame,
        size: rect.size,
        offset: sheet.pivot_offset(row.frame, rect.size),
        density: sheet.sheet.texels_per_unit,
        sampling: sheet.sampling,
        tile: sheet.tiles.contains(&row.frame),
    })
}

fn count_missing(stats: &mut SpriteFrameStats, missing: Missing) {
    let counter = match missing {
        Missing::Sheet => &mut stats.pending_sheet_rows,
        Missing::Frame => &mut stats.missing_frame_rows,
    };
    *counter = counter.saturating_add(1);
}

fn frame_buffer(device: &wgpu::Device, table: &mut Vec<GpuRect>) -> wgpu::Buffer {
    if table.is_empty() {
        table.push(GpuRect::zeroed());
    }
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sprite frames"),
        contents: bytemuck::cast_slice(table),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

fn pack(input: FrameInput, row: SpriteRow, previous: SpritePose) -> GpuRow {
    let units = input.density;
    let [x, y] = row.scale.map(|scale| scale / units);
    let [old_x, old_y] = previous.scale.map(|scale| scale / units);
    let (rotation, delta) = angles(previous.rotation, row.rotation);
    GpuRow {
        current: split(row.position),
        previous: split(previous.position),
        scales: [old_x, old_y, x, y],
        rotation,
        rotation_delta: delta,
        frame: input.index,
        sheet: row.sheet,
        tint: row.tint,
        flash: row.flash,
        additive: row.additive,
        unlit: row.unlit,
        trim_from_pivot: input.offset,
        picture_scale: [1.0; 2],
        picture_offset: [0.0; 2],
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "one normalized turn fits in f32 GPU radians"
)]
fn angles(previous: f32, current: f32) -> (f32, f32) {
    let turn = std::f64::consts::TAU;
    let half = std::f64::consts::PI;
    let previous = f64::from(previous) % turn;
    let current = f64::from(current) % turn;
    let delta = (current - previous + half).rem_euclid(turn) - half;
    (previous as f32, delta as f32)
}
