//! Generation-bound pipelines and per-set bind groups for drawing cooked products in the scene.

use thrum_render::binding;
use thrum_render::contribution::{
    CasterTargets, ContributionFrame, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
    ShadowBounds,
};

use std::cell::{Cell, RefCell};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use crate::load::{ResidentLook, ResidentSet};
use crate::material::{MeshPipelines, Target};
use crate::{CookedDrawPath, CookedMaterial, MeshPlacement, VolumePlacement};

const CULL_BYTES: usize = size_of::<crate::records::Cull>();
const VOLUME_BYTES: usize = size_of::<crate::records::CookedVolume>();
pub(crate) const DRAW_ARGS_BYTES: u64 = 20;

mod casts;
pub(crate) mod foliage;
mod main_view;
pub(crate) mod model;
mod scene_group;
mod secondary;
use main_view::MainView;
pub(crate) use main_view::RigidMainView;
use model::{Look, ModelPass, ModelPipelines};
use secondary::SecondaryCull;

/// Pipelines and fixed resources for one scene surface.
pub(crate) struct Pipelines {
    #[cfg(feature = "draw-probe")]
    probe: Option<crate::draw_probe::Probe>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    mesh: MeshPipelines,
    /// Built only when the configuration places a model that wears its own materials.
    models: Option<Box<ModelPipelines>>,
    pub(crate) skin: Option<crate::skin::draw::Pipelines>,
    /// Built only for a configuration with a list of models placed afresh each frame.
    instances: Option<Box<dyn crate::instances::Stage>>,
    #[cfg(target_os = "macos")]
    measure_skin: bool,
    foliage: Option<foliage::Pipelines>,
    foliage_leases: Vec<Option<usize>>,
    impostor: Option<foliage::impostor::ImpostorPipelines>,
    impostor_leases: Vec<(usize, usize)>,
    foliage_wind: Option<crate::FoliageWind>,
    foliage_culling_bypassed: bool,
    wetness: Option<thrum_render::wetness::PreparedWetness>,
    stage_layout: Option<crate::mesh_stages::Layout>,
    stage_cull: bool,
    pub(crate) indexed_path: CookedDrawPath,
    shadow: CasterTargets<thrum_render::runtime::RenderPipeline>,
    stage_shadow: Option<CasterTargets<thrum_render::runtime::RenderPipeline>>,
    secondary_shadows: Vec<Option<thrum_render::runtime::RenderPipeline>>,
    secondary_cull: Option<SecondaryCull>,
    /// Compiled only when the configuration places a volume.
    volume: Option<thrum_render::runtime::RenderPipeline>,
    volume_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    rigid_material_layout: wgpu::BindGroupLayout,
    clock: Clock,
    scene_groups: scene_group::SceneGroups,
    cull: Option<(
        thrum_render::runtime::ComputePipeline,
        wgpu::BindGroupLayout,
    )>,
    defaults: [wgpu::TextureView; 3],
    sampler: wgpu::Sampler,
    volume_sampler: wgpu::Sampler,
}

/// Per-set GPU bindings, rebuilt whenever the set or the surface changes.
pub(crate) struct Bound {
    pub(crate) skins: Vec<crate::skin::draw::Instance>,
    pub(crate) instances: Option<Box<dyn crate::instances::BoundInstances>>,
    meshes: Vec<BoundMesh>,
    lods: Vec<crate::MeshLod>,
    /// Stitches of each surface in `lods`, re-addressed to bound meshes.
    stitches: Vec<Vec<crate::ground::Stitch>>,
    /// The configured surfaces and layout, addressed by placement, that the ground selection reads.
    ground_lods: Vec<crate::MeshLod>,
    ground_layout: Vec<crate::ground::GroundLayout>,
    /// The bound mesh of each configured placement.
    slots: Vec<Option<usize>>,
    /// Publication and page generation of this set's ground pages.
    ground_generation: (u64, Vec<u64>),
    ground: RefCell<(crate::ground::GroundSelector, crate::ground::GroundHistory)>,
    foliage: Vec<foliage::Batch>,
    impostors: Vec<foliage::impostor::BoundImpostorBatch>,
    tiers: foliage::Tiers,
    foliage_staging: Cell<crate::FoliageStagingStats>,
    resident_atlas_bytes: u64,
    pub(crate) shadow_bounds: Option<ShadowBounds>,
    volume: Option<(wgpu::BindGroup, wgpu::Buffer)>,
    /// Meshlets the last cull kept (one `u32`), copied out for [`crate::CookedStats`] and
    /// cleared after each frame's cull.
    pub(crate) visible: Option<wgpu::Buffer>,
    /// This set was drawn in the last submitted frame, so its geometry has motion history.
    pub(crate) continued: Cell<bool>,
}

impl Bound {
    pub(crate) fn ray_instances(
        &self,
        instances: &mut thrum_render::contribution::RayInstances<'_>,
    ) {
        for mesh in self.meshes.iter().filter(|mesh| mesh.view.auxiliary) {
            if let Some(blas) = &mesh.ray_mesh {
                let transform = std::array::from_fn(|index| mesh.model.row(index / 4)[index % 4]);
                instances.offer_reflected(
                    blas,
                    transform,
                    mesh.ray_mask | thrum_render::contribution::RAY_MASK_REFLECTED,
                    Some(mesh.reflection_colour),
                    mesh.ray_normals.as_ref(),
                );
            }
        }
        if let Some(copies) = &self.instances {
            copies.ray_instances(instances);
        }
    }

    /// Whether a frame drawing this set dispatches any rigid meshlet cull work.
    pub(crate) fn culls(&self, views: &[thrum_render::contribution::SecondaryViewFrame]) -> bool {
        self.culls_main() || self.culls_views(views)
    }

    /// Whether the main view culls the meshlets of at least one visible placement.
    fn culls_main(&self) -> bool {
        self.visible.is_some() && self.main_culled().next().is_some()
    }

    /// Visible placements whose meshlets the main view culls on the GPU.
    fn main_culled(&self) -> impl Iterator<Item = (&BoundMesh, &IndirectMesh)> {
        self.meshes
            .iter()
            .filter(|mesh| mesh.view.visible.get() && mesh.meshlets != 0)
            .filter_map(|mesh| Some((mesh, mesh.indirect.as_ref()?)))
    }

    /// Whether a frame drawing this set dispatches far-skin selection compute work.
    pub(crate) fn selects_far(&self) -> bool {
        self.skins
            .iter()
            .any(crate::skin::draw::Instance::selects_far)
    }

    /// Whether a frame drawing this set dispatches compute-once skinning work.
    pub(crate) fn skins_compute(&self) -> bool {
        self.skins
            .iter()
            .any(crate::skin::draw::Instance::needs_compute_skin)
    }

    /// Test ungrouped placements against the main view, then select each surface's placement
    /// through the shared ground selection, which the view's readers pin.
    pub(crate) fn select_views(&self, frame: &ContributionFrame, culling: crate::RigidCulling) {
        main_view::select(&self.meshes, frame, culling);
        if self.ground_lods.is_empty() {
            return;
        }
        let mut ground = self.ground.borrow_mut();
        let (selector, history) = &mut *ground;
        let (publication, generations) = &self.ground_generation;
        let selection = selector.select(
            &self.ground_lods,
            &self.ground_layout,
            frame,
            *publication,
            generations,
        );
        for ((lod, stitches), page) in self.lods.iter().zip(&self.stitches).zip(selection.pages()) {
            main_view::select_surface(
                &self.meshes,
                members(lod, stitches).map(|(_, index)| index),
                self.slots[page.placement],
                page.visible,
                culling,
            );
        }
        history.record(std::sync::Arc::clone(selection));
    }

    /// Accept the selected meshes' and ground selection's history; returns the accepted
    /// selection.
    pub(crate) fn accept_history(&self) -> Option<std::sync::Arc<crate::ground::GroundSelection>> {
        self.continued.set(true);
        for (lod, stitches) in self.lods.iter().zip(&self.stitches) {
            main_view::accept(&self.meshes, members(lod, stitches).map(|(_, index)| index));
        }
        let mut ground = self.ground.borrow_mut();
        ground.1.submitted();
        ground.1.accepted().cloned()
    }

    /// Main-view rigid work of the current selection.
    pub(crate) fn rigid_main_view(&self) -> RigidMainView {
        main_view::count(&self.meshes)
    }

    pub(crate) fn lod_binding_bytes(&self) -> u64 {
        self.meshes
            .iter()
            .map(|mesh| mesh.instance.size() + mesh.material_bytes)
            .sum()
    }

    pub(crate) fn report_lods(&self, samples: &mut Vec<crate::MeshLodSample>) {
        for (surface, (lod, stitches)) in self.lods.iter().zip(&self.stitches).enumerate() {
            main_view::report(&self.meshes, surface, members(lod, stitches), samples);
        }
    }

    /// Whether a draw of this set can bind a group at index 2.
    fn binds_material(&self) -> bool {
        !self.meshes.is_empty()
            || !self.skins.is_empty()
            || self.instances.is_some()
            || self.volume.is_some()
            || !self.foliage.is_empty()
            || !self.impostors.is_empty()
    }

    fn has_rigid_meshes(&self) -> bool {
        !self.meshes.is_empty()
    }

    pub(crate) fn has_meshes(&self) -> bool {
        !self.meshes.is_empty() || !self.foliage.is_empty() || !self.impostors.is_empty()
    }

    #[cfg(feature = "draw-probe")]
    pub(crate) fn probe_resources(&self) -> (usize, bool) {
        let count = self
            .meshes
            .iter()
            .flat_map(|mesh| {
                mesh.indirect
                    .as_ref()
                    .map(|indirect| &indirect.draws)
                    .into_iter()
                    .chain(
                        mesh.probe
                            .as_ref()
                            .and_then(crate::draw_probe::Bound::indirect_buffer),
                    )
            })
            .filter(|buffer| buffer.usage().contains(wgpu::BufferUsages::INDIRECT))
            .count();
        (
            count,
            self.visible.is_some() || self.meshes.iter().any(|mesh| mesh.indirect.is_some()),
        )
    }

    #[cfg(feature = "draw-probe")]
    fn draw_residency(&self) -> crate::draw_probe::DrawResidency {
        let mut sizes = crate::draw_probe::DrawResidency {
            visibility: self.visible.as_ref().map_or(0, wgpu::Buffer::size),
            volume_uniform: self.volume.as_ref().map_or(0, |(_, buffer)| buffer.size()),
            ..Default::default()
        };
        for mesh in &self.meshes {
            sizes.instances += mesh.instance.size();
            sizes.materials += mesh.material_bytes;
            for indirect in mesh.indirect.iter().chain(&mesh.secondary) {
                sizes.indirect_arguments += indirect.draws.size();
                sizes.cull_uniforms += indirect.cull_uniform.size();
            }
            if let Some(buffer) = mesh
                .probe
                .as_ref()
                .and_then(crate::draw_probe::Bound::indirect_buffer)
            {
                sizes.indirect_arguments += buffer.size();
            }
        }
        sizes
    }

    #[cfg(feature = "draw-probe")]
    pub(crate) fn probe_commands(&self) -> Vec<String> {
        self.meshes
            .iter()
            .enumerate()
            .map(|(index, mesh)| {
                let command = if let Some(probe) = &mesh.probe {
                    probe.description()
                } else if mesh.stage.is_some() {
                    format!(
                        "draw_mesh_tasks x={}",
                        crate::mesh_stages::groups(mesh.meshlets)
                    )
                } else if let Some(parts) = mesh.look.model() {
                    format!("{} model parts", parts.len())
                } else if mesh.indirect.is_some() {
                    format!(
                        "multi_draw_indexed_indirect offset=0 count={}",
                        mesh.meshlets
                    )
                } else {
                    format!(
                        "draw_indexed range=0..{} base_vertex=0 instances=0..1",
                        mesh.index_count
                    )
                };
                format!("placement {index}: {command}")
            })
            .collect()
    }

    pub(crate) fn commit_foliage(&self) {
        let start = Instant::now();
        let mut stats = self.foliage_staging.get();
        for batch in &self.foliage {
            batch.submitted(&mut stats);
        }
        for batch in &self.impostors {
            batch.submitted(&mut stats);
        }
        stats.staging_cpu_ns = stats
            .staging_cpu_ns
            .saturating_add(u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX));
        self.foliage_staging.set(stats);
    }

    pub(crate) fn reset_foliage_history(&self) {
        for batch in &self.foliage {
            batch.reset_history();
        }
    }

    /// Meshlets submitted to the main view's indexed compute cull.
    pub(crate) fn meshlets(&self) -> u32 {
        self.main_culled().fold(0_u32, |total, (mesh, _)| {
            total.saturating_add(mesh.meshlets)
        })
    }

    /// Mesh-stage, indexed indirect and indexed direct draws of the main forward pass.
    pub(crate) fn draw_counts(&self) -> (usize, usize, usize) {
        let foliage = self.foliage.iter().filter(|batch| batch.visible()).count();
        let mut counts = (0, 0, foliage);
        for mesh in self.meshes.iter().filter(|mesh| mesh.view.visible.get()) {
            if mesh.stage.is_some() {
                counts.0 += 1;
            } else if mesh.indirect.is_some() {
                counts.1 += mesh.meshlets as usize;
            } else {
                counts.2 += mesh.look.model().map_or(1, <[_]>::len);
            }
        }
        counts
    }
}

struct BoundMesh {
    ray_mesh: Option<wgpu::Blas>,
    ray_normals: Option<thrum_render::contribution::RayNormals>,
    reflection_colour: [f32; 3],
    ray_mask: u8,
    #[cfg(feature = "draw-probe")]
    probe: Option<crate::draw_probe::Bound>,
    look: Look,
    material_bytes: u64,
    stage: Option<wgpu::BindGroup>,
    indirect: Option<IndirectMesh>,
    secondary: Vec<IndirectMesh>,
    index_count: u32,
    instance: wgpu::Buffer,
    model: glam::Mat4,
    max_scale: f32,
    view: MainView,
    meshlets: u32,
    vertex: [wgpu::Buffer; 2],
    indices: wgpu::Buffer,
    caster_bounds: Option<ShadowBounds>,
}

impl AsRef<MainView> for BoundMesh {
    fn as_ref(&self) -> &MainView {
        &self.view
    }
}

struct IndirectMesh {
    cull: wgpu::BindGroup,
    cull_uniform: wgpu::Buffer,
    draws: wgpu::Buffer,
}

/// One 1×1 texel used for the normal, ORM and emissive classes the cooked material leaves unset.
fn default_texel(device: &wgpu::Device, queue: &wgpu::Queue, texel: [u8; 4]) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cooked default texel"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &texel,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// Each level and stitch placement of a surface, with its level.
fn members<'a>(
    lod: &'a crate::MeshLod,
    stitches: &'a [crate::ground::Stitch],
) -> impl Iterator<Item = (usize, usize)> + 'a {
    lod.levels
        .iter()
        .enumerate()
        .map(|(level, &(index, _))| (level, index))
        .chain(
            stitches
                .iter()
                .map(|stitch| (stitch.level, stitch.placement)),
        )
}

/// The stitches of each surface, empty where the layout gives none.
fn layout_stitches(config: &crate::CookedConfig) -> Vec<Vec<crate::ground::Stitch>> {
    (0..config.mesh_lods.len())
        .map(|surface| {
            config
                .ground_layout
                .get(surface)
                .map_or_else(Vec::new, |layout| layout.stitches.clone())
        })
        .collect()
}

/// Whether secondary views cull meshlets on the GPU. Surfaces of any level count keep it:
/// only their finest level draws in a secondary view.
fn culls_secondary_views(downlevel: Option<wgpu::DownlevelFlags>, views: usize) -> bool {
    views != 0 && CookedDrawPath::select(downlevel) == CookedDrawPath::Indirect
}

/// The level of each placement that belongs to a selectable surface.
fn lod_membership(config: &crate::CookedConfig, placements: usize) -> Vec<Option<usize>> {
    let mut membership = vec![None; placements];
    for (lod, stitches) in config.mesh_lods.iter().zip(layout_stitches(config)) {
        for (level, index) in members(lod, &stitches) {
            membership[index] = Some(level);
        }
    }
    membership
}

/// Re-address each level from its placement to its bound rigid mesh.
fn bound_lods(lods: &[crate::MeshLod], slots: &[Option<usize>]) -> Vec<crate::MeshLod> {
    lods.iter()
        .map(|lod| {
            let mut lod = lod.clone();
            for (index, _) in &mut lod.levels {
                *index = slots[*index].expect("validated levels name rigid placements");
            }
            lod
        })
        .collect()
}

/// Re-address each stitch from its placement to its bound rigid mesh.
fn bound_stitches(
    config: &crate::CookedConfig,
    slots: &[Option<usize>],
) -> Vec<Vec<crate::ground::Stitch>> {
    let mut stitches = layout_stitches(config);
    for stitch in stitches.iter_mut().flatten() {
        stitch.placement =
            slots[stitch.placement].expect("validated stitches name rigid placements");
    }
    stitches
}

/// Model matrix and history flag of one placement.
pub(crate) const INSTANCE_BYTES: u64 = size_of::<crate::records::Instance>() as u64;

/// The ABI revision 2 material record of one placement: its base factor times the
/// cooked base-colour texture, its roughness and metalness, no emission, and its material
/// occlusion.
fn material_record(placement: &MeshPlacement) -> crate::records::Material {
    let mut record = occluded(neutral_material_record(&placement.material), placement);
    if placement.shades_detail() {
        record.surface[3] = placement.detail_relief_strength;
        // The cooked variant uses the reserved second flags lane for metres per repeat.
        record.flags[1] = placement.detail_metres_per_repeat.to_bits();
    }
    record
}

/// Flag bit 0 of `flags[0]`: the ORM slot holds an occlusion-only texture, whose green and
/// blue channels must not scale roughness and metalness.
pub(crate) const OCCLUSION_ONLY: u32 = 1;

/// `record` with the placement's material occlusion: the factor in `surface[0]`, and the
/// occlusion-only flag when it binds an occlusion texture. Other flags are kept.
fn occluded(
    mut record: crate::records::Material,
    placement: &MeshPlacement,
) -> crate::records::Material {
    record.surface[0] = placement.occlusion;
    record.transmission = [
        placement.transmission_colour[0],
        placement.transmission_colour[1],
        placement.transmission_colour[2],
        placement.transmission,
    ];
    if placement.occlusion_texture.is_some() {
        record.flags[0] |= OCCLUSION_ONLY;
    } else {
        record.flags[0] &= !OCCLUSION_ONLY;
    }
    record
}

/// A skinned placement's material record: its factors and material occlusion.
fn skin_material_record(placement: &crate::SkinnedPlacement) -> crate::records::Material {
    occluded(
        neutral_material_record(&placement.geometry.material),
        &placement.geometry,
    )
}

fn neutral_material_record(material: &CookedMaterial) -> crate::records::Material {
    crate::records::Material {
        base_rgba: material.base_colour,
        emissive_cutoff: [0.0; 4],
        surface: [1.0, material.roughness, material.metalness, 1.0],
        flags: [0; 4],
        textures: [0; 4],
        transmission: [1.0, 1.0, 1.0, 0.0],
    }
}

impl Pipelines {
    /// Pipelines for the scene surface and its cooked contribution.
    #[expect(
        clippy::too_many_lines,
        reason = "one-time generation pipeline assembly across mesh, skin, foliage and impostor layouts"
    )]
    pub(crate) fn new(
        surface: &SceneSurface<'_>,
        target: &mut Target,
        indexed_path: CookedDrawPath,
        config: &crate::CookedConfig,
        fallback: &mut Option<String>,
    ) -> Self {
        let device = surface.device;
        let cooked = cooked_source(&target.scene_source, surface.sun_optical_depth);
        let source = format!("{}\n{cooked}", target.scene_source);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cooked scene entries"),
            source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
        });
        let depth = |write| {
            Some(wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(write),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            })
        };
        let secondary_source = target.secondary_source.as_ref().map(|source| {
            let cooked = cooked_source(source, surface.sun_optical_depth);
            format!("{source}\n{cooked}")
        });
        let mut mesh = target.meshes(&module, secondary_source.as_deref());
        let mut stage_shadow = None;
        if config.draw_path == CookedDrawPath::MeshStages && fallback.is_none() {
            match crate::mesh_stages::prepare(surface, target, &source, config) {
                Ok(prepared) => {
                    mesh.receiver_stages = prepared.receiver;
                    target.stages = Some(prepared.layout);
                    mesh.stages = Some(prepared.forward);
                    stage_shadow = Some(prepared.shadow);
                }
                Err(reason) => *fallback = Some(reason),
            }
        }
        mesh.dry = target.dry_source.as_deref().map(|source| {
            let cooked = cooked_source(source, surface.sun_optical_depth);
            target.dry_mesh(&format!("{source}\n{cooked}"))
        });
        let volume_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cooked volume"),
            entries: &[
                binding::texture(
                    8,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D3,
                ),
                binding::sampler(
                    9,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::SamplerBindingType::Filtering,
                ),
                binding::uniform(10, wgpu::ShaderStages::VERTEX_FRAGMENT, 0),
            ],
        });
        let volume_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cooked volume"),
                bind_group_layouts: &[
                    Some(surface.view_layout),
                    Some(surface.light_layout),
                    Some(&volume_layout),
                ],
                immediate_size: 0,
            });
        let mut volume_targets = target.main.color_formats.clone();
        volume_targets[0]
            .as_mut()
            .expect("scene colour target")
            .blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let volume = config.volume.is_some().then(|| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("cooked volume"),
                layout: Some(&volume_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("cooked_volume_vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Front),
                    ..Default::default()
                },
                depth_stencil: depth(false),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("cooked_volume_fragment"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &volume_targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let cull = (indexed_path == CookedDrawPath::Indirect).then(|| {
            let cull_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("cooked meshlet cull"),
                entries: &[
                    binding::uniform(0, wgpu::ShaderStages::COMPUTE, 0),
                    binding::storage(1, wgpu::ShaderStages::COMPUTE, true, 0),
                    binding::storage(2, wgpu::ShaderStages::COMPUTE, true, 0),
                    binding::storage(3, wgpu::ShaderStages::COMPUTE, false, 0),
                    binding::storage(4, wgpu::ShaderStages::COMPUTE, false, 0),
                ],
            });
            let cull_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cooked meshlet cull"),
                source: wgpu::ShaderSource::Wgsl(crate::records::CULL_SHADER.into()),
            });
            let cull_pipeline_layout =
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("cooked meshlet cull"),
                    bind_group_layouts: &[Some(&cull_layout)],
                    immediate_size: 0,
                });
            let cull = device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some("cooked meshlet cull"),
                layout: Some(&cull_pipeline_layout),
                module: &cull_module,
                entry_point: Some("cull_meshlets"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            (cull, cull_layout)
        });
        let defaults = [
            [128, 128, 255, 255],
            [255, 255, 255, 255],
            [255, 255, 255, 255],
        ]
        .map(|texel| default_texel(device, surface.queue, texel));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cooked material"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let volume_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cooked volume"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let secondary_count = surface.secondary_surfaces.len();
        let secondary_cull = if culls_secondary_views(surface.downlevel, secondary_count) {
            SecondaryCull::new(surface, secondary_count)
        } else {
            None
        };
        let foliage_leases = foliage::lease_indices(config);
        let foliage = foliage_leases
            .iter()
            .any(Option::is_some)
            .then(|| foliage::Pipelines::new(surface, target, config));
        let impostor_leases = foliage::impostor_lease_indices(config);
        let impostor = (!impostor_leases.is_empty())
            .then(|| foliage::impostor::ImpostorPipelines::new(surface, target));
        Self {
            #[cfg(feature = "draw-probe")]
            probe: None,
            device: wgpu::Device::clone(device),
            queue: surface.queue.clone(),
            mesh,
            models: config
                .meshes
                .iter()
                .any(|placement| placement.own_materials && !placement.instanced)
                .then(|| Box::new(model::rigid(surface, target))),
            instances: config
                .instances
                .as_ref()
                .map(|list| list.stage(surface, target)),
            skin: (config.skinned.iter().any(|skin| !skin.geometry.instanced)).then(|| {
                let selection = config
                    .skinning
                    .resolve(&crate::SkinningCapabilities::from_surface(surface));
                crate::skin::draw::Pipelines::new(surface, target, &config.skinned, selection)
            }),
            #[cfg(target_os = "macos")]
            measure_skin: config.isolate_skin_draw,
            foliage,
            foliage_leases,
            impostor,
            impostor_leases,
            foliage_wind: config.foliage_wind.clone(),
            foliage_culling_bypassed: config.foliage_culling == crate::FoliageCulling::Bypassed,
            wetness: surface.wetness.cloned(),
            stage_layout: target.stages.clone(),
            stage_cull: config.mesh_stage_cull,
            indexed_path,
            secondary_shadows: surface
                .secondary_surfaces
                .iter()
                .map(|view| {
                    view.shadow
                        .as_ref()
                        .map(|shadow| shadow_pipeline(device, shadow))
                })
                .collect(),
            secondary_cull,
            stage_shadow,
            shadow: CasterTargets::new(surface, |shadow| shadow_pipeline(device, shadow)),
            volume,
            volume_layout: volume_layout.into_raw(),
            material_layout: surface.material_layout.clone(),
            rigid_material_layout: wgpu::BindGroupLayout::clone(&target.rigid_material),
            clock: Clock::new(device),
            scene_groups: scene_group::SceneGroups::new(surface, &defaults, &sampler),
            cull: cull.map(|(pipeline, layout)| (pipeline, layout.into_raw())),
            defaults,
            sampler,
            volume_sampler,
        }
    }

    /// End a main forward or ambient-receiver recording with a group of the scene's material
    /// layout at index 2, so later contributions on the scene's pipeline layout draw.
    pub(crate) fn end_scene_pass(&self, bound: &Bound, pass: &mut wgpu::RenderPass<'_>) {
        if bound.binds_material() {
            pass.set_bind_group(2, self.scene_groups.main(), &[]);
        }
    }

    /// End secondary view `index`'s recording with a group of that view's material layout.
    pub(crate) fn end_view_pass(
        &self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        index: usize,
    ) {
        if bound.binds_material()
            && let Some(group) = self.scene_groups.view(index)
        {
            pass.set_bind_group(2, group, &[]);
        }
    }

    /// Stage this frame's committed simulation seconds for every rigid material group.
    pub(crate) fn write_clock(&self, time: &thrum_render::contribution::EffectTime) {
        self.clock.write(&self.queue, time);
    }

    /// The clock bits staged for the frame being recorded or last submitted.
    #[cfg(feature = "draw-probe")]
    pub(crate) fn clock_bits(&self) -> u32 {
        self.clock.staged.get()
    }

    pub(crate) fn uses_mesh_stages(&self) -> bool {
        self.stage_layout.is_some()
    }

    #[cfg(feature = "draw-probe")]
    pub(crate) fn probe(&mut self, probe: Option<crate::draw_probe::Probe>) {
        self.probe = probe;
    }

    /// Draw cooked meshes (and active foliage forward variants) with a promoted replacement from now on.
    pub(crate) fn install_mesh(&mut self, mesh: MeshPipelines) {
        if let (Some(foliage), Some(replacement)) = (&mut self.foliage, mesh.foliage.clone()) {
            foliage.install_forward(replacement);
        }
        self.mesh = mesh;
    }

    fn buffer(&self, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn material_resources(
        &self,
        texture: &crate::load::GpuTexture,
        record: &crate::records::Material,
    ) -> (wgpu::Buffer, wgpu::TextureView) {
        let base = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let material_buffer = self.buffer(
            "cooked material",
            thrum_render::abi::MATERIAL_BYTES as u64,
            wgpu::BufferUsages::STORAGE,
        );
        self.queue
            .write_buffer(&material_buffer, 0, bytemuck::bytes_of(record));
        (material_buffer, base)
    }

    fn material_entries<'a>(
        &'a self,
        material_buffer: &'a wgpu::Buffer,
        base: &'a wgpu::TextureView,
        normal: &'a wgpu::TextureView,
        orm: Option<&'a wgpu::TextureView>,
    ) -> [wgpu::BindGroupEntry<'a>; 6] {
        [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: material_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(base),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(normal),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(orm.unwrap_or(&self.defaults[1])),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&self.defaults[2]),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }

    /// Bind a resident set's resources for this surface.
    #[expect(
        clippy::too_many_lines,
        reason = "binds all resident mesh, foliage, impostor, skin and volume views in one pass"
    )]
    pub(crate) fn bind(&self, set: &ResidentSet, config: &crate::CookedConfig) -> Bound {
        let placements = &config.meshes;
        let volume = config.volume.as_ref();
        let lods = &config.mesh_lods;
        let skinned = &config.skinned;
        let visible = self
            .cull
            .as_ref()
            .filter(|_| {
                set.meshes
                    .iter()
                    .zip(placements)
                    .any(|(placed, placement)| {
                        let mesh = &placed.mesh;
                        placement.foliage.is_none()
                            && !placement.instanced
                            && mesh.ranges.is_some()
                            && (self.stage_layout.is_none()
                                || placement.own_materials
                                || mesh.mesh_stage_streams.is_none())
                    })
            })
            .map(|_| {
                self.buffer(
                    "cooked visible meshlets",
                    4,
                    wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                )
            });
        let mut foliage = Vec::new();
        let mut shadow_bounds: Option<ShadowBounds> = None;
        let membership = lod_membership(config, placements.len());
        let secondary_cull = self
            .secondary_cull
            .as_ref()
            .filter(|cull| cull.admits(set, &membership));
        // Foliage placements bind to batches, so bound mesh indices skip them.
        let mut slots = vec![None; placements.len()];
        let mut bound_meshes = 0_usize;
        let meshes = set
            .meshes
            .iter()
            .zip(placements)
            .enumerate()
            .filter(|(_, (_, placement))| !placement.instanced)
            .filter_map(|(placement_index, (placed, placement))| {
                let level = membership[placement_index];
                let mesh = &placed.mesh;
                let (look, material_bytes, reflection_colour) = match &placed.look {
                    ResidentLook::Model(resident) => {
                        let (parts, bytes) = self.bind_model(
                            placement,
                            resident,
                            &self.rigid_material_layout,
                            Some(&self.clock.entry()),
                        );
                        if let Some(models) = &self.models {
                            models.prepare(&parts);
                        }
                        let mean = model::reflection_colour(placement, resident);
                        (Look::Model(parts), bytes, mean)
                    }
                    ResidentLook::Named {
                        base_colour,
                        detail,
                        occlusion,
                    } => {
                        let (material_buffer, base) =
                            self.material_resources(base_colour, &material_record(placement));
                        let normal = detail
                            .as_ref()
                            .map_or(&self.defaults[0], |detail| &detail.array_view);
                        let orm = occlusion.as_ref().map(|occlusion| &occlusion.array_view);
                        let material = self.material_entries(&material_buffer, &base, normal, orm);
                        if let Some(lease) = self.foliage_leases[placement_index] {
                            let mask = &set.leased[lease].3.view;
                            let batch = self.foliage.as_ref().expect("foliage pipelines").bind(
                                self,
                                placement,
                                mesh,
                                &material,
                                [mask, &base_colour.view],
                                &config.foliage_colours,
                            );
                            if let Some(bounds) = batch.caster_bounds() {
                                shadow_bounds =
                                    Some(shadow_bounds.map_or(bounds, |old| old.union(bounds)));
                            }
                            foliage.push(batch.with_source(placement_index));
                            return None;
                        }
                        let mut material = Vec::from(material);
                        material.push(self.clock.entry());
                        let material = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("cooked material"),
                            layout: &self.rigid_material_layout,
                            entries: &material,
                        });
                        let mean =
                            glam::Vec3::from(base_colour.mean_linear_rgb.unwrap_or([1.0; 3]));
                        let [red, green, blue, _] = placement.material.base_colour;
                        (
                            Look::Named(material),
                            material_buffer.size(),
                            (glam::vec3(red, green, blue) * mean).to_array(),
                        )
                    }
                };
                let model = crate::placement::placed_model(placement, &mesh.rest_points);
                let (scale, _, _) = model.to_scale_rotation_translation();
                let max_scale = scale.abs().max_element();
                let layout = self
                    .stage_layout
                    .as_ref()
                    .filter(|_| !placement.own_materials)
                    .zip(mesh.mesh_stage_streams.as_ref());
                let instance = self.buffer(
                    "cooked instance",
                    INSTANCE_BYTES,
                    wgpu::BufferUsages::VERTEX
                        | if layout.is_some() {
                            wgpu::BufferUsages::UNIFORM
                        } else {
                            wgpu::BufferUsages::empty()
                        },
                );
                // History flag (byte 64) starts at zero: the first submitted frame has no history.
                self.queue.write_buffer(
                    &instance,
                    0,
                    bytemuck::bytes_of(&crate::records::Instance {
                        model: model.to_cols_array_2d(),
                        history: self.instance_draw(
                            layout.is_some(),
                            mesh.meshlet_count,
                            false,
                            max_scale,
                        ),
                    }),
                );
                let indirect = self
                    .cull
                    .as_ref()
                    .zip(visible.as_ref())
                    .filter(|_| layout.is_none() && mesh.ranges.is_some())
                    .map(|((_, layout), visible)| self.bind_cull(mesh, layout, 4, visible));
                let stage = layout.map(|(layout, streams)| {
                    layout.bind(
                        &self.device,
                        [
                            &instance,
                            mesh.bounds
                                .as_ref()
                                .expect("mesh stage loader stages meshlet bounds"),
                            &mesh.positions,
                            &mesh.attributes,
                            &streams[0],
                            &streams[1],
                            &streams[2],
                        ],
                    )
                });
                let auxiliary = level.is_none_or(|level| level == 0);
                // Coarse levels draw in the main view only, so they cull for no other view.
                let secondary = secondary_cull
                    .filter(|_| auxiliary)
                    .into_iter()
                    .flat_map(|cull| {
                        cull.records
                            .iter()
                            .map(|record| self.bind_cull(mesh, &cull.layout, 5, record))
                    })
                    .collect();
                let view_bounds = mesh
                    .caster_box
                    .and_then(|(min, max)| world_box(model, min, max));
                let caster_bounds = if placement.casts_shadows
                    && self.shadow.any()
                    && mesh.index_count != 0
                    && let Some((low, high)) = view_bounds
                    && let Some(bounds) = ShadowBounds::new(low.to_array(), high.to_array())
                {
                    shadow_bounds = Some(shadow_bounds.map_or(bounds, |all| all.union(bounds)));
                    Some(bounds)
                } else {
                    None
                };
                slots[placement_index] = Some(bound_meshes);
                bound_meshes += 1;
                let attributes = mesh.attributes_for(look.model().is_some());
                Some(BoundMesh {
                    ray_mesh: mesh.ray_mesh.as_ref().map(|mesh| mesh.blas.clone()),
                    ray_normals: mesh.ray_mesh.as_ref().and_then(|mesh| mesh.normals.clone()),
                    reflection_colour,
                    ray_mask: if placement.casts_shadows { 0b11 } else { 0b10 },
                    #[cfg(feature = "draw-probe")]
                    probe: self.probe.as_ref().and_then(|probe| {
                        probe.bind(&self.device, &self.queue, placement_index, mesh.index_count)
                    }),
                    look,
                    material_bytes,
                    stage,
                    indirect,
                    secondary,
                    index_count: mesh.index_count,
                    instance,
                    model,
                    max_scale,
                    view: MainView::new(level, mesh.index_count, view_bounds),
                    meshlets: mesh.meshlet_count,
                    vertex: [mesh.positions.clone(), attributes.clone()],
                    indices: mesh.indices.clone(),
                    caster_bounds,
                })
            })
            .collect();
        let volume = set
            .volume
            .as_ref()
            .zip(volume)
            .map(|((_, texture), placement)| self.bind_volume(texture, placement));
        let bind_start = Instant::now();
        let (mut impostors, resident_atlas_bytes) =
            self.bind_impostors(set, config, &foliage, &mut shadow_bounds);
        let tiers = foliage::Tiers::bind(&mut foliage, &mut impostors);
        let gpu_instance_buffer_bytes: u64 = foliage
            .iter()
            .map(foliage::Batch::gpu_instance_buffer_bytes)
            .sum::<u64>()
            + impostors
                .iter()
                .map(foliage::impostor::BoundImpostorBatch::gpu_instance_buffer_bytes)
                .sum::<u64>();
        let prepared_bytes: u64 = foliage
            .iter()
            .map(foliage::Batch::prepared_bytes)
            .sum::<u64>()
            + impostors
                .iter()
                .map(foliage::impostor::BoundImpostorBatch::prepared_bytes)
                .sum::<u64>();
        let index_bytes: u64 = foliage.iter().map(foliage::Batch::index_bytes).sum::<u64>()
            + impostors
                .iter()
                .map(foliage::impostor::BoundImpostorBatch::index_bytes)
                .sum::<u64>();
        let foliage_staging = Cell::new(crate::FoliageStagingStats {
            bind_cpu_ns: u64::try_from(bind_start.elapsed().as_nanos()).unwrap_or(u64::MAX),
            prepared_bytes,
            colour_bytes: config.foliage_colours.bytes(),
            index_bytes,
            gpu_instance_buffer_bytes,
            ..Default::default()
        });
        Bound {
            skins: self.bind_skins(set, skinned),
            instances: self
                .instances
                .as_ref()
                .zip(config.instances.as_ref())
                .map(|(stage, list)| stage.bind(self, set, list)),
            meshes,
            lods: bound_lods(lods, &slots),
            stitches: bound_stitches(config, &slots),
            ground_lods: lods.clone(),
            ground_layout: config.ground_layout.clone(),
            ground_generation: (set.generation, vec![set.generation; lods.len()]),
            slots,
            ground: RefCell::default(),
            foliage,
            impostors,
            tiers,
            foliage_staging,
            resident_atlas_bytes,
            shadow_bounds,
            volume,
            visible,
            continued: Cell::new(false),
        }
    }

    fn bind_impostors(
        &self,
        set: &ResidentSet,
        config: &crate::CookedConfig,
        geometry: &[foliage::Batch],
        shadow_bounds: &mut Option<ShadowBounds>,
    ) -> (Vec<foliage::impostor::BoundImpostorBatch>, u64) {
        let mut impostors = Vec::new();
        let mut resident_atlas_bytes = 0_u64;
        let Some(impostor_pipelines) = &self.impostor else {
            return (impostors, resident_atlas_bytes);
        };
        let mut counted_leases = std::collections::BTreeSet::new();
        for (batch_cfg, &(colour_lease, data_lease)) in
            config.crown_impostors.iter().zip(&self.impostor_leases)
        {
            if counted_leases.insert(colour_lease) {
                resident_atlas_bytes += set.leased[colour_lease].3.bytes;
            }
            if counted_leases.insert(data_lease) {
                resident_atlas_bytes += set.leased[data_lease].3.bytes;
            }
            let material_buffer = self.buffer(
                "crown impostor material",
                size_of::<crate::records::Material>() as u64,
                wgpu::BufferUsages::STORAGE,
            );
            let record = neutral_material_record(&CookedMaterial {
                base_colour: batch_cfg.colour_factor,
                roughness: batch_cfg.roughness,
                metalness: 0.0,
            });
            self.queue
                .write_buffer(&material_buffer, 0, bytemuck::bytes_of(&record));
            let material =
                self.material_entries(&material_buffer, &self.defaults[1], &self.defaults[0], None);
            let bound_impostor = impostor_pipelines.bind(
                self,
                batch_cfg,
                &set.leased[colour_lease].3.view,
                &set.leased[data_lease].3.view,
                &material,
                &config.foliage_colours,
            );
            if let Some(bounds) = bound_impostor.caster_bounds() {
                *shadow_bounds = Some(shadow_bounds.map_or(bounds, |old| old.union(bounds)));
            }
            impostors.push(bound_impostor);
        }
        foliage::impostor::pair_coarse_casters(geometry, &impostors);
        (impostors, resident_atlas_bytes)
    }

    fn bind_skins(
        &self,
        set: &ResidentSet,
        skinned: &[crate::SkinnedPlacement],
    ) -> Vec<crate::skin::draw::Instance> {
        self.skin.as_ref().map_or_else(Vec::new, |pipelines| {
            let mut instances: Vec<_> = set
                .skins
                .iter()
                .zip(skinned)
                .filter(|(_, placement)| !placement.geometry.instanced)
                .map(|(placed, placement)| {
                    let look = match &placed.look {
                        ResidentLook::Model(resident) => {
                            let (parts, _) = self.bind_model(
                                &placement.geometry,
                                resident,
                                &self.material_layout,
                                None,
                            );
                            pipelines.prepare_models(&parts, placement.tiers);
                            Look::Model(parts)
                        }
                        ResidentLook::Named {
                            base_colour,
                            detail,
                            occlusion,
                        } => {
                            let normal = detail
                                .as_ref()
                                .map_or(&self.defaults[0], |detail| &detail.array_view);
                            let orm = occlusion.as_ref().map(|occlusion| &occlusion.array_view);
                            let (material, _) = self.bind_material_record(
                                base_colour,
                                normal,
                                orm,
                                &skin_material_record(placement),
                            );
                            Look::Named(material)
                        }
                    };
                    crate::skin::draw::Instance::new(
                        &self.device,
                        pipelines,
                        std::sync::Arc::clone(&placed.skin),
                        placement.clone(),
                        look,
                    )
                })
                .collect();
            crate::skin::draw::far::bind(&self.device, &self.queue, pipelines, &mut instances);
            instances
        })
    }

    fn bind_material_record(
        &self,
        texture: &crate::load::GpuTexture,
        normal: &wgpu::TextureView,
        orm: Option<&wgpu::TextureView>,
        record: &crate::records::Material,
    ) -> (wgpu::BindGroup, wgpu::Buffer) {
        let (material_buffer, base) = self.material_resources(texture, record);
        let material = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cooked material"),
            layout: &self.material_layout,
            entries: &self.material_entries(&material_buffer, &base, normal, orm),
        });
        (material, material_buffer)
    }

    pub(crate) fn sample_skins(
        &self,
        bound: &Bound,
        frame: &ContributionFrame,
        views: &[thrum_render::contribution::SecondaryViewFrame],
    ) -> crate::AnimationStats {
        if bound.skins.is_empty() {
            return crate::AnimationStats::default();
        }
        #[cfg(target_os = "macos")]
        let start = self
            .measure_skin
            .then(cpu_time::ThreadTime::try_now)
            .and_then(Result::ok);
        let mut stats = crate::AnimationStats::default();
        let casters = self.shadow.any() || views.iter().any(|view| view.shadow_count != 0);
        for skin in &bound.skins {
            let before = thrum_animation::loop_poses_evaluated();
            let bytes = stats.palette_bytes;
            skin.sample(&self.queue, frame, views, casters, &mut stats);
            if skin.far.get().is_some() {
                stats.far_poses += thrum_animation::loop_poses_evaluated() - before;
                stats.far_palette_bytes += stats.palette_bytes - bytes;
            }
        }
        if let Some(skin) = &self.skin {
            let selection = skin.selection();
            stats.skinning_path = Some(selection.path);
            stats.skinning_fallback = selection.reason;
            skin.stage_far(
                &self.device,
                &self.queue,
                &bound.skins,
                frame,
                views,
                &mut stats,
            );
        }
        #[cfg(target_os = "macos")]
        if let Some(elapsed) = start.and_then(|clock| clock.try_elapsed().ok()) {
            stats.cpu_time = elapsed;
        }
        stats
    }

    pub(crate) fn draws_dry(&self) -> bool {
        self.wetness.as_ref().is_some_and(|field| !field.active())
    }

    fn instance_draw(&self, stages: bool, count: u32, history: bool, scale: f32) -> [u32; 4] {
        // The first word is also the indexed vertex history attribute.
        if stages {
            [
                u32::from(history),
                count,
                u32::from(self.stage_cull),
                scale.to_bits(),
            ]
        } else {
            [u32::from(history), 0, 0, 0]
        }
    }

    fn bind_cull(
        &self,
        mesh: &crate::load::GpuMesh,
        layout: &wgpu::BindGroupLayout,
        extra_binding: u32,
        extra: &wgpu::Buffer,
    ) -> IndirectMesh {
        let cull_uniform = self.buffer(
            "cooked cull",
            CULL_BYTES as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let draws = self.buffer(
            "cooked meshlet draws",
            u64::from(mesh.meshlet_count.max(1)) * DRAW_ARGS_BYTES,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT,
        );
        let inputs = [
            &cull_uniform,
            mesh.bounds
                .as_ref()
                .expect("indirect loader stages meshlet bounds"),
            mesh.ranges
                .as_ref()
                .expect("indirect loader stages meshlet ranges"),
            &draws,
            extra,
        ];
        let bindings = [0, 1, 2, 3, extra_binding];
        let entries: [_; 5] = std::array::from_fn(|i| wgpu::BindGroupEntry {
            binding: bindings[i],
            resource: inputs[i].as_entire_binding(),
        });
        let cull = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cooked meshlet cull"),
            layout,
            entries: &entries,
        });
        IndirectMesh {
            cull,
            cull_uniform,
            draws,
        }
    }

    fn bind_volume(
        &self,
        texture: &crate::load::GpuTexture,
        placement: &VolumePlacement,
    ) -> (wgpu::BindGroup, wgpu::Buffer) {
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = self.buffer(
            "cooked volume",
            VOLUME_BYTES as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let model = glam::Mat4::from_cols_array_2d(&placement.transform);
        let record = crate::records::CookedVolume {
            model: model.to_cols_array_2d(),
            inverse_model: model.inverse().to_cols_array_2d(),
            params: [
                placement.extinction,
                placement.steps as f32,
                placement.light_steps as f32,
                0.0,
            ],
        };
        self.queue
            .write_buffer(&uniform, 0, bytemuck::bytes_of(&record));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cooked volume"),
            layout: &self.volume_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::Sampler(&self.volume_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        (group, uniform)
    }

    /// History derives only from committed state, on both draw paths. Queue writes from a
    /// discarded recording are overwritten from that state by the next recording.
    pub(crate) fn stage_foliage(
        &self,
        bound: &Bound,
        frame: &ContributionFrame,
        encoder: &mut wgpu::CommandEncoder,
        reference_height_px: f32,
    ) {
        let start = Instant::now();
        let prev = bound.foliage_staging.get();
        let mut stats = crate::FoliageStagingStats {
            bind_cpu_ns: prev.bind_cpu_ns,
            prepared_bytes: prev.prepared_bytes,
            colour_bytes: prev.colour_bytes,
            index_bytes: prev.index_bytes,
            peak_scratch_bytes: prev.peak_scratch_bytes,
            gpu_instance_buffer_bytes: prev.gpu_instance_buffer_bytes,
            ..Default::default()
        };
        let live_wind = self.foliage_wind.as_ref().map(crate::FoliageWind::get);
        let bypass = self.foliage_culling_bypassed;
        bound
            .tiers
            .project_main(frame, reference_height_px, &mut stats);
        bound.tiers.with_main(|tiers| {
            for batch in &bound.foliage {
                batch.stage(&self.queue, frame, tiers, live_wind, bypass, &mut stats);
            }
            for batch in &bound.impostors {
                batch.stage(&self.queue, frame, tiers, live_wind, bypass, &mut stats);
            }
        });
        stats.staging_cpu_ns = stats
            .staging_cpu_ns
            .saturating_add(u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX));
        bound.foliage_staging.set(stats);
        if let Some(pipelines) = &self.foliage {
            pipelines.stage_coverage(
                encoder,
                frame.render_extent,
                bound.foliage.iter().any(foliage::Batch::visible),
            );
        }
        if let Some(impostor) = &self.impostor {
            impostor.sun_draws.set(0);
        }
    }

    pub(crate) fn stage_secondary_foliage(
        &self,
        bound: &Bound,
        views: &[thrum_render::contribution::SecondaryViewFrame],
        reference_height_px: f32,
    ) {
        let start = Instant::now();
        let mut stats = bound.foliage_staging.get();
        let live_wind = self.foliage_wind.as_ref().map(crate::FoliageWind::get);
        let bypass = self.foliage_culling_bypassed;
        bound
            .tiers
            .project_secondary(views, reference_height_px, &mut stats);
        bound.tiers.with_secondary(|tiers| {
            for batch in &bound.foliage {
                batch.stage_secondary(&self.queue, views, tiers, live_wind, bypass, &mut stats);
            }
            for batch in &bound.impostors {
                batch.stage_secondary(&self.queue, views, tiers, live_wind, bypass, &mut stats);
            }
        });
        stats.staging_cpu_ns = stats
            .staging_cpu_ns
            .saturating_add(u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX));
        bound.foliage_staging.set(stats);
    }

    pub(crate) fn foliage_observation(
        &self,
        bound: &Bound,
    ) -> Option<(crate::FoliageDraws, Option<crate::FoliageCoverage>)> {
        if self.foliage.is_none() && self.impostor.is_none() {
            return None;
        }
        let geom_sun = self.foliage.as_ref().map_or(0, |p| p.sun_draws.get());
        let imp_sun = self.impostor.as_ref().map_or(0, |p| p.sun_draws.get());
        let mut draws = crate::FoliageDraws {
            sun: geom_sun + imp_sun,
            impostor_sun: imp_sun,
            resident_atlas_bytes: bound.resident_atlas_bytes,
            reference_height_px: bound.tiers.reference_height_px(),
            staging: bound.foliage_staging.get(),
            ..Default::default()
        };
        for batch in &bound.foliage {
            batch.count(&mut draws);
        }
        for (source, batch) in bound.impostors.iter().enumerate() {
            batch.count(&mut draws, source);
        }
        let coverage = self
            .foliage
            .as_ref()
            .and_then(foliage::Pipelines::coverage_observation);
        Some((draws, coverage))
    }

    pub(crate) fn history(&self, bound: &Bound, frame: &ContributionFrame) -> (bool, u64) {
        let continued = bound.continued.get() && !frame.history_reset;
        let mut all = continued;
        let mut lod_upload_bytes = 0;
        for mesh in &bound.meshes {
            let valid = mesh.view.history_valid(continued);
            if mesh.view.visible.get() {
                all &= valid;
            }
            if mesh.view.history.get() != valid {
                self.queue.write_buffer(
                    &mesh.instance,
                    0,
                    bytemuck::bytes_of(&crate::records::Instance {
                        model: mesh.model.to_cols_array_2d(),
                        history: self.instance_draw(
                            mesh.stage.is_some(),
                            mesh.meshlets,
                            valid,
                            mesh.max_scale,
                        ),
                    }),
                );
                mesh.view.history.set(valid);
                if mesh.view.lod {
                    lod_upload_bytes += INSTANCE_BYTES;
                }
            }
        }
        (all, lod_upload_bytes)
    }

    /// Record the unchanged meshlet cull on the indirect path only, returning its dispatches.
    pub(crate) fn cull(
        &self,
        bound: &Bound,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) -> usize {
        let Some((pipeline, _)) = &self.cull else {
            return 0;
        };
        if !bound.culls_main() {
            return 0;
        }
        pass.set_pipeline(pipeline);
        // A placement outside the main view writes no cull record and dispatches nothing.
        let mut dispatches = 0;
        for (mesh, indirect) in bound.main_culled() {
            self.cull_mesh(pass, mesh, indirect, frame.view_proj, frame.camera);
            dispatches += 1;
        }
        dispatches
    }

    fn cull_mesh(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        mesh: &BoundMesh,
        indirect: &IndirectMesh,
        view_proj: [[f32; 4]; 4],
        [x, y, z]: [f32; 3],
    ) {
        if mesh.meshlets == 0 {
            return;
        }
        let record = crate::records::Cull {
            view_proj,
            model: mesh.model.to_cols_array_2d(),
            camera_scale: [x, y, z, mesh.max_scale],
            counts: [mesh.meshlets, 0, 0, 0],
        };
        self.queue
            .write_buffer(&indirect.cull_uniform, 0, bytemuck::bytes_of(&record));
        pass.set_bind_group(0, &indirect.cull, &[]);
        pass.dispatch_workgroups(mesh.meshlets.div_ceil(64), 1, 1);
    }

    #[cfg(feature = "draw-probe")]
    pub(crate) fn draw_residency(
        &self,
        bound: &Bound,
        set: &ResidentSet,
        readback: Option<&wgpu::Buffer>,
    ) -> crate::draw_probe::DrawResidency {
        let mut sizes = bound.draw_residency();
        sizes.cull_uniforms += self
            .secondary_cull
            .iter()
            .flat_map(|cull| &cull.records)
            .map(wgpu::Buffer::size)
            .sum::<u64>();
        sizes.visibility += readback.map_or(0, wgpu::Buffer::size);
        // The same resolved lease indices the foliage and crown batches were bound with.
        let foliage_masks = self
            .foliage_leases
            .iter()
            .take(set.meshes.len())
            .flatten()
            .copied();
        let crown_atlases = self
            .impostor
            .iter()
            .flat_map(|_| &self.impostor_leases)
            .flat_map(|&(colour, data)| [colour, data]);
        let textures = self
            .defaults
            .iter()
            .map(wgpu::TextureView::texture)
            .chain(
                set.meshes
                    .iter()
                    .flat_map(|placed| placed.look.textures())
                    .map(|texture| &texture.texture),
            )
            .chain(
                foliage_masks
                    .chain(crown_atlases)
                    .map(|lease| &set.leased[lease].3.texture),
            )
            .chain(set.volume.iter().map(|(_, volume)| &volume.texture))
            .chain(
                set.skins
                    .iter()
                    .flat_map(|placed| placed.look.textures())
                    .map(|texture| &texture.texture),
            )
            .chain(
                set.row_base_colours
                    .iter()
                    .flatten()
                    .map(|row| &row.texture.texture),
            );
        sizes.sampled_textures = crate::sampled_bytes::distinct_bytes(textures, |texture| {
            crate::sampled_bytes::texture_bytes(texture)
        });
        sizes
    }

    pub(crate) fn draw_shadow(
        &self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        plant_view: Option<SecondaryShadowCascade>,
    ) -> usize {
        let rigid = self.draw_casters(bound, pass, None, plant_view);
        rigid
            + self.foliage.as_ref().map_or(0, |pipeline| {
                bound
                    .foliage
                    .iter()
                    .filter(|batch| {
                        (self.foliage_culling_bypassed || batch.in_caster_view(plant_view))
                            && pipeline.shadow(batch, pass, plant_view)
                    })
                    .count()
            })
            + self.impostor.as_ref().map_or(0, |pipeline| {
                bound
                    .impostors
                    .iter()
                    .filter(|batch| {
                        pipeline.draw_shadow(
                            batch,
                            pass,
                            None,
                            if self.foliage_culling_bypassed {
                                None
                            } else {
                                plant_view
                            },
                        )
                    })
                    .count()
            })
    }

    /// Draw the rigid casters one face of the cube round a lamp may see. Plants let lamps through:
    /// forty faces of leaves would cost more than the shade they give a street is worth.
    pub(crate) fn draw_lamp_shadow(
        &self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        face: SecondaryShadowCascade,
    ) {
        self.draw_casters(bound, pass, None, Some(face));
    }

    /// Draw rigid casters in the main scene's Sun pass, or in that of secondary view `index`.
    fn draw_casters(
        &self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        index: Option<usize>,
        cascade: Option<SecondaryShadowCascade>,
    ) -> usize {
        let (pipeline, stage_pipeline) = match index {
            None => (
                self.shadow.get(cascade.as_ref()),
                self.stage_shadow
                    .as_ref()
                    .and_then(|stages| stages.get(cascade.as_ref())),
            ),
            Some(index) => (self.secondary_shadows[index].as_ref(), None),
        };
        let Some(pipeline) = pipeline else { return 0 };
        let casts = |mesh: &BoundMesh| {
            mesh.view.auxiliary
                && mesh
                    .caster_bounds
                    .is_some_and(|bounds| cascade.is_none_or(|cascade| cascade.overlaps(bounds)))
        };
        // Camera meshlet culling cannot determine visibility from the Sun.
        let view = self
            .models
            .as_ref()
            .map(|models| models.caster(index, cascade.as_ref(), pipeline));
        let mut draws = bound.draw_models(pass, view, casts, |_| None);
        let mut stages = None;
        for mesh in bound
            .meshes
            .iter()
            .filter(|mesh| mesh.look.named().is_some() && casts(mesh))
        {
            draws += 1;
            let stage = mesh.stage.as_ref().zip(stage_pipeline);
            if stages != Some(stage.is_some()) {
                pass.set_pipeline(stage.map_or(pipeline, |(_, pipeline)| pipeline));
                stages = Some(stage.is_some());
            }
            if let Some((group, _)) = stage {
                crate::mesh_stages::draw(pass, group, mesh.meshlets, 0);
                continue;
            }
            pass.set_vertex_buffer(0, mesh.vertex[0].slice(..));
            pass.set_vertex_buffer(1, mesh.instance.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
        draws
    }

    /// Draw meshes with the scene's fragment (through `mesh` when a replacement is drawn this
    /// frame), then the volume. Scene groups 0, 1 and 3 are bound.
    pub(crate) fn draw(
        &self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        mesh: Option<&MeshPipelines>,
        view_offset: u32,
        draw_skinned: bool,
    ) -> usize {
        let pipelines = mesh.unwrap_or(&self.mesh);
        let (main, stages) = pipelines
            .dry
            .as_ref()
            .filter(|_| self.wetness.as_ref().is_some_and(|field| !field.active()))
            .map_or((&pipelines.main, pipelines.stages.as_ref()), |dry| {
                (&dry.main, dry.stages.as_ref())
            });
        Self::draw_meshes(bound, pass, main, stages, view_offset);
        self.draw_visible_models(bound, pass, |models| Some(models.forward(self.draws_dry())));
        let mut skin_draws = 0;
        if draw_skinned && let Some(skin) = &self.skin {
            skin_draws = skin.draw(&bound.skins, pass, self.draws_dry());
        }
        if let (Some((group, _)), Some(pipeline)) = (&bound.volume, &self.volume) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(2, group, &[]);
            pass.draw(0..36, 0..1);
        }
        if let Some(pipeline) = &self.foliage {
            let foliage_override = mesh.and_then(|m| m.foliage.as_ref());
            for batch in &bound.foliage {
                pipeline.draw(batch, pass, foliage_override);
            }
            for batch in &bound.foliage {
                pipeline.draw_coverage(batch, pass);
            }
        }
        if let Some(impostor) = &self.impostor {
            for batch in &bound.impostors {
                impostor.draw(batch, pass);
            }
        }
        skin_draws
    }

    pub(crate) fn draw_ambient_receivers(
        &self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        mesh: Option<&MeshPipelines>,
        view_offset: u32,
    ) {
        let pipelines = mesh.unwrap_or(&self.mesh);
        if let Some(receiver) = &pipelines.receiver {
            Self::draw_meshes(
                bound,
                pass,
                receiver,
                pipelines.receiver_stages.as_ref(),
                view_offset,
            );
        }
        self.draw_visible_models(bound, pass, ModelPipelines::receiver);
    }

    /// Draw the models the main view admits.
    fn draw_visible_models<'a>(
        &'a self,
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        view: impl FnOnce(&'a ModelPipelines) -> Option<ModelPass<'a>>,
    ) {
        let visible = |mesh: &BoundMesh| mesh.view.visible.get();
        bound.draw_models(
            pass,
            self.models.as_deref().and_then(view),
            visible,
            |mesh| mesh.indirect.as_ref(),
        );
    }

    fn draw_meshes(
        bound: &Bound,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &thrum_render::runtime::RenderPipeline,
        stage_pipeline: Option<&thrum_render::runtime::RenderPipeline>,
        view_offset: u32,
    ) {
        let mut stages = None;
        for mesh in bound.meshes.iter().filter(|mesh| mesh.view.visible.get()) {
            let Some(material) = mesh.look.named() else {
                continue;
            };
            let stage = mesh.stage.as_ref().zip(stage_pipeline);
            if stages != Some(stage.is_some()) {
                pass.set_pipeline(stage.map_or(pipeline, |(_, pipeline)| pipeline));
                stages = Some(stage.is_some());
            }
            if let Some((group, _)) = stage {
                pass.set_bind_group(2, material, &[]);
                crate::mesh_stages::draw(pass, group, mesh.meshlets, view_offset);
                continue;
            }
            mesh.bind_draw(pass, material);
            #[cfg(feature = "draw-probe")]
            if let Some(probe) = &mesh.probe {
                probe.draw(pass);
                continue;
            }
            mesh.draw(pass, mesh.indirect.as_ref());
        }
    }
}

impl BoundMesh {
    fn bind_draw(&self, pass: &mut wgpu::RenderPass<'_>, material: &wgpu::BindGroup) {
        pass.set_bind_group(2, material, &[]);
        pass.set_vertex_buffer(0, self.vertex[0].slice(..));
        pass.set_vertex_buffer(1, self.vertex[1].slice(..));
        pass.set_vertex_buffer(2, self.instance.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, indirect: Option<&IndirectMesh>) {
        if let Some(indirect) = indirect {
            pass.multi_draw_indexed_indirect(&indirect.draws, 0, self.meshlets);
        } else {
            pass.draw_indexed(0..self.index_count, 0, 0..1);
        }
    }
}

fn world_caster_bounds(
    model: glam::Mat4,
    min: glam::Vec3,
    max: glam::Vec3,
) -> Option<ShadowBounds> {
    let (low, high) = world_box(model, min, max)?;
    ShadowBounds::new(low.to_array(), high.to_array())
}

/// World-space axis-aligned box of a placed local box, or `None` if a corner is not finite.
pub(crate) fn world_box(
    model: glam::Mat4,
    min: glam::Vec3,
    max: glam::Vec3,
) -> Option<(glam::Vec3, glam::Vec3)> {
    let mut low = glam::Vec3::splat(f32::INFINITY);
    let mut high = glam::Vec3::splat(f32::NEG_INFINITY);
    for corner in 0..8 {
        let local = glam::Vec3::new(
            if corner & 1 == 0 { min.x } else { max.x },
            if corner & 2 == 0 { min.y } else { max.y },
            if corner & 4 == 0 { min.z } else { max.z },
        );
        let world = model.transform_point3(local);
        if !world.is_finite() {
            return None;
        }
        low = low.min(world);
        high = high.max(world);
    }
    Some((low, high))
}

fn shadow_pipeline(
    device: &thrum_render::runtime::DeviceSite,
    surface: &SceneShadowSurface<'_>,
) -> thrum_render::runtime::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cooked Sun casters"),
        bind_group_layouts: &[Some(surface.view_layout)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cooked Sun casters"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("cooked Sun casters"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4],
                }),
            ],
        },
        primitive: caster_primitive(surface),
        depth_stencil: Some(caster_depth(surface)),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn caster_primitive(surface: &SceneShadowSurface<'_>) -> wgpu::PrimitiveState {
    // At low Sun the terrain's Sun-facing faces are grazing slivers. The
    // faces aimed away from the Sun must also rasterize to close the caster.
    wgpu::PrimitiveState {
        cull_mode: None,
        unclipped_depth: surface.unclipped_depth,
        ..Default::default()
    }
}

pub(crate) fn caster_depth(surface: &SceneShadowSurface<'_>) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: surface.depth_format,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Greater),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

pub(crate) fn cooked_vertex_source(scene: &str) -> String {
    let source = include_str!("cooked.wgsl");
    if scene.contains("fn shadow_tangent_surface(") {
        return source.replace(
            "    output.uv = uv;",
            "    output.shadow_surface = shadow_tangent_surface(model, position, output.normal);\n    output.uv = uv;",
        );
    }
    source.into()
}

/// The cooked entries for `scene`; with `cloud`, the volume's Sun term is also
/// multiplied by the scene's cloud factor.
///
/// # Panics
/// Panics if the cloud-factor variant's replacement does not match exactly once
/// in `cooked.wgsl`, which would silently draw volumes without cloud shadow.
fn cooked_source(scene: &str, cloud: bool) -> String {
    const SUN_TERM: &str = "light.irradiance.rgb * exp(-optical)";
    let source = cooked_vertex_source(scene);
    if cloud {
        assert_eq!(
            source.matches(SUN_TERM).count(),
            1,
            "the cooked volume's Sun term for the cloud-factor variant"
        );
        source.replacen(
            SUN_TERM,
            "light.irradiance.rgb * cloud_factor((cooked_volume.model * vec4(p, 1.0)).xyz) * exp(-optical)",
            1,
        )
    } else {
        source
    }
}

/// The committed world time that material hooks read through `cooked_simulation_seconds()`.
///
/// One uniform per prepared generation is shared by every rigid placement, main and secondary
/// view and hook variant. The value is a function of the frame's committed endpoint alone, so a
/// discarded, captured or repeated recording stages either the same bits or bits the next
/// recording replaces before its own submission: queue writes land in order at submission.
pub(crate) struct Clock {
    buffer: wgpu::Buffer,
    /// The bits last staged, so a held endpoint uploads nothing.
    staged: Cell<u32>,
}

impl Clock {
    fn new(device: &wgpu::Device) -> Self {
        // Created zeroed, which is the value at tick zero.
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cooked clock"),
                size: crate::material::CLOCK_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            staged: Cell::new(0),
        }
    }

    fn entry(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: crate::material::CLOCK_BINDING,
            resource: self.buffer.as_entire_binding(),
        }
    }

    fn write(&self, queue: &wgpu::Queue, time: &thrum_render::contribution::EffectTime) {
        if let Some(record) = stage_clock(&self.staged, time) {
            queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&record));
        }
    }
}

/// The record to upload for `time`, or `None` when `staged` already holds its bits.
pub(crate) fn stage_clock(
    staged: &Cell<u32>,
    time: &thrum_render::contribution::EffectTime,
) -> Option<[f32; 4]> {
    let seconds = simulation_seconds(time);
    let bits = seconds.to_bits();
    if staged.get() == bits {
        return None;
    }
    staged.set(bits);
    Some([seconds, 0.0, 0.0, 0.0])
}

/// Seconds at the committed endpoint: source tick times tick duration in f64, rounded once to
/// f32. Alpha, display phase, epoch, timeline and capture never enter it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the clock contract rounds the exact f64 product once to the shader's f32"
)]
pub(crate) fn simulation_seconds(time: &thrum_render::contribution::EffectTime) -> f32 {
    (time.tick as f64 * time.tick_duration.as_secs_f64()) as f32
}

#[cfg(test)]
mod clock_tests;
#[cfg(test)]
mod tests;
