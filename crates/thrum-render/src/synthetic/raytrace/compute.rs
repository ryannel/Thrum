//! Rays that a shader traces, on a device whose hardware traces none.
//!
//! A ray goes down two trees of boxes: the scene's things, and the triangles of the mesh it comes
//! to. Most things need no triangles, because the shader has a formula for a box, a ball, a tube, a
//! cone and a dome ([`shape`]). So a wall stops a ray at its own faces however thin it is, a door
//! that opens or a wall that a rule adds costs its own box, and a level is ready as soon as its
//! boxes are sorted.
//!
//! `compute/trace.wgsl` answers any ray and knows nothing of the light. The probe volume is what
//! asks now. A reflection that leaves the screen, a Sun with no maps or a tool that asks what is in
//! the way could ask the same trees.

use std::sync::{Mutex, PoisonError};

use glam::{Affine3A, Mat4, Vec3};

use super::hit_radiance::{HitRadianceState, write_config};
use super::{RayMotion, transform};
use crate::contribution::{
    ContributedShape, RAY_MASK_OPAQUE, RayInstances, RayReceiver, SceneContribution,
};
use crate::graph::{
    Access, AccessKind, FrameGraph, GraphError, PassBody, PassKind, PassScope, ResourceDescriptor,
    ResourceId, ResourceScope,
};
use crate::graph_record::RecordBinding;
use crate::pass_key::PassKey;
use crate::records::{RayNode, RayThing};
use crate::synthetic::mesh_arena::MeshId;
use crate::synthetic::{PreparedSynthetic, RenderError, SceneFamily};

mod shape;
mod things;
mod tree;

pub use shape::RayShape;
use things::{Changes, Look, Things};

/// Bytes of one triangle: a corner and the two sides from it.
pub(super) const TRIANGLE_BYTES: usize = 48;

/// The scene's trees and what the device holds of them.
pub(in crate::synthetic) struct SceneTree {
    /// Rows the scene has room for. What a contribution places is numbered after them.
    slots: usize,
    state: Mutex<State>,
}

struct State {
    things: Things,
    contributed: Vec<ContributedShape>,
    /// The nodes, the things and the triangles.
    buffers: [wgpu::Buffer; 3],
    group: Option<wgpu::BindGroup>,
}

const LABELS: [&str; 3] = ["ray tree", "ray tree things", "ray tree triangles"];
const SIZES: [usize; 3] = [size_of::<RayNode>(), size_of::<RayThing>(), TRIANGLE_BYTES];

/// How many of an array's records one buffer of the device holds.
fn most(device: &wgpu::Device, array: usize) -> usize {
    let limits = device.limits();
    let bytes = (limits.max_storage_buffer_binding_size).min(limits.max_buffer_size);
    usize::try_from(bytes).unwrap_or(usize::MAX) / SIZES[array]
}

fn buffer(device: &wgpu::Device, array: usize, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(LABELS[array]),
        size: (count * SIZES[array]) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl SceneTree {
    /// Trees for a scene with `slots` rows, empty until the first picture, which makes the room it
    /// needs.
    pub(in crate::synthetic) fn new(device: &wgpu::Device, slots: u32) -> Self {
        // The things' own nodes stand in the same array as the meshes' and keep a quarter of it.
        let meshes = [most(device, 0) / 4 * 3, most(device, 2)];
        let meshes = meshes.map(|most| u32::try_from(most).unwrap_or(u32::MAX));
        Self {
            slots: slots as usize,
            state: Mutex::new(State {
                things: Things::new(meshes),
                contributed: Vec::new(),
                buffers: std::array::from_fn(|array| buffer(device, array, 1)),
                group: None,
            }),
        }
    }

    pub(in crate::synthetic) fn group(&self) -> Option<wgpu::BindGroup> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .group
            .clone()
    }

    pub(in crate::synthetic) fn tally(&self, tally: &mut crate::memory::MemoryTally) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        for (label, buffer) in LABELS.into_iter().zip(&state.buffers) {
            tally.buffer(label, buffer);
        }
    }

    /// Send the device what stands in the scene now, before the passes that trace it.
    fn record(
        &self,
        scene: &PreparedSynthetic,
        hits: &HitRadianceState,
        contribution: Option<&dyn SceneContribution>,
    ) -> Result<(), RenderError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let State {
            things,
            contributed,
            buffers,
            group,
        } = &mut *state;
        let shapes = (scene.mesh_arena.ray_shapes()).ok_or(RenderError::GraphPassMismatch)?;
        for (slot, row) in scene.instance_upload.active_rows() {
            let mesh = scene
                .bucket_route
                .as_ref()
                .map_or(MeshId::CUBE, |route| route.mesh_for_slot(slot));
            let drawn = (scene.mesh_arena.row(mesh)).is_some_and(|row| row.index_count != 0);
            let Some(shape) = shapes.get(mesh.row() as usize) else {
                return Err(RenderError::GraphPassMismatch);
            };
            if !drawn || !row.casts_shadow() {
                continue;
            }
            let (emission, lamp) = scene.live_materials.emission(row.material());
            // Where the last tick put it. Between two ticks nothing in the trees changes then, and
            // no light shows a part of one tick's step.
            things.offer(
                slot as usize,
                shape,
                Affine3A::from_mat4(Mat4::from_cols_array_2d(&row.current)),
                Look {
                    color: scene.entity_reflection_color(mesh, row.material()),
                    emission,
                    lamp,
                    mask: RAY_MASK_OPAQUE,
                    motion: RayMotion::between(&transform(row, 0.0), &transform(row, 1.0)),
                },
            );
        }
        if let Some(contribution) = contribution {
            contribution.ray_instances(&mut RayInstances(RayReceiver::Shapes(contributed)));
            for (nth, offered) in contributed.drain(..).enumerate() {
                things.offer(
                    self.slots + nth,
                    &offered.shape,
                    affine(&offered.transform),
                    Look {
                        color: offered.color,
                        emission: [0.0; 3],
                        lamp: false,
                        mask: offered.mask,
                        motion: offered.motion,
                    },
                );
            }
        }
        let changes = things.finish();
        let device = scene.capabilities.device();
        let lengths = things.lengths();
        let outgrown =
            (0..3).any(|array| (lengths[array] * SIZES[array]) as u64 > buffers[array].size());
        let changes = if outgrown {
            for (array, held) in buffers.iter_mut().enumerate() {
                let needs = lengths[array];
                if (needs * SIZES[array]) as u64 > held.size() {
                    let roomy = (needs + needs / 2).min(most(device, array));
                    *held = buffer(device, array, roomy.max(needs));
                }
            }
            *group = None;
            Changes::everything()
        } else {
            changes
        };
        things.send(&changes, |array, first, bytes| {
            let array = array as usize;
            let at = (first * SIZES[array]) as u64;
            scene.queue.write_buffer(&buffers[array], at, bytes);
        });
        let view = scene.pending_view.as_ref().unwrap_or(&scene.view_sample);
        write_config(&scene.queue, hits, view.view_proj_columns(), things.root());
        if group.is_none() {
            let bound: [_; 4] = std::array::from_fn(|at| wgpu::BindGroupEntry {
                binding: u32::try_from(at).unwrap_or(u32::MAX),
                resource: buffers.get(at).unwrap_or(&hits.config).as_entire_binding(),
            });
            *group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ray hit radiance"),
                layout: &hits.layout,
                entries: &bound,
            }));
        }
        Ok(())
    }
}

/// An instance's row-major transform.
fn affine(rows: &[f32; 12]) -> Affine3A {
    let column = |at: usize| Vec3::new(rows[at], rows[at + 4], rows[at + 8]);
    Affine3A::from_cols(
        column(0).into(),
        column(1).into(),
        column(2).into(),
        column(3).into(),
    )
}

pub(in crate::synthetic) fn binding(id: usize) -> RecordBinding<SceneFamily> {
    RecordBinding::<SceneFamily>::new(id, PassKind::Copy, |frame, _| {
        let prepared = frame.prepared;
        let (tree, hits) = prepared
            .ray_tree
            .as_ref()
            .zip(prepared.hit_radiance.as_ref())
            .ok_or(RenderError::GraphPassMismatch)?;
        tree.record(prepared, hits, frame.contribution.as_deref())
    })
}

/// Declare the pass that sends the trees, and answer with what the passes that trace them read. It
/// runs once the pass `after` has, where a contribution says what it places in this picture.
pub(in crate::synthetic) fn append_graph(
    graph: &mut FrameGraph,
    after: Option<usize>,
) -> Result<ResourceId, GraphError> {
    let tree = graph.resource(
        ResourceDescriptor::Buffer {
            bytes: 1,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        },
        ResourceScope::Imported { initialized: false },
    )?;
    let sent = graph.declare(
        PassKey::RayTree,
        PassBody {
            scope: PassScope::Shared,
            pipeline: None,
            accesses: vec![Access::new(tree.clone(), 0..1, AccessKind::CopyWrite)],
            external_side_effect: true,
        },
    );
    if let Some(upload) = after {
        graph.dependency(upload, sent)?;
    }
    Ok(tree)
}
