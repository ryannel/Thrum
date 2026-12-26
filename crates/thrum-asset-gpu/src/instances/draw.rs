//! Drawing a list of model copies: rows for every copy a camera or the Sun can see, one list of
//! rows for each pass, and one instanced draw for each part, or for a model's solid parts together
//! in a Sun layer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, PoisonError};

use glam::{Mat4, Vec3, Vec4};
use thrum_asset::animation::SkinVertex;
use thrum_render::binding;
use thrum_render::contribution::{
    CasterChanges, CasterTargets, ContributionFrame, RAY_MASK_REFLECTED, RAY_OF_CARRIER,
    RayInstances, SceneShadowSurface, SceneSurface, SecondaryShadowCascade, SecondaryViewFrame,
    ShadowBounds, SunLayerKey,
};
use thrum_render::pick::{PickPass, Thing};
use thrum_render::runtime::{DeviceSite, PipelineInput, RenderPipeline};

use super::{
    BoundInstances, COPIES, Camera, InstanceClip, InstanceClips, InstanceLook, InstancePose,
    InstanceStats, Lent, ModelInstances, Picture, Shared, Stage,
};
use crate::MeshPlacement;
use crate::draw::Pipelines;
use crate::draw::model::{
    CasterVertices, ModelPart, ModelPass, ModelPipelines, Source, Surfaces, Vertices,
};
use crate::load::{GpuMesh, ResidentLook, ResidentModel, ResidentSet};
use crate::material::Target;
use crate::skin::resident::Resident;

/// One row of a frame's storage: of a matrix, or four options by their bits.
type Row = [f32; 4];

const LABEL: &str = "model instances";
const LIVE: &str = include_str!("live.wgsl");
const FORWARD: &str = include_str!("forward.wgsl");
const SHADOW: &str = include_str!("shadow.wgsl");
const MASKED: &str = include_str!("masked_shadow.wgsl");
/// Rows of one copy: its transform, the transform before it and its options.
const COPY_ROWS: usize = 7;
/// Rows of one joint.
const JOINT_ROWS: usize = 3;
const ROW_BYTES: u64 = size_of::<Row>() as u64;

const ROW_STREAM: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 4,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![7 => Uint32],
};
const POSITIONS: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 12,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
};
const ATTRIBUTES: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 12,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2],
};
const SKIN: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<SkinVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32x4, 4 => Float32x4],
};

/// WGSL of the shaded vertices, after a scene source.
fn forward_source(scene: &str) -> String {
    let cooked = crate::draw::cooked_vertex_source(scene);
    format!("{cooked}\nconst LIVE_GROUP: u32 = 3u;\n{LIVE}\n{FORWARD}")
}

/// WGSL of the casters without holes.
fn caster_source() -> String {
    format!("const LIVE_GROUP: u32 = 1u;\n{LIVE}\n{SHADOW}")
}

/// Everything that draws one kind of geometry.
struct Kind {
    models: ModelPipelines,
    shadow: CasterTargets<RenderPipeline>,
    secondary_shadows: Vec<Option<RenderPipeline>>,
}

struct Opened {
    device: wgpu::Device,
    queue: wgpu::Queue,
    rows: wgpu::BindGroupLayout,
    still: Kind,
    moving: Kind,
}

/// The pipelines of a list on one scene surface.
pub(super) fn open(surface: &SceneSurface<'_>, target: &Target) -> Box<dyn Stage> {
    let device = surface.device;
    let rows = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(LABEL),
        entries: &[binding::storage(4, wgpu::ShaderStages::VERTEX, true, 0)],
    });
    let caster = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(LABEL),
        source: wgpu::ShaderSource::Wgsl(caster_source().into()),
    });
    let kind = |forward, solid, masked, buffers: Vec<_>, cast: Vec<_>| {
        let shadow = |view: &SceneShadowSurface<'_>| {
            solid_caster(device, &rows, &caster, view, solid, &cast[..2])
        };
        Kind {
            shadow: CasterTargets::new(surface, shadow),
            secondary_shadows: surface
                .secondary_surfaces
                .iter()
                .map(|view| view.shadow.as_ref().map(shadow))
                .collect(),
            models: models(surface, target, &rows, forward, buffers, masked, cast),
        }
    };
    let still = kind(
        "live_mesh",
        "live_mesh_caster",
        "live_mesh_masked",
        vec![Some(POSITIONS), Some(ATTRIBUTES), Some(ROW_STREAM)],
        // The casters without holes read the first two.
        vec![Some(POSITIONS), Some(ROW_STREAM), Some(ATTRIBUTES)],
    );
    let moving = kind(
        "live_skin",
        "live_skin_caster",
        "live_skin_masked",
        vec![Some(SKIN), Some(ROW_STREAM)],
        vec![Some(SKIN), Some(ROW_STREAM)],
    );
    Box::new(Arc::new(Opened {
        device: wgpu::Device::clone(device),
        queue: surface.queue.clone(),
        rows: rows.into_raw(),
        still,
        moving,
    }))
}

fn solid_caster(
    device: &DeviceSite,
    rows: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    surface: &SceneShadowSurface<'_>,
    entry: &'static str,
    buffers: &[Option<wgpu::VertexBufferLayout<'static>>],
) -> RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(LABEL),
        bind_group_layouts: &[Some(surface.view_layout), Some(rows)],
        immediate_size: 0,
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(LABEL),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers,
        },
        primitive: crate::draw::caster_primitive(surface),
        depth_stencil: Some(crate::draw::caster_depth(surface)),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}

fn models(
    surface: &SceneSurface<'_>,
    target: &Target,
    rows: &PipelineInput<wgpu::BindGroupLayout>,
    entry: &'static str,
    buffers: Vec<Option<wgpu::VertexBufferLayout<'static>>>,
    masked: &'static str,
    cast: Vec<Option<wgpu::VertexBufferLayout<'static>>>,
) -> ModelPipelines {
    let layout = |view, light, material| {
        surface
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(LABEL),
                bind_group_layouts: &[Some(view), Some(light), Some(material), Some(rows)],
                immediate_size: 0,
            })
    };
    let own = layout(
        surface.view_layout,
        surface.light_layout,
        surface.material_layout,
    );
    let main = target.main.with_layout(own.clone());
    let receiver = target
        .receiver
        .as_ref()
        .map(|receiver| receiver.with_layout(own.clone()));
    let secondary: Vec<_> = surface
        .secondary_surfaces
        .iter()
        .zip(&target.secondary)
        .map(|(view, target)| {
            target.with_layout(layout(
                view.view_layout,
                view.light_layout,
                view.material_layout,
            ))
        })
        .collect();
    ModelPipelines::new(
        surface.device,
        &Surfaces {
            main: Source {
                text: surface.shader_source,
                surface: &main,
                fragment: surface.fragment_entry,
            },
            dry: surface.dry_shader_source,
            receiver: receiver.as_ref(),
            secondary: surface
                .secondary_surfaces
                .iter()
                .zip(&secondary)
                .map(|(view, surface)| Source {
                    text: view.shader_source,
                    surface,
                    fragment: view.fragment_entry,
                })
                .collect(),
            scene: surface,
            secondary_shadows: surface
                .secondary_surfaces
                .iter()
                .map(|view| view.shadow.as_ref())
                .collect(),
            material: surface.material_layout,
        },
        &Vertices {
            source: &forward_source,
            entry,
            buffers,
        },
        &CasterVertices {
            source: format!("{}\n{MASKED}", caster_source()),
            entry: masked,
            buffers: cast,
            palette: Some(rows.clone()),
        },
    )
}

impl Stage for Arc<Opened> {
    fn bind(
        &self,
        draw: &Pipelines,
        set: &ResidentSet,
        list: &ModelInstances,
    ) -> Box<dyn BoundInstances> {
        let shape = |geometry, look: &ResidentLook| {
            let ResidentLook::Model(model) = look else {
                unreachable!("an instanced placement wears its own materials");
            };
            Shape {
                wears: [false, true].map(|painted| Wear::new(draw, model, painted)),
                model: model.clone(),
                geometry,
            }
        };
        let kept = &set.demand.models;
        let mut meshes = set.meshes[set.meshes.len() - kept.len()..].iter();
        let moving = list.moving().filter(|(model, _)| kept.contains(model));
        let moving = moving.count();
        let mut skins = set.skins[set.skins.len() - moving..].iter();
        let shapes: Vec<Shapes> = list
            .models
            .iter()
            .enumerate()
            .map(|(index, model)| {
                if !kept.contains(&index) {
                    return [None, None, None];
                }
                let still = meshes
                    .next()
                    .map(|placed| shape(Geometry::Still(Arc::clone(&placed.mesh)), &placed.look));
                let skin = (!model.clips.is_empty()).then(|| skins.next()).flatten();
                let moving = skin
                    .map(|placed| shape(Geometry::Moving(Arc::clone(&placed.skin)), &placed.look));
                let worn = skin
                    .filter(|placed| placed.skin.cloth_points() > 0)
                    .map(|placed| shape(Geometry::Worn(Arc::clone(&placed.skin)), &placed.look));
                [still, moving, worn]
            })
            .collect();
        for shape in shapes.iter().flatten().flatten() {
            let kind = match shape.geometry {
                Geometry::Still(_) => &self.still,
                Geometry::Moving(_) | Geometry::Worn(_) => &self.moving,
            };
            kind.models.prepare(&shape.wears[0].parts);
        }
        let lent = shapes.iter().map(|[still, moving, _]| {
            let still = still.as_ref().and_then(|shape| match &shape.geometry {
                Geometry::Still(mesh) => Some((Arc::clone(mesh), shape.model.clone())),
                Geometry::Moving(_) | Geometry::Worn(_) => None,
            });
            let Some(Geometry::Moving(resident)) = moving.as_ref().map(|shape| &shape.geometry)
            else {
                return Lent {
                    still,
                    ..Lent::default()
                };
            };
            Lent {
                still,
                gaits: resident.locomotion.clone(),
                garments: resident.garments.clone(),
                clips: resident.product.clips().to_vec(),
            }
        });
        *list
            .shared
            .lent
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = lent.collect();
        Box::new(Bound {
            opened: Arc::clone(self),
            shared: Arc::clone(&list.shared),
            state: RefCell::new(State::new(self, shapes)),
        })
    }
}

#[derive(Clone)]
enum Geometry {
    Still(Arc<GpuMesh>),
    Moving(Arc<Resident>),
    /// A posed skin whose cloths swing: the same triangles over other vertices.
    Worn(Arc<Resident>),
}

/// One model at rest, posed, and posed with its cloths swinging.
type Shapes = [Option<Shape>; 3];

/// One model's geometry, at rest or posed, with what its copies wear in this frame.
struct Shape {
    geometry: Geometry,
    model: ResidentModel,
    /// Copies in the model's own materials, then copies painted over.
    wears: [Wear; 2],
}

/// The copies of a shape that share its bind groups, and a material row for each look.
struct Wear {
    painted: bool,
    parts: Vec<ModelPart>,
    /// One buffer for each material, with a row for each look.
    records: Vec<wgpu::Buffer>,
    room: usize,
    looks: Vec<InstanceLook>,
    known: HashMap<[u32; 8], u32>,
    /// The looks the buffers hold.
    written: Vec<InstanceLook>,
    copies: Vec<Copied>,
}

/// One copy that something in the frame can see.
#[expect(
    clippy::struct_excessive_bools,
    reason = "who sees a copy and whose it is are separate answers"
)]
struct Copied {
    key: u64,
    /// Its first row.
    row: u32,
    bounds: ShadowBounds,
    main: bool,
    casts: bool,
    /// A lamp that makes its shadows in this frame reaches it.
    by_lamp: bool,
    /// Other surfaces' rays meet it.
    traced: bool,
    /// See [`ModelInstance::of_carrier`](super::ModelInstance::of_carrier).
    of_carrier: bool,
}

impl Shape {
    /// Whether it is offered to the scene's rays, which know a model only as it stands at rest.
    fn meets_rays(&self) -> bool {
        matches!(&self.geometry, Geometry::Still(mesh) if mesh.ray_mesh.is_some())
    }
}

impl Wear {
    fn new(draw: &Pipelines, model: &ResidentModel, painted: bool) -> Self {
        let room = 1;
        let (parts, records) = draw.bind_looks(model, painted, room);
        Self {
            painted,
            parts,
            records,
            room,
            looks: Vec::new(),
            known: HashMap::new(),
            written: Vec::new(),
            copies: Vec::new(),
        }
    }

    fn look(&mut self, look: InstanceLook) -> u32 {
        let bits = match look {
            InstanceLook::Own([r, g, b]) => [r, g, b, 0.0, 0.0, 0.0, 0.0, 0.0],
            InstanceLook::Painted {
                colour: [r, g, b],
                roughness,
                metalness,
                glow: [x, y, z],
            } => [r, g, b, roughness, metalness, x, y, z],
        }
        .map(f32::to_bits);
        let looks = &mut self.looks;
        *self.known.entry(bits).or_insert_with(|| {
            looks.push(look);
            u32::try_from(looks.len() - 1).unwrap_or(0)
        })
    }

    /// Write this frame's looks when they are not those the buffers hold.
    fn write(&mut self, draw: &Pipelines, queue: &wgpu::Queue, model: &ResidentModel) {
        if self.looks.len() > self.room {
            self.room = self.looks.len().next_power_of_two();
            (self.parts, self.records) = draw.bind_looks(model, self.painted, self.room);
            self.written.clear();
        }
        if self.looks.is_empty() || self.looks == self.written {
            return;
        }
        for (material, buffer) in model.materials.iter().zip(&self.records) {
            let rows: Vec<_> = self
                .looks
                .iter()
                .map(|look| crate::draw::model::look_record(&material.material, *look))
                .collect();
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&rows));
        }
        self.written.clone_from(&self.looks);
    }
}

/// The passes that have a list of their own. A Sun layer not among them draws every caster.
#[derive(Clone, Copy, Debug, PartialEq)]
enum List {
    Main,
    View(usize),
    Sun(SunLayerKey),
    Casters,
    /// Those that lamps reach.
    Lamps,
}

/// How a copy stood in one frame.
#[derive(Clone, Copy, PartialEq)]
enum Stood {
    Rest,
    /// Posed, by the row in [`Seen::poses`] where its joints begin.
    Posed(u32),
    /// Posed where nothing saw it, so its pose was not sampled.
    Unseen,
}

impl Stood {
    /// The first row of its pose, for the shader that reads one.
    fn row(self) -> u32 {
        match self {
            Self::Posed(row) => row,
            Self::Rest | Self::Unseen => 0,
        }
    }
}

/// Where a copy was in the last submitted frame.
struct Was {
    life: u64,
    model: usize,
    /// Which of the model's [`Shapes`] it was.
    shape: usize,
    transform: [Row; 3],
    stood: Stood,
    /// Where it cast a shadow, if it did.
    cast: Option<ShadowBounds>,
}

/// One frame's copies and their poses.
#[derive(Default)]
struct Seen {
    copies: HashMap<u64, Was>,
    poses: Vec<Row>,
    /// Distinct poses among them.
    sampled: usize,
}

/// What poses one copy: its model's clips, or the joints given with the list.
#[derive(Clone, Copy)]
enum Posed<'a> {
    Clips(InstanceClips),
    /// With the points of its cloths, when they swing.
    Joints(&'a [[[f32; 4]; 4]]),
}

type PoseKey = (usize, [u32; 3], Option<[u32; 3]>, u32);

struct State {
    shapes: Vec<Shapes>,
    rows: wgpu::Buffer,
    group: wgpu::BindGroup,
    lists: wgpu::Buffer,
    /// The byte range of each list for each wear of each shape, in order.
    ranges: Vec<(List, Vec<Range<u64>>)>,
    now: Seen,
    before: Seen,
    data: Vec<Row>,
    /// Three rows for each copy whose surfaces face another way than its transform turns them.
    facing: Vec<Row>,
    entries: Vec<u32>,
    posed: HashMap<PoseKey, u32>,
    global: Vec<Mat4>,
    palette: Vec<Mat4>,
    bounds: Option<ShadowBounds>,
    stats: InstanceStats,
}

struct Bound {
    opened: Arc<Opened>,
    shared: Arc<Shared>,
    state: RefCell<State>,
}

/// The rows of an affine matrix.
fn rows(matrix: Mat4) -> [Row; 3] {
    [0, 1, 2].map(|row| matrix.row(row).to_array())
}

/// The box round a posed copy as it stands, from some of its vertices. It reads all the rows of a
/// frame, and is for whoever asks about one copy: drawing takes the box that holds every pose.
fn posed_box(data: &[Row], copy: usize, vertices: &[SkinVertex]) -> Option<ShadowBounds> {
    const LOOKED_AT: usize = 4096;
    let matrix = |first: usize| {
        let rows = data.get(first..first + 3)?;
        Some([0, 1, 2].map(|row| Vec4::from_array(rows[row])))
    };
    let turn = |[x, y, z]: [Vec4; 3], at: Vec4| Vec3::new(x.dot(at), y.dot(at), z.dot(at));
    let place = matrix(copy)?;
    let pose = data.get(copy + COPY_ROWS - 1)?[2].to_bits() as usize;
    let mut low = Vec3::INFINITY;
    let mut high = Vec3::NEG_INFINITY;
    for vertex in vertices.iter().step_by(vertices.len() / LOOKED_AT + 1) {
        let at = Vec3::from_array(vertex.position).extend(1.0);
        let mut posed = Vec3::ZERO;
        for (joint, weight) in vertex.joints.into_iter().zip(vertex.weights) {
            if weight > 0.0 {
                posed += turn(matrix(pose + joint as usize * JOINT_ROWS)?, at) * weight;
            }
        }
        let there = turn(place, posed.extend(1.0));
        (low, high) = (low.min(there), high.max(there));
    }
    ShadowBounds::new(low.to_array(), high.to_array())
}

/// The planes of a camera or view, kept for a whole list.
struct Frustum([Vec4; 6]);

impl Frustum {
    fn new(view_proj: [[f32; 4]; 4]) -> Self {
        let matrix = Mat4::from_cols_array_2d(&view_proj);
        let [x, y, z, w] = [0, 1, 2, 3].map(|row| matrix.row(row));
        Self([w + x, w - x, w + y, w - y, z, w - z])
    }

    /// Whether any of a box about `centre` may be inside.
    fn sees(&self, centre: Vec3, half: Vec3) -> bool {
        self.0.iter().all(|plane| {
            let normal = plane.truncate();
            let reach = normal.abs().dot(half);
            let guard = 1e-4 * (normal.abs().dot(centre.abs()) + plane.w.abs() + 1.0);
            normal.dot(centre) + plane.w + reach >= -guard
        })
    }
}

/// A clip's own clock at a moment, wrapped when it loops.
fn at(clip: &thrum_asset::animation::Clip, moment: InstanceClip) -> f32 {
    let seconds = if moment.seconds.is_finite() {
        moment.seconds
    } else {
        0.0
    };
    if moment.looping {
        seconds.rem_euclid(clip.duration())
    } else {
        seconds
    }
}

impl State {
    fn new(opened: &Opened, shapes: Vec<Shapes>) -> Self {
        let (rows, group) = opened.rows(256);
        Self {
            shapes,
            rows,
            group,
            lists: opened.lists(1024),
            ranges: Vec::new(),
            now: Seen::default(),
            before: Seen::default(),
            data: Vec::new(),
            facing: Vec::new(),
            entries: Vec::new(),
            posed: HashMap::new(),
            global: Vec::new(),
            palette: Vec::new(),
            bounds: None,
            stats: InstanceStats::default(),
        }
    }

    fn wears(&self) -> impl Iterator<Item = (&Shape, &Wear)> {
        self.shapes
            .iter()
            .flatten()
            .flatten()
            .flat_map(|shape| shape.wears.iter().map(move |wear| (shape, wear)))
    }

    /// Lay out every copy that something in the frame can see.
    fn collect(&mut self, list: &Picture, frame: &ContributionFrame, views: &[SecondaryViewFrame]) {
        self.data.clear();
        self.facing.clear();
        self.posed.clear();
        self.now.copies.clear();
        self.now.poses.clear();
        self.now.sampled = 0;
        self.bounds = None;
        self.stats = InstanceStats::default();
        for shape in self.shapes.iter_mut().flatten().flatten() {
            for wear in &mut shape.wears {
                wear.looks.clear();
                wear.known.clear();
                wear.copies.clear();
            }
        }
        let main = Frustum::new(frame.view_proj);
        let others: Vec<_> = views
            .iter()
            .map(|view| Frustum::new(view.record.view_proj))
            .collect();
        for copy in &list.copies {
            let Some(shapes) = self.shapes.get_mut(copy.model) else {
                continue;
            };
            let transform = Mat4::from_cols_array_2d(&copy.transform);
            let (kind, posed, reach) = match copy.pose {
                None => (0, None, 0.0),
                Some(InstancePose::Clips(clips)) => {
                    let posed = shapes[1].is_some().then_some(Posed::Clips(clips));
                    (1, posed, 0.0)
                }
                Some(InstancePose::Joints { first, reach, worn }) => {
                    let kind = if worn { 2 } else { 1 };
                    let shape = shapes[kind].as_ref();
                    let joints = shape.and_then(|shape| shape.geometry.joints(&list.joints, first));
                    (kind, joints.map(Posed::Joints), reach)
                }
            };
            let kind = if posed.is_some() { kind } else { 0 };
            let Some(shape) = &mut shapes[kind] else {
                continue;
            };
            let Some((low, high)) = shape.geometry.bounds(transform, reach) else {
                continue;
            };
            let Some(bounds) = ShadowBounds::new(low.to_array(), high.to_array()) else {
                continue;
            };
            self.stats.shown += 1;
            let (centre, half) = ((low + high) / 2.0, (high - low) / 2.0);
            let in_main = main.sees(centre, half);
            let in_view = in_main || others.iter().any(|view| view.sees(centre, half));
            let transform = rows(transform);
            // One that stays where it is keeps its place in the Sun's maps while the camera looks
            // away from its shadow.
            let rests = || {
                self.before.copies.get(&copy.key).is_some_and(|old| {
                    old.cast.is_some()
                        && old.life == copy.life
                        && old.model == copy.model
                        && old.transform == transform
                        && old.stood == Stood::Rest
                        && posed.is_none()
                })
            };
            let casts = copy.casts_shadows
                && (in_main
                    || rests()
                    || frame
                        .sun_casters
                        .iter()
                        .chain(views.iter().filter_map(|view| view.sun_casters.as_ref()))
                        .any(|volume| volume.overlaps(bounds)));
            let mut was = Was {
                life: copy.life,
                model: copy.model,
                shape: kind,
                transform,
                cast: casts.then_some(bounds),
                stood: if posed.is_some() {
                    Stood::Unseen
                } else {
                    Stood::Rest
                },
            };
            // A lamp behind the camera throws the shadow of whoever stands before it into the picture.
            let by_lamp = copy.casts_shadows && frame.lamps.reach(bounds);
            if in_view || casts || by_lamp {
                self.stats.in_view += usize::from(in_main);
                if casts {
                    self.bounds = Some(self.bounds.map_or(bounds, |all| all.union(bounds)));
                }
                if let (Some(pose), Geometry::Moving(resident) | Geometry::Worn(resident)) =
                    (posed, &shape.geometry)
                {
                    was.stood = Stood::Posed(self.now.pose(
                        &mut self.posed,
                        [&mut self.global, &mut self.palette],
                        resident,
                        copy.model,
                        &pose,
                    ));
                }
                let old = self.before.copies.get(&copy.key).filter(|old| {
                    old.life == copy.life
                        && old.model == copy.model
                        && old.shape == kind
                        && !frame.history_reset
                        && old.stood != Stood::Unseen
                });
                let painted = matches!(copy.look, InstanceLook::Painted { .. });
                let wear = &mut shape.wears[usize::from(painted)];
                // One more than its place among the rows of normals, or zero for none.
                let facing = copy.normals.map_or(0, |normals| {
                    let [x, y, z] = normals.map(|axis| Vec3::from_array(axis).extend(0.0));
                    let turned = Mat4::from_cols(x, y, z, Vec4::W);
                    self.facing.extend(rows(turned));
                    u32::try_from(self.facing.len() / 3).unwrap_or(0)
                });
                let options = [
                    wear.look(copy.look),
                    facing << 1 | u32::from(old.is_some()),
                    was.stood.row(),
                    old.map_or(0, |old| old.stood.row()),
                ];
                wear.copies.push(Copied {
                    key: copy.key,
                    row: u32::try_from(self.data.len()).unwrap_or(u32::MAX),
                    bounds,
                    main: in_main,
                    casts,
                    by_lamp,
                    traced: copy.casts_shadows,
                    of_carrier: copy.of_carrier,
                });
                self.data.extend(was.transform);
                self.data
                    .extend(old.map_or(was.transform, |old| old.transform));
                self.data.push(options.map(f32::from_bits));
            }
            self.now.copies.insert(copy.key, was);
        }
        self.stats.poses = self.now.sampled;
        // The poses follow the copies, those of the last frame after this frame's.
        let copies = self.data.len();
        let first = u32::try_from(copies).unwrap_or(u32::MAX);
        let second = first + u32::try_from(self.now.poses.len()).unwrap_or(0);
        let third = second + u32::try_from(self.before.poses.len()).unwrap_or(0);
        for options in self.data.iter_mut().skip(COPY_ROWS - 1).step_by(COPY_ROWS) {
            let [look, moved, now, before] = options.map(f32::to_bits);
            let facing = (moved >> 1).checked_sub(1).map_or(0, |at| third + at * 3);
            let placed = [look, facing << 1 | moved & 1, first + now, second + before];
            *options = placed.map(f32::from_bits);
        }
        self.data.extend_from_slice(&self.now.poses);
        self.data.extend_from_slice(&self.before.poses);
        self.data.extend_from_slice(&self.facing);
    }

    /// Write one list of rows for each pass.
    fn sort(&mut self, frame: &ContributionFrame, views: &[SecondaryViewFrame]) {
        self.entries.clear();
        let mut ranges = Vec::with_capacity(3 + views.len() + frame.sun_layers.as_slice().len());
        let mut list = |entries: &mut Vec<u32>, name, admits: &dyn Fn(&Copied) -> bool| {
            let ranges_of: Vec<_> = self
                .shapes
                .iter()
                .flatten()
                .flatten()
                .flat_map(|shape| &shape.wears)
                .map(|wear| {
                    let start = entries.len() as u64 * 4;
                    let seen = wear.copies.iter().filter(|copy| admits(copy));
                    entries.extend(seen.map(|copy| copy.row));
                    start..entries.len() as u64 * 4
                })
                .collect();
            ranges.push((name, ranges_of));
        };
        let entries = &mut self.entries;
        list(entries, List::Main, &|copy| copy.main);
        for view in views {
            let matrix = view.record.view_proj;
            list(entries, List::View(view.index), &|copy| {
                copy.bounds.overlaps_clip(matrix)
            });
        }
        let locals = views.iter().flat_map(|view| view.sun_layers.as_slice());
        for layer in frame.sun_layers.as_slice().iter().chain(locals) {
            list(entries, List::Sun(layer.key), &|copy| {
                copy.casts && layer.overlaps(copy.bounds)
            });
        }
        list(entries, List::Casters, &|copy| copy.casts);
        list(entries, List::Lamps, &|copy| copy.by_lamp);
        self.ranges = ranges;
    }
}

impl Seen {
    /// The first row of `pose`, sampled once for every copy that shares it.
    fn pose(
        &mut self,
        known: &mut HashMap<PoseKey, u32>,
        [global, palette]: [&mut Vec<Mat4>; 2],
        resident: &Resident,
        model: usize,
        pose: &Posed<'_>,
    ) -> u32 {
        let product = &resident.product;
        let pose = match pose {
            Posed::Clips(clips) => clips,
            Posed::Joints(joints) => {
                let first = self.poses.len();
                let bones = product.skeleton().joints();
                self.poses
                    .extend(joints.iter().zip(bones).flat_map(|(joint, bone)| {
                        rows(
                            Mat4::from_cols_array_2d(joint)
                                * Mat4::from_cols_array_2d(&bone.inverse_bind),
                        )
                    }));
                let points = joints.iter().skip(bones.len());
                self.poses
                    .extend(points.flat_map(|point| rows(Mat4::from_cols_array_2d(point))));
                self.sampled += 1;
                return u32::try_from(first).unwrap_or(0);
            }
        };
        let clips = product.clips();
        let moment = |of: InstanceClip| {
            let clip = of.clip.min(clips.len() - 1);
            (clip, at(&clips[clip], of))
        };
        let (to, to_seconds) = moment(pose.to);
        let blend = if pose.blend.is_finite() {
            pose.blend.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let from = pose.from.filter(|_| blend < 1.0).map(moment);
        let bits = |(clip, seconds): (usize, f32)| {
            [u32::try_from(clip).unwrap_or(0), seconds.to_bits(), 0]
        };
        let blend = if from.is_some() { blend } else { 1.0 };
        let key = (
            model,
            bits((to, to_seconds)),
            from.map(bits),
            blend.to_bits(),
        );
        *known.entry(key).or_insert_with(|| {
            // The last sample of a clip is its end, so a loop wraps its own clock above and
            // both kinds read between samples in the same way.
            if let Some((from, from_seconds)) = from {
                product.sample_clips(
                    from,
                    from_seconds,
                    false,
                    to,
                    to_seconds,
                    false,
                    blend,
                    global,
                    palette,
                );
            } else {
                product.sample_clip_from_rest(to, to_seconds, false, 1.0, global, palette);
            }
            let first = self.poses.len();
            self.poses
                .extend(palette.iter().flat_map(|joint| rows(*joint)));
            debug_assert_eq!((self.poses.len() - first) % JOINT_ROWS, 0);
            self.sampled += 1;
            u32::try_from(first).unwrap_or(0)
        })
    }
}

impl Geometry {
    /// The joints of a skin from the `first` on, and the points of its cloths when they swing, or
    /// `None` when they are not all there and finite.
    fn joints<'a>(&self, joints: &'a [[[f32; 4]; 4]], first: usize) -> Option<&'a [[[f32; 4]; 4]]> {
        let (resident, points) = match self {
            Self::Still(_) => return None,
            Self::Moving(resident) => (resident, 0),
            Self::Worn(resident) => (resident, resident.cloth_points()),
        };
        let count = resident.product.skeleton().joints().len() + points;
        let joints = joints.get(first..first.checked_add(count)?)?;
        let finite = joints.iter().flatten().flatten().all(|x| x.is_finite());
        finite.then_some(joints)
    }

    /// Bind the vertices and indices, with the `rows` of the copies to draw. `own` is whether they
    /// wear the model's own materials.
    fn bind(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: ModelPass<'_>,
        own: bool,
        rows: wgpu::BufferSlice<'_>,
    ) {
        match self {
            Self::Still(mesh) => {
                let attributes = mesh.attributes_for(own).slice(..);
                let [second, third] = match view {
                    ModelPass::Forward(_) => [attributes, rows],
                    ModelPass::Caster { .. } => [rows, attributes],
                };
                pass.set_vertex_buffer(0, mesh.positions.slice(..));
                pass.set_vertex_buffer(1, second);
                pass.set_vertex_buffer(2, third);
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            }
            Self::Moving(skin) | Self::Worn(skin) => {
                let vertices = match self {
                    Self::Worn(_) => skin.worn_vertices_for(own),
                    _ => skin.vertices_for(own),
                };
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_vertex_buffer(1, rows);
                pass.set_index_buffer(skin.indices.slice(..), wgpu::IndexFormat::Uint32);
            }
        }
    }

    /// The box a copy fills, whatever its clips do and as far as `reach` from the model's origin.
    fn bounds(&self, transform: Mat4, reach: f32) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Still(mesh) => {
                let (low, high) = mesh.caster_box?;
                crate::draw::world_box(transform, low, high)
            }
            Self::Moving(skin) | Self::Worn(skin) => {
                let half = Vec3::splat(skin.product.radius().max(reach));
                crate::draw::world_box(transform, -half, half)
            }
        }
    }
}

impl Opened {
    fn rows(&self, rows: usize) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(LABEL),
            size: rows as u64 * ROW_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &self.rows,
            entries: &[wgpu::BindGroupEntry {
                binding: 4,
                resource: buffer.as_entire_binding(),
            }],
        });
        (buffer, group)
    }

    fn lists(&self, entries: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model instance lists"),
            size: entries as u64 * 4,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
}

impl Bound {
    /// Draw one list through a pass for each kind of geometry, and count the draws.
    fn run<'a>(
        &'a self,
        list: List,
        pass: &mut wgpu::RenderPass<'_>,
        rows_group: u32,
        view: impl Fn(&'a Kind) -> Option<ModelPass<'a>>,
    ) -> usize {
        let mut state = self.state.borrow_mut();
        let ranges = state
            .ranges
            .iter()
            .find(|(name, _)| *name == list)
            .or_else(|| match list {
                List::Sun(_) => state.ranges.iter().find(|(name, _)| *name == List::Casters),
                _ => None,
            });
        let Some((_, ranges)) = ranges else { return 0 };
        let passes = [view(&self.opened.still), view(&self.opened.moving)];
        let mut draws = 0;
        for ((shape, wear), range) in state.wears().zip(ranges) {
            let kind = usize::from(!matches!(shape.geometry, Geometry::Still(_)));
            let Some(view) = passes[kind] else { continue };
            if range.is_empty() {
                continue;
            }
            shape
                .geometry
                .bind(pass, view, !wear.painted, state.lists.slice(range.clone()));
            pass.set_bind_group(rows_group, &state.group, &[]);
            let copies = u32::try_from((range.end - range.start) / 4).unwrap_or(0);
            view.draw(&wear.parts, pass, |pass, piece| {
                pass.draw_indexed(piece.indices.clone(), 0, 0..copies);
                draws += 1;
            });
        }
        state.stats.draws += draws;
        draws
    }
}

impl Bound {
    /// Draw the copies that one face of the cube round a lamp may see. There are six faces to a
    /// lamp, and most people stand on one of them.
    fn draw_round_a_lamp(
        &self,
        face: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> usize {
        let state = self.state.borrow();
        let ranges = state.ranges.iter().find(|(name, _)| *name == List::Lamps);
        let Some((_, ranges)) = ranges else { return 0 };
        let mut draws = 0;
        for ((shape, wear), range) in state.wears().zip(ranges) {
            if range.is_empty() || (face.beyond_rays() && shape.meets_rays()) {
                continue;
            }
            // A copy's place in the list is its place among those that lamps reach.
            let seen: Vec<_> = (0_u32..)
                .zip(wear.copies.iter().filter(|copy| copy.by_lamp))
                .filter(|(_, copy)| {
                    let row = copy.row as usize;
                    let foot = [0, 1, 2].map(|axis| state.data[row + axis][3]);
                    face.overlaps(copy.bounds) && !(copy.of_carrier && face.carried_by(foot))
                })
                .map(|(place, _)| place)
                .collect();
            if seen.is_empty() {
                continue;
            }
            let kind = match &shape.geometry {
                Geometry::Still(_) => &self.opened.still,
                Geometry::Moving(_) | Geometry::Worn(_) => &self.opened.moving,
            };
            let Some(solid) = kind.shadow.get(Some(face)) else {
                continue;
            };
            let view = kind.models.caster(None, Some(face), solid);
            let rows = state.lists.slice(range.clone());
            shape.geometry.bind(pass, view, !wear.painted, rows);
            pass.set_bind_group(1, &state.group, &[]);
            for run in seen.chunk_by(|one, next| one + 1 == *next) {
                view.draw(&wear.parts, pass, |pass, piece| {
                    pass.draw_indexed(piece.indices.clone(), 0, run[0]..run[run.len() - 1] + 1);
                    draws += 1;
                });
            }
        }
        draws
    }
}

impl BoundInstances for Bound {
    fn upload(&self, draw: &Pipelines, frame: &ContributionFrame, views: &[SecondaryViewFrame]) {
        let list = Arc::clone(
            &self
                .shared
                .list
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        state.collect(&list, frame, views);
        state.sort(frame, views);
        let queue = &self.opened.queue;
        for shape in state.shapes.iter_mut().flatten().flatten() {
            for wear in &mut shape.wears {
                wear.write(draw, queue, &shape.model);
            }
        }
        if state.data.is_empty() {
            return;
        }
        if state.data.len() as u64 * ROW_BYTES > state.rows.size() {
            let room = state.data.len().next_power_of_two();
            (state.rows, state.group) = self.opened.rows(room);
        }
        if state.entries.len() as u64 * 4 > state.lists.size() {
            state.lists = self.opened.lists(state.entries.len().next_power_of_two());
        }
        queue.write_buffer(&state.rows, 0, bytemuck::cast_slice(&state.data));
        queue.write_buffer(&state.lists, 0, bytemuck::cast_slice(&state.entries));
    }

    fn draw(&self, camera: Camera, pass: &mut wgpu::RenderPass<'_>) {
        let list = match camera {
            Camera::Main { .. } | Camera::Receiver => List::Main,
            Camera::Secondary(index) => List::View(index),
        };
        let draws = self.run(list, pass, 3, |kind| match camera {
            Camera::Main { dry } => Some(kind.models.forward(dry)),
            Camera::Receiver => kind.models.receiver(),
            Camera::Secondary(index) => kind.models.secondary(index),
        });
        if matches!(camera, Camera::Main { .. }) {
            self.state.borrow_mut().stats.main_draws += draws;
        }
    }

    fn draw_picked(&self, dry: bool, picked: &mut PickPass<'_, '_>) {
        let state = self.state.borrow();
        let Some((_, ranges)) = state.ranges.iter().find(|(name, _)| *name == List::Main) else {
            return;
        };
        for ((shape, wear), range) in state.wears().zip(ranges) {
            // A copy's place in the list is its place among those that the camera sees.
            let seen = (0_u32..).zip(wear.copies.iter().filter(|copy| copy.main));
            let near: Vec<_> = seen
                .filter(|(_, copy)| picked.view().reaches(copy.bounds))
                .map(|(place, copy)| (place, copy.key))
                .collect();
            if near.is_empty() {
                continue;
            }
            let kind = match &shape.geometry {
                Geometry::Still(_) => &self.opened.still,
                Geometry::Moving(_) | Geometry::Worn(_) => &self.opened.moving,
            };
            let view = kind.models.forward(dry);
            let rows = state.lists.slice(range.clone());
            shape
                .geometry
                .bind(picked.pass(), view, !wear.painted, rows);
            picked.pass().set_bind_group(3, &state.group, &[]);
            for (index, part) in (0_u32..).zip(&wear.parts) {
                view.bind(part, picked.pass());
                for &(place, key) in &near {
                    let thing = Thing::Piece {
                        system: COPIES,
                        key,
                        part: index,
                    };
                    picked.thing(thing, |pass| {
                        pass.draw_indexed(part.indices.clone(), 0, place..place + 1);
                    });
                }
            }
        }
    }

    fn copy_bounds(&self, key: u64) -> Option<ShadowBounds> {
        let state = self.state.borrow();
        let (shape, copy) = state.wears().find_map(|(shape, wear)| {
            let copy = wear.copies.iter().find(|copy| copy.key == key)?;
            Some((shape, copy))
        })?;
        match &shape.geometry {
            Geometry::Still(_) => Some(copy.bounds),
            Geometry::Moving(skin) | Geometry::Worn(skin) => {
                let vertices = match &shape.geometry {
                    // A cloth is where its points are, which may be far from the bones.
                    Geometry::Worn(_) => skin.worn_records(),
                    _ => skin.product.skin().vertices(),
                };
                posed_box(&state.data, copy.row as usize, vertices).or(Some(copy.bounds))
            }
        }
    }

    fn draw_shadow(
        &self,
        index: Option<usize>,
        cascade: Option<&SecondaryShadowCascade>,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> usize {
        if let Some(face) = cascade.filter(|cascade| cascade.round_a_lamp()) {
            return self.draw_round_a_lamp(face, pass);
        }
        let list = cascade.map_or(List::Casters, |cascade| List::Sun(cascade.key));
        self.run(list, pass, 1, |kind| {
            let solid = match index {
                None => kind.shadow.get(cascade),
                Some(index) => kind.secondary_shadows.get(index).and_then(Option::as_ref),
            }?;
            Some(kind.models.caster(index, cascade, solid))
        })
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        self.state.borrow().bounds
    }

    fn casters_beyond_rays(&self, boxes: &mut Vec<ShadowBounds>) {
        let state = self.state.borrow();
        for (_, wear) in state.wears().filter(|(shape, _)| !shape.meets_rays()) {
            let copies = wear.copies.iter().filter(|copy| copy.by_lamp);
            boxes.extend(copies.map(|copy| copy.bounds));
        }
    }

    fn ray_instances(&self, instances: &mut RayInstances<'_>) {
        let neutral = MeshPlacement::model("");
        let state = self.state.borrow();
        for (shape, wear) in state.wears() {
            let Geometry::Still(mesh) = &shape.geometry else {
                continue;
            };
            let Some(ray) = &mesh.ray_mesh else { continue };
            let colour = crate::draw::model::reflection_colour(&neutral, &shape.model);
            for copy in wear.copies.iter().filter(|copy| copy.traced) {
                let row = copy.row as usize;
                // Where it stood in the last picture comes after where it stands.
                let transforms = [row, row + 3]
                    .map(|row| std::array::from_fn(|at| state.data[row + at / 4][at % 4]));
                let mask = if copy.casts || copy.by_lamp {
                    0b11
                } else {
                    0b10
                } | RAY_MASK_REFLECTED
                    | if copy.of_carrier { RAY_OF_CARRIER } else { 0 };
                ray.offer(instances, transforms, mask, colour);
            }
        }
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        self.state.borrow().caster_changes(changes);
    }

    fn submitted(&self, history_advanced: bool) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        *self
            .shared
            .stats
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = state.stats;
        if history_advanced {
            std::mem::swap(&mut state.now, &mut state.before);
        }
    }
}

mod casts;
#[cfg(test)]
mod tests;
