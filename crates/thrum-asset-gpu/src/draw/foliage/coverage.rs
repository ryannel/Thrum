//! Single-submit raster witness, followed by a non-blocking readback on a later submission.

use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

use thrum_render::{binding, contribution::SceneSurface};

use super::{ALPHA_CUTOFF, material_layout_entries, vertices};
use crate::{IDLE, MAPPED, MAPPING};

const MAX_WIDTH: u32 = 1920;
const MAX_HEIGHT: u32 = 1080;
const BYTES: u64 = size_of::<[u32; 2]>() as u64 * MAX_WIDTH as u64 * MAX_HEIGHT as u64;

pub(super) struct Probe {
    layout: wgpu::BindGroupLayout,
    pub(super) pipeline: thrum_render::runtime::RenderPipeline,
    pixels: wgpu::Buffer,
    readback: wgpu::Buffer,
    state: Arc<AtomicU8>,
    submitted_extent: Cell<Option<[u32; 2]>>,
    pending: Cell<Option<[u32; 2]>>,
    copied: Cell<bool>,
    pub(super) raster: Cell<bool>,
    result: Cell<Option<crate::FoliageCoverage>>,
}

impl Probe {
    pub(super) fn new(surface: &SceneSurface<'_>, source: &str) -> Option<Self> {
        if BYTES > surface.limits.max_storage_buffer_binding_size
            || BYTES > surface.limits.max_buffer_size
        {
            return None;
        }
        let device = surface.device;
        let mut layout_entries = material_layout_entries();
        layout_entries.push(binding::storage(11, wgpu::ShaderStages::FRAGMENT, false, 8));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foliage raster coverage"),
            entries: &layout_entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage raster coverage"),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(surface.light_layout),
                Some(&layout),
            ],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage raster coverage"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{source}\n{}", include_str!("coverage.wgsl")).into(),
            ),
        });
        let targets = surface.color_formats.map(|format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            })
        });
        let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("foliage raster coverage, no depth rejection"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("plant_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &vertices(),
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("plant_coverage"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("plant_alpha_cutoff", ALPHA_CUTOFF)],
                    ..Default::default()
                },
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            layout: layout.into_raw(),
            pipeline,
            pixels: buffer(
                "foliage raster counters",
                wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
            ),
            readback: buffer(
                "foliage raster readback",
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            ),
            state: Arc::new(AtomicU8::new(IDLE)),
            submitted_extent: Cell::new(None),
            pending: Cell::new(None),
            copied: Cell::new(false),
            raster: Cell::new(false),
            result: Cell::new(None),
        })
    }

    pub(super) fn bind<'a>(
        &'a self,
        device: &wgpu::Device,
        mut entries: Vec<wgpu::BindGroupEntry<'a>>,
    ) -> wgpu::BindGroup {
        entries.push(wgpu::BindGroupEntry {
            binding: 11,
            resource: self.pixels.as_entire_binding(),
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage raster coverage"),
            layout: &self.layout,
            entries: &entries,
        })
    }

    pub(super) fn stage(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        extent: [u32; 2],
        any_visible: bool,
    ) {
        self.raster.set(false);
        self.pending.set(None);
        self.copied.set(false);
        if self.result.get().is_some() {
            return;
        }
        match self.state.load(Ordering::Acquire) {
            MAPPED => {
                if let Some(extent) = self.submitted_extent.get() {
                    let result = self
                        .readback
                        .get_mapped_range(..)
                        .ok()
                        .map(|bytes| read(&bytes, extent));
                    self.result.set(result);
                }
                self.readback.unmap();
                self.state.store(IDLE, Ordering::Release);
            }
            IDLE => {
                if self.submitted_extent.get().is_some() {
                    encoder.copy_buffer_to_buffer(&self.pixels, 0, &self.readback, 0, BYTES);
                    self.copied.set(true);
                } else if any_visible && extent[0] <= MAX_WIDTH && extent[1] <= MAX_HEIGHT {
                    encoder.clear_buffer(&self.pixels, 0, None);
                    self.pending.set(Some(extent));
                    self.raster.set(true);
                }
            }
            _ => {}
        }
    }

    pub(super) fn submitted(&self) -> Option<crate::FoliageCoverage> {
        if let Some(extent) = self.pending.take() {
            self.submitted_extent.set(Some(extent));
        }
        if self.copied.take() {
            self.state.store(MAPPING, Ordering::Release);
            let state = Arc::clone(&self.state);
            self.readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |status| {
                    state.store(
                        if status.is_ok() { MAPPED } else { IDLE },
                        Ordering::Release,
                    );
                });
        }
        self.result.get()
    }
}

fn read(bytes: &[u8], extent: [u32; 2]) -> crate::FoliageCoverage {
    let rows = bytes
        .as_chunks::<{ MAX_WIDTH as usize * 8 }>()
        .0
        .iter()
        .take(extent[1] as usize);
    let mut result = crate::FoliageCoverage {
        extent,
        ..Default::default()
    };
    for row in rows {
        for &[a, b, c, d, e, f, g, h] in row.as_chunks::<8>().0.iter().take(extent[0] as usize) {
            let candidates = u32::from_le_bytes([a, b, c, d]);
            let covered = u32::from_le_bytes([e, f, g, h]);
            result.candidate_fragments += u64::from(candidates);
            result.covered_fragments += u64::from(covered);
            result.covered_pixels += u64::from(covered != 0);
        }
    }
    result
}
