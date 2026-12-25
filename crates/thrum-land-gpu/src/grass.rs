//! Grass on the soils that grow it: blades that the device picks afresh for every picture.
//!
//! The processor says which blocks of ground a picture sees grass on. The device takes the tiles of
//! each, then their blades (`grow.wgsl`), and draws what is left with six indirect draws, one for
//! each number of stretches a blade is drawn in and two for flowers (`blades.wgsl`). Nothing is kept
//! from one picture to the next but what blew then, so a picture that is thrown away leaves nothing
//! behind.
//!
//! Before any blade is picked, every tile says how many it wants, and what the picture has no room
//! for is thinned out everywhere alike (`room.wgsl`). So the same picture is the same every time,
//! whichever tile the device came to first.
//!
//! Every tile takes its blades from the start of one endless list, and takes more of them the nearer
//! it is. So a blade that comes begins as nothing, and one that goes ends so. The fewer there are,
//! the wider each is, down to a pixel, and the more its light is that of a whole meadow, which the
//! ground itself takes over farther off (`canopy.wgsl`).
use std::sync::Arc;

use thrum_render::{
    contribution::{ContributionFrame, SceneSurface, ShadowBounds},
    memory::MemoryTally,
    runtime::{ComputePipeline, DeviceSite, RenderPipeline},
};

use crate::{
    among::Among,
    feed::{Air, GrassLook, Piece, Walker},
    gpu::{Kit, bound, buffer, group, sampler, texture},
    pages::Square,
};

/// Tiles along a side of a block, which one group of the device looks at.
pub(crate) const BLOCK: i32 = 8;
/// Blades that there is room for in five stretches, three, two and one, then flowers with petals and
/// those too small for any. A blade that finds none among the longer ones is drawn plainer, so there
/// is room for as many of one stretch as a picture may have in all.
const ROOM: [u32; 6] = [81_920, 98_304, 114_688, 262_144, 16_384, 32_768];
/// Blades of as many sizes as are drawn as strips.
const STRIPS: usize = 4;
/// Bunches of 64 places that one picture may look at, which is as many groups as one dispatch has.
const BUNCHES: u32 = 65_535;
/// Bytes a bunch takes: `GrassBunch` of `grow.wgsl`.
const BUNCH: u64 = 16;
/// Tiles that may want grass, each of which has a bunch that may not be full.
const TILES: u32 = BUNCHES - ROOM[3] / 64 - 64;
/// Rings of distance that tiles are counted by, and the bytes of `GrassTally` of `room.wgsl`.
const RINGS: u32 = 64;
const TALLY: usize = 64 + 3 * 4 * RINGS as usize;
/// Bytes one blade takes: `GrassBlade` of `grass.wgsl`.
const BLADE: u64 = 40;
/// Stretches of walkers' ways that part the grass in one picture.
pub(crate) const WALKS: usize = 64;
/// How tall the tallest blade is, by how tall its soil says that the grass is.
const TALLEST: f32 = 1.9;
/// How far from its place in a tile a blade may crowd to its tuft, in metres.
const CROWDS: f32 = 0.16;
/// How far out from its middle a flower goes, in metres.
const PETAL: f32 = 0.017;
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
    pieces: [u32; 2],
}

/// The numbers that a program written in WGSL shares with this one.
fn shared() -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "const GRASS_TILES: f32 = {TILES}.0;\nconst GRASS_RINGS: u32 = {RINGS}u;
        const GRASS_WALKS: u32 = {WALKS}u;\nconst GRASS_TALLEST: f32 = {TALLEST:?};
        const GRASS_CROWDS: f32 = {CROWDS:?};\nconst GRASS_PETAL: f32 = {PETAL:?};\n"
    );
    let mut first = 0;
    for (kind, room) in ROOM.iter().enumerate() {
        let _ = writeln!(
            out,
            "const GRASS_FIRST_{kind}: u32 = {first}u;\nconst GRASS_ROOM_{kind}: f32 = {room}.0;"
        );
        first += room;
    }
    out
}

/// Of the light that comes back from a meadow, how much is its flowers': as much as they cover.
pub(crate) fn petals_share(grass: &GrassLook) -> f32 {
    // Six petals cover half as much again as a square of that side, and a tuft in five has few.
    const COVERS: f32 = 1.55 * PETAL * PETAL * 0.8;
    COVERS * grass.flowers.min(0.25 * DENSE * grass.thick)
}

pub(crate) fn grow_source() -> String {
    [
        &group(1),
        include_str!("ground.wgsl"),
        include_str!("soils.wgsl"),
        "@group(1) @binding(6) var ground_near: texture_2d_array<u32>;",
        include_str!("grass.wgsl"),
        include_str!("breeze.wgsl"),
        &shared(),
        include_str!("room.wgsl"),
        include_str!("under.wgsl"),
        include_str!("grow.wgsl"),
    ]
    .join("\n")
}

pub(crate) fn settle_source() -> String {
    shared() + include_str!("settle.wgsl")
}

/// The programs that pick blades, which no scene changes, and how they are bound.
pub(crate) struct Growers {
    frame: wgpu::BindGroupLayout,
    ground: wgpu::BindGroupLayout,
    tiles: wgpu::BindGroupLayout,
    empty: wgpu::BindGroupLayout,
    blades: wgpu::BindGroupLayout,
    settled: wgpu::BindGroupLayout,
    wish: ComputePipeline,
    fit: ComputePipeline,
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
        let tiles = layout("grass tiles", &[written(0), written(1), written(2)]);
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
        let of_tiles = [&frame, &ground, &tiles];
        Self {
            wish: program("grass wishes", &grow, &of_tiles, "grass_wishes"),
            fit: program("grass room", &grow, &of_tiles, "grass_fits"),
            pick_tiles: program("grass tiles", &grow, &of_tiles, "grass_tiles"),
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
    among: Among,
    jobs: wgpu::Buffer,
    bunches: wgpu::Buffer,
    tally: wgpu::Buffer,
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
    /// Its sides, in metres.
    pub(crate) size: [f32; 2],
    /// How far the finest ground reaches, in metres.
    pub(crate) finest: f32,
    pub(crate) air: Air,
    pub(crate) walkers: &'a [Walker],
    pub(crate) pieces: &'a Arc<[Piece]>,
    /// How tall the tallest grass is that any soil of the land grows, in metres.
    pub(crate) tallest: f32,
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
            among: Among::new(kit),
            jobs: buffer("grass jobs", 16, U::STORAGE | U::INDIRECT),
            bunches: buffer("grass bunches", u64::from(BUNCHES) * BUNCH, U::STORAGE),
            tally: buffer("grass tally", TALLY as u64, U::STORAGE),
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
                    bound(2, self.among.buffer().as_entire_binding()),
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
                    bound(2, self.tally.as_entire_binding()),
                ],
            ),
            nothing: group("grass nothing", &growers.empty, &[]),
            blades: group(
                "grass blades",
                &growers.blades,
                &[
                    bound(0, self.bunches.as_entire_binding()),
                    bound(1, self.tally.as_entire_binding()),
                    bound(2, self.blades.as_entire_binding()),
                ],
            ),
            settled: group(
                "grass draws",
                &growers.settled,
                &[
                    bound(0, self.tally.as_entire_binding()),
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
        let far = (reach / lens).min(field.finest);
        let sight = Sight {
            clip: frame.unjittered_view_proj,
            eye: field.eye,
            origin: field.origin,
            cells,
            side,
            reach: far,
            tallest: field.tallest,
        };
        let mut blocks = sight.blocks(field.squares);
        blocks.truncate(65_535);
        self.count = u32::try_from(blocks.len()).unwrap_or(0);
        self.blooms = field.blooms;
        self.blows = Blows::from(field.air);
        let mut grew = self.among.follow(
            kit,
            field.pieces,
            field.origin,
            side * whole(BLOCK),
            field.size,
        );
        for block in &mut blocks {
            block.pieces = self
                .among
                .on(block.first.map(|tile| tile.div_euclid(BLOCK)));
        }
        let walks = &field.walkers[..field.walkers.len().min(WALKS)];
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
            reach: far,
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
        self.among.part(kit, walks);
        queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(&[0_u32, 1, 1, 0]));
        queue.write_buffer(&self.tally, 0, &[0; TALLY]);
        let bytes: &[u8] = bytemuck::cast_slice(&blocks);
        grew |= crate::gpu::grow(kit, &mut self.blocks, bytes.len() as u64);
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
        pass.set_pipeline(&growers.wish);
        pass.dispatch_workgroups(self.count, 1, 1);
        pass.set_pipeline(&growers.fit);
        pass.dispatch_workgroups(1, 1, 1);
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
        for (kind, room) in (0_u64..).zip(ROOM) {
            if kind == STRIPS as u64 {
                if !self.blooms {
                    break;
                }
                pass.set_pipeline(&programs.flowers);
            }
            let end = first + u64::from(room) * BLADE;
            pass.set_vertex_buffer(0, self.blades.slice(first..end));
            pass.draw_indirect(&self.draws, kind * 16);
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
            self.among.buffer(),
            &self.jobs,
            &self.bunches,
            &self.tally,
            &self.blades,
            &self.draws,
        ] {
            held.buffer("grass", buffer);
        }
    }
}

/// Where a picture looks for grass.
struct Sight {
    clip: [[f32; 4]; 4],
    eye: [f32; 3],
    /// The first corner of the land.
    origin: [f32; 2],
    /// The side of a tile, in cells of the land and in metres.
    cells: f32,
    side: f32,
    /// How far off the last grass stands, and how tall the tallest is.
    reach: f32,
    tallest: f32,
}

impl Sight {
    /// The box round the blades that stand on a box of ground. They lean out over its ends.
    fn grown(&self, [low, high]: [[f32; 3]; 2]) -> [[f32; 3]; 2] {
        let tall = TALLEST * self.tallest;
        let aside = 0.75 * tall + CROWDS;
        [
            [low[0] - aside, low[1], low[2] - aside],
            [high[0] + aside, high[1] + tall, high[2] + aside],
        ]
    }

    fn shows(&self, [low, high]: [[f32; 3]; 2]) -> bool {
        ShadowBounds::new(low, high).is_none_or(|bounds| bounds.overlaps_clip(self.clip))
    }

    fn reaches(&self, [low, high]: [[f32; 3]; 2]) -> bool {
        let away = (0..3)
            .map(|axis| {
                let eye = self.eye[axis];
                (low[axis] - eye).max(eye - high[axis]).max(0.0)
            })
            .map(|away| away * away)
            .sum::<f32>();
        away < self.reach * self.reach
    }

    /// The blocks of these patches on which there may be a blade to see.
    fn blocks(&self, squares: &[(Square, ShadowBounds)]) -> Vec<Block> {
        let across = self.side * whole(BLOCK);
        let count = whole(crate::select::PATCH) / self.cells / whole(BLOCK);
        let mut seen = Vec::new();
        for (square, bounds) in squares {
            let [low, high] = bounds.corners();
            if square.level() != 0 || !self.shows(self.grown([low, high])) {
                continue;
            }
            let first = square
                .corner()
                .map(|at| whole(at) / self.cells / whole(BLOCK));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a land has few thousand cells"
            )]
            let [(x0, x1), (z0, z1)] =
                first.map(|from| (from.floor() as i32, (from + count).ceil() as i32));
            for (z, x) in (z0..z1).flat_map(|z| (x0..x1).map(move |x| (z, x))) {
                let corner = [
                    self.origin[0] + whole(x) * across,
                    self.origin[1] + whole(z) * across,
                ];
                let block = self.grown([
                    [corner[0], low[1], corner[1]],
                    [corner[0] + across, high[1], corner[1] + across],
                ]);
                if self.reaches(block) && self.shows(block) {
                    seen.push(Block {
                        square: *square,
                        first: [x * BLOCK, z * BLOCK],
                        pieces: [0; 2],
                    });
                }
            }
        }
        seen
    }
}

pub(crate) fn whole(value: i32) -> f32 {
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
        assert_eq!(TALLY, 832);
        assert_eq!(size_of::<Blows>(), 32);
    }

    /// A blade shows wherever it is before the eye, though the ground it stands on is behind or below.
    #[test]
    fn every_blade_before_the_eye_stands_on_a_block_that_is_looked_at() {
        const TALL: f32 = 2.5;
        // Four patches of level ground that meet at the eye.
        let patches = [[0, 0], [32, 0], [0, 32], [32, 32]].map(|[x, z]| {
            let square: Square = bytemuck::cast([[x, z, 0, 0], [0; 4], [0; 4]]);
            let at = [x, z].map(|cell| whole(cell) - 32.0);
            let bounds = ShadowBounds::new([at[0], 0.0, at[1]], [at[0] + 32.0, 0.0, at[1] + 32.0]);
            (square, bounds.expect("a patch"))
        });
        let mut before = 0;
        for (up, turn) in [
            (-0.5_f32, 0.0_f32),
            (0.0, 0.7),
            (0.36, 1.5),
            (0.6, 3.0),
            (0.9, 5.1),
        ] {
            let eye = glam::Vec3::new(0.1, 1.7, 0.1);
            let ahead = glam::Vec3::new(turn.sin() * up.cos(), up.sin(), -turn.cos() * up.cos());
            let clip = glam::camera::rh::proj::directx::perspective_infinite_reverse(
                1.05,
                16.0 / 9.0,
                0.1,
            ) * glam::camera::rh::view::look_to_mat4(eye, ahead, glam::Vec3::Y);
            let sight = Sight {
                clip: clip.to_cols_array_2d(),
                eye: eye.to_array(),
                origin: [-32.0; 2],
                cells: 1.0,
                side: 1.0,
                reach: 105.0,
                tallest: TALL,
            };
            let blocks = sight.blocks(&patches);
            for step in 0_i32..40_000 {
                let part = |by: i32| whole(step * by % 4_001) / 4_001.0;
                let root = glam::Vec3::new(part(37) * 50.0 - 25.0, 0.0, part(91) * 50.0 - 25.0);
                let lean = part(53) * std::f32::consts::TAU;
                let leans = part(71) * 1.4;
                let out = glam::Vec3::new(
                    lean.cos() * leans.sin(),
                    leans.cos(),
                    lean.sin() * leans.sin(),
                );
                let tip = root + out * TALLEST * TALL * (1.0 - 0.25 * leans.sin());
                let shown = clip * tip.extend(1.0);
                if shown.w < 0.1 || shown.x.abs() > shown.w || shown.y.abs() > shown.w {
                    continue;
                }
                before += 1;
                #[expect(clippy::cast_possible_truncation, reason = "a small number")]
                let block = [root.x, root.z].map(|at| ((at + 32.0) / 8.0).floor() as i32 * BLOCK);
                assert!(
                    blocks.iter().any(|looked| looked.first == block),
                    "{tip:?} from {root:?}, looking {up} up"
                );
            }
        }
        assert!(before > 20_000, "{before} blades");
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
