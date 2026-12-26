//! Scene-wide acceleration structures for explicitly requested ray queries.

use crate::graph::PassBody;
use crate::pass_key::PassKey;
use std::sync::Mutex;

use super::mesh_arena::{ArenaBuffers, MeshArena, MeshId, MeshRow, VERTEX_BYTES};
use super::{PreparedSynthetic, RenderError, SceneFamily, mesh_rows::LiveRows};
use crate::capabilities::{DeviceCapabilities, LampShadowMethod};
use crate::contribution::{
    ContributedHit, RAY_MASK_OPAQUE, RayInstances, RayReceiver, SceneContribution,
    StructureInstances,
};
use crate::graph::{
    Access, AccessKind, FrameGraph, GraphError, PassKind, PassScope, ResourceDescriptor,
    ResourceId, ResourceScope,
};
use crate::graph_record::RecordBinding;

pub(super) mod ambient;
pub(crate) mod batch;
pub(super) mod compute;
pub(super) mod hit_radiance;
mod motion;
pub(super) mod normals;
pub(super) mod soft;
mod view;
pub(super) use batch::{RayBatch, RayBatchConfig, RayBatchRequest, RayBatchResult};
pub use compute::RayShape;
pub(super) use compute::SceneTree;
pub use hit_radiance::HitRadianceProducts;
pub(super) use hit_radiance::{HitRadianceState, TracedReflectionView};
pub(crate) use motion::RayMotion;
pub use normals::RayNormals;
pub(super) use view::TracedView;
const SHADOW_AND_AMBIENT: u8 = 0b11;
/// Ray instance mask bits 3 to 7, set by the engine alone: the motion classes.
/// Bit `3 + k` marks an entity some point of which may have moved by at least
/// `MOTION_CLASS_METRES * 2^k` since the previous tick or since the previous
/// recorded frame, whichever is further. The soft Sun's forward
/// rays ask them whether a caster's shadow has moved further than its soft
/// edge is wide, where a stored penumbra can no longer describe it.
const RAY_MASK_MOTION: u8 = 0b1000;
const MOTION_CLASSES: u32 = 5;
const MOTION_CLASS_METRES: f32 = 0.01;
const MAX_IDENTITIES: u32 = 1 << 24;

pub(super) async fn prepare(
    capabilities: &DeviceCapabilities,
    queue: &wgpu::Queue,
    arena: &mut MeshArena,
    slots: u32,
    retained: Option<RetainedRayMeshes>,
    hit_radiance: bool,
) -> Option<SceneStructure> {
    let device = capabilities.site();
    let scopes = [
        wgpu::ErrorFilter::Internal,
        wgpu::ErrorFilter::OutOfMemory,
        wgpu::ErrorFilter::Validation,
    ]
    .map(|filter| device.push_error_scope(filter));
    let structure = (|| {
        let scene =
            SceneStructure::new(capabilities, slots, retained.as_ref(), hit_radiance).ok()?;
        if let Some(mut retained) = retained {
            // The candidate belongs to the same host and device. At publication
            // live rows transfer their whole arena, including any later edits.
            if retained.meshes.len() != arena.rows().len() {
                return None;
            }
            if hit_radiance {
                arena.enable_ray_hit_normals();
                for (mesh, &row) in retained.meshes.iter_mut().zip(arena.rows()) {
                    if mesh.normals.is_none() && row.index_count != 0 {
                        mesh.normals = Some(arena.row_normals(row));
                    }
                }
            }
            arena.enable_ray_demand(retained.meshes);
            return Some(scene);
        }
        if hit_radiance {
            arena.enable_ray_hit_normals();
        }
        // A row still waiting for its mesh borrows the cube's structure, which
        // no ray can hit through it.
        let mut meshes: Vec<MeshStructure> = Vec::with_capacity(arena.rows().len());
        for &row in arena.rows() {
            let structure = match meshes.first() {
                Some(cube) if row.index_count == 0 => cube.clone(),
                _ => {
                    let normals = hit_radiance.then(|| arena.row_normals(row));
                    MeshStructure::new_with_normals(device, row, normals).ok()?
                }
            };
            meshes.push(structure);
        }
        arena.enable_ray_demand(meshes);
        arena.upload(device, queue);
        let buffers = arena.buffers()?;
        let builds: Vec<_> = arena
            .mesh_structures()
            .iter()
            .zip(arena.rows())
            .filter(|(_, row)| row.index_count != 0)
            .map(|(mesh, _)| mesh.build(buffers))
            .collect();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("prepare resident ray meshes"),
        });
        scene.record_initial_meshes(&mut encoder, &builds);
        let submitted = queue.submit([encoder.finish()]);
        // Apple tile is native. Complete the arena builds before the host can
        // publish this preparation, including a detached replacement device.
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: Some(crate::runtime::GPU_WAIT),
            })
            .ok()?;
        Some(scene)
    })();
    let mut gpu_error = false;
    for scope in scopes.into_iter().rev() {
        gpu_error |= scope.pop().await.is_some();
    }
    if gpu_error || structure.is_none() {
        arena.discard_ray_preparation();
        None
    } else {
        structure
    }
}

pub(super) fn binding(id: usize) -> RecordBinding<SceneFamily> {
    RecordBinding::<SceneFamily>::new(id, PassKind::AccelerationBuild, |frame, _| {
        frame
            .prepared
            .record_ray_structure(frame.encoder, frame.contribution.as_deref())
    })
}

/// A same-device candidate's snapshot of prepared meshes and build observation.
#[derive(Clone)]
pub(crate) struct RetainedRayMeshes {
    meshes: Vec<MeshStructure>,
    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    probe: Option<RayBuildProbe>,
}

#[derive(Clone)]
pub(super) struct MeshStructure {
    pub(super) blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    row: MeshRow,
    pub(super) normals: Option<RayNormals>,
}

impl MeshStructure {
    pub(super) fn new_with_normals(
        device: &wgpu::Device,
        row: MeshRow,
        normals: Option<RayNormals>,
    ) -> Result<Self, RenderError> {
        if row.index_count / 3 > device.limits().max_blas_primitive_count {
            return Err(RenderError::RayPrimitiveLimit);
        }
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: row.vertex_count,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(row.index_count),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: Some("mesh ray structure"),
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        Ok(Self {
            blas,
            size,
            row,
            normals,
        })
    }

    pub(super) fn build<'a>(&'a self, buffers: &'a ArenaBuffers) -> wgpu::BlasBuildEntry<'a> {
        wgpu::BlasBuildEntry {
            blas: &self.blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &self.size,
                vertex_buffer: &buffers.vertices,
                first_vertex: self.row.base_vertex,
                vertex_stride: VERTEX_BYTES,
                index_buffer: Some(&buffers.indices),
                first_index: Some(self.row.first_index),
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        }
    }
}

pub(super) struct SceneStructure {
    // Recording snapshots the wgpu instance list into the command buffer.
    // This cursor belongs to that CPU list and survives an abandoned encoder.
    state: Mutex<SceneInstances>,
    slots: u32,
    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    probe: Option<RayBuildProbe>,
}

struct SceneInstances {
    tlas: wgpu::Tlas,
    count: usize,
    contributed: Vec<Option<wgpu::TlasInstance>>,
    contributed_hits: Vec<ContributedHit>,
    hit_table: Option<hit_radiance::HitTable>,
    traced_group: Option<wgpu::BindGroup>,
    light_groups: Option<[wgpu::BindGroup; 2]>,
    soft_group: Option<wgpu::BindGroup>,
    lamp_group: Option<wgpu::BindGroup>,
    ambient_group: Option<wgpu::BindGroup>,
    /// Each slot's last recorded presentation translation, under the history
    /// key it was recorded with. The motion classes measure a caster's step
    /// since that record, so they follow every tick a presented frame spans.
    recorded: RecordedTransforms,
    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    mesh_rows: Vec<u32>,
}

impl SceneStructure {
    fn new(
        capabilities: &DeviceCapabilities,
        slots: u32,
        retained: Option<&RetainedRayMeshes>,
        hit_radiance: bool,
    ) -> Result<Self, RenderError> {
        let device = capabilities.site();
        if slots > MAX_IDENTITIES || slots > device.limits().max_tlas_instance_count {
            return Err(RenderError::RayInstanceLimit);
        }
        #[cfg(not(all(feature = "creation-counters", target_os = "macos")))]
        let _ = retained;
        Ok(Self {
            state: Mutex::new(SceneInstances {
                tlas: create_tlas(device, slots),
                count: 0,
                contributed: Vec::new(),
                contributed_hits: Vec::new(),
                hit_table: hit_radiance
                    .then(|| hit_radiance::HitTable::new(device, slots as usize)),
                traced_group: None,
                light_groups: None,
                soft_group: None,
                lamp_group: None,
                ambient_group: None,
                recorded: RecordedTransforms::default(),
                #[cfg(all(feature = "creation-counters", target_os = "macos"))]
                mesh_rows: Vec::with_capacity(slots as usize),
            }),
            slots,
            #[cfg(all(feature = "creation-counters", target_os = "macos"))]
            probe: retained.map_or_else(
                || {
                    (capabilities.observe_ray_preparation
                        && device.features().contains(wgpu::Features::TIMESTAMP_QUERY))
                    .then(|| RayBuildProbe::new(device))
                },
                |retained| retained.probe.clone(),
            ),
        })
    }

    fn record_initial_meshes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        builds: &[wgpu::BlasBuildEntry<'_>],
    ) {
        #[cfg(all(feature = "creation-counters", target_os = "macos"))]
        if let Some(probe) = &self.probe {
            for (index, build) in builds.iter().enumerate() {
                probe.encode(encoder, format!("arena mesh {index}"), build);
            }
            return;
        }
        #[cfg(not(all(feature = "creation-counters", target_os = "macos")))]
        let _ = self;
        encoder.build_acceleration_structures(builds, []);
    }

    fn record(
        &self,
        scene: &PreparedSynthetic,
        arena: &MeshArena,
        encoder: &mut wgpu::CommandEncoder,
        contribution: Option<&dyn SceneContribution>,
    ) -> Result<(), RenderError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?;
        let SceneInstances {
            tlas,
            count: previous_count,
            contributed,
            contributed_hits,
            hit_table,
            traced_group,
            light_groups,
            soft_group,
            lamp_group,
            ambient_group,
            recorded,
            #[cfg(all(feature = "creation-counters", target_os = "macos"))]
            mesh_rows,
        } = &mut *state;
        #[cfg(all(feature = "creation-counters", target_os = "macos"))]
        mesh_rows.clear();
        contributed_hits.clear();
        let entity_count = scene.instance_upload.active_count() as usize;
        let mut carried = Vec::new();
        if let Some(contribution) = contribution {
            let device = scene.capabilities.device();
            let limit = (device.limits().max_tlas_instance_count as usize - entity_count)
                .min((MAX_IDENTITIES - self.slots) as usize);
            let mut instances = RayInstances(RayReceiver::Structure(StructureInstances {
                entries: contributed,
                hit_entries: hit_table.is_some().then_some(contributed_hits),
                next_identity: self.slots,
                carried: Vec::new(),
                limit,
                overflowed: false,
            }));
            contribution.ray_instances(&mut instances);
            if let RayReceiver::Structure(offered) = instances.0 {
                if offered.overflowed {
                    contributed.clear();
                    contributed_hits.clear();
                    return Err(RenderError::RayInstanceLimit);
                }
                carried = offered.carried;
            }
        }
        let count = entity_count + contributed.len();
        if count > tlas.get().len() {
            // The arena's slot capacity is already reserved. Round just the
            // placement addition so a few cooked meshes do not double it.
            let capacity = (self.slots as usize + contributed.len().next_power_of_two())
                .min(scene.capabilities.device().limits().max_tlas_instance_count as usize);
            *tlas = create_tlas(
                scene.capabilities.device(),
                u32::try_from(capacity).map_err(|_| RenderError::RayInstanceLimit)?,
            );
            *previous_count = 0;
            *traced_group = None;
            *light_groups = None;
            *soft_group = None;
            *lamp_group = None;
            *ambient_group = None;
            if let Some(table) = hit_table.as_mut() {
                table.invalidate_group();
            }
        }
        if let Some(soft) = &scene.soft_sun {
            soft_group.get_or_insert_with(|| {
                soft.pipelines
                    .bind_structure(scene.capabilities.device(), tlas)
            });
        }

        if lamp_group.is_none()
            && let Some(lamps) = &scene.lamp_shadows
        {
            *lamp_group = lamps.bind_structure(scene.capabilities.device(), tlas);
        }
        if let Some(ambient) = &scene.ambient {
            ambient_group.get_or_insert_with(|| {
                ambient
                    .pipelines
                    .bind_structure(scene.capabilities.device(), tlas)
            });
        }

        let list = tlas
            .get_mut_slice(0..count.max(*previous_count))
            .ok_or(RenderError::RayInstanceLimit)?;
        let (active, retired) = list.split_at_mut(count);
        let alpha = scene.history.presentation_alpha();
        recorded.synchronize(scene.history.key(), self.slots as usize);
        let meshes = arena.mesh_structures();
        let cube = if matches!(
            scene
                .pending_view
                .as_ref()
                .unwrap_or(&scene.view_sample)
                .projection(),
            super::Projection::OrthographicFixture
        ) {
            MeshId::CUBE_REVERSED
        } else {
            MeshId::CUBE
        };
        let entity_mask = if hit_table.is_some() {
            RAY_MASK_OPAQUE
        } else {
            SHADOW_AND_AMBIENT
        };
        if let Some(table) = hit_table.as_mut() {
            table.clear_staging();
        }
        let device = scene.capabilities.device();
        let queue = &scene.queue;
        let lamps = scene.lamp_shadows.as_ref();
        let (entities, placements) = active.split_at_mut(entity_count);
        for (entry, (slot, row)) in entities.iter_mut().zip(scene.instance_upload.active_rows()) {
            let mesh = scene
                .bucket_route
                .as_ref()
                .map_or(cube, |route| route.mesh_for_slot(slot));
            #[cfg(all(feature = "creation-counters", target_os = "macos"))]
            mesh_rows.push(mesh.row());
            let mesh_structure = &meshes[mesh.row() as usize];
            let placed = transform(row, alpha);
            if lamps.is_some_and(|lamps| lamps.carries(slot)) {
                carried.push((slot, [3, 7, 11].map(|row| placed[row])));
            }
            if let Some(table) = hit_table.as_mut() {
                let color = scene.entity_reflection_color(mesh, row.material());
                let emission = scene.live_materials.emission(row.material());
                table.push_instance(
                    device,
                    queue,
                    (color, emission),
                    recorded.motion(slot, row.ids[3], &placed),
                    mesh_structure.normals.as_ref(),
                );
            }
            let reach =
                super::caster_box(scene.caster_boxes.as_deref(), slot as usize).axis_reach();
            let since_record = recorded.step(slot, row.ids[3], &placed, reach);
            let moved = motion_classes(row, since_record, reach);
            let drawn = arena.row(mesh).is_some_and(|row| row.index_count != 0);
            let mask = if drawn && row.casts_shadow() {
                entity_mask | moved
            } else {
                0
            };
            *entry = Some(wgpu::TlasInstance::new(
                &mesh_structure.blas,
                placed,
                slot,
                mask,
            ));
        }
        for (entry, placement) in placements.iter_mut().zip(contributed.drain(..)) {
            *entry = placement;
            #[cfg(all(feature = "creation-counters", target_os = "macos"))]
            mesh_rows.push(u32::MAX);
        }
        retired.fill(None);
        if let Some(lamps) = lamps {
            lamps.shine_through(&carried);
        }
        if let Some(table) = hit_table.as_mut() {
            for hit in contributed_hits.drain(..) {
                table.push_instance(
                    device,
                    queue,
                    (hit.color, ([0.0; 3], false)),
                    hit.motion,
                    hit.normals.as_ref(),
                );
            }
            if let Some(hr) = &scene.hit_radiance {
                let view = scene.pending_view.as_ref().unwrap_or(&scene.view_sample);
                table.upload_and_bind(device, queue, tlas, hr, view.view_proj_columns());
            }
        }
        *previous_count = count;
        let buffers = arena.buffers().ok_or(RenderError::GraphPassMismatch)?;
        let builds: Vec<_> = scene
            .row_updates
            .iter()
            .flat_map(LiveRows::pending_ray_builds)
            .map(|mesh| mesh.build(buffers))
            .collect();
        #[cfg(all(feature = "creation-counters", target_os = "macos"))]
        if let Some(probe) = &self.probe {
            for (index, build) in builds.iter().enumerate() {
                probe.encode(encoder, format!("arena mesh {index}"), build);
            }
            encoder.build_acceleration_structures([], std::iter::once(&*tlas));
            return Ok(());
        }
        encoder.build_acceleration_structures(&builds, std::iter::once(&*tlas));
        Ok(())
    }
}

fn create_tlas(device: &wgpu::Device, capacity: u32) -> wgpu::Tlas {
    device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("scene ray structure"),
        max_instances: capacity,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    })
}

/// Presented transforms from the previous record, by slot. A frame that
/// spans several ticks moves a caster several ticks' steps, and the soft
/// history it reprojects is one presented frame old, so the classes take the
/// larger of the tick's step and the step since the last record.
#[derive(Default)]
struct RecordedTransforms {
    key: Option<crate::history::HistoryKey>,
    slots: Vec<Option<(u32, [f32; 12])>>,
}

impl RecordedTransforms {
    /// Forget every record when the history key changes: a cut, a new origin
    /// convention or a new device makes the old transforms incomparable.
    fn synchronize(&mut self, key: Option<crate::history::HistoryKey>, slots: usize) {
        if self.key != key || key.is_none() {
            self.slots.clear();
        }
        self.key = key;
        self.slots.resize(slots, None);
    }

    /// How the slot's thing has moved since its last record.
    fn motion(&self, slot: u32, generation: u32, placed: &[f32; 12]) -> RayMotion {
        match self.slots.get(slot as usize) {
            Some(Some((recorded, then))) if *recorded == generation => {
                RayMotion::between(then, placed)
            }
            _ => RayMotion::default(),
        }
    }

    /// The most any point of the slot's box moved since its last record, which
    /// this record replaces.
    fn step(&mut self, slot: u32, generation: u32, placed: &[f32; 12], reach: [f32; 3]) -> f32 {
        let Some(entry) = self.slots.get_mut(slot as usize) else {
            return 0.0;
        };
        let step = match entry {
            Some((recorded, then)) if *recorded == generation => displacement(then, placed, reach),
            _ => 0.0,
        };
        *entry = Some((generation, *placed));
        step
    }
}

/// The most any point within `reach` of an instance's origin along each local
/// axis moves between two transforms.
fn displacement(from: &[f32; 12], to: &[f32; 12], reach: [f32; 3]) -> f32 {
    let step = |column: usize| {
        glam::Vec3::from_array(std::array::from_fn(|axis| {
            to[axis * 4 + column] - from[axis * 4 + column]
        }))
        .length()
    };
    step(3) + (0..3).map(|axis| step(axis) * reach[axis]).sum::<f32>()
}

fn motion_classes(row: &crate::abi::InstanceRecord, since_record: f32, reach: [f32; 3]) -> u8 {
    let step = displacement(&transform(row, 0.0), &transform(row, 1.0), reach);
    let distance = step.max(since_record);
    (0..MOTION_CLASSES)
        .filter(|&class| distance >= MOTION_CLASS_METRES * (1u32 << class) as f32)
        .fold(0, |mask, class| mask | (RAY_MASK_MOTION << class))
}

/// The presented transform every raster reader draws, as ray instance rows.
fn transform(row: &crate::abi::InstanceRecord, alpha: f32) -> [f32; 12] {
    let model = row.presented(alpha);
    std::array::from_fn(|component| model[component % 4][component / 4])
}

impl PreparedSynthetic {
    pub(super) fn uses_shadow_rays(&self) -> bool {
        (self.shadow.is_some() && !self.surface_uses_cascades())
            || self.shadow_selection.lamps == Some(LampShadowMethod::Traced)
    }

    fn create_ray_light_groups(
        &self,
        tlas: &wgpu::Tlas,
        soft: Option<(&soft::SoftTarget, usize)>,
        ambient: Option<(&ambient::Target, usize)>,
        bounce: Option<super::screen_occlusion::BounceInputs<'_>>,
        reflections: Option<&super::screen_reflection::Target>,
    ) -> Option<[wgpu::BindGroup; 2]> {
        (self.uses_shadow_rays() || ambient.is_some()).then(|| {
            self.create_ambient_light_groups(
                self.uses_shadow_rays().then_some(tlas),
                soft,
                ambient.map(|(target, side)| target.light_inputs(side)),
                bounce,
                reflections,
            )
        })
    }

    pub(super) fn create_ambient_light_groups(
        &self,
        structure: Option<&wgpu::Tlas>,
        soft: Option<(&soft::SoftTarget, usize)>,
        ambient: Option<(&wgpu::Buffer, &wgpu::TextureView)>,
        bounce: Option<super::screen_occlusion::BounceInputs<'_>>,
        reflections: Option<&super::screen_reflection::Target>,
    ) -> [wgpu::BindGroup; 2] {
        super::forward::LightBindings {
            directional: &self.directional_buffer,
            environment_light: &self.environment_light,
            local: &self.local_light_buffer,
            heads: &self.cluster_head_buffer,
            indices: &self.cluster_index_buffer,
            atmosphere: self.atmosphere.as_ref(),
            cloud: self.cloud.as_ref(),
            weather: self.forward_weather,
            wetness: self.wetness.as_ref(),
            sun_path: self.sun_path.as_ref(),
            aerial: None,
            probes: self.probe_volume.as_deref(),
            reflections,
        }
        .bind(
            self.capabilities.device(),
            &self.surface.light_layout,
            &self.exposure.samples,
            structure,
            self.lamp_shadows.as_ref(),
            soft,
            ambient,
            bounce,
        )
    }

    pub(super) fn ray_hit_radiance_group(&self) -> Result<wgpu::BindGroup, RenderError> {
        if let Some(tree) = &self.ray_tree {
            return tree.group().ok_or(RenderError::GraphPassMismatch);
        }
        self.ray_structure
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
            .state
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?
            .hit_table
            .as_ref()
            .and_then(hit_radiance::HitTable::group)
            .cloned()
            .ok_or(RenderError::GraphPassMismatch)
    }

    pub(super) fn ambient_structure_group(&self) -> Result<wgpu::BindGroup, RenderError> {
        self.ray_structure
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
            .state
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?
            .ambient_group
            .clone()
            .ok_or(RenderError::GraphPassMismatch)
    }

    pub(super) fn lamp_structure_group(&self) -> Result<wgpu::BindGroup, RenderError> {
        self.ray_structure
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
            .state
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?
            .lamp_group
            .clone()
            .ok_or(RenderError::GraphPassMismatch)
    }

    pub(super) fn soft_structure_group(&self) -> Result<wgpu::BindGroup, RenderError> {
        let mut state = self
            .ray_structure
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
            .state
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?;
        let SceneInstances {
            soft_group, tlas, ..
        } = &mut *state;
        let soft = self
            .soft_sun
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        Ok(soft_group
            .get_or_insert_with(|| {
                soft.pipelines
                    .bind_structure(self.capabilities.device(), tlas)
            })
            .clone())
    }

    pub(super) fn ray_light_group(
        &self,
        side: usize,
        target: &super::OffscreenTarget,
    ) -> Result<wgpu::BindGroup, RenderError> {
        let reflections = target.screen_reflection.as_ref();
        // A pass that serves the bounce alone leaves traced occlusion its own groups.
        let screen = target
            .screen_occlusion
            .as_ref()
            .filter(|screen| screen.contact() || target.ambient.is_none());
        if let Some(screen) = screen
            && !self.uses_shadow_rays()
        {
            return screen.light_group(self, None, None, reflections, side);
        }
        if let Some(reflections) = reflections
            && !self.uses_shadow_rays()
            && target.ambient.is_none()
            && target.soft_sun.is_none()
        {
            return reflections.light_group(self, None, side);
        }
        if self.ray_structure.is_none()
            && (self.lamp_shadows.is_some() || self.probe_volume.is_some())
        {
            let groups = self
                .still_light_groups
                .get_or_init(|| self.create_ambient_light_groups(None, None, None, None, None));
            return Ok(groups[side].clone());
        }
        let bounce = |history: usize| {
            target
                .screen_occlusion
                .as_ref()
                .and_then(|screen| screen.bounce_inputs(history))
        };
        let mut state = self
            .ray_structure
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
            .state
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?;
        let SceneInstances {
            light_groups, tlas, ..
        } = &mut *state;
        if let Some(screen) = screen {
            return screen.light_group(
                self,
                Some(tlas),
                target.soft_sun.as_ref(),
                reflections,
                side,
            );
        }
        if let Some(ambient) = &target.ambient {
            return ambient.light_group(
                tlas,
                self,
                target.soft_sun.as_ref(),
                1 - self.history.write_side(),
                side,
                bounce,
                reflections,
            );
        }
        if let Some(soft) = &target.soft_sun {
            return soft.light_group(tlas, self, 1 - self.history.write_side(), side, reflections);
        }
        if let Some(reflections) = reflections {
            return reflections.light_group(self, Some(tlas), side);
        }
        if light_groups.is_none() {
            *light_groups = self.create_ray_light_groups(tlas, None, None, None, None);
        }
        light_groups
            .as_ref()
            .map(|groups| groups[side].clone())
            .ok_or(RenderError::GraphPassMismatch)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn retained_ray_meshes(&self) -> Option<RetainedRayMeshes> {
        self.ray_structure.as_ref()?;
        Some(RetainedRayMeshes {
            meshes: self.mesh_arena.mesh_structures().to_vec(),
            #[cfg(all(feature = "creation-counters", target_os = "macos"))]
            probe: self.ray_build_probe(),
        })
    }
}

impl super::SyntheticTargetInputs {
    pub(super) fn append_ray_structure(
        &self,
        graph: &mut FrameGraph,
        mesh: &[Access; 2],
        contribution_products: Option<&ResourceId>,
    ) -> Result<Option<ResourceId>, GraphError> {
        if !self.ray_structure {
            return Ok(None);
        }
        let structure = graph.resource(
            ResourceDescriptor::AccelerationStructure,
            ResourceScope::Imported { initialized: false },
        )?;
        let mut accesses: Vec<_> = mesh
            .iter()
            .map(|read| {
                Access::new(
                    read.resource.clone(),
                    read.range.clone(),
                    AccessKind::AccelerationInput,
                )
            })
            .collect();
        if let Some(products) = contribution_products {
            accesses.push(Access::new(
                products.clone(),
                0..super::contributed::CONTRIBUTION_TOKEN_BYTES,
                AccessKind::AccelerationInput,
            ));
        }
        accesses.push(Access::new(
            structure.clone(),
            0..1,
            AccessKind::AccelerationBuild,
        ));
        graph.declare(
            PassKey::RayStructureBuild,
            PassBody {
                scope: PassScope::Shared,
                pipeline: None,
                accesses,
                external_side_effect: true,
            },
        );
        Ok(Some(structure))
    }
}

impl PreparedSynthetic {
    pub(super) fn record_ray_structure(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        contribution: Option<&dyn SceneContribution>,
    ) -> Result<(), RenderError> {
        self.ray_structure
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?
            .record(self, &self.mesh_arena, encoder, contribution)
    }
}

#[cfg(all(feature = "creation-counters", target_os = "macos"))]
mod diagnostics;
#[cfg(all(feature = "creation-counters", target_os = "macos"))]
pub use diagnostics::RayStructureInstance;
#[cfg(all(feature = "creation-counters", target_os = "macos"))]
mod build_probe;
#[cfg(all(feature = "creation-counters", target_os = "macos"))]
pub use build_probe::{RayBuildProbe, RayBuildSample};

#[cfg(test)]
mod tests {
    use super::{RAY_MASK_MOTION, RecordedTransforms, motion_classes};
    use crate::abi::InstanceRecord;
    use crate::history::HistoryKey;

    fn key(correspondence_epoch: u64) -> HistoryKey {
        HistoryKey {
            view: 1,
            provider: 1,
            extent: [64, 64],
            device_generation: 1,
            content_epoch: 1,
            profile_epoch: 1,
            origin_epoch: 1,
            correspondence_epoch,
        }
    }

    const REACH: [f32; 3] = [1.0; 3];

    fn placed(x: f32) -> [f32; 12] {
        [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
    }

    fn stepping(step: f32) -> InstanceRecord {
        let mut row = InstanceRecord::identity(0, 0);
        row.current[3][0] = step;
        row
    }

    #[test]
    fn a_frame_spanning_ticks_classes_the_whole_step() {
        let mut recorded = RecordedTransforms::default();
        recorded.synchronize(Some(key(0)), 4);
        assert_eq!(recorded.step(2, 7, &placed(0.0), REACH), 0.0);
        // Three centimetres a tick, presented every second tick: six since the record.
        let since = recorded.step(2, 7, &placed(0.06), REACH);
        assert!((since - 0.06).abs() < 1e-6);
        let row = stepping(0.03);
        assert_eq!(
            motion_classes(&row, 0.0, REACH),
            RAY_MASK_MOTION | RAY_MASK_MOTION << 1
        );
        assert_eq!(
            motion_classes(&row, since, REACH),
            RAY_MASK_MOTION | RAY_MASK_MOTION << 1 | RAY_MASK_MOTION << 2
        );
        // A tick's step still counts when the frame repeats the last record.
        assert_eq!(recorded.step(2, 7, &placed(0.06), REACH), 0.0);
        assert_eq!(
            motion_classes(&row, 0.0, REACH),
            RAY_MASK_MOTION | RAY_MASK_MOTION << 1
        );
    }

    #[test]
    fn a_turn_counts_as_far_as_the_box_reaches() {
        let turned = |angle: f32| glam::Mat3::from_rotation_y(angle).to_cols_array_2d();
        let mut row = InstanceRecord::identity(0, 0);
        row.blend_basis(turned(0.0), turned(0.04));
        assert_eq!(motion_classes(&row, 0.0, [0.0; 3]), 0);
        assert_eq!(
            motion_classes(&row, 0.0, [1.0, 1.0, 0.0]),
            RAY_MASK_MOTION | RAY_MASK_MOTION << 1
        );
        let mut recorded = RecordedTransforms::default();
        recorded.synchronize(Some(key(0)), 1);
        recorded.step(0, 1, &super::transform(&row, 0.0), REACH);
        assert!(recorded.step(0, 1, &super::transform(&row, 1.0), REACH) > 0.079);
    }

    #[test]
    fn a_new_key_or_generation_forgets_the_record() {
        let mut recorded = RecordedTransforms::default();
        recorded.synchronize(Some(key(0)), 4);
        recorded.step(1, 3, &placed(0.0), REACH);
        recorded.synchronize(Some(key(1)), 4);
        assert_eq!(recorded.step(1, 3, &placed(5.0), REACH), 0.0);
        assert_eq!(recorded.step(1, 4, &placed(9.0), REACH), 0.0);
        assert!((recorded.step(1, 4, &placed(9.5), REACH) - 0.5).abs() < 1e-6);
        recorded.synchronize(None, 4);
        assert_eq!(recorded.step(1, 4, &placed(20.0), REACH), 0.0);
    }
}
