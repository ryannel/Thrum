//! Camera-centred reverse-Z Sun cascades and one top-down caster height
//! map for the synthetic perspective view. Receivers beyond the cascades' reach
//! march the height map toward the Sun.
//!
//! One depth array belongs to the prepared scene and every frame draws into it. A
//! cascade's raster stands on a lattice in the light's space, so it stays put while
//! the camera and the Sun move within a step, and [`kept`] draws again only the part
//! of it where a caster moved.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::binding;
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

use super::view::SyntheticView;
use super::{InstanceRecord, RenderError};
use crate::contribution::{
    CasterChanges, SceneContribution, SceneShadowSurface, SecondaryShadowCascade, ShadowBounds,
    SunCasterVolume,
};
use crate::graph::{CompiledPass, GraphDepthAttachment, ResourceId};
use crate::records::{ShadowCascades, ShadowView};
use crate::shader_constants::{
    SHADOW_HEIGHT_LAYER, SHADOW_HEIGHT_SIZE, SHADOW_REFRACTED_SIZE, SUN_ANGULAR_RADIUS,
    SUN_CASCADE_COUNT, SUN_OUTLINE_OFFSETS, SUN_OUTLINE_RADIUS, SUN_OUTLINE_SAMPLES,
};

/// Texels across a map. A cascade needs 2,048 of them to hold its receivers with a guard round
/// them; the rest let the camera walk half a [step](CASCADE_STEP_TEXELS) before the raster moves.
pub(super) const SIZE: u32 = 2048 + CASCADE_STEP_TEXELS;
pub(super) const SAMPLE_BYTES: usize = size_of::<ShadowCascades>();
const CASTER_VIEW_BYTES: usize = size_of::<ShadowView>();
/// The caster view uniform's bytes, for graph ranges.
pub(super) const CASTER_VIEW_RANGE: u64 = CASTER_VIEW_BYTES as u64;
/// Sun cascades, then the top-down caster height map.
pub(super) const MAPS: usize = LAYERS as usize;
pub(super) const HEIGHT_LAYER: usize = SHADOW_HEIGHT_LAYER as usize;
/// The same layer count for graph ranges and pipeline roles.
pub(super) use crate::shader_constants::SHADOW_MAP_LAYERS as LAYERS;
/// Half-extent of the height map around the camera. At 1024 texels this keeps
/// 32 m terrain texels while covering peaks more than 12 km upstream.
const HORIZON_RADIUS: f32 = 16384.0;
const RECEIVER_REACH: f32 = 2048.0;
const CASCADE_GUARD_TEXELS: f32 = 16.0;
/// How far a raster moves at a time. The step is whole texels, so the edges a map draws stay on
/// the same grid across it.
const CASCADE_STEP_TEXELS: u32 = 256;
// Reserve half a step for the lattice and up to 3/8 of a texel for the rotated grid.
// Round the allowance up for floating-point error, using it at every scale.
const CASCADE_CENTRE_ALLOWANCE_TEXELS: f32 = CASCADE_STEP_TEXELS as f32 / 2.0 + 1.0;
/// The height map moves by whole texels too: 512 m at a time.
const HEIGHT_STEP_TEXELS: f32 = 16.0;
/// How far the Sun turns, in radians, before a cascade is drawn from its new place: less than a
/// twentieth of the disc's own radius, so no edge it softens can show the step.
const SUN_STEP: f32 = 2.4e-4;
/// A raster's step along the light, and the room it leaves for it at each end, in receiver radii.
const DEPTH_STEP: f32 = 0.25;
const DEPTH_ROOM: f32 = DEPTH_STEP / 2.0 + 0.01;
/// How far toward the Sun of its receivers a cascade measures depth, in receiver radii. A caster
/// farther up is held at the near end. The search for a penumbra goes to a coarser cascade for a
/// blocker 1.7 radii away, and a receiver may lie one radius up, so the held depth is never read
/// as a distance.
const UPSTREAM_RADII: f32 = 3.0;
/// The last cascade has no coarser one to ask. It reaches for its farthest caster, in doublings.
const LAST_UPSTREAM_DOUBLINGS: i32 = 4;
pub(super) mod cast_width;
pub(super) mod kept;
mod refracted;
mod secondary;
mod upload;
pub(super) use upload::layer_volume;

pub(super) const OUTLINE_EXTRA: u32 = SUN_OUTLINE_SAMPLES - 1;
pub(super) const SECONDARY_CASCADES: u32 = 2;
pub(super) const SECONDARY_LAYERS: u32 = SECONDARY_CASCADES * SUN_OUTLINE_SAMPLES;

pub(super) fn layer_sample(index: usize, base: usize) -> (usize, usize) {
    if index < base {
        (index, 0)
    } else {
        let offset = index - base;
        (
            offset / OUTLINE_EXTRA as usize,
            offset % OUTLINE_EXTRA as usize + 1,
        )
    }
}

pub(super) fn drawing_layers(count: u32, outlines: u32) -> impl Iterator<Item = u32> {
    (0..count)
        .chain(LAYERS..LAYERS + outlines * OUTLINE_EXTRA)
        .chain(std::iter::once(SHADOW_HEIGHT_LAYER))
}

pub(super) fn cascade_radius(count: u32, reach: f32, index: usize) -> f32 {
    reach / (1u32 << (count as usize - index - 1)) as f32
}

pub(super) fn outline_count(count: u32, reach: f32) -> u32 {
    u32::try_from(
        (0..count as usize)
            .take_while(|&index| cascade_radius(count, reach, index) <= SUN_OUTLINE_RADIUS)
            .count(),
    )
    .expect("outline count fits the cascade count")
}

fn shifted_matrix(matrix: Mat4, offset: [f32; 2]) -> Mat4 {
    Mat4::from_translation(Vec3::new(-offset[0], offset[1], 0.0) * (2.0 / SIZE as f32)) * matrix
}

const CAST_WIDTH_TEXELS: f32 = 1.5;

#[derive(Clone)]
struct Cascade {
    buffer: wgpu::Buffer,
    view_group: wgpu::BindGroup,
}

/// How the Sun's maps store depth on one device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DepthStore {
    /// Sixteen bits over a range as deep as the cascade is wide. The rasteriser holds a caster
    /// above the range at its near end.
    Held,
    /// Thirty-two bits over every caster in the scene, for a device that can only cut there.
    Spanned,
}

impl DepthStore {
    pub(super) fn of(features: wgpu::Features) -> Self {
        if features.contains(wgpu::Features::DEPTH_CLIP_CONTROL) {
            Self::Held
        } else {
            Self::Spanned
        }
    }

    pub(super) const fn format(self) -> wgpu::TextureFormat {
        match self {
            Self::Held => wgpu::TextureFormat::Depth16Unorm,
            Self::Spanned => wgpu::TextureFormat::Depth32Float,
        }
    }

    /// How far a stored depth may be from the depth that was drawn.
    const fn rounding(self) -> f32 {
        match self {
            Self::Held => 0.55 / 65535.0,
            Self::Spanned => 4e-7,
        }
    }

    /// The least bias a receiver needs on its own surface.
    const fn least_bias(self) -> f32 {
        match self {
            Self::Held => 1.1 / 65535.0,
            Self::Spanned => 4e-7,
        }
    }
}

/// A caster's local bounding box: the unit cube for legacy scenes, or the
/// selected arena mesh's bounds. Fits and containment transform it by the
/// instance basis, so every Sun cascade and the height layer see the caster's
/// actual extent, on screen or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CasterBox {
    pub(super) center: [f32; 3],
    pub(super) half: [f32; 3],
    pub(super) cast_width: f32,
}

impl CasterBox {
    pub(super) const UNIT: Self = Self {
        center: [0.0; 3],
        half: [1.0; 3],
        cast_width: 2.0,
    };

    pub(super) fn from_mesh(row: &super::mesh_arena::MeshRow) -> Self {
        let [minimum, maximum] = row.bounds;
        Self {
            center: std::array::from_fn(|axis| minimum[axis].midpoint(maximum[axis])),
            half: std::array::from_fn(|axis| (maximum[axis] - minimum[axis]) * 0.5),
            cast_width: row.cast_width,
        }
    }

    /// The farthest the box reaches from its instance's origin on each axis.
    pub(super) fn axis_reach(self) -> [f32; 3] {
        std::array::from_fn(|axis| self.center[axis].abs() + self.half[axis])
    }

    pub(super) fn world_cast_width(local: f32, instance: &InstanceRecord) -> f32 {
        let scale = instance.current[..3]
            .iter()
            .map(|column| Vec4::from_array(*column).truncate().length())
            .fold(f32::INFINITY, f32::min);
        local * scale
    }

    /// The ball a turning or scaling box stays inside all tick, around its
    /// instance's origin, or `None` for a box that only moves. Turning a basis
    /// changes no length in it, so the row's two stored shapes bound every one
    /// between them.
    pub(super) fn swept(self, instance: &InstanceRecord) -> Option<f32> {
        instance.basis_blends().then(|| {
            let side = self.axis_reach();
            // The farthest corner, exact for a box without shear.
            let reach = |model: &[[f32; 4]; 4]| {
                let [x, y, z] = std::array::from_fn(|axis| {
                    Vec4::from_array(model[axis]).truncate() * side[axis]
                });
                let square = x.length_squared() + y.length_squared() + z.length_squared();
                (square + 2.0 * (x.dot(y).abs() + y.dot(z).abs() + z.dot(x).abs())).sqrt()
            };
            reach(&instance.current).max(reach(&instance.previous))
        })
    }

    /// The box in the world that holds all of it at every moment of the tick, or `None` for a row
    /// that casts nothing.
    fn world(self, instance: &InstanceRecord) -> Option<ShadowBounds> {
        if !instance.casts_shadow() {
            return None;
        }
        self.filled(instance)
    }

    /// The box in the world that holds a row at every moment of the tick, whether or not it casts.
    pub(super) fn filled(self, instance: &InstanceRecord) -> Option<ShadowBounds> {
        if !instance.is_active() {
            return None;
        }
        let vector = |row: &[f32; 4]| Vec3::new(row[0], row[1], row[2]);
        let (half, offset) = if let Some(reach) = self.swept(instance) {
            (Vec3::splat(reach), Vec3::ZERO)
        } else {
            let [x, y, z, _] = &instance.current;
            let (x, y, z) = (vector(x), vector(y), vector(z));
            (
                x.abs() * self.half[0] + y.abs() * self.half[1] + z.abs() * self.half[2],
                x * self.center[0] + y * self.center[1] + z * self.center[2],
            )
        };
        let [from, to] =
            [&instance.previous[3], &instance.current[3]].map(|at| vector(at) + offset);
        ShadowBounds::new(
            (from.min(to) - half).to_array(),
            (from.max(to) + half).to_array(),
        )
    }

    /// The box's half-extent along `axis` and its centre at each translation
    /// endpoint, both in world units. The unit box reproduces the legacy cube
    /// arithmetic exactly. A turning or scaling box counts as its
    /// [swept](Self::swept) ball, so the bounds hold at every presentation alpha.
    pub(super) fn along(
        self,
        axis: Vec3,
        instance: &InstanceRecord,
        swept: Option<f32>,
    ) -> (f32, [Vec3; 2]) {
        if let Some(reach) = swept {
            let centers = [instance.previous[3], instance.current[3]]
                .map(|center| Vec4::from_array(center).truncate());
            return (reach * axis.length(), centers);
        }
        // Written out: this runs for every instance and cascade, and an unoptimised build pays for each closure.
        let [x, y, z, current] = &instance.current;
        let vector = |row: &[f32; 4]| Vec3::new(row[0], row[1], row[2]);
        let (x, y, z) = (vector(x), vector(y), vector(z));
        let extent = self.half[0] * axis.dot(x).abs()
            + self.half[1] * axis.dot(y).abs()
            + self.half[2] * axis.dot(z).abs();
        let offset = x * self.center[0] + y * self.center[1] + z * self.center[2];
        let centers = [
            vector(&instance.previous[3]) + offset,
            vector(current) + offset,
        ];
        (extent, centers)
    }
}

/// The caster set for one cascade: the arena's index buffer and either the
/// legacy cube over physical rows, or one draw per bucket over its members.
/// Membership is every admitted instance, never the camera-visible list.
pub(super) struct CasterDraws<'a> {
    pub(super) indices: &'a wgpu::Buffer,
    /// The existing caster facing rule: no culling while any instance is
    /// mirrored or degenerate.
    pub(super) two_sided: bool,
    /// The bucket route's member list, bound per draw at its segment offset.
    pub(super) members: Option<&'a wgpu::BindGroup>,
    /// Sun caster culling: this pass's culled list, bound like the member
    /// list, and its per-bucket indirect records.
    pub(super) culled: Option<(&'a wgpu::BindGroup, &'a wgpu::Buffer)>,
    pub(super) draws: &'a [CasterDraw],
}

#[derive(Clone)]
pub(super) struct CasterDraw {
    /// The bucket's index, which selects its culled indirect record.
    pub(super) bucket: u32,
    pub(super) member_offset: u32,
    pub(super) indices: std::ops::Range<u32>,
    pub(super) base_vertex: i32,
    pub(super) instances: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CasterCommand {
    Indirect {
        member_offset: u32,
        args_offset: u64,
    },
    Direct {
        member_offset: u32,
        index_start: u32,
        index_end: u32,
        base_vertex: i32,
        instances: u32,
    },
}

/// Choose the encoded Sun caster draw. Indirect submissions always run so the
/// GPU retains ownership of culled counts; direct submissions skip known
/// zero-instance draws without skipping the pass clear or contributions.
pub(super) fn caster_command(draw: &CasterDraw, culled: bool) -> Option<CasterCommand> {
    if culled {
        Some(CasterCommand::Indirect {
            member_offset: draw.member_offset,
            args_offset: u64::from(draw.bucket) * crate::visibility::ARGS_BYTES,
        })
    } else if draw.instances == 0 {
        None
    } else {
        Some(CasterCommand::Direct {
            member_offset: draw.member_offset,
            index_start: draw.indices.start,
            index_end: draw.indices.end,
            base_vertex: draw.base_vertex,
            instances: draw.instances,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum CasterContribution<'a> {
    Main(&'a dyn SceneContribution, SecondaryShadowCascade),
    Secondary(&'a dyn SceneContribution, usize, SecondaryShadowCascade),
}

#[derive(Clone)]
pub(super) struct FittedShadow {
    count: u32,
    matrices: [Mat4; MAPS],
    samples: ShadowCascades,
    held: bool,
}

impl FittedShadow {
    pub(super) fn caster_volume(&self, index: usize) -> SecondaryShadowCascade {
        let view = self.caster_view(index, MAPS);
        layer_volume(None, index, Mat4::from_cols_array_2d(&view.light_view_proj))
    }

    fn caster_view(&self, index: usize, base: usize) -> ShadowView {
        let (cascade, sample) = layer_sample(index, base);
        let metrics = self.samples.cascade_metrics.get(cascade);
        let multisampled =
            metrics.is_some_and(|metrics| metrics[0] > 0.0 && metrics[0] <= SUN_OUTLINE_RADIUS);
        let matrix = if sample == 0 {
            self.matrices[cascade]
        } else {
            let first = SUN_OUTLINE_OFFSETS[0];
            let sample = SUN_OUTLINE_OFFSETS[sample];
            shifted_matrix(
                self.matrices[cascade],
                [sample[0] - first[0], sample[1] - first[1]],
            )
        };
        ShadowView {
            light_view_proj: matrix.to_cols_array_2d(),
            minimum_cast_width: [
                metrics.map_or(0.0, |metrics| CAST_WIDTH_TEXELS * metrics[1]),
                // Cull against the union of this cascade's shifted clip rectangles.
                if multisampled { 2.0 / SIZE as f32 } else { 0.0 },
                f32::from(u8::from(self.held)),
                0.0,
            ],
            drawn_part: kept::Patch::WHOLE.corners(),
        }
    }

    /// The part of a cascade that receivers read, all of whom it finds round the eye.
    fn read_part(&self, matrix: Mat4) -> kept::Patch {
        // Two texels of the allowance are for rounding and for the outline's shifted drawings.
        let half = 1.0 - 2.0 * (CASCADE_CENTRE_ALLOWANCE_TEXELS - 2.0) / SIZE as f32;
        let eye = Vec4::from_array(self.samples.eye).truncate();
        kept::Patch::round(matrix.transform_point3(eye), half, SIZE)
    }

    /// What the air's shadow heights are made from. The tallest caster is not among it: the map
    /// it was read with stands with it, and it only ends a search early.
    fn heights_from(&self, to_sun: Vec3) -> kept::HeightsFrom {
        (
            to_sun,
            Mat4::from_cols_array_2d(&self.samples.height_view_proj),
            self.samples.horizon,
        )
    }

    /// Every sheet this fit draws, by its place in [`kept::Kept`].
    fn sheets(&self, cascades: bool) -> [Option<kept::Raster>; kept::SHEETS] {
        std::array::from_fn(|sheet| {
            let (view, texel) = match sheet {
                kept::REFRACTED => (
                    self.refracted_view().filter(|_| cascades)?,
                    self.samples.refracted_metrics[1],
                ),
                HEIGHT_LAYER => (self.caster_view(sheet, MAPS), self.samples.horizon[3]),
                _ if cascades && sheet < self.count as usize => (
                    self.caster_view(sheet, MAPS),
                    self.samples.cascade_metrics[sheet][1],
                ),
                _ => return None,
            };
            let matrix = Mat4::from_cols_array_2d(&view.light_view_proj);
            Some(kept::Raster {
                matrix,
                size: sheet_place(sheet)[1],
                texel,
                least_width: view.minimum_cast_width[0],
                read: if sheet < HEIGHT_LAYER {
                    self.read_part(matrix)
                } else {
                    kept::Patch::WHOLE
                },
            })
        })
    }
}

pub(super) const FILTER_SAMPLER_BINDING: u32 = 8;

/// Draws the scene's own casters, first without the faces turned from the light and then with.
#[derive(Clone)]
struct CasterPipelines {
    rows: [crate::runtime::RenderPipeline; 2],
    /// Fetch each instance from the member list, for scenes that select meshes.
    members: Option<[crate::runtime::RenderPipeline; 2]>,
}

impl CasterPipelines {
    fn choose(&self, casters: &CasterDraws<'_>) -> Option<&crate::runtime::RenderPipeline> {
        let set = match casters.members {
            Some(_) => self.members.as_ref()?,
            None => &self.rows,
        };
        Some(&set[usize::from(casters.two_sided)])
    }
}

#[derive(Clone)]
pub(super) struct ShadowPrepared {
    store: DepthStore,
    pipelines: CasterPipelines,
    /// The same for the near view under water, which cuts casters off at both ends of its range.
    cut: Option<CasterPipelines>,
    /// Empties the part of a map that is drawn again.
    blank: crate::runtime::RenderPipeline,
    /// For scenes that select meshes: the member list's layout.
    member_layout: Option<wgpu::BindGroupLayout>,
    cascades: Vec<Cascade>,
    refracted: Option<Cascade>,
    queue: wgpu::Queue,
    view_layout: crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
    pub(super) inputs: FitInputs,
    /// The last fit of the scene's own casters, for a contribution whose casters no map can hold.
    fitted: Box<FittedShadow>,
    pub(super) sample_buffer: wgpu::Buffer,
    pub(super) filter_sampler: wgpu::Sampler,
    /// The maps every frame of the main view draws into and reads.
    maps: ShadowTarget,
    kept: Arc<Mutex<kept::Kept>>,
}

#[derive(Clone)]
pub(super) struct ShadowTarget {
    views: Vec<wgpu::TextureView>,
    pub(super) array_view: wgpu::TextureView,
}

impl ShadowPrepared {
    pub(super) fn count(&self) -> u32 {
        self.inputs
            .profile
            .map_or(SUN_CASCADE_COUNT, |(count, _)| count)
    }

    pub(super) fn outline_count(&self) -> u32 {
        let (count, reach) = self
            .inputs
            .profile
            .unwrap_or((SUN_CASCADE_COUNT, RECEIVER_REACH));
        outline_count(count, reach)
    }

    /// `casters` holds each slot's box when the scene selects meshes, and
    /// prepares the member pipelines; `None` keeps the unit cube.
    /// `cascades` says whether anything will read the cascades.
    pub(super) fn new(
        device: &crate::runtime::DeviceSite,
        queue: &wgpu::Queue,
        view: &SyntheticView,
        (instances, casters): (&[InstanceRecord], Option<&[CasterBox]>),
        light_direction: Vec3,
        refraction: Option<f32>,
        instance_layout: &wgpu::BindGroupLayout,
        cascades: bool,
    ) -> Result<Self, RenderError> {
        let store = DepthStore::of(device.features());
        if casters.is_some_and(|casters| casters.len() != instances.len()) {
            return Err(RenderError::ShadowCasterCount);
        }
        let mut kept = kept::Kept::new(instances, casters);
        let mut inputs = FitInputs::new(view, kept.bounds(), light_direction, store);
        inputs.refraction = refraction;
        let fitted = inputs.fit(None)?;
        let view_layout = caster_view_layout(device);
        let (count, reach) = inputs
            .profile
            .unwrap_or((SUN_CASCADE_COUNT, RECEIVER_REACH));
        let layers = MAPS + outline_count(count, reach) as usize * OUTLINE_EXTRA as usize;
        let maps = ShadowTarget::new(&device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Sun shadow maps"),
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: if cascades {
                    u32::try_from(layers).expect("a handful of layers")
                } else {
                    LAYERS
                },
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: store.format(),
            usage: maps_usage(device, view),
            view_formats: &[],
        }));
        let allocate = |view: ShadowView| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("synthetic Sun cascade matrix"),
                contents: bytemuck::bytes_of(&view),
                usage: wgpu::BufferUsages::UNIFORM
                    | wgpu::BufferUsages::COPY_DST
                    | super::draw_witness_usage(),
            });
            let view_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("synthetic Sun cascade view"),
                layout: &view_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            Cascade { buffer, view_group }
        };
        let refracted = fitted.refracted_view().map(allocate);
        let cascades = (0..layers)
            .map(|index| allocate(fitted.caster_view(index, MAPS)))
            .collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("synthetic Sun shadow"),
            bind_group_layouts: &[Some(&view_layout), Some(instance_layout)],
            immediate_size: 0,
        });
        let shader = crate::shaders::Shader::Shadow.compile(device, "synthetic Sun caster");
        let depth = |depth_compare| {
            Some(wgpu::DepthStencilState {
                format: store.format(),
                depth_write_enabled: Some(true),
                depth_compare: Some(depth_compare),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            })
        };
        let vertex = |entry_point| wgpu::VertexState {
            module: &shader,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        };
        let create = |cull_mode, layout: &wgpu::PipelineLayout, entry_point, unclipped_depth| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("synthetic Sun caster"),
                layout: Some(layout),
                vertex: vertex(entry_point),
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    unclipped_depth,
                    ..Default::default()
                },
                depth_stencil: depth(wgpu::CompareFunction::Greater),
                multisample: wgpu::MultisampleState::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let blank = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("empty part of a Sun map"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("empty part of a Sun map"),
                    bind_group_layouts: &[],
                    immediate_size: 0,
                }),
            ),
            vertex: vertex("blank"),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth(wgpu::CompareFunction::Always),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let members = casters.is_some().then(|| {
            let member_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("synthetic Sun caster members"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(4),
                    },
                    count: None,
                }],
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("synthetic Sun bucket shadow"),
                bind_group_layouts: &[
                    Some(&view_layout),
                    Some(instance_layout),
                    Some(&member_layout),
                ],
                immediate_size: 0,
            });
            (member_layout.into_raw(), layout)
        });
        let faces = [Some(wgpu::Face::Back), None];
        let set = |unclipped| CasterPipelines {
            rows: faces.map(|cull| create(cull, &layout, "vertex", unclipped)),
            members: members.as_ref().map(|(_, layout)| {
                faces.map(|cull| create(cull, layout, "member_vertex", unclipped))
            }),
        };
        let pipelines = set(store == DepthStore::Held);
        let cut = (refraction.is_some() && store == DepthStore::Held).then(|| set(false));
        let sample_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("synthetic Sun cascade samples"),
            contents: bytemuck::bytes_of(&fitted.samples),
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::COPY_DST
                | super::draw_witness_usage(),
        });
        Ok(Self {
            store,
            pipelines,
            cut,
            blank,
            member_layout: members.map(|(layout, _)| layout),
            cascades,
            refracted,
            queue: queue.clone(),
            view_layout,
            inputs,
            fitted: Box::new(fitted),
            sample_buffer,
            filter_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Sun depth gather"),
                ..Default::default()
            }),
            maps,
            kept: Arc::new(Mutex::new(kept)),
        })
    }

    pub(super) fn surface(&self) -> SceneShadowSurface<'_> {
        SceneShadowSurface {
            view_layout: &self.view_layout,
            depth_format: self.store.format(),
            unclipped_depth: self.store == DepthStore::Held,
        }
    }

    /// For the near view under water, whose casters end where its range does.
    pub(super) fn submerged_surface(&self) -> Option<SceneShadowSurface<'_>> {
        self.cut.is_some().then(|| SceneShadowSurface {
            unclipped_depth: false,
            ..self.surface()
        })
    }

    pub(super) fn store(&self) -> DepthStore {
        self.store
    }

    /// The main view's maps.
    pub(super) fn maps(&self) -> &ShadowTarget {
        &self.maps
    }

    pub(super) fn kept(&self) -> MutexGuard<'_, kept::Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The member list's layout for the bucket route's caster bind group,
    /// when the scene selects meshes.
    pub(super) fn member_layout(&self) -> Option<&wgpu::BindGroupLayout> {
        self.member_layout.as_ref()
    }

    /// Each pass's caster view (light matrix and upstream clip flag), the
    /// bytes its draw reads, for the caster cull to test against.
    pub(super) fn caster_views(&self) -> Vec<&wgpu::Buffer> {
        self.cascades
            .iter()
            .take(MAPS)
            .chain(&self.refracted)
            .map(|cascade| &cascade.buffer)
            .collect()
    }

    #[cfg(feature = "creation-counters")]
    pub(super) fn drawing_views(&self, count: u32, outlines: u32) -> Vec<&wgpu::Buffer> {
        let end = MAPS + outlines as usize * OUTLINE_EXTRA as usize;
        (0..count as usize)
            .chain(MAPS..end)
            .chain(std::iter::once(HEIGHT_LAYER))
            .map(|index| &self.cascades[index].buffer)
            .chain(self.refracted.iter().map(|view| &view.buffer))
            .collect()
    }

    pub(super) fn update(
        &mut self,
        view: &SyntheticView,
        light_direction: Vec3,
        presentation_alpha: f32,
    ) -> Result<(), RenderError> {
        let casters = {
            let mut kept = self.kept();
            kept.present(presentation_alpha);
            kept.bounds()
        };
        let inputs = FitInputs {
            profile: self.inputs.profile,
            refraction: self.inputs.refraction,
            ..FitInputs::new(view, casters, light_direction, self.store)
        };
        *self.fitted = inputs.fit(None)?;
        self.inputs = inputs;
        Ok(())
    }

    /// What the maps are fitted to, with the scene's casters as they are now.
    pub(super) fn inputs(&self) -> FitInputs {
        FitInputs {
            casters: self.kept().bounds(),
            ..self.inputs
        }
    }

    pub(super) fn receiver_casters(&self, view: Mat4) -> SunCasterVolume {
        let volume = SunCasterVolume::new(view, self.inputs.rotation.row(2).truncate());
        self.inputs
            .refracted_direction()
            .map_or(volume, |sun| volume.include_direction(sun))
    }

    /// Choose what this recording draws into the maps and upload the fit, including retries after
    /// discarded encoders.
    /// Extreme contributed bounds can overflow the fit. Keep the base shadows in that case.
    /// `receivers` holds what can shade something the main view sees.
    pub(super) fn record(
        &self,
        rows: &kept::Rows<'_>,
        contribution: Option<&dyn SceneContribution>,
        receivers: &SunCasterVolume,
        cascades: bool,
    ) -> Recording {
        let inputs = self.inputs();
        let bounds = contribution.and_then(SceneContribution::shadow_bounds);
        let contributed = bounds.and_then(|bounds| inputs.fit(Some(bounds)).ok());
        let contributes = contributed.is_some();
        let left_out = bounds.is_some() && !contributes;
        let fit = contributed
            .or_else(|| inputs.fit(None).ok())
            .unwrap_or_else(|| FittedShadow::clone(&self.fitted));
        // Maps that leave its casters out hold none of them, whatever it says of them.
        let changes = contribution.filter(|_| !left_out).map(|contribution| {
            let mut changes = CasterChanges::default();
            contribution.caster_changes(&mut changes);
            changes
        });
        let (redraws, heights) = {
            let mut kept = self.kept();
            let redraws = kept.plan(&fit.sheets(cascades), rows, changes.as_ref());
            let to_sun = inputs.rotation.row(2).truncate();
            (redraws, kept.plan_heights(fit.heights_from(to_sun)))
        };
        let recording = Recording {
            fit,
            redraws,
            heights,
            contributes,
            receivers: *receivers,
        };
        let (count, outlines) = if cascades {
            (self.count(), self.outline_count())
        } else {
            (0, 0)
        };
        let layers = drawing_layers(count, outlines).map(|layer| {
            let layer = layer as usize;
            let view = recording.fit.caster_view(layer, MAPS);
            (layer_sample(layer, MAPS).0, &self.cascades[layer], view)
        });
        let refracted = self
            .refracted
            .as_ref()
            .zip(recording.fit.refracted_view())
            .map(|(cascade, view)| (kept::REFRACTED, cascade, view));
        for (sheet, cascade, view) in layers.chain(refracted) {
            if let Some(patch) = recording.redraws[sheet].patch() {
                let view = ShadowView {
                    drawn_part: patch.corners(),
                    ..view
                };
                self.queue
                    .write_buffer(&cascade.buffer, 0, bytemuck::bytes_of(&view));
            }
        }
        self.queue.write_buffer(
            &self.sample_buffer,
            0,
            bytemuck::bytes_of(&recording.fit.samples),
        );
        recording
    }

    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    pub(super) fn inspection_volumes(
        &self,
        bounds: Option<ShadowBounds>,
    ) -> Vec<SecondaryShadowCascade> {
        let cooked = bounds.and_then(|bounds| self.inputs().fit(Some(bounds)).ok());
        let fit = cooked.as_ref().unwrap_or(&self.fitted);
        (0..fit.count as usize)
            .chain(std::iter::once(HEIGHT_LAYER))
            .map(|index| fit.caster_volume(index))
            .collect()
    }

    /// Draw what is due on one layer, and say whether a contribution drew anything.
    pub(super) fn encode_layer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        instances: &wgpu::BindGroup,
        layer: &LayerDraw<'_>,
        pass: LayerPass<'_>,
    ) -> Result<bool, RenderError> {
        let index = layer.index;
        let view = layer
            .target
            .views
            .get(index)
            .ok_or(RenderError::StaleTarget)?;
        let (timings, owners) = match pass.timings {
            Some((timings, owners)) => (Some(timings), owners),
            None => (None, None),
        };
        let range = u64::try_from(index).expect("Sun map layer index");
        let mut render = pass
            .compiled
            .begin_render_with_owners(
                encoder,
                [],
                Some(GraphDepthAttachment {
                    resource: pass.resource,
                    range: range..range + 1,
                    view,
                    clear: 0.0,
                    renewed: layer.renewed,
                }),
                pass.generation,
                timings,
                owners,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        let mut contributed = false;
        for sheet in layer.sheets.iter().flatten() {
            let cascade = match sheet.sheet {
                kept::REFRACTED => self.refracted.as_ref(),
                _ => self.cascades.get(index),
            }
            .ok_or(RenderError::StaleTarget)?;
            let pipeline = match (&self.cut, sheet.sheet) {
                (Some(cut), kept::REFRACTED) => cut,
                _ => &self.pipelines,
            }
            .choose(&sheet.casters)
            .ok_or(RenderError::GraphPassMismatch)?;
            let [left, size] = sheet_place(sheet.sheet);
            let [x, y, width, height] = sheet.patch.texels(size);
            render.set_viewport(left as f32, 0.0, size as f32, size as f32, 0.0, 1.0);
            // The pass empties a layer that it renews. One texel is drawn even so: a tile-based GPU
            // writes no timestamps for a pass in which every caster turns out to be elsewhere.
            let [emptied_width, emptied_height] = if layer.renewed {
                [1, 1]
            } else {
                [width, height]
            };
            render.set_scissor_rect(left + x, y, emptied_width, emptied_height);
            render.set_pipeline(&self.blank);
            render.draw(0..3, 0..1);
            render.set_scissor_rect(left + x, y, width, height);
            contributed |= Self::draw_casters(&mut render, pipeline, cascade, instances, sheet);
        }
        Ok(contributed)
    }

    fn draw_casters(
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &crate::runtime::RenderPipeline,
        cascade: &Cascade,
        instances: &wgpu::BindGroup,
        SheetDraw {
            casters,
            contribution,
            ..
        }: &SheetDraw<'_>,
    ) -> bool {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &cascade.view_group, &[]);
        pass.set_bind_group(1, instances, &[]);
        pass.set_index_buffer(casters.indices.slice(..), wgpu::IndexFormat::Uint32);
        for draw in casters.draws {
            match caster_command(draw, casters.culled.is_some()) {
                Some(CasterCommand::Indirect {
                    member_offset,
                    args_offset,
                }) => {
                    let (list, args) = casters.culled.expect("indirect draw requires culled args");
                    pass.set_bind_group(2, list, &[member_offset]);
                    pass.draw_indexed_indirect(args, args_offset);
                }
                Some(CasterCommand::Direct {
                    member_offset,
                    index_start,
                    index_end,
                    base_vertex,
                    instances,
                }) => {
                    if let Some(members) = casters.members {
                        pass.set_bind_group(2, members, &[member_offset]);
                    }
                    pass.draw_indexed(index_start..index_end, base_vertex, 0..instances);
                }
                None => (),
            }
        }
        match *contribution {
            Some(CasterContribution::Main(contribution, cascade)) => {
                contribution.draw_main_shadow(&cascade, pass);
                contribution.main_shadow_drew()
            }
            Some(CasterContribution::Secondary(contribution, index, cascade)) => {
                contribution.draw_secondary_shadow(index, &cascade, pass);
                false
            }
            None => false,
        }
    }
}

/// Where a sheet starts on its layer, and its size. The height map and the near view under water
/// share one, side by side.
fn sheet_place(sheet: usize) -> [u32; 2] {
    match sheet {
        HEIGHT_LAYER => [0, SHADOW_HEIGHT_SIZE],
        kept::REFRACTED => [SHADOW_HEIGHT_SIZE, SHADOW_REFRACTED_SIZE],
        _ => [0, SIZE],
    }
}

fn maps_usage(device: &wgpu::Device, view: &SyntheticView) -> wgpu::TextureUsages {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    #[cfg(feature = "creation-counters")]
    if cfg!(test)
        || view.sun_shadow_readback()
        || device
            .features()
            .contains(wgpu::Features::EXPERIMENTAL_MESH_SHADER)
    {
        return usage | wgpu::TextureUsages::COPY_SRC;
    }
    #[cfg(not(feature = "creation-counters"))]
    let _ = (device, view);
    usage
}

/// What one recording draws into the main view's maps.
pub(super) struct Recording {
    fit: FittedShadow,
    redraws: [kept::Redraw; kept::SHEETS],
    heights: bool,
    contributes: bool,
    receivers: SunCasterVolume,
}

impl Recording {
    /// Whether the air's shadow heights are due.
    pub(super) fn heights(&self) -> bool {
        self.heights
    }

    /// The part of a sheet this picture draws, if any.
    pub(super) fn patch(&self, sheet: usize) -> Option<kept::Patch> {
        self.redraws[sheet].patch()
    }

    pub(super) fn whole(&self, sheet: usize) -> bool {
        matches!(
            self.redraws[sheet],
            kept::Redraw::Whole | kept::Redraw::Passing(_)
        )
    }

    /// What a contribution draws of a layer's own sheet, or of the near view under water, if it
    /// has casters.
    pub(super) fn volume(&self, sheet: usize, layer: usize) -> Option<SecondaryShadowCascade> {
        let patch = self.patch(sheet).filter(|_| self.contributes)?;
        let volume = match sheet {
            kept::REFRACTED => self.fit.refracted_volume()?,
            _ => self.fit.caster_volume(layer),
        }
        .within(patch.corners());
        Some(match self.redraws[sheet] {
            kept::Redraw::Passing(_) => volume.seen_by(&self.receivers),
            _ => volume,
        })
    }
}

/// One map drawn into a layer: the part of it that is due, and its casters.
pub(super) struct SheetDraw<'a> {
    pub(super) sheet: usize,
    pub(super) patch: kept::Patch,
    pub(super) casters: CasterDraws<'a>,
    pub(super) contribution: Option<CasterContribution<'a>>,
}

pub(super) struct LayerDraw<'a> {
    pub(super) target: &'a ShadowTarget,
    pub(super) index: usize,
    /// Nothing the layer held is kept, so the pass clears it instead of loading it.
    pub(super) renewed: bool,
    pub(super) sheets: [Option<SheetDraw<'a>>; 2],
}

/// The graph's pass for a layer, and who is timed for it.
pub(super) struct LayerPass<'a> {
    pub(super) compiled: &'a CompiledPass,
    pub(super) resource: &'a ResourceId,
    pub(super) generation: u64,
    pub(super) timings: Option<(
        &'a mut crate::timing::GpuTimings,
        Option<&'a crate::timing::PassOwners>,
    )>,
}

/// The group 0 every caster pipeline reads its light's view from, a contribution's included.
pub(super) fn caster_view_layout(
    device: &crate::runtime::DeviceSite,
) -> crate::runtime::PipelineInput<wgpu::BindGroupLayout> {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("synthetic Sun cascade view"),
        entries: &[binding::uniform(
            0,
            wgpu::ShaderStages::VERTEX | super::forward::mesh_stage_visibility(device.features()),
            CASTER_VIEW_RANGE,
        )],
    })
}

impl ShadowTarget {
    pub(super) fn new(texture: &wgpu::Texture) -> Self {
        let views = (0..texture.depth_or_array_layers())
            .map(|index| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("synthetic Sun cascade layer"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: index,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("synthetic Sun cascade array"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        Self { views, array_view }
    }
}

#[derive(Clone, Copy)]
pub(super) struct FitInputs {
    camera: Vec3,
    /// The light's space for the Sun where it is now.
    rotation: Mat4,
    /// Round every caster of the scene's own rows, wherever it is in this tick.
    casters: Option<ShadowBounds>,
    profile: Option<(u32, f32)>,
    refraction: Option<f32>,
    store: DepthStore,
}

impl FitInputs {
    fn new(
        view: &SyntheticView,
        casters: Option<ShadowBounds>,
        light_direction: Vec3,
        store: DepthStore,
    ) -> Self {
        Self {
            camera: Vec3::from_array(view.camera_position()),
            rotation: light_rotation(light_direction),
            casters,
            profile: view.sun_shadow_profile(),
            refraction: None,
            store,
        }
    }

    /// Lay the maps out round the camera. `bounds` holds what a contribution casts.
    fn fit(&self, bounds: Option<ShadowBounds>) -> Result<FittedShadow, RenderError> {
        let (count, reach) = self.profile.unwrap_or((SUN_CASCADE_COUNT, RECEIVER_REACH));
        let casters = match (self.casters, bounds) {
            (Some(own), Some(contributed)) => Some(own.union(contributed)),
            (own, contributed) => own.or(contributed),
        };
        let along = |axis: Vec3| casters.map(|casters| casters.depth_interval(axis.to_array()));
        let caster_depth = along(depth_axis(self.rotation));
        if caster_depth.is_some_and(|(near, far)| !near.is_finite() || !far.is_finite()) {
            return Err(RenderError::InvalidView);
        }
        let caster_height = along(Vec3::Y);
        let (heights, height_span) = height_matrix(self.camera, caster_height)?;
        debug_assert!((heights.row(2).y * height_span - 1.0).abs() < 1e-3);
        let mut matrices = [Mat4::IDENTITY; MAPS];
        matrices[HEIGHT_LAYER] = heights;
        let mut samples = ShadowCascades {
            profile: [count as f32, reach, reach * 0.6, MAPS as f32],
            eye: self.camera.extend(0.0).to_array(),
            height_view_proj: heights.to_cols_array_2d(),
            // Depth falls toward the Sun, so the least one is the caster highest up the light.
            height_support: [
                0.0,
                0.0,
                caster_depth.map_or(-1e30, |(nearest, _)| -nearest),
                self.store.rounding(),
            ],
            ..bytemuck::Zeroable::zeroed()
        };
        let sun = self.rotation.row(2).truncate();
        for (index, matrix) in matrices.iter_mut().enumerate().take(count as usize) {
            let radius = cascade_radius(count, reach, index);
            let raster = Raster {
                last: index + 1 == count as usize,
                ..Raster::cascade(index, radius)
            };
            let cascade = raster.fit(self.camera, raster.sun(sun), caster_depth, self.store)?;
            *matrix = if radius <= SUN_OUTLINE_RADIUS {
                shifted_matrix(cascade.matrix, SUN_OUTLINE_OFFSETS[0])
            } else {
                cascade.matrix
            };
            samples.light_view_proj[index] = matrix.to_cols_array_2d();
            samples.cascade_metrics[index] = cascade.metrics(radius, self.store);
        }
        self.fit_refracted(&mut samples)?;
        if let Some((_, max_y)) = caster_height {
            let sun_y = sun.y;
            let minimum_sun_y = sun_y * SUN_ANGULAR_RADIUS.cos()
                - (1.0 - sun_y * sun_y).max(0.0).sqrt() * SUN_ANGULAR_RADIUS.sin();
            samples.height_support[0] = max_y;
            samples.height_support[1] = minimum_sun_y;
            // Reverse-Z top-down depth is affine in world height: d = a*y + b.
            let a = heights.row(2).y;
            let b = heights.row(2).w;
            let uv_per_metre = heights.row(0).truncate().length() * 0.5;
            let texel = 2.0 * HORIZON_RADIUS / SHADOW_HEIGHT_SIZE as f32;
            samples.horizon = [a, b, uv_per_metre, texel];
        }
        Ok(FittedShadow {
            count,
            matrices,
            samples,
            held: self.store == DepthStore::Held,
        })
    }
}

/// The nearest point of a lattice. The phase sets one map's lattice apart from its neighbours', so
/// that they step at different moments and no picture has to draw them all.
fn lattice(value: f32, step: f32, phase: f32) -> f32 {
    ((value / step + phase).round() - phase) * step
}

/// One end of a range that must hold every caster, moved outward so that it seldom moves at all.
fn widened((low, high): (f32, f32)) -> (f32, f32) {
    let step = ((high - low).max(1.0) / 8.0).log2().ceil().exp2();
    (
        ((low - 0.5) / step).floor() * step,
        ((high + 0.5) / step).ceil() * step,
    )
}

/// The square of the light's space one map draws.
#[derive(Clone, Copy)]
struct Raster {
    /// Receivers this near the camera are always inside it.
    radius: f32,
    /// Texels across.
    size: u32,
    phase: f32,
    /// How far toward the Sun of its receivers it measures depth, in radii.
    upstream: f32,
    /// Whether that must reach the farthest caster.
    last: bool,
}

struct CascadeFit {
    matrix: Mat4,
    span: f32,
    texel: f32,
}

impl Raster {
    fn cascade(index: usize, radius: f32) -> Self {
        // Whole sixteenths of a step keep every cascade's texels on the grid through the origin.
        let phase = f32::from(u8::try_from(index * 5 % 16).unwrap_or(0)) / 16.0;
        Self {
            radius,
            size: SIZE,
            phase,
            upstream: UPSTREAM_RADII,
            last: false,
        }
    }

    /// The direction this map is drawn from while the Sun is near it.
    fn sun(self, direction: Vec3) -> Vec3 {
        Vec3::from_array(
            direction
                .to_array()
                .map(|lane| lattice(lane, SUN_STEP, self.phase)),
        )
        .normalize_or(direction)
    }

    /// `casters` is the depth every caster lies in along the light, which only a map that must
    /// reach them all looks at.
    fn fit(
        self,
        eye: Vec3,
        toward_sun: Vec3,
        casters: Option<(f32, f32)>,
        store: DepthStore,
    ) -> Result<CascadeFit, RenderError> {
        let Self {
            radius,
            size,
            phase,
            ..
        } = self;
        let rotation = light_rotation(toward_sun);
        let half_width = radius
            / (1.0 - 2.0 * (CASCADE_GUARD_TEXELS + CASCADE_CENTRE_ALLOWANCE_TEXELS) / size as f32);
        let centre = rotation.transform_point3(eye);
        let texel = 2.0 * half_width / size as f32;
        let step = CASCADE_STEP_TEXELS as f32 * texel;
        let [x, y] = [centre.x, centre.y].map(|at| lattice(at, step, phase));
        let depth = lattice(-centre.z, DEPTH_STEP * radius, phase);
        let mut nearest = depth - (self.upstream + DEPTH_ROOM) * radius;
        let mut farthest = depth + (1.0 + DEPTH_ROOM) * radius;
        match (store, casters) {
            (DepthStore::Held, Some((caster, _))) if self.last && caster < nearest => {
                let reach = ((depth - caster) / (self.upstream * radius)).log2().ceil();
                let reach = reach.clamp(0.0, LAST_UPSTREAM_DOUBLINGS as f32).exp2();
                nearest = depth - (self.upstream * reach + DEPTH_ROOM) * radius;
            }
            (DepthStore::Spanned, Some(casters)) if self.upstream > 1.0 => {
                let (low, high) = widened(casters);
                nearest = nearest.min(low);
                farthest = farthest.max(high);
            }
            _ => {}
        }
        let span = farthest - nearest;
        if !half_width.is_finite()
            || !texel.is_finite()
            || texel <= 0.0
            || !span.is_finite()
            || span <= 0.0
        {
            return Err(RenderError::InvalidView);
        }
        let matrix = Mat4::from_cols(
            Vec4::X / half_width,
            Vec4::Y / half_width,
            Vec4::Z / span,
            Vec4::new(0.0, 0.0, farthest / span, 1.0),
        ) * Mat4::from_translation(Vec3::new(-x, -y, 0.0))
            * rotation;
        if !matrix.is_finite() {
            return Err(RenderError::InvalidView);
        }
        Ok(CascadeFit {
            matrix,
            span,
            texel,
        })
    }
}

/// Top-down reverse-Z orthographic map of the highest caster surface around the
/// camera, snapped to whole texels so a moving camera keeps stable heights.
fn height_matrix(eye: Vec3, caster_height: Option<(f32, f32)>) -> Result<(Mat4, f32), RenderError> {
    let rotation = light_rotation(Vec3::Y);
    let (low, high) = widened(caster_height.unwrap_or((0.0, 1.0)));
    let step = HEIGHT_STEP_TEXELS * 2.0 * HORIZON_RADIUS / SHADOW_HEIGHT_SIZE as f32;
    let center = rotation.transform_point3(eye);
    let snapped_x = lattice(center.x, step, 0.0);
    let snapped_y = lattice(center.y, step, 0.0);
    let light_view = Mat4::from_translation(Vec3::new(-snapped_x, -snapped_y, 0.0)) * rotation;
    let min_depth = -high - 1.0;
    let max_depth = -low + 1.0;
    let span = max_depth - min_depth;
    if !span.is_finite() || span <= 0.0 {
        return Err(RenderError::InvalidView);
    }
    let standard = glam::camera::rh::proj::directx::orthographic(
        -HORIZON_RADIUS,
        HORIZON_RADIUS,
        -HORIZON_RADIUS,
        HORIZON_RADIUS,
        min_depth,
        max_depth,
    );
    let reverse = Mat4::from_cols(
        Vec4::X,
        Vec4::Y,
        Vec4::new(0.0, 0.0, -1.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 1.0),
    );
    let matrix = reverse * standard * light_view;
    if !matrix.to_cols_array().iter().all(|value| value.is_finite()) {
        return Err(RenderError::InvalidView);
    }
    Ok((matrix, span))
}

fn light_rotation(direction: Vec3) -> Mat4 {
    let up = if direction.cross(Vec3::Y).length_squared() < 0.01 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    glam::camera::rh::view::look_at_mat4(Vec3::ZERO, -direction, up)
}

fn depth_axis(rotation: Mat4) -> Vec3 {
    -rotation.row(2).truncate()
}

#[cfg(test)]
mod tests {
    mod disk;
    mod horizon;
    mod nested;
    mod observer;
    mod penumbra;
    mod scene_view_anchor;
    mod sun_layer_upload;

    use super::*;

    mod layout;

    /// What a device that can hold a caster at the end of a map's range fits.
    fn fit_inputs(
        view: &SyntheticView,
        set: (&[InstanceRecord], Option<&[CasterBox]>),
        sun: Vec3,
    ) -> FitInputs {
        FitInputs::new(view, casters_of(set), sun, DepthStore::Held)
    }

    fn casters_of(
        (instances, casters): (&[InstanceRecord], Option<&[CasterBox]>),
    ) -> Option<ShadowBounds> {
        kept::Kept::new(instances, casters).bounds()
    }

    /// The depth of a set of casters along the light.
    fn caster_depth_bounds(
        rotation: Mat4,
        set: (&[InstanceRecord], Option<&[CasterBox]>),
    ) -> Option<(f32, f32)> {
        Some(casters_of(set)?.depth_interval(depth_axis(rotation).to_array()))
    }

    #[test]
    fn sun_cascades_store_depth_that_rises_toward_the_sun() {
        for (features, format) in [
            (
                wgpu::Features::DEPTH_CLIP_CONTROL,
                wgpu::TextureFormat::Depth16Unorm,
            ),
            (wgpu::Features::empty(), wgpu::TextureFormat::Depth32Float),
        ] {
            let store = DepthStore::of(features);
            assert_eq!(store.format(), format);
            let direction = Vec3::new(1.0, 0.0, 1.0).normalize();
            let matrix = Raster::cascade(0, 8.0)
                .fit(Vec3::ZERO, direction, None, store)
                .unwrap()
                .matrix;
            let receiver = matrix.project_point3(Vec3::ZERO);
            let caster = matrix.project_point3(direction);
            assert!((receiver.truncate() - caster.truncate()).length() < 1e-5);
            assert!(caster.z > receiver.z);
        }
    }

    #[test]
    fn shared_caster_bounds_enclose_every_affine_cube_corner() {
        let mut instance = InstanceRecord::identity(0, 0);
        instance.current[0] = [1.3, 0.4, 0.2, 0.0];
        instance.current[1] = [-0.2, 0.8, 0.5, 0.0];
        instance.current[2] = [0.1, -0.3, 1.1, 0.0];
        instance.current[3] = [2.0, -1.0, 4.0, 1.0];
        let rotation = light_rotation(Vec3::new(0.3, -0.8, 0.6).normalize());
        let (low, high) = caster_depth_bounds(rotation, (&[instance], None)).expect("one caster");
        for bits in 0..8 {
            let local = Vec3::new(
                if bits & 1 == 0 { -1.0 } else { 1.0 },
                if bits & 2 == 0 { -1.0 } else { 1.0 },
                if bits & 4 == 0 { -1.0 } else { 1.0 },
            );
            let transform = Mat4::from_cols_array_2d(&instance.current);
            let depth = -rotation
                .transform_point3(transform.transform_point3(local))
                .z;
            assert!(depth >= low - 1e-5 && depth <= high + 1e-5);
        }
    }

    #[test]
    fn caster_bounds_hold_a_turning_box_all_tick() {
        let pose = |yaw: f32, stretch: f32| {
            let turn = glam::Mat3::from_rotation_z(yaw);
            (turn * glam::Mat3::from_diagonal(Vec3::new(stretch, 1.0, 0.3))).to_cols_array_2d()
        };
        let mut instance = InstanceRecord::identity(0, 0);
        instance.current[3][..3].copy_from_slice(&[4.0, 1.0, 0.0]);
        instance.blend_basis(pose(0.0, 3.0), pose(1.4, 2.0));
        let caster = CasterBox {
            center: [0.5, 0.0, 0.0],
            ..CasterBox::UNIT
        };
        let rotation = light_rotation(Vec3::new(0.3, -0.8, 0.6).normalize());
        let (low, high) =
            caster_depth_bounds(rotation, (&[instance], Some(&[caster]))).expect("one caster");
        for alpha in [0.0, 0.2, 0.5, 0.9, 1.0] {
            let model = Mat4::from_cols_array_2d(&instance.presented(alpha));
            for corner in 0..8 {
                let side = |axis: usize| {
                    let sign = if corner >> axis & 1 == 0 { -1.0 } else { 1.0 };
                    caster.center[axis] + sign * caster.half[axis]
                };
                let at = model.transform_point3(Vec3::new(side(0), side(1), side(2)));
                let depth = -rotation.transform_point3(at).z;
                assert!(depth >= low - 1e-5 && depth <= high + 1e-5);
            }
        }
    }

    #[test]
    fn caster_bounds_use_rendered_basis_at_both_translation_endpoints() {
        let mut instance = InstanceRecord::identity(0, 0);
        instance.current[0][0] = 2.0;
        instance.previous[0][0] = 0.1;
        instance.previous[3][0] = 8.0;
        let rotation = light_rotation(Vec3::new(0.3, -0.8, 0.6).normalize());
        let (low, high) = caster_depth_bounds(rotation, (&[instance], None)).expect("one caster");
        for center in [instance.previous[3], instance.current[3]] {
            let mut model = instance.current;
            model[3] = center;
            let transform = Mat4::from_cols_array_2d(&model);
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    for z in [-1.0, 1.0] {
                        let depth = -rotation
                            .transform_point3(transform.transform_point3(Vec3::new(x, y, z)))
                            .z;
                        assert!(depth >= low - 1e-5 && depth <= high + 1e-5);
                    }
                }
            }
        }
    }
}
