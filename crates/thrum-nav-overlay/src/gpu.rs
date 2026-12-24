//! The contribution: a late pass writing the solids into scene depth, then the overlay's pass reading
//! that depth, their pipelines and their double-buffered uploads.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use thrum_render::binding;
use thrum_render::contribution::{
    AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
    EffectCadence, EffectGraph, SceneContribution, SceneSurface,
};
use thrum_render::runtime::FrameError;

use crate::batch::{FillVertex, LineInstance, Payload, TileHeader};
use crate::feed::{MARKS, MESH, PARTS, PATH, Part, SOLIDS, Snapshot, TILES};
use crate::solid::SolidVertex;
use crate::{OverlayFeed, OverlayLayers, OverlayStyle};

/// The overlay pass's name in the frame graph and its timings.
pub const PASS: &str = "navigation overlay";
/// The solids pass's name: it draws after the grid and writes scene depth, so the overlay hides behind solids.
pub const SOLIDS_PASS: &str = "navigation solids";
/// The tile grid pass's name: it drapes the tiles with no mesh on the scene's depth, before the solids
/// write theirs, so the drape lands on the ground the scene drew and never on a solid.
pub const GRID_PASS: &str = "navigation tile grid";
/// The passes' indices in the contribution's after-opaque list: the grid, the solids, then the overlay.
const GRID_INDEX: usize = 0;
const SOLIDS_INDEX: usize = 1;

const SHADER: &str = include_str!("overlay.wgsl");
/// The smallest buffer of a part, which also holds an empty tile grid's header and one word.
const MIN_CAPACITY: u64 = 256;

/// The shader's style and placement record.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct OverlayParams {
    pub(crate) usable: [f32; 4],
    pub(crate) queued: [f32; 4],
    pub(crate) absent: [f32; 4],
    pub(crate) wash: [f32; 4],
    pub(crate) placement: [f32; 4],
    /// The render extent and its reciprocals: written on each change of extent, in the upload pass.
    pub(crate) extent: [f32; 4],
}

/// The extent record for `extent` pixels.
fn extent_record([width, height]: [u32; 2]) -> [f32; 4] {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a render extent is far below 2^24"
    )]
    let [w, h] = [width.max(1) as f32, height.max(1) as f32];
    [w, h, 1.0 / w, 1.0 / h]
}

impl OverlayParams {
    pub(crate) fn new(style: &OverlayStyle, exposure_from_view: bool) -> Self {
        let [usable, queued, absent] = style.tile_wash;
        Self {
            usable: style.tile_usable,
            queued: style.tile_queued,
            absent: style.tile_absent,
            wash: [usable, queued, absent, style.tile_half_px],
            placement: [
                style.depth_pull,
                if exposure_from_view { 1.0 } else { 0.0 },
                0.0,
                0.0,
            ],
            extent: extent_record([1, 1]),
        }
    }
}

/// The navigation overlay's scene contribution. See the crate documentation.
pub struct NavOverlay {
    feed: OverlayFeed,
    style: OverlayStyle,
    gpu: Option<Gpu>,
    /// What this frame's recording reads, from its upload.
    frame: Option<FrameView>,
}

struct FrameView {
    visible: bool,
    layers: OverlayLayers,
}

/// One part's two GPU buffers: the side last drawn and the side being filled.
struct Sides {
    buffers: [wgpu::Buffer; 2],
    capacity: [u64; 2],
    usage: wgpu::BufferUsages,
    /// The tile grid's bind group for each side.
    groups: Option<[wgpu::BindGroup; 2]>,
    front: usize,
    /// The part the front side holds.
    drawn: Part,
    job: Option<Job>,
}

/// A part being copied into the back side.
struct Job {
    part: Part,
    /// Bytes copied in submitted frames.
    committed: u64,
    /// Bytes copied once this frame's recording is submitted.
    tentative: u64,
    /// The part was larger than the device allows: nothing is copied and nothing drawn.
    refused: bool,
}

struct Gpu {
    device: wgpu::Device,
    generation: u64,
    max_buffer: u64,
    max_storage: u64,
    tile_layout: wgpu::BindGroupLayout,
    statics: [wgpu::BindGroup; 2],
    params: wgpu::Buffer,
    /// The extent the params hold once every submitted copy lands, and the one this recording copies.
    extent: [u32; 2],
    extent_tentative: Option<[u32; 2]>,
    grid: thrum_render::runtime::RenderPipeline,
    fill: thrum_render::runtime::RenderPipeline,
    line: thrum_render::runtime::RenderPipeline,
    marker: thrum_render::runtime::RenderPipeline,
    /// The marks' lines, and their dots.
    marks: [thrum_render::runtime::RenderPipeline; 2],
    solid: thrum_render::runtime::RenderPipeline,
    parts: [Sides; PARTS],
}

impl NavOverlay {
    /// An overlay drawn with `style`, showing nothing until its feed is given geometry.
    #[must_use]
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "public constructor keeps owned OverlayStyle value"
    )]
    pub fn new(style: OverlayStyle) -> Self {
        Self {
            feed: OverlayFeed::new(&style),
            style,
            gpu: None,
            frame: None,
        }
    }

    /// The handle the game updates. Clones share one overlay.
    #[must_use]
    pub fn feed(&self) -> OverlayFeed {
        self.feed.clone()
    }

    fn declaration() -> AfterOpaquePass {
        AfterOpaquePass {
            name: PASS.into(),
            kind: AfterOpaqueKind::Render,
            cadence: EffectCadence::Skippable,
            accesses: Vec::new(),
            depth: true,
            write_depth: false,
            refraction: false,
            images: AfterOpaqueImages::None,
        }
    }

    fn grid_declaration() -> AfterOpaquePass {
        AfterOpaquePass {
            name: GRID_PASS.into(),
            ..Self::declaration()
        }
    }

    fn solids_declaration() -> AfterOpaquePass {
        AfterOpaquePass {
            name: SOLIDS_PASS.into(),
            // Solids are opaque scene content with no retained output to fall back on: they draw on
            // every frame (an empty list draws nothing).
            cadence: EffectCadence::EveryFrame,
            depth: false,
            write_depth: true,
            ..Self::declaration()
        }
    }
}

fn tile_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("navigation overlay tiles"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    })
}

impl Sides {
    fn new(
        device: &wgpu::Device,
        usage: wgpu::BufferUsages,
        tile_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let buffers = [0, 1].map(|_| part_buffer(device, usage, MIN_CAPACITY));
        let groups =
            tile_layout.map(|layout| [0, 1].map(|side| tile_group(device, layout, &buffers[side])));
        Self {
            buffers,
            capacity: [MIN_CAPACITY; 2],
            usage,
            groups,
            front: 0,
            // Revision zero: nothing yet. A fresh buffer is zeroed, which is an empty tile grid.
            drawn: Part::default(),
            job: None,
        }
    }

    /// The side that this recording draws and what is in it: the new one from the recording that
    /// copies the last of it, since the copies come before the passes.
    fn shown(&self) -> (usize, &Payload) {
        match &self.job {
            Some(job) if !job.refused && job.tentative == job.length() => {
                (1 - self.front, &job.part.payload)
            }
            _ => (self.front, &self.drawn.payload),
        }
    }

    fn payload(&self) -> &Payload {
        self.shown().1
    }

    fn buffer(&self) -> &wgpu::Buffer {
        &self.buffers[self.shown().0]
    }
}

fn part_buffer(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("navigation overlay part"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn fill_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<FillVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

fn line_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Unorm8x4, 2 => Float32x3, 3 => Uint32
    ];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<LineInstance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRIBUTES,
    }
}

fn solid_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Float32x3];
    wgpu::VertexBufferLayout {
        array_stride: size_of::<SolidVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

/// Opaque solids: depth-tested and written, colour and motion written, reactive left alone.
fn solid_pipeline(
    surface: &SceneSurface<'_>,
    module: &wgpu::ShaderModule,
    statics_layout: &wgpu::BindGroupLayout,
) -> thrum_render::runtime::RenderPipeline {
    let device: &wgpu::Device = surface.device;
    let inputs = NavOverlay::solids_declaration().input_layout(device);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(SOLIDS_PASS),
        bind_group_layouts: &[
            Some(surface.view_layout),
            Some(&inputs),
            Some(statics_layout),
        ],
        immediate_size: 0,
    });
    let [colour, motion, reactive] = surface.color_formats;
    let target = |format, write_mask| {
        Some(wgpu::ColorTargetState {
            format,
            blend: None,
            write_mask,
        })
    };
    surface.device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(SOLIDS_PASS),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("solid_vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(solid_layout())],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: surface.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("solid_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[
                target(colour, wgpu::ColorWrites::COLOR),
                target(motion, wgpu::ColorWrites::ALL),
                target(reactive, wgpu::ColorWrites::empty()),
            ],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Gpu {
    fn new(surface: &SceneSurface<'_>, style: &OverlayStyle) -> Self {
        let device: &wgpu::Device = surface.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let statics_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("navigation overlay style"),
            entries: &[
                binding::uniform(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    size_of::<OverlayParams>() as u64,
                ),
                binding::uniform(1, wgpu::ShaderStages::FRAGMENT, 16),
            ],
        });
        let tile_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("navigation overlay tiles"),
            entries: &[binding::storage(
                0,
                wgpu::ShaderStages::FRAGMENT,
                true,
                // The header and one state, rounded up to the header's eight-byte alignment, as WGSL
                // sizes a runtime-sized array's struct.
                size_of::<TileHeader>() as u64 + 8,
            )],
        });
        let inputs = NavOverlay::declaration().input_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&inputs),
                Some(&statics_layout),
                Some(&tile_layout),
            ],
            immediate_size: 0,
        });
        // The scene's exposure, from the atmosphere where there is one.
        let products = surface.environment_products();
        let params = OverlayParams::new(style, products.is_none());
        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("navigation overlay style"),
            size: size_of::<OverlayParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        surface
            .queue
            .write_buffer(&params_buffer, 0, bytemuck::bytes_of(&params));
        let fallback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("navigation overlay exposure"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let statics = [0, 1].map(|side| {
            let exposure = products
                .as_ref()
                .map_or(&fallback, |products| &products.exposure_buffers()[side]);
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("navigation overlay style"),
                layout: &statics_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: exposure,
                            offset: 0,
                            size: wgpu::BufferSize::new(16),
                        }),
                    },
                ],
            })
        });
        let targets = |blend: bool| -> [Option<wgpu::ColorTargetState>; 3] {
            let colour = surface.color_formats[0];
            surface.color_formats.map(|format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: (blend && format == colour).then_some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::empty(),
                })
            })
        };
        let mut colour_only = targets(true);
        if let Some(target) = colour_only[0].as_mut() {
            target.write_mask = wgpu::ColorWrites::COLOR;
        }
        let pair =
            |vertex: &str, fragment: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
                surface.device.render(&wgpu::RenderPipelineDescriptor {
                    label: Some(PASS),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(&format!("{vertex}_vertex")),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers,
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(&format!("{fragment}_fragment")),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &colour_only,
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let grid = pair("grid", "grid", &[]);
        let fill = pair("fill", "fill", &[Some(fill_layout())]);
        let line = pair("line", "line", &[Some(line_layout())]);
        let marker = pair("marker", "marker", &[Some(line_layout())]);
        let marks = [("line", "mark_line"), ("marker", "mark_dot")]
            .map(|(vertex, fragment)| pair(vertex, fragment, &[Some(line_layout())]));
        let solid = solid_pipeline(surface, &module, &statics_layout);
        let vertex = wgpu::BufferUsages::VERTEX;
        let parts = [
            Sides::new(device, vertex, None),
            Sides::new(device, wgpu::BufferUsages::STORAGE, Some(&tile_layout)),
            Sides::new(device, vertex, None),
            Sides::new(device, vertex, None),
            Sides::new(device, vertex, None),
        ];
        Self {
            device: device.clone(),
            generation: surface.generation,
            max_buffer: surface.limits.max_buffer_size,
            max_storage: surface.limits.max_storage_buffer_binding_size,
            tile_layout,
            statics,
            params: params_buffer,
            extent: [1, 1],
            extent_tentative: None,
            grid,
            fill,
            line,
            marker,
            marks,
            solid,
            parts,
        }
    }

    /// Start a newer part in the back side, growing it where it is too small.
    fn start(&mut self, index: usize, part: Part) {
        let limit = if index == TILES {
            self.max_storage.min(self.max_buffer)
        } else {
            self.max_buffer
        };
        let length = part.payload.bytes.len() as u64;
        let sides = &mut self.parts[index];
        let back = 1 - sides.front;
        let refused = length > limit;
        if !refused && length > sides.capacity[back] {
            let capacity = length.next_power_of_two().clamp(MIN_CAPACITY, limit);
            sides.buffers[back] = part_buffer(&self.device, sides.usage, capacity);
            sides.capacity[back] = capacity;
            if let Some(groups) = sides.groups.as_mut() {
                groups[back] = tile_group(&self.device, &self.tile_layout, &sides.buffers[back]);
            }
        }
        sides.job = Some(Job {
            part,
            committed: 0,
            tentative: 0,
            refused,
        });
    }

    /// Record a copy of the render extent into the params when it differs from what they hold.
    fn copy_extent(&mut self, encoder: &mut wgpu::CommandEncoder, extent: [u32; 2]) {
        if extent == self.extent {
            return;
        }
        let record = extent_record(extent);
        let bytes = bytemuck::bytes_of(&record);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("navigation overlay extent staging"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        let Ok(mut mapped) = staging.slice(..).get_mapped_range_mut() else {
            return;
        };
        mapped.copy_from_slice(bytes);
        drop(mapped);
        staging.unmap();
        encoder.copy_buffer_to_buffer(
            &staging,
            0,
            &self.params,
            std::mem::offset_of!(OverlayParams, extent) as u64,
            bytes.len() as u64,
        );
        self.extent_tentative = Some(extent);
    }

    /// Record this frame's copies, within `budget` bytes, through a staging buffer each, and note
    /// how far each part will be once this recording is submitted.
    fn copy(&mut self, encoder: &mut wgpu::CommandEncoder, budget: u64) {
        let mut budget = budget.max(wgpu::COPY_BUFFER_ALIGNMENT);
        for sides in &mut self.parts {
            let Some(job) = sides.job.as_mut() else {
                continue;
            };
            let chunk =
                (job.length() - job.committed).min(budget) & !(wgpu::COPY_BUFFER_ALIGNMENT - 1);
            job.tentative = job.committed;
            if chunk == 0 {
                continue;
            }
            let bytes = &job.part.payload.bytes;
            let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("navigation overlay staging"),
                size: chunk,
                usage: wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            });
            let (Ok(start), Ok(end)) = (
                usize::try_from(job.committed),
                usize::try_from(job.committed + chunk),
            ) else {
                continue;
            };
            // A staging buffer that cannot be written records no copy; the part waits a frame.
            let Ok(mut mapped) = staging.slice(..).get_mapped_range_mut() else {
                continue;
            };
            mapped.copy_from_slice(&bytes[start..end]);
            drop(mapped);
            staging.unmap();
            job.tentative = job.committed + chunk;
            encoder.copy_buffer_to_buffer(
                &staging,
                0,
                &sides.buffers[1 - sides.front],
                job.committed,
                chunk,
            );
            budget -= chunk;
        }
    }
}

impl Job {
    /// Bytes to copy: none for a refused part.
    fn length(&self) -> u64 {
        if self.refused {
            0
        } else {
            self.part.payload.bytes.len() as u64
        }
    }
}

impl SceneContribution for NavOverlay {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            after_opaque: vec![
                Self::grid_declaration(),
                Self::solids_declaration(),
                Self::declaration(),
            ],
            ..EffectGraph::default()
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        // Every rebuild starts from empty sides and uploads the newest parts again.
        self.gpu = Some(Gpu::new(surface, &self.style));
        self.frame = None;
        Ok(())
    }

    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        // A recording that was never submitted commits nothing: restart from the last commit.
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.extent_tentative = None;
            for sides in &mut gpu.parts {
                if let Some(job) = sides.job.as_mut() {
                    job.tentative = job.committed;
                }
            }
        }
        let Some(gpu) = self
            .gpu
            .as_mut()
            .filter(|gpu| gpu.generation == frame.generation)
        else {
            self.frame = None;
            return;
        };
        gpu.copy_extent(encoder, frame.render_extent);
        let snapshot = self.feed.try_snapshot();
        if let Some(Snapshot {
            visible, layers, ..
        }) = &snapshot
        {
            self.frame = Some(FrameView {
                visible: *visible,
                layers: *layers,
            });
        }
        // The newest part waits for the one in flight, so a part that changes every frame
        // still reaches the screen.
        let parts = snapshot.map(|snapshot| snapshot.parts);
        for index in 0..PARTS {
            let sides = &gpu.parts[index];
            let Some(part) = parts.as_ref().map(|parts| &parts[index]) else {
                break;
            };
            if sides.job.is_none() && part.revision != sides.drawn.revision {
                gpu.start(index, part.clone());
            }
        }
        gpu.copy(encoder, self.style.upload_budget);
    }

    fn after_opaque_runs(&self, index: usize, _frame: &ContributionFrame) -> bool {
        let (Some(gpu), Some(view)) = (self.gpu.as_ref(), self.frame.as_ref()) else {
            return false;
        };
        view.visible
            && match index {
                GRID_INDEX => view.layers.tiles && gpu.parts[TILES].payload().counts[0] > 0,
                SOLIDS_INDEX => view.layers.solids && gpu.parts[SOLIDS].payload().counts[0] > 0,
                _ => true,
            }
    }

    fn draw_after_opaque(
        &self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        let (Some(gpu), Some(view)) = (self.gpu.as_ref(), self.frame.as_ref()) else {
            return;
        };
        if !view.visible {
            return;
        }
        pass.set_bind_group(2, &gpu.statics[frame.exposure_side.min(1)], &[]);
        if index == SOLIDS_INDEX {
            let solids = &gpu.parts[SOLIDS];
            let count = solids.payload().counts[0];
            if view.layers.solids && count > 0 {
                pass.set_pipeline(&gpu.solid);
                pass.set_vertex_buffer(0, solids.buffer().slice(..));
                pass.draw(0..count, 0..1);
            }
            return;
        }
        let tiles = &gpu.parts[TILES];
        let Some(tile_groups) = tiles.groups.as_ref() else {
            return;
        };
        pass.set_bind_group(3, &tile_groups[tiles.shown().0], &[]);
        if index == GRID_INDEX {
            if view.layers.tiles && tiles.payload().counts[0] > 0 {
                pass.set_pipeline(&gpu.grid);
                pass.draw(0..3, 0..1);
            }
            return;
        }
        let mesh = &gpu.parts[MESH];
        let payload = mesh.payload();
        let buffer = mesh.buffer();
        let [fills, outlines, tile_edges, portals] = payload.counts;
        if view.layers.mesh && fills > 0 {
            pass.set_pipeline(&gpu.fill);
            pass.set_vertex_buffer(0, buffer.slice(..payload.instance_offset()));
            pass.draw(0..fills, 0..1);
        }
        let instances = payload.instance_offset();
        if view.layers.mesh && outlines > 0 {
            pass.set_pipeline(&gpu.line);
            pass.set_vertex_buffer(0, buffer.slice(instances..));
            pass.draw(0..6, 0..outlines);
        }
        if view.layers.tiles && tile_edges > 0 {
            pass.set_pipeline(&gpu.line);
            pass.set_vertex_buffer(0, buffer.slice(instances..));
            pass.draw(0..6, outlines..outlines + tile_edges);
        }
        if view.layers.portals && portals > 0 {
            let first = outlines + tile_edges;
            pass.set_pipeline(&gpu.line);
            pass.set_vertex_buffer(0, buffer.slice(instances..));
            pass.draw(0..6, first..first + portals);
        }
        let path = &gpu.parts[PATH];
        let [segments, markers, ..] = path.payload().counts;
        if view.layers.path && segments + markers > 0 {
            pass.set_vertex_buffer(0, path.buffer().slice(..));
            if segments > 0 {
                pass.set_pipeline(&gpu.line);
                pass.draw(0..6, 0..segments);
            }
            if markers > 0 {
                pass.set_pipeline(&gpu.marker);
                pass.draw(0..6, segments..segments + markers);
            }
        }
        let marks = &gpu.parts[MARKS];
        let [lines, dots, ..] = marks.payload().counts;
        if view.layers.marks && lines + dots > 0 {
            pass.set_vertex_buffer(0, marks.buffer().slice(..));
            for (pipeline, range) in gpu.marks.iter().zip([0..lines, lines..lines + dots]) {
                pass.set_pipeline(pipeline);
                pass.draw(0..6, range);
            }
        }
    }

    fn submitted(&mut self, _history_advanced: bool) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let mut uploaded = 0;
        let mut refused = 0;
        for sides in &mut gpu.parts {
            let Some(job) = sides.job.as_mut() else {
                continue;
            };
            uploaded += job.tentative - job.committed;
            job.committed = job.tentative;
            if job.committed == job.length() {
                let job = sides.job.take().expect("a job");
                sides.front = 1 - sides.front;
                sides.drawn = if job.refused {
                    refused += 1;
                    Part {
                        revision: job.part.revision,
                        payload: Arc::default(),
                    }
                } else {
                    job.part
                };
            }
        }
        if let Some(extent) = gpu.extent_tentative.take() {
            gpu.extent = extent;
        }
        let drawn = std::array::from_fn(|index| gpu.parts[index].drawn.revision);
        self.feed.record(|stats| {
            stats.drawn = drawn;
            stats.uploaded_bytes += uploaded;
            stats.refused += refused;
        });
    }
}

#[cfg(test)]
mod tests;
