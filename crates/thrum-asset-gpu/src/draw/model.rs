//! Drawing models that wear their own materials: one draw for each part, through pipelines for the
//! faces and texels its material says exist. In a Sun layer the parts without holes are one draw.
//!
//! Rigid meshes and skins share this. A scene with no such model creates none of it, and a
//! pipeline is compiled when a resident model first needs it.

use std::ops::Range;
use std::sync::{Arc, OnceLock};

use thrum_asset::{ModelMaterial, Sampling, Wrap};
use thrum_render::contribution::{
    CasterTargets, SceneShadowSurface, SceneSurface, SecondaryShadowCascade,
};
use thrum_render::runtime::{DeviceSite, PipelineInput};

use super::{Bound, BoundMesh, IndirectMesh};
use crate::MeshPlacement;
use crate::load::{ResidentDetail, ResidentMaterial, ResidentModel};
use crate::material::{MeshSurface, Target};

const LABEL: &str = "cooked model";
pub(crate) const SURFACE: &str = include_str!("../material/model.wgsl");
pub(crate) const FORWARD: &str = include_str!("../material/model_forward.wgsl");
pub(crate) const SECONDARY: &str = include_str!("../material/model_secondary.wgsl");
pub(crate) const CASTER: &str = include_str!("../material/model_caster.wgsl");

/// Which faces and texels of a part exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Finish {
    two_sided: bool,
    cutout: bool,
}

impl Finish {
    pub(crate) const COUNT: usize = 4;
    /// Closed, without holes.
    pub(crate) const WHOLE: Self = Self {
        two_sided: false,
        cutout: false,
    };

    pub(crate) fn of(material: &ModelMaterial) -> Self {
        Self {
            two_sided: material.double_sided,
            cutout: material.alpha.cutoff().is_some(),
        }
    }

    pub(crate) const fn index(self) -> usize {
        self.two_sided as usize + 2 * self.cutout as usize
    }

    pub(crate) const fn two_sided(self) -> bool {
        self.two_sided
    }

    pub(crate) const fn cutout(self) -> bool {
        self.cutout
    }

    /// Thin, cut out of its picture and seen from both sides, as foliage is made.
    pub(crate) const fn is_leaf(self) -> bool {
        self.two_sided && self.cutout
    }
}

/// One drawn part of a bound model.
#[derive(Clone)]
pub(crate) struct ModelPart {
    pub(crate) material: wgpu::BindGroup,
    pub(crate) finish: Finish,
    pub(crate) indices: Range<u32>,
    pub(crate) meshlets: Range<u32>,
}

/// What a bound rigid mesh or skin wears.
pub(crate) enum Look {
    /// The one material of the textures its caller named.
    Named(wgpu::BindGroup),
    /// The parts of a model that wears its own.
    Model(Vec<ModelPart>),
}

impl Look {
    pub(crate) fn named(&self) -> Option<&wgpu::BindGroup> {
        match self {
            Self::Named(material) => Some(material),
            Self::Model(_) => None,
        }
    }

    /// The parts of a model that wears its own materials.
    pub(crate) fn model(&self) -> Option<&[ModelPart]> {
        match self {
            Self::Named(_) => None,
            Self::Model(parts) => Some(parts),
        }
    }
}

/// The vertex stage in front of the model fragments.
pub(crate) struct Vertices<'a> {
    /// WGSL that follows a scene source and defines `entry`.
    pub(crate) source: &'a dyn Fn(&str) -> String,
    pub(crate) entry: &'static str,
    pub(crate) buffers: Vec<Option<wgpu::VertexBufferLayout<'static>>>,
}

/// The vertex stage of a masked Sun caster. Its entry returns the `MaskedCaster` its material's
/// alpha test takes.
pub(crate) struct CasterVertices {
    pub(crate) source: String,
    pub(crate) entry: &'static str,
    pub(crate) buffers: Vec<Option<wgpu::VertexBufferLayout<'static>>>,
    /// The group between the view's and the material's.
    pub(crate) palette: Option<PipelineInput<wgpu::BindGroupLayout>>,
}

/// A shader compiled when a pipeline first needs it.
struct Module {
    device: DeviceSite,
    source: String,
    compiled: OnceLock<PipelineInput<wgpu::ShaderModule>>,
}

impl Module {
    fn new(device: &DeviceSite, source: String) -> Arc<Self> {
        Arc::new(Self {
            device: device.clone(),
            source,
            compiled: OnceLock::new(),
        })
    }

    fn get(&self) -> &wgpu::ShaderModule {
        self.compiled.get_or_init(|| {
            self.device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(LABEL),
                    source: wgpu::ShaderSource::Wgsl(self.source.as_str().into()),
                })
        })
    }
}

/// The model pipelines of one scene surface, one for each finish.
pub(crate) struct ModelView {
    module: Arc<Module>,
    surface: MeshSurface,
    fragment: &'static str,
    vertex: &'static str,
    buffers: Vec<Option<wgpu::VertexBufferLayout<'static>>>,
    pipelines: [OnceLock<thrum_render::runtime::RenderPipeline>; Finish::COUNT],
}

impl ModelView {
    fn new(
        module: &Arc<Module>,
        surface: &MeshSurface,
        fragment: &'static str,
        vertices: &Vertices<'_>,
    ) -> Self {
        Self {
            module: Arc::clone(module),
            surface: surface.clone(),
            fragment,
            vertex: vertices.entry,
            buffers: vertices.buffers.clone(),
            pipelines: [const { OnceLock::new() }; Finish::COUNT],
        }
    }

    fn pipeline(&self, finish: Finish) -> &thrum_render::runtime::RenderPipeline {
        self.pipelines[finish.index()].get_or_init(|| {
            let constants = [
                ("scene_two_sided_material", f64::from(finish.two_sided)),
                ("model_cutout", f64::from(finish.cutout)),
            ];
            let module = self.module.get();
            self.module.device.render(&wgpu::RenderPipelineDescriptor {
                label: Some(LABEL),
                layout: Some(&self.surface.layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(self.vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &self.buffers,
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: (!finish.two_sided).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(self.surface.depth()),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(self.fragment),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &self.surface.color_formats,
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }
}

/// The material's group in a masked caster: after the view's, and the palette's of a skin.
fn material_group(vertices: &CasterVertices) -> u32 {
    if vertices.palette.is_some() { 2 } else { 1 }
}

/// The alpha-tested caster of one Sun depth surface.
struct MaskedCaster {
    module: Arc<Module>,
    layout: PipelineInput<wgpu::PipelineLayout>,
    vertex: &'static str,
    buffers: Vec<Option<wgpu::VertexBufferLayout<'static>>>,
    primitive: wgpu::PrimitiveState,
    depth: wgpu::DepthStencilState,
    /// The group that holds the material.
    group: u32,
    pipeline: OnceLock<thrum_render::runtime::RenderPipeline>,
}

impl MaskedCaster {
    fn new(
        module: &Arc<Module>,
        surface: &SceneShadowSurface<'_>,
        material: &wgpu::BindGroupLayout,
        vertices: &CasterVertices,
    ) -> Self {
        let mut groups = vec![Some(surface.view_layout)];
        groups.extend(vertices.palette.iter().map(|palette| Some(&**palette)));
        groups.push(Some(material));
        Self {
            module: Arc::clone(module),
            layout: module
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("cooked model casters"),
                    bind_group_layouts: &groups,
                    immediate_size: 0,
                }),
            vertex: vertices.entry,
            buffers: vertices.buffers.clone(),
            primitive: super::caster_primitive(surface),
            depth: super::caster_depth(surface),
            group: material_group(vertices),
            pipeline: OnceLock::new(),
        }
    }

    fn pipeline(&self) -> &thrum_render::runtime::RenderPipeline {
        self.pipeline.get_or_init(|| {
            let module = self.module.get();
            self.module.device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("cooked model casters"),
                layout: Some(&self.layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(self.vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &self.buffers,
                },
                primitive: self.primitive,
                depth_stencil: Some(self.depth.clone()),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("masked_caster"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }
}

/// One scene source and the surface it draws on, with the scene's own fragment entry.
pub(crate) struct Source<'a> {
    pub(crate) text: &'a str,
    pub(crate) surface: &'a MeshSurface,
    pub(crate) fragment: &'static str,
}

/// Every surface a scene's models draw on.
pub(crate) struct Surfaces<'a> {
    pub(crate) main: Source<'a>,
    /// The main scene source for a tick whose ground is dry.
    pub(crate) dry: Option<&'a str>,
    pub(crate) receiver: Option<&'a MeshSurface>,
    pub(crate) secondary: Vec<Source<'a>>,
    pub(crate) scene: &'a SceneSurface<'a>,
    pub(crate) secondary_shadows: Vec<Option<&'a SceneShadowSurface<'a>>>,
    /// The material group's layout, which masked casters also bind.
    pub(crate) material: &'a wgpu::BindGroupLayout,
}

/// Everything that draws the models of one vertex stage.
pub(crate) struct ModelPipelines {
    main: ModelView,
    dry: Option<ModelView>,
    receiver: Option<ModelView>,
    secondary: Vec<ModelView>,
    shadow: CasterTargets<MaskedCaster>,
    secondary_shadows: Vec<Option<MaskedCaster>>,
}

/// The model fragment entry of the same view and shadow kind as a scene entry.
fn fragment_entry(scene: &'static str) -> &'static str {
    match scene {
        "fragment" => "model_fragment",
        "shadowed_fragment" => "model_shadowed_fragment",
        "secondary_fragment" => "model_secondary_fragment",
        "secondary_shadowed_fragment" => "model_secondary_shadowed_fragment",
        _ => unreachable!("unknown scene forward entry {scene}"),
    }
}

impl ModelPipelines {
    pub(crate) fn new(
        device: &DeviceSite,
        surfaces: &Surfaces<'_>,
        vertices: &Vertices<'_>,
        casters: &CasterVertices,
    ) -> Self {
        let module = |scene: &str, entries: &str| {
            let vertex = (vertices.source)(scene);
            Module::new(device, format!("{scene}\n{vertex}\n{SURFACE}\n{entries}"))
        };
        let main = module(surfaces.main.text, FORWARD);
        let entry = fragment_entry(surfaces.main.fragment);
        let caster_source = format!(
            "const MODEL_GROUP: u32 = {}u;\n{CASTER}\n{}",
            material_group(casters),
            casters.source
        );
        let caster = Module::new(device, caster_source);
        let cast = |surface: &SceneShadowSurface<'_>| {
            MaskedCaster::new(&caster, surface, surfaces.material, casters)
        };
        // Every secondary view composes the same scene source.
        let secondary = surfaces
            .secondary
            .first()
            .map(|view| module(view.text, SECONDARY));
        Self {
            dry: surfaces.dry.map(|dry| {
                ModelView::new(
                    &module(dry, FORWARD),
                    surfaces.main.surface,
                    entry,
                    vertices,
                )
            }),
            receiver: surfaces
                .receiver
                .map(|receiver| ModelView::new(&main, receiver, receiver.fragment_entry, vertices)),
            secondary: surfaces
                .secondary
                .iter()
                .zip(secondary.iter().cycle())
                .map(|(view, module)| {
                    ModelView::new(
                        module,
                        view.surface,
                        fragment_entry(view.fragment),
                        vertices,
                    )
                })
                .collect(),
            shadow: CasterTargets::new(surfaces.scene, cast),
            secondary_shadows: surfaces
                .secondary_shadows
                .iter()
                .map(|surface| surface.map(cast))
                .collect(),
            main: ModelView::new(&main, surfaces.main.surface, entry, vertices),
        }
    }

    /// Compile what `parts` need now, at the frame boundary that binds them.
    pub(crate) fn prepare(&self, parts: &[ModelPart]) {
        let views = std::iter::once(&self.main)
            .chain(&self.dry)
            .chain(&self.receiver)
            .chain(&self.secondary);
        for view in views {
            for part in parts {
                view.pipeline(part.finish);
            }
        }
        if parts.iter().any(|part| part.finish.cutout) {
            for caster in self
                .shadow
                .iter()
                .chain(self.secondary_shadows.iter().flatten())
            {
                caster.pipeline();
            }
        }
    }

    pub(crate) fn forward(&self, dry: bool) -> ModelPass<'_> {
        ModelPass::Forward(self.dry.as_ref().filter(|_| dry).unwrap_or(&self.main))
    }

    pub(crate) fn receiver(&self) -> Option<ModelPass<'_>> {
        self.receiver.as_ref().map(ModelPass::Forward)
    }

    pub(crate) fn secondary(&self, index: usize) -> Option<ModelPass<'_>> {
        self.secondary.get(index).map(ModelPass::Forward)
    }

    /// The Sun pass of the main scene or of secondary view `index`, where `solid` draws the parts
    /// without holes.
    pub(crate) fn caster<'a>(
        &'a self,
        index: Option<usize>,
        cascade: Option<&SecondaryShadowCascade>,
        solid: &'a thrum_render::runtime::RenderPipeline,
    ) -> ModelPass<'a> {
        ModelPass::Caster {
            solid,
            masked: match index {
                None => self.shadow.get(cascade),
                Some(index) => self.secondary_shadows.get(index).and_then(Option::as_ref),
            },
        }
    }
}

/// One pass drawing models.
#[derive(Clone, Copy)]
#[expect(
    private_interfaces,
    reason = "callers pass a caster on and never look inside it"
)]
pub(crate) enum ModelPass<'a> {
    /// A shaded view, or its ambient receivers.
    Forward(&'a ModelView),
    /// A Sun depth layer.
    Caster {
        solid: &'a thrum_render::runtime::RenderPipeline,
        masked: Option<&'a MaskedCaster>,
    },
}

impl ModelPass<'_> {
    /// Draw `parts` with their pipelines and materials; `draw` issues the draw of one piece.
    /// Vertex and index buffers and the other groups are bound.
    pub(crate) fn draw<'p>(
        self,
        parts: &[ModelPart],
        pass: &mut wgpu::RenderPass<'p>,
        mut draw: impl FnMut(&mut wgpu::RenderPass<'p>, &Piece),
    ) {
        let casts = matches!(self, Self::Caster { .. });
        for piece in pieces(parts, casts) {
            self.bind(&parts[piece.part], pass);
            draw(pass, &piece);
        }
    }

    /// Draw every part by itself, by its place in `parts`, where each has arguments of its own.
    pub(crate) fn draw_apart<'p>(
        self,
        parts: &[ModelPart],
        pass: &mut wgpu::RenderPass<'p>,
        mut draw: impl FnMut(&mut wgpu::RenderPass<'p>, usize),
    ) {
        for (index, part) in parts.iter().enumerate() {
            self.bind(part, pass);
            draw(pass, index);
        }
    }

    pub(crate) fn bind(self, part: &ModelPart, pass: &mut wgpu::RenderPass<'_>) {
        let (pipeline, group) = match self {
            Self::Forward(view) => (view.pipeline(part.finish), Some(2)),
            Self::Caster {
                masked: Some(masked),
                ..
            } if part.finish.cutout => (masked.pipeline(), Some(masked.group)),
            Self::Caster { solid, .. } => (solid, None),
        };
        pass.set_pipeline(pipeline);
        if let Some(group) = group {
            pass.set_bind_group(group, &part.material, &[]);
        }
    }
}

/// What one draw of a model holds: a part, or neighbouring parts that look alike in the pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    /// The first part, whose pipeline and material draw it.
    part: usize,
    pub(crate) indices: Range<u32>,
    pub(crate) meshlets: Range<u32>,
}

/// The draws of a model's parts. A Sun layer sees no material but a cutout's holes, so there every
/// run of parts without holes `casts` as one.
fn pieces(parts: &[ModelPart], casts: bool) -> impl Iterator<Item = Piece> {
    joined(
        parts.iter().map(|part| {
            (
                part.finish.cutout,
                part.indices.clone(),
                part.meshlets.clone(),
            )
        }),
        casts,
    )
}

fn joined(
    parts: impl Iterator<Item = (bool, Range<u32>, Range<u32>)>,
    casts: bool,
) -> impl Iterator<Item = Piece> {
    let mut parts = parts.enumerate().peekable();
    std::iter::from_fn(move || {
        let (part, (cutout, mut indices, mut meshlets)) = parts.next()?;
        while let Some((_, (_, more, few))) = parts.next_if(|(_, (next, more, few))| {
            casts && !cutout && !next && more.start == indices.end && few.start == meshlets.end
        }) {
            indices.end = more.end;
            meshlets.end = few.end;
        }
        Some(Piece {
            part,
            indices,
            meshlets,
        })
    })
}

/// The sampler of a material that asks for another than the shared one, which repeats and
/// smooths.
pub(crate) fn own_sampler(device: &wgpu::Device, sampling: Sampling) -> Option<wgpu::Sampler> {
    if sampling == Sampling::default() {
        return None;
    }
    let [across, down] = sampling.wrap.map(|wrap| match wrap {
        Wrap::Repeat => wgpu::AddressMode::Repeat,
        Wrap::Mirror => wgpu::AddressMode::MirrorRepeat,
        Wrap::Clamp => wgpu::AddressMode::ClampToEdge,
    });
    // Anisotropy needs every filter linear.
    let (mag_filter, anisotropy_clamp) = if sampling.hard_texels {
        (wgpu::FilterMode::Nearest, 1)
    } else {
        (wgpu::FilterMode::Linear, 8)
    };
    Some(device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("cooked model material"),
        address_mode_u: across,
        address_mode_v: down,
        mag_filter,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp,
        ..Default::default()
    }))
}

/// The scene record of one of a model's materials under a placement's factors.
fn record(placement: &MeshPlacement, material: &ModelMaterial) -> crate::records::Material {
    let factors = &placement.material;
    let [red, green, blue] = material.emissive;
    crate::records::Material {
        base_rgba: std::array::from_fn(|channel| {
            material.base_colour[channel] * factors.base_colour[channel]
        }),
        emissive_cutoff: [red, green, blue, material.alpha.cutoff().unwrap_or(0.0)],
        surface: [
            placement.occlusion,
            material.roughness * factors.roughness,
            material.metalness * factors.metalness,
            if material.normal_map.is_some() {
                material.normal_scale
            } else {
                0.0
            },
        ],
        flags: [0; 4],
        textures: [0; 4],
        transmission: [
            placement.transmission_colour[0],
            placement.transmission_colour[1],
            placement.transmission_colour[2],
            placement.transmission,
        ],
    }
}

/// The scene record of one of a model's materials under what one copy of it wears.
pub(crate) fn look_record(
    material: &ModelMaterial,
    look: crate::InstanceLook,
) -> crate::records::Material {
    let [red, green, blue] = material.emissive;
    let own = crate::records::Material {
        base_rgba: material.base_colour,
        emissive_cutoff: [red, green, blue, material.alpha.cutoff().unwrap_or(0.0)],
        surface: [
            1.0,
            material.roughness,
            material.metalness,
            if material.normal_map.is_some() {
                material.normal_scale
            } else {
                0.0
            },
        ],
        flags: [0; 4],
        textures: [0; 4],
        transmission: [1.0, 1.0, 1.0, 0.0],
    };
    let [r, g, b, alpha] = own.base_rgba;
    let [_, _, _, cutoff] = own.emissive_cutoff;
    match look {
        crate::InstanceLook::Own([red, green, blue]) => crate::records::Material {
            base_rgba: [r * red, g * green, b * blue, alpha],
            ..own
        },
        crate::InstanceLook::Painted {
            colour: [r, g, b],
            roughness,
            metalness,
            glow: [x, y, z],
        } => crate::records::Material {
            base_rgba: [r, g, b, if cutoff > 0.0 { alpha } else { 1.0 }],
            emissive_cutoff: [x, y, z, cutoff],
            surface: [1.0, roughness, metalness, own.surface[3]],
            ..own
        },
    }
}

impl super::Pipelines {
    /// Bind every part of `model` for copies in up to `room` looks, and the buffer that holds
    /// each material's looks. A painted copy keeps its relief and the outline of its cut-outs.
    pub(crate) fn bind_looks(
        &self,
        model: &ResidentModel,
        painted: bool,
        room: usize,
    ) -> (Vec<ModelPart>, Vec<wgpu::Buffer>) {
        self.bind_parts(model, &self.material_layout, None, room, |material| {
            let [colour, normal, surface, glow] = material.maps();
            if painted {
                let outline = colour.filter(|_| material.material.alpha.cutoff().is_some());
                [outline, normal, None, None]
            } else {
                [colour, normal, surface, glow]
            }
        })
    }

    /// Bind every part of `model`, and the bytes of its material records. `extra` follows the
    /// scene's own material entries in `layout`.
    pub(super) fn bind_model(
        &self,
        placement: &MeshPlacement,
        model: &ResidentModel,
        layout: &wgpu::BindGroupLayout,
        extra: Option<&wgpu::BindGroupEntry<'_>>,
    ) -> (Vec<ModelPart>, u64) {
        let (parts, buffers) = self.bind_parts(model, layout, extra, 1, ResidentMaterial::maps);
        for (resident, buffer) in model.materials.iter().zip(&buffers) {
            let record = record(placement, &resident.material);
            self.queue
                .write_buffer(buffer, 0, bytemuck::bytes_of(&record));
        }
        (parts, buffers.iter().map(wgpu::Buffer::size).sum())
    }

    /// Bind every part of `model` with `maps`, and a buffer of `rows` records for each material.
    fn bind_parts(
        &self,
        model: &ResidentModel,
        layout: &wgpu::BindGroupLayout,
        extra: Option<&wgpu::BindGroupEntry<'_>>,
        rows: usize,
        maps: impl Fn(&ResidentMaterial) -> [Option<&ResidentDetail>; 4],
    ) -> (Vec<ModelPart>, Vec<wgpu::Buffer>) {
        let (materials, buffers): (Vec<_>, Vec<_>) = model
            .materials
            .iter()
            .map(|resident| {
                let buffer = self.buffer(
                    "cooked material",
                    (rows * thrum_render::abi::MATERIAL_BYTES) as u64,
                    wgpu::BufferUsages::STORAGE,
                );
                let [normal, white, glow] = &self.defaults;
                let views = maps(resident);
                let view = |slot: usize, neutral| {
                    wgpu::BindingResource::TextureView(
                        views[slot].map_or(neutral, |map| &map.array_view),
                    )
                };
                let sampler = own_sampler(&self.device, resident.material.sampling);
                let resources = [
                    buffer.as_entire_binding(),
                    view(0, white),
                    view(1, normal),
                    view(2, white),
                    view(3, glow),
                    wgpu::BindingResource::Sampler(sampler.as_ref().unwrap_or(&self.sampler)),
                ];
                let entries: Vec<_> = (0..)
                    .zip(resources)
                    .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
                    .chain(extra.cloned())
                    .collect();
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("cooked material"),
                    layout,
                    entries: &entries,
                });
                (group, buffer)
            })
            .unzip();
        let parts = model
            .parts
            .iter()
            .map(|&(submesh, material)| ModelPart {
                material: materials[material].clone(),
                finish: Finish::of(&model.materials[material].material),
                indices: submesh.index_offset..submesh.index_offset + submesh.index_count,
                meshlets: submesh.meshlet_offset..submesh.meshlet_offset + submesh.meshlet_count,
            })
            .collect();
        (parts, buffers)
    }
}

/// The model pipelines of rigid meshes on `target`'s surfaces.
pub(super) fn rigid(surface: &SceneSurface<'_>, target: &Target) -> ModelPipelines {
    const INSTANCE: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Uint32];
    let stream = |attributes, stride, step_mode| {
        Some(wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode,
            attributes,
        })
    };
    let positions = stream(
        const { &wgpu::vertex_attr_array![0 => Float32x3] },
        12,
        wgpu::VertexStepMode::Vertex,
    );
    let attributes = stream(
        const { &wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2] },
        12,
        wgpu::VertexStepMode::Vertex,
    );
    let instances = stream(
        &INSTANCE,
        super::INSTANCE_BYTES,
        wgpu::VertexStepMode::Instance,
    );
    let secondary = target.secondary_source.as_deref().unwrap_or_default();
    ModelPipelines::new(
        surface.device,
        &Surfaces {
            main: Source {
                text: &target.scene_source,
                surface: &target.main,
                fragment: surface.fragment_entry,
            },
            dry: target.dry_source.as_deref(),
            receiver: target.receiver.as_ref(),
            secondary: surface
                .secondary_surfaces
                .iter()
                .zip(&target.secondary)
                .map(|(view, surface)| Source {
                    text: secondary,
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
            material: &target.rigid_material,
        },
        &Vertices {
            source: &super::cooked_vertex_source,
            entry: "cooked_vertex",
            buffers: vec![positions.clone(), attributes.clone(), instances.clone()],
        },
        &CasterVertices {
            source: format!(
                "{}\n{}",
                include_str!("../shadow.wgsl"),
                include_str!("../material/model_rigid_caster.wgsl")
            ),
            entry: "masked_vertex",
            // The Sun pass of the parts without holes reads the first two.
            buffers: vec![positions, instances, attributes],
            palette: None,
        },
    )
}

impl BoundMesh {
    /// Draw this model's parts, from `indirect`'s surviving meshlets when the view culls them.
    fn draw_parts(
        &self,
        parts: &[ModelPart],
        pass: &mut wgpu::RenderPass<'_>,
        view: ModelPass<'_>,
        indirect: Option<&IndirectMesh>,
    ) {
        let streams = match view {
            ModelPass::Forward(_) => [&self.vertex[0], &self.vertex[1], &self.instance],
            ModelPass::Caster { .. } => [&self.vertex[0], &self.instance, &self.vertex[1]],
        };
        for (slot, stream) in (0..).zip(streams) {
            pass.set_vertex_buffer(slot, stream.slice(..));
        }
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        view.draw(parts, pass, |pass, piece| {
            if let Some(indirect) = indirect {
                pass.multi_draw_indexed_indirect(
                    &indirect.draws,
                    u64::from(piece.meshlets.start) * super::DRAW_ARGS_BYTES,
                    piece.meshlets.end - piece.meshlets.start,
                );
            } else {
                pass.draw_indexed(piece.indices.clone(), 0, 0..1);
            }
        });
    }
}

impl Bound {
    /// Draw every model `admits` through `view`; `indirect` finds the arguments that view culled.
    pub(super) fn draw_models(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: Option<ModelPass<'_>>,
        admits: impl Fn(&BoundMesh) -> bool,
        indirect: impl Fn(&BoundMesh) -> Option<&IndirectMesh>,
    ) -> usize {
        let Some(view) = view else { return 0 };
        let mut drawn = 0;
        for mesh in self.meshes.iter().filter(|mesh| admits(mesh)) {
            if let Some(parts) = mesh.look.model() {
                mesh.draw_parts(parts, pass, view, indirect(mesh));
                drawn += 1;
            }
        }
        drawn
    }
}

/// Mean base colour a ray sees on `model`, each part weighted by its share of the triangles.
pub(crate) fn reflection_colour(placement: &MeshPlacement, model: &ResidentModel) -> [f32; 3] {
    let mut sum = glam::Vec3::ZERO;
    let mut indices = 0.0;
    for &(submesh, material) in &*model.parts {
        let resident = &model.materials[material];
        let [red, green, blue, _] = record(placement, &resident.material).base_rgba;
        let share = submesh.index_count as f32;
        let mean = glam::Vec3::from(resident.mean.unwrap_or([1.0; 3]));
        sum += glam::vec3(red, green, blue) * mean * share;
        indices += share;
    }
    (sum / indices.max(1.0)).to_array()
}

#[cfg(test)]
pub(crate) mod tests;
