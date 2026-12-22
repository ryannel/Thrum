//! Screen-space reflections marched inside the forward light step against
//! the view's one kept copy of the last submitted frame's colour and depth.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::SyntheticView;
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
/// Default coarse step count along the reflected ray.
pub const MAX_STEPS: u32 = 48;
/// Binary search iterations used to refine a crossing.
pub const BINARY_STEPS: u32 = 5;
/// World-space depth thickness in metres that separates a wall hit from passing behind a thin post.
pub const THICKNESS_METRES: f32 = 0.45;
/// Maximum world-space march distance in metres.
pub const MAX_DISTANCE: f32 = 64.0;
/// Screen-edge fade margin in UV units.
pub const EDGE_MARGIN: f32 = 0.12;

const TILE: u32 = 8;
const FRAME_BYTES: u64 = size_of::<ScreenReflectionFrame>() as u64;
const EXPOSURE_BYTES: u64 = 16;
const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const COMPUTE: wgpu::ShaderStages = wgpu::ShaderStages::COMPUTE;
const FRAGMENT: wgpu::ShaderStages = wgpu::ShaderStages::FRAGMENT;

/// Uniform record uploaded each frame for screen-space reflection marching.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ScreenReflectionFrame {
    pub(crate) previous_view_proj: [[f32; 4]; 4],
    pub(crate) previous_inv_view_proj: [[f32; 4]; 4],
    pub(crate) previous_camera: [f32; 4],
    pub(crate) extent_phase_valid: [u32; 4],
    pub(crate) params: [f32; 4],
}

/// CPU-side result of a single screen-space reflection march.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchHit {
    /// Hit UV in `[0, 1]^2` (top-left origin, WebGPU texture convention).
    pub uv: [f32; 2],
    /// Hit pixel coordinates in `[0, extent)`.
    pub pixel: [u32; 2],
    /// Normalised parameter along the ray in `(0, 1]`.
    pub t: f32,
    /// Reverse-Z depth sampled at the hit pixel.
    pub depth: f32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn step_t(u: f32) -> f32 {
    u * (0.35 + 0.65 * u)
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
    hit_t: f32,
) -> f32 {
    let edge_x = hit_uv[0].min(1.0 - hit_uv[0]);
    let edge_y = hit_uv[1].min(1.0 - hit_uv[1]);
    let min_edge = edge_x.min(edge_y);
    let edge_fade = smoothstep(0.0, EDGE_MARGIN, min_edge);
    let roughness_fade = 1.0 - smoothstep(roughness_limit * 0.5, roughness_limit, roughness);
    let facing_fade = 1.0 - smoothstep(0.55, 0.92, r_dot_v);
    let distance_fade = 1.0 - smoothstep(0.85, 1.0, hit_t);
    edge_fade * roughness_fade * facing_fade * distance_fade
}

fn clamp_pixel(uv: Vec2, extent: [u32; 2]) -> [u32; 2] {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped UV in [0, 1) maps into valid pixel coordinates"
    )]
    let coord = |u: f32, limit: u32| -> u32 {
        (u.clamp(0.0, 1.0) * limit as f32)
            .floor()
            .min((limit - 1) as f32) as u32
    };
    [coord(uv.x, extent[0]), coord(uv.y, extent[1])]
}

/// CPU reference march over a reverse-Z depth image using the exact same
/// equations and constants as `march.wgsl`.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    clippy::cast_precision_loss,
    reason = "CPU reference matches march.wgsl parameters directly"
)]
pub fn march_depth_image(
    depth: &[f32],
    extent: [u32; 2],
    view_proj: Mat4,
    world_position: Vec3,
    normal: Vec3,
    ray: Vec3,
    max_steps: u32,
    thickness: f32,
    max_distance: f32,
) -> Option<MarchHit> {
    if extent[0] == 0 || extent[1] == 0 || depth.len() < (extent[0] * extent[1]) as usize {
        return None;
    }
    let inv_view_proj = view_proj.inverse();
    let world_from_ndc = |ndc: Vec3| -> Vec3 {
        let h = inv_view_proj * Vec4::new(ndc.x, ndc.y, ndc.z, 1.0);
        h.truncate() / h.w
    };
    let sample_depth = |uv: Vec2| -> f32 {
        let [px, py] = clamp_pixel(uv, extent);
        depth[(py * extent[0] + px) as usize]
    };

    let p0 = world_position + normal * 0.03;
    let p1 = p0 + ray * max_distance;
    let clip0 = view_proj * p0.extend(1.0);
    if clip0.w <= 1e-4 {
        return None;
    }
    let mut clip1 = view_proj * p1.extend(1.0);
    if clip1.w < 0.05 {
        let denom = clip0.w - clip1.w;
        if denom.abs() < 1e-6 {
            return None;
        }
        let tc = ((clip0.w - 0.05) / denom).clamp(0.0, 1.0);
        clip1 = clip0.lerp(clip1, tc);
    }
    let ndc0 = clip0.truncate() / clip0.w;
    let ndc1 = clip1.truncate() / clip1.w;
    let uv0 = Vec2::new(ndc0.x * 0.5 + 0.5, 0.5 - ndc0.y * 0.5);
    let uv1 = Vec2::new(ndc1.x * 0.5 + 0.5, 0.5 - ndc1.y * 0.5);
    let z0 = ndc0.z;
    let z1 = ndc1.z;

    let extent_f = Vec2::new(extent[0] as f32, extent[1] as f32);
    if ((uv1 - uv0) * extent_f).length() < 1.0 {
        return None;
    }

    let steps = max_steps.max(1);
    let inv_steps = 1.0 / steps as f32;
    let mut t_prev = 0.0_f32;
    for i in 0..steps {
        let u = (i as f32 + 0.5) * inv_steps;
        let t_curr = step_t(u);
        let uv = uv0.lerp(uv1, t_curr);
        if uv.x < 0.0 || uv.x >= 1.0 || uv.y < 0.0 || uv.y >= 1.0 {
            break;
        }
        let ray_z = z0 + (z1 - z0) * t_curr;
        let scene_z = sample_depth(uv);
        if scene_z > 0.0 && ray_z <= scene_z {
            let mut lo = t_prev;
            let mut hi = t_curr;
            for _ in 0..BINARY_STEPS {
                let mid = f32::midpoint(lo, hi);
                let mid_uv = uv0.lerp(uv1, mid);
                let mid_z = z0 + (z1 - z0) * mid;
                let mid_scene_z = sample_depth(mid_uv);
                if mid_scene_z > 0.0 && mid_z <= mid_scene_z {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let r_uv = uv0.lerp(uv1, hi);
            let r_z = z0 + (z1 - z0) * hi;
            let r_scene_z = sample_depth(r_uv);
            if r_scene_z > 0.0 {
                let r_ndc_xy = Vec2::new(r_uv.x * 2.0 - 1.0, 1.0 - r_uv.y * 2.0);
                let ray_world = world_from_ndc(Vec3::new(r_ndc_xy.x, r_ndc_xy.y, r_z));
                let hit_world = world_from_ndc(Vec3::new(r_ndc_xy.x, r_ndc_xy.y, r_scene_z));
                let sep = ray_world.distance(hit_world);
                let along = (hit_world - p0).dot(ray);
                if along > 0.0 && sep <= thickness {
                    let pixel = clamp_pixel(r_uv, extent);
                    return Some(MarchHit {
                        uv: [r_uv.x, r_uv.y],
                        pixel,
                        t: hi,
                        depth: r_scene_z,
                    });
                }
            }
        }
        t_prev = t_curr;
    }
    None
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
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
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

/// Compose screen-space reflections into the forward shader's light step,
/// inside `indirect_radiance` and `ambient_indirect`, with no occlusion loss
/// on a reflection hit and keeping one environment evaluation.
pub(super) fn compose_reflections(
    mut source: String,
    has_environment: bool,
    ambient: bool,
    probes: bool,
) -> String {
    source.push('\n');
    source.push_str(crate::shaders::wgsl!(
        "synthetic/screen_reflection/march.wgsl"
    ));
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
                 \x20   let occluded = diffuse*traced + min(ao, specular)*environment*ess;"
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
    copy: wgpu::ComputePipeline,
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
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { copy, layout }
    }
}

struct Sample {
    identity: Arc<()>,
    drawn: [u32; 2],
    phase: u32,
}

/// Per-scene state tracking whether the view's kept frame is valid.
pub(super) struct ScreenReflection {
    pub(super) pipelines: Pipelines,
    submitted: Option<Sample>,
    pending: Option<Sample>,
}

impl ScreenReflection {
    pub(super) fn new(pipelines: Pipelines) -> Self {
        Self {
            pipelines,
            submitted: None,
            pending: None,
        }
    }

    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        target: &Target,
        previous: &SyntheticView,
        drawn: [u32; 2],
        transform_valid: bool,
    ) {
        let old = self
            .submitted
            .as_ref()
            .filter(|old| transform_valid && Arc::ptr_eq(&old.identity, &target.identity));
        let phase = old.map_or(0, |sample| sample.phase.wrapping_add(1));
        let prev_vp = previous.raster_projection();
        let prev_inv_vp = prev_vp.inverse();
        let prev_cam = previous.camera_position();
        let written = old.map_or(drawn, |sample| sample.drawn);
        let frame = ScreenReflectionFrame {
            previous_view_proj: prev_vp.to_cols_array_2d(),
            previous_inv_view_proj: prev_inv_vp.to_cols_array_2d(),
            previous_camera: [prev_cam[0], prev_cam[1], prev_cam[2], 0.0],
            extent_phase_valid: [written[0], written[1], phase, u32::from(old.is_some())],
            params: [
                ROUGHNESS_LIMIT,
                MAX_STEPS as f32,
                THICKNESS_METRES,
                MAX_DISTANCE,
            ],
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

/// Graph resource IDs for the view's kept frame image (colour + depth) and exposure.
pub(super) struct Resources {
    pub(super) image: ResourceId,
    pub(super) exposure: ResourceId,
}

impl Resources {
    pub(super) fn declare(
        graph: &mut FrameGraph,
        extent: [u32; 2],
        forward: &mut Vec<Access>,
    ) -> Result<Self, RenderError> {
        let image = graph.resource(
            ResourceDescriptor::Texture {
                dimension: TextureKind::D2,
                width: extent[0],
                height: extent[1],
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
            Access::new(frame, 0..FRAME_BYTES, AccessKind::UniformRead),
            Access::new(image.clone(), 0..1, AccessKind::SampledRead),
            Access::new(exposure.clone(), 0..EXPOSURE_BYTES, AccessKind::UniformRead),
        ]);
        Ok(Self { image, exposure })
    }

    pub(super) fn append_copy(
        &self,
        graph: &mut FrameGraph,
        prepared_keys: &mut BTreeSet<PipelineKey>,
        key: PipelineKey,
        last_opaque: usize,
        last_colour: usize,
        last_depth: usize,
        (scene, depth, exposure_sample): (&ResourceId, &ResourceId, &ResourceId),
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
    pub(super) fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        extent: [u32; 2],
        scene_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        exposure_buffers: &[wgpu::Buffer; 2],
    ) -> Self {
        let size = wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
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
            scene_view,
            depth_view,
            exposure_buffers,
            &image_view,
            &exposure,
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
        scene_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        exposure_buffers: &[wgpu::Buffer; 2],
        image_view: &wgpu::TextureView,
        exposure: &wgpu::Buffer,
    ) -> [wgpu::BindGroup; 2] {
        std::array::from_fn(|side| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("screen-space reflection copy"),
                layout: &pipelines.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(scene_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(depth_view),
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
                &self.scene_view,
                &self.depth,
                &inputs.exposure_samples,
                &target.image_view,
                &target.exposure,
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
            target.extent[0].div_ceil(TILE),
            target.extent[1].div_ceil(TILE),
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

    fn test_camera() -> Mat4 {
        // Right-handed perspective camera at (0, 1.5, 4) looking along -Z toward origin,
        // WebGPU reverse-Z [0, 1] (near -> 1, far -> 0).
        let eye = Vec3::new(0.0, 1.5, 4.0);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
        let near = 0.1_f32;
        let far = 100.0_f32;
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
                    let [px, py] = clamp_pixel(Vec2::new(u, v), extent);
                    let idx = (py * extent[0] + px) as usize;
                    if ndc.z > depth[idx] {
                        depth[idx] = ndc.z;
                    }
                }
            }
        }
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

        let origin = Vec3::new(0.0, 0.0, 0.0);
        let normal = Vec3::Y;
        let ray = Vec3::new(0.0, 0.5, -1.0).normalize();
        let hit = march_depth_image(
            &depth,
            extent,
            vp,
            origin,
            normal,
            ray,
            MAX_STEPS,
            THICKNESS_METRES,
            MAX_DISTANCE,
        )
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

        // 1. Ray leaving the image to the upper right: no hit.
        let off_screen = march_depth_image(
            &depth,
            extent,
            vp,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::Y,
            Vec3::new(1.0, 0.8, 0.0).normalize(),
            MAX_STEPS,
            THICKNESS_METRES,
            MAX_DISTANCE,
        );
        assert!(off_screen.is_none(), "ray leaving image must report no hit");

        // 2. Ray starting behind the post (z = -3.0) and grazing across its screen
        //    projection well behind it (3 m behind): thickness rejects it.
        let behind_post = march_depth_image(
            &depth,
            extent,
            vp,
            Vec3::new(-1.5, 0.5, -3.0),
            Vec3::Y,
            Vec3::new(1.0, 0.2, 0.0).normalize(),
            MAX_STEPS,
            THICKNESS_METRES,
            MAX_DISTANCE,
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
        let march_src = crate::shaders::wgsl!("synthetic/screen_reflection/march.wgsl");
        let march_mod = naga::front::wgsl::parse_str(march_src)
            .unwrap_or_else(|e| panic!("march wgsl parse: {}", e.emit_to_string(march_src)));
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
            std::mem::offset_of!(ScreenReflectionFrame, previous_view_proj),
            std::mem::offset_of!(ScreenReflectionFrame, previous_inv_view_proj),
            std::mem::offset_of!(ScreenReflectionFrame, previous_camera),
            std::mem::offset_of!(ScreenReflectionFrame, extent_phase_valid),
            std::mem::offset_of!(ScreenReflectionFrame, params),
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
                            charts: crate::atmosphere::overlay::ChartBindings::Uniform,
                            wetness: None,
                            sun_path: None,
                            shadows: SunShadows::Enabled,
                            mapped_sun: MappedSunFilter::WideGather,
                            sun: SunShadowMethod::Maps,
                            traced_lamps: false,
                            soft_sun: false,
                            occlusion,
                            bounce: occlusion.is_some(),
                            probes,
                            translucent: false,
                            reflections: false,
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
