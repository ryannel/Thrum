//! Portable indexed instancing for rooted plants. Static streams are written once per publication;
//! each recording stages one small wind sample per material batch and per-view active instances.

use std::cell::{Cell, RefCell};

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use thrum_render::{
    binding,
    contribution::{
        ContributionFrame, EffectTime, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
        SecondaryViewFrame, ShadowBounds,
    },
};
use wgpu::util::DeviceExt;

use super::{Pipelines as CookedPipelines, caster_depth, cooked_vertex_source};
use crate::foliage::{
    FoliageDetailBand, FoliageInstance, FoliageViewDraws, plant_phase, projected_height_px,
    wind_displacement_bound,
};
use crate::{MeshPlacement, load::GpuMesh};

mod coverage;
pub(super) mod impostor;

const WIND: &str = include_str!("foliage/wind.wgsl");
const FORWARD: &str = include_str!("foliage/forward.wgsl");
const SHADOW: &str = include_str!("foliage/shadow.wgsl");
const ALPHA_CUTOFF: f64 = 0.5;
const STRIDE: u64 = size_of::<Instance>() as u64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [[f32; 4]; 4],
    phase: f32,
    history_flag: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Sample {
    current: [f32; 4],
    previous: [f32; 4],
}

#[derive(Clone, Copy)]
pub(super) struct History {
    pub(super) clock: EffectTime,
    pub(super) value: [f32; 3],
}

impl History {
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded wind clock does not store unbounded time"
    )]
    pub(super) fn new(clock: EffectTime, wind: [f32; 2]) -> Self {
        // Wave rates in WGSL are rational multiples of 0.01 radians/sec. Only wrap at a
        // common period for all three waves (including 2.8 * 1.65 = 4.62).
        let period = std::f64::consts::TAU * 100.0;
        let ticks = clock.tick.saturating_sub(1) as f64 + f64::from(clock.alpha);
        let seconds = (ticks * clock.tick_duration.as_secs_f64()).rem_euclid(period);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "wrap bounds the encoded seconds"
        )]
        let seconds = seconds as f32;
        Self {
            clock,
            value: [wind[0], wind[1], seconds],
        }
    }

    pub(super) fn same_timeline(self, other: Self) -> bool {
        self.clock.epoch == other.clock.epoch && self.clock.timeline == other.clock.timeline
    }
}

pub(super) struct Pipelines {
    coverage: Option<coverage::Probe>,
    pub(super) sun_draws: Cell<usize>,
    forward: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    secondary: Vec<[wgpu::RenderPipeline; 2]>,
    shadow: Option<[wgpu::RenderPipeline; 2]>,
    secondary_shadow: Vec<Option<[wgpu::RenderPipeline; 2]>>,
    forward_group: wgpu::BindGroupLayout,
    shadow_group: wgpu::BindGroupLayout,
}

pub(super) struct Batch {
    coverage: Option<wgpu::BindGroup>,
    forward: wgpu::BindGroup,
    shadow: wgpu::BindGroup,
    instances: wgpu::Buffer,
    secondary_instances: Vec<wgpu::Buffer>,
    vertices: [wgpu::Buffer; 2],
    indices: wgpu::Buffer,
    index_count: u32,
    total_instances: u32,
    main_active_count: Cell<u32>,
    /// Instances `0..caster_active_count` of `instances` cast Sun shadows: the camera-visible
    /// prefix `0..main_active_count` followed by size-admitted plants outside the camera
    /// frustum, whose cells each cascade then tests against its own caster volume.
    caster_active_count: Cell<u32>,
    /// Wind-expanded box of each staged caster, parallel to `0..caster_active_count`, so a
    /// fitted Sun cascade draws only the instance runs that reach its volume.
    caster_boxes: RefCell<Vec<Caster>>,
    /// A shadow-casting impostor batch over the same plants stands in for this geometry in
    /// the Sun layers too coarse for it (see [`geometry_casts`]).
    coarse_by_impostor: Cell<bool>,
    secondary_active_counts: Vec<Cell<u32>>,
    plants: Vec<FoliageInstance>,
    plant_boxes: Vec<Option<ShadowBounds>>,
    rest_bounds: Option<ShadowBounds>,
    active_bounds: Cell<Option<ShadowBounds>>,
    detail: Option<FoliageDetailBand>,
    sample: wgpu::Buffer,
    casts_shadows: bool,
    cutout: bool,
    wind: [f32; 2],
    visible: Cell<bool>,
    pending: Cell<Option<History>>,
    retained: Cell<Option<History>>,
    main_retained_active: RefCell<Vec<bool>>,
    main_pending_active: RefCell<Vec<bool>>,
    secondary_retained_active: RefCell<Vec<Vec<bool>>>,
    secondary_pending_active: RefCell<Vec<Vec<bool>>>,
}

pub(super) fn lease_indices(config: &crate::CookedConfig) -> Vec<Option<usize>> {
    config
        .meshes
        .iter()
        .map(|mesh| {
            let foliage = mesh.foliage.as_ref()?;
            config.leased.iter().position(|lease| {
                lease.name == foliage.wind_mask && lease.dimension == wgpu::TextureDimension::D2
            })
        })
        .collect()
}

pub(super) fn impostor_lease_indices(config: &crate::CookedConfig) -> Vec<(usize, usize)> {
    config
        .crown_impostors
        .iter()
        .map(|batch| {
            let colour = config
                .leased
                .iter()
                .position(|lease| {
                    lease.name == batch.colour_atlas
                        && lease.dimension == wgpu::TextureDimension::D2
                })
                .expect("validated crown impostor colour atlas lease");
            let data = config
                .leased
                .iter()
                .position(|lease| {
                    lease.name == batch.data_atlas && lease.dimension == wgpu::TextureDimension::D2
                })
                .expect("validated crown impostor data atlas lease");
            (colour, data)
        })
        .collect()
}

fn mask_entry(slot: u32) -> wgpu::BindGroupLayoutEntry {
    binding::texture(
        slot,
        wgpu::ShaderStages::VERTEX,
        wgpu::TextureSampleType::Float { filterable: false },
        wgpu::TextureViewDimension::D2,
    )
}

fn sample_entry(slot: u32) -> wgpu::BindGroupLayoutEntry {
    binding::uniform(
        slot,
        wgpu::ShaderStages::VERTEX_FRAGMENT,
        size_of::<Sample>() as u64,
    )
}

fn material_layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = Vec::from(binding::scene_material_entries());
    entries.extend([sample_entry(6), mask_entry(7)]);
    entries
}

const POSITION: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2];
const INSTANCE: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x4,
    7 => Float32,
    8 => Float32
];
fn vertices() -> [Option<wgpu::VertexBufferLayout<'static>>; 3] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &POSITION,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: STRIDE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE,
        }),
    ]
}

impl Pipelines {
    pub(super) fn new(
        surface: &SceneSurface<'_>,
        target: &super::Target,
        observe_coverage: bool,
    ) -> Self {
        let device = surface.device;
        let forward_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foliage wind"),
            entries: &material_layout_entries(),
        });
        let shadow_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foliage Sun caster wind and cutout"),
            entries: &[
                sample_entry(0),
                mask_entry(1),
                binding::texture(
                    2,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::sampler(
                    3,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::SamplerBindingType::Filtering,
                ),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage forward"),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(surface.light_layout),
                Some(&forward_group),
            ],
            immediate_size: 0,
        });
        let cooked = cooked_vertex_source(surface.shader_source);
        let source = format!("{}\n{cooked}\n{WIND}\n{FORWARD}", surface.shader_source);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage forward"),
            source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
        });
        let forward_pipeline = |label, alpha_cutoff| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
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
                depth_stencil: Some(target.main.depth()),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    // Foliage never carries a detail normal, so it keeps the scene's own forward entry even when
                    // another placement turned on the cooked detail entries for the mesh target.
                    entry_point: Some(surface.fragment_entry),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[
                            ("scene_two_sided_material", 1.0),
                            ("scene_alpha_cutoff", alpha_cutoff),
                        ],
                        ..Default::default()
                    },
                    targets: &target.main.color_formats,
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let secondary = surface
            .secondary_surfaces
            .iter()
            .zip(&target.secondary)
            .map(|(view, sec_target)| {
                let sec_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("foliage secondary"),
                    bind_group_layouts: &[
                        Some(view.view_layout),
                        Some(view.light_layout),
                        Some(&forward_group),
                    ],
                    immediate_size: 0,
                });
                let sec_cooked = cooked_vertex_source(view.shader_source);
                let sec_source = format!("{}\n{sec_cooked}\n{WIND}\n{FORWARD}", view.shader_source);
                let sec_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("foliage secondary"),
                    source: wgpu::ShaderSource::Wgsl(sec_source.into()),
                });
                [0.0, ALPHA_CUTOFF].map(|alpha_cutoff| {
                    device.render(&wgpu::RenderPipelineDescriptor {
                        label: Some(if alpha_cutoff > 0.0 {
                            "foliage secondary cutouts"
                        } else {
                            "foliage secondary geometry"
                        }),
                        layout: Some(&sec_layout),
                        vertex: wgpu::VertexState {
                            module: &sec_module,
                            entry_point: Some("plant_vertex"),
                            compilation_options: wgpu::PipelineCompilationOptions::default(),
                            buffers: &vertices(),
                        },
                        primitive: wgpu::PrimitiveState {
                            cull_mode: None,
                            ..Default::default()
                        },
                        depth_stencil: Some(sec_target.depth()),
                        multisample: wgpu::MultisampleState::default(),
                        fragment: Some(wgpu::FragmentState {
                            module: &sec_module,
                            entry_point: Some(view.fragment_entry),
                            compilation_options: wgpu::PipelineCompilationOptions {
                                constants: &[
                                    ("scene_two_sided_material", 1.0),
                                    ("scene_alpha_cutoff", alpha_cutoff),
                                ],
                                ..Default::default()
                            },
                            targets: &sec_target.color_formats,
                        }),
                        multiview_mask: None,
                        cache: None,
                    })
                })
            })
            .collect();

        let secondary_shadow = surface
            .secondary_surfaces
            .iter()
            .map(|view| {
                view.shadow
                    .map(|shadow| Self::caster(device, shadow, &shadow_group))
            })
            .collect();

        Self {
            coverage: observe_coverage
                .then(|| coverage::Probe::new(surface, &source))
                .flatten(),
            sun_draws: Cell::new(0),
            forward: forward_pipeline("foliage geometry", 0.0),
            cutout: forward_pipeline("foliage cutouts", ALPHA_CUTOFF),
            secondary,
            shadow: surface
                .shadow
                .map(|shadow| Self::caster(device, shadow, &shadow_group)),
            secondary_shadow,
            forward_group: forward_group.into_raw(),
            shadow_group: shadow_group.into_raw(),
        }
    }

    fn caster(
        device: &thrum_render::runtime::DeviceSite,
        surface: SceneShadowSurface<'_>,
        group: &wgpu::BindGroupLayout,
    ) -> [wgpu::RenderPipeline; 2] {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage Sun casters"),
            bind_group_layouts: &[Some(surface.view_layout), None, Some(group)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage Sun casters"),
            source: wgpu::ShaderSource::Wgsl(format!("{WIND}\n{SHADOW}").into()),
        });
        [false, true].map(|cutout| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(if cutout {
                    "foliage cutout Sun casters"
                } else {
                    "foliage opaque Sun casters"
                }),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("plant_shadow"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &vertices(),
                },
                primitive: super::caster_primitive(),
                depth_stencil: Some(caster_depth(&surface)),
                multisample: wgpu::MultisampleState::default(),
                fragment: cutout.then_some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("plant_shadow_cutout"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[("plant_alpha_cutoff", ALPHA_CUTOFF)],
                        ..Default::default()
                    },
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    pub(super) fn bind(
        &self,
        cooked: &CookedPipelines,
        placement: &MeshPlacement,
        mesh: &GpuMesh,
        material: &[wgpu::BindGroupEntry<'_>; 6],
        textures: [&wgpu::TextureView; 2],
    ) -> Batch {
        let foliage = placement.foliage.as_ref().expect("foliage placement");
        let device = &cooked.device;
        let buffer = cooked.buffer(
            "foliage wind sample",
            size_of::<Sample>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let [mask, base] = textures;
        let entries = [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(mask),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(base),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&cooked.sampler),
            },
        ];
        let mut forward_entries = Vec::from(material.clone());
        forward_entries.extend([
            wgpu::BindGroupEntry {
                binding: 6,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(mask),
            },
        ]);
        let forward = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage wind"),
            layout: &self.forward_group,
            entries: &forward_entries,
        });
        let shadow = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage wind and cutout Sun caster"),
            layout: &self.shadow_group,
            entries: &entries,
        });
        let mut rest_bounds: Option<ShadowBounds> = None;
        let mut plant_boxes = Vec::with_capacity(foliage.instances.len());
        let instances: Vec<_> = foliage
            .instances
            .iter()
            .map(|plant| {
                let model = plant.placement().transform;
                let plant_bounds = mesh.caster_box.and_then(|(min, max)| {
                    super::world_caster_bounds(Mat4::from_cols_array_2d(&model), min, max)
                });
                if let Some(b) = plant_bounds {
                    rest_bounds = Some(rest_bounds.map_or(b, |current| current.union(b)));
                }
                plant_boxes.push(plant_bounds);
                Instance {
                    model,
                    phase: plant_phase(plant.id),
                    history_flag: 1.0,
                }
            })
            .collect();
        let pad = wind_displacement_bound(foliage.wind);
        let initial_bounds = rest_bounds.and_then(|b| b.expanded([pad, 0.0, pad]));
        let total = u32::try_from(instances.len()).expect("validated vegetation instance count");
        let sec_len = self.secondary.len();
        let secondary_instances = (0..sec_len)
            .map(|_| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("secondary foliage placements"),
                    contents: bytemuck::cast_slice(&instances),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                })
            })
            .collect();
        Batch {
            coverage: self
                .coverage
                .as_ref()
                .map(|probe| probe.bind(device, forward_entries)),
            forward,
            shadow,
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("stable rooted foliage placements"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }),
            secondary_instances,
            vertices: [mesh.positions.clone(), mesh.attributes.clone()],
            indices: mesh.indices.clone(),
            index_count: mesh.index_count,
            total_instances: total,
            main_active_count: Cell::new(total),
            caster_active_count: Cell::new(total),
            caster_boxes: RefCell::new(Vec::new()),
            coarse_by_impostor: Cell::new(false),
            secondary_active_counts: (0..sec_len).map(|_| Cell::new(0)).collect(),
            plants: foliage.instances.clone(),
            plant_boxes,
            rest_bounds,
            active_bounds: Cell::new(initial_bounds),
            detail: placement.foliage_detail,
            sample: buffer,
            casts_shadows: placement.casts_shadows,
            cutout: foliage.cutout,
            wind: foliage.wind,
            visible: Cell::new(false),
            pending: Cell::new(None),
            retained: Cell::new(None),
            main_retained_active: RefCell::new(vec![false; foliage.instances.len()]),
            main_pending_active: RefCell::new(vec![false; foliage.instances.len()]),
            secondary_retained_active: RefCell::new(vec![
                vec![false; foliage.instances.len()];
                sec_len
            ]),
            secondary_pending_active: RefCell::new(vec![
                vec![false; foliage.instances.len()];
                sec_len
            ]),
        }
    }

    pub(super) fn draw(&self, batch: &Batch, pass: &mut wgpu::RenderPass<'_>) {
        let count = batch.main_active_count.get();
        if !batch.visible.get() || count == 0 {
            return;
        }
        pass.set_pipeline(if batch.cutout {
            &self.cutout
        } else {
            &self.forward
        });
        pass.set_bind_group(2, &batch.forward, &[]);
        batch.draw_main(pass, count);
    }

    pub(super) fn draw_secondary(
        &self,
        batch: &Batch,
        pass: &mut wgpu::RenderPass<'_>,
        index: usize,
    ) {
        let Some(pipelines) = self.secondary.get(index) else {
            return;
        };
        let count = batch
            .secondary_active_counts
            .get(index)
            .map_or(0, Cell::get);
        if count == 0 {
            return;
        }
        pass.set_pipeline(&pipelines[usize::from(batch.cutout)]);
        pass.set_bind_group(2, &batch.forward, &[]);
        batch.draw_secondary(pass, index, count);
    }

    pub(super) fn stage_coverage(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        extent: [u32; 2],
        any_visible: bool,
    ) {
        self.sun_draws.set(0);
        if let Some(probe) = &self.coverage {
            probe.stage(encoder, extent, any_visible);
        }
    }

    pub(super) fn coverage_observation(&self) -> Option<crate::FoliageCoverage> {
        self.coverage.as_ref().and_then(coverage::Probe::submitted)
    }

    pub(super) fn draw_coverage(&self, batch: &Batch, pass: &mut wgpu::RenderPass<'_>) {
        let count = batch.main_active_count.get();
        if let Some(probe) = self.coverage.as_ref().filter(|probe| probe.raster.get())
            && let Some(group) = batch
                .coverage
                .as_ref()
                .filter(|_| batch.visible() && count > 0)
        {
            pass.set_pipeline(&probe.pipeline);
            pass.set_bind_group(2, group, &[]);
            batch.draw_main(pass, count);
        }
    }

    /// Draw the batch's Sun casters into one cascade. With a fitted cascade volume, a detail
    /// batch draws only the contiguous instance runs whose wind-expanded boxes reach it, so a
    /// near tree is not re-drawn into every far cascade its cell happens to overlap.
    pub(super) fn shadow(
        &self,
        batch: &Batch,
        pass: &mut wgpu::RenderPass<'_>,
        cascade: Option<SecondaryShadowCascade>,
    ) -> bool {
        let Some(pipelines) = self.shadow.as_ref().filter(|_| batch.casts_shadows) else {
            return false;
        };
        let count = if batch.detail.is_some() {
            batch.caster_active_count.get()
        } else {
            batch.total_instances
        };
        if count == 0 {
            return false;
        }
        let runs = match cascade.filter(|_| batch.detail.is_some()) {
            Some(cascade) => caster_runs(&batch.caster_boxes.borrow(), count, |caster| {
                caster.reaches(cascade)
                    && (!batch.coarse_by_impostor.get() || geometry_casts(caster.crown_m, cascade))
            }),
            None => std::iter::once(0..count).collect(),
        };
        if runs.is_empty() {
            return false;
        }
        pass.set_pipeline(&pipelines[usize::from(batch.cutout)]);
        pass.set_bind_group(2, &batch.shadow, &[]);
        batch.bind_main(pass);
        for run in runs {
            pass.draw_indexed(0..batch.index_count, 0, run);
        }
        self.sun_draws.set(self.sun_draws.get() + 1);
        true
    }

    pub(super) fn secondary_shadow(
        &self,
        batch: &Batch,
        pass: &mut wgpu::RenderPass<'_>,
        index: usize,
        cascade: SecondaryShadowCascade,
    ) -> bool {
        if !batch.casts_shadows || !batch.in_caster_view(Some(cascade)) {
            return false;
        }
        let Some(pipelines) = self.secondary_shadow.get(index).and_then(Option::as_ref) else {
            return false;
        };
        let count = if batch.detail.is_some() {
            batch
                .secondary_active_counts
                .get(index)
                .map_or(0, Cell::get)
        } else {
            batch.total_instances
        };
        if count == 0 {
            return false;
        }
        pass.set_pipeline(&pipelines[usize::from(batch.cutout)]);
        pass.set_bind_group(2, &batch.shadow, &[]);
        batch.draw_secondary(pass, index, count);
        self.sun_draws.set(self.sun_draws.get() + 1);
        true
    }
}

/// Smallest crown, as a fraction of a fitted Sun layer's width, that still casts with full
/// geometry: 256 texels of the 2048-texel synthetic cascade, the size of one octahedral view
/// tile in the delivered crown atlas. Below it the paired impostor resolves the crown at its
/// native tile detail and casts instead. The Sun layers nest around the camera, so a near
/// crown falls inside every layer; this caster detail level stops the coarse layers
/// re-drawing its 44k-triangle cutout where the impostor already resolves it.
pub(super) const GEOMETRY_CASTER_MIN_FRACTION: f32 = 256.0 / 2048.0;

/// Whether a crown of `crown_m` metres casts with geometry into `cascade`.
pub(super) fn geometry_casts(crown_m: f32, cascade: SecondaryShadowCascade) -> bool {
    crown_m >= cascade.lateral_width_m() * GEOMETRY_CASTER_MIN_FRACTION
}

/// One staged Sun caster: its wind-expanded box and crown height in metres.
#[derive(Clone, Copy)]
pub(super) struct Caster {
    pub(super) bounds: Option<ShadowBounds>,
    pub(super) crown_m: f32,
}

impl Caster {
    /// Conservative volume test; a caster without a box is kept.
    pub(super) fn reaches(self, cascade: SecondaryShadowCascade) -> bool {
        self.bounds.is_none_or(|bounds| cascade.overlaps(bounds))
    }
}

/// Contiguous instance ranges of `0..count` whose staged casters pass `keep`. Casters out of
/// step with the staged count fall back to the whole range.
fn caster_runs<T: Copy>(
    casters: &[T],
    count: u32,
    keep: impl Fn(T) -> bool,
) -> Vec<std::ops::Range<u32>> {
    if casters.len() != count as usize {
        return std::iter::once(0..count).collect();
    }
    let mut runs: Vec<std::ops::Range<u32>> = Vec::new();
    for (i, caster) in (0u32..).zip(casters) {
        if !keep(*caster) {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.end == i => run.end = i + 1,
            _ => runs.push(i..i + 1),
        }
    }
    runs
}

impl Batch {
    pub(super) fn in_caster_view(&self, view: Option<SecondaryShadowCascade>) -> bool {
        view.zip(self.active_bounds.get())
            .is_none_or(|(view, bounds)| view.overlaps(bounds))
    }

    pub(super) fn caster_bounds(&self) -> Option<ShadowBounds> {
        self.active_bounds.get().filter(|_| self.casts_shadows)
    }

    pub(super) fn stage(
        &self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        live_wind: Option<[f32; 2]>,
        bypass_culling: bool,
    ) {
        let wind = live_wind.unwrap_or(self.wind);
        let pad = wind_displacement_bound(wind);
        let expanded_bounds = self
            .rest_bounds
            .and_then(|bounds| bounds.expanded([pad, 0.0, pad]));
        self.active_bounds.set(expanded_bounds);

        let cell_visible = bypass_culling
            || expanded_bounds.is_none_or(|bounds| bounds.overlaps_clip(frame.view_proj));

        let current = History::new(frame.time, wind);
        let previous = self
            .retained
            .get()
            .filter(|past| cell_visible && !frame.history_reset && current.same_timeline(*past));
        let encode = |[x, z, time]: [f32; 3], flag: bool| [x, z, time, f32::from(u8::from(flag))];
        queue.write_buffer(
            &self.sample,
            0,
            bytemuck::bytes_of(&Sample {
                current: encode(current.value, self.cutout),
                previous: previous.map_or([0.0; 4], |past| encode(past.value, true)),
            }),
        );

        let (active_count, caster_count) = if let Some(band) = self.detail {
            let viewport_h = frame.render_extent[1].max(1) as f32;
            let retained = self.main_retained_active.borrow();
            let mut pending = self.main_pending_active.borrow_mut();
            pending.fill(false);
            // Camera-visible instances first, then Sun-only casters. Representation follows
            // projected size alone, so an off-screen tree casts with the detail it would draw.
            let mut staging = Vec::with_capacity(self.plants.len());
            let mut casters = Vec::new();
            let mut boxes = self.caster_boxes.borrow_mut();
            boxes.clear();
            let mut caster_boxes = Vec::new();
            for (i, plant) in self.plants.iter().enumerate() {
                let plant_box = self.plant_boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]));
                let in_view = cell_visible
                    && (bypass_culling
                        || plant_box.is_none_or(|b| b.overlaps_clip(frame.view_proj)));
                if !in_view && !self.casts_shadows {
                    continue;
                }
                let pivot = [
                    plant.root[0],
                    plant.root[1] + band.crown_pivot_y_m * plant.scale,
                    plant.root[2],
                ];
                let proj_px = projected_height_px(
                    frame.view_proj,
                    viewport_h,
                    pivot,
                    band.crown_height_m,
                    plant.scale,
                );
                if !band.admits(proj_px, retained[i]) {
                    continue;
                }
                let crown_m = band.crown_height_m * plant.scale;
                let instance = Instance {
                    model: plant.placement().transform,
                    phase: plant_phase(plant.id),
                    history_flag: if in_view && retained[i] && previous.is_some() {
                        1.0
                    } else {
                        0.0
                    },
                };
                if in_view {
                    pending[i] = true;
                    staging.push(instance);
                    boxes.push(Caster {
                        bounds: plant_box,
                        crown_m,
                    });
                } else {
                    casters.push(instance);
                    caster_boxes.push(Caster {
                        bounds: plant_box,
                        crown_m,
                    });
                }
            }
            let visible = u32::try_from(staging.len()).unwrap_or(0);
            staging.extend(casters);
            boxes.extend(caster_boxes);
            if !staging.is_empty() {
                queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&staging));
            }
            (visible, u32::try_from(staging.len()).unwrap_or(0))
        } else if cell_visible {
            (self.total_instances, self.total_instances)
        } else {
            (0, self.total_instances)
        };

        self.caster_active_count.set(caster_count);
        self.main_active_count.set(active_count);
        self.visible.set(cell_visible && active_count > 0);
        self.pending
            .set((cell_visible && active_count > 0).then_some(current));
    }

    pub(super) fn stage_secondary(
        &self,
        queue: &wgpu::Queue,
        views: &[SecondaryViewFrame],
        live_wind: Option<[f32; 2]>,
        bypass_culling: bool,
    ) {
        let wind = live_wind.unwrap_or(self.wind);
        let pad = wind_displacement_bound(wind);
        let expanded_bounds = self
            .rest_bounds
            .and_then(|bounds| bounds.expanded([pad, 0.0, pad]));

        for count in &self.secondary_active_counts {
            count.set(0);
        }

        let retained_all = self.secondary_retained_active.borrow();
        let mut pending_all = self.secondary_pending_active.borrow_mut();

        for view in views {
            let slot = view.index;
            if slot >= self.secondary_instances.len() {
                continue;
            }
            let vp = view.record.view_proj;
            let cell_visible =
                bypass_culling || expanded_bounds.is_none_or(|bounds| bounds.overlaps_clip(vp));
            pending_all[slot].fill(false);
            if !cell_visible {
                continue;
            }
            if let Some(band) = self.detail {
                let viewport_h = view.record.extent[1].max(1.0);
                let mut staging = Vec::with_capacity(self.plants.len());
                for (i, plant) in self.plants.iter().enumerate() {
                    let p_box = self.plant_boxes[i].and_then(|b| b.expanded([pad, 0.0, pad]));
                    if !bypass_culling && p_box.is_some_and(|b| !b.overlaps_clip(vp)) {
                        continue;
                    }
                    let pivot = [
                        plant.root[0],
                        plant.root[1] + band.crown_pivot_y_m * plant.scale,
                        plant.root[2],
                    ];
                    let proj_px = projected_height_px(
                        vp,
                        viewport_h,
                        pivot,
                        band.crown_height_m,
                        plant.scale,
                    );
                    if !band.admits(proj_px, retained_all[slot][i]) {
                        continue;
                    }
                    pending_all[slot][i] = true;
                    staging.push(Instance {
                        model: plant.placement().transform,
                        phase: plant_phase(plant.id),
                        history_flag: 0.0,
                    });
                }
                if !staging.is_empty() {
                    queue.write_buffer(
                        &self.secondary_instances[slot],
                        0,
                        bytemuck::cast_slice(&staging),
                    );
                }
                self.secondary_active_counts[slot].set(u32::try_from(staging.len()).unwrap_or(0));
            } else {
                self.secondary_active_counts[slot].set(self.total_instances);
            }
        }
    }

    pub(super) fn submitted(&self) {
        self.retained.set(self.pending.take());
        let mut retained = self.main_retained_active.borrow_mut();
        let pending = self.main_pending_active.borrow();
        retained.copy_from_slice(&pending);

        let mut sec_retained = self.secondary_retained_active.borrow_mut();
        let sec_pending = self.secondary_pending_active.borrow();
        for (dst, src) in sec_retained.iter_mut().zip(sec_pending.iter()) {
            dst.copy_from_slice(src);
        }
    }

    pub(super) fn count(&self, draws: &mut crate::FoliageDraws) {
        let count = self.main_active_count.get();
        if self.visible() && count > 0 {
            draws.cells_visible += 1;
            draws.forward += 1;
            draws.cutout += usize::from(self.cutout);
            draws.instances += u64::from(count);
            draws.triangles += u64::from(self.index_count / 3) * u64::from(count);
        }
        for (slot, sec_count) in self.secondary_active_counts.iter().enumerate() {
            let n = u64::from(sec_count.get());
            if n == 0 {
                continue;
            }
            let entry =
                if let Some(existing) = draws.secondary_views.iter_mut().find(|v| v.slot == slot) {
                    existing
                } else {
                    draws.secondary_views.push(FoliageViewDraws {
                        slot,
                        ..Default::default()
                    });
                    draws.secondary_views.last_mut().expect("pushed entry")
                };
            entry.cells += 1;
            entry.instances += n;
            entry.geometry_draws += 1;
        }
    }

    pub(super) fn visible(&self) -> bool {
        self.visible.get()
    }

    fn bind_main(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices[0].slice(..));
        pass.set_vertex_buffer(1, self.vertices[1].slice(..));
        pass.set_vertex_buffer(2, self.instances.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }

    fn draw_main(&self, pass: &mut wgpu::RenderPass<'_>, count: u32) {
        self.bind_main(pass);
        pass.draw_indexed(0..self.index_count, 0, 0..count);
    }

    fn draw_secondary(&self, pass: &mut wgpu::RenderPass<'_>, index: usize, count: u32) {
        pass.set_vertex_buffer(0, self.vertices[0].slice(..));
        pass.set_vertex_buffer(1, self.vertices[1].slice(..));
        pass.set_vertex_buffer(2, self.secondary_instances[index].slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Clip volume spanning world x in [0, 20].
    const SLAB: [[f32; 4]; 4] = [
        [0.1, 0.0, 0.0, 0.0],
        [0.0; 4],
        [0.0; 4],
        [-1.0, 0.0, 0.5, 1.0],
    ];

    #[test]
    fn caster_runs_keep_only_instances_reaching_the_cascade() {
        let at = |x: f32| ShadowBounds::new([x, 0.0, 0.0], [x + 1.0, 1.0, 1.0]);
        let near = |b: Option<ShadowBounds>| b.is_none_or(|b| b.overlaps_clip(SLAB));
        let boxes = [at(0.0), at(10.0), at(11.0), None, at(30.0), at(12.0)];
        assert_eq!(caster_runs(&boxes, 6, near), vec![0..4, 5..6]);
        assert_eq!(
            caster_runs(&boxes, 6, |b: Option<ShadowBounds>| b.is_none()),
            vec![3..4]
        );
        // Stale boxes never drop casters.
        assert_eq!(
            caster_runs(&boxes[..2], 6, |_: Option<ShadowBounds>| false),
            std::iter::once(0..6).collect::<Vec<_>>()
        );
    }

    fn clock(tick: u64, alpha: f32, timeline: u64) -> EffectTime {
        EffectTime {
            epoch: 1,
            timeline,
            tick,
            tick_duration: Duration::from_millis(10),
            alpha,
            display_phase: alpha,
            capture: false,
        }
    }

    #[test]
    fn wind_samples_the_committed_interval_and_rejects_a_different_timeline() {
        let start = History::new(clock(11, 0.0, 3), [4., 1.]);
        let middle = History::new(clock(11, 0.5, 3), [4., 1.]);
        let end = History::new(clock(11, 1.0, 3), [4., 1.]);
        assert!((middle.value[2] - 0.105).abs() < 1e-6);
        assert!(start.value[2] < middle.value[2] && middle.value[2] < end.value[2]);
        assert!(start.same_timeline(end));
        assert!(!end.same_timeline(History::new(clock(11, 1., 4), [4., 1.])));
    }

    #[test]
    fn independently_seeded_roots_retain_distinct_phases() {
        let ids = [12, 39, 4087, u64::MAX];
        let phases = ids.map(plant_phase);
        for (index, id) in ids.into_iter().enumerate() {
            assert_eq!(phases[index].to_bits(), plant_phase(id).to_bits());
            assert!((0.0..std::f32::consts::TAU).contains(&phases[index]));
            assert!(
                phases[..index]
                    .iter()
                    .all(|other| other.to_bits() != phases[index].to_bits())
            );
        }
    }
}
