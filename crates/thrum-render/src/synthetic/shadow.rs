//! Camera-centred reverse-Z Sun cascades and one top-down caster height
//! map for the synthetic perspective view. Receivers beyond the cascades' reach
//! march the height map toward the Sun. One depth array belongs to each target;
//! the prepared pipelines and light matrices belong to its device generation and
//! checked camera sample.

use crate::binding;
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

use super::view::SyntheticView;
use super::{InstanceRecord, RenderError};
use crate::contribution::{
    SceneContribution, SceneShadowSurface, SecondaryShadowCascade, ShadowBounds, SunCasterVolume,
};
use crate::graph::{CompiledPass, GraphDepthAttachment, ResourceId};
use crate::records::{ShadowCascades, ShadowView};
use crate::shader_constants::{
    SHADOW_HEIGHT_LAYER, SHADOW_HEIGHT_SIZE, SUN_ANGULAR_RADIUS, SUN_CASCADE_COUNT,
    SUN_OUTLINE_OFFSETS, SUN_OUTLINE_RADIUS, SUN_OUTLINE_SAMPLES,
};

pub(super) const SIZE: u32 = 2048;
pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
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
// Reserve half a texel for snapping and up to 3/8 for the rotated grid.
// Round the allowance up for floating-point error, using it at every scale.
const CASCADE_CENTRE_ALLOWANCE_TEXELS: f32 = 1.0;
const MINIMUM_DEPTH_BIAS: f32 = 4e-7;
pub(super) mod cast_width;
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
}

impl FittedShadow {
    pub(super) fn caster_volume(&self, index: usize) -> SecondaryShadowCascade {
        let view = self.caster_view(index, MAPS);
        layer_volume(None, index, Mat4::from_cols_array_2d(&view.light_view_proj))
    }

    fn contains_caster(&self, instance: &InstanceRecord, caster: CasterBox) -> bool {
        let swept = caster.swept(instance);
        self.matrices[..self.count as usize]
            .iter()
            .chain(std::iter::once(&self.matrices[HEIGHT_LAYER]))
            .all(|matrix| matrix_contains_caster(*matrix, instance, caster, swept))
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
                0.0,
                0.0,
            ],
        }
    }
}

struct CascadeFit {
    matrix: Mat4,
    span: f32,
    texel: f32,
}

fn matrix_contains_caster(
    matrix: Mat4,
    instance: &InstanceRecord,
    caster: CasterBox,
    swept: Option<f32>,
) -> bool {
    let row = matrix.row(2);
    let (extent, centers) = caster.along(row.truncate(), instance, swept);
    centers.iter().all(|center| {
        let depth = row.truncate().dot(*center) + row.w;
        depth - extent >= -1e-4 && depth + extent <= 1.0 + 1e-4
    })
}

pub(super) const FILTER_SAMPLER_BINDING: u32 = 8;

#[derive(Clone)]
pub(super) struct ShadowPrepared {
    pipeline: crate::runtime::RenderPipeline,
    pipeline_two_sided: crate::runtime::RenderPipeline,
    /// For scenes that select meshes: the member list's layout, and culled
    /// and two-sided pipelines that fetch each instance from it.
    members: Option<(wgpu::BindGroupLayout, [crate::runtime::RenderPipeline; 2])>,
    cascades: Vec<Cascade>,
    refracted: Option<Cascade>,
    queue: wgpu::Queue,
    view_layout: crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
    pub(super) inputs: FitInputs,
    fitted: Box<FittedShadow>,
    pub(super) sample_buffer: wgpu::Buffer,
    pub(super) filter_sampler: wgpu::Sampler,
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

    pub(super) fn contains_caster(&self, instance: &InstanceRecord, caster: CasterBox) -> bool {
        self.fitted.contains_caster(instance, caster)
    }

    /// `casters` holds each slot's box when the scene selects meshes, and
    /// prepares the member pipelines; `None` keeps the unit cube.
    pub(super) fn new(
        device: &crate::runtime::DeviceSite,
        queue: &wgpu::Queue,
        view: &SyntheticView,
        (instances, casters): (&[InstanceRecord], Option<&[CasterBox]>),
        light_direction: Vec3,
        refraction: Option<f32>,
        instance_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, RenderError> {
        let mut inputs = FitInputs::new(view, (instances, casters), light_direction)?;
        inputs.refraction = refraction;
        let fitted = inputs.fit(None)?;
        let view_layout = caster_view_layout(device);
        let (count, reach) = inputs
            .profile
            .unwrap_or((SUN_CASCADE_COUNT, RECEIVER_REACH));
        let layers = MAPS + outline_count(count, reach) as usize * OUTLINE_EXTRA as usize;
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
        let create = |cull_mode, layout: &wgpu::PipelineLayout, entry_point| {
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("synthetic Sun caster"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = create(Some(wgpu::Face::Back), &layout, "vertex");
        let pipeline_two_sided = create(None, &layout, "vertex");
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
            let pipelines =
                [Some(wgpu::Face::Back), None].map(|cull| create(cull, &layout, "member_vertex"));
            (member_layout.into_raw(), pipelines)
        });
        let sample_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("synthetic Sun cascade samples"),
            contents: bytemuck::bytes_of(&fitted.samples),
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::COPY_DST
                | super::draw_witness_usage(),
        });
        Ok(Self {
            pipeline,
            pipeline_two_sided,
            members,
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
        })
    }

    pub(super) fn surface(&self) -> SceneShadowSurface<'_> {
        SceneShadowSurface {
            view_layout: &self.view_layout,
            depth_format: FORMAT,
        }
    }

    /// The member list's layout for the bucket route's caster bind group,
    /// when the scene selects meshes.
    pub(super) fn member_layout(&self) -> Option<&wgpu::BindGroupLayout> {
        self.members.as_ref().map(|(layout, _)| layout)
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
        casters: (&[InstanceRecord], Option<&[CasterBox]>),
        light_direction: Vec3,
    ) -> Result<(), RenderError> {
        let mut inputs = FitInputs::new(view, casters, light_direction)?;
        inputs.profile = self.inputs.profile;
        inputs.refraction = self.inputs.refraction;
        *self.fitted = inputs.fit(None)?;
        self.inputs = inputs;
        Ok(())
    }

    /// Upload the fit for this recording, including retries after discarded encoders.
    /// Extreme contributed bounds can overflow the fit. Keep the base shadows in that case.
    pub(super) fn receiver_casters(&self, view: Mat4) -> SunCasterVolume {
        let volume = SunCasterVolume::new(view, self.inputs.rotation.row(2).truncate());
        self.inputs
            .refracted_direction()
            .map_or(volume, |sun| volume.include_direction(sun))
    }

    pub(super) fn write_recording(
        &self,
        bounds: Option<ShadowBounds>,
        cascades: bool,
    ) -> Option<FittedShadow> {
        let cooked = bounds.and_then(|bounds| self.inputs.fit(Some(bounds)).ok());
        let fitted = cooked.as_ref().unwrap_or(&self.fitted);
        let (count, outlines) = if cascades {
            (self.count(), self.outline_count())
        } else {
            (0, 0)
        };
        for index in drawing_layers(count, outlines).map(|layer| layer as usize) {
            let cascade = &self.cascades[index];
            self.queue.write_buffer(
                &cascade.buffer,
                0,
                bytemuck::bytes_of(&fitted.caster_view(index, MAPS)),
            );
        }
        if let (Some(cascade), Some(view)) = (&self.refracted, fitted.refracted_view()) {
            self.queue
                .write_buffer(&cascade.buffer, 0, bytemuck::bytes_of(&view));
        }
        self.queue
            .write_buffer(&self.sample_buffer, 0, bytemuck::bytes_of(&fitted.samples));
        cooked
    }

    #[cfg(all(feature = "creation-counters", target_os = "macos"))]
    pub(super) fn inspection_volumes(
        &self,
        bounds: Option<ShadowBounds>,
    ) -> Vec<SecondaryShadowCascade> {
        let cooked = bounds.and_then(|bounds| self.inputs.fit(Some(bounds)).ok());
        let fit = cooked.as_ref().unwrap_or(&self.fitted);
        (0..fit.count as usize)
            .chain(std::iter::once(HEIGHT_LAYER))
            .map(|index| fit.caster_volume(index))
            .collect()
    }

    pub(super) fn encode_cascade(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &ShadowTarget,
        instances: &wgpu::BindGroup,
        casters: &CasterDraws<'_>,
        refracted: Option<&CasterDraws<'_>>,
        generation: u64,
        index: usize,
        compiled: &CompiledPass,
        resource: &ResourceId,
        timings: Option<(
            &mut crate::timing::GpuTimings,
            Option<&crate::timing::PassOwners>,
        )>,
        contribution: Option<CasterContribution<'_>>,
    ) -> Result<bool, RenderError> {
        let (cascade, view) = self
            .cascades
            .get(index)
            .zip(target.views.get(index))
            .ok_or(RenderError::StaleTarget)?;
        let (timings, owners) = match timings {
            Some((timings, owners)) => (Some(timings), owners),
            None => (None, None),
        };
        let mut pass = compiled
            .begin_render_with_owners(
                encoder,
                [],
                Some(GraphDepthAttachment {
                    resource,
                    range: u64::try_from(index).expect("Sun map layer index")
                        ..u64::try_from(index + 1).expect("Sun map layer index"),
                    view,
                    clear: 0.0,
                }),
                generation,
                timings,
                owners,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        let pipeline = match (casters.members, &self.members) {
            (None, _) if casters.two_sided => &self.pipeline_two_sided,
            (None, _) => &self.pipeline,
            (Some(_), Some((_, [culled, two_sided]))) => {
                if casters.two_sided {
                    two_sided
                } else {
                    culled
                }
            }
            (Some(_), None) => return Err(RenderError::GraphPassMismatch),
        };
        if index == HEIGHT_LAYER {
            // The height layer shares the allocation, with its original terrain grid.
            let size = SHADOW_HEIGHT_SIZE as f32;
            pass.set_viewport(0.0, 0.0, size, size, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, SHADOW_HEIGHT_SIZE, SHADOW_HEIGHT_SIZE);
        }
        let mut contributed = Self::draw_casters(
            &mut pass,
            pipeline,
            cascade,
            instances,
            casters,
            contribution,
        );
        if let Some(draws) = refracted {
            let view = self
                .refracted
                .as_ref()
                .ok_or(RenderError::GraphPassMismatch)?;
            let size = SHADOW_HEIGHT_SIZE as f32;
            pass.set_viewport(size, 0.0, size, size, 0.0, 1.0);
            pass.set_scissor_rect(
                SHADOW_HEIGHT_SIZE,
                0,
                SHADOW_HEIGHT_SIZE,
                SHADOW_HEIGHT_SIZE,
            );
            let extra = match contribution {
                Some(CasterContribution::Main(scene, _)) => self
                    .fitted
                    .refracted_volume()
                    .map(|volume| CasterContribution::Main(scene, volume)),
                _ => None,
            };
            contributed |= Self::draw_casters(&mut pass, pipeline, view, instances, draws, extra);
        }
        Ok(contributed)
    }

    fn draw_casters(
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &crate::runtime::RenderPipeline,
        cascade: &Cascade,
        instances: &wgpu::BindGroup,
        casters: &CasterDraws<'_>,
        contribution: Option<CasterContribution<'_>>,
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
        match contribution {
            Some(CasterContribution::Main(contribution, cascade)) => {
                contribution.draw_main_shadow(cascade, pass);
                contribution.main_shadow_drew()
            }
            Some(CasterContribution::Secondary(contribution, index, cascade)) => {
                contribution.draw_secondary_shadow(index, cascade, pass);
                false
            }
            None => false,
        }
    }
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

#[derive(Clone)]
pub(super) struct FitInputs {
    camera: Vec3,
    rotation: Mat4,
    caster_depth: Option<(f32, f32)>,
    caster_height: Option<(f32, f32)>,
    profile: Option<(u32, f32)>,
    refraction: Option<f32>,
}

impl FitInputs {
    /// Refuses a box list that does not cover every slot.
    fn new(
        view: &SyntheticView,
        (instances, casters): (&[InstanceRecord], Option<&[CasterBox]>),
        light_direction: Vec3,
    ) -> Result<Self, RenderError> {
        if casters.is_some_and(|casters| casters.len() != instances.len()) {
            return Err(RenderError::ShadowCasterCount);
        }
        let rotation = light_rotation(light_direction);
        let set = (instances, casters);
        Ok(Self {
            camera: Vec3::from_array(view.camera_position()),
            rotation,
            caster_depth: caster_depth_bounds(rotation, set),
            caster_height: caster_depth_bounds(light_rotation(Vec3::NEG_Y), set),
            profile: view.sun_shadow_profile(),
            refraction: None,
        })
    }

    fn fit(&self, bounds: Option<ShadowBounds>) -> Result<FittedShadow, RenderError> {
        let (count, reach) = self.profile.unwrap_or((SUN_CASCADE_COUNT, RECEIVER_REACH));
        let rotation = self.rotation;
        let caster_depth = match (self.caster_depth, bounds) {
            (depth, None) => depth,
            (depth, Some(bounds)) => {
                let (lo, hi) = bounds.depth_interval(depth_axis(rotation).to_array());
                if !lo.is_finite() || !hi.is_finite() {
                    return Err(RenderError::InvalidView);
                }
                Some(depth.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))))
            }
        };
        let caster_height = bounds.map_or(self.caster_height, |bounds| {
            let height = bounds.depth_interval(Vec3::Y.to_array());
            Some(
                self.caster_height
                    .map_or(height, |(lo, hi)| (lo.min(height.0), hi.max(height.1))),
            )
        });
        let (heights, height_span) = height_matrix(self.camera, caster_height)?;
        debug_assert!((heights.row(2).y * height_span - 1.0).abs() < 1e-3);
        let mut matrices = [Mat4::IDENTITY; MAPS];
        matrices[HEIGHT_LAYER] = heights;
        let mut samples = ShadowCascades {
            profile: [count as f32, reach, reach * 0.6, MAPS as f32],
            eye: self.camera.extend(0.0).to_array(),
            height_view_proj: heights.to_cols_array_2d(),
            ..bytemuck::Zeroable::zeroed()
        };
        for (index, matrix) in matrices.iter_mut().enumerate().take(count as usize) {
            let radius = cascade_radius(count, reach, index);
            let cascade = cascade_matrix(self.camera, radius, rotation, caster_depth)?;
            *matrix = if radius <= SUN_OUTLINE_RADIUS {
                shifted_matrix(cascade.matrix, SUN_OUTLINE_OFFSETS[0])
            } else {
                cascade.matrix
            };
            samples.light_view_proj[index] = matrix.to_cols_array_2d();
            samples.cascade_metrics[index] = cascade.metrics(radius);
        }
        self.fit_refracted(&mut samples)?;
        if let Some((_, max_y)) = caster_height {
            let sun_y = rotation.row(2).y;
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
        })
    }
}

fn cascade_matrix(
    eye: Vec3,
    radius: f32,
    rotation: Mat4,
    caster_depth: Option<(f32, f32)>,
) -> Result<CascadeFit, RenderError> {
    cascade_matrix_at_size(eye, radius, rotation, caster_depth, SIZE)
}

fn cascade_matrix_at_size(
    eye: Vec3,
    radius: f32,
    rotation: Mat4,
    caster_depth: Option<(f32, f32)>,
    size: u32,
) -> Result<CascadeFit, RenderError> {
    let half_width = radius
        / (1.0 - 2.0 * (CASCADE_GUARD_TEXELS + CASCADE_CENTRE_ALLOWANCE_TEXELS) / size as f32);
    let center = rotation.transform_point3(eye);
    let texel = 2.0 * half_width / size as f32;
    let x = (center.x / texel).round() * texel;
    let y = (center.y / texel).round() * texel;
    let light_view = Mat4::from_translation(Vec3::new(-x, -y, 0.0)) * rotation;
    let (caster_min, caster_max) = caster_depth.unwrap_or((-center.z - radius, -center.z + radius));
    let min_depth = (-center.z - radius).min(caster_min) - 0.5;
    let max_depth = (-center.z + radius).max(caster_max) + 0.5;
    let span = max_depth - min_depth;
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
        Vec4::new(0.0, 0.0, max_depth / span, 1.0),
    ) * light_view;
    if !matrix.is_finite() {
        return Err(RenderError::InvalidView);
    }
    Ok(CascadeFit {
        matrix,
        span,
        texel,
    })
}

/// Top-down reverse-Z orthographic map of the highest caster surface around the
/// camera, snapped to whole texels so a moving camera keeps stable heights.
fn height_matrix(eye: Vec3, caster_height: Option<(f32, f32)>) -> Result<(Mat4, f32), RenderError> {
    let rotation = light_rotation(Vec3::Y);
    let (low, high) = caster_height.unwrap_or((0.0, 1.0));
    let texel = 2.0 * HORIZON_RADIUS / SHADOW_HEIGHT_SIZE as f32;
    let center = rotation.transform_point3(eye);
    let snapped_x = (center.x / texel).round() * texel;
    let snapped_y = (center.y / texel).round() * texel;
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

/// Exact affine-box extent along light depth, shared by all cascades.
/// XY texel snapping does not change this depth axis. Each caster's box is
/// its mesh bounds, or the unit cube when the scene selects no meshes.
fn caster_depth_bounds(
    rotation: Mat4,
    (instances, casters): (&[InstanceRecord], Option<&[CasterBox]>),
) -> Option<(f32, f32)> {
    if instances.is_empty() {
        return None;
    }
    let depth_axis = depth_axis(rotation);
    let offset = -rotation.w_axis.z;
    let mut minimum = f32::INFINITY;
    let mut maximum = f32::NEG_INFINITY;
    for (slot, instance) in instances.iter().enumerate() {
        let caster = casters.map_or(CasterBox::UNIT, |casters| casters[slot]);
        let (extent, centers) = caster.along(depth_axis, instance, caster.swept(instance));
        for center in centers {
            let depth = depth_axis.dot(center) + offset;
            minimum = minimum.min(depth - extent);
            maximum = maximum.max(depth + extent);
        }
    }
    Some((minimum, maximum))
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

    #[test]
    fn sun_cascades_use_reverse_32_bit_float_depth() {
        assert_eq!(FORMAT, wgpu::TextureFormat::Depth32Float);
        let direction = Vec3::new(1.0, 0.0, 1.0).normalize();
        let matrix = cascade_matrix(Vec3::ZERO, 8.0, light_rotation(direction), None)
            .unwrap()
            .matrix;
        let receiver = matrix.project_point3(Vec3::ZERO);
        let caster = matrix.project_point3(direction);
        assert!((receiver.truncate() - caster.truncate()).length() < 1e-5);
        assert!(caster.z > receiver.z);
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
