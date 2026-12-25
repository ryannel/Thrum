//! What the device holds for a ground, and the programs that make and draw it.
use thrum_land::{Page, Paint, TILE_SIDE};
use thrum_render::{
    contribution::{CasterTargets, SceneShadowSurface, SceneSurface, SecondarySceneSurface},
    memory::MemoryTally,
    runtime::{ComputePipeline, DeviceSite, PipelineInput, RenderPipeline},
};

use crate::{
    feed::{MadeSoil, Pictures, SoilLook, SoilPictures},
    grass::{Drawers, Field, Grass, Growers, Seen, Under},
    pages::{SHARP, Square, sizes},
    select::PATCH,
};

/// Soils a land can have.
const SOILS: usize = 128;
/// Mips of a painted page, down to one texel a cell and a half.
const PAINT_MIPS: u32 = 4;
/// Texels along a side of a painted page.
const PAINT_SIDE: u32 = Paint::side(SHARP).cast_unsigned();
const PAIR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Bytes a pass's numbers have to begin at a multiple of.
const ALIGN: u64 = 256;

/// `GroundFrame` of `ground.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Frame {
    pub(crate) origin: [f32; 2],
    pub(crate) cell: f32,
    pub(crate) ring: f32,
    pub(crate) eye: [f32; 2],
    pub(crate) lens: f32,
    pub(crate) history: u32,
    pub(crate) size: [f32; 2],
    pub(crate) top: u32,
    pub(crate) start: f32,
    pub(crate) floor: f32,
    pub(crate) padding: [f32; 3],
    pub(crate) grass: Seen,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Soil {
    colour: [f32; 4],
    shape: [f32; 4],
    varies: [f32; 4],
    grows: [f32; 4],
    leaf: [f32; 4],
    petals: [f32; 4],
}

impl Soil {
    /// Bare ground of one colour.
    const PLAIN: Self = Self {
        colour: [0.5, 0.5, 0.5, 0.9],
        shape: [0.4, -1.0, 0.0, 0.0],
        varies: [0.0; 4],
        grows: [0.0; 4],
        leaf: [0.0; 4],
        petals: [0.0; 4],
    };

    /// The grass on it, as `soils.wgsl` has it.
    fn with(mut self, look: &SoilLook) -> Self {
        if let Some(grass) = &look.grass {
            // How much of the ground the blades hide.
            let hides = 1.0 - (-3.0 * grass.thick * (grass.height / 0.35).min(1.5)).exp();
            let [r, g, b] = grass.leaf;
            self.grows = [grass.height, grass.thick, grass.dry, grass.flowers];
            self.leaf = [r, g, b, hides];
            self.shape[3] = crate::grass::petals_share(grass);
            let [r, g, b] = grass.petals;
            let [red, green, blue] = look.far_colour;
            let light = 0.3 * red + 0.6 * green + 0.1 * blue;
            self.petals = [r, g, b, light.max(0.01).recip()];
        }
        self
    }
}

/// Bytes a texel to paint takes: its soils, its normal and its height.
const TEXEL: u64 = 12;
/// Bytes of texels that are kept room for between one page and the next.
const SOURCES_KEPT: u64 = 4 << 20;

/// Layers before the first soil's: how all ground varies from place to place.
const VARIES: u32 = 2;
/// The kind of `made.wgsl` that makes them.
const VARIES_KIND: u32 = 6;

/// How a soil varies from place to place (`ground_vary` in `soils.wgsl`), how much its picture shows
/// again, larger, and whether it is laid from the side.
const fn varies(look: &SoilLook) -> [f32; 4] {
    const EARTH: f32 = 0.25;
    const ROCK: f32 = 0.75;
    let [apart, larger] = match look.pictures {
        // One material all over is the colour somebody asked for.
        Pictures::None => [0.0, 0.0],
        Pictures::Made(MadeSoil::Grass) => [0.7 * EARTH, 0.0],
        Pictures::Made(MadeSoil::Rock) => [ROCK, 1.0],
        Pictures::Made(MadeSoil::Mud) => [0.45 * EARTH, 0.0],
        Pictures::Made(MadeSoil::Snow) => [0.16 * EARTH, 0.25],
        Pictures::Made(MadeSoil::Sand) => [0.3 * EARTH, 0.0],
        Pictures::Held(_) if look.cliff => [0.6, 0.6],
        Pictures::Made(MadeSoil::Gravel) | Pictures::Held(_) => [0.6 * EARTH, 0.35],
    };
    [apart, larger, if look.cliff { 1.0 } else { 0.0 }, 0.0]
}

/// `GroundPaint` of `paint.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct PaintPlace {
    pub(crate) corner: [f32; 2],
    pub(crate) metres: f32,
    pub(crate) side: u32,
}

pub(crate) const fn buffer(
    binding: u32,
    stages: wgpu::ShaderStages,
    uniform: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: stages,
        ty: wgpu::BindingType::Buffer {
            ty: if uniform {
                wgpu::BufferBindingType::Uniform
            } else {
                wgpu::BufferBindingType::Storage { read_only: true }
            },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) const fn texture(
    binding: u32,
    stages: wgpu::ShaderStages,
    sample_type: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: stages,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

pub(crate) const fn sampler(
    binding: u32,
    stages: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: stages,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

const fn written(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: PAIR,
            view_dimension: wgpu::TextureViewDimension::D2Array,
        },
        count: None,
    }
}

const FILTERED: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: true };
const PLAIN: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: false };

/// The shape of a ground. Its frame is the one uniform buffer that a ground adds to those a fragment
/// of the scene has, and the light step leaves one free for that in Chrome. So the table of soils is a
/// storage buffer, and what grass is drawn by lies in the frame.
const SHAPE: [wgpu::BindGroupLayoutEntry; 3] = [
    buffer(0, wgpu::ShaderStages::VERTEX_FRAGMENT, true),
    buffer(1, wgpu::ShaderStages::VERTEX, false),
    texture(2, wgpu::ShaderStages::VERTEX, PLAIN),
];

const fn soils(stages: wgpu::ShaderStages) -> [wgpu::BindGroupLayoutEntry; 3] {
    [
        buffer(3, stages, false),
        texture(4, stages, FILTERED),
        sampler(5, stages),
    ]
}

/// The shape and what lies on it.
fn whole() -> Vec<wgpu::BindGroupLayoutEntry> {
    let stages = wgpu::ShaderStages::FRAGMENT;
    let near = [
        texture(6, stages, wgpu::TextureSampleType::Uint),
        texture(7, stages, FILTERED),
        sampler(8, stages),
    ];
    [SHAPE, soils(stages), near].concat()
}

/// The layouts every pass of a ground is bound by.
pub(crate) struct Bindings {
    /// The shape alone, for the maps of the Sun.
    shape: wgpu::BindGroupLayout,
    /// The shape and what lies on it.
    whole: wgpu::BindGroupLayout,
    paint: wgpu::BindGroupLayout,
    soils: wgpu::BindGroupLayout,
    halve: wgpu::BindGroupLayout,
    make: wgpu::BindGroupLayout,
}

impl Bindings {
    fn new(device: &wgpu::Device) -> Self {
        use wgpu::ShaderStages as S;
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let mut written_heights = buffer(2, S::COMPUTE, false);
        written_heights.ty = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        Self {
            shape: layout("ground shape", &SHAPE),
            whole: layout("ground", &whole()),
            paint: layout(
                "ground paint",
                &[
                    buffer(0, S::COMPUTE, false),
                    buffer(1, S::COMPUTE, true),
                    written(2),
                ],
            ),
            soils: layout("ground soils", &soils(S::COMPUTE)),
            halve: layout(
                "ground halving",
                &[texture(0, S::COMPUTE, PLAIN), written(1)],
            ),
            make: layout(
                "ground soil",
                &[buffer(0, S::COMPUTE, true), written(1), written_heights],
            ),
        }
    }
}

/// The programs, compiled against one prepared scene.
pub(crate) struct Programs {
    pub(crate) forward: RenderPipeline,
    /// Blades of grass, where the ground they stand on is drawn after them.
    pub(crate) grass: Drawers,
    pub(crate) receiver: Option<RenderPipeline>,
    pub(crate) casters: CasterTargets<RenderPipeline>,
    /// One for each view beside the picture, by its index.
    pub(crate) mirrored: Vec<Mirrored>,
}

/// The programs that draw a view beside the picture, and the maps of the Sun that it alone reads.
pub(crate) struct Mirrored {
    pub(crate) forward: RenderPipeline,
    pub(crate) caster: Option<RenderPipeline>,
}

/// The programs that paint, which no scene changes.
pub(crate) struct Painters {
    paint: ComputePipeline,
    halve: ComputePipeline,
    raise: ComputePipeline,
    light: ComputePipeline,
}

/// Pages whose heights lie side by side in one layer, so that all of a land's fit the layers there are.
const ABREAST: u32 = 2;

/// Which group the ground's own entries are bound to, for the programs that share them, and where a
/// page's heights are.
pub(crate) fn group(at: u32) -> String {
    let side = Page::SIDE;
    format!(
        "const GROUND = {at}u;\nconst GROUND_ABREAST = {ABREAST}u;\nconst GROUND_SIDE = {side};\n"
    )
}

/// The scene's own source with the ground's shading after it, and the entries that end it.
fn forward_source(scene: &str, entries: &str) -> String {
    // A scene whose Sun is traced by rays takes the triangle that each pixel lies on as well.
    let traced = scene.contains("fn shadow_tangent_surface(");
    // One with no clouds has no name for their shade, and one whose lamps throw shadows wants the
    // surface's own normal for them.
    let clouds = if scene.contains("fn cloud_factor(") {
        "cloud_factor(point)"
    } else {
        "1.0"
    };
    let lamps = if scene.contains("screen_position: vec4<f32>, geometric_normal: vec3<f32>)") {
        ", slope"
    } else {
        ""
    };
    [
        scene,
        &format!(
            "fn grass_clouds(point: vec3<f32>) -> f32 {{ return {clouds}; }}
            fn grass_lamps(colour: vec3<f32>, rough: f32, normal: vec3<f32>, v: vec3<f32>,
                point: vec3<f32>, pixel: vec4<f32>, slope: vec3<f32>) -> vec3<f32> {{
                return local_radiance(colour, 0.0, rough, normal, v, point, pixel{lamps});
            }}"
        ),
        &group(2),
        include_str!("ground.wgsl"),
        include_str!("soils.wgsl"),
        include_str!("grass.wgsl"),
        include_str!("canopy.wgsl"),
        if traced {
            include_str!("traced.wgsl")
        } else {
            include_str!("mapped.wgsl")
        },
        include_str!("forward.wgsl"),
        entries,
    ]
    .join("\n")
}

fn picture_source(scene: &str) -> String {
    let entries = concat!(include_str!("picture.wgsl"), include_str!("blades.wgsl"));
    forward_source(scene, entries)
}

fn mirrored_source(scene: &str) -> String {
    forward_source(scene, include_str!("mirrored.wgsl"))
}

fn caster_source() -> String {
    group(1) + include_str!("ground.wgsl") + include_str!("caster.wgsl")
}

fn paint_source() -> String {
    group(1) + include_str!("soils.wgsl") + include_str!("paint.wgsl")
}

const SQUARES: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Square>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Sint32x4, 1 => Uint32x4, 2 => Uint32x4],
};

/// What the programs that shade the ground of one view are compiled for.
struct Shading<'a> {
    device: &'a DeviceSite,
    module: PipelineInput<wgpu::ShaderModule>,
    layout: PipelineInput<wgpu::PipelineLayout>,
}

impl<'a> Shading<'a> {
    fn new(
        device: &'a DeviceSite,
        source: String,
        [view, light]: [&wgpu::BindGroupLayout; 2],
        bindings: &Bindings,
    ) -> Self {
        let layouts = [Some(view), Some(light), Some(&bindings.whole)];
        Self {
            device,
            module: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("ground"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            }),
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ground"),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            }),
        }
    }

    /// `again` draws over the depth that is there already, and leaves it as it is.
    fn program(
        &self,
        label: &str,
        entry: &str,
        colours: &[wgpu::TextureFormat],
        depth: wgpu::TextureFormat,
        again: bool,
    ) -> RenderPipeline {
        let targets: Vec<_> = colours
            .iter()
            .map(|&format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            })
            .collect();
        self.device.render(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("ground_vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(SQUARES)],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: Some(!again),
                depth_compare: Some(if again {
                    wgpu::CompareFunction::Equal
                } else {
                    wgpu::CompareFunction::Greater
                }),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

impl Programs {
    pub(crate) fn new(surface: &SceneSurface<'_>, bindings: &Bindings) -> Self {
        let device = surface.device;
        let shading = Shading::new(
            device,
            picture_source(surface.shader_source),
            [surface.view_layout, surface.light_layout],
            bindings,
        );
        let shadowed = surface.fragment_entry == "shadowed_fragment";
        let entry = if shadowed {
            "ground_shadowed_fragment"
        } else {
            "ground_fragment"
        };
        Self {
            grass: Drawers::new(surface, &shading.module, &shading.layout, shadowed),
            forward: shading.program(
                "ground",
                entry,
                &surface.color_formats,
                surface.depth_format,
                false,
            ),
            receiver: surface.ambient_receiver.map(|receiver| {
                shading.program(
                    "ground ambient receiver",
                    receiver.fragment_entry,
                    &[receiver.color_format],
                    receiver.depth_format,
                    true,
                )
            }),
            casters: CasterTargets::without_lamps(surface, |shadow| {
                caster(device, shadow, bindings)
            }),
            mirrored: surface
                .secondary_surfaces
                .iter()
                .map(|view| Mirrored::new(device, view, bindings))
                .collect(),
        }
    }
}

impl Mirrored {
    fn new(device: &DeviceSite, view: &SecondarySceneSurface<'_>, bindings: &Bindings) -> Self {
        let shading = Shading::new(
            device,
            mirrored_source(view.shader_source),
            [view.view_layout, view.light_layout],
            bindings,
        );
        let entry = match view.fragment_entry {
            "secondary_shadowed_fragment" => "ground_mirrored_shadowed_fragment",
            _ => "ground_mirrored_fragment",
        };
        Self {
            forward: shading.program(
                "ground mirrored",
                entry,
                &[view.colour_format],
                view.depth_format,
                false,
            ),
            caster: view
                .shadow
                .as_ref()
                .map(|shadow| caster(device, shadow, bindings)),
        }
    }
}

fn caster(
    device: &DeviceSite,
    shadow: &SceneShadowSurface<'_>,
    bindings: &Bindings,
) -> RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ground Sun casters"),
        source: wgpu::ShaderSource::Wgsl(caster_source().into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ground Sun casters"),
        bind_group_layouts: &[Some(shadow.view_layout), Some(&bindings.shape)],
        immediate_size: 0,
    });
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("ground Sun casters"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("ground_caster"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(SQUARES)],
        },
        // A hill is seen by a low Sun from its far side too.
        primitive: wgpu::PrimitiveState {
            unclipped_depth: shadow.unclipped_depth,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: shadow.depth_format,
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
}

impl Painters {
    fn new(device: &DeviceSite, bindings: &Bindings) -> Self {
        let program = |label, source: String, layouts: &[&wgpu::BindGroupLayout], entry: &str| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let layouts: Vec<_> = layouts.iter().copied().map(Some).collect();
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            });
            device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let made = || include_str!("made.wgsl").to_owned();
        Self {
            paint: program(
                "ground paint",
                paint_source(),
                &[&bindings.paint, &bindings.soils],
                "paint_page",
            ),
            halve: program(
                "ground halving",
                include_str!("mips.wgsl").to_owned(),
                &[&bindings.halve],
                "halve",
            ),
            raise: program("ground soil heights", made(), &[&bindings.make], "raise"),
            light: program("ground soil normals", made(), &[&bindings.make], "light"),
        }
    }
}

/// What lasts as long as the device.
pub(crate) struct Kit {
    pub(crate) device: DeviceSite,
    pub(crate) queue: wgpu::Queue,
    pub(crate) bindings: Bindings,
    painters: Painters,
    pub(crate) growers: Growers,
    pub(crate) grid: wgpu::Buffer,
    pictured: wgpu::Sampler,
    painted: wgpu::Sampler,
}

/// Corners of a patch's triangles, and of those of a wall along one side of it, which come after.
pub(crate) const CORNERS: u32 = (PATCH * PATCH * 6).cast_unsigned();
pub(crate) const WALL: u32 = (PATCH * 6).cast_unsigned();

impl Kit {
    pub(crate) fn new(device: &DeviceSite, queue: &wgpu::Queue) -> Self {
        let bindings = Bindings::new(device);
        let painters = Painters::new(device, &bindings);
        let grid = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground patch corners"),
            size: u64::from(CORNERS + WALL) * 2,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let side = PATCH.cast_unsigned();
        // Cut from the lowest x and z to the highest, as collision is. The wall's two rows follow
        // the patch's as if they were two more.
        let wall = (side + 1) * side + side + 1;
        let corners: Vec<u16> = (0..side * side)
            .map(|cell| cell / side * (side + 1) + cell % side)
            .chain(wall..wall + side)
            .flat_map(|north| {
                let south = north + side + 1;
                [north, south, south + 1, north, south + 1, north + 1]
            })
            .map(|corner| u16::try_from(corner).unwrap_or(0))
            .collect();
        queue.write_buffer(&grid, 0, bytemuck::cast_slice(&corners));
        let sampler = |label, address| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 8,
                ..Default::default()
            })
        };
        Self {
            pictured: sampler("ground soils", wgpu::AddressMode::Repeat),
            painted: sampler("ground pages", wgpu::AddressMode::ClampToEdge),
            device: device.clone(),
            queue: queue.clone(),
            bindings,
            painters,
            growers: Growers::new(device),
            grid,
        }
    }
}

/// The pictures of a land's soils.
pub(crate) struct Soils {
    looks: Vec<SoilLook>,
    /// Each picture there is, whose first layer is twice its place.
    pictures: Vec<Pictures>,
    texture: wgpu::Texture,
    /// A `Soil` for each of them.
    table: wgpu::Buffer,
    group: wgpu::BindGroup,
    /// The pictures are not on the device yet.
    waits: bool,
}

/// Mips of a soil's picture, the last of which is one pixel.
const SOIL_MIPS: u32 = SoilPictures::SIDE.ilog2() + 1;

impl Soils {
    pub(crate) fn new(kit: &Kit, looks: &[SoilLook]) -> Self {
        let mut pictures: Vec<Pictures> = Vec::new();
        let mut table = [Soil::PLAIN; SOILS];
        for (row, look) in table.iter_mut().zip(looks) {
            let place = (look.pictures != Pictures::None).then(|| {
                let known = pictures.iter().position(|known| *known == look.pictures);
                known.unwrap_or_else(|| {
                    pictures.push(look.pictures.clone());
                    pictures.len() - 1
                })
            });
            let [r, g, b] = look.colour;
            #[expect(clippy::cast_precision_loss, reason = "a land has at most 128 soils")]
            let layer = place.map_or(-1.0, |place| (2 * place) as f32 + VARIES as f32);
            *row = Soil {
                colour: [r, g, b, look.roughness],
                shape: [look.covers.recip(), layer, look.metal, 0.0],
                varies: varies(look),
                ..Soil::PLAIN
            }
            .with(look);
        }
        let layers = u32::try_from(2 * pictures.len()).unwrap_or(0) + VARIES;
        // With no picture nothing varies either, and there is one pixel to bind.
        let side = if pictures.is_empty() {
            1
        } else {
            SoilPictures::SIDE
        };
        let texture = kit.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ground soils"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: layers,
            },
            mip_level_count: side.ilog2() + 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PAIR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let table_buffer = kit.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground soils"),
            size: size_of_val(&table) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        kit.queue
            .write_buffer(&table_buffer, 0, bytemuck::cast_slice(&table));
        let mut soils = Self {
            looks: looks.to_vec(),
            waits: !pictures.is_empty(),
            pictures,
            group: kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ground soils"),
                layout: &kit.bindings.soils,
                entries: &soil_entries(&table_buffer, &whole_view(&texture), &kit.pictured),
            }),
            texture,
            table: table_buffer,
        };
        soils.send(kit);
        soils
    }

    pub(crate) fn looks(&self) -> &[SoilLook] {
        &self.looks
    }

    /// Send the pictures that a game brings.
    fn send(&mut self, kit: &Kit) {
        for (place, pictures) in (0_u32..).zip(&self.pictures) {
            let Pictures::Held(held) = pictures else {
                continue;
            };
            for (layer, bytes) in (2 * place + VARIES..).zip(held.bytes()) {
                let side = SoilPictures::SIDE;
                kit.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: layer,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(side * 4),
                        rows_per_image: Some(side),
                    },
                    wgpu::Extent3d {
                        width: side,
                        height: side,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }

    pub(crate) const fn waits(&self) -> bool {
        self.waits
    }

    /// The frame that made the pictures was sent to the device.
    pub(crate) const fn submitted(&mut self) {
        self.waits = false;
    }

    /// Make the pictures that Thrum makes, and halve all of them.
    pub(crate) fn encode(&self, kit: &Kit, pass: &mut wgpu::ComputePass<'_>) {
        let side = SoilPictures::SIDE;
        self.make(kit, pass, VARIES_KIND, 0);
        for mip in 1..SOIL_MIPS {
            halve(kit, pass, &self.texture, [0, mip], side);
        }
        for (place, pictures) in (0_u32..).zip(&self.pictures) {
            let layer = 2 * place + VARIES;
            if let Pictures::Made(made) = pictures {
                self.make(kit, pass, *made as u32, layer);
            }
            for mip in 1..SOIL_MIPS {
                halve(kit, pass, &self.texture, [layer, mip], side);
            }
        }
    }

    fn make(&self, kit: &Kit, pass: &mut wgpu::ComputePass<'_>, kind: u32, layer: u32) {
        let side = SoilPictures::SIDE;
        let uniform = kit.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground soil"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let kind = [kind, 0, 0, 0];
        kit.queue
            .write_buffer(&uniform, 0, bytemuck::cast_slice(&kind));
        let heights = kit.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground soil heights"),
            size: u64::from(side) * u64::from(side) * TEXEL,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let view = pair_view(&self.texture, layer, 0);
        let group = kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground soil"),
            layout: &kit.bindings.make,
            entries: &[
                bound(0, uniform.as_entire_binding()),
                bound(1, wgpu::BindingResource::TextureView(&view)),
                bound(2, heights.as_entire_binding()),
            ],
        });
        pass.set_bind_group(0, &group, &[]);
        for program in [&kit.painters.raise, &kit.painters.light] {
            pass.set_pipeline(program);
            pass.dispatch_workgroups(side / 8, side / 8, 1);
        }
    }
}

pub(crate) const fn bound(
    binding: u32,
    resource: wgpu::BindingResource<'_>,
) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource }
}

fn soil_entries<'a>(
    table: &'a wgpu::Buffer,
    pictures: &'a wgpu::TextureView,
    sampler: &'a wgpu::Sampler,
) -> [wgpu::BindGroupEntry<'a>; 3] {
    [
        bound(3, table.as_entire_binding()),
        bound(4, wgpu::BindingResource::TextureView(pictures)),
        bound(5, wgpu::BindingResource::Sampler(sampler)),
    ]
}

fn whole_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// One mip of a pair of layers.
fn pair_view(texture: &wgpu::Texture, layer: u32, mip: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        base_mip_level: mip,
        mip_level_count: Some(1),
        base_array_layer: layer,
        array_layer_count: Some(2),
        ..Default::default()
    })
}

/// Make a mip of a pair of layers from the one before it.
fn halve(
    kit: &Kit,
    pass: &mut wgpu::ComputePass<'_>,
    texture: &wgpu::Texture,
    [layer, mip]: [u32; 2],
    side: u32,
) {
    let [above, under] = [mip - 1, mip].map(|mip| pair_view(texture, layer, mip));
    let group = kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ground halving"),
        layout: &kit.bindings.halve,
        entries: &[
            bound(0, wgpu::BindingResource::TextureView(&above)),
            bound(1, wgpu::BindingResource::TextureView(&under)),
        ],
    });
    let count = (side >> mip).max(1).div_ceil(8);
    pass.set_pipeline(&kit.painters.halve);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(count, count, 1);
}

/// The textures and buffers of one land.
pub(crate) struct Store {
    heights: wgpu::Texture,
    near: wgpu::Texture,
    painted: wgpu::Texture,
    frame: wgpu::Buffer,
    cones: wgpu::Buffer,
    pub(crate) squares: wgpu::Buffer,
    sources: wgpu::Buffer,
    places: wgpu::Buffer,
    /// None until a soil grows some.
    grass: Option<Grass>,
    pub(crate) shape: wgpu::BindGroup,
    pub(crate) whole: wgpu::BindGroup,
}

impl Store {
    pub(crate) fn new(kit: &Kit, land: &thrum_land::Land, soils: &Soils) -> Self {
        let [near, painted] = sizes(land).map(|count| u32::try_from(count).unwrap_or(1));
        let device = &kit.device;
        let texture = |label, [width, side]: [i32; 2], layers: u32, mips, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: width.cast_unsigned(),
                    height: side.cast_unsigned(),
                    depth_or_array_layers: layers.max(1),
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
                view_formats: &[],
            })
        };
        let copied = wgpu::TextureUsages::COPY_DST;
        let heights = texture(
            "ground heights",
            [Page::SIDE * ABREAST.cast_signed(), Page::SIDE],
            (near + painted).div_ceil(ABREAST),
            1,
            wgpu::TextureFormat::R32Float,
            copied,
        );
        let near = texture(
            "ground soils near by",
            [TILE_SIDE; 2],
            near,
            1,
            wgpu::TextureFormat::R32Uint,
            copied,
        );
        let painted = texture(
            "ground painted",
            [Paint::side(SHARP); 2],
            2 * painted.max(1),
            PAINT_MIPS,
            PAIR,
            wgpu::TextureUsages::STORAGE_BINDING,
        );
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let frame = buffer(
            "ground frame",
            size_of::<Frame>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let cones = buffer("ground late pages", 32 * 1_024, wgpu::BufferUsages::STORAGE);
        let textures = [&heights, &near, &painted];
        let (shape, whole) = groups(kit, soils, textures, &frame, &cones, None);
        Self {
            squares: buffer(
                "ground patches",
                size_of::<Square>() as u64 * 2_048,
                wgpu::BufferUsages::VERTEX,
            ),
            sources: sources(&kit.device),
            places: buffer("ground paint places", ALIGN, wgpu::BufferUsages::UNIFORM),
            heights,
            near,
            painted,
            frame,
            cones,
            grass: None,
            shape,
            whole,
        }
    }

    /// Bind other soils.
    pub(crate) fn rebind(&mut self, kit: &Kit, soils: &Soils) {
        (self.shape, self.whole) = groups(
            kit,
            soils,
            [&self.heights, &self.near, &self.painted],
            &self.frame,
            &self.cones,
            self.grass.as_mut(),
        );
    }

    /// Look for the grass of a picture on this land.
    pub(crate) fn grow(&mut self, kit: &Kit, soils: &Soils, field: &Field<'_>) {
        let grass = self.grass.get_or_insert_with(|| Grass::new(kit));
        if grass.write(kit, field) {
            self.rebind(kit, soils);
        }
    }

    /// What a picture's grass is drawn by, or none where nothing grows.
    pub(crate) fn seen(&self) -> Seen {
        let grass = self.grass.as_ref();
        grass.map_or_else(Seen::default, |grass| grass.seen)
    }

    /// The grass of this picture, if it has any.
    pub(crate) fn grass(&self) -> Option<&Grass> {
        self.grass.as_ref().filter(|grass| grass.waits())
    }

    /// The device has this picture.
    pub(crate) const fn submitted(&mut self) {
        if let Some(grass) = &mut self.grass {
            grass.submitted();
        }
    }

    pub(crate) fn write_page(&self, kit: &Kit, sent: &crate::pages::Send) {
        let write = |texture: &wgpu::Texture, [x, layer]: [u32; 2], side: i32, bytes: &[u8]| {
            let side = side.cast_unsigned();
            kit.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: x * side,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        };
        let page = &sent.page;
        write(
            &self.heights,
            [sent.heights % ABREAST, sent.heights / ABREAST],
            Page::SIDE,
            bytemuck::cast_slice(&page.heights),
        );
        if let Some(layer) = sent.near {
            write(
                &self.near,
                [0, layer],
                TILE_SIDE,
                bytemuck::cast_slice(&page.soils),
            );
        }
    }

    /// Write what a picture draws. The cones are a storage buffer that a larger picture replaces.
    pub(crate) fn write_frame(
        &mut self,
        kit: &Kit,
        soils: &Soils,
        frame: &Frame,
        cones: &[u8],
        squares: &[Square],
    ) {
        kit.queue
            .write_buffer(&self.frame, 0, bytemuck::bytes_of(frame));
        if grow(kit, &mut self.cones, cones.len() as u64) {
            self.rebind(kit, soils);
        }
        kit.queue.write_buffer(&self.cones, 0, cones);
        let squares: &[u8] = bytemuck::cast_slice(squares);
        grow(kit, &mut self.squares, squares.len() as u64);
        kit.queue.write_buffer(&self.squares, 0, squares);
    }

    /// Write what this frame's pages are painted from, one after another.
    pub(crate) fn write_paint(&mut self, kit: &Kit, pages: &[(PaintPlace, &Paint)]) {
        if pages.is_empty() {
            // A still paints all its pages in one frame. That much is not kept for a few at a time.
            if self.sources.size() > SOURCES_KEPT {
                self.sources = sources(&kit.device);
            }
            return;
        }
        let mut sources: Vec<u8> = Vec::new();
        let mut places: Vec<u8> = Vec::new();
        let align = usize::try_from(ALIGN).unwrap_or(256);
        for (place, paint) in pages {
            for texel in &paint.texels {
                sources.extend_from_slice(bytemuck::bytes_of(&[
                    texel.soils,
                    texel.normal,
                    texel.height.to_bits(),
                ]));
            }
            sources.resize(sources.len().next_multiple_of(align), 0);
            places.extend_from_slice(bytemuck::bytes_of(place));
            places.resize(places.len().next_multiple_of(align), 0);
        }
        grow(kit, &mut self.sources, sources.len() as u64);
        grow(kit, &mut self.places, places.len() as u64);
        kit.queue.write_buffer(&self.sources, 0, &sources);
        kit.queue.write_buffer(&self.places, 0, &places);
    }

    /// Paint pages, each in its layer, with so many texels a cell.
    pub(crate) fn encode_paint(
        &self,
        kit: &Kit,
        soils: &Soils,
        pages: &[(u32, i32)],
        pass: &mut wgpu::ComputePass<'_>,
    ) {
        let mut source = 0;
        for (place, &(layer, density)) in (0_u64..).zip(pages) {
            // One texel a cell fills the third mip, and leaves the finer two for later.
            let first = (SHARP / density).ilog2();
            let side = Paint::side(density).cast_unsigned();
            let bytes = u64::from(side) * u64::from(side) * TEXEL;
            let view = pair_view(&self.painted, 2 * layer, first);
            let slice = |buffer, offset, size| {
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset,
                    size: std::num::NonZeroU64::new(size),
                })
            };
            let group = kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ground paint"),
                layout: &kit.bindings.paint,
                entries: &[
                    bound(0, slice(&self.sources, source, bytes)),
                    bound(
                        1,
                        slice(&self.places, place * ALIGN, size_of::<PaintPlace>() as u64),
                    ),
                    bound(2, wgpu::BindingResource::TextureView(&view)),
                ],
            });
            pass.set_pipeline(&kit.painters.paint);
            pass.set_bind_group(0, &group, &[]);
            pass.set_bind_group(1, &soils.group, &[]);
            pass.dispatch_workgroups(side.div_ceil(8), side.div_ceil(8), 1);
            for mip in first + 1..PAINT_MIPS {
                halve(kit, pass, &self.painted, [2 * layer, mip], PAINT_SIDE);
            }
            source += bytes.next_multiple_of(ALIGN);
        }
    }

    pub(crate) fn memory(&self, soils: &Soils, held: &mut MemoryTally) {
        held.texture("heights", &self.heights);
        held.texture("soils near by", &self.near);
        held.texture("painted pages", &self.painted);
        held.texture("soil pictures", &soils.texture);
        for buffer in [
            &self.frame,
            &self.cones,
            &self.squares,
            &self.sources,
            &self.places,
            &soils.table,
        ] {
            held.buffer("patches and paint", buffer);
        }
        if let Some(grass) = &self.grass {
            grass.memory(held);
        }
    }
}

/// What pages are painted from, as large as a page of a few texels a cell.
fn sources(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ground paint"),
        size: 1 << 16,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Replace a buffer that is too small for so many bytes. It is true when the buffer is another one.
pub(crate) fn grow(kit: &Kit, buffer: &mut wgpu::Buffer, bytes: u64) -> bool {
    if bytes <= buffer.size() {
        return false;
    }
    *buffer = kit.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ground"),
        size: bytes.next_power_of_two(),
        usage: buffer.usage(),
        mapped_at_creation: false,
    });
    true
}

fn groups(
    kit: &Kit,
    soils: &Soils,
    [heights, near, painted]: [&wgpu::Texture; 3],
    frame: &wgpu::Buffer,
    cones: &wgpu::Buffer,
    grass: Option<&mut Grass>,
) -> (wgpu::BindGroup, wgpu::BindGroup) {
    let [heights, near, painted, pictures] =
        [heights, near, painted, &soils.texture].map(whole_view);
    if let Some(grass) = grass {
        let under = Under {
            frame,
            cones,
            heights: &heights,
            soils: &soils.table,
            pictures: &pictures,
            sampler: &kit.pictured,
            near: &near,
        };
        grass.bind(kit, &under);
    }
    let shape = [
        bound(0, frame.as_entire_binding()),
        bound(1, cones.as_entire_binding()),
        bound(2, wgpu::BindingResource::TextureView(&heights)),
    ];
    let soils = soil_entries(&soils.table, &pictures, &kit.pictured);
    let ground = [
        bound(6, wgpu::BindingResource::TextureView(&near)),
        bound(7, wgpu::BindingResource::TextureView(&painted)),
        bound(8, wgpu::BindingResource::Sampler(&kit.painted)),
    ];
    let group = |label, layout, entries: &[wgpu::BindGroupEntry<'_>]| {
        kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries,
        })
    };
    (
        group("ground shape", &kit.bindings.shape, &shape),
        group(
            "ground",
            &kit.bindings.whole,
            &[&shape[..], &soils, &ground].concat(),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::naga;

    fn compiles(name: &str, source: &str) {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    }

    /// WebGPU gives a stage twelve uniform buffers, and a Mac gives more. The scene's light always
    /// leaves one of them free for what a draw brings.
    #[test]
    fn a_ground_adds_one_uniform_buffer_to_a_fragment() {
        let whole = whole();
        let uniform = whole.iter().filter(|entry| {
            let wgpu::BindingType::Buffer { ty, .. } = entry.ty else {
                return false;
            };
            entry.visibility.contains(wgpu::ShaderStages::FRAGMENT)
                && ty == wgpu::BufferBindingType::Uniform
        });
        assert_eq!(uniform.count(), 1);
    }

    #[test]
    fn every_program_compiles_with_the_scenes_own_source() {
        let sources = thrum_render::composed_sources();
        let scenes: Vec<_> = sources
            .iter()
            .filter(|(name, _)| name.starts_with("Scene"))
            .collect();
        let traced = |source: &str| source.contains("fn shadow_tangent_surface(");
        assert!(scenes.iter().any(|(_, scene)| traced(scene)));
        assert!(scenes.iter().any(|(_, scene)| !traced(scene)));
        // The longest of each kind has all that the others do.
        for wanted in [false, true] {
            let of_kind = scenes.iter().filter(|(_, scene)| traced(scene) == wanted);
            let (name, scene) = of_kind.max_by_key(|(_, scene)| scene.len()).expect("one");
            compiles(name, &picture_source(scene));
        }
        // One without clouds, which has less to call.
        let clear = scenes
            .iter()
            .find(|(_, scene)| !scene.contains("fn cloud_factor("));
        let (name, scene) = clear.expect("a scene without clouds");
        compiles(name, &picture_source(scene));
        compiles("grass", &crate::grass::grow_source());
        compiles("grass draws", &crate::grass::settle_source());
        let beside = sources
            .iter()
            .filter(|(name, _)| name.starts_with("SecondaryScene"));
        let (name, scene) = beside.max_by_key(|(_, scene)| scene.len()).expect("one");
        compiles(name, &mirrored_source(scene));
        compiles("caster", &caster_source());
        compiles("paint", &paint_source());
        compiles("mips", include_str!("mips.wgsl"));
        compiles("made", include_str!("made.wgsl"));
    }

    #[test]
    fn records_have_the_layout_the_programs_read() {
        assert_eq!(size_of::<Frame>(), 96);
        assert_eq!(size_of::<Square>(), 48);
        assert_eq!(size_of::<Soil>(), 96);
        assert_eq!(size_of::<PaintPlace>(), 16);
    }
}
