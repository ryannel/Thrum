//! Portable indexed instancing for rooted plants. Static streams are written once per publication;
//! each recording stages one small wind sample per material batch and per-view active instances.

use std::cell::{Cell, RefCell};

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use thrum_render::{
    binding,
    contribution::{
        ContributionFrame, EffectTime, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
        SecondaryViewFrame, ShadowBounds, SunCasterVolume,
    },
};
use wgpu::util::DeviceExt;

use super::{Pipelines as CookedPipelines, caster_depth, cooked_vertex_source};
use crate::foliage::{
    Cover, FoliageDetailBand, FoliageInstance, FoliageViewDraws, PlantColours, PlantTier,
    RadialView, TierIndex, TierSource, wind_displacement_bound,
};
use crate::{MeshPlacement, load::GpuMesh};

#[cfg(test)]
mod colour_tests;
mod coverage;
pub(super) mod impostor;
#[cfg(test)]
mod near_plane_tests;
#[cfg(test)]
mod radial_canopy_tests;
#[cfg(test)]
mod scale_stability_tests;
mod select;
pub(in crate::draw) mod spatial;
pub(in crate::draw) mod stage_state;
#[cfg(test)]
mod staging_tests;
#[cfg(test)]
mod tier_fixture;

pub(super) use select::TierFrame;
use select::{CasterVolume, StageView};

pub(crate) const WIND: &str = include_str!("foliage/wind.wgsl");
pub(crate) const FORWARD: &str = include_str!("foliage/forward.wgsl");
const SHADOW: &str = include_str!("foliage/shadow.wgsl");
/// The tier dissolve, for foliage passes that do not compose the scene's shader.
pub(super) const DISSOLVE: &str = thrum_render::contribution::PLANT_DISSOLVE_WGSL;
pub(crate) const ALPHA_CUTOFF: f64 = 0.5;
const STRIDE: u64 = size_of::<Instance>() as u64;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(in crate::draw) struct Instance {
    pub(in crate::draw) model: [[f32; 4]; 4],
    pub(in crate::draw) phase: f32,
    /// The planting's unorm8 RGB in the low three bytes, and [`CORRESPONDS`].
    pub(in crate::draw) colour_history: u32,
    /// Unorm16 `[lo, hi, sink, previous sink]`: the tier's coverage interval and its current and
    /// retained terminal root-sink weights. Two 32-bit words.
    pub(in crate::draw) cover: [u16; 4],
}

/// Set in [`Instance::colour_history`] when the previous submitted frame drew the plant.
const CORRESPONDS: u32 = 1 << 24;

fn colour_history(colour: u32, corresponds: bool) -> u32 {
    colour | if corresponds { CORRESPONDS } else { 0 }
}

fn unorm16(value: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the unorm16 range before rounding"
    )]
    let quantized = (value.clamp(0.0, 1.0) * 65535.0).round() as u16;
    quantized
}

impl Instance {
    /// Build an instance from a bind-time prepared placement without deriving any transform.
    pub(in crate::draw) fn from_prepared(
        plant: &spatial::PreparedPlant,
        corresponds: bool,
        cover: Cover,
        previous_sink: f32,
    ) -> Self {
        Self {
            model: plant.model,
            phase: plant.phase,
            colour_history: colour_history(plant.colour, corresponds),
            cover: [
                unorm16(cover.lo),
                unorm16(cover.hi),
                unorm16(cover.sink),
                unorm16(previous_sink),
            ],
        }
    }
}

#[cfg(test)]
mod instance_test_support {
    use super::*;
    use crate::foliage::plant_phase;

    impl Instance {
        pub(super) fn new(
            plant: &FoliageInstance,
            corresponds: bool,
            cover: Cover,
            previous_sink: f32,
        ) -> Self {
            Self {
                model: plant.placement().transform,
                phase: plant_phase(plant.id),
                colour_history: colour_history(crate::foliage::WHITE, corresponds),
                cover: [
                    unorm16(cover.lo),
                    unorm16(cover.hi),
                    unorm16(cover.sink),
                    unorm16(previous_sink),
                ],
            }
        }
    }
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

/// Forward foliage pipelines for main and secondary views, replaced atomically on material reload.
#[derive(Clone)]
pub(crate) struct ForwardPipelines {
    pub(crate) solid: Option<thrum_render::runtime::RenderPipeline>,
    pub(crate) cutout: Option<thrum_render::runtime::RenderPipeline>,
    pub(crate) secondary: Vec<[Option<thrum_render::runtime::RenderPipeline>; 2]>,
}

pub(super) struct Pipelines {
    coverage: Option<coverage::Probe>,
    pub(super) sun_draws: Cell<usize>,
    forward: ForwardPipelines,
    shadow: Option<[thrum_render::runtime::RenderPipeline; 3]>,
    secondary_shadow: Vec<Option<[thrum_render::runtime::RenderPipeline; 3]>>,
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
    /// A shadow-casting impostor batch over the same plants stands in for this geometry in
    /// the Sun layers too coarse for it (see [`geometry_casts`]).
    coarse_by_impostor: Cell<bool>,
    secondary_active_counts: Vec<Cell<u32>>,
    plants: Vec<FoliageInstance>,
    /// Prepared placements, spatial index, sparse history and buffer dirty-check state (WP5).
    stage: RefCell<stage_state::GeometryStageState>,
    /// Some plant of this batch dissolves across a crossover with another tier.
    dissolves: bool,
    crossover_px: Option<f32>,
    dispersion: Option<f32>,
    /// Camera-visible plants sinking out of their terminal tier this frame.
    fading: Cell<u32>,
    /// Plants still in view that stopped drawing this frame while at least half drawn.
    whole_drops: Cell<u32>,
    /// Index of this batch's placement in the config's meshes.
    source: usize,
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
}

/// Which Sun caster pipeline a batch draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CasterKind {
    Opaque = 0,
    Cutout = 1,
    Dissolving = 2,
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
    entries.extend([
        sample_entry(6),
        mask_entry(7),
        binding::uniform(
            crate::material::CLOCK_BINDING,
            wgpu::ShaderStages::FRAGMENT,
            crate::material::CLOCK_BYTES,
        ),
    ]);
    entries
}

const POSITION: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2];
const INSTANCE: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x4,
    7 => Float32,
    8 => Uint32,
    9 => Unorm16x4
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

/// The expression that replaces the scene's material read in a foliage pipeline: `material`, the
/// record a plant shades with, times the planting's colour. A plant's varying material index
/// carries that colour, so `material` must not read the index.
pub(crate) fn coloured_read(material: &str) -> String {
    format!("plant_coloured({material}, input)")
}

/// The one record of a cooked batch's material buffer.
pub(crate) const BATCH_MATERIAL: &str = "materials[0]";

/// The unhooked forward source: the scene with its material read coloured, the cooked entries
/// and the foliage ones.
///
/// # Panics
/// Panics if the scene has no single material hook point, which the renderer guarantees.
pub(crate) fn forward_source(scene: &str, cooked: &str) -> String {
    let point = thrum_render::contribution::material_hook_point(scene)
        .expect("a prepared scene holds one material hook point");
    format!(
        "{}{}{}\n{cooked}\n{WIND}\n{FORWARD}",
        &scene[..point.start],
        coloured_read(BATCH_MATERIAL),
        &scene[point.end..]
    )
}

/// Build one forward foliage pipeline (solid or cutout, main or secondary). Both the unhooked
/// built-in path and hooked material reloads use this single descriptor.
#[expect(
    clippy::too_many_arguments,
    reason = "matches the render pipeline inputs shared by built-in and hooked foliage"
)]
pub(crate) fn forward_pipeline(
    device: &thrum_render::runtime::DeviceSite,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    label: &'static str,
    fragment_entry: &'static str,
    alpha_cutoff: f64,
    color_formats: &[Option<wgpu::ColorTargetState>],
    depth: wgpu::DepthStencilState,
) -> thrum_render::runtime::RenderPipeline {
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("plant_vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &vertices(),
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(depth),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment_entry),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[
                    ("scene_two_sided_material", 1.0),
                    ("scene_alpha_cutoff", alpha_cutoff),
                    ("scene_plant_dissolve", 1.0),
                ],
                ..Default::default()
            },
            targets: color_formats,
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Pipelines {
    pub(super) fn new(
        surface: &SceneSurface<'_>,
        target: &mut super::Target,
        config: &crate::CookedConfig,
    ) -> Self {
        let observe_coverage = config.replays_foliage_coverage();
        let has_solid = config
            .meshes
            .iter()
            .any(|mesh| mesh.foliage.as_ref().is_some_and(|f| !f.cutout));
        let has_cutout = config
            .meshes
            .iter()
            .any(|mesh| mesh.foliage.as_ref().is_some_and(|f| f.cutout));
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
        let translucent = config
            .meshes
            .iter()
            .any(|p| p.foliage.is_some() && p.transmission > 0.0);
        let main_scene: std::borrow::Cow<'_, str> = if translucent {
            thrum_render::contribution::compose_translucent(surface.shader_source.to_owned()).into()
        } else {
            surface.shader_source.into()
        };
        let cooked = cooked_vertex_source(&main_scene);
        let source = forward_source(&main_scene, &cooked);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage forward"),
            source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
        });
        // Foliage never carries a detail normal, so it keeps the scene's own forward entry even when
        // another placement turned on the cooked detail entries for the mesh target.
        let solid = has_solid.then(|| {
            forward_pipeline(
                device,
                &layout,
                &module,
                "foliage geometry",
                surface.fragment_entry,
                0.0,
                &target.main.color_formats,
                target.main.depth(),
            )
        });
        let cutout = has_cutout.then(|| {
            forward_pipeline(
                device,
                &layout,
                &module,
                "foliage cutouts",
                surface.fragment_entry,
                ALPHA_CUTOFF,
                &target.main.color_formats,
                target.main.depth(),
            )
        });

        let mut secondary_targets = Vec::with_capacity(surface.secondary_surfaces.len());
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
                let sec_scene: std::borrow::Cow<'_, str> = if translucent {
                    thrum_render::contribution::compose_translucent(view.shader_source.to_owned())
                        .into()
                } else {
                    view.shader_source.into()
                };
                let sec_cooked = cooked_vertex_source(&sec_scene);
                let sec_source = forward_source(&sec_scene, &sec_cooked);
                let sec_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("foliage secondary"),
                    source: wgpu::ShaderSource::Wgsl(sec_source.into()),
                });
                let sec_solid = has_solid.then(|| {
                    forward_pipeline(
                        device,
                        &sec_layout,
                        &sec_module,
                        "foliage secondary geometry",
                        view.fragment_entry,
                        0.0,
                        &sec_target.color_formats,
                        sec_target.depth(),
                    )
                });
                let sec_cutout = has_cutout.then(|| {
                    forward_pipeline(
                        device,
                        &sec_layout,
                        &sec_module,
                        "foliage secondary cutouts",
                        view.fragment_entry,
                        ALPHA_CUTOFF,
                        &sec_target.color_formats,
                        sec_target.depth(),
                    )
                });
                secondary_targets.push(crate::material::FoliageSurface {
                    layout: sec_layout,
                    scene_source: sec_scene.as_ref().into(),
                    fragment_entry: view.fragment_entry,
                    color_formats: sec_target.color_formats.clone(),
                    depth_format: sec_target.depth_format,
                });
                [sec_solid, sec_cutout]
            })
            .collect();

        target.foliage = Some(crate::material::FoliageTarget {
            solid: has_solid,
            cutout: has_cutout,
            main: crate::material::FoliageSurface {
                layout,
                scene_source: main_scene.as_ref().into(),
                fragment_entry: surface.fragment_entry,
                color_formats: target.main.color_formats.clone(),
                depth_format: target.main.depth_format,
            },
            secondary: secondary_targets,
        });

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
            forward: ForwardPipelines {
                solid,
                cutout,
                secondary,
            },
            shadow: surface
                .shadow
                .map(|shadow| Self::caster(device, shadow, &shadow_group)),
            secondary_shadow,
            forward_group: forward_group.into_raw(),
            shadow_group: shadow_group.into_raw(),
        }
    }

    pub(super) fn install_forward(&mut self, forward: ForwardPipelines) {
        self.forward = forward;
    }

    /// Sun caster pipelines, indexed by [`CasterKind`]: opaque depth alone, alpha-tested
    /// cutouts (which also dissolve), and opaque crossover tiers that dissolve.
    fn caster(
        device: &thrum_render::runtime::DeviceSite,
        surface: SceneShadowSurface<'_>,
        group: &wgpu::BindGroupLayout,
    ) -> [thrum_render::runtime::RenderPipeline; 3] {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage Sun casters"),
            bind_group_layouts: &[Some(surface.view_layout), None, Some(group)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage Sun casters"),
            source: wgpu::ShaderSource::Wgsl(format!("{DISSOLVE}\n{WIND}\n{SHADOW}").into()),
        });
        [
            CasterKind::Opaque,
            CasterKind::Cutout,
            CasterKind::Dissolving,
        ]
        .map(|kind| {
            let (label, entry) = match kind {
                CasterKind::Opaque => ("foliage opaque Sun casters", None),
                CasterKind::Cutout => ("foliage cutout Sun casters", Some("plant_shadow_cutout")),
                CasterKind::Dissolving => (
                    "foliage dissolving Sun casters",
                    Some("plant_shadow_dissolve"),
                ),
            };
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
                fragment: entry.map(|entry| wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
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
        colours: &PlantColours,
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
            cooked.clock.entry(),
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
        let mut prepared = Vec::with_capacity(foliage.instances.len());
        let instances: Vec<_> = foliage
            .instances
            .iter()
            .map(|plant| {
                let mut prep =
                    spatial::PreparedPlant::geometry(plant, None).coloured(colours.of(plant.id));
                let plant_bounds = mesh.caster_box.and_then(|(min, max)| {
                    super::world_caster_bounds(Mat4::from_cols_array_2d(&prep.model), min, max)
                });
                if let Some(b) = plant_bounds {
                    rest_bounds = Some(rest_bounds.map_or(b, |current| current.union(b)));
                }
                prep.rest_box = plant_bounds;
                prepared.push(prep);
                Instance::from_prepared(&prep, true, Cover::WHOLE, 1.0)
            })
            .collect();
        let pad = wind_displacement_bound(foliage.wind);
        let initial_bounds = rest_bounds.and_then(|b| b.expanded([pad, 0.0, pad]));
        let total = u32::try_from(instances.len()).expect("validated vegetation instance count");
        let sec_len = self.forward.secondary.len();
        let secondary_instances = (0..sec_len)
            .map(|_| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("secondary foliage placements"),
                    contents: bytemuck::cast_slice(&instances),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                })
            })
            .collect();
        let stage = stage_state::GeometryStageState::new(
            prepared,
            placement.foliage_detail,
            placement.casts_shadows,
            sec_len,
        );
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
            coarse_by_impostor: Cell::new(false),
            secondary_active_counts: (0..sec_len).map(|_| Cell::new(0)).collect(),
            plants: foliage.instances.clone(),
            stage: RefCell::new(stage),
            dissolves: false,
            crossover_px: placement.foliage_crossover_px,
            dispersion: placement.foliage_dispersion,
            fading: Cell::new(0),
            whole_drops: Cell::new(0),
            source: 0,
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
        }
    }

    pub(super) fn draw(
        &self,
        batch: &Batch,
        pass: &mut wgpu::RenderPass<'_>,
        override_forward: Option<&ForwardPipelines>,
    ) {
        let count = batch.main_active_count.get();
        if !batch.visible.get() || count == 0 {
            return;
        }
        let forward = override_forward.unwrap_or(&self.forward);
        let Some(pipeline) = (if batch.cutout {
            forward.cutout.as_ref()
        } else {
            forward.solid.as_ref()
        }) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(2, &batch.forward, &[]);
        batch.draw_main(pass, count);
    }

    pub(super) fn draw_secondary(
        &self,
        batch: &Batch,
        pass: &mut wgpu::RenderPass<'_>,
        index: usize,
        override_forward: Option<&ForwardPipelines>,
    ) {
        let forward = override_forward.unwrap_or(&self.forward);
        let Some(pipeline) = forward
            .secondary
            .get(index)
            .and_then(|pipelines| pipelines[usize::from(batch.cutout)].as_ref())
        else {
            return;
        };
        let count = batch
            .secondary_active_counts
            .get(index)
            .map_or(0, Cell::get);
        if count == 0 {
            return;
        }
        pass.set_pipeline(pipeline);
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
        let stage = batch.stage.borrow();
        let runs = select::sun_pass_runs(
            &stage.caster_boxes,
            count,
            batch.coarse_by_impostor.get(),
            cascade.filter(|_| batch.detail.is_some()).as_ref(),
        );
        drop(stage);
        if runs.is_empty() {
            return false;
        }
        pass.set_pipeline(&pipelines[batch.caster_kind() as usize]);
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
        if !batch.casts_shadows {
            return false;
        }
        let Some(pipelines) = self.secondary_shadow.get(index).and_then(Option::as_ref) else {
            return false;
        };
        let selected = if batch.detail.is_some() {
            batch
                .secondary_active_counts
                .get(index)
                .map_or(0, Cell::get)
        } else {
            batch.total_instances
        };
        let count = select::view_shadow_count(batch.active_bounds.get(), selected, &cascade);
        if count == 0 {
            return false;
        }
        pass.set_pipeline(&pipelines[batch.caster_kind() as usize]);
        pass.set_bind_group(2, &batch.shadow, &[]);
        batch.draw_secondary(pass, index, count);
        self.sun_draws.set(self.sun_draws.get() + 1);
        true
    }
}

/// The publication's tier index and this frame's views for on-demand projected height evaluation.
pub(super) struct Tiers {
    index: TierIndex,
    main_view: Cell<Option<RadialView>>,
    secondary_views: RefCell<Vec<Option<RadialView>>>,
    reference_height_px: Cell<f32>,
}

impl Tiers {
    /// Index every banded geometry and impostor batch's plants, and give each batch its tiers.
    ///
    /// # Panics
    /// Panics if the batches disagree on a plant's tiers, which `CookedAssets::new` refused.
    pub(super) fn bind(
        foliage: &mut [Batch],
        impostors: &mut [impostor::BoundImpostorBatch],
    ) -> Self {
        let geometry: Vec<usize> = (0..foliage.len())
            .filter(|&i| foliage[i].detail.is_some())
            .collect();
        let (index, mut per_batch) = TierIndex::build(
            geometry
                .iter()
                .filter_map(|&i| foliage[i].tier_input())
                .chain(
                    impostors
                        .iter()
                        .map(impostor::BoundImpostorBatch::tier_input),
                ),
        )
        .map_err(|(_, fault)| fault)
        .expect("tiers validated when the contribution was created");
        let impostor_tiers = per_batch.split_off(geometry.len());
        let casters: std::collections::HashSet<u64> = geometry
            .iter()
            .filter(|&&i| foliage[i].casts_shadows)
            .flat_map(|&i| foliage[i].plants.iter().map(|plant| plant.id))
            .collect();
        for (&i, tiers) in geometry.iter().zip(per_batch) {
            foliage[i].set_tiers(tiers, &index);
        }
        for (batch, tiers) in impostors.iter_mut().zip(impostor_tiers) {
            batch.set_tiers(tiers, &index, &casters);
        }
        Self {
            index,
            main_view: Cell::new(None),
            secondary_views: RefCell::default(),
            reference_height_px: Cell::new(crate::FOLIAGE_REFERENCE_HEIGHT_PX),
        }
    }

    /// Record the main view's radial projection inputs in O(1); individual plants evaluate
    /// their canonical projected height on demand only when visited (WP5).
    pub(super) fn project_main(
        &self,
        frame: &ContributionFrame,
        reference_height_px: f32,
        _stats: &mut crate::FoliageStagingStats,
    ) {
        self.reference_height_px.set(reference_height_px);
        self.main_view.set(RadialView::new(
            frame.unjittered_view_proj,
            reference_height_px,
            frame.camera,
        ));
    }

    /// Record each secondary view's radial projection inputs by slot in O(views).
    pub(super) fn project_secondary(
        &self,
        views: &[SecondaryViewFrame],
        reference_height_px: f32,
        _stats: &mut crate::FoliageStagingStats,
    ) {
        let mut all = self.secondary_views.borrow_mut();
        let slots = views.iter().map(|view| view.index + 1).max().unwrap_or(0);
        let len = slots.max(all.len());
        all.resize(len, None);
        all.fill(None);
        for view in views {
            let [x, y, z, _] = view.record.camera;
            all[view.index] = RadialView::new(
                view.record.unjittered_view_proj,
                reference_height_px,
                [x, y, z],
            );
        }
    }

    /// The main view's frame, for staging.
    pub(super) fn with_main<R>(&self, f: impl FnOnce(TierFrame<'_>) -> R) -> R {
        f(TierFrame::from_view(&self.index, self.main_view.get()))
    }

    /// Each secondary slot's frame, for staging.
    pub(super) fn with_secondary<R>(&self, f: impl FnOnce(&[TierFrame<'_>]) -> R) -> R {
        let all = self.secondary_views.borrow();
        let frames: Vec<_> = all
            .iter()
            .map(|&view| TierFrame::from_view(&self.index, view))
            .collect();
        f(&frames)
    }

    pub(super) fn reference_height_px(&self) -> f32 {
        self.reference_height_px.get()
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
pub(super) fn geometry_casts(crown_m: f32, cascade: &impl CasterVolume) -> bool {
    crown_m >= cascade.lateral_width_m() * GEOMETRY_CASTER_MIN_FRACTION
}

/// One staged Sun caster: its wind-expanded box and crown height in metres.
#[derive(Clone, Copy)]
pub(super) struct Caster {
    pub(super) bounds: Option<ShadowBounds>,
    pub(super) crown_m: f32,
    /// The box, extruded away from the Sun, can reach the main camera's receiver frustum
    /// ([`SunCasterVolume`]). Admission and tier stay rotation-invariant; this only spares the
    /// main camera's cascades a caster whose shadow cannot land on anything it sees.
    pub(super) receives: bool,
}

impl Caster {
    pub(super) fn new(bounds: Option<ShadowBounds>, crown_m: f32) -> Self {
        Self {
            bounds,
            crown_m,
            receives: true,
        }
    }

    /// Mark whether the caster's shadow can reach the main camera's receivers.
    pub(super) fn with_receivers(self, receivers: Option<&SunCasterVolume>) -> Self {
        Self {
            receives: receivers
                .is_none_or(|volume| self.bounds.is_none_or(|bounds| volume.overlaps(bounds))),
            ..self
        }
    }

    /// Conservative volume test; a caster without a box is kept. In a main-camera cascade a
    /// caster whose shadow misses the camera's receivers is skipped as well.
    pub(super) fn reaches(self, cascade: &impl CasterVolume) -> bool {
        (self.receives || !cascade.main_camera_cascade())
            && self.bounds.is_none_or(|bounds| cascade.overlaps(bounds))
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
    /// Plants and tier source, when the batch is banded: what the tier index reads.
    pub(super) fn tier_input(&self) -> Option<(&[FoliageInstance], TierSource)> {
        self.detail.map(|band| {
            (
                self.plants.as_slice(),
                TierSource::Geometry {
                    band,
                    crossover_px: self.crossover_px,
                    dispersion: self.dispersion,
                },
            )
        })
    }

    /// Place each plant in the publication's tier index and build its spatial group index.
    pub(super) fn set_tiers(&mut self, tiers: Vec<PlantTier>, index: &TierIndex) {
        self.dissolves = tiers.iter().any(|&plant| index.shared(plant));
        self.stage.get_mut().set_tiers(tiers, index);
    }

    pub(super) fn prepared_bytes(&self) -> u64 {
        self.stage.borrow().prepared_bytes()
    }

    pub(super) fn index_bytes(&self) -> u64 {
        self.stage.borrow().index_bytes()
    }

    fn caster_kind(&self) -> CasterKind {
        if self.cutout {
            CasterKind::Cutout
        } else if self.dissolves {
            CasterKind::Dissolving
        } else {
            CasterKind::Opaque
        }
    }

    pub(super) fn in_caster_view(&self, view: Option<SecondaryShadowCascade>) -> bool {
        view.zip(self.active_bounds.get())
            .is_none_or(|(view, bounds)| view.overlaps(bounds))
    }

    pub(super) fn caster_bounds(&self) -> Option<ShadowBounds> {
        self.active_bounds.get().filter(|_| self.casts_shadows)
    }

    pub(super) fn gpu_instance_buffer_bytes(&self) -> u64 {
        self.instances.size()
            + self
                .secondary_instances
                .iter()
                .map(wgpu::Buffer::size)
                .sum::<u64>()
    }

    pub(super) fn stage(
        &self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        tiers: TierFrame<'_>,
        live_wind: Option<[f32; 2]>,
        bypass_culling: bool,
        stats: &mut crate::FoliageStagingStats,
    ) {
        let wind = live_wind.unwrap_or(self.wind);
        let pad = wind_displacement_bound(wind);
        let expanded_bounds = self
            .rest_bounds
            .and_then(|bounds| bounds.expanded([pad, 0.0, pad]));
        self.active_bounds.set(expanded_bounds);

        let view = StageView {
            cull: select::main_cull(frame),
            tiers,
            bypass_culling,
            pad,
        };
        let cell_visible = view.sees_cell(expanded_bounds);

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

        self.fading.set(0);
        self.whole_drops.set(0);
        let (active_count, caster_count) = if self.detail.is_some() {
            let mut stage = self.stage.borrow_mut();
            let out = stage.stage_main(
                view,
                cell_visible,
                previous.is_some(),
                frame.sun_casters.as_ref(),
                stats,
            );
            if out.write_buffer {
                let bytes: &[u8] = bytemuck::cast_slice(stage.main_uploaded_slice());
                queue.write_buffer(&self.instances, 0, bytes);
                let visible = out.visible_count as usize * size_of::<Instance>();
                stats.wrote_main(visible, bytes.len() - visible);
            }
            self.fading.set(out.fading);
            self.whole_drops.set(out.whole_drops);
            (out.visible_count, out.caster_count)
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
        tiers: &[TierFrame<'_>],
        live_wind: Option<[f32; 2]>,
        bypass_culling: bool,
        stats: &mut crate::FoliageStagingStats,
    ) {
        let wind = live_wind.unwrap_or(self.wind);
        let pad = wind_displacement_bound(wind);
        let expanded_bounds = self
            .rest_bounds
            .and_then(|bounds| bounds.expanded([pad, 0.0, pad]));

        for count in &self.secondary_active_counts {
            count.set(0);
        }

        let mut stage = self.stage.borrow_mut();
        for slot in 0..self.secondary_instances.len() {
            if !views.iter().any(|v| v.index == slot) {
                stage.mark_secondary_absent(slot);
            }
        }

        for view in views {
            let slot = view.index;
            if slot >= self.secondary_instances.len() {
                continue;
            }
            let Some(&view_tiers) = tiers.get(slot) else {
                continue;
            };
            let selection_view = StageView {
                cull: select::secondary_cull(&view.record),
                tiers: view_tiers,
                bypass_culling,
                pad,
            };
            let cell_visible = selection_view.sees_cell(expanded_bounds);
            if self.detail.is_some() {
                let (write, active_count) =
                    stage.stage_secondary_slot(slot, selection_view, cell_visible, stats);
                if write {
                    let bytes: &[u8] = bytemuck::cast_slice(stage.secondary_uploaded_slice(slot));
                    queue.write_buffer(&self.secondary_instances[slot], 0, bytes);
                    stats.wrote_secondary(bytes.len());
                }
                self.secondary_active_counts[slot].set(active_count);
            } else if cell_visible {
                self.secondary_active_counts[slot].set(self.total_instances);
            }
        }
    }

    pub(super) fn submitted(&self, stats: &mut crate::FoliageStagingStats) {
        self.retained.set(self.pending.take());
        self.stage.borrow_mut().submitted(stats);
    }

    pub(super) fn reset_history(&self) {
        self.retained.set(None);
    }

    /// This batch, recorded as the placement at `source` in the config's meshes.
    pub(super) fn with_source(mut self, source: usize) -> Self {
        self.source = source;
        self
    }

    pub(super) fn count(&self, draws: &mut crate::FoliageDraws) {
        let casters = if !self.casts_shadows {
            0
        } else if self.detail.is_some() {
            self.caster_active_count.get()
        } else {
            self.total_instances
        };
        draws.sun_casters += u64::from(casters);
        let count = self.main_active_count.get();
        draws.whole_drops += u64::from(self.whole_drops.get());
        if self.detail.is_some() {
            let visible = self.visible() && count > 0;
            draws.batches.push(crate::FoliageBatchDraws {
                source: self.source,
                impostor: false,
                main: if visible { u64::from(count) } else { 0 },
                sun_casters: u64::from(casters),
                secondary: self
                    .secondary_active_counts
                    .iter()
                    .map(|n| u64::from(n.get()))
                    .sum(),
                terminal_fading: if visible {
                    u64::from(self.fading.get())
                } else {
                    0
                },
                whole_drops: u64::from(self.whole_drops.get()),
                sun_double_casts: 0,
            });
        }
        if self.visible() && count > 0 {
            draws.terminal_fading += u64::from(self.fading.get());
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
    use crate::foliage::plant_phase;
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
