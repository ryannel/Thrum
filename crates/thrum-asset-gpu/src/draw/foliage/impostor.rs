//! GPU pipelines and per-cell instanced batches for octahedral relightable crown impostors.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use thrum_render::{
    binding,
    contribution::{
        ContributionFrame, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
        SecondaryViewFrame, ShadowBounds,
    },
};

use super::History;
use crate::draw::{Pipelines as CookedPipelines, caster_depth};
use crate::foliage::{
    Cover, CrownImpostorBatch, CrownViewTable, FoliageInstance, FoliageViewDraws, MAX_CROWN_VIEWS,
    PlantTier, TierIndex, plant_phase, select_octahedral_triangle, wind_displacement_bound,
};

const IMPOSTOR_WGSL: &str = include_str!("impostor.wgsl");
const IMPOSTOR_SECONDARY_WGSL: &str = include_str!("impostor_secondary.wgsl");
const IMPOSTOR_SHADOW_WGSL: &str = include_str!("impostor_shadow.wgsl");
const ALPHA_CUTOFF: f32 = 0.5;
/// The billboard's half-width as a multiple of the crown's half extent (`impostor*.wgsl`).
const BILLBOARD_RADIUS: f32 = 1.35;

/// A tier's coverage interval as two unorm16 halves of one word: `lo` low, `hi` high, as WGSL's
/// `unpack2x16unorm` reads it.
fn pack_cover(cover: Cover) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the unorm16 range before rounding"
    )]
    let unorm = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u32;
    unorm(cover.lo) | (unorm(cover.hi) << 16)
}

/// World box enclosing an impostor's billboard in every view and light direction at rest: the
/// yaw-rotated, scaled pivot with the camera-facing quad's corner reach `√2 × 1.35 × half
/// extent` in every axis, down to the root.
pub(in crate::draw) fn impostor_rest_box(
    plant: &FoliageInstance,
    pivot: [f32; 3],
    half_extent: f32,
) -> Option<ShadowBounds> {
    let model = Mat4::from_cols_array_2d(&plant.placement().transform);
    let c = model.transform_point3(Vec3::from_array(pivot));
    let r = std::f32::consts::SQRT_2 * BILLBOARD_RADIUS * half_extent * plant.scale;
    ShadowBounds::new(
        [c.x - r, (c.y - r).min(plant.root[1]), c.z - r],
        [c.x + r, c.y + r, c.z + r],
    )
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ImpostorViewEntryGpu {
    direction_extent_x: [f32; 4],
    right_extent_y: [f32; 4],
    up_depth_near: [f32; 4],
    tile_xywh: [f32; 4],
    depth_far_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ImpostorTableGpu {
    pivot_half_extent: [f32; 4],
    colour_roughness: [f32; 4],
    current_wind: [f32; 4],
    previous_wind: [f32; 4],
    views: [ImpostorViewEntryGpu; MAX_CROWN_VIEWS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ImpostorInstanceGpu {
    model0: [f32; 4],
    model1: [f32; 4],
    model2: [f32; 4],
    model3: [f32; 4],
    phase_flags: [f32; 4],
    view_indices: [u32; 4],
    view_weights: [f32; 4],
}

const INSTANCE_STRIDE: u64 = size_of::<ImpostorInstanceGpu>() as u64;
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Float32x4,
    2 => Float32x4,
    3 => Float32x4,
    4 => Float32x4,
    5 => Uint32x4,
    6 => Float32x4,
];

fn instance_layout() -> [Option<wgpu::VertexBufferLayout<'static>>; 1] {
    [Some(wgpu::VertexBufferLayout {
        array_stride: INSTANCE_STRIDE,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &INSTANCE_ATTRS,
    })]
}

fn forward_layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = Vec::from(binding::scene_material_entries());
    entries.extend([
        binding::uniform(
            6,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            size_of::<ImpostorTableGpu>() as u64,
        ),
        binding::texture(
            7,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2,
        ),
        binding::texture(
            8,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2,
        ),
    ]);
    entries
}

pub(in crate::draw) struct ImpostorPipelines {
    pub(in crate::draw) sun_draws: Cell<usize>,
    forward: wgpu::RenderPipeline,
    secondary: Vec<wgpu::RenderPipeline>,
    /// Whole and dissolving Sun caster pipelines.
    shadow: Option<[wgpu::RenderPipeline; 2]>,
    secondary_shadow: Vec<Option<[wgpu::RenderPipeline; 2]>>,
    forward_group: wgpu::BindGroupLayout,
    shadow_group: wgpu::BindGroupLayout,
}

impl ImpostorPipelines {
    pub(in crate::draw) fn new(
        surface: &SceneSurface<'_>,
        target: &crate::material::Target,
    ) -> Self {
        let device = surface.device;
        let forward_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("crown impostor"),
            entries: &forward_layout_entries(),
        });
        let shadow_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("crown impostor Sun caster"),
            entries: &[
                binding::uniform(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    size_of::<ImpostorTableGpu>() as u64,
                ),
                binding::texture(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D2,
                ),
            ],
        });

        let main_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("crown impostor forward"),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(surface.light_layout),
                Some(&forward_group),
            ],
            immediate_size: 0,
        });
        let main_source = format!("{}\n{IMPOSTOR_WGSL}", surface.shader_source);
        let main_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("crown impostor forward"),
            source: wgpu::ShaderSource::Wgsl(main_source.into()),
        });
        let main_entry = match surface.fragment_entry {
            "shadowed_fragment" => "impostor_shadowed_fragment",
            _ => "impostor_fragment",
        };
        let forward = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("crown impostor forward"),
            layout: Some(&main_layout),
            vertex: wgpu::VertexState {
                module: &main_module,
                entry_point: Some("impostor_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &instance_layout(),
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(target.main.depth()),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &main_module,
                entry_point: Some(main_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &target.main.color_formats,
            }),
            multiview_mask: None,
            cache: None,
        });

        let secondary = surface
            .secondary_surfaces
            .iter()
            .zip(&target.secondary)
            .map(|(view, sec_target)| {
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("crown impostor secondary"),
                    bind_group_layouts: &[
                        Some(view.view_layout),
                        Some(view.light_layout),
                        Some(&forward_group),
                    ],
                    immediate_size: 0,
                });
                let source = format!(
                    "{}\n{IMPOSTOR_WGSL}\n{IMPOSTOR_SECONDARY_WGSL}",
                    view.shader_source
                );
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("crown impostor secondary"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
                let entry = match view.fragment_entry {
                    "secondary_shadowed_fragment" => "impostor_secondary_shadowed_fragment",
                    _ => "impostor_secondary_fragment",
                };
                device.render(&wgpu::RenderPipelineDescriptor {
                    label: Some("crown impostor secondary"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("impostor_vertex"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &instance_layout(),
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(sec_target.depth()),
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(entry),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &sec_target.color_formats,
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();

        let shadow = surface
            .shadow
            .map(|shadow| Self::caster_pipeline(device, shadow, &shadow_group));
        let secondary_shadow = surface
            .secondary_surfaces
            .iter()
            .map(|view| {
                view.shadow
                    .map(|shadow| Self::caster_pipeline(device, shadow, &shadow_group))
            })
            .collect();

        Self {
            sun_draws: Cell::new(0),
            forward,
            secondary,
            shadow,
            secondary_shadow,
            forward_group: forward_group.into_raw(),
            shadow_group: shadow_group.into_raw(),
        }
    }

    fn caster_pipeline(
        device: &thrum_render::runtime::DeviceSite,
        surface: SceneShadowSurface<'_>,
        group: &wgpu::BindGroupLayout,
    ) -> [wgpu::RenderPipeline; 2] {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("crown impostor Sun caster"),
            bind_group_layouts: &[Some(surface.view_layout), None, Some(group)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("crown impostor Sun caster"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{}\n{IMPOSTOR_SHADOW_WGSL}", super::DISSOLVE).into(),
            ),
        });
        [false, true].map(|dissolve| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(if dissolve {
                    "crown impostor dissolving Sun caster"
                } else {
                    "crown impostor Sun caster"
                }),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("impostor_shadow"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &instance_layout(),
                },
                primitive: crate::draw::caster_primitive(),
                depth_stencil: Some(caster_depth(&surface)),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("impostor_shadow_cutout"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[("impostor_dissolve", f64::from(u8::from(dissolve)))],
                        ..Default::default()
                    },
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    pub(in crate::draw) fn bind(
        &self,
        cooked: &CookedPipelines,
        batch: &CrownImpostorBatch,
        colour_view: &wgpu::TextureView,
        data_view: &wgpu::TextureView,
        material: &[wgpu::BindGroupEntry<'_>; 6],
    ) -> BoundImpostorBatch {
        let device = &cooked.device;
        let table_buffer = cooked.buffer(
            "crown impostor table",
            size_of::<ImpostorTableGpu>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let mut forward_entries = Vec::from(material.clone());
        forward_entries.extend([
            wgpu::BindGroupEntry {
                binding: 6,
                resource: table_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(colour_view),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::TextureView(data_view),
            },
        ]);
        let forward = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("crown impostor"),
            layout: &self.forward_group,
            entries: &forward_entries,
        });
        let shadow = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("crown impostor Sun caster"),
            layout: &self.shadow_group,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: table_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(colour_view),
                },
            ],
        });

        let capacity = batch.instances.len().max(1) as u64;
        let make_instance_buf = |label| {
            cooked.buffer(
                label,
                capacity * INSTANCE_STRIDE,
                wgpu::BufferUsages::VERTEX,
            )
        };
        let secondary_buffers = (0..self.secondary.len())
            .map(|_| make_instance_buf("crown impostor secondary instances"))
            .collect();

        let half_extent = batch.view_table.max_half_extent_m();
        let mut rest_bounds: Option<ShadowBounds> = None;
        let mut plant_boxes = Vec::with_capacity(batch.instances.len());
        for plant in &batch.instances {
            let b = impostor_rest_box(plant, batch.view_table.pivot_m, half_extent)
                .expect("finite impostor bounds");
            rest_bounds = Some(rest_bounds.map_or(b, |cur| cur.union(b)));
            plant_boxes.push(b);
        }

        let count = batch.instances.len();
        let sec_len = self.secondary.len();

        BoundImpostorBatch {
            forward,
            shadow,
            table_buffer,
            main_instances: make_instance_buf("crown impostor main instances"),
            shadow_instances: make_instance_buf("crown impostor shadow instances"),
            secondary_instances: secondary_buffers,
            view_table: Arc::clone(&batch.view_table),
            plants: batch.instances.clone(),
            tiers: Vec::new(),
            geometry_casts_plant: Vec::new(),
            plant_boxes,
            rest_bounds,
            max_proj_px: batch.max_proj_px,
            hysteresis_px: batch.hysteresis_px,
            transition_band_px: batch.transition_band_px,
            colour_factor: batch.colour_factor,
            roughness: batch.roughness,
            fallback_wind: batch.wind,
            casts_shadows: batch.casts_shadows,
            main_count: Cell::new(0),
            main_transition: Cell::new(0),
            main_whole_drops: Cell::new(0),
            sun_double_casts: Cell::new(0),
            shadow_count: Cell::new(0),
            shadow_boxes: RefCell::new(Vec::new()),
            coarse_for_geometry: Cell::new(false),
            secondary_counts: (0..sec_len).map(|_| Cell::new(0)).collect(),
            secondary_transitions: (0..sec_len).map(|_| Cell::new(0)).collect(),
            pending_history: Cell::new(None),
            retained_history: Cell::new(None),
            main_retained_active: RefCell::new(super::PlantHistory::new(count)),
            main_pending_active: RefCell::new(super::PlantHistory::new(count)),
            secondary_retained_active: RefCell::new(vec![vec![false; count]; sec_len]),
            secondary_pending_active: RefCell::new(vec![vec![false; count]; sec_len]),
            active_bounds: Cell::new(rest_bounds),
        }
    }

    pub(in crate::draw) fn draw(
        &self,
        batch: &BoundImpostorBatch,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        let count = batch.main_count.get();
        if count == 0 {
            return;
        }
        pass.set_pipeline(&self.forward);
        pass.set_bind_group(2, &batch.forward, &[]);
        pass.set_vertex_buffer(0, batch.main_instances.slice(..));
        pass.draw(0..6, 0..count);
    }

    pub(in crate::draw) fn draw_secondary(
        &self,
        batch: &BoundImpostorBatch,
        pass: &mut wgpu::RenderPass<'_>,
        index: usize,
    ) {
        let Some(pipeline) = self.secondary.get(index) else {
            return;
        };
        let count = batch.secondary_counts.get(index).map_or(0, Cell::get);
        if count == 0 {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(2, &batch.forward, &[]);
        pass.set_vertex_buffer(0, batch.secondary_instances[index].slice(..));
        pass.draw(0..6, 0..count);
    }

    pub(in crate::draw) fn draw_shadow(
        &self,
        batch: &BoundImpostorBatch,
        pass: &mut wgpu::RenderPass<'_>,
        secondary: Option<usize>,
        cascade: Option<SecondaryShadowCascade>,
    ) -> bool {
        if !batch.casts_shadows {
            return false;
        }
        let count = batch.shadow_count.get();
        if count == 0 {
            return false;
        }
        if let Some(cascade) = cascade
            && let Some(bounds) = batch.active_bounds.get()
            && !cascade.overlaps(bounds)
        {
            return false;
        }
        // A geometry-band crown casts here only in a main Sun layer too coarse for its geometry.
        // Where its geometry also casts into this layer, the impostor dissolves with it.
        let main = cascade.filter(|_| secondary.is_none());
        let casters = batch.shadow_boxes.borrow();
        let runs = [false, true].map(|dissolving| {
            super::caster_runs(&casters, count, |caster: ImpostorCaster| {
                let drawn = main.map_or(!caster.coarse, |cascade| {
                    caster.caster.reaches(&cascade)
                        && (!caster.coarse
                            || !super::geometry_casts(caster.caster.crown_m, &cascade))
                });
                let geometry_here = caster.partner
                    && !caster.coarse
                    && main.is_none_or(|cascade| {
                        !batch.coarse_for_geometry.get()
                            || super::geometry_casts(caster.caster.crown_m, &cascade)
                    });
                drawn && geometry_here == dissolving
            })
        });
        if runs.iter().all(Vec::is_empty) {
            return false;
        }
        if let Some(cascade) = main {
            // Audit the opaque runs against the geometry tier's own rule (`sun_pass_runs`): a
            // geometry-band or crossover plant whose geometry reaches this layer and is not
            // handed to the impostor here casts there too.
            let doubles = runs[0]
                .iter()
                .flat_map(Clone::clone)
                .map(|i| casters[i as usize])
                .filter(|c| {
                    (c.coarse || c.partner)
                        && c.caster.reaches(&cascade)
                        && (!batch.coarse_for_geometry.get()
                            || super::geometry_casts(c.caster.crown_m, &cascade))
                })
                .count();
            batch
                .sun_double_casts
                .set(batch.sun_double_casts.get() + doubles as u64);
        }
        let pipelines = match secondary {
            None => self.shadow.as_ref(),
            Some(index) => self.secondary_shadow.get(index).and_then(Option::as_ref),
        };
        let Some(pipelines) = pipelines else {
            return false;
        };
        pass.set_bind_group(2, &batch.shadow, &[]);
        pass.set_vertex_buffer(0, batch.shadow_instances.slice(..));
        for (pipeline, runs) in pipelines.iter().zip(runs) {
            if runs.is_empty() {
                continue;
            }
            pass.set_pipeline(pipeline);
            for run in runs {
                pass.draw(0..6, run);
            }
        }
        self.sun_draws.set(self.sun_draws.get() + 1);
        true
    }
}

/// One staged impostor Sun caster.
#[derive(Clone, Copy)]
pub(in crate::draw) struct ImpostorCaster {
    caster: super::Caster,
    /// Stands in for a geometry-band crown in the coarse Sun layers only.
    coarse: bool,
    /// A shadow-casting geometry tier of the plant dissolves with this impostor.
    partner: bool,
}

/// What an impostor batch does with one plant in one main-view frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::draw) struct ImpostorRole {
    /// The impostor tier admitted the plant: its retained hysteresis, in view or not.
    pub(in crate::draw) admitted: bool,
    /// Staged as a Sun caster.
    pub(in crate::draw) casts: bool,
    /// Cast only in the coarse Sun layers, standing in for a paired geometry crown above the band.
    pub(in crate::draw) coarse: bool,
}

/// Decide one plant's impostor role from its tier cover (`None` when its projected size is
/// invalid, which neither draws nor casts).
pub(in crate::draw) fn impostor_role(
    cover: Option<Cover>,
    casts_shadows: bool,
    coarse_for_geometry: bool,
) -> Option<ImpostorRole> {
    let admitted = cover?.admitted;
    let coarse = !admitted && casts_shadows && coarse_for_geometry;
    Some(ImpostorRole {
        admitted,
        casts: casts_shadows && (admitted || coarse),
        coarse,
    })
}

/// Pair each shadow-casting geometry detail batch with a shadow-casting impostor batch over
/// the same plants, so the impostor can cast for it in the coarse Sun layers. Unpaired
/// geometry keeps casting into every layer it reaches.
pub(in crate::draw) fn pair_coarse_casters(
    geometry: &[super::Batch],
    impostors: &[BoundImpostorBatch],
) {
    let same = |a: &[FoliageInstance], b: &[FoliageInstance]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id)
    };
    for batch in geometry
        .iter()
        .filter(|batch| batch.casts_shadows && batch.detail.is_some())
    {
        if let Some(partner) = impostors
            .iter()
            .find(|imp| imp.casts_shadows && same(&imp.plants, &batch.plants))
        {
            batch.coarse_by_impostor.set(true);
            partner.coarse_for_geometry.set(true);
        }
    }
}

pub(in crate::draw) struct BoundImpostorBatch {
    forward: wgpu::BindGroup,
    shadow: wgpu::BindGroup,
    table_buffer: wgpu::Buffer,
    main_instances: wgpu::Buffer,
    shadow_instances: wgpu::Buffer,
    secondary_instances: Vec<wgpu::Buffer>,
    view_table: Arc<CrownViewTable>,
    plants: Vec<FoliageInstance>,
    /// Each plant's tier in the publication's [`TierIndex`].
    tiers: Vec<PlantTier>,
    /// A shadow-casting geometry tier of this plant dissolves with it in the Sun layers.
    geometry_casts_plant: Vec<bool>,
    plant_boxes: Vec<ShadowBounds>,
    rest_bounds: Option<ShadowBounds>,
    max_proj_px: f32,
    hysteresis_px: f32,
    transition_band_px: (f32, f32),
    colour_factor: [f32; 4],
    roughness: f32,
    fallback_wind: [f32; 2],
    casts_shadows: bool,
    main_count: Cell<u32>,
    main_transition: Cell<u64>,
    /// Plants still in view that stopped drawing this frame while at least half drawn.
    main_whole_drops: Cell<u32>,
    /// Sun casters this frame's main Sun layers drew undissolved where the geometry tier's own
    /// layer rule also casts the plant: a double cast, zero by construction (WP20 audit).
    sun_double_casts: Cell<u64>,
    shadow_count: Cell<u32>,
    /// Each staged Sun caster, parallel to `shadow_instances`.
    shadow_boxes: RefCell<Vec<ImpostorCaster>>,
    /// Geometry batches over these same plants hand their coarse Sun layers to this batch.
    coarse_for_geometry: Cell<bool>,
    secondary_counts: Vec<Cell<u32>>,
    secondary_transitions: Vec<Cell<u64>>,
    pending_history: Cell<Option<History>>,
    retained_history: Cell<Option<History>>,
    main_retained_active: RefCell<super::PlantHistory>,
    main_pending_active: RefCell<super::PlantHistory>,
    secondary_retained_active: RefCell<Vec<Vec<bool>>>,
    secondary_pending_active: RefCell<Vec<Vec<bool>>>,
    active_bounds: Cell<Option<ShadowBounds>>,
}

impl BoundImpostorBatch {
    /// Plants and tier source, for the publication's tier index.
    pub(in crate::draw) fn tier_input(&self) -> (&[FoliageInstance], crate::foliage::TierSource) {
        (
            &self.plants,
            crate::foliage::TierSource::Impostor {
                max_proj_px: self.max_proj_px,
                hysteresis_px: self.hysteresis_px,
                transition_band_px: self.transition_band_px,
                crown_height_m: self.view_table.crown_height_m(),
                crown_pivot_y_m: self.view_table.pivot_m[1],
            },
        )
    }

    /// Place each plant in the publication's tier index, and mark the plants whose
    /// shadow-casting geometry tiers dissolve with this impostor in the Sun layers.
    pub(in crate::draw) fn set_tiers(
        &mut self,
        tiers: Vec<PlantTier>,
        index: &TierIndex,
        geometry_casters: &std::collections::HashSet<u64>,
    ) {
        self.geometry_casts_plant = self
            .plants
            .iter()
            .zip(&tiers)
            .map(|(plant, &tier)| index.shared(tier) && geometry_casters.contains(&plant.id))
            .collect();
        self.tiers = tiers;
    }

    pub(in crate::draw) fn caster_bounds(&self) -> Option<ShadowBounds> {
        self.active_bounds.get().filter(|_| self.casts_shadows)
    }

    fn instance(
        &self,
        plant: &FoliageInstance,
        toward: [f32; 3],
        history_valid: bool,
        cover: Cover,
    ) -> ImpostorInstanceGpu {
        let (tri, weights) =
            select_octahedral_triangle(&self.view_table, toward, plant.yaw_degrees);
        let model = Mat4::from_cols_array_2d(&plant.placement().transform);
        ImpostorInstanceGpu {
            model0: model.x_axis.to_array(),
            model1: model.y_axis.to_array(),
            model2: model.z_axis.to_array(),
            model3: model.w_axis.to_array(),
            phase_flags: [
                plant_phase(plant.id),
                f32::from(u8::from(history_valid)),
                ALPHA_CUTOFF,
                plant.scale,
            ],
            view_indices: [tri[0], tri[1], tri[2], pack_cover(cover)],
            view_weights: [weights[0], weights[1], weights[2], 0.0],
        }
    }

    fn world_pivot(&self, plant: &FoliageInstance) -> Vec3 {
        Vec3::new(
            plant.root[0],
            plant.root[1] + self.view_table.pivot_m[1] * plant.scale,
            plant.root[2],
        )
    }

    pub(in crate::draw) fn gpu_instance_buffer_bytes(&self) -> u64 {
        self.main_instances.size()
            + self.shadow_instances.size()
            + self
                .secondary_instances
                .iter()
                .map(wgpu::Buffer::size)
                .sum::<u64>()
    }

    pub(in crate::draw) fn stage(
        &self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        tiers: super::TierFrame<'_>,
        live_wind: Option<[f32; 2]>,
        bypass_culling: bool,
        stats: &mut crate::FoliageStagingStats,
    ) {
        let wind = live_wind.unwrap_or(self.fallback_wind);
        let pad = wind_displacement_bound(wind);
        let expanded_cell = self.rest_bounds.and_then(|b| b.expanded([pad, 0.0, pad]));
        self.active_bounds.set(expanded_cell);

        let current = History::new(frame.time, wind);
        let previous = self
            .retained_history
            .get()
            .filter(|past| !frame.history_reset && current.same_timeline(*past));

        let table_gpu = build_table_gpu(
            &self.view_table,
            self.colour_factor,
            self.roughness,
            current,
            previous,
        );
        queue.write_buffer(&self.table_buffer, 0, bytemuck::bytes_of(&table_gpu));

        let cull = super::select::main_cull(frame);
        let cell_visible =
            bypass_culling || expanded_cell.is_none_or(|bounds| bounds.overlaps_clip(cull));
        let eye = Vec3::from_array(frame.camera);

        let count = self.plants.len() as u64;
        let retained = self.main_retained_active.borrow();
        let mut pending = self.main_pending_active.borrow_mut();
        pending.clear();
        stats.history_entry_visits += count;
        stats.plants_tested += count;
        stats.groups_visited += 1;
        stats.distinct_entries_visited += count;
        stats.main_entry_visits += count;
        stats.plants_tested += count;

        let mut staging = Vec::with_capacity(if cell_visible { self.plants.len() } else { 0 });
        let mut transition_count = 0_u64;
        let mut whole_drops = 0_u32;
        // Sun casters follow projected size alone, so a crown outside the camera frustum still
        // casts; each cascade then tests the cell against its own caster volume. A crown above
        // the impostor band casts as an impostor in the coarse layers only.
        let mut casters = Vec::new();
        let mut shadow_staging = Vec::new();
        let toward_sun = frame
            .environment
            .map_or([0.0, 1.0, 0.0], |env| env.surface_sun.toward_sun);
        let receivers = frame.sun_casters.as_ref();

        for (i, plant) in self.plants.iter().enumerate() {
            let cover = tiers.cover(self.tiers[i], retained.admitted[i]);
            let sized = tiers
                .proj
                .get(self.tiers[i].slot as usize)
                .is_some_and(|px| !px.is_nan());
            let Some(role) = impostor_role(
                sized.then_some(cover),
                self.casts_shadows,
                self.coarse_for_geometry.get(),
            ) else {
                continue;
            };
            pending.admitted[i] = role.admitted;
            let p_box = self.plant_boxes[i]
                .expanded([pad, 0.0, pad])
                .unwrap_or(self.plant_boxes[i]);
            if role.casts {
                stats.sun_entry_visits += 1;
                casters.push(ImpostorCaster {
                    caster: super::Caster::new(Some(p_box), tiers.index.crown_m(self.tiers[i]))
                        .with_receivers(receivers),
                    coarse: role.coarse,
                    partner: self.geometry_casts_plant.get(i).copied().unwrap_or(false),
                });
                shadow_staging.push(self.instance(plant, toward_sun, false, cover));
                stats.placements_derived += 1;
            }
            let in_view = cell_visible && (bypass_culling || p_box.overlaps_clip(cull));
            if !(role.admitted && in_view) {
                whole_drops += u32::from(!role.admitted && in_view && retained.was_whole(i));
                continue;
            }
            pending.draw(i, cover);
            if cover.lo > 0.0 {
                transition_count += 1;
            }
            let to_eye = (eye - self.world_pivot(plant)).normalize_or_zero();
            // C07 correspondence is valid only when this plant was already rendered as an
            // impostor in the retained submitted image for this view.
            staging.push(self.instance(
                plant,
                to_eye.to_array(),
                retained.drawn[i] && previous.is_some(),
                cover,
            ));
            stats.placements_derived += 1;
        }
        let scratch = (staging.capacity() + shadow_staging.capacity())
            * size_of::<ImpostorInstanceGpu>()
            + casters.capacity() * size_of::<ImpostorCaster>();
        stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch as u64);

        if !staging.is_empty() {
            let bytes = bytemuck::cast_slice(&staging);
            queue.write_buffer(&self.main_instances, 0, bytes);
            stats.instance_buffer_writes += 1;
            stats.instance_bytes_written += bytes.len() as u64;
        }
        self.main_count
            .set(u32::try_from(staging.len()).unwrap_or(0));
        self.main_transition.set(transition_count);
        self.main_whole_drops.set(whole_drops);
        self.sun_double_casts.set(0);
        self.pending_history.set(Some(current));

        if !shadow_staging.is_empty() {
            let bytes = bytemuck::cast_slice(&shadow_staging);
            queue.write_buffer(&self.shadow_instances, 0, bytes);
            stats.instance_buffer_writes += 1;
            stats.instance_bytes_written += bytes.len() as u64;
        }
        self.shadow_count
            .set(u32::try_from(shadow_staging.len()).unwrap_or(0));
        *self.shadow_boxes.borrow_mut() = casters;
    }

    pub(in crate::draw) fn stage_secondary(
        &self,
        queue: &wgpu::Queue,
        views: &[SecondaryViewFrame],
        tiers: &[super::TierFrame<'_>],
        live_wind: Option<[f32; 2]>,
        bypass_culling: bool,
        stats: &mut crate::FoliageStagingStats,
    ) {
        let wind = live_wind.unwrap_or(self.fallback_wind);
        let pad = wind_displacement_bound(wind);
        let expanded_cell = self.rest_bounds.and_then(|b| b.expanded([pad, 0.0, pad]));

        for count in &self.secondary_counts {
            count.set(0);
        }
        for tr in &self.secondary_transitions {
            tr.set(0);
        }

        let retained_all = self.secondary_retained_active.borrow();
        let mut pending_all = self.secondary_pending_active.borrow_mut();

        for view in views {
            let slot = view.index;
            if slot >= self.secondary_instances.len() {
                continue;
            }
            let Some(&view_tiers) = tiers.get(slot) else {
                continue;
            };
            let cull = super::select::secondary_cull(&view.record);
            let cell_visible =
                bypass_culling || expanded_cell.is_none_or(|b| b.overlaps_clip(cull));
            let count = self.plants.len() as u64;
            pending_all[slot].fill(false);
            stats.history_entry_visits += count;
            stats.plants_tested += count;
            stats.groups_visited += 1;
            stats.secondary_entry_visits += count;
            stats.plants_tested += count;
            let eye = Vec3::new(
                view.record.camera[0],
                view.record.camera[1],
                view.record.camera[2],
            );
            let mut staging = Vec::with_capacity(self.plants.len());
            let mut transition_count = 0_u64;

            for (i, plant) in self.plants.iter().enumerate() {
                let cover = view_tiers.cover(self.tiers[i], retained_all[slot][i]);
                if !cover.admitted {
                    continue;
                }
                pending_all[slot][i] = true;
                let p_box = self.plant_boxes[i]
                    .expanded([pad, 0.0, pad])
                    .unwrap_or(self.plant_boxes[i]);
                if !(cell_visible && (bypass_culling || p_box.overlaps_clip(cull))) {
                    continue;
                }
                if cover.lo > 0.0 {
                    transition_count += 1;
                }
                let to_eye = (eye - self.world_pivot(plant)).normalize_or_zero();
                staging.push(self.instance(plant, to_eye.to_array(), false, cover));
                stats.placements_derived += 1;
            }
            let scratch = staging.capacity() * size_of::<ImpostorInstanceGpu>();
            stats.peak_scratch_bytes = stats.peak_scratch_bytes.max(scratch as u64);

            if !staging.is_empty() {
                let bytes = bytemuck::cast_slice(&staging);
                queue.write_buffer(&self.secondary_instances[slot], 0, bytes);
                stats.instance_buffer_writes += 1;
                stats.instance_bytes_written += bytes.len() as u64;
            }
            self.secondary_counts[slot].set(u32::try_from(staging.len()).unwrap_or(0));
            self.secondary_transitions[slot].set(transition_count);
        }
    }

    pub(in crate::draw) fn submitted(&self, stats: &mut crate::FoliageStagingStats) {
        if let Some(history) = self.pending_history.take() {
            self.retained_history.set(Some(history));
        }
        self.main_retained_active
            .borrow_mut()
            .commit(&self.main_pending_active.borrow());
        let main_len = self.plants.len() as u64;
        stats.history_entry_visits += main_len;
        stats.plants_tested += main_len;

        let mut sec_retained = self.secondary_retained_active.borrow_mut();
        let sec_pending = self.secondary_pending_active.borrow();
        for (dst, src) in sec_retained.iter_mut().zip(sec_pending.iter()) {
            dst.copy_from_slice(src);
            let n = dst.len() as u64;
            stats.history_entry_visits += n;
            stats.plants_tested += n;
        }
    }

    pub(in crate::draw) fn count(&self, draws: &mut crate::FoliageDraws, source: usize) {
        draws.sun_casters += u64::from(self.shadow_count.get());
        let count = u64::from(self.main_count.get());
        draws.whole_drops += u64::from(self.main_whole_drops.get());
        draws.batches.push(crate::FoliageBatchDraws {
            source,
            impostor: true,
            main: count,
            sun_casters: u64::from(self.shadow_count.get()),
            secondary: self
                .secondary_counts
                .iter()
                .map(|n| u64::from(n.get()))
                .sum(),
            terminal_fading: 0,
            whole_drops: u64::from(self.main_whole_drops.get()),
            sun_double_casts: self.sun_double_casts.get(),
        });
        draws.sun_double_casts += self.sun_double_casts.get();
        if count > 0 {
            draws.cells_visible += 1;
            draws.impostor_draws += 1;
            draws.impostor_instances += count;
            draws.transition_overlap += self.main_transition.get();
        }
        for (slot, sec_count) in self.secondary_counts.iter().enumerate() {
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
            entry.impostor_draws += 1;
            entry.transition_overlap += self.secondary_transitions[slot].get();
        }
    }
}

fn build_table_gpu(
    table: &CrownViewTable,
    colour_factor: [f32; 4],
    roughness: f32,
    current: History,
    previous: Option<History>,
) -> ImpostorTableGpu {
    let mut views = [ImpostorViewEntryGpu::zeroed(); MAX_CROWN_VIEWS];
    for (dst, src) in views.iter_mut().zip(table.views.iter()) {
        *dst = ImpostorViewEntryGpu {
            direction_extent_x: [
                src.direction[0],
                src.direction[1],
                src.direction[2],
                src.extent_m[0],
            ],
            right_extent_y: [src.right[0], src.right[1], src.right[2], src.extent_m[1]],
            up_depth_near: [src.up[0], src.up[1], src.up[2], src.depth_m[0]],
            tile_xywh: [
                src.tile[0] as f32,
                src.tile[1] as f32,
                src.tile[2] as f32,
                src.tile[3] as f32,
            ],
            depth_far_pad: [src.depth_m[1], 0.0, 0.0, 0.0],
        };
    }
    let encode = |[x, z, time]: [f32; 3], w: f32| [x, z, time, w];
    ImpostorTableGpu {
        pivot_half_extent: [
            table.pivot_m[0],
            table.pivot_m[1],
            table.pivot_m[2],
            table.max_half_extent_m(),
        ],
        colour_roughness: [
            colour_factor[0],
            colour_factor[1],
            colour_factor[2],
            roughness,
        ],
        current_wind: encode(current.value, ALPHA_CUTOFF),
        previous_wind: previous.map_or([0.0; 4], |past| encode(past.value, 1.0)),
        views,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impostor_uniform_layout_matches_wgsl() {
        assert_eq!(size_of::<ImpostorViewEntryGpu>(), 80);
        assert_eq!(size_of::<ImpostorTableGpu>(), 64 + 18 * 80);
        assert_eq!(size_of::<ImpostorInstanceGpu>(), 112);
    }
}
