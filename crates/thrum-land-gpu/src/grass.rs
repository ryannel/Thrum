//! Grass on the soils that grow it: blades that the device picks afresh for every picture.
//!
//! The processor says which blocks of ground a picture sees grass on. The device takes the tiles of
//! each, then their blades (`grow.wgsl`), and draws what is left with five indirect draws, one for
//! each number of stretches a blade is drawn in and one for flowers (`blades.wgsl`). Nothing is kept
//! from one picture to the next but what blew then, so a picture that is thrown away leaves nothing
//! behind.
//!
//! Every tile takes its blades from the start of one endless list, and takes more of them the nearer
//! it is. So a blade that comes begins as nothing, and one that goes ends so. The fewer there are,
//! the wider each is, down to a pixel, and the more its light is that of a whole meadow, which the
//! ground itself takes over farther off (`canopy.wgsl`).
use thrum_render::{
    contribution::{ContributionFrame, SceneSurface, ShadowBounds},
    memory::MemoryTally,
    runtime::{ComputePipeline, DeviceSite, RenderPipeline},
};

use crate::{
    feed::{Air, Walker},
    gpu::{Kit, bound, buffer, group, sampler, texture},
    pages::Square,
};

/// Tiles along a side of a block, which one group of the device looks at.
const BLOCK: i32 = 8;
/// Blades that there is room for, in five stretches, three, two and one, and then flowers.
const ROOM: [u32; 5] = [24_576, 65_536, 98_304, 131_072, 16_384];
/// Blades of as many sizes as are drawn as strips.
const STRIPS: usize = 4;
/// Bunches of 64 places that one picture may look at.
const BUNCHES: u64 = 49_152;
/// Bytes one blade takes: `GrassBlade` of `grass.wgsl`.
const BLADE: u64 = 40;
/// Walkers' last stretches that part the grass in one picture.
pub(crate) const WALKS: usize = 32;
/// Blades a square metre at the eye when nothing is left out.
const DENSE: f32 = 850.0;
/// How far off they begin to thin, in metres, and by what power of the distance.
const NEAR: f32 = 3.6;
const THINS: f32 = 1.7;
/// Of all its blades, how many a picture may gain or lose in a second.
const SETTLES: f32 = 0.4;
/// How far off the last blade stands, in metres, where the finest ground reaches that far.
const REACH: f32 = 105.0;

/// `GrassAir` of `grass.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Blows {
    wind: [f32; 2],
    travel: [f32; 2],
    beat: f32,
    padding: [f32; 3],
}

impl From<Air> for Blows {
    fn from(air: Air) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "both lie within a tile and a beat"
        )]
        let narrow = |value: f64| value as f32;
        Self {
            wind: air.wind,
            travel: air.travel.map(|axis| narrow(axis.rem_euclid(Air::TILE))),
            beat: narrow(air.seconds.rem_euclid(Air::BEAT)),
            padding: [0.0; 3],
        }
    }
}

/// `GrassFrame` of `grass.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Frame {
    clip: [[f32; 4]; 4],
    eye: [f32; 3],
    pixel: f32,
    now: Blows,
    before: Blows,
    gusts: [[f32; 4]; 3],
    dense: f32,
    near: f32,
    thins: f32,
    reach: f32,
    cells: f32,
    side: f32,
    parted: u32,
    history: u32,
    wider: f32,
    padding: [f32; 3],
}

/// The end of `GroundFrame` in `ground.wgsl`: what grass is drawn by once it is picked.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Seen {
    eye: [f32; 3],
    pixel: f32,
    near: f32,
    thins: f32,
    wider: f32,
    padding: f32,
}

/// `GrassBlock` of `grow.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Block {
    square: Square,
    first: [i32; 2],
    padding: [i32; 2],
}

/// The numbers that a program written in WGSL shares with this one.
fn rooms() -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut first = 0;
    for (size, room) in ROOM.iter().enumerate() {
        let _ = writeln!(
            out,
            "const GRASS_FIRST_{size}: u32 = {first}u;\nconst GRASS_ROOM_{size}: u32 = {room}u;"
        );
        first += room;
    }
    out
}

pub(crate) fn grow_source() -> String {
    [
        &group(1),
        include_str!("ground.wgsl"),
        include_str!("soils.wgsl"),
        "@group(1) @binding(6) var ground_near: texture_2d_array<u32>;",
        include_str!("grass.wgsl"),
        include_str!("breeze.wgsl"),
        &rooms(),
        include_str!("grow.wgsl"),
    ]
    .join("\n")
}

pub(crate) fn settle_source() -> String {
    rooms() + include_str!("settle.wgsl")
}

/// The programs that pick blades, which no scene changes, and how they are bound.
pub(crate) struct Growers {
    frame: wgpu::BindGroupLayout,
    ground: wgpu::BindGroupLayout,
    tiles: wgpu::BindGroupLayout,
    empty: wgpu::BindGroupLayout,
    blades: wgpu::BindGroupLayout,
    settled: wgpu::BindGroupLayout,
    pick_tiles: ComputePipeline,
    pick_blades: ComputePipeline,
    settle: ComputePipeline,
}

impl Growers {
    pub(crate) fn new(device: &DeviceSite) -> Self {
        let own = wgpu::ShaderStages::COMPUTE;
        let bare: &wgpu::Device = device;
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            bare.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let written = |binding| {
            let mut entry = buffer(binding, own, false);
            entry.ty = wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            };
            entry
        };
        let filtered = wgpu::TextureSampleType::Float { filterable: true };
        let plain = wgpu::TextureSampleType::Float { filterable: false };
        let frame = layout(
            "grass frame",
            &[
                buffer(0, own, true),
                buffer(1, own, false),
                buffer(2, own, false),
            ],
        );
        let ground = layout(
            "grass ground",
            &[
                buffer(0, own, true),
                buffer(1, own, false),
                texture(2, own, plain),
                buffer(3, own, false),
                texture(4, own, filtered),
                sampler(5, own),
                texture(6, own, wgpu::TextureSampleType::Uint),
            ],
        );
        let tiles = layout("grass tiles", &[written(0), written(1)]);
        let blades = layout(
            "grass blades",
            &[buffer(0, own, false), written(1), written(2)],
        );
        let settled = layout("grass draws", &[buffer(0, own, false), written(1)]);
        let empty = layout("grass nothing", &[]);
        let module = |label, source: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let program =
            |label, module: &wgpu::ShaderModule, layouts: &[&wgpu::BindGroupLayout], entry| {
                let layouts: Vec<_> = layouts.iter().copied().map(Some).collect();
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &layouts,
                    immediate_size: 0,
                });
                device.compute(&wgpu::ComputePipelineDescriptor {
                    label: Some(label),
                    layout: Some(&layout),
                    module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                })
            };
        let grow = module("grass", grow_source());
        let settle = module("grass draws", settle_source());
        Self {
            pick_tiles: program(
                "grass tiles",
                &grow,
                &[&frame, &ground, &tiles],
                "grass_tiles",
            ),
            pick_blades: program(
                "grass blades",
                &grow,
                &[&frame, &ground, &empty, &blades],
                "grass_blades",
            ),
            settle: program("grass draws", &settle, &[&settled], "grass_settled"),
            frame,
            ground,
            tiles,
            empty,
            blades,
            settled,
        }
    }
}

/// `GrassRow` of `blades.wgsl`.
const ROWS: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: BLADE,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float16x2, 2 => Snorm16x2, 3 => Float16x2, 4 => Float16x2,
        5 => Unorm8x4, 6 => Snorm8x4, 7 => Uint32
    ],
};

/// The programs that draw blades and flowers in the light of one prepared scene.
pub(crate) struct Drawers {
    blades: RenderPipeline,
    flowers: RenderPipeline,
}

impl Drawers {
    pub(crate) fn new(
        surface: &SceneSurface<'_>,
        module: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        shadowed: bool,
    ) -> Self {
        let program = |label, entry, topology| {
            drawer(surface, module, layout, shadowed, (label, entry, topology))
        };
        Self {
            blades: program(
                "grass",
                "grass_vertex",
                wgpu::PrimitiveTopology::TriangleStrip,
            ),
            flowers: program(
                "grass flowers",
                "grass_flower_vertex",
                wgpu::PrimitiveTopology::TriangleList,
            ),
        }
    }
}

fn drawer(
    surface: &SceneSurface<'_>,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    shadowed: bool,
    (label, entry, topology): (&str, &str, wgpu::PrimitiveTopology),
) -> RenderPipeline {
    let targets = surface.color_formats.map(|format| {
        Some(wgpu::ColorTargetState {
            format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })
    });
    surface.device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(ROWS)],
        },
        // A blade has two sides.
        primitive: wgpu::PrimitiveState {
            topology,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: surface.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(if shadowed {
                "grass_shadowed_fragment"
            } else {
                "grass_fragment"
            }),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The grass of one land on the device.
pub(crate) struct Grass {
    frame: wgpu::Buffer,
    blocks: wgpu::Buffer,
    walks: wgpu::Buffer,
    jobs: wgpu::Buffer,
    bunches: wgpu::Buffer,
    counts: wgpu::Buffer,
    blades: wgpu::Buffer,
    draws: wgpu::Buffer,
    groups: Option<Groups>,
    /// Blocks of this picture.
    count: u32,
    /// Whether any of it flowers.
    blooms: bool,
    /// Of the blades of a full picture, how many there are. It goes to where it should be slowly,
    /// so that no blade comes or goes at once.
    share: f32,
    /// What this picture's grass is drawn by, for the ground's own record.
    pub(crate) seen: Seen,
    /// What blew in this picture, and in the last one that the device drew.
    blows: Blows,
    blew: Option<Blows>,
}

struct Groups {
    frame: wgpu::BindGroup,
    ground: wgpu::BindGroup,
    tiles: wgpu::BindGroup,
    nothing: wgpu::BindGroup,
    blades: wgpu::BindGroup,
    settled: wgpu::BindGroup,
}

/// What grass reads of the ground it stands on.
pub(crate) struct Under<'a> {
    pub(crate) frame: &'a wgpu::Buffer,
    pub(crate) cones: &'a wgpu::Buffer,
    pub(crate) heights: &'a wgpu::TextureView,
    pub(crate) soils: &'a wgpu::Buffer,
    pub(crate) pictures: &'a wgpu::TextureView,
    pub(crate) sampler: &'a wgpu::Sampler,
    pub(crate) near: &'a wgpu::TextureView,
}

/// What of a land and its picture decides where grass is looked for.
pub(crate) struct Field<'a> {
    pub(crate) frame: &'a ContributionFrame,
    /// Where the picture is seen from, or where somebody stands for whom the grass is chosen.
    pub(crate) eye: [f32; 3],
    pub(crate) squares: &'a [(Square, ShadowBounds)],
    pub(crate) origin: [f32; 2],
    pub(crate) cell: f32,
    /// How far the finest ground reaches, in metres.
    pub(crate) finest: f32,
    pub(crate) air: Air,
    pub(crate) walkers: &'a [Walker],
    /// Blades to draw, in hundredths of those of a full picture, and the seconds since the last one.
    pub(crate) blades: u32,
    pub(crate) seconds: f32,
    pub(crate) history: bool,
    pub(crate) blooms: bool,
}

impl Grass {
    pub(crate) fn new(kit: &Kit) -> Self {
        use wgpu::BufferUsages as U;
        let buffer = |label, size, usage| {
            kit.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | U::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let room: u32 = ROOM.iter().sum();
        Self {
            frame: buffer("grass frame", size_of::<Frame>() as u64, U::UNIFORM),
            blocks: buffer(
                "grass blocks",
                size_of::<Block>() as u64 * 1_024,
                U::STORAGE,
            ),
            walks: buffer(
                "grass walks",
                (size_of::<Walker>() * WALKS) as u64,
                U::STORAGE,
            ),
            jobs: buffer("grass jobs", 16, U::STORAGE | U::INDIRECT),
            bunches: buffer("grass bunches", BUNCHES * 8, U::STORAGE),
            counts: buffer("grass counts", 32, U::STORAGE),
            blades: buffer(
                "grass blades",
                u64::from(room) * BLADE,
                U::STORAGE | U::VERTEX,
            ),
            draws: buffer(
                "grass draws",
                16 * ROOM.len() as u64,
                U::STORAGE | U::INDIRECT,
            ),
            groups: None,
            count: 0,
            blooms: false,
            share: f32::NAN,
            seen: Seen::default(),
            blows: Blows::default(),
            blew: None,
        }
    }

    /// Bind other buffers of the ground.
    pub(crate) fn bind(&mut self, kit: &Kit, under: &Under<'_>) {
        let growers = &kit.growers;
        let group = |label, layout, entries: &[wgpu::BindGroupEntry<'_>]| {
            kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries,
            })
        };
        let view = wgpu::BindingResource::TextureView;
        self.groups = Some(Groups {
            frame: group(
                "grass frame",
                &growers.frame,
                &[
                    bound(0, self.frame.as_entire_binding()),
                    bound(1, self.blocks.as_entire_binding()),
                    bound(2, self.walks.as_entire_binding()),
                ],
            ),
            ground: group(
                "grass ground",
                &growers.ground,
                &[
                    bound(0, under.frame.as_entire_binding()),
                    bound(1, under.cones.as_entire_binding()),
                    bound(2, view(under.heights)),
                    bound(3, under.soils.as_entire_binding()),
                    bound(4, view(under.pictures)),
                    bound(5, wgpu::BindingResource::Sampler(under.sampler)),
                    bound(6, view(under.near)),
                ],
            ),
            tiles: group(
                "grass tiles",
                &growers.tiles,
                &[
                    bound(0, self.jobs.as_entire_binding()),
                    bound(1, self.bunches.as_entire_binding()),
                ],
            ),
            nothing: group("grass nothing", &growers.empty, &[]),
            blades: group(
                "grass blades",
                &growers.blades,
                &[
                    bound(0, self.bunches.as_entire_binding()),
                    bound(1, self.counts.as_entire_binding()),
                    bound(2, self.blades.as_entire_binding()),
                ],
            ),
            settled: group(
                "grass draws",
                &growers.settled,
                &[
                    bound(0, self.counts.as_entire_binding()),
                    bound(1, self.draws.as_entire_binding()),
                ],
            ),
        });
    }

    /// Write what a picture looks for grass on. It is true where a buffer grew, and has to be bound.
    pub(crate) fn write(&mut self, kit: &Kit, field: &Field<'_>) -> bool {
        let frame = field.frame;
        // A tile is about a metre, and a power of two of the ground's cells or of a cell's parts.
        let cells = field.cell.recip().log2().round().exp2().min(2.0);
        let side = cells * field.cell;
        let reach = REACH.min(field.finest);
        let clip = glam::Mat4::from_cols_array_2d(&frame.unjittered_view_proj);
        let tall = clip.row(1).truncate().length();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a picture is a few thousand high"
        )]
        let pixel = 2.0 / (tall.max(1e-3) * frame.render_extent[1].max(1) as f32);
        // A long lens brings far grass near.
        let lens = (3.0_f32.sqrt() / tall.max(1e-3)).clamp(0.25, 1.0);
        let mut blocks = Vec::new();
        for (square, bounds) in field.squares {
            let near = square.level() == 0 && bounds.overlaps_clip(frame.unjittered_view_proj);
            if near {
                blocks_of(
                    square,
                    *bounds,
                    field,
                    [cells, side, reach / lens],
                    &mut blocks,
                );
            }
        }
        blocks.truncate(65_535);
        self.count = u32::try_from(blocks.len()).unwrap_or(0);
        self.blooms = field.blooms;
        self.blows = Blows::from(field.air);
        let walks: Vec<Walker> = field.walkers.iter().copied().take(WALKS).collect();
        #[expect(clippy::cast_precision_loss, reason = "a share in hundredths")]
        let wanted = field.blades as f32 / 100.0;
        self.share = if self.share.is_nan() {
            wanted
        } else {
            let most = SETTLES * field.seconds;
            self.share + (wanted - self.share).clamp(-most, most)
        };
        let written = Frame {
            clip: frame.unjittered_view_proj,
            eye: field.eye,
            pixel,
            now: self.blows,
            before: self.blew.unwrap_or(self.blows),
            gusts: field.air.gusts.map(|[x, z, share]| [x, z, share, 0.0]),
            dense: DENSE * self.share,
            // Wide enough to hide nearly as much. They are never so wide that one looks like a leaf.
            wider: self.share.powf(-0.6),
            near: NEAR / lens,
            thins: THINS,
            reach: (reach / lens).min(field.finest),
            cells,
            side,
            parted: u32::try_from(walks.len()).unwrap_or(0),
            history: u32::from(field.history && self.blew.is_some()),
            padding: [0.0; 3],
        };
        self.seen = Seen {
            eye: written.eye,
            pixel,
            near: written.near,
            thins: written.thins,
            wider: written.wider,
            padding: 0.0,
        };
        let queue = &kit.queue;
        queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&written));
        queue.write_buffer(&self.walks, 0, bytemuck::cast_slice(&walks));
        queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(&[0_u32, 1, 1, 0]));
        queue.write_buffer(&self.counts, 0, &[0; 32]);
        let bytes: &[u8] = bytemuck::cast_slice(&blocks);
        let grew = crate::gpu::grow(kit, &mut self.blocks, bytes.len() as u64);
        queue.write_buffer(&self.blocks, 0, bytes);
        grew || self.groups.is_none()
    }

    pub(crate) const fn waits(&self) -> bool {
        self.count > 0
    }

    pub(crate) fn encode(&self, kit: &Kit, pass: &mut wgpu::ComputePass<'_>) {
        let Some(groups) = self.groups.as_ref().filter(|_| self.count > 0) else {
            return;
        };
        let growers = &kit.growers;
        pass.set_bind_group(0, &groups.frame, &[]);
        pass.set_bind_group(1, &groups.ground, &[]);
        pass.set_bind_group(2, &groups.tiles, &[]);
        pass.set_pipeline(&growers.pick_tiles);
        pass.dispatch_workgroups(self.count, 1, 1);
        pass.set_bind_group(2, &groups.nothing, &[]);
        pass.set_bind_group(3, &groups.blades, &[]);
        pass.set_pipeline(&growers.pick_blades);
        pass.dispatch_workgroups_indirect(&self.jobs, 0);
        pass.set_bind_group(0, &groups.settled, &[]);
        pass.set_pipeline(&growers.settle);
        pass.dispatch_workgroups(1, 1, 1);
    }

    /// Draw the blades that were picked, and their flowers. What the programs read is bound.
    pub(crate) fn draw(&self, programs: &Drawers, pass: &mut wgpu::RenderPass<'_>) {
        let mut first = 0;
        pass.set_pipeline(&programs.blades);
        for (size, room) in (0_u64..).zip(ROOM) {
            if size == STRIPS as u64 {
                if !self.blooms {
                    break;
                }
                pass.set_pipeline(&programs.flowers);
            }
            let end = first + u64::from(room) * BLADE;
            pass.set_vertex_buffer(0, self.blades.slice(first..end));
            pass.draw_indirect(&self.draws, size * 16);
            first = end;
        }
    }

    /// The device has this picture.
    pub(crate) const fn submitted(&mut self) {
        self.blew = Some(self.blows);
    }

    pub(crate) fn memory(&self, held: &mut MemoryTally) {
        for buffer in [
            &self.frame,
            &self.blocks,
            &self.walks,
            &self.jobs,
            &self.bunches,
            &self.counts,
            &self.blades,
            &self.draws,
        ] {
            held.buffer("grass", buffer);
        }
    }
}

/// The blocks of one patch that a picture may see grass on.
fn blocks_of(
    square: &Square,
    bounds: ShadowBounds,
    field: &Field<'_>,
    [cells, side, reach]: [f32; 3],
    out: &mut Vec<Block>,
) {
    let [low, high] = bounds.corners();
    let across = side * whole(BLOCK);
    let first = square.corner().map(|at| whole(at) / cells / whole(BLOCK));
    let count = whole(crate::select::PATCH) / cells / whole(BLOCK);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a land has few thousand cells"
    )]
    let blocks = |from: f32| (from.floor() as i32, (from + count).ceil() as i32);
    let ((x0, x1), (z0, z1)) = (blocks(first[0]), blocks(first[1]));
    let eye = field.eye;
    // Grass stands above the ground, and leans out over the edge of its block.
    let taller = 2.0;
    for z in z0..z1 {
        for x in x0..x1 {
            let corner = [
                field.origin[0] + whole(x) * across,
                field.origin[1] + whole(z) * across,
            ];
            let from = [corner[0] - 1.0, low[1], corner[1] - 1.0];
            let to = [
                corner[0] + across + 1.0,
                high[1] + taller,
                corner[1] + across + 1.0,
            ];
            let away = (0..3)
                .map(|axis| (from[axis] - eye[axis]).max(eye[axis] - to[axis]).max(0.0))
                .map(|away| away * away)
                .sum::<f32>()
                .sqrt();
            let seen = || {
                ShadowBounds::new(from, to)
                    .is_none_or(|bounds| bounds.overlaps_clip(field.frame.unjittered_view_proj))
            };
            if away < reach && seen() {
                out.push(Block {
                    square: *square,
                    first: [x * BLOCK, z * BLOCK],
                    padding: [0; 2],
                });
            }
        }
    }
}

fn whole(value: i32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "cells are far fewer than 2^24")]
    let value = value as f32;
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_have_the_layout_the_programs_read() {
        assert_eq!(size_of::<Frame>(), 240);
        assert_eq!(size_of::<Block>(), 64);
        assert_eq!(size_of::<Walker>(), 32);
        assert_eq!(size_of::<Blows>(), 32);
    }

    #[test]
    fn a_blade_leans_in_the_gust_that_a_rule_reads_there() {
        let Some(gpu) = thrum_test_support::gpu("gusts", None) else {
            return;
        };
        let (device, queue) = gpu.portable(None);
        let air = Air {
            wind: [6.0, -3.0],
            travel: [1_234.5, -987.25],
            seconds: 300.0,
            gusts: [[7.0, 2.0, 0.2], [-5.0, 13.0, 0.12], [19.0, 11.0, 0.08]],
        };
        let frame = Frame {
            gusts: air.gusts.map(|[x, z, share]| [x, z, share, 0.0]),
            now: Blows::from(air),
            ..Frame::default()
        };
        let places: Vec<[f32; 2]> = (0_i32..1_024)
            .map(|step| [step * 37 % 4_001 - 2_000, step * 91 % 3_989 - 1_990])
            .map(|place| {
                place.map(|metres| f32::from(i16::try_from(metres).expect("a small number")))
            })
            .collect();
        let source = [
            include_str!("grass.wgsl"),
            include_str!("breeze.wgsl"),
            "@group(0) @binding(0) var<uniform> grass: GrassFrame;
            @group(0) @binding(1) var<storage, read_write> places: array<vec2<f32>>;
            @compute @workgroup_size(64) fn blow(@builtin(global_invocation_id) id: vec3<u32>) {
                places[id.x].x = grass_gust(places[id.x], grass.now);
            }",
        ]
        .concat();
        let program = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("gusts"),
            layout: None,
            module: &device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("gusts"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            }),
            entry_point: Some("blow"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let filled = |label, bytes: &[u8], usage| {
            let filled = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            queue.write_buffer(&filled, 0, bytes);
            filled
        };
        let uniform = filled(
            "frame",
            bytemuck::bytes_of(&frame),
            wgpu::BufferUsages::UNIFORM,
        );
        let found = filled(
            "places",
            bytemuck::cast_slice(&places),
            wgpu::BufferUsages::STORAGE,
        );
        let reads = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gusts"),
            layout: &program.get_bind_group_layout(0),
            entries: &[
                bound(0, uniform.as_entire_binding()),
                bound(1, found.as_entire_binding()),
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&program);
            pass.set_bind_group(0, &reads, &[]);
            pass.dispatch_workgroups(16, 1, 1);
        }
        queue.submit([encoder.finish()]);
        let blown = thrum_test_support::readback::buffer(&device, &queue, &found, ..);
        let blown: Vec<[f32; 2]> = bytemuck::pod_collect_to_vec(&blown);
        for (place, [gust, _]) in places.iter().zip(blown) {
            let ruled = air.gust(place.map(f64::from));
            assert!(
                (ruled - f64::from(gust)).abs() < 0.005,
                "{gust} for {ruled} at {place:?}"
            );
        }
    }
}
