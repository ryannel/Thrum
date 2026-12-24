//! Lamp maps on a device that traces no rays: what stands round each lamp is drawn on to the six
//! faces of a cube, and the faces are folded into the map the forward pass reads.
//!
//! The map that comes out is the one a ray for each texel makes, so the forward pass softens an
//! edge the same way on every device. It is held in a storage buffer rather than an image because
//! the forward pass of a portable device has no image to spare.

use std::sync::{Mutex, PoisonError};

use bytemuck::Zeroable;
use glam::{Mat4, Vec3, Vec4};

use super::super::shadow::{self, CasterBox};
use super::super::{InstanceRecord, RenderError, mesh_arena::MeshRow};
use super::{FACES_OWNER, GROUP, MAPS, SIDE};
use crate::binding;
use crate::contribution::{SceneContribution, SceneShadowSurface, SecondaryShadowCascade};
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, GraphDepthAttachment, PassBody, PassScope,
    PipelineKey, ResourceDescriptor, ResourceId, ResourceScope,
};
use crate::pass_key::{PassKey, PipelineRole};
use crate::records::{DrawnLampMaps, LampMapRefresh, ShadowView};
use crate::runtime::{ComputePipeline, DeviceSite, RenderPipeline};

/// The image all the faces are drawn in. It holds the faces of eight lamps at the size that makes
/// a face as fine as the map, or of every lamp at half that.
const FACES: [u32; 2] = [2048, 1536];
const FACE_SIDES: [u32; 2] = [256, 128];
/// Bits of a caster's entry that hold its row. The lamp's row has the rest.
pub(crate) const CASTER_BITS: u32 = 27;
/// No caster this near a lamp is drawn, whatever the lamp's own body is.
const NEAREST: f32 = 0.01;
/// Bytes from one face's view to the next: every device can bind a uniform there.
const VIEW_STRIDE: usize = 256;
/// Pictures a map is drawn again for after nothing round its lamp has changed. A recording that
/// was never submitted cannot then leave an old map standing.
const SETTLED: u8 = 4;

/// One caster on one face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Placed {
    tile: u32,
    /// The caster's mesh, as its first index, index count and base vertex.
    mesh: [u32; 3],
    entry: u32,
}

/// A caster the scene may draw: its physical row, its record, its mesh and its box.
#[derive(Clone, Copy)]
pub(in crate::synthetic) struct Caster<'a> {
    pub(in crate::synthetic) row: u32,
    pub(in crate::synthetic) instance: &'a InstanceRecord,
    pub(in crate::synthetic) mesh: [u32; 3],
    pub(in crate::synthetic) bounds: CasterBox,
}

impl Caster<'_> {
    pub(in crate::synthetic) fn mesh_of(row: &MeshRow) -> [u32; 3] {
        [row.first_index, row.index_count, row.base_vertex]
    }
}

/// The directions one face of the cube looks in, across and up. `fold.wgsl` finds a direction's
/// face and place on it by the same rule.
fn face_axes(face: usize) -> [Vec3; 3] {
    let axis = face / 2;
    let towards = if face.is_multiple_of(2) { 1.0 } else { -1.0 };
    let along = |step: usize| Vec3::AXES[(axis + step) % 3];
    [towards * along(0), towards * along(2), along(1)]
}

fn face_view(face: usize, centre: Vec3, near: f32) -> Mat4 {
    let [ahead, across, up] = face_axes(face);
    let row = |axis: Vec3| axis.extend(-axis.dot(centre));
    Mat4::from_cols(
        row(across),
        row(up),
        Vec4::new(0.0, 0.0, 0.0, near),
        row(ahead),
    )
    .transpose()
}

/// The low and high corners of the world box that holds a caster at both ends of its step.
fn world_box(caster: &Caster<'_>, swept: Option<f32>) -> [Vec3; 2] {
    let sides = Vec3::AXES.map(|axis| {
        let (half, centres) = caster.bounds.along(axis, caster.instance, swept);
        let [a, b] = centres.map(|at| axis.dot(at));
        [a.min(b) - half, a.max(b) + half]
    });
    [0, 1].map(|end| Vec3::from_array(sides.map(|side| side[end])))
}

/// How far the nearest point of a box is, squared.
fn away_squared([low, high]: [Vec3; 2], from: Vec3) -> f32 {
    (low - from)
        .max(from - high)
        .max(Vec3::ZERO)
        .length_squared()
}

/// The faces of one lamp's cube that a caster in its reach may show on, as bits.
fn faces_reached(caster: &Caster<'_>, centre: Vec3, swept: Option<f32>) -> u8 {
    let along = |axis: Vec3| caster.bounds.along(axis, caster.instance, swept);
    (0..6)
        .filter(|&face| {
            let [ahead, across, up] = face_axes(face);
            [across, -across, up, -up].into_iter().all(|side| {
                let (half, centres) = along(ahead + side);
                centres
                    .iter()
                    .any(|&at| (ahead + side).dot(at - centre) + half >= 0.0)
            })
        })
        .fold(0, |faces, face| faces | 1 << face)
}

/// What is round one lamp, to tell whether its map would come out as it already is.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Round {
    seen: u64,
    /// Pictures the map has been drawn for since that changed.
    drawn: u8,
}

/// The maps to draw for one picture.
#[derive(Default)]
struct Recorded {
    refresh: Option<LampMapRefresh>,
    casters: Vec<Placed>,
    entries: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    round: [Round; MAPS],
}

impl Recorded {
    /// Choose the lamps whose surroundings changed and place their casters on their faces.
    /// `contributed` says that a contribution casts too, and what it draws is not known here.
    fn place<'a>(
        &mut self,
        due: &LampMapRefresh,
        casters: impl Iterator<Item = Caster<'a>>,
        contributed: bool,
    ) -> LampMapRefresh {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let count = due.count[0] as usize;
        let mut round: Vec<_> = due.maps[..count]
            .iter()
            .map(|lamp| {
                let mut seen = DefaultHasher::new();
                bytemuck::bytes_of(lamp).hash(&mut seen);
                (seen, contributed)
            })
            .collect();
        self.casters.clear();
        for caster in casters {
            let swept = caster.bounds.swept(caster.instance);
            let filled = world_box(&caster, swept);
            let place = |pose: [[f32; 4]; 4]| pose[3].map(f32::to_bits);
            let moves = place(caster.instance.previous) != place(caster.instance.current)
                || caster.instance.basis_blends();
            for (row, (lamp, (seen, changes))) in (0..).zip(due.maps.iter().zip(&mut round)) {
                let [x, y, z, reach] = lamp[0];
                let centre = Vec3::new(x, y, z);
                // Most casters are out of most lamps' reach.
                if away_squared(filled, centre) > reach * reach {
                    continue;
                }
                let faces = faces_reached(&caster, centre, swept);
                *changes |= moves;
                caster.mesh.hash(seen);
                bytemuck::bytes_of(caster.instance).hash(seen);
                self.casters
                    .extend(
                        (0..6)
                            .filter(|face| faces & 1 << face != 0)
                            .map(|face| Placed {
                                tile: row * 6 + face,
                                mesh: caster.mesh,
                                entry: caster.row | row << CASTER_BITS,
                            }),
                    );
            }
        }
        let mut kept = [None; MAPS];
        let mut refresh = LampMapRefresh::zeroed();
        for (row, (seen, changes)) in round.into_iter().enumerate() {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the lane holds the number of a map"
            )]
            let map = due.maps[row][1][3] as usize;
            let seen = seen.finish();
            let last = &mut self.round[map];
            if changes || last.seen != seen {
                *last = Round { seen, drawn: 0 };
            }
            if last.drawn >= SETTLED {
                continue;
            }
            last.drawn += u8::from(!changes);
            let at = refresh.count[0];
            kept[row] = Some(at);
            refresh.maps[at as usize] = due.maps[row];
            refresh.maps[at as usize][2][3] = near_plane(&due.maps[row]);
            refresh.count[0] += 1;
        }
        self.casters.retain_mut(|placed| {
            let Some(at) = kept[(placed.tile / 6) as usize] else {
                return false;
            };
            placed.tile = at * 6 + placed.tile % 6;
            placed.entry = placed.entry & ((1 << CASTER_BITS) - 1) | at << CASTER_BITS;
            true
        });
        self.casters.sort_unstable();
        let side =
            FACE_SIDES[usize::from(refresh.count[0] * 6 > FACES[0] / 256 * (FACES[1] / 256))];
        refresh.count[1] = side;
        refresh.count[2] = FACES[0] / side;
        refresh
    }
}

/// How near a lamp its faces see: as far as the largest cube that turns inside its body.
fn near_plane(lamp: &[[f32; 4]; 4]) -> f32 {
    // Each lane is the axis over its square, so the body's half size is one over its length.
    let half = lamp[1..]
        .iter()
        .map(|axis| Vec4::from_array(*axis).truncate().length())
        .fold(0.0, f32::max);
    if half > 0.0 {
        (half * 3.0_f32.sqrt()).recip().max(NEAREST)
    } else {
        NEAREST
    }
}

/// The image of the faces, the pipelines and this picture's casters.
pub(in crate::synthetic) struct Drawn {
    device: DeviceSite,
    queue: wgpu::Queue,
    faces: wgpu::TextureView,
    views: wgpu::Buffer,
    view_layout: crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
    view_groups: Vec<wgpu::BindGroup>,
    refresh: wgpu::Buffer,
    entries_layout: wgpu::BindGroupLayout,
    casters: RenderPipeline,
    pub(super) maps: wgpu::Buffer,
    fold_group: wgpu::BindGroup,
    fold: ComputePipeline,
    recorded: Mutex<Recorded>,
}

impl Drawn {
    pub(super) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        refresh: &wgpu::Buffer,
        instances: &wgpu::BindGroupLayout,
    ) -> Self {
        let most = MAPS * 6;
        let stride = VIEW_STRIDE as u64;
        let views = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamp faces"),
            size: stride * most as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view_layout = shadow::caster_view_layout(device);
        let view_groups = (0..most as u64)
            .map(|face| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("lamp face"),
                    layout: &view_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &views,
                            offset: face * stride,
                            size: wgpu::BufferSize::new(shadow::CASTER_VIEW_RANGE),
                        }),
                    }],
                })
            })
            .collect();
        let refresh_bytes = size_of::<LampMapRefresh>() as u64;
        let entries_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lamp casters"),
            entries: &[
                binding::storage(0, wgpu::ShaderStages::VERTEX, true, 4),
                binding::uniform(1, wgpu::ShaderStages::VERTEX_FRAGMENT, refresh_bytes),
            ],
        });
        let shader = crate::shaders::Shader::LampCasters.compile(device, "lamp casters");
        let casters = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("lamp casters"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("lamp casters"),
                    bind_group_layouts: &[
                        Some(&view_layout),
                        Some(instances),
                        Some(&entries_layout),
                    ],
                    immediate_size: 0,
                }),
            ),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("caster"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            // A wall may be a single plane, and stops the light from either side.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: FACES_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("clear_of_the_lamp"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        });
        let faces = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("lamp faces"),
                size: wgpu::Extent3d {
                    width: FACES[0],
                    height: FACES[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FACES_FORMAT,
                usage: FACES_USAGE,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let maps = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamp maps"),
            size: MAP_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let stage = wgpu::ShaderStages::COMPUTE;
        let fold_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lamp maps from faces"),
            entries: &[
                binding::texture(
                    0,
                    stage,
                    wgpu::TextureSampleType::Depth,
                    wgpu::TextureViewDimension::D2,
                ),
                binding::uniform(1, stage, refresh_bytes),
                binding::storage(2, stage, false, MAP_BYTES),
            ],
        });
        let fold_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lamp maps from faces"),
            layout: &fold_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&faces),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: refresh.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: maps.as_entire_binding(),
                },
            ],
        });
        let fold = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("lamp maps from faces"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("lamp maps from faces"),
                    bind_group_layouts: &[Some(&fold_layout)],
                    immediate_size: 0,
                }),
            ),
            module: &crate::shaders::Shader::LampFold.compile(device, "lamp maps from faces"),
            entry_point: Some("fold"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            faces,
            views,
            view_layout,
            view_groups,
            refresh: refresh.clone(),
            entries_layout: entries_layout.into_raw(),
            casters,
            maps,
            fold_group,
            fold,
            recorded: Mutex::new(Recorded::default()),
        }
    }

    pub(super) fn surface(&self) -> SceneShadowSurface<'_> {
        SceneShadowSurface {
            view_layout: &self.view_layout,
            depth_format: FACES_FORMAT,
            unclipped_depth: false,
        }
    }

    /// Choose this picture's maps and casters and send them to the device.
    fn record<'a>(
        &self,
        recorded: &mut Recorded,
        due: &LampMapRefresh,
        casters: impl Iterator<Item = Caster<'a>>,
        contributed: bool,
    ) {
        let refresh = recorded.place(due, casters, contributed);
        self.queue
            .write_buffer(&self.refresh, 0, bytemuck::bytes_of(&refresh));
        let mut views = vec![[0; VIEW_STRIDE]; refresh.count[0] as usize * 6];
        for (tile, view) in views.iter_mut().enumerate() {
            let lamp = &refresh.maps[tile / 6];
            let view_record = ShadowView {
                light_view_proj: face_matrix(lamp, tile % 6).to_cols_array_2d(),
                // Every caster counts, and one that crosses the near plane is cut there.
                minimum_cast_width: [0.0, 0.0, 1.0, 0.0],
                drawn_part: shadow::kept::Patch::WHOLE.corners(),
            };
            view[..size_of::<ShadowView>()].copy_from_slice(bytemuck::bytes_of(&view_record));
        }
        self.queue
            .write_buffer(&self.views, 0, views.as_flattened());
        let entries: Vec<_> = recorded.casters.iter().map(|placed| placed.entry).collect();
        let bytes = size_of_val(entries.as_slice()) as u64;
        let held = recorded
            .entries
            .take_if(|(buffer, _)| buffer.size() >= bytes);
        let (buffer, group) = held.unwrap_or_else(|| {
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lamp casters"),
                size: bytes.next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lamp casters"),
                layout: &self.entries_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.refresh.as_entire_binding(),
                    },
                ],
            });
            (buffer, group)
        });
        self.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(&entries));
        recorded.entries = Some((buffer, group));
        recorded.refresh = Some(refresh);
    }

    fn draw(
        &self,
        recorded: &Recorded,
        refresh: &LampMapRefresh,
        pass: &mut wgpu::RenderPass<'_>,
        (instances, indices): (&wgpu::BindGroup, &wgpu::Buffer),
        contribution: Option<&dyn SceneContribution>,
    ) {
        let [count, side, columns, _] = refresh.count;
        let mut from = 0;
        for tile in 0..count * 6 {
            let end = from + recorded.casters[from..].partition_point(|placed| placed.tile == tile);
            let placed = &recorded.casters[from..end];
            if placed.is_empty() && contribution.is_none() {
                continue;
            }
            let [x, y] = [tile % columns * side, tile / columns * side];
            pass.set_viewport(x as f32, y as f32, side as f32, side as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, side, side);
            pass.set_bind_group(0, &self.view_groups[tile as usize], &[]);
            pass.set_bind_group(1, instances, &[]);
            if let Some((_, entries)) = recorded.entries.as_ref().filter(|_| !placed.is_empty()) {
                pass.set_pipeline(&self.casters);
                pass.set_bind_group(2, entries, &[]);
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            }
            for run in placed.chunk_by(|a, b| a.mesh == b.mesh) {
                let [first, count, vertex] = run[0].mesh;
                let last = u32::try_from(from + run.len()).unwrap_or(u32::MAX);
                let instances = u32::try_from(from).unwrap_or(u32::MAX)..last;
                pass.draw_indexed(
                    first..first + count,
                    i32::try_from(vertex).unwrap_or(i32::MAX),
                    instances,
                );
                from += run.len();
            }
            from = end;
            if let Some(contribution) = contribution {
                let lamp = &refresh.maps[(tile / 6) as usize];
                let face = (tile % 6) as usize;
                contribution.draw_lamp_shadow(
                    &SecondaryShadowCascade::for_lamp(face_matrix(lamp, face), lamp[0][3]),
                    pass,
                );
            }
        }
    }
}

fn face_matrix(lamp: &[[f32; 4]; 4], face: usize) -> Mat4 {
    let [x, y, z, _] = lamp[0];
    face_view(face, Vec3::new(x, y, z), lamp[2][3])
}

/// A face is a perspective, whose depth is finest beside the lamp: sixteen bits would leave
/// centimetres between two casters across a room.
pub(in crate::synthetic) const FACES_FORMAT: wgpu::TextureFormat =
    wgpu::TextureFormat::Depth32Float;
const FACES_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);
pub(super) const MAP_BYTES: u64 = size_of::<DrawnLampMaps>() as u64;

/// The graph's names for the faces and what draws them.
pub(in crate::synthetic) struct DrawnReads<'a> {
    /// The casters' rows, meshes and presentation time.
    pub(in crate::synthetic) casters: Vec<Access>,
    /// The simulation passes a contributed caster waits for.
    pub(in crate::synthetic) after: &'a [usize],
}

/// Declare the pass that draws the faces and the pass that folds them into the maps.
pub(super) fn append_graph(
    graph: &mut FrameGraph,
    prepared_keys: &mut std::collections::BTreeSet<PipelineKey>,
    base_key: PipelineKey,
    reads: DrawnReads<'_>,
) -> Result<(ResourceId, ResourceId), RenderError> {
    let owned = |serial: u64| ResourceScope::History {
        owner: FACES_OWNER + serial,
        epoch: base_key.device_generation,
        initialized: true,
    };
    let faces = graph.resource(
        ResourceDescriptor::Texture {
            dimension: crate::graph::TextureKind::D2,
            width: FACES[0],
            height: FACES[1],
            layers: 1,
            mips: 1,
            samples: 1,
            format: FACES_FORMAT,
            usage: FACES_USAGE,
        },
        owned(0),
    )?;
    let maps = graph.resource(
        ResourceDescriptor::Buffer {
            bytes: MAP_BYTES,
            usage: wgpu::BufferUsages::STORAGE,
        },
        owned(1),
    )?;
    let key = PipelineRole::LampCasters.key(base_key);
    prepared_keys.insert(key);
    let mut accesses = reads.casters;
    accesses.push(Access::new(
        faces.clone(),
        0..1,
        AccessKind::AttachmentClear,
    ));
    let drawn = graph.declare(
        PassKey::LampCasters,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses,
            external_side_effect: true,
        },
    );
    for &simulate in reads.after {
        graph.dependency(simulate, drawn)?;
    }
    let key = PipelineRole::LampMaps.key(base_key);
    prepared_keys.insert(key);
    graph.declare(
        PassKey::LampMaps,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses: vec![
                Access::new(faces.clone(), 0..1, AccessKind::SampledRead),
                Access::new(maps.clone(), 0..MAP_BYTES, AccessKind::StorageReadWrite),
            ],
            external_side_effect: true,
        },
    );
    Ok((faces, maps))
}

impl super::super::SceneContext<'_> {
    /// Draw the casters round the lamps that are due.
    pub(in crate::synthetic) fn lamp_casters(
        &mut self,
        pass: &CompiledPass,
    ) -> Result<(), RenderError> {
        let prepared = self.prepared;
        let lamps = prepared
            .lamp_shadows
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let drawn = lamps.drawn().ok_or(RenderError::GraphPassMismatch)?;
        let contribution = self
            .contribution
            .as_deref()
            .filter(|contribution| contribution.shadow_bounds().is_some());
        let mut recorded = drawn
            .recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        drawn.record(
            &mut recorded,
            &lamps.due,
            prepared.lamp_casters(),
            contribution.is_some(),
        );
        let refresh = recorded
            .refresh
            .filter(|refresh| refresh.count[0] > 0)
            .filter(|_| contribution.is_some() || !recorded.casters.is_empty());
        // Tile-based GPUs write no trustworthy time for a pass that draws nothing.
        let timings = self.timings.as_deref_mut().filter(|_| refresh.is_some());
        let mut render = pass
            .begin_render(
                self.encoder,
                [],
                Some(GraphDepthAttachment {
                    resource: self
                        .graph_ids
                        .lamp_faces
                        .as_ref()
                        .ok_or(RenderError::GraphPassMismatch)?,
                    range: 0..1,
                    view: &drawn.faces,
                    clear: 0.0,
                    renewed: false,
                }),
                self.generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        if let Some(refresh) = refresh {
            let buffers = prepared
                .mesh_arena
                .buffers()
                .ok_or(RenderError::GraphPassMismatch)?;
            drawn.draw(
                &recorded,
                &refresh,
                &mut render,
                (prepared.history.read_group(), &buffers.indices),
                contribution,
            );
        }
        Ok(())
    }
}

impl Drawn {
    /// Fold the faces that were drawn into their maps.
    pub(super) fn fold(&self, pass: &mut wgpu::ComputePass<'_>) {
        let recorded = self.recorded.lock().unwrap_or_else(PoisonError::into_inner);
        let count = recorded.refresh.map_or(0, |refresh| refresh.count[0]);
        pass.set_pipeline(&self.fold);
        pass.set_bind_group(0, &self.fold_group, &[]);
        // With no map to fill, one group that finds nothing to do still gives the pass its time.
        let side = if count == 0 { 1 } else { SIDE / GROUP };
        pass.dispatch_workgroups(side, side, count.max(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit cube that stood at `from` a tick ago and is at `to` now.
    fn cube(from: [f32; 3], to: [f32; 3]) -> InstanceRecord {
        let place = |[x, y, z]: [f32; 3]| Mat4::from_translation(Vec3::new(x, y, z));
        InstanceRecord {
            current: place(to).to_cols_array_2d(),
            previous: place(from).to_cols_array_2d(),
            ..InstanceRecord::zeroed()
        }
    }

    fn caster(row: u32, instance: &InstanceRecord) -> Caster<'_> {
        Caster {
            row,
            instance,
            mesh: [0, 36, 0],
            bounds: CasterBox::UNIT,
        }
    }

    /// Lamps of a five metre reach along the x axis, each with the map of its own number.
    fn lamps(places: &[f32]) -> LampMapRefresh {
        let mut due = LampMapRefresh::zeroed();
        for (map, &x) in (0_u8..).zip(places) {
            let at = usize::from(map);
            due.maps[at][0] = [x, 0.0, 0.0, 5.0];
            due.maps[at][1][3] = f32::from(map);
            due.count[0] += 1;
        }
        due
    }

    #[test]
    fn a_caster_is_drawn_only_on_the_sides_of_a_lamp_that_it_stands_on() {
        let faces = |at: [f32; 3]| faces_reached(&caster(0, &cube(at, at)), Vec3::ZERO, None);
        for (face, at) in [3.0, -3.0]
            .into_iter()
            .flat_map(|x| [[x, 0.0, 0.0], [0.0, x, 0.0], [0.0, 0.0, x]])
            .enumerate()
        {
            // The faces run +x, -x, +y and so on.
            assert_eq!(faces(at), 1 << (face % 3 * 2 + face / 3), "{at:?}");
        }
        let away = |x| {
            let there = cube([x, 0.0, 0.0], [x, 0.0, 0.0]);
            away_squared(world_box(&caster(0, &there), None), Vec3::ZERO)
        };
        assert!(away(7.0) > 5.0_f32.powi(2), "out of a lamp's reach");
        assert!(away(5.2) < 5.0_f32.powi(2), "its near side is in reach");
        assert_eq!(away(0.1), 0.0, "round the lamp");
        assert_eq!(faces([0.0; 3]).count_ones(), 6, "round the lamp");
        assert!(faces([2.5, 2.5, 0.0]) & 0b101 == 0b101, "across an edge");
    }

    #[test]
    fn a_lamp_is_drawn_again_only_while_something_round_it_moves() {
        let still = cube([3.0, 0.0, 0.0], [3.0, 0.0, 0.0]);
        let due = lamps(&[0.0, 20.0]);
        let mut recorded = Recorded::default();
        let mut drawn = |instances: &[InstanceRecord], contributed: bool| {
            let casters = (0..).zip(instances).map(|(row, each)| caster(row, each));
            recorded.place(&due, casters, contributed).count[0]
        };
        for _ in 0..SETTLED {
            assert_eq!(drawn(&[still], false), 2, "both are new");
        }
        assert_eq!(drawn(&[still], false), 0, "nothing has changed");
        let walks = cube([19.0, 0.0, 3.0], [19.1, 0.0, 3.0]);
        for _ in 0..2 * SETTLED {
            assert_eq!(drawn(&[still, walks], false), 1, "someone walks by one");
        }
        let gone = cube([60.0, 0.0, 0.0], [60.1, 0.0, 0.0]);
        for _ in 0..SETTLED {
            assert_eq!(drawn(&[still, gone], false), 1, "the walker has left it");
        }
        assert_eq!(drawn(&[still, gone], false), 0);
        assert_eq!(
            drawn(&[still, gone], true),
            2,
            "nobody knows what an effect casts"
        );
    }

    #[test]
    fn a_caster_is_filed_under_the_lamp_whose_map_is_drawn() {
        let [a, b] = [0.0, 20.0].map(|x| cube([x + 3.0, 0.0, 0.0], [x + 3.0, 0.0, 0.0]));
        let due = lamps(&[0.0, 20.0]);
        let mut recorded = Recorded::default();
        for _ in 0..SETTLED {
            recorded.place(&due, [caster(4, &a), caster(9, &b)].into_iter(), false);
        }
        let moved = cube([23.0, 0.0, 0.0], [23.1, 0.0, 0.0]);
        let refresh = recorded.place(&due, [caster(4, &a), caster(9, &moved)].into_iter(), false);
        assert_eq!(refresh.count[0], 1);
        assert_eq!(refresh.maps[0][0][0].to_bits(), 20.0_f32.to_bits());
        let filed: Vec<_> = recorded
            .casters
            .iter()
            .map(|placed| (placed.tile, placed.entry))
            .collect();
        assert_eq!(filed, [(0, 9)], "the only row drawn, the lamp's first face");
    }
}
