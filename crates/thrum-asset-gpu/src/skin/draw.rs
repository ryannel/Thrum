mod casts;
pub(crate) mod far;
mod requests;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use thrum_animation::Tier;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3, Vec4};
use thrum_asset::animation::SkinVertex;
use thrum_render::{
    binding,
    contribution::{
        CasterTargets, ContributionFrame, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
        SecondaryViewFrame, ShadowBounds,
    },
    runtime::DeviceSite,
};

use super::{
    AnimationSample, AnimationStats, DeformedVertex, SkinnedPlacement, SkinningPath,
    SkinningSelection, resident::Resident, selection::COMPUTE_WORKGROUP_SIZE,
};

use crate::draw::model::{
    CasterVertices, Look, ModelPart, ModelPass, ModelPipelines, Source, Surfaces, Vertices,
};

const LABEL: &str = "cooked skin";
pub(crate) const COST_PASS: &str = "skinned draw";
const DEFORM: &str = include_str!("deform.wgsl");
const COMPUTE: &str = include_str!("compute.wgsl");
const FORWARD: &str = include_str!("forward.wgsl");
const PRESKINNED_FORWARD: &str = include_str!("preskinned_forward.wgsl");
const SHADOW: &str = include_str!("shadow.wgsl");
const PRESKINNED_SHADOW: &str = include_str!("preskinned_shadow.wgsl");

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct Header {
    current_model: [[f32; 4]; 4],
    history_model: [[f32; 4]; 4],
    flags: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PaletteJoint {
    current: [[f32; 4]; 4],
    previous: [[f32; 4]; 4],
}

struct ComputeSkin {
    layout: wgpu::BindGroupLayout,
    pipeline: thrum_render::runtime::ComputePipeline,
}

impl ComputeSkin {
    fn new(device: &DeviceSite) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cooked skin compute"),
            entries: &[
                binding::storage(0, wgpu::ShaderStages::COMPUTE, true, 0),
                binding::storage(1, wgpu::ShaderStages::COMPUTE, true, 0),
                binding::storage(2, wgpu::ShaderStages::COMPUTE, false, 0),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cooked skin compute"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cooked skin compute"),
            source: wgpu::ShaderSource::Wgsl(format!("{DEFORM}\n{COMPUTE}").into()),
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("cooked skin compute"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("skin_compute"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            layout: layout.into_raw(),
            pipeline,
        }
    }
}

pub(crate) struct Pipelines {
    selection: SkinningSelection,
    compute: Option<ComputeSkin>,
    far: Option<far::Far>,
    layout: wgpu::BindGroupLayout,
    main: thrum_render::runtime::RenderPipeline,
    dry: Option<thrum_render::runtime::RenderPipeline>,
    receiver: Option<thrum_render::runtime::RenderPipeline>,
    secondary: Vec<thrum_render::runtime::RenderPipeline>,
    shadow: CasterTargets<thrum_render::runtime::RenderPipeline>,
    secondary_shadow: Vec<Option<thrum_render::runtime::RenderPipeline>>,
    /// Built only when the configuration places a skin that wears its own materials.
    models: Option<Box<ModelPipelines>>,
}

/// What draws the skins of one pass: a pipeline for the textures a caller named, and one for
/// each finish of a model's own materials.
#[derive(Clone, Copy)]
struct SkinPass<'a> {
    named: &'a thrum_render::runtime::RenderPipeline,
    model: Option<ModelPass<'a>>,
}

fn maybe_translucent(source: &str, translucent: bool) -> std::borrow::Cow<'_, str> {
    if translucent {
        thrum_render::contribution::compose_translucent(source.to_owned()).into()
    } else {
        source.into()
    }
}

impl Pipelines {
    pub(crate) fn new(
        surface: &SceneSurface<'_>,
        targets: &crate::material::Target,
        placements: &[SkinnedPlacement],
        selection: SkinningSelection,
    ) -> Self {
        let tiers = placements.iter().any(|placement| placement.tiers);
        let translucent = placements
            .iter()
            .any(|placement| placement.geometry.transmission > 0.0);
        let models = placements
            .iter()
            .any(|placement| placement.geometry.own_materials);
        let scene = SkinnedScene {
            surface,
            targets,
            translucent,
            models,
            selection,
        };
        let preskinned = selection.path == SkinningPath::ComputeOnce;
        let mut result = Self::build(&scene, false, preskinned);
        if preskinned {
            result.compute = Some(ComputeSkin::new(surface.device));
        }
        if tiers {
            result.far = Some(far::Far::new(
                surface.device,
                Self::build(&scene, true, false),
                surface.downlevel,
            ));
        }
        result
    }

    pub(crate) const fn selection(&self) -> SkinningSelection {
        self.selection
    }

    pub(crate) const fn uses_compute_skinning(&self) -> bool {
        self.compute.is_some()
    }

    pub(crate) fn skin_compute(
        &self,
        instances: &[Instance],
        pass: &mut wgpu::ComputePass<'_>,
    ) -> usize {
        let Some(compute) = &self.compute else {
            return 0;
        };
        let mut selected = instances
            .iter()
            .filter(|instance| instance.needs_compute_skin())
            .peekable();
        if selected.peek().is_none() {
            return 0;
        }
        pass.set_pipeline(&compute.pipeline);
        let mut dispatched = 0;
        for instance in selected {
            if let Some(group) = &instance.compute_group {
                let workgroups = instance
                    .resident
                    .vertex_count
                    .div_ceil(COMPUTE_WORKGROUP_SIZE);
                if workgroups > 0 {
                    pass.set_bind_group(0, group, &[]);
                    pass.dispatch_workgroups(workgroups, 1, 1);
                    dispatched += 1;
                }
            }
        }
        dispatched
    }

    fn build(scene: &SkinnedScene<'_>, textured: bool, preskinned: bool) -> Self {
        let &SkinnedScene {
            surface,
            targets,
            translucent,
            models,
            selection,
        } = scene;
        let device = surface.device;
        let mut entries = vec![binding::storage(4, wgpu::ShaderStages::VERTEX, true, 0)];
        if textured {
            entries.push(binding::texture(
                5,
                wgpu::ShaderStages::VERTEX,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            ));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &entries,
        });
        let groups = [
            Some(surface.view_layout),
            Some(surface.light_layout),
            Some(surface.material_layout),
            Some(&layout),
        ];
        let main_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(LABEL),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let main_source = maybe_translucent(surface.shader_source, translucent);
        // Use the entry from each original scene shader. A rigid placement may
        // select the detail variant on the shared attachment target.
        let main = forward(
            textured,
            preskinned,
            device,
            &main_layout,
            &targets.main,
            &main_source,
            surface.fragment_entry,
        );
        let dry_source = surface
            .dry_shader_source
            .map(|source| maybe_translucent(source, translucent));
        let dry = dry_source.as_ref().map(|dry_source| {
            forward(
                textured,
                preskinned,
                device,
                &main_layout,
                &targets.main,
                dry_source,
                surface.fragment_entry,
            )
        });
        let receiver = targets.receiver.as_ref().map(|target| {
            forward(
                textured,
                preskinned,
                device,
                &main_layout,
                target,
                &main_source,
                target.fragment_entry,
            )
        });
        let mut secondary_surfaces = Vec::new();
        let secondary = surface
            .secondary_surfaces
            .iter()
            .zip(&targets.secondary)
            .map(|(view, target)| {
                let sec_source = maybe_translucent(view.shader_source, translucent);
                let pipeline_layout =
                    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some(LABEL),
                        bind_group_layouts: &[
                            Some(view.view_layout),
                            Some(view.light_layout),
                            Some(view.material_layout),
                            Some(&layout),
                        ],
                        immediate_size: 0,
                    });
                let pipeline = forward(
                    textured,
                    preskinned,
                    device,
                    &pipeline_layout,
                    target,
                    &sec_source,
                    view.fragment_entry,
                );
                secondary_surfaces.push((sec_source, target.with_layout(pipeline_layout)));
                pipeline
            })
            .collect();
        let shadow = CasterTargets::new(surface, |view| {
            caster(device, &layout, view, textured, preskinned)
        });
        let secondary_shadow = surface
            .secondary_surfaces
            .iter()
            .map(|view| {
                view.shadow
                    .as_ref()
                    .map(|view| caster(device, &layout, view, textured, preskinned))
            })
            .collect();
        let models = models.then(|| {
            let main = targets.main.with_layout(main_layout.clone());
            let receiver = targets
                .receiver
                .as_ref()
                .map(|receiver| receiver.with_layout(main_layout.clone()));
            ModelPipelines::new(
                device,
                &Surfaces {
                    main: Source {
                        text: &main_source,
                        surface: &main,
                        fragment: surface.fragment_entry,
                    },
                    dry: dry_source.as_deref(),
                    receiver: receiver.as_ref(),
                    secondary: surface
                        .secondary_surfaces
                        .iter()
                        .zip(&secondary_surfaces)
                        .map(|(view, (text, surface))| Source {
                            text,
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
                    source: &|scene| vertex_source(scene, textured, preskinned),
                    entry: "skin_forward",
                    buffers: vec![Some(vertex_buffer(preskinned))],
                },
                &CasterVertices {
                    source: format!(
                        "{}\n{}",
                        caster_source(textured, preskinned),
                        masked_caster_source(textured, preskinned)
                    ),
                    entry: "masked_vertex",
                    buffers: vec![Some(vertex_buffer(preskinned))],
                    palette: Some(layout.clone()),
                },
            )
        });
        Self {
            selection,
            compute: None,
            far: None,
            layout: layout.into_raw(),
            main,
            dry,
            receiver,
            secondary,
            shadow,
            secondary_shadow,
            models: models.map(Box::new),
        }
    }

    /// Compile what `parts` need now, at the frame boundary that binds them.
    pub(crate) fn prepare_models(&self, parts: &[ModelPart], tiers: bool) {
        let far = self.far.as_ref().filter(|_| tiers);
        for pipelines in std::iter::once(self).chain(far.map(|far| &*far.render)) {
            if let Some(models) = &pipelines.models {
                models.prepare(parts);
            }
        }
    }

    fn camera(&self, dry: bool) -> SkinPass<'_> {
        SkinPass {
            named: self.dry.as_ref().filter(|_| dry).unwrap_or(&self.main),
            model: self.models.as_ref().map(|models| models.forward(dry)),
        }
    }

    fn ambient_receiver(&self) -> Option<SkinPass<'_>> {
        Some(SkinPass {
            named: self.receiver.as_ref()?,
            model: self.models.as_deref().and_then(ModelPipelines::receiver),
        })
    }

    fn secondary_camera(&self, index: usize) -> Option<SkinPass<'_>> {
        Some(SkinPass {
            named: self.secondary.get(index)?,
            model: self
                .models
                .as_ref()
                .and_then(|models| models.secondary(index)),
        })
    }

    /// The pass `cascade` of the main scene, or of secondary view `index`.
    fn casters(
        &self,
        index: Option<usize>,
        cascade: Option<&SecondaryShadowCascade>,
    ) -> Option<SkinPass<'_>> {
        let named = match index {
            None => self.shadow.get(cascade),
            Some(index) => self.secondary_shadow.get(index).and_then(Option::as_ref),
        }?;
        Some(SkinPass {
            named,
            model: self
                .models
                .as_ref()
                .map(|models| models.caster(index, cascade, named)),
        })
    }

    pub(crate) fn draw(
        &self,
        instances: &[Instance],
        pass: &mut wgpu::RenderPass<'_>,
        dry: bool,
    ) -> usize {
        let near = Self::draw_colour(self.camera(dry), instances, pass, None);
        let _ = self.draw_far(instances, pass, far::View::Camera(None), |p| {
            Some(p.camera(dry))
        });
        near
    }

    pub(crate) fn draw_receiver(&self, instances: &[Instance], pass: &mut wgpu::RenderPass<'_>) {
        if let Some(view) = self.ambient_receiver() {
            let _ = Self::draw_colour(view, instances, pass, None);
            let _ = self.draw_far(
                instances,
                pass,
                far::View::Camera(None),
                Self::ambient_receiver,
            );
        }
    }

    pub(crate) fn draw_secondary(
        &self,
        instances: &[Instance],
        pass: &mut wgpu::RenderPass<'_>,
        index: usize,
    ) -> usize {
        if let Some(view) = self.secondary_camera(index) {
            let near = Self::draw_colour(view, instances, pass, Some(index));
            let _ = self.draw_far(instances, pass, far::View::Camera(Some(index)), |p| {
                p.secondary_camera(index)
            });
            near
        } else {
            0
        }
    }

    fn draw_colour(
        view: SkinPass<'_>,
        instances: &[Instance],
        pass: &mut wgpu::RenderPass<'_>,
        index: Option<usize>,
    ) -> usize {
        view.draw(instances, pass, 3, |instance| {
            let visible = instance.visible.get();
            index.map_or(visible.main, |i| visible.in_view(i))
        })
    }

    pub(crate) fn draw_shadow(
        &self,
        instances: &[Instance],
        pass: &mut wgpu::RenderPass<'_>,
        secondary: Option<usize>,
        cascade: Option<SecondaryShadowCascade>,
    ) -> usize {
        let key = cascade.map_or(thrum_render::contribution::SunLayerKey::Height, |c| c.key);
        let far = self.draw_far(instances, pass, far::View::Sun(key), |p| {
            p.casters(secondary, cascade.as_ref())
        });
        let Some(view) = self.casters(secondary, cascade.as_ref()) else {
            return 0;
        };
        far + view.draw(instances, pass, 1, |instance| {
            instance.caster.get().is_some_and(|bounds| {
                cascade.is_none_or(|view| {
                    view.overlaps(bounds)
                        && (!instance.placement.tiers || instance.requests.borrow().casts(view.key))
                })
            })
        })
    }
}

impl SkinPass<'_> {
    /// Draw the near instances `admits`, binding their palettes at `palette_group`. A Sun pass
    /// binds them at 1, and a camera at 3 with the material at 2.
    fn draw(
        self,
        instances: &[Instance],
        pass: &mut wgpu::RenderPass<'_>,
        palette_group: u32,
        admits: impl Fn(&Instance) -> bool,
    ) -> usize {
        let near = |instance: &&Instance| instance.far.get().is_none() && admits(instance);
        let mut count = 0;
        for instance in instances.iter().filter(near) {
            let Some(material) = instance.look.named() else {
                continue;
            };
            if count == 0 {
                pass.set_pipeline(self.named);
            }
            if palette_group == 3 {
                pass.set_bind_group(2, material, &[]);
            }
            instance.bind_draw(pass, palette_group);
            pass.draw_indexed(0..instance.resident.count, 0, 0..1);
            count += 1;
        }
        let Some(model) = self.model else {
            return count;
        };
        for instance in instances.iter().filter(near) {
            let Some(parts) = instance.look.model() else {
                continue;
            };
            instance.bind_draw(pass, palette_group);
            model.draw(parts, pass, |pass, piece| {
                pass.draw_indexed(piece.indices.clone(), 0, 0..1);
            });
            count += 1;
        }
        count
    }
}

/// What every skin pipeline of a scene is built from.
struct SkinnedScene<'a> {
    surface: &'a SceneSurface<'a>,
    targets: &'a crate::material::Target,
    translucent: bool,
    models: bool,
    selection: SkinningSelection,
}

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32x4, 4 => Float32x4];
const DEFORMED_VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2];
const DEFORMED_SHADOW_ATTRIBUTES: [wgpu::VertexAttribute; 1] =
    wgpu::vertex_attr_array![0 => Float32x3];

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<SkinVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRIBUTES,
    }
}

fn deformed_vertex_layout(shadow: bool) -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<DeformedVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: if shadow {
            &DEFORMED_SHADOW_ATTRIBUTES
        } else {
            &DEFORMED_VERTEX_ATTRIBUTES
        },
    }
}

/// The deformed vertex and texture coordinates a shaded pass or masked caster reads.
fn vertex_buffer(preskinned: bool) -> wgpu::VertexBufferLayout<'static> {
    if preskinned {
        deformed_vertex_layout(false)
    } else {
        vertex_layout()
    }
}

/// The skinned vertex entry that follows a scene source.
pub(crate) fn vertex_source(scene: &str, textured: bool, preskinned: bool) -> String {
    let forward = if textured {
        far::shader(false)
    } else if preskinned {
        PRESKINNED_FORWARD.to_owned()
    } else {
        FORWARD.to_owned()
    };
    format!(
        "{}\n{DEFORM}\n{forward}",
        crate::draw::cooked_vertex_source(scene)
    )
}

pub(crate) fn caster_source(textured: bool, preskinned: bool) -> String {
    let shadow = if textured {
        far::shader(true)
    } else if preskinned {
        PRESKINNED_SHADOW.to_owned()
    } else {
        SHADOW.to_owned()
    };
    format!("{DEFORM}\n{shadow}")
}

/// The vertex entry of a masked model's caster, after [`caster_source`].
pub(crate) fn masked_caster_source(textured: bool, preskinned: bool) -> &'static str {
    if textured {
        include_str!("far_masked_shadow.wgsl")
    } else if preskinned {
        include_str!("preskinned_masked_shadow.wgsl")
    } else {
        include_str!("masked_shadow.wgsl")
    }
}

fn forward(
    textured: bool,
    preskinned: bool,
    device: &DeviceSite,
    layout: &wgpu::PipelineLayout,
    target: &crate::material::MeshSurface,
    source: &str,
    fragment_entry: &str,
) -> thrum_render::runtime::RenderPipeline {
    let source = format!("{source}\n{}", vertex_source(source, textured, preskinned));
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(LABEL),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let buffer_layout = vertex_buffer(preskinned);
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(LABEL),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("skin_forward"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(buffer_layout)],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(target.depth()),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fragment_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &target.color_formats,
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn caster(
    device: &DeviceSite,
    palette: &wgpu::BindGroupLayout,
    surface: &SceneShadowSurface<'_>,
    textured: bool,
    preskinned: bool,
) -> thrum_render::runtime::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(LABEL),
        bind_group_layouts: &[Some(surface.view_layout), Some(palette)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(LABEL),
        source: wgpu::ShaderSource::Wgsl(caster_source(textured, preskinned).into()),
    });
    let buffer_layout = if preskinned {
        deformed_vertex_layout(true)
    } else {
        vertex_layout()
    };
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(LABEL),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("skin_caster"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(buffer_layout)],
        },
        primitive: crate::draw::caster_primitive(surface),
        depth_stencil: Some(crate::draw::caster_depth(surface)),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}

#[derive(Clone, Copy, Debug, Default)]
struct Visible {
    main: bool,
    secondary: u64,
}

impl Visible {
    fn in_view(self, index: usize) -> bool {
        u32::try_from(index)
            .ok()
            .and_then(|i| self.secondary.checked_shr(i))
            .unwrap_or(0)
            & 1
            != 0
    }

    fn select(
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        centre: Vec3,
        r: f32,
    ) -> Self {
        let main = in_frustum(frame.view_proj, centre, r);
        let mut secondary = 0;
        for view in views {
            let record = view.record;
            if record.options[0] != 0.0
                && Vec4::from(record.clip_plane).dot(centre.extend(1.0)) < -r
            {
                continue;
            }
            if in_frustum(record.view_proj, centre, r) {
                secondary |= 1_u64
                    .checked_shl(u32::try_from(view.index).unwrap_or(u32::MAX))
                    .unwrap_or(0);
            }
        }
        Self { main, secondary }
    }
}

/// The published tick and fraction `locomoted` shows on `frame`.
fn presented(locomoted: &super::Locomoted, frame: &ContributionFrame) -> (u64, f32) {
    locomoted
        .clock
        .as_ref()
        .map_or((frame.time.tick, frame.time.alpha), |clock| {
            clock(frame.time)
        })
}

fn in_frustum(matrix: [[f32; 4]; 4], centre: Vec3, r: f32) -> bool {
    let rows = Mat4::from_cols_array_2d(&matrix)
        .transpose()
        .to_cols_array_2d()
        .map(Vec4::from);
    let [x, y, z, w] = rows;
    [w + x, w - x, w + y, w - y, z, w - z]
        .iter()
        .all(|plane| plane.dot(centre.extend(1.0)) >= -r * plane.truncate().length())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PoseKey {
    clip_index: usize,
    seconds_bits: u32,
    clip_loop: bool,
    from: Option<(usize, u32, bool)>,
    blend_bits: u32,
    reach: [Option<[u32; 9]>; crate::MAX_LIMB_REACHES],
    model_bits: Option<[u32; 16]>,
    /// Published tick and presentation fraction of a pose from committed motion.
    tier: Tier,
    motion: Option<(u64, u32)>,
}

type Committed = Box<dyn Fn(u64) -> thrum_animation::Published + Send + Sync>;

/// A placement posed from committed motion: its body and the pose storage it samples into.
#[derive(Default)]
struct Moved {
    animator: Option<(thrum_animation::Animator<Committed>, u32)>,
    playback: Option<(u64, u32, thrum_animation::Playback)>,
    mid: thrum_animation::MidPose,
    pose: thrum_animation::Pose,
}

#[derive(Default)]
struct Pose {
    key: Option<PoseKey>,
    palette: Vec<Mat4>,
}

#[derive(Default)]
struct Poses {
    current: Pose,
    history: Pose,
    current_model: Mat4,
    history_model: Mat4,
    history_selected: bool,
    global: Vec<Mat4>,
    upload: Vec<PaletteJoint>,
    uploaded_key: Option<(PoseKey, PoseKey)>,
    header: Option<Header>,
    moved: Moved,
}

pub(crate) struct Instance {
    resident: Arc<Resident>,
    placement: SkinnedPlacement,
    base_model: Mat4,
    look: Look,
    storage: wgpu::Buffer,
    group: wgpu::BindGroup,
    deformed: Option<wgpu::Buffer>,
    compute_group: Option<wgpu::BindGroup>,
    poses: RefCell<Poses>,
    batch: Option<RefCell<far::Batch>>,
    pub(crate) far: Cell<Option<far::Record>>,
    requests: RefCell<requests::Requests>,
    shadow_only: Cell<Option<Tier>>,
    submitted_shadow_only: Cell<Option<Tier>>,
    visible: Cell<Visible>,
    pub(crate) caster: Cell<Option<ShadowBounds>>,
    cast: RefCell<casts::Cast>,
}

impl Instance {
    pub(crate) fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        resident: Arc<Resident>,
        placement: SkinnedPlacement,
        look: Look,
    ) -> Self {
        let size = size_of::<Header>()
            + resident.product.skeleton().joints().len() * size_of::<PaletteJoint>();
        let storage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(LABEL),
            size: size as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &pipelines.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 4,
                resource: storage.as_entire_binding(),
            }],
        });
        let (deformed, compute_group) = if let Some(compute) = &pipelines.compute {
            let deformed_size =
                (u64::from(resident.vertex_count) * size_of::<DeformedVertex>() as u64).max(4);
            let deformed = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cooked skin deformed vertices"),
                size: deformed_size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            });
            let compute_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cooked skin compute"),
                layout: &compute.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: resident
                            .vertices_for(look.model().is_some())
                            .as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: storage.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: deformed.as_entire_binding(),
                    },
                ],
            });
            (Some(deformed), Some(compute_group))
        } else {
            (None, None)
        };
        let mut base_model = Mat4::from_cols_array_2d(&placement.geometry.transform);
        if placement.geometry.rest_on_ground {
            let low = resident
                .product
                .skin()
                .vertices()
                .iter()
                .map(|v| base_model.transform_vector3(Vec3::from(v.position)).y)
                .fold(f32::INFINITY, f32::min);
            base_model.w_axis.y -= low;
        }
        Self {
            resident,
            placement,
            base_model,
            look,
            storage,
            group,
            deformed,
            compute_group,
            poses: RefCell::default(),
            batch: None,
            far: Cell::default(),
            requests: RefCell::default(),
            shadow_only: Cell::default(),
            submitted_shadow_only: Cell::default(),
            visible: Cell::default(),
            caster: Cell::default(),
            cast: RefCell::default(),
        }
    }

    pub(crate) fn selects_far(&self) -> bool {
        self.batch
            .as_ref()
            .is_some_and(|batch| batch.borrow().has_active_lists())
    }

    pub(crate) fn needs_compute_skin(&self) -> bool {
        if self.compute_group.is_none() || self.far.get().is_some() {
            return false;
        }
        let visible = self.visible.get();
        visible.main || visible.secondary != 0 || self.caster.get().is_some()
    }

    fn bind_draw(&self, pass: &mut wgpu::RenderPass<'_>, palette_group: u32) {
        pass.set_bind_group(palette_group, &self.group, &[]);
        let vertices = match &self.deformed {
            Some(deformed) => deformed,
            None => self.resident.vertices_for(self.look.model().is_some()),
        };
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(self.resident.indices.slice(..), wgpu::IndexFormat::Uint32);
    }

    fn admit(
        &self,
        tick: u64,
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        shadows: bool,
        model: Mat4,
        reaches: bool,
        stats: &mut AnimationStats,
    ) -> Option<Tier> {
        let product = &self.resident.product;
        let reach_margin = if reaches || self.placement.locomoted.is_some() {
            thrum_asset::animation::MAX_REACH_CORRECTION + thrum_asset::animation::MAX_BODY_DROP
        } else {
            0.0
        };
        let r = (product.radius() + reach_margin) * model.x_axis.truncate().length();
        let centre = model.w_axis.truncate();
        let visible = Visible::select(frame, views, centre, r);
        let caster = (shadows && self.placement.geometry.casts_shadows)
            .then(|| ShadowBounds::new((centre - r).into(), (centre + r).into()))
            .flatten()
            .filter(|&bounds| {
                visible.main
                    || frame
                        .sun_casters
                        .is_some_and(|volume| volume.overlaps(bounds))
                    || views.iter().any(|view| {
                        view.sun_casters
                            .is_some_and(|volume| volume.overlaps(bounds))
                    })
            });
        let (tier, caster) = if self.placement.tiers {
            let mut requests = self.requests.borrow_mut();
            let tier = requests.select(tick, frame, views, visible, centre, r, caster);
            (tier, caster.filter(|_| requests.has_shadow()))
        } else {
            (Tier::Near, caster)
        };
        if !visible.main && visible.secondary == 0 && caster.is_none() {
            return None;
        }
        if !visible.main
            && visible.secondary == 0
            && let Some(source) = &self.placement.locomoted
        {
            self.shadow_only.set(Some(tier));
            if let Some(old) = self.submitted_shadow_only.get()
                && old != tier
            {
                stats
                    .shadow_tier_change
                    .get_or_insert((source.entity, old, tier));
            }
        }
        self.visible.set(visible);
        self.caster.set(caster);
        stats.instances += 1;
        stats.main_instances += usize::from(visible.main);
        stats.secondary_instances += usize::from(visible.secondary != 0);
        stats.secondary_only_instances +=
            usize::from(!visible.main && visible.secondary != 0 && caster.is_none());
        stats.joints += product.skeleton().joints().len();
        Some(tier)
    }

    fn stage_record(
        &self,
        source: &super::Locomoted,
        rig: &thrum_animation::Locomotion,
        model: Mat4,
        frame: &ContributionFrame,
    ) {
        let mut poses = self.poses.borrow_mut();
        let phase = poses.moved.phase(source, rig, self.base_model, frame);
        let clip = &rig.set().loops()[phase.clip];
        self.far.set(Some(far::Record {
            model: model.to_cols_array_2d(),
            clip: [
                clip.first,
                clip.frames,
                u32::from(clip.role() == thrum_asset::animation::LoopRole::Once),
            ],
            phase: phase.phase,
            views: [0; 4],
        }));
    }

    pub(crate) fn sample(
        &self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        shadows: bool,
        stats: &mut AnimationStats,
    ) {
        self.shadow_only.set(None);
        self.far.set(None);
        self.visible.set(Visible::default());
        self.caster.set(None);
        let product = &self.resident.product;
        let locomotion = self
            .placement
            .locomoted
            .as_ref()
            .zip(self.resident.locomotion.as_ref());
        let sample = match locomotion {
            Some((locomoted, _)) => {
                let (tick, alpha) = presented(locomoted, frame);
                let read = |t: u64| (locomoted.committed)(t.max(locomoted.start));
                let shown = read(tick).lerp(read(tick + 1), alpha);
                AnimationSample {
                    translation: shown.position.into(),
                    rotation: shown.rotation().to_array(),
                    ..AnimationSample::default()
                }
            }
            None => self.placement.sample(frame.time, product.clip().duration()),
        };
        let delta = Vec3::from(sample.translation);
        let rot = Quat::from_array(sample.rotation);
        if !sample.active
            || !delta.is_finite()
            || !rot.is_finite()
            || rot.length_squared() < 1e-6
            || !sample.clip_seconds.is_finite()
            || !sample.blend.is_finite()
            || sample
                .blend_from
                .is_some_and(|from| !from.seconds.is_finite())
        {
            return;
        }
        let model = sample.model(self.base_model);
        let reaches = sample.reach.iter().any(Option::is_some);
        let tick = locomotion.map_or(frame.time.tick, |(locomoted, _)| {
            presented(locomoted, frame).0
        });
        let Some(tier) = self.admit(
            tick,
            frame,
            views,
            shadows && sample.casts_shadows,
            model,
            reaches,
            stats,
        ) else {
            return;
        };
        let visible = self.visible.get();
        let centre = model.w_axis.truncate();
        if let Some((source, rig)) = locomotion {
            if tier == Tier::Far && rig.set().pose_texture().is_some() {
                self.stage_record(source, rig, model, frame);
                stats.far_instances += 1;
                return;
            }
            if tier == Tier::Near {
                stats.near_instances += 1;
            } else {
                stats.mid_instances += 1;
            }
        }
        let distance = centre.distance(Vec3::from(frame.camera));
        let far = distance > self.placement.far_distance;
        let quantize = |clip_index: usize, raw_seconds: f32, looping: bool| {
            let clip = product
                .clips()
                .get(clip_index)
                .unwrap_or_else(|| product.clip());
            let duration = clip.duration();
            let t = if looping {
                raw_seconds.rem_euclid(duration)
            } else {
                raw_seconds.clamp(0.0, duration)
            };
            if far { (t * 12.0).floor() / 12.0 } else { t }
        };
        let seconds = quantize(sample.clip_index, sample.clip_seconds, sample.clip_loop);
        let blend_from = sample.blend_from.map(|from| {
            let from_t = quantize(from.clip_index, from.seconds, from.looping);
            (from.clip_index, from_t, from.looping)
        });
        let blend = if far {
            (sample.blend.clamp(0.0, 1.0) * 12.0).round() / 12.0
        } else {
            sample.blend.clamp(0.0, 1.0)
        };
        let mut poses = self.poses.borrow_mut();
        let Poses {
            current,
            global,
            moved,
            ..
        } = &mut *poses;
        let key = PoseKey {
            clip_index: sample.clip_index,
            seconds_bits: seconds.to_bits(),
            clip_loop: sample.clip_loop,
            from: blend_from.map(|(i, t, l)| (i, t.to_bits(), l)),
            blend_bits: blend.to_bits(),
            // Far poses hold between 12 Hz updates and skip limb placement.
            reach: if far {
                [None; crate::MAX_LIMB_REACHES]
            } else {
                sample.reach.map(|reach| reach.map(|r| r.key()))
            },
            model_bits: if far || !reaches {
                None
            } else {
                Some(model.to_cols_array().map(f32::to_bits))
            },
            tier,
            motion: locomotion.map(|(locomoted, _)| {
                let (tick, alpha) = presented(locomoted, frame);
                (tick, alpha.to_bits())
            }),
        };
        if let Some((locomoted, rig)) = locomotion {
            if current.key != Some(key) {
                let joints = product.skeleton().joints();
                let (tick, alpha) = presented(locomoted, frame);
                if tier == Tier::Near {
                    let queries = thrum_animation::ground_queries_made();
                    self.moved(moved, locomoted, rig, frame);
                    let (animator, _) = moved.animator.as_mut().expect("advanced body");
                    let (_, report) = animator.sample(tick, alpha, &mut moved.pose);
                    stats.locomotion_poses += report.locomotion_poses as usize;
                    stats.legs_solved += report.legs_solved as usize;
                    stats.ground_queries += usize::try_from(
                        thrum_animation::ground_queries_made().saturating_sub(queries),
                    )
                    .unwrap_or(usize::MAX);
                } else {
                    let phase = moved.phase(locomoted, rig, self.base_model, frame);
                    let before = thrum_animation::loop_poses_evaluated();
                    moved.mid.interpolate(rig, phase, &mut moved.pose);
                    stats.locomotion_poses +=
                        usize::try_from(thrum_animation::loop_poses_evaluated() - before)
                            .unwrap_or(usize::MAX);
                }
                current.palette.clear();
                current
                    .palette
                    .extend(
                        moved
                            .pose
                            .model
                            .iter()
                            .zip(joints.iter())
                            .map(|(global, joint)| {
                                *global * Mat4::from_cols_array_2d(&joint.inverse_bind)
                            }),
                    );
                current.key = Some(key);
                stats.sampled_joints += current.palette.len();
            }
        } else if current.key != Some(key) {
            if let Some((from_clip, from_seconds, from_loop)) = blend_from {
                product.sample_clips(
                    from_clip,
                    from_seconds,
                    from_loop,
                    sample.clip_index,
                    seconds,
                    sample.clip_loop,
                    blend,
                    global,
                    &mut current.palette,
                );
            } else {
                product.sample_clip_from_rest(
                    sample.clip_index,
                    seconds,
                    sample.clip_loop,
                    blend,
                    global,
                    &mut current.palette,
                );
            }
            if !far {
                sample.apply_reach(product, model, global, &mut current.palette);
            }
            current.key = Some(key);
            stats.sampled_joints += current.palette.len();
        }
        poses.current_model = model;
        self.upload(
            queue,
            &mut poses,
            &key,
            visible.main && !frame.history_reset,
            stats,
        );
    }

    /// Advance the body only after admission. The body is made on first use, and again if the tick length changes.
    fn moved(
        &self,
        moved: &mut Moved,
        locomoted: &super::Locomoted,
        locomotion: &Arc<thrum_animation::Locomotion>,
        frame: &ContributionFrame,
    ) {
        let dt = frame.time.tick_duration.as_secs_f32();
        if moved
            .animator
            .as_ref()
            .is_none_or(|(_, bits)| *bits != dt.to_bits())
        {
            let committed = Arc::clone(&locomoted.committed);
            let source: Committed = Box::new(move |tick| committed(tick));
            let animator = thrum_animation::Animator::new(
                Arc::clone(locomotion),
                locomoted.entity,
                self.base_model,
                dt,
                locomoted.start,
                source,
            );
            let animator = match &locomoted.ground {
                Some(ground) => animator.on_ground(Arc::clone(ground)),
                None => animator,
            };
            moved.animator = Some((animator, dt.to_bits()));
        }
        let (animator, _) = moved.animator.as_mut().expect("made above");
        let (tick, _) = presented(locomoted, frame);
        animator.at(tick + 1);
    }

    fn upload(
        &self,
        queue: &wgpu::Queue,
        poses: &mut Poses,
        key: &PoseKey,
        may_continue: bool,
        stats: &mut AnimationStats,
    ) {
        let valid = may_continue
            && poses.history_selected
            && poses.history.key.is_some_and(|old| old.tier == key.tier);
        let header = Header {
            current_model: poses.current_model.to_cols_array_2d(),
            history_model: if valid {
                poses.history_model
            } else {
                poses.current_model
            }
            .to_cols_array_2d(),
            flags: [u32::from(valid), 0, 0, 0],
        };
        if poses.header != Some(header) {
            queue.write_buffer(&self.storage, 0, bytemuck::bytes_of(&header));
            poses.header = Some(header);
        }
        let key = *key;
        let old_key = if valid {
            poses.history.key.unwrap_or(key)
        } else {
            key
        };
        if poses.uploaded_key != Some((key, old_key)) {
            let old = if valid {
                &poses.history.palette
            } else {
                &poses.current.palette
            };
            poses.upload.clear();
            poses
                .upload
                .extend(
                    poses
                        .current
                        .palette
                        .iter()
                        .zip(old)
                        .map(|(current, previous)| PaletteJoint {
                            current: current.to_cols_array_2d(),
                            previous: previous.to_cols_array_2d(),
                        }),
                );
            let bytes = bytemuck::cast_slice(&poses.upload);
            queue.write_buffer(&self.storage, size_of::<Header>() as u64, bytes);
            stats.palette_bytes += bytes.len() as u64;
            poses.uploaded_key = Some((key, old_key));
        }
    }

    pub(crate) fn submitted(&self, advanced: bool) {
        self.submitted_shadow_only.set(self.shadow_only.get());
        self.commit_cast();
        self.requests.borrow_mut().submitted(advanced);
        if !advanced {
            return;
        }
        let mut poses = self.poses.borrow_mut();
        poses.history_selected = self.visible.get().main && self.far.get().is_none();
        if poses.history_selected {
            let Poses {
                current, history, ..
            } = &mut *poses;
            // Keep the sampled current palette in place for repeated or held frames.
            if history.key != current.key {
                history.palette.clone_from(&current.palette);
                history.key = current.key;
            }
            poses.history_model = poses.current_model;
        }
    }
}

#[cfg(test)]
mod tests;
