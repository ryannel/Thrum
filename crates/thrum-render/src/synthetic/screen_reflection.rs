//! Screen-space reflections marched inside the forward light step against
//! the view's one kept copy of the last submitted frame's colour and depth.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use glam::{Mat4, Vec2, Vec3};

use super::SyntheticView;
use crate::atmosphere::overlay::ChartBindings;
use crate::contribution::{QualityInvalidation, QualityKnob, QualitySettings};
use crate::error::RenderError;
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, PassBody, PassScope, PipelineKey,
    ResourceDescriptor, ResourceId, ResourceScope, TextureKind,
};
use crate::light_group as slots;
use crate::pass_key::{PassKey, PipelineRole};
use crate::runtime::DeviceSite;
use crate::shaders::Shader;

/// Pass name for the frame-keeping copy of colour, depth and storage scale.
pub(crate) const COPY_PASS: &str = "screen-space reflection frame copy";

/// Maximum roughness at which a surface marches screen-space reflections.
pub const ROUGHNESS_LIMIT: f32 = 0.50;
/// Image loads one ray may spend, on tiles and pixels together.
pub const MARCH_BUDGET: u32 = 160;
/// World-space depth thickness in metres that separates a wall hit from passing behind a thin post.
pub const THICKNESS_METRES: f32 = 0.45;
/// Maximum world-space march distance in metres.
pub const MAX_DISTANCE: f32 = 250.0;
/// Screen-edge fade margin in UV units.
pub const EDGE_MARGIN: f32 = 0.12;
/// The fractions of the image's height a surface may move by itself in one frame before
/// its reflection starts to give way to the environment, and where it is gone.
pub const MOVED_RANGE: [f32; 2] = [0.01, 0.03];

/// Least distance a ray starts above its surface, in metres, and that distance in pixels
/// at the surface, which clears the depth image's own error at a grazing angle.
const MIN_LIFT_METRES: f32 = 0.03;
const LIFT_PIXELS: f32 = 1.5;
/// Side of the tiles the copy keeps the nearest and farthest depth of.
const TILE: u32 = 8;
/// Side of the blocks of tiles that it keeps them of too, one to a workgroup.
const BLOCK: u32 = 64;
const FRAME_BYTES: u64 = size_of::<ScreenReflectionFrame>() as u64;
const EXPOSURE_BYTES: u64 = 16;
const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;
const COMPUTE: wgpu::ShaderStages = wgpu::ShaderStages::COMPUTE;
const FRAGMENT: wgpu::ShaderStages = wgpu::ShaderStages::FRAGMENT;

/// Uniform record uploaded each frame for the march and the frame copy.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ScreenReflectionFrame {
    pub(crate) kept_view_proj: [[f32; 4]; 4],
    pub(crate) kept_inv_view_proj: [[f32; 4]; 4],
    pub(crate) current_to_previous: [[f32; 4]; 4],
    pub(crate) extent_phase_valid: [u32; 4],
    pub(crate) drawn_tile_row: [u32; 4],
    pub(crate) params: [f32; 4],
    pub(crate) pixel: [f32; 4],
}

/// CPU-side result of a single screen-space reflection march.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchHit {
    /// Hit UV in `[0, 1]^2` (top-left origin, WebGPU texture convention).
    pub uv: [f32; 2],
    /// Hit pixel coordinates in `[0, extent)`.
    pub pixel: [u32; 2],
    /// Distance travelled to the hit over the march's reach, in `(0, 1]`.
    pub reach: f32,
    /// Reverse-Z depth sampled at the hit pixel.
    pub depth: f32,
    /// Share of the load budget the ray had spent.
    pub spent: f32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The world size of a pixel one metre away along the view axis.
fn pixel_metres(view_proj: Mat4, height: u32) -> f32 {
    2.0 / (view_proj.row(1).truncate().length() * height.max(1) as f32)
}

/// Fade factor matching `screen_reflection_fade` in `march.wgsl`:
/// `1.0` at the middle of the image for a smooth surface, `0.0` at any image edge
/// and `0.0` at or above `roughness_limit`.
#[must_use]
pub fn reflection_fade(
    hit_uv: [f32; 2],
    roughness: f32,
    roughness_limit: f32,
    r_dot_v: f32,
    reach: f32,
) -> f32 {
    let edge_x = hit_uv[0].min(1.0 - hit_uv[0]);
    let edge_y = hit_uv[1].min(1.0 - hit_uv[1]);
    let min_edge = edge_x.min(edge_y);
    let edge_fade = smoothstep(0.0, EDGE_MARGIN, min_edge);
    let roughness_fade = 1.0 - smoothstep(roughness_limit * 0.5, roughness_limit, roughness);
    let facing_fade = 1.0 - smoothstep(0.55, 0.92, r_dot_v);
    let distance_fade = 1.0 - smoothstep(0.7, 1.0, reach);
    edge_fade * roughness_fade * facing_fade * distance_fade
}

/// How much of a reflection is left when its surface, or what it shows, moved this
/// fraction of the image's height by itself in one frame.
#[must_use]
pub fn motion_fade(moved: f32) -> f32 {
    1.0 - smoothstep(MOVED_RANGE[0], MOVED_RANGE[1], moved)
}

/// The surface a reflected ray leaves.
#[derive(Clone, Copy, Debug)]
pub struct MarchSurface {
    /// Where it is now.
    pub position: Vec3,
    /// Where it was in the kept frame.
    pub previous: Vec3,
    /// Its shading normal.
    pub normal: Vec3,
}

/// CPU reference for the kept frame's depth and its tiles, marched with the
/// equations and constants of `march.wgsl`.
#[derive(Debug)]
pub struct DepthImage {
    depth: Vec<f32>,
    /// The nearest and farthest depth of each tile, and of each block.
    tiles: [Vec<[f32; 2]>; 2],
    extent: [u32; 2],
    view_proj: Mat4,
    inverse: Mat4,
}

impl DepthImage {
    /// Keep a reverse-Z depth image, zero where nothing was drawn. `None` when the
    /// extent is empty or disagrees with the depths.
    #[must_use]
    pub fn new(depth: Vec<f32>, extent: [u32; 2], view_proj: Mat4) -> Option<Self> {
        if extent.contains(&0) || depth.len() != extent[0] as usize * extent[1] as usize {
            return None;
        }
        let tiles = [TILE, BLOCK].map(|side| {
            let across = extent[0].div_ceil(side);
            let mut tiles = vec![[0.0_f32, 2.0]; (across * extent[1].div_ceil(side)) as usize];
            for (index, &z) in (0_u32..).zip(&depth) {
                let (x, y) = (index % extent[0], index / extent[0]);
                let tile = &mut tiles[(y / side * across + x / side) as usize];
                tile[0] = tile[0].max(z);
                if z > 0.0 {
                    tile[1] = tile[1].min(z);
                }
            }
            tiles
        });
        Some(Self {
            depth,
            tiles,
            extent,
            view_proj,
            inverse: view_proj.inverse(),
        })
    }

    fn world(&self, ndc: Vec3) -> Vec3 {
        self.inverse.project_point3(ndc)
    }

    fn view_depth(&self, z: f32) -> f32 {
        1.0 / (self.inverse.z_axis.w * z + self.inverse.w_axis.w).max(1e-9)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped into the image"
    )]
    fn pixel(&self, at: Vec2) -> [u32; 2] {
        [
            (at.x.max(0.0) as u32).min(self.extent[0] - 1),
            (at.y.max(0.0) as u32).min(self.extent[1] - 1),
        ]
    }

    /// March one reflected ray, spending at most `budget` loads.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "image coordinates are far below f32's integers"
    )]
    pub fn march(&self, surface: &MarchSurface, ray: Vec3, budget: u32) -> Option<MarchHit> {
        let extent = Vec2::new(self.extent[0] as f32, self.extent[1] as f32);
        let from = self.view_proj * surface.previous.extend(1.0);
        let still = self.view_proj * surface.position.extend(1.0);
        if from.w <= 1e-4 || still.w <= 1e-4 {
            return None;
        }
        let shift = (from.truncate().truncate() / from.w - still.truncate().truncate() / still.w)
            * Vec2::new(extent.x / extent.y, 1.0);
        if motion_fade(0.5 * shift.length()) <= 0.0 {
            return None;
        }
        let origin = surface.previous;
        let normal = surface.normal;
        let lift = MIN_LIFT_METRES
            .max(LIFT_PIXELS * pixel_metres(self.view_proj, self.extent[1]) * from.w);
        let p0 = origin + normal * lift;
        let clip0 = self.view_proj * p0.extend(1.0);
        if clip0.w <= 1e-4 {
            return None;
        }
        let mut clip1 = self.view_proj * (p0 + ray * MAX_DISTANCE).extend(1.0);
        if clip1.w < 0.05 {
            let denom = clip0.w - clip1.w;
            if denom.abs() < 1e-6 {
                return None;
            }
            clip1 = clip0.lerp(clip1, ((clip0.w - 0.05) / denom).clamp(0.0, 1.0));
        }
        let ndc0 = clip0.truncate() / clip0.w;
        let ndc1 = clip1.truncate() / clip1.w;
        let to_px = |ndc: Vec3| Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * extent;
        let px0 = to_px(ndc0);
        let axis = |d: f32| if d.abs() < 1e-4 { 1e-4 } else { d };
        let dpx = to_px(ndc1) - px0;
        let dpx = Vec2::new(axis(dpx.x), axis(dpx.y));
        let (z0, dz) = (ndc0.z, ndc1.z - ndc0.z);
        let ta = -px0 / dpx;
        let tb = (extent - px0) / dpx;
        let t_begin = ta.min(tb).max_element().max(0.0);
        let t_end = ta.max(tb).min_element().min(1.0);
        let dt = 1.0 / dpx.abs().max_element();
        if t_end - t_begin < dt {
            return None;
        }

        let ahead = Vec2::new(f32::from(dpx.x >= 0.0), f32::from(dpx.y >= 0.0));
        let place = |t: f32| px0 + dpx * t;
        // What to ask for after a step: a new block, or else a tile.
        let next = |from: f32, to: f32| {
            let block = |t| (place(t) / BLOCK as f32).floor();
            if block(from) == block(to) {
                TILE
            } else {
                BLOCK
            }
        };
        let mut t = t_begin + 0.5 * dt;
        let (mut t_before, mut z_before) = (t_begin, z0 + dz * t_begin);
        let (mut side, mut t_walked) = (TILE, 0.0);
        for used in 0..budget {
            if t >= t_end {
                break;
            }
            let from = t;
            if side > 1 {
                let size = side as f32;
                let cell = (place(t) / size).floor();
                let leave = ((cell + ahead) * size - px0) / dpx;
                let t_leave = (leave.min_element().max(t) + 0.02 * dt).min(t_end);
                let z_leave = z0 + dz * t_leave;
                let [x, y] = self.pixel(cell * size);
                let across = self.extent[0].div_ceil(side);
                let [nearest, farthest] =
                    self.tiles[usize::from(side == BLOCK)][(y / side * across + x / side) as usize];
                let in_front = z_before.min(z_leave) > nearest;
                let behind = self.view_depth(z_before.max(z_leave))
                    > self.view_depth(farthest) + THICKNESS_METRES;
                if nearest <= 0.0 || in_front || behind {
                    t = t_leave;
                    t_before = (t_leave - dt).max(t_begin);
                    z_before = z0 + dz * t_before;
                    side = next(from, t);
                } else {
                    side = if side == BLOCK { TILE } else { 1 };
                    t_walked = t_leave;
                }
                continue;
            }
            let z = z0 + dz * t;
            let pixel = self.pixel(place(t));
            let scene = self.depth[(pixel[1] * self.extent[0] + pixel[0]) as usize];
            if scene > 0.0
                && z <= scene
                && self.view_depth(z_before.max(z)) <= self.view_depth(scene) + THICKNESS_METRES
            {
                let to_ndc = |at: Vec2, z: f32| {
                    Vec3::new(at.x / extent.x * 2.0 - 1.0, 1.0 - at.y / extent.y * 2.0, z)
                };
                let centre = Vec2::new(pixel[0] as f32 + 0.5, pixel[1] as f32 + 0.5);
                let world = self.world(to_ndc(centre, scene));
                let ray_world = self.world(to_ndc(place(t), z));
                if (world - origin).dot(normal) > 0.25 * (ray_world - origin).dot(normal) {
                    let t_hit = if z_before > scene {
                        let part = ((z_before - scene) / (z_before - z).max(1e-20)).clamp(0.0, 1.0);
                        t_before + (t - t_before) * part
                    } else {
                        t
                    };
                    let uv = place(t_hit) / extent;
                    return Some(MarchHit {
                        uv: [uv.x, uv.y],
                        pixel: self.pixel(uv * extent),
                        reach: p0.distance(world) / MAX_DISTANCE,
                        depth: scene,
                        spent: (used + 1) as f32 / budget as f32,
                    });
                }
            }
            t_before = t;
            z_before = z;
            t += dt;
            if t >= t_walked {
                side = next(from, t);
            }
        }
        None
    }
}

/// Forward group-1 bind group layout entries when screen-space reflections are selected.
pub(super) fn light_layout_entries() -> [wgpu::BindGroupLayoutEntry; 3] {
    [
        wgpu::BindGroupLayoutEntry {
            binding: slots::REFLECTION_FRAME,
            visibility: FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(FRAME_BYTES),
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: slots::REFLECTION_IMAGE,
            visibility: FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Uint,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: slots::REFLECTION_EXPOSURE,
            visibility: FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(EXPOSURE_BYTES),
            },
            count: None,
        },
    ]
}

/// The march, with the kept frame's exposure read from where the light group has it.
fn march_source(charts: ChartBindings) -> String {
    format!(
        "{}{}\n@group(1) @binding({binding}) var<{space}> reflection_exposure: vec4<f32>;\n",
        crate::shaders::wgsl!("synthetic/screen_reflection/kept.wgsl"),
        crate::shaders::wgsl!("synthetic/screen_reflection/march.wgsl"),
        binding = slots::REFLECTION_EXPOSURE,
        space = charts.space(slots::REFLECTION_EXPOSURE),
    )
}

/// Compose screen-space reflections into the forward shader's light step,
/// inside `indirect_radiance` and `ambient_indirect`, with no occlusion loss
/// on a reflection hit and keeping one environment evaluation.
pub(super) fn compose_reflections(
    mut source: String,
    has_environment: bool,
    ambient: bool,
    probes: bool,
    charts: ChartBindings,
) -> String {
    source.push('\n');
    source.push_str(&march_source(charts));
    // The march starts where the surface was, which only the light step's input knows.
    let opened = "emission: vec3<f32>, submerged: bool) -> vec4<f32> {\n";
    let own_motion = format!(
        "{opened}\
         \x20   if input.history_valid != 0u {{\n\
         \x20       reflection_own_motion = input.current_clip + input.clip_delta\n\
         \x20           - view.previous_view_proj * vec4(input.world_position, 1.0);\n\
         \x20   }}\n"
    );
    let parts: Vec<&str> = source.split(opened).collect();
    assert_eq!(
        parts.len(),
        2,
        "screen-space reflection composition requires one opaque_radiance"
    );
    source = parts.join(&own_motion);
    if has_environment {
        let env_expr = if probes {
            "(environment_open_sky*environment)"
        } else {
            "environment"
        };
        let unocc_marker = format!("    return diffuse+ao*{env_expr}*ess;");
        let unocc_replacement = format!(
            "    let ssr = screen_reflection(world_position, n, v, ray, r, pixel_position);\n\
             \x20   let glossy_radiance = mix({env_expr}, ssr.rgb, ssr.a);\n\
             \x20   return diffuse + ao * glossy_radiance * ess;"
        );
        let parts: Vec<&str> = source.split(&unocc_marker).collect();
        assert_eq!(
            parts.len(),
            2,
            "screen-space reflection composition requires one indirect_radiance return"
        );
        source = parts.join(&unocc_replacement);

        if ambient {
            let amb_marker = format!(
                "    let unoccluded = diffuse+ao*{env_expr}*ess;\n\
                 \x20   if traced == 1.0 {{ return AmbientResponse(unoccluded, vec3(0.0)); }}\n\
                 \x20   let combined = ao * traced;\n\
                 \x20   let specular = clamp(pow(nov + combined, exp2(-16.0 * r - 1.0)) - 1.0 + combined, 0.0, 1.0);\n\
                 \x20   let occluded = diffuse*traced + min(ao, specular)*{env_expr}*ess;"
            );
            let amb_replacement = format!(
                "    let ssr = screen_reflection(world_position, n, v, ray, r, pixel_position);\n\
                 \x20   let env_share = (1.0 - ssr.a) * {env_expr};\n\
                 \x20   let hit_share = ssr.a * ssr.rgb;\n\
                 \x20   let unoccluded = diffuse + ao * (env_share + hit_share) * ess;\n\
                 \x20   if traced == 1.0 {{ return AmbientResponse(unoccluded, vec3(0.0)); }}\n\
                 \x20   let combined = ao * traced;\n\
                 \x20   let specular = clamp(pow(nov + combined, exp2(-16.0 * r - 1.0)) - 1.0 + combined, 0.0, 1.0);\n\
                 \x20   let occluded = diffuse * traced + min(ao, specular) * env_share * ess + ao * hit_share * ess;"
            );
            let amb_parts: Vec<&str> = source.split(&amb_marker).collect();
            assert_eq!(
                amb_parts.len(),
                2,
                "screen-space reflection composition requires one ambient_indirect block"
            );
            source = amb_parts.join(&amb_replacement);
        }
    } else {
        let plain_marker = "    return ao*(1.0-metalness)*base*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;";
        let plain_replacement = "\
    let diffuse = ao*(1.0-metalness)*base*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;\n\
    let nov = max(dot(n, v), 0.0);\n\
    let f0 = mix(vec3<f32>(0.04), base, metalness);\n\
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - nov, 5.0);\n\
    let ray = reflect(-v, n);\n\
    let ssr = screen_reflection(world_position, n, v, ray, roughness, pixel_position);\n\
    return diffuse + ao * ssr.a * ssr.rgb * fresnel;";
        let parts: Vec<&str> = source.split(plain_marker).collect();
        assert_eq!(
            parts.len(),
            2,
            "screen-space reflection composition requires one plain indirect_radiance return"
        );
        source = parts.join(plain_replacement);

        if ambient {
            let amb_plain = "    let unoccluded = indirect_radiance(base,metalness,roughness,n,v,ao,world_position,pixel_position);\n    return AmbientResponse(unoccluded, max(vec3(0.0), unoccluded * (1.0 - traced)));";
            let amb_plain_replacement = "\
    let diffuse = ao*(1.0-metalness)*base*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;\n\
    let nov = max(dot(n, v), 0.0);\n\
    let f0 = mix(vec3<f32>(0.04), base, metalness);\n\
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - nov, 5.0);\n\
    let ray = reflect(-v, n);\n\
    let ssr = screen_reflection(world_position, n, v, ray, roughness, pixel_position);\n\
    let unoccluded = diffuse + ao * ssr.a * ssr.rgb * fresnel;\n\
    return AmbientResponse(unoccluded, max(vec3(0.0), diffuse * (1.0 - traced)));";
            let amb_parts: Vec<&str> = source.split(amb_plain).collect();
            assert_eq!(
                amb_parts.len(),
                2,
                "screen-space reflection composition requires one plain ambient_indirect body"
            );
            source = amb_parts.join(amb_plain_replacement);
        }
    }
    source
}

/// Prepared compute pipeline for keeping the view's last frame colour and depth.
#[derive(Clone)]
pub(super) struct Pipelines {
    copy: crate::runtime::ComputePipeline,
    layout: crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
}

impl Pipelines {
    pub(super) fn new(device: &DeviceSite, _fail_pipeline: bool) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen-space reflection copy layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(EXPOSURE_BYTES),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: IMAGE_FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(EXPOSURE_BYTES),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(FRAME_BYTES),
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("screen-space reflection copy pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = Shader::ScreenReflectionCopy.compile(device, "screen-space reflection copy");
        let copy = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(COPY_PASS),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("copy_frame"),
            // Each pixel writes its depth before anybody reads one.
            compilation_options: wgpu::PipelineCompilationOptions {
                zero_initialize_workgroup_memory: false,
                ..Default::default()
            },
            cache: None,
        });
        Self { copy, layout }
    }
}

/// This frame's clip space to the last frame's. Formed in `f64`, because the two
/// cameras are nearly the same and stand far from the world's origin.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the product is small again once the cameras' shared part cancels"
)]
fn reproject(current: Mat4, previous: Mat4) -> [[f32; 4]; 4] {
    (previous.as_dmat4() * current.as_dmat4().inverse())
        .to_cols_array_2d()
        .map(|column| column.map(|value| value as f32))
}

struct Sample {
    identity: Arc<()>,
    drawn: [u32; 2],
    phase: u32,
}

/// Per-scene state tracking whether the view's kept frame is valid.
pub(super) struct ScreenReflection {
    pub(super) pipelines: Pipelines,
    /// How far each ray may search, which gives way when a frame is late.
    pub(super) settings: QualitySettings,
    submitted: Option<Sample>,
    pending: Option<Sample>,
}

impl ScreenReflection {
    pub(super) fn new(pipelines: Pipelines) -> Self {
        let settings = QualitySettings::new(vec![QualityKnob {
            name: "reflection loads".into(),
            effect: "Image loads one reflected ray may spend; fewer also leave out rough surfaces, and zero all of them",
            value: MARCH_BUDGET,
            range: 0..=MARCH_BUDGET,
            invalidation: QualityInvalidation::None,
            governor_steps: Some([MARCH_BUDGET, 64, 0]),
        }])
        .expect("valid reflection control");
        Self {
            pipelines,
            settings,
            submitted: None,
            pending: None,
        }
    }

    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        target: &Target,
        (view, previous): (&SyntheticView, &SyntheticView),
        drawn: [u32; 2],
        transform_valid: bool,
    ) {
        let old = self
            .submitted
            .as_ref()
            .filter(|old| transform_valid && Arc::ptr_eq(&old.identity, &target.identity));
        // Only a temporal reconstruction gathers a pattern that changes each frame.
        let phase = old.map_or(0, |sample| sample.phase.wrapping_add(1) % 64);
        let turn = if view.raster_jitter_enabled() {
            phase
        } else {
            0
        };
        let kept = previous.raster_projection();
        let written = old.map_or(drawn, |sample| sample.drawn);
        let loads = self.settings.knobs()[0].value;
        let share = loads as f32 / MARCH_BUDGET as f32;
        let frame = ScreenReflectionFrame {
            kept_view_proj: kept.to_cols_array_2d(),
            kept_inv_view_proj: kept.inverse().to_cols_array_2d(),
            current_to_previous: reproject(view.raster_projection(), previous.view_proj_matrix()),
            extent_phase_valid: [
                written[0],
                written[1],
                turn,
                u32::from(old.is_some() && loads > 0),
            ],
            drawn_tile_row: [
                drawn[0],
                drawn[1],
                target.extent[1],
                target.extent[0].div_ceil(TILE),
            ],
            params: [
                ROUGHNESS_LIMIT * share.sqrt(),
                loads as f32,
                THICKNESS_METRES,
                MAX_DISTANCE,
            ],
            pixel: [pixel_metres(kept, written[1]), 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&target.frame, 0, bytemuck::bytes_of(&frame));
        self.pending = Some(Sample {
            identity: Arc::clone(&target.identity),
            drawn,
            phase,
        });
    }

    pub(super) fn submitted(&mut self) {
        self.submitted = self.pending.take();
    }
}

/// Size of the kept image: the frame, below it its tiles, and beside those their blocks.
fn kept_extent(extent: [u32; 2]) -> [u32; 2] {
    let beside = extent[0].div_ceil(TILE) + extent[0].div_ceil(BLOCK);
    [extent[0].max(beside), extent[1] + extent[1].div_ceil(TILE)]
}

/// Graph resource IDs for the view's kept frame image (colour + depth) and exposure.
pub(super) struct Resources {
    pub(super) image: ResourceId,
    pub(super) exposure: ResourceId,
    frame: ResourceId,
}

impl Resources {
    pub(super) fn declare(
        graph: &mut FrameGraph,
        extent: [u32; 2],
        forward: &mut Vec<Access>,
    ) -> Result<Self, RenderError> {
        let [width, height] = kept_extent(extent);
        let image = graph.resource(
            ResourceDescriptor::Texture {
                dimension: TextureKind::D2,
                width,
                height,
                layers: 1,
                mips: 1,
                samples: 1,
                format: IMAGE_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            },
            ResourceScope::Imported { initialized: true },
        )?;
        let exposure = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: EXPOSURE_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::STORAGE,
            },
            ResourceScope::Imported { initialized: true },
        )?;
        let frame = graph.resource(
            ResourceDescriptor::Buffer {
                bytes: FRAME_BYTES,
                usage: wgpu::BufferUsages::UNIFORM,
            },
            ResourceScope::Imported { initialized: true },
        )?;
        forward.extend([
            Access::new(frame.clone(), 0..FRAME_BYTES, AccessKind::UniformRead),
            Access::new(image.clone(), 0..1, AccessKind::SampledRead),
            Access::new(exposure.clone(), 0..EXPOSURE_BYTES, AccessKind::UniformRead),
        ]);
        Ok(Self {
            image,
            exposure,
            frame,
        })
    }

    pub(super) fn append_copy(
        &self,
        graph: &mut FrameGraph,
        prepared_keys: &mut BTreeSet<PipelineKey>,
        key: PipelineKey,
        last_opaque: usize,
        last_colour: usize,
        last_depth: usize,
        [scene, depth, motion, exposure_sample]: [&ResourceId; 4],
    ) -> Result<usize, RenderError> {
        let copy_key = PipelineRole::ScreenReflectionCopy.key(key);
        prepared_keys.insert(copy_key);
        let pass = graph.declare(
            PassKey::ScreenReflectionCopy,
            PassBody {
                scope: PassScope::View(1),
                pipeline: Some(copy_key),
                accesses: vec![
                    Access::new(scene.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(depth.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(motion.clone(), 0..1, AccessKind::SampledRead),
                    Access::new(self.frame.clone(), 0..FRAME_BYTES, AccessKind::UniformRead),
                    Access::new(
                        exposure_sample.clone(),
                        0..EXPOSURE_BYTES,
                        AccessKind::UniformRead,
                    ),
                    Access::new(self.image.clone(), 0..1, AccessKind::StorageWrite),
                    Access::new(
                        self.exposure.clone(),
                        0..EXPOSURE_BYTES,
                        AccessKind::StorageWrite,
                    ),
                ],
                external_side_effect: false,
            },
        );
        graph.dependency(last_opaque, pass)?;
        graph.select_producer(last_colour, pass, scene)?;
        graph.select_producer(last_colour, pass, motion)?;
        graph.select_producer(last_depth, pass, depth)?;
        Ok(pass)
    }
}

/// View-owned kept copy of the last submitted frame's scene colour, depth and storage scale.
pub(super) struct Target {
    identity: Arc<()>,
    extent: [u32; 2],
    image_texture: wgpu::Texture,
    image_view: wgpu::TextureView,
    exposure: wgpu::Buffer,
    frame: wgpu::Buffer,
    copy_groups: [wgpu::BindGroup; 2],
    lights: Mutex<Option<(Option<wgpu::Tlas>, [wgpu::BindGroup; 2])>>,
}

impl Target {
    pub(super) fn tally(&self, tally: &mut crate::memory::MemoryTally) {
        tally.texture("reflection history", &self.image_texture);
    }

    pub(super) fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        extent: [u32; 2],
        sources: [&wgpu::TextureView; 3],
        exposure_buffers: &[wgpu::Buffer; 2],
    ) -> Self {
        let [width, height] = kept_extent(extent);
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let image_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kept reflection colour and depth"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: IMAGE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let image_view = image_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let exposure = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kept reflection exposure"),
            size: EXPOSURE_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screen-space reflection frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let copy_groups = Self::build_copy_groups(
            device,
            pipelines,
            sources,
            exposure_buffers,
            &image_view,
            &exposure,
            &frame,
        );
        Self {
            identity: Arc::new(()),
            extent,
            image_texture,
            image_view,
            exposure,
            frame,
            copy_groups,
            lights: Mutex::new(None),
        }
    }

    fn build_copy_groups(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        sources: [&wgpu::TextureView; 3],
        exposure_buffers: &[wgpu::Buffer; 2],
        image_view: &wgpu::TextureView,
        exposure: &wgpu::Buffer,
        frame: &wgpu::Buffer,
    ) -> [wgpu::BindGroup; 2] {
        std::array::from_fn(|side| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("screen-space reflection copy"),
                layout: &pipelines.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(sources[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(sources[1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: exposure_buffers[side].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(image_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: exposure.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(sources[2]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: frame.as_entire_binding(),
                    },
                ],
            })
        })
    }

    pub(super) fn light_group(
        &self,
        scene: &super::PreparedSynthetic,
        tlas: Option<&wgpu::Tlas>,
        side: usize,
    ) -> Result<wgpu::BindGroup, RenderError> {
        let mut cached = self
            .lights
            .lock()
            .map_err(|_| RenderError::GraphPassMismatch)?;
        if cached.as_ref().is_none_or(|(old, _)| old.as_ref() != tlas) {
            *cached = Some((
                tlas.cloned(),
                scene.create_ambient_light_groups(tlas, None, None, None, Some(self)),
            ));
        }
        Ok(cached
            .as_ref()
            .expect("screen-space reflection light groups")
            .1[side]
            .clone())
    }

    /// Borrow the kept frame's colour-and-depth view (one copy a view, lent to any caller).
    #[expect(
        dead_code,
        reason = "lending seam reserved for future reflection consumers"
    )]
    pub(crate) fn kept_image(&self) -> &wgpu::TextureView {
        &self.image_view
    }

    pub(super) fn forward_light_bindings(&self) -> [wgpu::BindGroupEntry<'_>; 3] {
        [
            wgpu::BindGroupEntry {
                binding: slots::REFLECTION_FRAME,
                resource: self.frame.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::REFLECTION_IMAGE,
                resource: wgpu::BindingResource::TextureView(&self.image_view),
            },
            wgpu::BindGroupEntry {
                binding: slots::REFLECTION_EXPOSURE,
                resource: self.exposure.as_entire_binding(),
            },
        ]
    }
}

impl super::PreparedSynthetic {
    /// Screen-space reflections selected by this prepared scene: what was asked
    /// and what it resolved to.
    #[must_use]
    pub fn reflections_selection(&self) -> crate::capabilities::ReflectionsSelection {
        self.reflections
    }
}

impl super::OffscreenTarget {
    /// Share the view's one kept reflection frame across in-flight frame slots.
    pub(super) fn share_screen_reflection_history(
        &mut self,
        inputs: &super::SyntheticTargetInputs,
        first: &Self,
    ) {
        if let Some(((target, first), pipelines)) = self
            .screen_reflection
            .as_mut()
            .zip(first.screen_reflection.as_ref())
            .zip(inputs.screen_reflection.as_ref())
        {
            target.identity = Arc::clone(&first.identity);
            target.image_texture = first.image_texture.clone();
            target.image_view = first.image_view.clone();
            target.exposure = first.exposure.clone();
            target.copy_groups = Target::build_copy_groups(
                &self.device,
                pipelines,
                [&self.scene_view, &self.depth, &self.motion_view],
                &inputs.exposure_samples,
                &target.image_view,
                &target.exposure,
                &target.frame,
            );
            if let Ok(mut lights) = target.lights.lock() {
                *lights = None;
            }
        }
    }
}

impl super::SceneContext<'_> {
    pub(super) fn screen_reflection_copy(
        &mut self,
        compiled: &CompiledPass,
    ) -> Result<(), RenderError> {
        let Some(reflections) = self.prepared.screen_reflection.as_ref() else {
            return Err(RenderError::GraphPassMismatch);
        };
        let Some(target) = self.target.screen_reflection.as_ref() else {
            return Err(RenderError::GraphPassMismatch);
        };
        let mut pass = compiled
            .begin_compute(self.encoder, self.generation, self.timings.as_deref_mut())?
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_pipeline(&reflections.pipelines.copy);
        pass.set_bind_group(0, &target.copy_groups[self.exposure_side], &[]);
        pass.dispatch_workgroups(
            self.target.drawn[0].div_ceil(BLOCK),
            self.target.drawn[1].div_ceil(BLOCK),
            1,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::overlay::Lighting;
    use crate::capabilities::{
        AmbientOcclusionMethod, ReflectionsMethod, ReflectionsRequest, ReflectionsSelection,
        SunShadowMethod,
    };
    use crate::shaders::{AtmosphereVariant, CloudVariant, SceneVariant};
    use crate::synthetic::scene_source::{MappedSunFilter, SunShadows, main_source};
    use glam::Vec4;

    fn test_camera() -> Mat4 {
        camera(Vec3::new(0.0, 1.5, 4.0), Vec3::new(0.0, 1.0, 0.0), 100.0)
    }

    /// Right-handed perspective, WebGPU reverse-Z [0, 1] (near -> 1, far -> 0), 16:9.
    fn camera(eye: Vec3, target: Vec3, far: f32) -> Mat4 {
        let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
        let near = 0.1_f32;
        let f = 1.0 / (60.0_f32.to_radians() * 0.5).tan();
        let aspect = 16.0 / 9.0;
        let proj = Mat4::from_cols(
            Vec4::new(f / aspect, 0.0, 0.0, 0.0),
            Vec4::new(0.0, f, 0.0, 0.0),
            Vec4::new(0.0, 0.0, near / (far - near), -1.0),
            Vec4::new(0.0, 0.0, (near * far) / (far - near), 0.0),
        );
        proj * view
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the coordinates are checked to lie inside the image"
    )]
    fn rasterize_box(
        depth: &mut [f32],
        extent: [u32; 2],
        vp: Mat4,
        min: Vec3,
        max: Vec3,
        samples: u32,
    ) {
        let s = samples as f32;
        for ix in 0..=samples {
            for iy in 0..=samples {
                let fx = ix as f32 / s;
                let fy = iy as f32 / s;
                let p = Vec3::new(
                    min.x + (max.x - min.x) * fx,
                    min.y + (max.y - min.y) * fy,
                    max.z,
                );
                let clip = vp * p.extend(1.0);
                if clip.w <= 0.0 {
                    continue;
                }
                let ndc = clip.truncate() / clip.w;
                let u = ndc.x * 0.5 + 0.5;
                let v = 0.5 - ndc.y * 0.5;
                if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                    let px = (u * extent[0] as f32) as u32;
                    let py = (v * extent[1] as f32) as u32;
                    let idx = (py * extent[0] + px) as usize;
                    if ndc.z > depth[idx] {
                        depth[idx] = ndc.z;
                    }
                }
            }
        }
    }

    fn still(position: Vec3, normal: Vec3) -> MarchSurface {
        MarchSurface {
            position,
            previous: position,
            normal,
        }
    }

    const SPHERE: Vec3 = Vec3::new(-2.3, 1.0, 2.2);
    const SPHERE_RADIUS: f32 = 0.55;

    /// Nearest of a floor, a west wall, a 0.3 m post and a sphere: distance, surface, normal.
    fn courtyard(from: Vec3, along: Vec3, sphere: Vec3) -> Option<(f32, u8, Vec3)> {
        let mut nearest: Option<(f32, u8, Vec3)> = None;
        let mut meet = |t: f32, surface: u8, normal: Vec3| {
            if t > 1e-3 && nearest.is_none_or(|(old, ..)| t < old) {
                nearest = Some((t, surface, normal));
            }
        };
        meet(-from.y / along.y, 1, Vec3::Y);
        meet((-4.0 - from.x) / along.x, 2, Vec3::X);
        let (low, high) = (Vec3::new(-1.5, 0.0, 0.8), Vec3::new(-1.2, 2.4, 1.1));
        let (a, b) = ((low - from) / along, (high - from) / along);
        let (enter, leave) = (a.min(b), a.max(b));
        if enter.max_element() < leave.min_element() {
            meet(enter.max_element(), 4, Vec3::Z);
        }
        let to = from - sphere;
        let half = to.dot(along);
        let inside = half * half - (to.length_squared() - SPHERE_RADIUS * SPHERE_RADIUS);
        if inside > 0.0 {
            let t = -half - inside.sqrt();
            meet(t, 3, (from + along * t - sphere) / SPHERE_RADIUS);
        }
        nearest
    }

    struct Courtyard {
        eye: Vec3,
        view_proj: Mat4,
        inverse: Mat4,
        extent: [u32; 2],
    }

    impl Courtyard {
        fn new(extent: [u32; 2]) -> Self {
            let eye = Vec3::new(-0.6, 1.25, 4.4);
            let view_proj = camera(eye, Vec3::new(-2.2, 0.9, 2.3), 4000.0);
            Self {
                eye,
                view_proj,
                inverse: view_proj.inverse(),
                extent,
            }
        }

        fn along(&self, x: u32, y: u32) -> Vec3 {
            let ndc = Vec3::new(
                (x as f32 + 0.5) / self.extent[0] as f32 * 2.0 - 1.0,
                1.0 - (y as f32 + 0.5) / self.extent[1] as f32 * 2.0,
                1.0,
            );
            (self.inverse.project_point3(ndc) - self.eye).normalize()
        }

        fn depth(&self) -> DepthImage {
            let mut depth = Vec::new();
            for y in 0..self.extent[1] {
                for x in 0..self.extent[0] {
                    let along = self.along(x, y);
                    depth.push(courtyard(self.eye, along, SPHERE).map_or(0.0, |(t, ..)| {
                        self.view_proj.project_point3(self.eye + along * t).z
                    }));
                }
            }
            DepthImage::new(depth, self.extent, self.view_proj).unwrap()
        }

        /// Every pixel of a sphere standing at `sphere`: its point, normal and reflected ray.
        fn mirror(&self, sphere: Vec3) -> Vec<(Vec3, Vec3, Vec3, f32)> {
            let mut out = Vec::new();
            for y in 0..self.extent[1] {
                for x in 0..self.extent[0] {
                    let along = self.along(x, y);
                    if let Some((t, 3, normal)) = courtyard(self.eye, along, sphere) {
                        let ray = along - 2.0 * along.dot(normal) * normal;
                        out.push((self.eye + along * t, normal, ray, -ray.dot(along)));
                    }
                }
            }
            out
        }
    }

    /// An empty plane has nothing to reflect but the sky, however far away it is and
    /// however little of the image it covers there.
    #[test]
    fn screen_reflection_march_open_ground_never_meets_itself() {
        for extent in [[640_u32, 360_u32], [1280, 720]] {
            for height in [0.4_f32, 1.7] {
                let eye = Vec3::new(0.0, height, 0.0);
                let vp = camera(eye, Vec3::new(0.0, height - 0.12, -1.0), 4000.0);
                let inverse = vp.inverse();
                let point = |x: u32, y: u32| {
                    let ndc = Vec3::new(
                        (x as f32 + 0.5) / extent[0] as f32 * 2.0 - 1.0,
                        1.0 - (y as f32 + 0.5) / extent[1] as f32 * 2.0,
                        1.0,
                    );
                    let along = (inverse.project_point3(ndc) - eye).normalize();
                    (along.y < -1e-5).then(|| eye - along * (height / along.y))
                };
                let mut depth = Vec::new();
                for y in 0..extent[1] {
                    for x in 0..extent[0] {
                        depth.push(point(x, y).map_or(0.0, |at| vp.project_point3(at).z.max(0.0)));
                    }
                }
                let image = DepthImage::new(depth, extent, vp).unwrap();
                let mut farthest = 0.0_f32;
                for y in 0..extent[1] {
                    for x in [extent[0] / 7, extent[0] / 2, extent[0] * 4 / 5] {
                        // Off the pixel's centre too, as a surface seen again a frame later is.
                        let Some(at) = point(x, y) else { continue };
                        for at in [at, at * 1.0004, at * 0.9996] {
                            let at = Vec3::new(at.x, 0.0, at.z);
                            let away = at.distance(eye);
                            if away > 2000.0 {
                                continue;
                            }
                            farthest = farthest.max(away);
                            let along = (at - eye).normalize();
                            let ray = Vec3::new(along.x, -along.y, along.z);
                            let hit = image.march(&still(at, Vec3::Y), ray, MARCH_BUDGET);
                            assert!(
                                hit.is_none(),
                                "{extent:?} eye {height} m, ground at {away} m: {hit:?}"
                            );
                        }
                    }
                }
                assert!(farthest > 80.0, "the plane reached only {farthest} m");
            }
        }
    }

    /// A mirror sphere shows what the image holds: where the reflected ray's first surface
    /// is in the image and in sight, the march finds it, and at the right place.
    #[test]
    fn screen_reflection_march_finds_what_a_mirror_sphere_should_show() {
        let scene = Courtyard::new([960, 540]);
        let image = scene.depth();
        let extent = Vec2::new(scene.extent[0] as f32, scene.extent[1] as f32);
        let (mut shown, mut missed, mut wrong, mut faded) = (0_u32, 0_u32, 0_u32, 0_u32);
        for (at, normal, ray, back) in scene.mirror(SPHERE) {
            let from = at + normal * 0.03;
            let Some((t, ..)) = courtyard(from, ray, SPHERE) else {
                continue;
            };
            let target = from + ray * t;
            let clip = scene.view_proj * target.extend(1.0);
            if clip.w <= 0.1 || back > 0.55 {
                continue;
            }
            let uv = Vec2::new(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
            if uv.min_element() < 0.02 || uv.max_element() > 0.98 {
                continue;
            }
            let sight = (target - scene.eye).normalize();
            let seen = courtyard(scene.eye, sight, SPHERE)
                .is_some_and(|(t, ..)| (t - target.distance(scene.eye)).abs() < 0.01);
            if !seen {
                continue;
            }
            shown += 1;
            match image.march(&still(at, normal), ray, MARCH_BUDGET) {
                None => missed += 1,
                Some(hit) => {
                    if (Vec2::from(hit.uv) - uv).length() * extent.y > 4.0 {
                        wrong += 1;
                    }
                    if hit.spent > 0.75 {
                        faded += 1;
                    }
                }
            }
        }
        eprintln!("shown {shown}, missed {missed}, wrong {wrong}, near the budget {faded}");
        assert!(
            shown > 4000,
            "the sphere showed only {shown} pixels of the scene"
        );
        assert!(missed * 100 < shown, "{missed} of {shown} pixels missed");
        assert!(
            wrong * 50 < shown,
            "{wrong} of {shown} pixels in the wrong place"
        );
        assert!(faded * 50 < shown, "{faded} of {shown} pixels ran short");
    }

    /// A moving mirror starts its rays where it was, so it never meets its own last
    /// image, and past the stated distance it shows the environment alone.
    #[test]
    fn screen_reflection_march_moving_sphere_never_shows_its_last_frame() {
        let scene = Courtyard::new([480, 270]);
        let image = scene.depth();
        for speed in [5.0_f32, 20.0] {
            for toward in [Vec3::X, Vec3::Z, Vec3::new(-0.6, 0.0, -0.8)] {
                let step = toward * speed / 60.0;
                let mut own = 0;
                for (at, normal, ray, _) in scene.mirror(SPHERE + step) {
                    let surface = MarchSurface {
                        position: at,
                        previous: at - step,
                        normal,
                    };
                    let Some(hit) = image.march(&surface, ray, MARCH_BUDGET) else {
                        continue;
                    };
                    let there =
                        courtyard(scene.eye, scene.along(hit.pixel[0], hit.pixel[1]), SPHERE);
                    own += u32::from(there.is_some_and(|(_, surface, _)| surface == 3));
                }
                assert_eq!(
                    own, 0,
                    "{speed} m/s along {toward}: pixels showing the last frame"
                );
            }
        }
        assert_eq!(motion_fade(MOVED_RANGE[0]), 1.0);
        assert_eq!(motion_fade(MOVED_RANGE[1]), 0.0);
        assert!(motion_fade(0.02) > 0.4 && motion_fade(0.02) < 0.6);
    }

    #[test]
    fn screen_reflection_selection_resolves_on_every_recipe() {
        let off = ReflectionsSelection::resolve(ReflectionsRequest::Off);
        assert_eq!(off.requested, ReflectionsRequest::Off);
        assert_eq!(off.method, None);
        assert!(!off.screen());

        let screen = ReflectionsSelection::resolve(ReflectionsRequest::Screen);
        assert_eq!(screen.requested, ReflectionsRequest::Screen);
        assert_eq!(screen.method, Some(ReflectionsMethod::Screen));
        assert!(screen.screen());
    }

    #[test]
    fn screen_reflection_march_hits_wall_at_wall_pixel() {
        let extent = [160, 90];
        let vp = test_camera();
        let mut depth = vec![0.0_f32; (extent[0] * extent[1]) as usize];
        // A vertical wall at z = -2.0 spanning x in [-4, 4], y in [0, 4].
        rasterize_box(
            &mut depth,
            extent,
            vp,
            Vec3::new(-4.0, 0.0, -2.0),
            Vec3::new(4.0, 4.0, -2.0),
            240,
        );

        let image = DepthImage::new(depth, extent, vp).unwrap();
        let origin = Vec3::new(0.0, 0.0, 0.0);
        let normal = Vec3::Y;
        let ray = Vec3::new(0.0, 0.5, -1.0).normalize();
        let hit = image
            .march(&still(origin, normal), ray, MARCH_BUDGET)
            .expect("ray toward wall must hit");

        // Compute the analytical intersection with plane z = -2.0.
        let p0 = origin + normal * 0.03;
        let t_wall = (-2.0 - p0.z) / ray.z;
        let wall_pt = p0 + ray * t_wall;
        let clip = vp * wall_pt.extend(1.0);
        let ndc = clip.truncate() / clip.w;
        let expected_u = ndc.x * 0.5 + 0.5;
        let expected_v = 0.5 - ndc.y * 0.5;
        let expected_px = expected_u * extent[0] as f32;
        let expected_py = expected_v * extent[1] as f32;
        assert!(
            (hit.pixel[0] as f32 - expected_px).abs() <= 2.0
                && (hit.pixel[1] as f32 - expected_py).abs() <= 2.0,
            "expected hit near ({expected_px:.1}, {expected_py:.1}), got {:?}",
            hit.pixel
        );
    }

    #[test]
    fn screen_reflection_march_misses_off_screen_and_behind_thin_post() {
        let extent = [160, 90];
        let vp = test_camera();
        let mut depth = vec![0.0_f32; (extent[0] * extent[1]) as usize];
        // A thin post at z = 0.0, x in [-0.25, 0.25], y in [0, 3].
        rasterize_box(
            &mut depth,
            extent,
            vp,
            Vec3::new(-0.25, 0.0, 0.0),
            Vec3::new(0.25, 3.0, 0.0),
            120,
        );

        let image = DepthImage::new(depth, extent, vp).unwrap();
        // 1. Ray leaving the image to the upper right: no hit.
        let off_screen = image.march(
            &still(Vec3::new(2.0, 0.0, 0.0), Vec3::Y),
            Vec3::new(1.0, 0.8, 0.0).normalize(),
            MARCH_BUDGET,
        );
        assert!(off_screen.is_none(), "ray leaving image must report no hit");

        // 2. Ray starting behind the post (z = -3.0) and grazing across its screen
        //    projection well behind it (3 m behind): thickness rejects it.
        let behind_post = image.march(
            &still(Vec3::new(-1.5, 0.5, -3.0), Vec3::Y),
            Vec3::new(1.0, 0.2, 0.0).normalize(),
            MARCH_BUDGET,
        );
        assert!(
            behind_post.is_none(),
            "ray passing 3 m behind thin post must report no hit, got {behind_post:?}"
        );
    }

    #[test]
    fn screen_reflection_fade_bounds() {
        // Middle of image, mirror smooth, ray not pointing back at camera, mid-distance.
        assert_eq!(
            reflection_fade([0.5, 0.5], 0.0, ROUGHNESS_LIMIT, -0.2, 0.3),
            1.0
        );
        // Image edges: zero.
        for edge in [[0.0, 0.5], [1.0, 0.5], [0.5, 0.0], [0.5, 1.0]] {
            assert_eq!(
                reflection_fade(edge, 0.0, ROUGHNESS_LIMIT, -0.2, 0.3),
                0.0,
                "fade at edge {edge:?} must be zero"
            );
        }
        // At and above roughness limit: zero.
        assert_eq!(
            reflection_fade([0.5, 0.5], ROUGHNESS_LIMIT, ROUGHNESS_LIMIT, -0.2, 0.3),
            0.0
        );
        assert_eq!(
            reflection_fade([0.5, 0.5], 0.9, ROUGHNESS_LIMIT, -0.2, 0.3),
            0.0
        );
    }

    #[test]
    fn screen_reflection_wgsl_layout_and_variants_validate() {
        use wgpu::naga;

        // 1. Validate copy shader.
        let copy_src = Shader::ScreenReflectionCopy.source();
        let copy_mod = naga::front::wgsl::parse_str(&copy_src)
            .unwrap_or_else(|e| panic!("copy wgsl parse: {}", e.emit_to_string(&copy_src)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&copy_mod)
        .expect("copy wgsl validate");

        // 2. Validate ScreenReflectionFrame struct size & field offsets in WGSL.
        let march_src = [
            "struct Eye { camera_xyz_time: vec4<f32> }\nvar<private> view: Eye;\n",
            crate::shaders::wgsl!("synthetic/forward/quad.wgsl"),
            &march_source(ChartBindings::Uniform),
        ]
        .concat();
        let march_mod = naga::front::wgsl::parse_str(&march_src)
            .unwrap_or_else(|e| panic!("march wgsl parse: {}", e.emit_to_string(&march_src)));
        let (_, frame_ty) = march_mod
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some("ScreenReflectionFrame"))
            .expect("ScreenReflectionFrame struct");
        let naga::TypeInner::Struct { members, span } = &frame_ty.inner else {
            panic!("ScreenReflectionFrame is not a struct");
        };
        assert_eq!(*span as usize, size_of::<ScreenReflectionFrame>());
        let expected_offsets = [
            std::mem::offset_of!(ScreenReflectionFrame, kept_view_proj),
            std::mem::offset_of!(ScreenReflectionFrame, kept_inv_view_proj),
            std::mem::offset_of!(ScreenReflectionFrame, current_to_previous),
            std::mem::offset_of!(ScreenReflectionFrame, extent_phase_valid),
            std::mem::offset_of!(ScreenReflectionFrame, drawn_tile_row),
            std::mem::offset_of!(ScreenReflectionFrame, params),
            std::mem::offset_of!(ScreenReflectionFrame, pixel),
        ];
        assert_eq!(members.len(), expected_offsets.len());
        for (member, offset) in members.iter().zip(expected_offsets) {
            assert_eq!(
                member.offset as usize, offset,
                "offset of {:?}",
                member.name
            );
        }

        // 3. Validate composed forward shaders across atmosphere, lighting, occlusion and probes.
        for atmosphere in [AtmosphereVariant::Absent, AtmosphereVariant::Clear] {
            for (lighting_label, lighting) in
                [("clear", Lighting::Clear), ("overlay", Lighting::Overlay)]
            {
                if !atmosphere.present() && lighting != Lighting::Clear {
                    continue;
                }
                for occlusion in [
                    None,
                    Some(AmbientOcclusionMethod::ScreenSpace),
                    Some(AmbientOcclusionMethod::Traced),
                ] {
                    for probes in [false, true] {
                        if probes && !atmosphere.present() {
                            continue;
                        }
                        let off_variant = SceneVariant {
                            lighting,
                            atmosphere,
                            cloud: CloudVariant::Absent,
                            charts: ChartBindings::Uniform,
                            wetness: None,
                            sun_path: None,
                            shadows: SunShadows::Enabled,
                            mapped_sun: MappedSunFilter::WideGather,
                            sun: SunShadowMethod::Maps,
                            lamps: None,
                            soft_sun: false,
                            occlusion,
                            bounce: occlusion.is_some(),
                            probes,
                            translucent: false,
                            reflections: false,
                            laid: false,
                        };
                        let off_src = main_source(off_variant);
                        assert!(
                            !off_src.contains("fn screen_reflection("),
                            "off variant must not compose screen_reflection"
                        );
                        let on_src = main_source(SceneVariant {
                            reflections: true,
                            ..off_variant
                        });
                        assert!(on_src.contains("fn screen_reflection("));
                        let module = naga::front::wgsl::parse_str(&on_src).unwrap_or_else(|e| {
                            panic!(
                                "parse failed (atm={}, lighting={lighting_label}, occ={occlusion:?}, probes={probes}): {}",
                                atmosphere.present(),
                                e.emit_to_string(&on_src)
                            )
                        });
                        naga::valid::Validator::new(
                            naga::valid::ValidationFlags::all(),
                            naga::valid::Capabilities::all(),
                        )
                        .validate(&module)
                        .unwrap_or_else(|e| {
                            panic!(
                                "validate failed (atm={}, lighting={lighting_label}, occ={occlusion:?}, probes={probes}): {e:?}",
                                atmosphere.present()
                            )
                        });
                    }
                }
            }
        }
    }
}
