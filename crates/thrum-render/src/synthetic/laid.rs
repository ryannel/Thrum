//! Surfaces made by rule: brick, boards, cloth and the like, on any shape, with no picture to load.
//!
//! A row of the material table says which pattern lies on a shape, in what colours and at what size. The
//! forward shader works it out at each pixel from the shape's place in metres, so a pattern has no end and
//! goes on from one shape to the next. `laid.wgsl` holds the patterns. Their grain comes from pictures that
//! the device makes once, when the first such surface appears.
//!
//! [`compose`] is the one place where the light step asks what a surface is. A shader that a game brings
//! for its own surfaces belongs there too, as another case beside the patterns.
use std::sync::{Arc, Mutex, PoisonError};

use wgpu::util::DeviceExt;

use crate::{abi::MaterialRecord, runtime::DeviceSite, shaders::wgsl};

/// Noise on a square that meets its own other side: `noise`, `fbm` and `stones`, for any shader that makes
/// a picture.
pub const NOISE_WGSL: &str = wgsl!(@file "synthetic/laid/noise.wgsl");

/// What is laid on a surface. The numbers are the shader's.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Pattern {
    /// Upright stripes of two colours.
    Stripes = 1,
    /// Squares of two colours.
    Checks,
    /// Wallpaper: a figure in the second colour.
    Paper,
    /// One piece of wood, its grain along its longest side.
    Wood,
    /// Boards side by side.
    Planks,
    /// Square tiles with joints.
    Tiles,
    /// Bricks in mortar.
    Brick,
    /// Hewn stones of many sizes.
    Stone,
    /// Trowelled plaster.
    Plaster,
    /// Woven threads.
    Cloth,
    /// Iron that rusts.
    Rust,
    /// A picture of [`Pictures`], over and over.
    Picture,
    /// A picture of [`Pictures`] once, in the middle.
    Hung,
    /// One colour all over, which only the years change.
    Coat,
}

impl Pattern {
    const ALL: [(Self, &'static str); 14] = [
        (Self::Stripes, "STRIPES"),
        (Self::Checks, "CHECKS"),
        (Self::Paper, "PAPER"),
        (Self::Wood, "WOOD"),
        (Self::Planks, "PLANKS"),
        (Self::Tiles, "TILES"),
        (Self::Brick, "BRICK"),
        (Self::Stone, "STONE"),
        (Self::Plaster, "PLASTER"),
        (Self::Cloth, "CLOTH"),
        (Self::Rust, "RUST"),
        (Self::Picture, "PICTURE"),
        (Self::Hung, "HUNG"),
        (Self::Coat, "COAT"),
    ];
}

/// What a pattern lies on, which says how it finds its sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// A shape with a round side between two flat ends, or with none.
    #[default]
    Turned,
    /// A box, which a pattern lies on from each side.
    Box,
    /// A bar or a strip, whose texture coordinates hold everywhere.
    Drawn,
    /// The level ground, whose places are the world's.
    Ground,
}

/// How a shape takes a pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lie {
    /// Metres that one step of the mesh's own places is, on each axis.
    pub scale: [f32; 3],
    /// Where the pattern begins, from the shape's middle and along its axes, in metres.
    pub shift: [f32; 3],
    /// Metres that one step of the mesh's texture coordinates is, for a shape that a pattern goes round.
    /// Zero lays it on each side from outside.
    pub wrap: [f32; 2],
    /// What it is, by how its sides are found.
    pub body: Body,
    /// Its edges are a little round, and wear before the rest.
    pub edged: bool,
    /// Tells pieces of wood apart.
    pub seed: u16,
}

/// A surface made by rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    /// What is laid.
    pub pattern: Pattern,
    /// Its two colours, as light.
    pub colours: [[f32; 3]; 2],
    /// Metres: a plank's width, a tile's side, a brick's length, a picture's width.
    pub size: f32,
    /// How far it is turned on the surface, in radians.
    pub turn: f32,
    /// How high a picture is for its width, up to [`TALLEST`](Self::TALLEST).
    pub tall: f32,
    /// From new at 0 to worn out at 1.
    pub age: f32,
    /// The picture's place among [`Pictures`].
    pub layer: u8,
    /// How the shape takes it.
    pub lie: Lie,
}

const BOX: u32 = 1;
const EDGED: u32 = 2;
const OWN: u32 = 4;
const LEVEL: u32 = 8;

/// Metres that one square of each grain covers across and up, in the order of the shader's layers.
const GRAINS: [(&str, [f32; 2]); 6] = [
    ("WOOD", [2.0, 0.25]),
    ("STONE", [0.8, 0.8]),
    ("PLASTER", [1.6, 1.6]),
    ("CLOTH", [0.16, 0.16]),
    ("RUST", [1.0, 1.0]),
    ("WEAR", [2.4, 2.4]),
];
/// Pixels along a side of a grain.
const SIDE: u32 = 512;

fn encoded(colour: [f32; 3]) -> u32 {
    let byte = |channel: f32| {
        let light = channel.clamp(0.0, 1.0);
        let shown = if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a number from 0 to 255"
        )]
        let byte = (shown * 255.0).round() as u32;
        byte
    };
    byte(colour[0]) | byte(colour[1]) << 8 | byte(colour[2]) << 16
}

fn halves([a, b]: [f32; 2]) -> u32 {
    u32::from(half::f16::from_f32(a).to_bits()) | u32::from(half::f16::from_f32(b).to_bits()) << 16
}

impl Laid {
    /// The narrowest picture there is.
    pub const TALLEST: f32 = 16.0;

    /// The colour of it from far off, which light that bounces takes too.
    #[must_use]
    pub fn mean(&self) -> [f32; 3] {
        let second = match self.pattern {
            Pattern::Stripes | Pattern::Checks | Pattern::Cloth => 0.5,
            Pattern::Paper => 0.14,
            Pattern::Wood | Pattern::Planks => 0.04,
            Pattern::Tiles => 0.05,
            Pattern::Brick => 0.18,
            Pattern::Stone => 0.09,
            Pattern::Plaster => self.age * self.age * 0.5,
            Pattern::Rust => self.age,
            Pattern::Picture | Pattern::Hung | Pattern::Coat => 0.0,
        };
        std::array::from_fn(|channel| {
            let [first, other] = self.colours.map(|colour| colour[channel]);
            (first + (other - first) * second).clamp(0.0, 1.0)
        })
    }

    /// Lay it on a row of the material table, which keeps its roughness, metal and glow.
    #[must_use]
    pub fn on(&self, row: MaterialRecord) -> MaterialRecord {
        let [r, g, b] = self.mean();
        let lie = &self.lie;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a number from 0 to 255"
        )]
        let age = (self.age.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ways = u32::from(lie.edged) * EDGED
            + match lie.body {
                Body::Turned => 0,
                Body::Box => BOX,
                Body::Drawn => OWN,
                Body::Ground => LEVEL,
            };
        let [x, y, z] = lie.shift;
        MaterialRecord {
            base_rgba: [r, g, b, 1.0],
            emissive_cutoff: [
                row.emissive_cutoff[0],
                row.emissive_cutoff[1],
                row.emissive_cutoff[2],
                (self.tall / Self::TALLEST).clamp(0.0, 1.0),
            ],
            surface: [1.0, row.surface[1], row.surface[2], lie.scale[2]],
            flags: [
                row.flags[0] | MaterialRecord::LAID,
                encoded(self.colours[0]) | (self.pattern as u32) << 24,
                encoded(self.colours[1]) | age << 24,
                halves([self.size, self.turn]),
            ],
            texture_layers: [
                halves(lie.wrap),
                lie.scale[0].to_bits(),
                lie.scale[1].to_bits(),
                u32::from(self.layer) | ways << 8 | u32::from(lie.seed) << 16,
            ],
            transmission: [x, y, z, 0.0],
        }
    }
}

/// Whether a row has something laid on it, and only what the shader can work out.
pub(super) fn sound(row: &MaterialRecord) -> bool {
    let [x, y, z, through] = row.transmission;
    let [_, across, up, _] = row.texture_layers;
    row.flags[0] & MaterialRecord::LAID != 0
        && [x, y, z, f32::from_bits(across), f32::from_bits(up)]
            .iter()
            .all(|number| number.is_finite())
        && through.to_bits() == 0
}

/// Two arrays of pictures, as [`Pattern::Picture`] reads them: the square root of the colour with the
/// height, then the normal along x and z, the roughness and the occlusion.
pub type PicturePair = [wgpu::TextureView; 2];

/// Makes a scene's pictures on its device.
pub trait MakePictures: std::fmt::Debug + wgpu::WasmNotSendSync {
    /// The two arrays, whose layers are the places that [`Laid::layer`] names.
    fn make(&self, device: &DeviceSite, queue: &wgpu::Queue) -> PicturePair;
}

#[derive(Debug, Default)]
struct Shelf {
    maker: Option<Arc<dyn MakePictures>>,
    /// Goes up with each maker.
    asked: u64,
}

/// The pictures that lie on shapes, which a game gives to its running scene.
#[derive(Clone, Debug, Default)]
pub struct Pictures(Arc<Mutex<Shelf>>);

impl PartialEq for Pictures {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Pictures {
    /// Show these from the next picture on, in the place of those before.
    pub fn show(&self, maker: Arc<dyn MakePictures>) {
        let mut shelf = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        shelf.maker = Some(maker);
        shelf.asked += 1;
    }

    fn newer(&self, than: u64) -> Option<(u64, Arc<dyn MakePictures>)> {
        let shelf = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let maker = shelf.maker.as_ref().filter(|_| shelf.asked > than)?;
        Some((shelf.asked, Arc::clone(maker)))
    }
}

fn constants() -> String {
    use std::fmt::Write as _;
    let mut text = format!(
        "const LAID: u32 = {}u;\nconst LAID_BOX: u32 = {BOX}u;\nconst LAID_EDGED: u32 = {EDGED}u;\nconst LAID_OWN: u32 = {OWN}u;\nconst LAID_LEVEL: u32 = {LEVEL}u;\nconst LAID_TALLEST: f32 = {:?};\n",
        MaterialRecord::LAID,
        Laid::TALLEST
    );
    for (pattern, name) in Pattern::ALL {
        let _ = writeln!(text, "const LAID_{name}: u32 = {}u;", pattern as u32);
    }
    text + &grain_constants()
}

fn grain_constants() -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    for (layer, (name, _)) in (0_u32..).zip(GRAINS) {
        let _ = writeln!(text, "const GRAIN_{name}: u32 = {layer}u;");
    }
    text
}

/// Where a pixel of the level ground is. A view beside the picture is small, and takes what its triangle
/// says.
const GROUND: [&str; 2] = [
    "fn laid_ground(input: VertexOutput) -> vec3<f32> {
    let ndc = vec2(2.0, -2.0) * input.position.xy * view_aux.viewport_inv_viewport.zw + vec2(-1.0, 1.0);
    let at = view_aux.inverse_view_proj * vec4(ndc, input.position.z, 1.0);
    return at.xyz / at.w;
}
",
    "fn laid_ground(input: VertexOutput) -> vec3<f32> { return input.world_position; }
",
];

/// A forward shader with entries of its own beside the plain ones, which ask what is laid on a surface
/// before they light it, in the picture or in a view beside it.
pub(crate) fn compose(source: &str, beside: bool) -> String {
    let beside = usize::from(beside);
    let entries = [
        wgsl!(@file "synthetic/laid/entries.wgsl"),
        wgsl!(@file "synthetic/laid/beside.wgsl"),
    ];
    format!(
        "{source}\n{}{}{}{}",
        constants(),
        GROUND[beside],
        wgsl!(@file "synthetic/laid/laid.wgsl"),
        entries[beside],
    )
}

/// The entry that does what `plain` does, and asks what is laid on a surface where the scene has any. It is
/// for the scene's own draws: a contribution brings its materials, and starts from the plain entry.
pub(super) fn entry(plain: &'static str, laid: bool) -> &'static str {
    match plain {
        _ if !laid => plain,
        "vertex" => "laid_vertex",
        "compacted_vertex" => "laid_compacted_vertex",
        "fragment" => "laid_fragment",
        "shadowed_fragment" => "laid_shadowed_fragment",
        "secondary_fragment" => "laid_secondary_fragment",
        "secondary_shadowed_fragment" => "laid_secondary_shadowed_fragment",
        _ => plain,
    }
}

/// The grains on a device, and the pictures shown beside them.
pub(super) struct Grains {
    pictures: Pictures,
    /// What the material group binds where nothing was made.
    plain: Vec<wgpu::TextureView>,
    sampler: wgpu::Sampler,
    /// The leans and the tones.
    made: Option<[wgpu::TextureView; 2]>,
    brought: Option<PicturePair>,
    shown: u64,
}

impl Grains {
    pub(super) fn new(
        device: &wgpu::Device,
        pictures: Pictures,
        plain: Vec<wgpu::TextureView>,
    ) -> Self {
        Self {
            pictures,
            plain,
            sampler: sampler(device),
            made: None,
            brought: None,
            shown: 0,
        }
    }

    /// Make what a row of the table asks for and is not here. It is true when there is something new to
    /// bind.
    pub(super) fn follow(
        &mut self,
        device: &DeviceSite,
        queue: &wgpu::Queue,
        materials: &[MaterialRecord],
    ) -> bool {
        let mut new = false;
        if let Some((asked, maker)) = self.pictures.newer(self.shown) {
            self.brought = Some(maker.make(device, queue));
            self.shown = asked;
            new = true;
        }
        if self.made.is_none() && materials.iter().any(sound) {
            self.made = Some(make(device, queue));
            new = true;
        }
        new
    }

    /// The material group of a scene that surfaces made by rule may lie in.
    pub(super) fn group(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        table: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let brought = |side: usize| self.brought.as_ref().map(|views| &views[side]);
        let made = |side: usize| self.made.as_ref().map(|views| &views[side]);
        let views = [
            brought(0).unwrap_or(&self.plain[0]),
            made(0).unwrap_or(&self.plain[1]),
            made(1).unwrap_or(&self.plain[2]),
            brought(1).unwrap_or(&self.plain[3]),
        ];
        super::material_group(device, layout, table, views, &self.sampler)
    }
}

impl super::PreparedSynthetic {
    /// Have the pictures on the device that the surfaces of this frame are made from.
    pub(crate) fn follow_laid(&mut self, queue: &wgpu::Queue) {
        let Some(grains) = &mut self.laid else {
            return;
        };
        let device = self.capabilities.site();
        if grains.follow(device, queue, self.live_materials.rows()) {
            let layout = &self.surface.material_layout;
            self.materials = grains.group(device, layout, self.live_materials.buffer());
        }
    }
}

/// The sampler of a scene with something laid in it.
fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("laid surfaces"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        // A long wall is seen along itself.
        anisotropy_clamp: 8,
        ..Default::default()
    })
}

fn grain_source() -> String {
    let metres = GRAINS
        .map(|(_, [x, y])| format!("vec2({x:?}, {y:?})"))
        .join(", ");
    format!(
        "{}const GRAIN_SIDE: u32 = {SIDE}u;\nconst GRAIN_METRES: array<vec2<f32>, {}> = array({metres});\n{NOISE_WGSL}{}",
        grain_constants(),
        GRAINS.len(),
        wgsl!(@file "synthetic/laid/grain.wgsl"),
    )
}

fn view(texture: &wgpu::Texture, layer: u32, mip: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        base_mip_level: mip,
        mip_level_count: Some(1),
        base_array_layer: layer,
        array_layer_count: Some(1),
        ..Default::default()
    })
}

/// Make every grain with its smaller copies, and send the work.
fn make(device: &DeviceSite, queue: &wgpu::Queue) -> [wgpu::TextureView; 2] {
    let layers = u32::try_from(GRAINS.len()).expect("a few grains");
    let mips = SIDE.ilog2() + 1;
    let [leans, tones] = ["laid leans", "laid tones"].map(|label| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: layers,
            },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        })
    });
    let program = |label, source: String, entry| {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    };
    let raise = program("laid grain heights", grain_source(), "raise");
    let lean = program("laid grain leans", grain_source(), "lean");
    let halve = program(
        "laid grain halving",
        wgsl!(@file "synthetic/laid/halve.wgsl").to_owned(),
        "halve",
    );
    let raised = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("laid grain heights"),
        size: u64::from(SIDE) * u64::from(SIDE) * 16,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("laid grains"),
    });
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("laid grains"),
        timestamp_writes: None,
    });
    for layer in 0..layers {
        let which = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("laid grain"),
            contents: bytemuck::bytes_of(&[layer, 0, 0, 0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let (tone, slope) = (view(&tones, layer, 0), view(&leans, layer, 0));
        for (program, bindings) in [(&raise, &[0_u32, 3][..]), (&lean, &[0, 1, 2, 3])] {
            let resource = |binding: u32| match binding {
                0 => which.as_entire_binding(),
                1 => wgpu::BindingResource::TextureView(&tone),
                2 => wgpu::BindingResource::TextureView(&slope),
                _ => raised.as_entire_binding(),
            };
            let entries: Vec<_> = bindings
                .iter()
                .map(|&binding| wgpu::BindGroupEntry {
                    binding,
                    resource: resource(binding),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("laid grain"),
                layout: &program.get_bind_group_layout(0),
                entries: &entries,
            });
            pass.set_pipeline(program);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(SIDE / 8, SIDE / 8, 1);
        }
        pass.set_pipeline(&halve);
        for mip in 1..mips {
            let views = [
                view(&tones, layer, mip - 1),
                view(&leans, layer, mip - 1),
                view(&tones, layer, mip),
                view(&leans, layer, mip),
            ];
            let entries: Vec<_> = (0..)
                .zip(&views)
                .map(|(binding, view)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("laid grain halving"),
                layout: &halve.get_bind_group_layout(0),
                entries: &entries,
            });
            pass.set_bind_group(0, &group, &[]);
            let groups = (SIDE >> mip).div_ceil(8);
            pass.dispatch_workgroups(groups, groups, 1);
        }
    }
    drop(pass);
    queue.submit([encoder.finish()]);
    [leans, tones].map(|texture| {
        texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    })
}

#[cfg(test)]
mod tests;
