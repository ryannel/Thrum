//! Draw each refracted sheet into its own caustic depth rung.

mod filter;
mod flux;

/// How the shared refracted rays land on each depth plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CausticProjection {
    /// Use the measured projection for this surface and device.
    #[default]
    Automatic,
    /// Add the inverse area ratio of every overlapping refracted triangle.
    Sheets,
    /// Deposit fixed quanta of incident energy into adjacent cells.
    /// Falls back to sheets if the storage binding cannot fit on this device.
    Cells,
}

impl CausticProjection {
    /// A single current-bearing reach can focus many overlapping triangles
    /// into a few pixels. Only that case won on both measured paths. Either
    /// method uses the same WGSL resources on both frame recipes.
    pub(super) fn resolve(self, isolated_flow: bool, cells_available: bool) -> Self {
        let cells = match self {
            Self::Automatic => isolated_flow,
            Self::Sheets => false,
            Self::Cells => true,
        };
        if cells && cells_available {
            Self::Cells
        } else {
            Self::Sheets
        }
    }
}

enum Projection {
    Sheets {
        pipeline: thrum_render::runtime::RenderPipeline,
        grids: [wgpu::Buffer; 3],
    },
    Cells(Box<flux::Flux>),
}
mod mean;
pub(crate) mod quality;
mod rays;
pub(crate) mod shafts;

/// Bytes of the caustic ray storage buffer.
pub(crate) const RAY_BYTES: u64 = rays::Rays::BYTES;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::sync::{Arc, Mutex};
use thrum_render::{
    binding,
    contribution::{
        ContributionFrame, EffectAccess, EffectCadence, EffectDrawTarget, EffectGraph, EffectPass,
        SceneSurface,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const SIDE: u32 = 512;
const RUNGS: u32 = 13;
const HALF_RESOLUTION_START: u32 = 7;
const QUARTER_RESOLUTION_START: u32 = 9;
const BORDER_CELLS: u32 = 16;
const COLUMNS_PASS: &str = "water caustic columns";
const RECEIVER: &str = concat!(
    include_str!("caustics/refraction.wgsl"),
    include_str!("caustics/sampling.wgsl"),
    include_str!("caustics/receiver.wgsl"),
);

pub(super) const fn provider() -> thrum_render::sun_path::SunPathProvider {
    // Same mean interface as water_sun_beam in refraction.wgsl.
    thrum_render::sun_path::SunPathProvider::new(RECEIVER, SIDE, RUNGS).with_refraction(1.333)
}

struct Columns {
    pipeline: thrum_render::runtime::RenderPipeline,
    texture: wgpu::Texture,
    target: EffectDrawTarget,
}

/// Diagnostic access to the caustic field after an ordinary submitted frame.
#[derive(Clone, Default)]
pub struct CausticTap(pub(super) Arc<Mutex<Option<wgpu::Texture>>>);

impl CausticTap {
    /// The current generation's caustic depth ladder, when prepared.
    /// # Panics
    /// Panics if the diagnostic tap's lock was poisoned.
    #[must_use]
    pub fn texture(&self) -> Option<wgpu::Texture> {
        self.0.lock().expect("caustic tap").clone()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawFrame {
    // Window origin in world x/z, span, and admission.
    window: [f32; 4],
    // World direction toward the Sun.
    sun: [f32; 4],
    quality: [u32; 4],
    column_bounds: [f32; 4],
    outside_column: [f32; 4],
}

pub(super) struct Caustics {
    first: usize,
    texture: wgpu::Texture,
    filter: filter::Filter,
    columns: Option<Columns>,
    targets: Vec<EffectDrawTarget>,
    names: Vec<String>,
    projection: Projection,
    uniform: wgpu::Buffer,
    frame: wgpu::BindGroup,
    view: wgpu::BindGroup,
    rays: rays::Rays,
    beam_difference: f32,
    current: Option<quality::Values>,
    // Published only by an ordinary submission. A rejected upload may
    // have written the mapping, so the next attempt must restore it.
    published: Option<(quality::Values, bool)>,
    lit: bool,
    submitted: u64,
    pending: bool,
    columns_only: bool,
    level_bits: u32,
}

impl Caustics {
    pub(super) fn new(
        surface: &SceneSurface<'_>,
        source: &str,
        (field, entries, bindings): (
            &wgpu::BindGroupLayout,
            &[wgpu::BindGroupLayoutEntry],
            &[wgpu::BindGroupEntry<'_>],
        ),
        first: usize,
        isolated_flow: bool,
        (optics, projection): (Option<super::Optics>, CausticProjection),
    ) -> Result<Self, String> {
        let device = surface.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water caustic field"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: RUNGS,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let names: Vec<_> = (0..RUNGS)
            .map(|index| format!("water caustic rung {}", index + 1))
            .collect();
        let targets = (0..RUNGS)
            .zip(&names)
            .map(|(layer, name)| {
                EffectDrawTarget::new(
                    name,
                    &texture,
                    0,
                    layer,
                    wgpu::Color::TRANSPARENT,
                    true,
                    surface,
                )
                .map_err(|error| error.to_string())
            })
            .collect::<Result<_, _>>()?;
        let uniform = surface.sun_path.map_or_else(
            || {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("water caustic window"),
                    size: size_of::<DrawFrame>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            },
            |target| target.mapping.clone(),
        );
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water caustic window"),
            entries: &[binding::uniform(
                0,
                wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
                uniform.size(),
            )],
        });
        let frame = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water caustic window"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let mut view_entry = binding::uniform(
            0,
            wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
            0,
        );
        if let wgpu::BindingType::Buffer {
            has_dynamic_offset, ..
        } = &mut view_entry.ty
        {
            *has_dynamic_offset = true;
        }
        let view_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water caustic view"),
            entries: &[view_entry],
        });
        let view = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water caustic view"),
            layout: &view_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(surface.mesh_view_uniform.clone()),
            }],
        });
        let source = format!(
            "{source}\nconst HALF_RESOLUTION_START = {HALF_RESOLUTION_START}u;\nconst QUARTER_RESOLUTION_START = {QUARTER_RESOLUTION_START}u;\n{}",
            concat!(
                include_str!("caustics/frame.wgsl"),
                include_str!("caustics/rungs.wgsl"),
                include_str!("caustics/refraction.wgsl"),
                include_str!("caustics/grid.wgsl"),
                include_str!("caustics/rays.wgsl"),
                include_str!("caustics/draw.wgsl"),
            ),
        );
        let columns = surface
            .sun_path
            .map(|target| {
                Columns::new(
                    surface,
                    target.columns.clone(),
                    &source,
                    &view_layout,
                    &layout,
                    field,
                )
            })
            .transpose()?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water caustic refraction"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let rays_layout = rays::Rays::render_layout(device);
        let rays = rays::Rays::new(
            surface,
            &shader,
            &layout,
            &view_layout,
            &rays_layout,
            (entries, bindings),
        )?;
        let projection = if projection.resolve(isolated_flow, flux::Flux::supported(surface))
            == CausticProjection::Cells
        {
            Projection::Cells(Box::new(flux::Flux::new(device, &layout, &rays.buffer)))
        } else {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("water caustic refraction"),
                bind_group_layouts: &[
                    Some(&view_layout),
                    Some(&layout),
                    Some(&rays_layout),
                    Some(field),
                ],
                immediate_size: 0,
            });
            let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("water caustic refraction"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("caustic_vertex"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("caustic_fragment"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend: Some(wgpu::BlendState {
                            color: additive(),
                            alpha: additive(),
                        }),
                        write_mask: wgpu::ColorWrites::RED,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
            let grids = [512, 256, 128].map(|side| grid(device, side + 2 * BORDER_CELLS));
            Projection::Sheets { pipeline, grids }
        };
        let filter = filter::Filter::new(
            device,
            &texture,
            &layout,
            surface.sun_path.map(|target| &target.field),
        );
        Ok(Self {
            first,
            texture,
            filter,
            columns,
            targets,
            names,
            projection,
            uniform,
            frame,
            view,
            rays,
            beam_difference: {
                let optics = optics.unwrap_or_default();
                (Vec3::from_array(optics.extinction) - Vec3::from_array(optics.downwelling))
                    .dot(Vec3::new(0.2126, 0.7152, 0.0722))
                    .max(0.0)
            },
            current: None,
            published: None,
            lit: false,
            submitted: 0,
            pending: false,
            columns_only: false,
            level_bits: 0,
        })
    }

    pub(super) fn declare(
        &self,
        graph: &mut EffectGraph,
        wave_reads: &[EffectAccess],
    ) -> Option<[EffectAccess; 2]> {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::of_texture(&self.texture),
            ResourceScope::Persistent {
                owner: 0x6361_7573,
                epoch: 0,
                initialized: false,
            },
        ));
        let rays = self.rays.declare(graph, wave_reads);
        let incident = match &self.projection {
            Projection::Sheets { .. } => rays,
            Projection::Cells(flux) => flux.declare(graph, rays),
        };
        for (rung, name) in (0..RUNGS).zip(&self.names) {
            let accesses = vec![
                incident.clone(),
                EffectAccess {
                    resource,
                    range: u64::from(rung)..u64::from(rung + 1),
                    kind: AccessKind::AttachmentClear,
                    view: None,
                    history: None,
                },
            ];
            graph.passes.push(EffectPass {
                name: name.clone(),
                cadence: EffectCadence::Skippable,
                async_eligible: false,
                accesses,
            });
        }
        let field = self.filter.declare(graph, resource);
        self.columns.as_ref().map(|columns| {
            let columns = columns.declare(graph, wave_reads);
            graph.opaque_reads.extend([field.clone(), columns.clone()]);
            [field, columns]
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the GPU reads f32 world levels and wave slopes"
    )]
    pub(super) fn record(
        &mut self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        map: Option<(&thrum_water_model::Map, bool, &crate::sight::Sheets)>,
        surface_level: f64,
        tail_variance: f64,
        quality: quality::Values,
    ) {
        // Capture reuses the last ordinary publication. A rejected
        // mapping write still has to be retried on the next live frame.
        if frame.time.capture {
            return;
        }
        let sun = frame
            .environment
            .map_or([0.0, 1.0, 0.0], |light| light.true_sun.toward_sun);
        let span = f64::from(quality.window) as f32;
        let eye_xz = [f64::from(frame.camera[0]), f64::from(frame.camera[2])];
        let level = map
            .and_then(|(map, ..)| map.sample(eye_xz))
            .map_or(surface_level, |sample| sample.row.level);
        let origin = window_origin(
            Vec3::from_array(frame.camera),
            Mat4::from_cols_array_2d(&frame.unjittered_view_proj),
            level as f32,
            span,
        );
        // The Sun draws a net only on ground under water that this view can see.
        self.lit = sun[1] > 0.0
            && map.is_none_or(|(map, _, sheets)| sheets.reach(map, origin, span));
        // Dawn, dusk and water coming into sight publish the whole group once, even off cadence.
        self.pending = self.pending
            || self.published != Some((quality, self.lit))
            || frame.history_reset
            || (self.lit && self.submitted.is_multiple_of(u64::from(quality.cadence)));
        // A tide or flood can still move a receiver under the surface
        // while the focusing field sleeps. Refresh only its column map.
        let level_bits = (surface_level as f32).to_bits();
        let sleeping = !self.pending && !self.lit && self.columns.is_some();
        self.columns_only = sleeping && map.is_some_and(|(_, dirty, _)| dirty);
        // A single unbounded body carries its level in the uniform alone.
        let uniform_only = sleeping && map.is_none() && self.level_bits != level_bits;
        if !self.pending && !self.columns_only && !uniform_only {
            return;
        }
        self.level_bits = level_bits;
        let map = map.map(|(map, ..)| map);
        self.current = Some(quality);
        let (column_bounds, outside_level) = map.map_or(([0.0; 4], Some(surface_level)), |map| {
            let (origin, spacing, size) = map.bed().lattice();
            let span = size
                .map(|count| spacing * f64::from(u32::try_from(count).expect("GPU map size") - 1));
            let outside = map.sample([origin[0] - spacing, origin[1] - spacing]);
            (
                [
                    origin[0] as f32,
                    origin[1] as f32,
                    span[0] as f32,
                    span[1] as f32,
                ],
                outside.map(|sample| sample.row.level),
            )
        });
        let mapping = DrawFrame {
            window: [
                origin[0],
                origin[1],
                span,
                f32::from(u8::from(self.lit)),
            ],
            sun: [sun[0], sun[1], sun[2], tail_variance.sqrt() as f32],
            quality: [
                quality.cell_scale,
                quality.rungs,
                quality.shaft_steps,
                quality.shaft_divisor,
            ],
            column_bounds,
            outside_column: [
                outside_level.unwrap_or_default() as f32,
                self.beam_difference,
                0.0,
                f32::from(u8::from(outside_level.is_some())),
            ],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&mapping));
    }

    pub(super) fn projection(&self) -> CausticProjection {
        match self.projection {
            Projection::Cells(_) => CausticProjection::Cells,
            Projection::Sheets { .. } => CausticProjection::Sheets,
        }
    }

    fn first_rung(&self) -> usize {
        self.first + 1 + usize::from(matches!(self.projection, Projection::Cells(_)))
    }

    pub(super) fn runs(&self, index: usize) -> bool {
        if !self.pending {
            return self.columns_only
                && index == self.first_rung() + (RUNGS + filter::PASSES) as usize;
        }
        let Some(rung) = index.checked_sub(self.first_rung()) else {
            return true;
        };
        rung >= RUNGS as usize
            || self
                .current
                .is_some_and(|values| rung < values.rungs as usize)
    }

    pub(super) fn submitted(&mut self) {
        self.columns_only = false;
        if self.pending {
            self.published = Some((self.current.expect("caustic values"), self.lit));
            self.pending = false;
        }
        self.submitted = self.submitted.wrapping_add(1);
    }

    pub(super) fn target(&self, index: usize) -> Option<&EffectDrawTarget> {
        let pass = index.checked_sub(self.first_rung())?;
        if pass == (RUNGS + filter::PASSES) as usize {
            return self.columns.as_ref().map(|columns| &columns.target);
        }
        self.targets.get(pass)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn draw_targets(&self) -> Vec<(usize, EffectDrawTarget)> {
        let first = self.first_rung();
        let mut targets: Vec<_> = self
            .targets
            .iter()
            .enumerate()
            .map(|(offset, target)| (first + offset, target.clone()))
            .collect();
        if let Some(columns) = &self.columns {
            targets.push((
                first + (RUNGS + filter::PASSES) as usize,
                columns.target.clone(),
            ));
        }
        targets
    }

    pub(super) fn contains(&self, index: usize) -> bool {
        let end = self.first_rung()
            + (RUNGS + filter::PASSES) as usize
            + usize::from(self.columns.is_some());
        (self.first..end).contains(&index)
    }

    pub(super) fn encode(
        &self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        let values = self.current.expect("caustic values");
        if index == self.first {
            self.rays.encode(
                pass,
                &self.frame,
                &self.view,
                frame.view_uniform_offset,
                values.cell_scale,
                grid_scale(values.rungs - 1, values.cell_scale),
            );
            return;
        }
        if let Projection::Cells(flux) = &self.projection
            && index == self.first + 1
        {
            flux.encode(pass, &self.frame, values);
            return;
        }
        let mip = u32::try_from(index - self.first_rung() - RUNGS as usize)
            .expect("caustic filter index");
        self.filter.encode(mip, pass, &self.frame, values.rungs);
    }

    pub(super) fn draw(
        &self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
        field: &wgpu::BindGroup,
    ) {
        let rung = u32::try_from(index - self.first_rung()).expect("caustic draw index");
        if rung == RUNGS + filter::PASSES {
            if let Some(columns) = &self.columns {
                pass.set_pipeline(&columns.pipeline);
                pass.set_bind_group(0, &self.view, &[frame.view_uniform_offset]);
                pass.set_bind_group(1, &self.frame, &[]);
                pass.set_bind_group(3, field, &[]);
                pass.draw(0..3, 0..1);
            }
            return;
        }
        let (grids, pipeline) = match &self.projection {
            Projection::Cells(flux) => return flux.draw(pass, rung),
            Projection::Sheets { grids, pipeline } => (grids, pipeline),
        };
        let cell_scale = self.current.expect("caustic values").cell_scale;
        // Retain the fine grid through the shallow rungs. Coarser grids start
        // where the projected blur is wider than a fine cell.
        let grid = &grids[grid_scale(rung, cell_scale) as usize];
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.view, &[frame.view_uniform_offset]);
        pass.set_bind_group(1, &self.frame, &[]);
        pass.set_bind_group(2, self.rays.render(), &[]);
        pass.set_bind_group(3, field, &[]);
        pass.set_index_buffer(grid.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(
            0..u32::try_from(grid.size() / 4).expect("caustic grid size"),
            0,
            rung..rung + 1,
        );
    }

    pub(super) fn bytes(&self) -> u64 {
        2 * u64::from(SIDE) * u64::from(SIDE) * u64::from(RUNGS)
            + self.uniform.size()
            + self.filter.bytes()
            + self.rays.bytes()
            + self
                .columns
                .as_ref()
                .map_or(0, |_| u64::from(SIDE).pow(2) * 16)
            + match &self.projection {
                Projection::Sheets { grids, .. } => {
                    grids.iter().map(wgpu::Buffer::size).sum::<u64>()
                }
                Projection::Cells(flux) => flux.bytes(),
            }
    }

    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.filter.texture
    }
}

fn grid_scale(rung: u32, cell_scale: u32) -> u32 {
    let rung_scale =
        u32::from(rung >= HALF_RESOLUTION_START) + u32::from(rung >= QUARTER_RESOLUTION_START);
    rung_scale.max(cell_scale)
}

fn window_origin(eye: Vec3, view_proj: Mat4, level: f32, span: f32) -> [f32; 2] {
    // The reverse-Z far point also gives a direction at infinite far (w = 0).
    let far = view_proj.inverse() * Vec4::W;
    let ray = (far.truncate() - eye * far.w).normalize_or_zero();
    // The local wave height and the focused light fade together across
    // the outer eighth (caustic_border). Keep the eye in the full-strength
    // part even when the snap moves the window another step ahead.
    let step = 4.0 * span / 512.0;
    let reach = span * 0.375 - step;
    let hit = if ray.y == 0.0 {
        reach
    } else {
        ((level - eye.y) / ray.y).clamp(0.0, reach)
    };
    // At grazing angles a tiny tilt can move the hit across the whole window.
    // Keep looking ahead at the horizon. Ease back to the hit as the ray rises
    // or falls by one border width over half a window.
    let t = (4.0 * ray.y.abs()).min(1.0);
    let ahead = reach + (hit - reach) * t * t * (3.0 - 2.0 * t);
    let focus = eye + ray * ahead;
    // An integral step of the coarsest grid preserves the nodes of all rungs.
    [focus.x, focus.z].map(|axis| ((axis - span * 0.5) / step).floor() * step)
}

fn grid(device: &thrum_render::runtime::DeviceSite, side: u32) -> wgpu::Buffer {
    let indices: Vec<_> = (0..side)
        .flat_map(|z| {
            (0..side).flat_map(move |x| {
                let origin = z * (side + 1) + x;
                let next = origin + side + 1;
                [origin, origin + 1, next, next, origin + 1, next + 1]
            })
        })
        .collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("water caustic grid"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    })
}

fn additive() -> wgpu::BlendComponent {
    wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    }
}

impl Columns {
    fn new(
        surface: &SceneSurface<'_>,
        texture: wgpu::Texture,
        field_source: &str,
        view: &wgpu::BindGroupLayout,
        mapping: &wgpu::BindGroupLayout,
        field: &wgpu::BindGroupLayout,
    ) -> Result<Self, String> {
        let target = EffectDrawTarget::new(
            COLUMNS_PASS,
            &texture,
            0,
            0,
            wgpu::Color::TRANSPARENT,
            false,
            surface,
        )
        .map_err(|error| error.to_string())?;
        let device = surface.device;
        let source = format!("{field_source}\n{}", include_str!("caustics/columns.wgsl"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(COLUMNS_PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(COLUMNS_PASS),
            bind_group_layouts: &[Some(view), Some(mapping), None, Some(field)],
            immediate_size: 0,
        });
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(COLUMNS_PASS),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("caustic_columns_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("caustic_columns_fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: texture.format(),
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            pipeline,
            texture,
            target,
        })
    }

    fn declare(&self, graph: &mut EffectGraph, waves: &[EffectAccess]) -> EffectAccess {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::of_texture(&self.texture),
            ResourceScope::Persistent {
                owner: 0x6361_7563,
                epoch: 0,
                initialized: false,
            },
        ));
        let access = EffectAccess {
            resource,
            range: 0..1,
            kind: AccessKind::AttachmentClear,
            view: None,
            history: None,
        };
        let mut accesses = waves.to_vec();
        accesses.push(access.clone());
        graph.passes.push(EffectPass {
            name: COLUMNS_PASS.into(),
            cadence: EffectCadence::Skippable,
            async_eligible: false,
            accesses,
        });
        EffectAccess {
            kind: AccessKind::SampledRead,
            view: Some(wgpu::TextureViewDimension::D2),
            ..access
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CausticProjection, window_origin};
    use glam::Vec3;

    #[test]
    fn caustic_window_tracks_a_tilt_through_the_horizon_from_either_side() {
        let projection =
            glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.77, 0.07);
        for span in [12.0, 18.0, 24.0] {
            let step = span / 128.0;
            let centre = |height, slope| {
                // Place the eye between cells to include the snap towards -Z.
                let eye = Vec3::new(0.0, height, 0.75 * step);
                let ray = Vec3::new(0.0, slope, -1.0).normalize();
                let view = glam::camera::rh::view::look_to_mat4(eye, ray, Vec3::Y);
                let origin = window_origin(eye, projection * view, 0.0, span);
                let offset = origin[1] + span * 0.5 - eye.z;
                // The crest under the eye must stay clear of both fading borders.
                assert!(
                    offset.abs() <= span * 0.375,
                    "{span} {height} {slope} {offset}"
                );
                offset
            };
            for height in [-3.0, -0.02, 0.0, 0.02, 3.0] {
                let mut previous = centre(height, -0.3);
                for i in -299_i16..=300 {
                    let z = centre(height, f32::from(i) * 0.001);
                    assert!(
                        (z - previous).abs() <= step,
                        "{span} {height} {i} {previous} {z}"
                    );
                    previous = z;
                }
                assert!((centre(height, 0.0) + span * 0.375).abs() <= step);
            }
            // A clear hit remains centred on the water three metres ahead.
            assert!((centre(1.5, -0.5) + 3.0).abs() <= step);
            assert!((centre(-1.5, 0.5) + 3.0).abs() <= step);
        }
    }

    #[test]
    fn caustic_projection_requires_support_even_for_an_explicit_request() {
        use CausticProjection::{Automatic, Cells, Sheets};
        for request in [Automatic, Sheets, Cells] {
            assert_eq!(request.resolve(true, false), Sheets);
        }
        assert_eq!(Automatic.resolve(true, true), Cells);
        assert_eq!(Automatic.resolve(false, true), Sheets);
        assert_eq!(Cells.resolve(false, true), Cells);
        assert_eq!(Sheets.resolve(true, true), Sheets);
    }
}
