//! The pipelines that draw a wood: its models near by, the cards that stand in for them, what either
//! casts, and the views that a card is made of.

use std::sync::OnceLock;

use thrum_render::contribution::{
    CasterTargets, SceneShadowSurface, SceneSurface, SecondaryShadowCascade, compose_translucent,
};
use thrum_render::runtime::{DeviceSite, PipelineInput, RenderPipeline};

use super::pictures::{PICTURE, SIDE, VIEWS};
use crate::draw::model::{CASTER, Finish, SURFACE};

const LABEL: &str = "wood";
const BEND: &str = include_str!("bend.wgsl");
const VIEW: &str = include_str!("views.wgsl");
const CARD: &str = include_str!("card.wgsl");

/// Corners of a card in a map of the Sun.
pub(super) const CARD_CORNERS: u32 = 24;
/// Squares across and up a card in a shaded view, whose corners stand as near the eye as the plant does.
/// A plant that is small on the screen has a quarter of them, on every second corner.
const RELIEF: [u16; 2] = [4, 12];
/// Where such a card reads its pictures for that, after its material.
pub(super) const RELIEVED: u32 = 3;

/// The triangles of a card in a shaded view, by its corners from the foot up: those of one near the eye,
/// and of one far off.
pub(super) fn relief() -> [Vec<u16>; 2] {
    let [across, up] = RELIEF.map(usize::from);
    let row = RELIEF[0] + 1;
    [1, 2].map(|step| {
        let ups = (0..up).step_by(step);
        let squares = ups.flat_map(|up| (0..across).step_by(step).map(move |at| [at, up]));
        let corners = squares.flat_map(|[at, up]| {
            let [x, y] = [at + step, up + step];
            [[at, up], [x, up], [x, y], [at, up], [x, y], [at, y]]
        });
        let whole = |at: usize| u16::try_from(at).unwrap_or(0);
        corners
            .map(|[at, up]| whole(up) * row + whole(at))
            .collect()
    })
}

/// The layout of the pictures where the corners of a card read them.
pub(super) fn relief_layout(device: &DeviceSite) -> PipelineInput<wgpu::BindGroupLayout> {
    let stage = wgpu::ShaderStages::VERTEX;
    let picture = |slot| {
        thrum_render::binding::texture(
            slot,
            stage,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        )
    };
    let ends = wgpu::SamplerBindingType::Filtering;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("wood relief"),
        entries: &[
            picture(8),
            picture(9),
            thrum_render::binding::sampler(10, stage, ends),
        ],
    })
}

/// One plant in one pass: `WoodPlant` of `bend.wgsl`, from its place on.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Row {
    pub(super) place: [f32; 4],
    pub(super) turn: [f32; 4],
    pub(super) lean: [f32; 4],
    pub(super) more: [u32; 4],
}

/// What every plant of a kind shares: the start of `WoodPlant`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Own {
    pub(super) rows: [[f32; 4]; 3],
    pub(super) size: [f32; 4],
}

type Stream = Option<wgpu::VertexBufferLayout<'static>>;

const POSITIONS: Stream = Some(wgpu::VertexBufferLayout {
    array_stride: 12,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
});
const ATTRIBUTES: Stream = Some(wgpu::VertexBufferLayout {
    array_stride: 12,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2],
});
/// The same for every plant that a draw has.
const OWN: Stream = Some(wgpu::VertexBufferLayout {
    array_stride: 0,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4],
});
const PLANTS: Stream = Some(wgpu::VertexBufferLayout {
    array_stride: size_of::<Row>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 10 => Uint32x4],
});

/// The streams of a card, and of a model after them.
const CARD_STREAMS: [Stream; 2] = [OWN, PLANTS];
const MODEL_STREAMS: [Stream; 4] = [OWN, PLANTS, POSITIONS, ATTRIBUTES];

fn views() -> String {
    format!("const WOOD_VIEWS: f32 = {VIEWS}.0;\nconst WOOD_TEXELS: f32 = {SIDE}.0;\n{VIEW}")
}

/// What gives a pixel of a wood to a scene whose Sun is traced by rays, which wants the way its
/// surface goes on as well.
fn receives(scene: &str) -> &'static str {
    if scene.contains("fn shadow_tangent_surface(") {
        "fn wood_receives(plain: VertexOutput) -> VertexOutput {
            var output = plain;
            let near = plain.world_position - view.camera_xyz_time.xyz;
            output.shadow_surface = vec4(near, dot(near, plain.normal));
            return output;
        }"
    } else {
        "fn wood_receives(plain: VertexOutput) -> VertexOutput { return plain; }"
    }
}

/// WGSL of a wood in a shaded view, after its scene's own.
fn shaded_source(scene: &str, entries: &str) -> String {
    [
        &compose_translucent(scene.to_owned()),
        receives(scene),
        BEND,
        &views(),
        CARD,
        SURFACE,
        include_str!("near.wgsl"),
        &format!(
            "const WOOD_ACROSS: u32 = {}u;\nconst WOOD_UP: u32 = {}u;",
            RELIEF[0], RELIEF[1]
        ),
        include_str!("card_forward.wgsl"),
        entries,
    ]
    .join("\n")
}

fn picture_source(scene: &str) -> String {
    shaded_source(scene, include_str!("near_picture.wgsl"))
}

fn mirrored_source(scene: &str) -> String {
    shaded_source(scene, include_str!("near_mirrored.wgsl"))
}

fn caster_source() -> String {
    let material = format!("const MODEL_GROUP: u32 = 1u;\n{CASTER}");
    [&material, BEND, include_str!("cast.wgsl")].join("\n")
}

fn card_caster_source() -> String {
    [BEND, &views(), CARD, include_str!("card_cast.wgsl")].join("\n")
}

fn bake_source() -> String {
    [&views(), include_str!("bake.wgsl")].join("\n")
}

/// A pipeline that is compiled when something first needs it.
type Late = OnceLock<RenderPipeline>;

/// How a draw treats the depth of what is there.
#[derive(Clone, Copy)]
enum Depth {
    /// It hides what is farther.
    Hides,
    /// It lays its depth down and shows nothing.
    Fills,
    /// It lights what the last kind left.
    Lights,
}

/// Everything a wood draws in one shaded view with.
struct Shaded {
    device: DeviceSite,
    module: PipelineInput<wgpu::ShaderModule>,
    /// Of a model, and of a card, whose corners read its pictures too.
    layouts: [PipelineInput<wgpu::PipelineLayout>; 2],
    fragments: [&'static str; 2],
    colours: Vec<wgpu::TextureFormat>,
    depth: wgpu::TextureFormat,
    /// Parts without holes, by finish.
    whole: [Late; Finish::COUNT],
    /// The depth of the others by finish, and then the same for a plant whose card shows through it.
    fills: [Late; 2 * Finish::COUNT],
    /// What lights them.
    lights: [Late; Finish::COUNT],
    /// A card at once, and in the same two steps.
    cards: [Late; 3],
}

impl Shaded {
    fn new(
        device: &DeviceSite,
        source: String,
        groups: [&wgpu::BindGroupLayout; 4],
        shadowed: bool,
        colours: &[wgpu::TextureFormat],
        depth: wgpu::TextureFormat,
    ) -> Self {
        Self {
            device: device.clone(),
            module: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(LABEL),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            }),
            layouts: [&groups[..RELIEVED as usize], &groups].map(|groups| {
                let groups: Vec<_> = groups.iter().map(|group| Some(*group)).collect();
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(LABEL),
                    bind_group_layouts: &groups,
                    immediate_size: 0,
                })
            }),
            fragments: if shadowed {
                ["wood_shadowed_fragment", "wood_card_shadowed_fragment"]
            } else {
                ["wood_fragment", "wood_card_fragment"]
            },
            colours: colours.to_vec(),
            depth,
            whole: [const { Late::new() }; Finish::COUNT],
            fills: [const { Late::new() }; 2 * Finish::COUNT],
            lights: [const { Late::new() }; Finish::COUNT],
            cards: [const { Late::new() }; 3],
        }
    }

    fn pipeline(
        &self,
        layout: &wgpu::PipelineLayout,
        [vertex, fragment]: [&'static str; 2],
        buffers: &[Stream],
        constants: &[(&str, f64)],
        cull_mode: Option<wgpu::Face>,
        treats: Depth,
    ) -> RenderPipeline {
        let shows = !matches!(treats, Depth::Fills);
        let targets: Vec<_> = self
            .colours
            .iter()
            .map(|&format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: if shows {
                        wgpu::ColorWrites::ALL
                    } else {
                        wgpu::ColorWrites::empty()
                    },
                })
            })
            .collect();
        let lights = matches!(treats, Depth::Lights);
        self.device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(LABEL),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some(vertex),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode,
                ..Default::default()
            },
            depth_stencil: Some(if lights {
                wgpu::DepthStencilState {
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Equal),
                    ..depth(self.depth)
                }
            } else {
                depth(self.depth)
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants,
                    ..Default::default()
                },
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn model(&self, finish: Finish, treats: Depth, thins: bool) -> &RenderPipeline {
        let of = finish.index();
        let (late, fragment) = match treats {
            Depth::Hides => (&self.whole[of], self.fragments[0]),
            Depth::Fills => (
                &self.fills[of + Finish::COUNT * usize::from(thins)],
                "wood_fill",
            ),
            Depth::Lights => (&self.lights[of], self.fragments[0]),
        };
        late.get_or_init(|| {
            // Where only the nearest leaf is lit its holes are known.
            let fills = matches!(treats, Depth::Fills);
            let constants = [
                ("scene_two_sided_material", f64::from(finish.two_sided())),
                ("model_cutout", f64::from(fills && finish.cutout())),
                ("wood_leaves", f64::from(finish.is_leaf())),
                ("wood_thins", f64::from(fills && thins)),
            ];
            let cull = (!finish.two_sided()).then_some(wgpu::Face::Back);
            let entries = ["wood_vertex", fragment];
            let [layout, _] = &self.layouts;
            self.pipeline(layout, entries, &MODEL_STREAMS, &constants, cull, treats)
        })
    }

    fn card(&self, treats: Depth) -> &RenderPipeline {
        let (late, fragment) = match treats {
            Depth::Hides => (&self.cards[0], self.fragments[1]),
            Depth::Fills => (&self.cards[1], "wood_card_fill"),
            Depth::Lights => (&self.cards[2], self.fragments[1]),
        };
        late.get_or_init(|| {
            let entries = ["wood_card_vertex", fragment];
            let [_, layout] = &self.layouts;
            self.pipeline(layout, entries, &CARD_STREAMS, &[], None, treats)
        })
    }
}

fn depth(format: wgpu::TextureFormat) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Greater),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// What draws a wood into one sort of shadow map.
pub(super) struct Casters {
    /// The parts of a model without holes, and those with some.
    model: [RenderPipeline; 2],
    /// None for the light of a lamp, whose rays do not run side by side.
    card: RenderPipeline,
}

impl Casters {
    fn new(
        device: &DeviceSite,
        shadow: &SceneShadowSurface<'_>,
        material: &wgpu::BindGroupLayout,
        modules: &[PipelineInput<wgpu::ShaderModule>; 2],
    ) -> Self {
        let pipeline =
            |module: &wgpu::ShaderModule, entries: [&'static str; 2], buffers: &[Stream]| {
                let holes = !entries[1].is_empty();
                let groups = [Some(shadow.view_layout), holes.then_some(material)];
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(LABEL),
                    bind_group_layouts: &groups[..if holes { 2 } else { 1 }],
                    immediate_size: 0,
                });
                device.render(&wgpu::RenderPipelineDescriptor {
                    label: Some("wood casters"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module,
                        entry_point: Some(entries[0]),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers,
                    },
                    primitive: crate::draw::caster_primitive(shadow),
                    depth_stencil: Some(crate::draw::caster_depth(shadow)),
                    multisample: wgpu::MultisampleState::default(),
                    fragment: holes.then(|| wgpu::FragmentState {
                        module,
                        entry_point: Some(entries[1]),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let [models, cards] = modules;
        Self {
            model: [
                pipeline(models, ["wood_caster", ""], &MODEL_STREAMS[..3]),
                pipeline(
                    models,
                    ["wood_masked_caster", "masked_caster"],
                    &MODEL_STREAMS,
                ),
            ],
            card: pipeline(cards, ["wood_card_caster", "wood_card_cast"], &CARD_STREAMS),
        }
    }

    pub(super) fn model(&self, cutout: bool) -> &RenderPipeline {
        &self.model[usize::from(cutout)]
    }

    pub(super) fn card(&self) -> &RenderPipeline {
        &self.card
    }
}

/// Everything that draws a wood on the surfaces of one scene.
pub(super) struct Programs {
    main: Shaded,
    mirrored: Vec<Shaded>,
    casters: CasterTargets<Casters>,
    mirrored_casters: Vec<Option<Casters>>,
}

impl Programs {
    pub(super) fn new(surface: &SceneSurface<'_>) -> Self {
        let device = surface.device;
        let relief = relief_layout(device);
        let main = Shaded::new(
            device,
            picture_source(surface.shader_source),
            [
                surface.view_layout,
                surface.light_layout,
                surface.material_layout,
                &relief,
            ],
            surface.fragment_entry == "shadowed_fragment",
            &surface.color_formats,
            surface.depth_format,
        );
        let mirrored = surface.secondary_surfaces.iter().map(|view| {
            Shaded::new(
                device,
                mirrored_source(view.shader_source),
                [
                    view.view_layout,
                    view.light_layout,
                    view.material_layout,
                    &relief,
                ],
                view.fragment_entry == "secondary_shadowed_fragment",
                &[view.colour_format],
                view.depth_format,
            )
        });
        let modules = [caster_source(), card_caster_source()].map(|source| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("wood casters"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        });
        let casters = |shadow: &SceneShadowSurface<'_>| {
            Casters::new(device, shadow, surface.material_layout, &modules)
        };
        Self {
            main,
            mirrored: mirrored.collect(),
            casters: CasterTargets::new(surface, casters),
            mirrored_casters: surface
                .secondary_surfaces
                .iter()
                .map(|view| view.shadow.as_ref().map(casters))
                .collect(),
        }
    }

    /// What draws a part of a model that hides what is behind it whole.
    pub(super) fn whole(&self, finish: Finish) -> &RenderPipeline {
        self.main.model(finish, Depth::Hides, false)
    }

    /// What lays down the depth of a part with holes, or of one that a card shows through.
    pub(super) fn fill(&self, finish: Finish, thins: bool) -> &RenderPipeline {
        self.main.model(finish, Depth::Fills, thins)
    }

    /// What lights such a part after that.
    pub(super) fn light(&self, finish: Finish) -> &RenderPipeline {
        self.main.model(finish, Depth::Lights, false)
    }

    pub(super) fn fill_cards(&self) -> &RenderPipeline {
        self.main.card(Depth::Fills)
    }

    pub(super) fn light_cards(&self) -> &RenderPipeline {
        self.main.card(Depth::Lights)
    }

    /// What draws cards into a view beside the picture.
    pub(super) fn mirrored(&self, index: usize) -> Option<&RenderPipeline> {
        Some(self.mirrored.get(index)?.card(Depth::Hides))
    }

    pub(super) fn casters(
        &self,
        view: Option<usize>,
        map: &SecondaryShadowCascade,
    ) -> Option<&Casters> {
        match view {
            None => self.casters.get(Some(map)),
            Some(index) => self.mirrored_casters.get(index)?.as_ref(),
        }
    }

    /// Compile what plants of these finishes need, before a picture waits for it.
    pub(super) fn prepare(&self, finishes: &[Finish]) {
        self.fill_cards();
        self.light_cards();
        for view in &self.mirrored {
            view.card(Depth::Hides);
        }
        for finish in finishes {
            if !finish.cutout() {
                self.whole(*finish);
            }
            self.fill(*finish, false);
            self.fill(*finish, true);
            self.light(*finish);
        }
    }
}

/// What makes the views of a card, for as long as the device lasts.
pub(super) struct Bakers {
    device: DeviceSite,
    module: PipelineInput<wgpu::ShaderModule>,
    layout: PipelineInput<wgpu::PipelineLayout>,
    models: [Late; Finish::COUNT],
    halve: RenderPipeline,
    pub(super) halve_group: PipelineInput<wgpu::BindGroupLayout>,
}

const PICTURES: [Option<wgpu::ColorTargetState>; 2] = [const {
    Some(wgpu::ColorTargetState {
        format: PICTURE,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    })
}; 2];

impl Bakers {
    /// The depth that a view is drawn over.
    pub(super) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

    pub(super) fn new(device: &DeviceSite, material: &wgpu::BindGroupLayout) -> Self {
        let module = |label, source: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let layout = |label, group: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(group)],
                immediate_size: 0,
            })
        };
        let whole = |slot| {
            thrum_render::binding::texture(
                slot,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            )
        };
        let halve_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wood halving"),
            entries: &[whole(0), whole(1)],
        });
        let halving = module("wood halving", include_str!("halve.wgsl").to_owned());
        let halve = device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("wood halving"),
            layout: Some(&layout("wood halving", &halve_group)),
            vertex: wgpu::VertexState {
                module: &halving,
                entry_point: Some("halve_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &halving,
                entry_point: Some("halve"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &PICTURES,
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            device: device.clone(),
            module: module("wood views", bake_source()),
            layout: layout("wood views", material),
            models: [const { Late::new() }; Finish::COUNT],
            halve,
            halve_group,
        }
    }

    pub(super) const fn halve(&self) -> &RenderPipeline {
        &self.halve
    }

    pub(super) fn model(&self, finish: Finish) -> &RenderPipeline {
        self.models[finish.index()].get_or_init(|| {
            let constants = [
                ("wood_two_sided", f64::from(finish.two_sided())),
                ("wood_cutout", f64::from(finish.cutout())),
            ];
            self.device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("wood views"),
                layout: Some(&self.layout),
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some("wood_bake_vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[OWN, POSITIONS, ATTRIBUTES],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: (!finish.two_sided()).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(depth(Self::DEPTH)),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some("wood_bake"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &PICTURES,
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_of_casters_and_views_are_sound() {
        for source in [
            caster_source(),
            card_caster_source(),
            bake_source(),
            include_str!("halve.wgsl").to_owned(),
        ] {
            let module = wgpu::naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
            let mut validator = wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::empty(),
            );
            if let Err(error) = validator.validate(&module) {
                panic!("{}", error.emit_to_string(&source));
            }
        }
    }
}
