//! One asynchronous opaque-depth sample on the mirror selector's screen grid.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use glam::{Mat4, Vec3, Vec4};
use thrum_render::{
    binding,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, EffectAccess,
        EffectCadence, EffectGraph, SceneSurface,
    },
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

pub(super) const GRID: [u32; 2] = [32, 18];
const CELLS: usize = (GRID[0] * GRID[1]) as usize;
const BYTES: u64 = size_of::<[f32; CELLS]>() as u64;
const PASS: &str = "water mirror opaque visibility";
const PENDING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;

#[derive(Clone, Copy, PartialEq)]
struct ViewKey {
    projection: [[f32; 4]; 4],
    camera: [f32; 3],
    extent: [u32; 2],
    epoch: u128,
    timeline: u64,
}

impl From<&ContributionFrame> for ViewKey {
    fn from(frame: &ContributionFrame) -> Self {
        Self {
            projection: frame.unjittered_view_proj,
            camera: frame.camera,
            extent: frame.render_extent,
            epoch: frame.time.epoch,
            timeline: frame.time.timeline,
        }
    }
}

#[derive(Clone, Copy)]
struct Source {
    view: ViewKey,
    raster: Mat4,
}

struct Mapping {
    source: Option<Source>,
}

pub(super) struct Sample {
    source: Source,
    depths: [f32; CELLS],
}

impl Sample {
    pub(super) fn raster(&self) -> Mat4 {
        self.source.raster
    }

    pub(super) fn ndc(&self, x: u32, y: u32) -> [f32; 2] {
        let center = |i, cells, extent| {
            let pixel: u32 = ((2 * i + 1) * extent) / (2 * cells);
            2.0 * (pixel as f32 + 0.5) / extent as f32 - 1.0
        };
        let [width, height] = self.source.view.extent;
        [center(x, GRID[0], width), -center(y, GRID[1], height)]
    }

    pub(super) fn hides(&self, x: u32, y: u32, eye: Vec3, ray: Vec3, hit: f64) -> bool {
        let depth = self.depths[(y * GRID[0] + x) as usize];
        if depth <= 0.0 {
            return false; // Reverse-Z clear, with no opaque fragment.
        }
        // Give the water a centimetre of allowance for the nominal receiver
        // height and numerical error at a meeting edge, not a clip-depth bias.
        let ray = ray.as_dvec3();
        let t = (hit - 0.01 / ray.length()).max(1.0);
        let water = (eye.as_dvec3() + t * ray).as_vec3();
        let clip: Vec4 = self.source.raster * water.extend(1.0);
        depth > clip.z / clip.w
    }
}

pub(crate) struct Visibility {
    pipeline: thrum_render::runtime::ComputePipeline,
    group: wgpu::BindGroup,
    extent: wgpu::Buffer,
    storage: wgpu::Buffer,
    readback: wgpu::Buffer,
    mapping: Option<Mapping>,
    map_state: Arc<AtomicU8>,
    sample: Option<Sample>,
    pending: Option<Source>,
    copied: bool,
    cut: bool,
}

impl Visibility {
    pub(crate) fn new(surface: &SceneSurface<'_>) -> Self {
        use wgpu::BufferUsages as Usage;

        let device = surface.device;
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(PASS),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = buffer(BYTES, Usage::STORAGE | Usage::COPY_SRC);
        let readback = buffer(BYTES, Usage::MAP_READ | Usage::COPY_DST);
        let extent = buffer(8, Usage::UNIFORM | Usage::COPY_DST);
        let stages = wgpu::ShaderStages::COMPUTE;
        let output = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS),
            entries: &[
                binding::storage(0, stages, false, BYTES),
                binding::uniform(1, stages, 8),
            ],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(PASS),
            layout: &output,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: storage.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: extent.as_entire_binding(),
                },
            ],
        });
        let inputs = Self::declaration(Vec::new()).input_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS),
            bind_group_layouts: &[Some(surface.view_layout), Some(&inputs), Some(&output)],
            immediate_size: 0,
        });
        let [width, height] = GRID;
        let source = format!("const GRID = vec2<u32>({width}u, {height}u);\n")
            + include_str!("visibility.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(PASS),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some("sample_opaque"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            pipeline,
            group,
            storage,
            extent,
            readback,
            mapping: None,
            map_state: Arc::new(AtomicU8::new(PENDING)),
            sample: None,
            pending: None,
            copied: false,
            cut: false,
        }
    }

    fn declaration(accesses: Vec<EffectAccess>) -> AfterOpaquePass {
        AfterOpaquePass {
            name: PASS.into(),
            kind: AfterOpaqueKind::Compute,
            cadence: EffectCadence::EveryFrame,
            accesses,
            depth: true,
            write_depth: false,
            refraction: false,
            images: AfterOpaqueImages::None,
        }
    }

    pub(crate) fn declare(&self, graph: &mut EffectGraph) {
        let resource = graph.resources.len();
        graph.resources.push((
            ResourceDescriptor::Buffer {
                bytes: BYTES,
                usage: self.storage.usage(),
            },
            ResourceScope::Persistent {
                owner: 0x776d_7669,
                epoch: 0,
                initialized: false,
            },
        ));
        graph
            .after_opaque
            .push(Self::declaration(vec![EffectAccess {
                resource,
                kind: AccessKind::StorageWrite,
                range: 0..BYTES,
                view: None,
                history: None,
            }]));
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.storage.size() + self.extent.size() + self.readback.size()
    }

    pub(super) fn begin(&mut self, frame: &ContributionFrame) -> Option<&Sample> {
        self.pending = None;
        self.copied = false;
        self.cut = frame.history_reset && !frame.time.capture;
        if !frame.time.capture {
            self.reap();
        }
        self.sample
            .as_ref()
            .filter(|sample| !frame.history_reset && sample.source.view == ViewKey::from(frame))
    }

    pub(super) fn arm(&mut self, queue: &wgpu::Queue, frame: &ContributionFrame) {
        if self.mapping.is_none() && !frame.time.capture {
            queue.write_buffer(&self.extent, 0, bytemuck::bytes_of(&frame.render_extent));
            self.pending = Some(Source {
                view: ViewKey::from(frame),
                raster: Mat4::from_cols_array_2d(&frame.view_proj),
            });
        }
    }

    pub(crate) fn active(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, &self.group, &[]);
        pass.dispatch_workgroups(GRID[0] / 8, GRID[1] / 6, 1);
    }

    pub(crate) fn copy(&mut self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_buffer_to_buffer(&self.storage, 0, &self.readback, 0, BYTES);
        self.copied = true;
    }

    pub(crate) fn submitted(&mut self, history_advanced: bool) {
        if !history_advanced {
            return;
        }
        if self.cut {
            self.sample = None;
            if let Some(mapping) = &mut self.mapping {
                mapping.source = None;
            }
        }
        if self.copied {
            self.map_state.store(PENDING, Ordering::Release);
            let complete = Arc::clone(&self.map_state);
            self.mapping = Some(Mapping {
                source: self.pending.take(),
            });
            self.readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    complete.store(
                        if result.is_ok() { READY } else { FAILED },
                        Ordering::Release,
                    );
                });
        }
    }

    fn reap(&mut self) {
        let Some(mapping) = &self.mapping else { return };
        let state = self.map_state.load(Ordering::Acquire);
        if state == PENDING {
            return;
        }
        if state == READY {
            if let Some(source) = mapping.source
                && let Ok(bytes) = self.readback.slice(..).get_mapped_range()
            {
                let mut depths = [0.0; CELLS];
                bytemuck::cast_slice_mut(&mut depths).copy_from_slice(&bytes);
                self.sample = Some(Sample { source, depths });
            }
            self.readback.unmap();
        }
        self.mapping = None;
    }
}
