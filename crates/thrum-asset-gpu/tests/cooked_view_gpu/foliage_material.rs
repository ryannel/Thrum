//! VEGETATION WP12: authored material hooks apply to solid and cutout foliage batches alongside
//! rigid meshes in main and reflected views, while preserving patterned cutout holes, depth,
//! resumed wind motion and Sun caster silhouettes.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, Drawn, FoliageBatch,
    FoliageDetailBand, FoliageInstance, MaterialHook, MaterialOutcome, MaterialReload,
    MeshPlacement, await_drawn, draw_endpoint,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_core::{
    WorldEpoch,
    sim::{SnapshotId, WorldAdvance, WorldPublication},
};
use thrum_render::{
    capabilities::DeviceCapabilities,
    contribution::{
        AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionFrame, ContributionPasses,
        EffectAccess, EffectCadence, EffectGraph, SceneContribution, SceneContributions,
        SceneSurface, SecondaryView, SecondaryViewRequest, SecondaryViewSlot, ViewAir,
    },
    extract::{ExtractReport, RenderExtractor, SourceTick},
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
    runtime::{FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};
use thrum_test_support::{Scratch, wait};

const SIDE: u32 = 64;
const LIMIT: Duration = Duration::from_secs(12);
/// Rest between the frames submitted while a hook compiles, so they leave the compiler the machine.
const COMPILE_FRAME: Duration = Duration::from_millis(8);
const INVALID_MOTION: f32 = 65_504.0;
/// Two points strictly inside triangle (0, 1, 2) of the white quad (x in [-0.5, 0.5], y in [0.2, 1.2]),
/// clear of the edges and clear of the world-height split at y = 0.7.
const LOWER_POINT: [f32; 3] = [0.25, 0.45, 0.0];
const UPPER_POINT: [f32; 3] = [0.35, 0.85, 0.0];

/// Three changes in one hook, chosen by the stand a fragment belongs to (see [`Stand`]): a dark
/// base with roughness 0.937, a lower roughness alone, and a split at a world height. One compile
/// replaces every pipeline the three comparisons need.
const STANDS_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    if at.world.x < 40.0 {
        out.base_colour = vec4(0.15, 0.25, 0.10, 1.0);
        out.roughness = 0.937;
    } else if at.world.x < 88.0 {
        out.roughness = 0.08;
    } else if at.world.y < 0.7 {
        out.base_colour = vec4(0.15, 0.15, 0.15, 1.0);
    }
    return out;
}";

const TINT_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.base_colour = vec4(0.25, 0.85, 0.30, 1.0);
    out.roughness = 0.90;
    return out;
}";

fn light_oblique() -> FrameLighting {
    let toward = [0.40_f64, 0.55, 0.733];
    let len = toward.iter().map(|v| v * v).sum::<f64>().sqrt();
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: toward.map(|v| v / len),
        sun_lux: 30_000.0,
        sun_colour: [1.0; 3],
        ambient_lux: [2_000.0; 3],
        background_radiance: [0.0, 0.0, 1_000.0],
    })
}

/// Near the camera-aligned specular half-vector so a roughness drop visibly brightens the quad.
fn light_specular() -> FrameLighting {
    let toward = [0.0_f64, 0.22, 0.975];
    let len = toward.iter().map(|v| v * v).sum::<f64>().sqrt();
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: toward.map(|v| v / len),
        sun_lux: 40_000.0,
        sun_colour: [1.0; 3],
        ambient_lux: [1_500.0; 3],
        background_radiance: [0.0, 0.0, 1_000.0],
    })
}

fn light_shadow() -> FrameLighting {
    let toward = [0.35_f64, 0.55, 0.76];
    let len = toward.iter().map(|v| v * v).sum::<f64>().sqrt();
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: toward.map(|v| v / len),
        sun_lux: 35_000.0,
        sun_colour: [1.0; 3],
        ambient_lux: [1_500.0; 3],
        background_radiance: [0.0, 0.0, 1_000.0],
    })
}

fn hook(name: &str, source: &str) -> MaterialHook {
    MaterialHook {
        name: name.into(),
        source: source.into(),
    }
}

/// The committed tick, and how often the world restarted from its first tick.
#[derive(Default)]
struct Clock {
    tick: AtomicU64,
    restarts: AtomicU64,
}

impl Clock {
    fn set(&self, tick: u64) {
        self.tick.store(tick, Ordering::Relaxed);
    }

    /// A new world from tick 1, whose history no earlier frame shares.
    fn restart(&self) {
        self.restarts.fetch_add(1, Ordering::Relaxed);
        self.set(1);
    }
}

struct TickingWorld(Arc<Clock>);

impl TickingWorld {
    fn page(&self) -> SourceTick {
        SourceTick {
            epoch: 1 + u128::from(self.0.restarts.load(Ordering::Relaxed)),
            tick: self.0.tick.load(Ordering::Relaxed),
            timeline: 1,
        }
    }
}

impl FrameWorld for TickingWorld {
    type Page = SourceTick;
    fn source(&self) -> SourceTick {
        self.page()
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, _: Duration) -> Result<WorldAdvance, FrameError> {
        Ok(WorldAdvance {
            tick: self.page().tick,
            overload: None,
            completed_ticks: 0,
            queued_ticks: 0,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication: false,
            tick_cpu: Duration::ZERO,
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        let page = self.page();
        Ok(WorldPublication {
            id: SnapshotId {
                epoch: WorldEpoch(page.epoch),
                tick: page.tick,
            },
            timeline: page.timeline,
            page,
        })
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn is_interpolating(&self) -> bool {
        false
    }
    fn tick_due_time(&self) -> Option<Duration> {
        None
    }
}

struct DynamicSource {
    view: Arc<Mutex<SyntheticView>>,
    lighting: Arc<Mutex<FrameLighting>>,
}

impl SceneSource<SourceTick> for DynamicSource {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: *self.view.lock().expect("view"),
            lighting: *self.lighting.lock().expect("lighting"),
        })
    }
}

/// The mirror camera an arm asks for, and the pixels it drew.
type Mirror = (
    Arc<Mutex<SecondaryViewRequest>>,
    Arc<Mutex<Option<wgpu::Buffer>>>,
);

/// Captures the main view and, where the scene has one, the secondary mirror view
/// (`[r, g, b, a, depth, 0, 0, 0]`) in one pass.
struct DualProbe {
    size: u32,
    mirror: Option<Mirror>,
    main_out: Arc<Mutex<Option<wgpu::Buffer>>>,
    /// One probe per captured view, main first.
    prepared: Vec<(thrum_render::runtime::ComputePipeline, wgpu::BindGroup)>,
    slot: Option<SecondaryView>,
}

impl DualProbe {
    fn bytes(&self) -> u64 {
        u64::from(self.size).pow(2) * 32
    }

    fn declaration(&self) -> AfterOpaquePass {
        AfterOpaquePass {
            name: "wp12 dual view probe".into(),
            kind: AfterOpaqueKind::Compute,
            cadence: EffectCadence::EveryFrame,
            accesses: vec![EffectAccess {
                resource: 0,
                range: 0..self.bytes(),
                kind: AccessKind::StorageWrite,
                view: None,
                history: None,
            }],
            depth: true,
            write_depth: false,
            refraction: true,
            images: AfterOpaqueImages::None,
        }
    }
}

impl SceneContribution for DualProbe {
    fn secondary_view_slots(&self) -> Vec<SecondaryViewSlot> {
        self.mirror
            .iter()
            .map(|_| SecondaryViewSlot::new(1.0).expect("slot"))
            .collect()
    }

    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: self.mirror.is_some(),
            compute: false,
        }
    }

    fn effect_graph(&self) -> EffectGraph {
        EffectGraph {
            resources: vec![(
                ResourceDescriptor::Buffer {
                    bytes: self.bytes(),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                },
                ResourceScope::Persistent {
                    owner: 1,
                    epoch: 1,
                    initialized: false,
                },
            )],
            after_opaque: vec![self.declaration()],
            ..EffectGraph::default()
        }
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {
        if let (Some(slot), Some((request, _))) = (&self.slot, &self.mirror) {
            slot.request(&request.lock().expect("mirror"))
                .expect("mirror request");
        }
    }

    fn encode_after_opaque(
        &mut self,
        _: usize,
        pass: &mut wgpu::ComputePass<'_>,
        _: &ContributionFrame,
    ) {
        let groups = self.size / 8;
        for (pipeline, group) in &self.prepared {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(2, group, &[]);
            pass.dispatch_workgroups(groups, groups, 1);
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let slot = surface.secondary_views.first().cloned();
        let input = self.declaration().input_layout(device);

        let main_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wp12 main probe"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mirror_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wp12 mirror probe"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let make_pipeline = |layout: &wgpu::BindGroupLayout, depth_bind: &str, col_bind: &str| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("wp12 probe"),
                bind_group_layouts: &[Some(surface.view_layout), Some(&input), Some(layout)],
                immediate_size: 0,
            });
            let src = format!(
                r"
{depth_bind} var depth: texture_depth_2d;
{col_bind} var colour: texture_2d<f32>;
struct Pixel {{ rgba: vec4<f32>, depth: vec4<f32> }}
@group(2) @binding(0) var<storage, read_write> pixels: array<Pixel>;
@compute @workgroup_size(8, 8) fn observe(@builtin(global_invocation_id) id: vec3<u32>) {{
    let at = vec2<i32>(id.xy);
    pixels[id.y * {}u + id.x] = Pixel(textureLoad(colour, at, 0), vec4(textureLoad(depth, at, 0)));
}}",
                self.size
            );
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("wp12 probe"),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });
            device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some("wp12 probe"),
                layout: Some(&pl),
                module: &module,
                entry_point: Some("observe"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };

        let size = self.bytes();
        let mk_buf = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let main_buf = mk_buf("wp12 main pixels");
        let main_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wp12 main probe"),
            layout: &main_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: main_buf.as_entire_binding(),
            }],
        });
        let main_pipe = make_pipeline(
            &main_layout,
            "@group(1) @binding(0)",
            "@group(1) @binding(1)",
        );
        *self.main_out.lock().expect("main_out") = Some(main_buf);
        self.prepared = vec![(main_pipe, main_bg)];

        if let (Some(slot), Some((_, mirror_out))) = (&slot, &self.mirror) {
            let mirror_buf = mk_buf("wp12 mirror pixels");
            let mirror_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("wp12 mirror probe"),
                layout: &mirror_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: mirror_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(slot.depth()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(slot.colour()),
                    },
                ],
            });
            let mirror_pipe = make_pipeline(
                &mirror_layout,
                "@group(2) @binding(1)",
                "@group(2) @binding(2)",
            );
            *mirror_out.lock().expect("mirror_out") = Some(mirror_buf);
            self.prepared.push((mirror_pipe, mirror_bg));
        }
        self.slot = slot;
        Ok(())
    }
}

fn read_pixels(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer) -> Vec<[f32; 8]> {
    let bytes = thrum_test_support::readback::buffer(device, queue, buffer, ..);
    bytemuck::cast_slice(&bytes).to_vec()
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut s1, mut s2) = (1_u32, 0_u32);
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}

fn png_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&u32::try_from(data.len()).expect("len").to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Write an uncompressed 8-bit RGBA PNG without extra crate dependencies.
fn write_rgba_png(path: &Path, width: u32, height: u32, pixels: &[u8]) {
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    let stride = width as usize * 4;
    for row in pixels.chunks_exact(stride) {
        raw.push(0); // filter: None
        raw.extend_from_slice(row);
    }
    let len = u16::try_from(raw.len()).expect("small test PNG");
    let mut zlib = Vec::with_capacity(raw.len() + 11);
    zlib.extend_from_slice(&[0x78, 0x01, 0x01]);
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    png_chunk(&mut out, *b"IHDR", &ihdr);
    png_chunk(&mut out, *b"IDAT", &zlib);
    png_chunk(&mut out, *b"IEND", &[]);
    fs::write(path, out).expect("write png");
}

fn write_quad(
    dir: &Path,
    name: &str,
    positions: [[f32; 3]; 4],
    normal: [f32; 3],
    uvs: [[f32; 2]; 4],
) {
    let normals = [normal; 4];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let mut bin = Vec::new();
    let push = |bin: &mut Vec<u8>, bytes: &[u8]| {
        let offset = bin.len();
        bin.extend_from_slice(bytes);
        (offset, bytes.len())
    };
    let (p_off, p_len) = push(&mut bin, bytemuck::cast_slice(&positions));
    let (n_off, n_len) = push(&mut bin, bytemuck::cast_slice(&normals));
    let (u_off, u_len) = push(&mut bin, bytemuck::cast_slice(&uvs));
    let (i_off, i_len) = push(&mut bin, bytemuck::cast_slice(&indices));
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        for c in 0..3 {
            min[c] = min[c].min(p[c]);
            max[c] = max[c].max(p[c]);
        }
    }
    let gltf = format!(
        r#"{{
  "asset": {{ "version": "2.0" }},
  "scene": 0,
  "scenes": [{{ "nodes": [0] }}],
  "nodes": [{{ "mesh": 0 }}],
  "meshes": [{{ "primitives": [{{ "attributes": {{ "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 }}, "indices": 3 }}] }}],
  "buffers": [{{ "uri": "{name}.bin", "byteLength": {} }}],
  "bufferViews": [
    {{ "buffer": 0, "byteOffset": {p_off}, "byteLength": {p_len} }},
    {{ "buffer": 0, "byteOffset": {n_off}, "byteLength": {n_len} }},
    {{ "buffer": 0, "byteOffset": {u_off}, "byteLength": {u_len} }},
    {{ "buffer": 0, "byteOffset": {i_off}, "byteLength": {i_len} }}
  ],
  "accessors": [
    {{ "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": {min:?}, "max": {max:?} }},
    {{ "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" }},
    {{ "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" }},
    {{ "bufferView": 3, "componentType": 5125, "count": 6, "type": "SCALAR" }}
  ]
}}"#,
        bin.len()
    );
    fs::write(dir.join(format!("{name}.bin")), bin).expect("write bin");
    fs::write(dir.join(format!("{name}.gltf")), gltf).expect("write gltf");
}

fn cook_store(scratch: &Scratch) -> PathBuf {
    let source = scratch.join("source");
    let meshes = source.join("meshes");
    let textures = source.join("textures");
    fs::create_dir_all(&meshes).expect("meshes dir");
    fs::create_dir_all(&textures).expect("textures dir");

    write_quad(
        &meshes,
        "card",
        [
            [-0.5, 0.2, 0.0],
            [0.5, 0.2, 0.0],
            [0.5, 1.2, 0.0],
            [-0.5, 1.2, 0.0],
        ],
        [0.0, 0.0, 1.0],
        [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    );
    write_quad(
        &meshes,
        "ground",
        [
            [-3.0, 0.0, 3.0],
            [3.0, 0.0, 3.0],
            [3.0, 0.0, -3.0],
            [-3.0, 0.0, -3.0],
        ],
        [0.0, 1.0, 0.0],
        [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    );

    demo::write_checker_png(&textures.join("white.png"), 8, [255, 255, 255]).expect("white");
    demo::write_checker_png(&textures.join("still.linear.png"), 8, [0, 0, 0]).expect("still");

    // Wind gradient: v=0 (top row y=0) has strong trunk+tip weight, v=1 (bottom row y=15) is 0.
    let mut wind = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16_u8 {
        let r = u8::try_from((15 - u16::from(y)) * 220 / 15).expect("r");
        let g = u8::try_from((15 - u16::from(y)) * 240 / 15).expect("g");
        for _ in 0..16 {
            wind.extend_from_slice(&[r, g, 0, 255]);
        }
    }
    write_rgba_png(&textures.join("wind_grad.linear.png"), 16, 16, &wind);

    // Patterned cutout: solid white with a clean open hole in the centre (x in 5..11, y in 5..11).
    let mut pattern = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16_u32 {
        for x in 0..16_u32 {
            let hole = (5..11).contains(&x) && (5..11).contains(&y);
            let alpha = if hole { 0 } else { 255 };
            pattern.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    write_rgba_png(&textures.join("pattern.cutout.png"), 16, 16, &pattern);

    let store = AssetStore::new(scratch.join("store"));
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store.root().to_path_buf(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);
    store.root().to_path_buf()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped non-negative pixel coordinate within viewport"
)]
fn project_pixel(eye: [f32; 3], target: [f32; 3], world: [f32; 3], size: u32) -> (u32, u32) {
    let view = glam::camera::rh::view::look_at_mat4(
        glam::Vec3::from_array(eye),
        glam::Vec3::from_array(target),
        glam::Vec3::Y,
    );
    let proj = glam::camera::rh::proj::directx::perspective(0.92, 1.0, 0.1, 100.0);
    let clip = proj * view * glam::Vec4::new(world[0], world[1], world[2], 1.0);
    let ndc = clip.truncate() / clip.w;
    let x = ((ndc.x * 0.5 + 0.5) * size as f32).floor() as u32;
    let y = ((0.5 - ndc.y * 0.5) * size as f32).floor() as u32;
    assert!(x < size && y < size, "point {world:?} outside viewport");
    (x, y)
}

fn pixel_at(pixels: &[[f32; 8]], size: u32, x: u32, y: u32) -> [f32; 8] {
    pixels[(y * size + x) as usize]
}

fn channel_close(a: f32, b: f32) -> bool {
    let steps = half::f16::from_f32(a)
        .to_bits()
        .abs_diff(half::f16::from_f32(b).to_bits());
    steps <= 2 || (a - b).abs() <= 0.005 * a.abs().max(b.abs()).max(1.0)
}

fn rgb_close(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|c| channel_close(a[c], b[c]))
}

fn luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

#[derive(Clone, Copy)]
enum ArmKind {
    Rigid,
    Solid,
    CutoutBanded,
}

impl ArmKind {
    fn name(self) -> &'static str {
        match self {
            Self::Rigid => "rigid",
            Self::Solid => "solid",
            Self::CutoutBanded => "cutout-banded",
        }
    }
}

/// The main and mirror view of one quad.
type Views = [Vec<[f32; 8]>; 2];

/// One arm's views of the dark, roughness and height stands, before the hook and under it.
struct ArmFrames {
    before: [Views; 3],
    after: [Views; 3],
}

fn promote_and_wait(
    host: &mut FrameHost<TickingWorld, DynamicSource>,
    material: &MaterialReload,
    serial: u64,
) {
    let outcome = wait::until("wp12 material outcome", LIMIT, || {
        draw_endpoint(host).expect("submit");
        let outcome = material
            .take_outcomes()
            .into_iter()
            .find(|o| o.serial() == Some(serial));
        if outcome.is_none() {
            std::thread::sleep(COMPILE_FRAME);
        }
        outcome
    });
    assert!(
        matches!(outcome, MaterialOutcome::Promoted { .. }),
        "expected Promoted, got {outcome}"
    );
}

/// The group of three quads, one for each of [`ARMS`], on which [`STANDS_HOOK`] makes one change.
#[derive(Clone, Copy)]
enum Stand {
    Dark,
    Roughness,
    Height,
}

const ARMS: [ArmKind; 3] = [ArmKind::Rigid, ArmKind::Solid, ArmKind::CutoutBanded];
/// Far enough apart that a camera looking at one quad sees none of the others.
const SPACING: f32 = 16.0;

/// World X of one arm's quad in a stand; [`STANDS_HOOK`] splits the stands halfway between them.
fn quad_x(stand: Stand, arm: usize) -> f32 {
    SPACING * (arm + ARMS.len() * stand as usize) as f32
}

fn along(x: f32, [px, y, z]: [f32; 3]) -> [f32; 3] {
    [px + x, y, z]
}

fn still_view(eye: [f32; 3], target: [f32; 3], x: f32) -> SyntheticView {
    let (eye, target) = (along(x, eye), along(x, target));
    SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 0.92, 1.0, 0.1, 100.0)
        .expect("still view")
}

fn still_mirror(eye: [f32; 3], target: [f32; 3], x: f32) -> SecondaryViewRequest {
    SecondaryViewRequest::new(
        &still_view(eye, target, x),
        [SIDE; 2],
        None,
        ViewAir::Camera,
    )
    .expect("mirror request")
}

/// Each arm's frames, in the order of [`ARMS`]. The quads stand side by side in one scene on one
/// host, and the main and mirror cameras visit each from the same relative eye. Each arm has its
/// own reload, so a wait covers only that arm's pipelines.
fn run_still_arms(
    caps: &DeviceCapabilities,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    store: &Path,
    [main_eye, mirror_eye, target]: [[f32; 3]; 3],
) -> [ArmFrames; 3] {
    let material = CookedMaterial {
        base_colour: [0.85, 0.85, 0.85, 1.0],
        roughness: 0.8,
        metalness: 0.0,
    };
    let card = || MeshPlacement::new("meshes/card", "textures/white").material(material);
    let stands = [Stand::Dark, Stand::Roughness, Stand::Height];
    let plants = |arm: usize, cutout| FoliageBatch {
        wind_mask: "textures/still".into(),
        wind: [0.0, 0.0],
        cutout,
        instances: stands
            .into_iter()
            .map(|stand| FoliageInstance {
                id: 0x12_0000 + 0x10 * arm as u64 + stand as u64,
                root: [quad_x(stand, arm), 0.0, 0.0],
                scale: 1.0,
                yaw_degrees: 0.0,
            })
            .collect(),
    };
    let mut members: Vec<Box<dyn SceneContribution>> = Vec::new();
    let mut arms = Vec::new();
    for (arm, kind) in ARMS.into_iter().enumerate() {
        let placements = match kind {
            ArmKind::Rigid => stands
                .map(|stand| card().at([quad_x(stand, arm), 0.0, 0.0]))
                .into(),
            ArmKind::Solid => vec![card().foliage(plants(arm, false))],
            ArmKind::CutoutBanded => {
                vec![
                    card()
                        .foliage(plants(arm, true))
                        .foliage_detail(FoliageDetailBand {
                            crown_height_m: 1.0,
                            crown_pivot_y_m: 0.7,
                            min_proj_px: 0.0,
                            max_proj_px: f32::INFINITY,
                            hysteresis_px: 4.0,
                        }),
                ]
            }
        };
        let mut config = CookedConfig::new(store.to_path_buf(), placements);
        config.draw_path = CookedDrawPath::Direct;
        let cooked = CookedAssets::new(config).expect("cooked");
        arms.push((cooked.stats(), cooked.material()));
        members.push(Box::new(cooked));
    }

    let main_view = still_view(main_eye, target, 0.0);
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = main_view;
    scene.instances[0].deactivate();

    let shared_view = Arc::new(Mutex::new(main_view));
    let shared_mirror = Arc::new(Mutex::new(still_mirror(mirror_eye, target, 0.0)));
    let shared_light = Arc::new(Mutex::new(light_oblique()));
    let mut host = pollster::block_on(FrameHost::new(
        caps,
        queue,
        FrameConfig {
            render_extent: [SIDE; 2],
            surface: None,
        },
        TickingWorld(Arc::default()),
        DynamicSource {
            view: Arc::clone(&shared_view),
            lighting: Arc::clone(&shared_light),
        },
        scene,
        1.0,
    ))
    .expect("host");

    let main_out = Arc::new(Mutex::new(None));
    let mirror_out = Arc::new(Mutex::new(None));
    members.push(Box::new(DualProbe {
        size: SIDE,
        mirror: Some((Arc::clone(&shared_mirror), Arc::clone(&mirror_out))),
        main_out: Arc::clone(&main_out),
        prepared: Vec::new(),
        slot: None,
    }));
    host.set_scene_contribution(Box::new(SceneContributions::new(members)))
        .expect("attach");
    for (stats, _) in &arms {
        await_drawn(&mut host, stats, Drawn::Any).expect("resident card");
    }

    let sample = |host: &mut FrameHost<TickingWorld, DynamicSource>, stand: Stand, arm: usize| {
        let x = quad_x(stand, arm);
        *shared_light.lock().expect("light") = match stand {
            Stand::Dark | Stand::Height => light_oblique(),
            Stand::Roughness => light_specular(),
        };
        *shared_view.lock().expect("view") = still_view(main_eye, target, x);
        *shared_mirror.lock().expect("mirror") = still_mirror(mirror_eye, target, x);
        draw_endpoint(host).expect("draw");
        [&main_out, &mirror_out].map(|out| {
            let buffer = out.lock().expect("output").clone().expect("pixels");
            read_pixels(device, queue, &buffer)
        })
    };

    // The placement material on every stand, then the same frames under the hook.
    let defaults = [0, 1, 2].map(|arm| stands.map(|stand| sample(&mut host, stand, arm)));
    for (_, reload) in &arms {
        let serial = reload.request(hook("wp12/stands.wgsl", STANDS_HOOK));
        promote_and_wait(&mut host, reload, serial);
    }
    let hooked = [0, 1, 2].map(|arm| stands.map(|stand| sample(&mut host, stand, arm)));
    let mut hooked = hooked.into_iter();
    defaults.map(|before| ArmFrames {
        before,
        after: hooked.next().expect("three arms"),
    })
}

fn check_still_agreement(
    arm: ArmKind,
    (view_name, view, eye): (&str, usize, [f32; 3]),
    target: [f32; 3],
    rigid: &ArmFrames,
    frames: &ArmFrames,
) -> usize {
    let [rigid_def1, rigid_def2, _] = rigid.before.each_ref().map(|views| &views[view]);
    let [rigid_dark1, rigid_rough2, rigid_height1] =
        rigid.after.each_ref().map(|views| &views[view]);
    let [def1, def2, default_height] = frames.before.each_ref().map(|views| &views[view]);
    let [dark1, rough2, height1] = frames.after.each_ref().map(|views| &views[view]);
    let mut occupied = 0usize;
    let mut peak_r_def2 = 0.0_f32;
    let mut peak_r_rough2 = 0.0_f32;
    let mut peak_a_def2 = 0.0_f32;
    let mut peak_a_rough2 = 0.0_f32;
    for y in 2..(SIDE - 2) {
        for x in 2..(SIDE - 2) {
            let idx = (y * SIDE + x) as usize;
            let interior = [
                idx,
                idx - 1,
                idx + 1,
                idx - SIDE as usize,
                idx + SIDE as usize,
            ]
            .into_iter()
            .all(|i| rigid_def1[i][4] > 0.0 && def1[i][4] > 0.0);
            if !interior {
                continue;
            }
            occupied += 1;
            let r_dark = [
                rigid_dark1[idx][0],
                rigid_dark1[idx][1],
                rigid_dark1[idx][2],
            ];
            let a_def = [def1[idx][0], def1[idx][1], def1[idx][2]];
            let a_dark = [dark1[idx][0], dark1[idx][1], dark1[idx][2]];
            assert!(
                luminance(a_dark) < luminance(a_def) * 0.5,
                "{} {view_name} ({x},{y}): dark hook did not darken ({a_def:?} -> {a_dark:?})",
                arm.name()
            );
            assert!(
                rgb_close(a_dark, r_dark),
                "{} {view_name} ({x},{y}): dark hook mismatch vs rigid ({a_dark:?} vs {r_dark:?})",
                arm.name()
            );

            let r_def2 = [rigid_def2[idx][0], rigid_def2[idx][1], rigid_def2[idx][2]];
            let r_rough2 = [
                rigid_rough2[idx][0],
                rigid_rough2[idx][1],
                rigid_rough2[idx][2],
            ];
            let a_def2 = [def2[idx][0], def2[idx][1], def2[idx][2]];
            let a_rough2 = [rough2[idx][0], rough2[idx][1], rough2[idx][2]];
            peak_r_def2 = peak_r_def2.max(luminance(r_def2));
            peak_r_rough2 = peak_r_rough2.max(luminance(r_rough2));
            peak_a_def2 = peak_a_def2.max(luminance(a_def2));
            peak_a_rough2 = peak_a_rough2.max(luminance(a_rough2));
            assert!(
                rgb_close(a_rough2, r_rough2),
                "{} {view_name} ({x},{y}): roughness control mismatch vs rigid ({a_rough2:?} vs {r_rough2:?})",
                arm.name()
            );
        }
    }
    assert!(
        peak_r_rough2 > peak_r_def2 * 1.25,
        "rigid {view_name}: roughness highlight did not brighten ({peak_r_def2} -> {peak_r_rough2})"
    );
    assert!(
        peak_a_rough2 > peak_a_def2 * 1.25,
        "{} {view_name}: roughness highlight did not brighten ({peak_a_def2} -> {peak_a_rough2})",
        arm.name()
    );
    assert!(
        occupied >= 100,
        "{} {view_name}: expected >= 100 interior pixels, got {occupied}",
        arm.name()
    );

    // Height hook: two covered points inside the SAME triangle (0, 1, 2).
    let (lx, ly) = project_pixel(eye, target, LOWER_POINT, SIDE);
    let (ux, uy) = project_pixel(eye, target, UPPER_POINT, SIDE);
    let p_low_def = pixel_at(default_height, SIDE, lx, ly);
    let p_low_h = pixel_at(height1, SIDE, lx, ly);
    let p_up_def = pixel_at(default_height, SIDE, ux, uy);
    let p_up_h = pixel_at(height1, SIDE, ux, uy);
    let r_low_h = pixel_at(rigid_height1, SIDE, lx, ly);
    let r_up_h = pixel_at(rigid_height1, SIDE, ux, uy);
    assert!(
        p_low_def[4] > 0.0 && p_up_def[4] > 0.0,
        "{} {view_name}: height points not covered",
        arm.name()
    );
    assert!(
        luminance([p_low_h[0], p_low_h[1], p_low_h[2]])
            < luminance([p_low_def[0], p_low_def[1], p_low_def[2]]) * 0.4,
        "{} {view_name}: lower point did not darken ({p_low_def:?} -> {p_low_h:?})",
        arm.name()
    );
    assert!(
        rgb_close(
            [p_up_h[0], p_up_h[1], p_up_h[2]],
            [p_up_def[0], p_up_def[1], p_up_def[2]]
        ),
        "{} {view_name}: upper point changed under height hook ({p_up_def:?} -> {p_up_h:?})",
        arm.name()
    );
    assert!(
        rgb_close(
            [p_low_h[0], p_low_h[1], p_low_h[2]],
            [r_low_h[0], r_low_h[1], r_low_h[2]]
        ),
        "{} {view_name}: lower height point mismatch vs rigid ({p_low_h:?} vs {r_low_h:?})",
        arm.name()
    );
    assert!(
        rgb_close(
            [p_up_h[0], p_up_h[1], p_up_h[2]],
            [r_up_h[0], r_up_h[1], r_up_h[2]]
        ),
        "{} {view_name}: upper height point mismatch vs rigid ({p_up_h:?} vs {r_up_h:?})",
        arm.name()
    );
    occupied
}

/// Submit one presented frame and return its reconstruction motion input, or `None` while the
/// host has no frame slot free.
fn submit_motion_frame(host: &mut FrameHost<TickingWorld, DynamicSource>) -> Option<wgpu::Texture> {
    let advanced = host.advance(Duration::from_secs(3)).expect("advance");
    if !advanced.can_acquire_serial() {
        return None;
    }
    let frame = advanced.encode_scene().expect("encode");
    if !frame.can_acquire_surface() {
        return None;
    }
    let texture = frame
        .reconstruction_motion_witness()
        .expect("real motion input")
        .clone();
    assert!(frame.submit(None).expect("submit").submitted);
    Some(texture)
}

fn motion_pixels(
    host: &mut FrameHost<TickingWorld, DynamicSource>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Vec<[f32; 2]> {
    let texture = wait::until("wp12 motion frame", Duration::from_secs(4), || {
        submit_motion_frame(host)
    });
    read_motion(device, queue, &texture)
}

fn read_motion(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Vec<[f32; 2]> {
    let buffer = thrum_test_support::readback::texture(
        device,
        queue,
        texture,
        thrum_test_support::readback::Mip::level(0),
        ..,
    );
    let row = texture.width() as usize * 4;
    buffer
        .chunks_exact(row)
        .take(SIDE as usize)
        .flat_map(|line| {
            line[..SIDE as usize * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    [
                        half::f16::from_le_bytes([p[0], p[1]]).to_f32(),
                        half::f16::from_le_bytes([p[2], p[3]]).to_f32(),
                    ]
                })
        })
        .collect()
}

fn invalid(motion: &[[f32; 2]]) -> usize {
    motion
        .iter()
        .filter(|m| (m[0] - INVALID_MOTION).abs() <= 1.0 || (m[1] - INVALID_MOTION).abs() <= 1.0)
        .count()
}

/// Promote the tint hook and return the motion input of the frame that promoted it. Only that
/// frame is read back; the frames before it only keep submitting while the hook compiles.
fn promoting_frame(
    host: &mut FrameHost<TickingWorld, DynamicSource>,
    reload: &MaterialReload,
) -> wgpu::Texture {
    let serial = reload.request(hook("wp12/tint.wgsl", TINT_HOOK));
    wait::until("wp12 windy promote", LIMIT, || {
        let texture = submit_motion_frame(host)?;
        let outcome = reload
            .take_outcomes()
            .into_iter()
            .find(|outcome| outcome.serial() == Some(serial));
        let Some(outcome) = outcome else {
            std::thread::sleep(COMPILE_FRAME);
            return None;
        };
        assert!(
            matches!(outcome, MaterialOutcome::Promoted { .. }),
            "expected Promoted, got {outcome}"
        );
        Some(texture)
    })
}

#[expect(
    clippy::print_stderr,
    reason = "WP12 proof record reads the measured Metal summary line"
)]
pub(super) fn a_hooked_windy_cutout_keeps_its_holes_and_restarts_motion(
    caps: &DeviceCapabilities,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) {
    let scratch = Scratch::new("wp12-windy-cutout");
    let store = cook_store(&scratch);
    let view = SyntheticView::perspective(
        [0.0, 1.4, 2.8],
        [-0.3, 0.5, -0.4],
        [0.0, 1.0, 0.0],
        0.92,
        1.0,
        0.1,
        100.0,
    )
    .expect("windy view")
    .with_sun_shadow_profile(1, 128.0)
    .expect("shadow profile");

    let material = CookedMaterial {
        base_colour: [0.85, 0.85, 0.85, 1.0],
        roughness: 0.85,
        metalness: 0.0,
    };
    let rigid = vec![
        MeshPlacement::new("meshes/ground", "textures/white").material(material),
        MeshPlacement::new("meshes/card", "textures/white")
            .at([-1.25, 0.0, 0.0])
            .material(material),
    ];
    let plant = vec![
        MeshPlacement::new("meshes/card", "textures/pattern")
            .material(material)
            .foliage(FoliageBatch {
                wind_mask: "textures/wind_grad".into(),
                wind: [9.5, 2.5],
                cutout: true,
                instances: vec![FoliageInstance {
                    id: 0x12_0010,
                    root: [0.0; 3],
                    scale: 1.0,
                    yaw_degrees: 0.0,
                }],
            }),
    ];
    // The rigid meshes and the plant reload apart, so a wait covers one shadowed variant.
    let mut members: Vec<Box<dyn SceneContribution>> = Vec::new();
    let [rigid, plant] = [rigid, plant].map(|placements| {
        let mut config = CookedConfig::new(store.clone(), placements);
        config.draw_path = CookedDrawPath::Direct;
        let cooked = CookedAssets::new(config).expect("cooked");
        let handles = (cooked.stats(), cooked.material());
        members.push(Box::new(cooked));
        handles
    });

    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = view;
    scene.sun_shadows = true;
    scene.instances[0].deactivate();

    let clock = Arc::new(Clock::default());
    clock.set(1);
    let mut host = pollster::block_on(FrameHost::new(
        caps,
        queue,
        FrameConfig {
            render_extent: [SIDE; 2],
            surface: Some(thrum_render::present::SurfaceProfile {
                format: wgpu::TextureFormat::Bgra8Unorm,
                extent: [SIDE; 2],
            }),
        },
        TickingWorld(Arc::clone(&clock)),
        DynamicSource {
            view: Arc::new(Mutex::new(view)),
            lighting: Arc::new(Mutex::new(light_shadow())),
        },
        scene,
        1.0,
    ))
    .expect("host");

    let main_out = Arc::new(Mutex::new(None));
    members.push(Box::new(DualProbe {
        size: SIDE,
        mirror: None,
        main_out: Arc::clone(&main_out),
        prepared: Vec::new(),
        slot: None,
    }));
    host.set_scene_contribution(Box::new(SceneContributions::new(members)))
        .expect("attach");
    for (stats, _) in [&rigid, &plant] {
        await_drawn(&mut host, stats, Drawn::Any).expect("resident windy");
    }

    // The world plays the same ticks twice: with the placement material, then restarted with
    // the hook promoted at tick 21.
    let mut run = |with_hook: bool| {
        for t in 2..=20_u64 {
            clock.set(t);
            draw_endpoint(&mut host).expect("warm");
        }
        let mut promo_invalid = [0; 2];
        clock.set(21);
        if with_hook {
            promo_invalid = [&rigid, &plant].map(|(_, reload)| {
                let promoting = promoting_frame(&mut host, reload);
                invalid(&read_motion(device, queue, &promoting))
            });
        } else {
            drop(motion_pixels(&mut host, device, queue));
        }
        clock.set(22);
        let motion_resumed = motion_pixels(&mut host, device, queue);
        let main_buf = main_out.lock().expect("main").clone().expect("main buf");
        let pixels = read_pixels(device, queue, &main_buf);
        (pixels, motion_resumed, promo_invalid)
    };

    let (unhooked_px, unhooked_motion, _) = run(false);
    clock.restart();
    let (hooked_px, hooked_motion, promo_invalid) = run(true);

    let mut depth_matches = 0usize;
    let mut colour_changed = 0usize;
    for (u, h) in unhooked_px.iter().zip(&hooked_px) {
        let depth_diff = u[4].to_bits().abs_diff(h[4].to_bits());
        assert!(
            depth_diff <= 2,
            "patterned cutout depth/coverage diverged after hook: {} vs {}",
            u[4],
            h[4]
        );
        if u[4] > 0.0 {
            depth_matches += 1;
            if !rgb_close([u[0], u[1], u[2]], [h[0], h[1], h[2]]) {
                colour_changed += 1;
            }
        }
    }
    assert!(
        colour_changed > 200,
        "hooked windy scene changed only {colour_changed} covered pixels"
    );

    let resumed_invalid = invalid(&hooked_motion);
    let unhooked_invalid = invalid(&unhooked_motion);
    for (meshes, invalid) in ["rigid", "plant"].into_iter().zip(promo_invalid) {
        assert!(
            invalid > resumed_invalid,
            "{meshes} promotion must restart history ({invalid} vs resumed {resumed_invalid})"
        );
    }
    assert_eq!(
        resumed_invalid, unhooked_invalid,
        "resumed motion after promotion must match unhooked validity"
    );
    eprintln!(
        "wp12 foliage_material: windy depth_matches={depth_matches} colour_changed={colour_changed} promo_invalid={promo_invalid:?}"
    );
}

#[expect(
    clippy::print_stderr,
    reason = "WP12 proof record reads the measured Metal summary line"
)]
pub(super) fn solid_and_cutout_plants_apply_hooks_in_main_and_mirror(
    caps: &DeviceCapabilities,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) {
    let scratch = Scratch::new("wp12-foliage-material");
    let store = cook_store(&scratch);

    let main_eye = [0.0, 0.7, 2.2];
    let mirror_eye = [0.0, 0.68, 2.2];
    let target = [0.0, 0.7, 0.0];
    let [rigid, solid, cutout] =
        run_still_arms(caps, device, queue, &store, [main_eye, mirror_eye, target]);

    let agree = |kind: ArmKind, frames: &ArmFrames| {
        [("main", 0, main_eye), ("mirror", 1, mirror_eye)]
            .map(|view| check_still_agreement(kind, view, target, &rigid, frames))
    };
    let [s_main, s_mir] = agree(ArmKind::Solid, &solid);
    let [c_main, c_mir] = agree(ArmKind::CutoutBanded, &cutout);

    eprintln!(
        "wp12 foliage_material: solid main={s_main} mirror={s_mir}; cutout main={c_main} mirror={c_mir}"
    );
}
