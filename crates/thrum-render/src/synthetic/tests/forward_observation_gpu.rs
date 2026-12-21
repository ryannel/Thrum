//! Metal GPU proof for WP20.3: winning depth and identity, WP3 sample_mask
//! coverage, SceneSurface forward bindings, cutout/depth-loss preservation,
//! loaded scene/motion/reactive survival, occlusion culling + MetalFX/TAAU
//! coordinator submission, unselected ordinary day draw on armed Apple Tile,
//! legacy refusal, and zero extra attachment/pipeline/copy when disabled.

use super::*;
use crate::capabilities::{DeviceCapabilities, DeviceProfile, Recipe};
use crate::contribution::{
    ContributionFrame, ContributionPasses, ForwardIdentityDemand, ForwardIdentityGrant,
    ForwardIdentityPrimitiveKey, ForwardObservationRefusal, SceneContribution, SceneSurface,
};
use crate::runtime::FrameError;
use glam::Vec3;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const EXTENT: u32 = 64;
const ROW_BYTES: u32 = 256; // 64 * 4 = 256, aligned to COPY_BYTES_PER_ROW_ALIGNMENT
const PLANE_BYTES: u64 = (ROW_BYTES as u64) * (EXTENT as u64);

const CONTRIBUTOR_WGSL: &str = r"
struct ViewUniformHead {
    col0: vec4<f32>,
};

@group(0) @binding(0) var<uniform> scene_view: ViewUniformHead;

struct CodeUniform {
    base_code: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(2) @binding(0) var<uniform> code_u: CodeUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
    @location(1) @interpolate(flat) local_id: u32,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    // Reference group 0 binding 0 so Metal validates SceneSurface's view bind group
    // bound by bind_forward_groups across the Opaque -> ForwardIdentity split.
    let view_touch = select(0.0, 0.0, scene_view.col0.x == 0.0);

    // Quad 0 (front, ndc.z = 0.8): x in [-0.5, -0.05], y in [-0.5, 0.5], local_id = 0
    // Quad 1 (behind, ndc.z = 0.05): x in [0.05, 0.5], y in [-0.5, 0.5], local_id = 1
    let quad = vid / 6u;
    let corner = vid % 6u;
    var uv = vec2<f32>(0.0, 0.0);
    if corner == 1u || corner == 3u || corner == 4u { uv.x = 1.0; }
    if corner == 2u || corner == 4u || corner == 5u { uv.y = 1.0; }

    var x = mix(-0.5, -0.05, uv.x);
    var z = 0.8;
    if quad == 1u {
        x = mix(0.05, 0.5, uv.x);
        z = 0.05;
    }
    let y = mix(-0.5, 0.5, uv.y);

    var out: VsOut;
    out.pos = vec4<f32>(x + view_touch, y, z, 1.0);
    out.ndc = vec2<f32>(x, y);
    out.local_id = quad;
    return out;
}

struct FsIdentityOut {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
    @location(3) code: u32,
    @builtin(sample_mask) coverage: u32,
};

fn is_cutout(ndc: vec2<f32>, local_id: u32) -> bool {
    return local_id == 0u
        && ndc.x > -0.35 && ndc.x < -0.20
        && ndc.y > -0.15 && ndc.y < 0.15;
}

@fragment
fn fs_identity(in: VsOut) -> FsIdentityOut {
    if is_cutout(in.ndc, in.local_id) {
        discard;
    }
    var out: FsIdentityOut;
    out.colour = vec4<f32>(0.25, 0.75, 0.5, 1.0);
    out.motion = vec2<f32>(0.0, 0.0);
    out.reactive = 1.0;
    out.code = code_u.base_code + in.local_id;
    out.coverage = 0xffffffffu;
    return out;
}

struct FsLegacyOut {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
    @builtin(sample_mask) coverage: u32,
};

@fragment
fn fs_legacy(in: VsOut) -> FsLegacyOut {
    if is_cutout(in.ndc, in.local_id) {
        discard;
    }
    var out: FsLegacyOut;
    out.colour = vec4<f32>(0.8, 0.2, 0.1, 1.0);
    out.motion = vec2<f32>(0.0, 0.0);
    out.reactive = 1.0;
    out.coverage = 0xffffffffu;
    return out;
}
";

struct GeneratedContributor {
    supports_identity: bool,
    base_code: Arc<Mutex<Option<u32>>>,
    code_buffer: Option<wgpu::Buffer>,
    code_group: Option<wgpu::BindGroup>,
    ordinary_pipeline: Option<wgpu::RenderPipeline>,
    identity_pipeline: Option<wgpu::RenderPipeline>,
    ordinary_draws: Arc<AtomicU32>,
    identity_draws: Arc<AtomicU32>,
}

impl GeneratedContributor {
    fn new(supports_identity: bool) -> Self {
        Self {
            supports_identity,
            base_code: Arc::new(Mutex::new(None)),
            code_buffer: None,
            code_group: None,
            ordinary_pipeline: None,
            identity_pipeline: None,
            ordinary_draws: Arc::new(AtomicU32::new(0)),
            identity_draws: Arc::new(AtomicU32::new(0)),
        }
    }
}

impl SceneContribution for GeneratedContributor {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn supports_forward_identity(&self) -> bool {
        self.supports_identity
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forward observation test contributor"),
            source: wgpu::ShaderSource::Wgsl(CONTRIBUTOR_WGSL.into()),
        });
        let code_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("forward observation code layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            }],
        });
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("forward observation code uniform"),
            contents: bytemuck::bytes_of(&[0u32; 4]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("forward observation code group"),
            layout: &code_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        // Preserve SceneSurface's view (group 0) and light (group 1) layouts so
        // bind_forward / bind_forward_groups are validated by Metal on draw.
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forward observation contributor layout"),
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(surface.light_layout),
                Some(&code_bgl),
            ],
            immediate_size: 0,
        });
        let depth_stencil = Some(wgpu::DepthStencilState {
            format: surface.depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });
        let ordinary_targets: [Option<wgpu::ColorTargetState>; 3] =
            surface.color_formats.map(|format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            });
        let ordinary_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forward observation ordinary contributor"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth_stencil.clone(),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_legacy"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &ordinary_targets,
            }),
            multiview_mask: None,
            cache: None,
        });

        let identity_pipeline = if self.supports_identity
            && let Some(id_surface) = surface.forward_identity
        {
            let targets: [Option<wgpu::ColorTargetState>; 4] =
                id_surface.color_formats.map(|format| {
                    Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })
                });
            Some(
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("forward observation identity contributor"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil,
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_identity"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &targets,
                    }),
                    multiview_mask: None,
                    cache: None,
                }),
            )
        } else {
            None
        };

        self.code_buffer = Some(buffer);
        self.code_group = Some(group);
        self.ordinary_pipeline = Some(ordinary_pipeline);
        self.identity_pipeline = identity_pipeline;
        Ok(())
    }

    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, _frame: &ContributionFrame) {
        let base = self.base_code.lock().unwrap().unwrap_or(0);
        if let Some(buffer) = &self.code_buffer {
            let _ = (encoder, buffer, base);
        }
    }

    fn collect_forward_identity_demands(
        &self,
        _frame: &ContributionFrame,
        demands: &mut Vec<ForwardIdentityDemand>,
    ) {
        if self.supports_identity {
            demands.push(ForwardIdentityDemand::new(vec![
                ForwardIdentityPrimitiveKey {
                    producer: 1,
                    primitive: 0,
                },
                ForwardIdentityPrimitiveKey {
                    producer: 1,
                    primitive: 1,
                },
            ]));
        }
    }

    fn apply_forward_identity_grants(
        &mut self,
        grants: &mut &[ForwardIdentityGrant],
    ) -> Result<(), ForwardObservationRefusal> {
        if !self.supports_identity {
            return Ok(());
        }
        let grant = ForwardIdentityGrant::take_for_demand(grants, 2)?;
        *self.base_code.lock().unwrap() = Some(grant.base_code);
        Ok(())
    }

    fn clear_forward_identity_grants(&mut self) {
        *self.base_code.lock().unwrap() = None;
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.ordinary_draws.fetch_add(1, Ordering::Relaxed);
        if let (Some(pipeline), Some(group)) = (&self.ordinary_pipeline, &self.code_group) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(2, group, &[]);
            pass.draw(0..12, 0..1);
        }
    }

    fn draw_with_identity(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.identity_draws.fetch_add(1, Ordering::Relaxed);
        if let (Some(pipeline), Some(group)) = (&self.identity_pipeline, &self.code_group) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(2, group, &[]);
            pass.draw(0..12, 0..1);
        }
    }
}

fn cube(slot: u32, center: Vec3, half: Vec3) -> InstanceRecord {
    let mut record = InstanceRecord::identity(slot, 0);
    for axis in 0..3 {
        record.current[axis][axis] = half[axis];
        record.normal[axis][axis] = half[axis].recip();
    }
    record.current[3][..3].copy_from_slice(&center.to_array());
    record.previous = record.current;
    record
}

fn test_scene(temporal_inputs: bool, occlusion: bool, metalfx: bool) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(1).unwrap();
    let mut view = SyntheticView::perspective(
        [0.0, 0.0, -3.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        0.8,
        1.0,
        0.5,
        20.0,
    )
    .unwrap()
    .with_temporal_inputs(temporal_inputs);
    if metalfx {
        view = view.with_metalfx();
    }
    scene.view = view;
    if occlusion {
        scene.camera_culling = CullMode::Occlusion;
    }
    // Built-in cube centered at origin, front face at z = -0.1 (distance 2.9, reverse-Z ~ 0.172)
    scene.instances = vec![cube(0, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.8, 0.8, 0.1))];
    scene
}

fn read_f32_pixel(bytes: &[u8], row_bytes: u32, x: u32, y: u32) -> f32 {
    let offset = (y * row_bytes + x * 4) as usize;
    f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn read_u32_pixel(bytes: &[u8], row_bytes: u32, x: u32, y: u32) -> u32 {
    let offset = (y * row_bytes + x * 4) as usize;
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn pixel_slice(bytes: &[u8], row_bytes: u32, bpp: u32, x: u32, y: u32) -> &[u8] {
    let offset = (y * row_bytes + x * bpp) as usize;
    &bytes[offset..offset + bpp as usize]
}

fn destination_buffer(device: &wgpu::Device, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: PLANE_BYTES,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "exercises disabled, admitted identity, unselected day, survival, occlusion+MetalFX and legacy refusal on both Metal recipes in one device test"
)]
fn forward_observation_gpu_both_recipes_depth_identity_survival_refusal_and_disabled() {
    pollster::block_on(async {
        let Some(crate::test_device::Opened {
            gpu, device, queue, ..
        }) = crate::test_device::open(
            "forward_observation_gpu_both_recipes_depth_identity_survival_refusal_and_disabled",
            Some(wgpu::Backend::Metal),
            DeviceProfile::Portable,
            &support::NO_FEATURES,
        )
        else {
            return;
        };

        let lighting = FrameLighting::Diagnostic(SyntheticLight::default());
        let recipes = [
            ("portable", Recipe::Portable, 101u64),
            ("apple-tile", Recipe::AppleTile, 102u64),
        ];

        // Pixel coordinates in 64x64 (ndc.x = (x + 0.5)/32 - 1, ndc.y = 1 - (y + 0.5)/32):
        // - Front covered by contributor Quad 0 (outside hole): x=18, y=32
        // - Cutout hole in Quad 0 (over built-in cube): x=23, y=32
        // - Behind built-in cube (Quad 1 loses depth test): x=40, y=32
        // - Sky (outside cube and quads): x=2, y=2
        let p_front = (18u32, 32u32);
        let p_hole = (23u32, 32u32);
        let p_behind = (40u32, 32u32);
        let p_sky = (2u32, 2u32);

        for (recipe_name, expected_recipe, generation) in recipes {
            let capabilities = DeviceCapabilities::capture(&gpu.adapter, &device, generation)
                .with_recipe_override(recipe_name)
                .unwrap();
            assert_eq!(capabilities.recipe().unwrap(), expected_recipe);

            // 1. Observation disabled: exact same texture and pipeline counts as the
            //    ordinary path, no day_depth twin, no identity texture, no copy pass,
            //    and Apple Tile keeps Memoryless day depth.
            let scene_day = test_scene(false, false, false);
            let prepared_disabled = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_day,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            let mut ordinary_contrib = GeneratedContributor::new(true);
            let ord_pipe_before = device.get_internal_counters().hal.render_pipelines.read();
            ordinary_contrib
                .rebuild(&prepared_disabled.scene_surface(&queue))
                .unwrap();
            let ord_pipe_delta =
                device.get_internal_counters().hal.render_pipelines.read() - ord_pipe_before;

            let mut disabled_contrib = GeneratedContributor::new(true);
            let dis_pipe_before = device.get_internal_counters().hal.render_pipelines.read();
            let (disabled_surface, disabled_sel) = prepared_disabled
                .scene_surface_with_observation(
                    &queue,
                    ForwardObservationRequest::NONE,
                    &disabled_contrib,
                );
            assert!(disabled_surface.forward_identity.is_none());
            assert_eq!(disabled_sel, ForwardObservationSelection::default());
            disabled_contrib.rebuild(&disabled_surface).unwrap();
            let dis_pipe_delta =
                device.get_internal_counters().hal.render_pipelines.read() - dis_pipe_before;
            assert_eq!(
                dis_pipe_delta, ord_pipe_delta,
                "{recipe_name}: disabled observation creates no extra pipeline"
            );
            assert!(disabled_contrib.identity_pipeline.is_none());

            let ord_tex_before = device.get_internal_counters().hal.textures.read();
            let target_ordinary = OffscreenTarget::with_capture_source(
                &device,
                &prepared_disabled,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
            )
            .unwrap();
            let ord_tex_delta = device.get_internal_counters().hal.textures.read() - ord_tex_before;

            let dis_tex_before = device.get_internal_counters().hal.textures.read();
            let (target_disabled, target_dis_sel) = OffscreenTarget::with_forward_observation(
                &device,
                &prepared_disabled,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
                ForwardObservationRequest::NONE,
                true,
            )
            .unwrap();
            let dis_tex_delta = device.get_internal_counters().hal.textures.read() - dis_tex_before;
            assert_eq!(
                dis_tex_delta, ord_tex_delta,
                "{recipe_name}: disabled observation allocates no extra attachment"
            );
            assert_eq!(target_dis_sel, ForwardObservationSelection::default());
            assert!(target_disabled.day_depth.is_none());
            assert!(target_disabled.identity_texture().is_none());
            assert_eq!(
                target_disabled.texture_allocation(),
                target_ordinary.texture_allocation(),
                "{recipe_name}: disabled observation keeps identical texture footprint"
            );
            let disabled_depth = target_disabled
                .textures
                .texture(&target_disabled.ids.depth)
                .unwrap();
            let expected_disabled_mode = if expected_recipe == Recipe::AppleTile {
                Some("Memoryless")
            } else {
                Some("Private")
            };
            assert_eq!(
                crate::test_device::metal_storage_mode(disabled_depth),
                expected_disabled_mode,
                "recipe={recipe_name}"
            );
            let disabled_graph = prepared_disabled.graph(&target_disabled, false).unwrap();
            assert!(
                !disabled_graph
                    .pass_names()
                    .any(|n| n == "synthetic forward identity" || n == "forward observation copy")
            );
            drop(target_ordinary);

            // 2. Armed DepthAndIdentity on day: stored depth + transient day_depth on Apple Tile,
            //    unselected ordinary day draw works cleanly, overlapping same-buffer destinations
            //    refuse identity while keeping depth, and admitted identity writes winning depth
            //    and code with WP3 coverage and SceneSurface forward bindings.
            let mut participant = GeneratedContributor::new(true);
            let mut prepared_obs = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_day,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            prepared_obs.set_contribution_passes(participant.passes());
            let (obs_surface, obs_sel) = prepared_obs.scene_surface_with_observation(
                &queue,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                &participant,
            );
            assert!(obs_sel.depth && obs_sel.identity);
            assert!(obs_surface.forward_identity.is_some());
            participant.rebuild(&obs_surface).unwrap();
            assert!(participant.identity_pipeline.is_some());

            let (mut target_obs, target_sel) = OffscreenTarget::with_forward_observation(
                &device,
                &prepared_obs,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                participant.supports_forward_identity(),
            )
            .unwrap();
            assert!(target_sel.depth && target_sel.identity);
            assert!(target_obs.identity_texture().is_some());
            let stored_depth = target_obs.textures.texture(&target_obs.ids.depth).unwrap();
            assert_eq!(
                crate::test_device::metal_storage_mode(stored_depth),
                Some("Private"),
                "observed depth must be stored on {recipe_name}"
            );
            if expected_recipe == Recipe::AppleTile {
                let (day_tex, _) = target_obs
                    .day_depth
                    .as_ref()
                    .expect("Apple Tile retains transient day depth for unselected frames");
                assert_eq!(
                    crate::test_device::metal_storage_mode(day_tex),
                    Some("Memoryless")
                );
            }

            // 2a. Unselected ordinary day frame on the armed target runs the ordinary graph
            //     (using Memoryless day_depth on Apple Tile) with zero validation errors.
            prepared_obs
                .update_frame(&queue, &mut target_obs, &scene_day, lighting, 1.0)
                .unwrap();
            let mut unselected_enc =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let unselected_res = prepared_obs
                .encode_with_forward_observation(
                    &mut unselected_enc,
                    generation,
                    &target_obs,
                    None,
                    None,
                    Some(&mut participant),
                    None,
                )
                .unwrap();
            assert_eq!(
                unselected_res.selection,
                ForwardObservationSelection::default()
            );
            assert_eq!(participant.ordinary_draws.load(Ordering::Relaxed), 1);
            assert_eq!(participant.identity_draws.load(Ordering::Relaxed), 0);
            queue.submit([unselected_enc.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();

            // 2b. Overlapping ranges in one shared destination buffer refuse identity before
            //     encoding while leaving depth valid.
            let shared_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("wp20 shared overlap check"),
                size: PLANE_BYTES + 256,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let mut overlap_enc =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let overlap_res = prepared_obs
                .encode_with_forward_observation(
                    &mut overlap_enc,
                    generation,
                    &target_obs,
                    None,
                    None,
                    Some(&mut participant),
                    Some(ForwardObservationFrame {
                        destination: ForwardObservationDestination {
                            request: ForwardObservationRequest::DEPTH_AND_IDENTITY,
                            depth: Some((&shared_buf, 0)),
                            identity: Some((&shared_buf, 256)),
                        },
                        grants: &[ForwardIdentityGrant {
                            base_code: 42,
                            count: 2,
                        }],
                    }),
                )
                .unwrap();
            assert!(overlap_res.selection.depth && !overlap_res.selection.identity);
            assert_eq!(
                overlap_res.selection.identity_refusal,
                Some(ForwardObservationRefusal::InvalidDestination)
            );
            drop(overlap_enc);

            // 2c. Admitted DepthAndIdentity draw.
            participant.ordinary_draws.store(0, Ordering::Relaxed);
            participant.identity_draws.store(0, Ordering::Relaxed);
            let demands = prepared_obs.collect_forward_identity_demands(&target_obs, &participant);
            assert_eq!(demands.len(), 1);
            assert_eq!(demands[0].count, 2);
            let base_code = 42u32;
            queue.write_buffer(
                participant.code_buffer.as_ref().unwrap(),
                0,
                bytemuck::bytes_of(&[base_code, 0, 0, 0]),
            );
            let depth_buf = destination_buffer(&device, "wp20 depth readback");
            let id_buf = destination_buffer(&device, "wp20 identity readback");
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let result = prepared_obs
                .encode_with_forward_observation(
                    &mut encoder,
                    generation,
                    &target_obs,
                    None,
                    None,
                    Some(&mut participant),
                    Some(ForwardObservationFrame {
                        destination: ForwardObservationDestination {
                            request: ForwardObservationRequest::DEPTH_AND_IDENTITY,
                            depth: Some((&depth_buf, 0)),
                            identity: Some((&id_buf, 0)),
                        },
                        grants: &[ForwardIdentityGrant {
                            base_code,
                            count: 2,
                        }],
                    }),
                )
                .unwrap();
            assert!(result.selection.depth && result.selection.identity);
            assert!(result.depth.is_some() && result.identity.is_some());
            assert_eq!(result.attachment_extent, [EXTENT, EXTENT]);
            assert_eq!(result.active_rect, [0, 0, EXTENT, EXTENT]);
            assert_eq!(participant.ordinary_draws.load(Ordering::Relaxed), 0);
            assert_eq!(participant.identity_draws.load(Ordering::Relaxed), 1);

            queue.submit([encoder.finish()]);
            let depth_bytes = thrum_test_support::readback::buffer(&device, &queue, &depth_buf, ..);
            let id_bytes = thrum_test_support::readback::buffer(&device, &queue, &id_buf, ..);

            let d_front = read_f32_pixel(&depth_bytes, ROW_BYTES, p_front.0, p_front.1);
            let d_hole = read_f32_pixel(&depth_bytes, ROW_BYTES, p_hole.0, p_hole.1);
            let d_behind = read_f32_pixel(&depth_bytes, ROW_BYTES, p_behind.0, p_behind.1);
            let d_sky = read_f32_pixel(&depth_bytes, ROW_BYTES, p_sky.0, p_sky.1);

            let c_front = read_u32_pixel(&id_bytes, ROW_BYTES, p_front.0, p_front.1);
            let c_hole = read_u32_pixel(&id_bytes, ROW_BYTES, p_hole.0, p_hole.1);
            let c_behind = read_u32_pixel(&id_bytes, ROW_BYTES, p_behind.0, p_behind.1);
            let c_sky = read_u32_pixel(&id_bytes, ROW_BYTES, p_sky.0, p_sky.1);

            assert!(
                (d_front - 0.8).abs() < 1e-4,
                "{recipe_name}: front contributor depth={d_front}"
            );
            assert_eq!(c_front, base_code, "{recipe_name}: front contributor code");

            assert!(
                d_hole > 0.05 && d_hole < 0.5,
                "{recipe_name}: cutout hole reveals built-in depth={d_hole}"
            );
            assert_eq!(c_hole, 0, "{recipe_name}: cutout hole code must be 0");

            assert!(
                (d_behind - d_hole).abs() < 1e-4,
                "{recipe_name}: depth-test loser preserves built-in depth={d_behind} vs {d_hole}"
            );
            assert_eq!(
                c_behind, 0,
                "{recipe_name}: depth-test loser code must be 0"
            );

            assert_eq!(d_sky, 0.0, "{recipe_name}: sky clear depth");
            assert_eq!(c_sky, 0, "{recipe_name}: sky code must be 0");

            // 3. Loaded scene colour, motion and reactive values survive in the uncovered region
            //    across the Opaque -> ForwardIdentity pass boundary.
            let scene_temporal = test_scene(true, false, false);
            let mut prepared_base = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_temporal,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            let mut target_base = OffscreenTarget::with_capture_source(
                &device,
                &prepared_base,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
            )
            .unwrap();
            prepared_base
                .update_frame(&queue, &mut target_base, &scene_temporal, lighting, 1.0)
                .unwrap();
            let mut base_enc =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            prepared_base
                .encode(&mut base_enc, generation, &target_base, None)
                .unwrap();
            queue.submit([base_enc.finish()]);
            let base_scene = thrum_test_support::readback::texture(
                &device,
                &queue,
                target_base
                    .textures
                    .texture(&target_base.ids.scene)
                    .unwrap(),
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            let base_motion = thrum_test_support::readback::texture(
                &device,
                &queue,
                target_base
                    .textures
                    .texture(&target_base.ids.motion)
                    .unwrap(),
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            let base_reactive = thrum_test_support::readback::texture(
                &device,
                &queue,
                target_base
                    .textures
                    .texture(&target_base.ids.reactive)
                    .unwrap(),
                thrum_test_support::readback::Mip::level(0),
                ..,
            );

            let mut surv_contrib = GeneratedContributor::new(true);
            let mut prepared_surv = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_temporal,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            prepared_surv.set_contribution_passes(surv_contrib.passes());
            let (surv_surface, _) = prepared_surv.scene_surface_with_observation(
                &queue,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                &surv_contrib,
            );
            surv_contrib.rebuild(&surv_surface).unwrap();
            queue.write_buffer(
                surv_contrib.code_buffer.as_ref().unwrap(),
                0,
                bytemuck::bytes_of(&[base_code, 0, 0, 0]),
            );
            let (mut target_surv, _) = OffscreenTarget::with_forward_observation(
                &device,
                &prepared_surv,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                surv_contrib.supports_forward_identity(),
            )
            .unwrap();
            prepared_surv
                .update_frame(&queue, &mut target_surv, &scene_temporal, lighting, 1.0)
                .unwrap();
            let depth_buf2 = destination_buffer(&device, "wp20 surv depth");
            let id_buf2 = destination_buffer(&device, "wp20 surv identity");
            let mut surv_enc =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let surv_res = prepared_surv
                .encode_with_forward_observation(
                    &mut surv_enc,
                    generation,
                    &target_surv,
                    None,
                    None,
                    Some(&mut surv_contrib),
                    Some(ForwardObservationFrame {
                        destination: ForwardObservationDestination {
                            request: ForwardObservationRequest::DEPTH_AND_IDENTITY,
                            depth: Some((&depth_buf2, 0)),
                            identity: Some((&id_buf2, 0)),
                        },
                        grants: &[ForwardIdentityGrant {
                            base_code,
                            count: 2,
                        }],
                    }),
                )
                .unwrap();
            assert!(surv_res.selection.depth && surv_res.selection.identity);
            queue.submit([surv_enc.finish()]);
            let surv_scene = thrum_test_support::readback::texture(
                &device,
                &queue,
                target_surv
                    .textures
                    .texture(&target_surv.ids.scene)
                    .unwrap(),
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            let surv_motion = thrum_test_support::readback::texture(
                &device,
                &queue,
                target_surv
                    .textures
                    .texture(&target_surv.ids.motion)
                    .unwrap(),
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            let surv_reactive = thrum_test_support::readback::texture(
                &device,
                &queue,
                target_surv
                    .textures
                    .texture(&target_surv.ids.reactive)
                    .unwrap(),
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            for (label, (x, y)) in [
                ("cutout hole", p_hole),
                ("depth-test loser", p_behind),
                ("sky", p_sky),
            ] {
                assert_eq!(
                    pixel_slice(&surv_scene, EXTENT * 8, 8, x, y),
                    pixel_slice(&base_scene, EXTENT * 8, 8, x, y),
                    "{recipe_name}: {label} scene colour must survive"
                );
                assert_eq!(
                    pixel_slice(&surv_motion, EXTENT * 4, 4, x, y),
                    pixel_slice(&base_motion, EXTENT * 4, 4, x, y),
                    "{recipe_name}: {label} motion must survive"
                );
                assert_eq!(
                    pixel_slice(&surv_reactive, EXTENT, 1, x, y),
                    pixel_slice(&base_reactive, EXTENT, 1, x, y),
                    "{recipe_name}: {label} reactive must survive"
                );
            }

            // 4. Occlusion culling + MetalFX/TAAU reconstruction sharing stored target.depth
            //    under one coordinator submission on both Portable and Apple Tile.
            let scene_occ_mfx = test_scene(true, true, true);
            let mut occ_contrib = GeneratedContributor::new(true);
            let mut prepared_occ = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_occ_mfx,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            prepared_occ.set_contribution_passes(occ_contrib.passes());
            let (occ_surface, occ_sel) = prepared_occ.scene_surface_with_observation(
                &queue,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                &occ_contrib,
            );
            assert!(occ_sel.depth && occ_sel.identity);
            occ_contrib.rebuild(&occ_surface).unwrap();
            let occ_code = 77u32;
            queue.write_buffer(
                occ_contrib.code_buffer.as_ref().unwrap(),
                0,
                bytemuck::bytes_of(&[occ_code, 0, 0, 0]),
            );
            let (mut target_occ, _) = OffscreenTarget::with_forward_observation(
                &device,
                &prepared_occ,
                EXTENT,
                EXTENT,
                CaptureSource::Sdr,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                occ_contrib.supports_forward_identity(),
            )
            .unwrap();
            prepared_occ
                .update_frame(&queue, &mut target_occ, &scene_occ_mfx, lighting, 1.0)
                .unwrap();
            let native_frame = target_occ
                .reserve_native(prepared_occ.pending_view().unwrap_or(&scene_occ_mfx.view))
                .unwrap();
            let mut segments = Vec::new();
            let occ_depth_buf = destination_buffer(&device, "wp20 occ+mfx depth");
            let occ_id_buf = destination_buffer(&device, "wp20 occ+mfx identity");
            let mut occ_enc =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let occ_res = prepared_occ
                .encode_contributed_with_observation(
                    &mut occ_enc,
                    generation,
                    &target_occ,
                    None,
                    None,
                    Some(&mut occ_contrib),
                    native_frame.as_ref(),
                    Some(&mut segments),
                    None,
                    Some(ForwardObservationFrame {
                        destination: ForwardObservationDestination {
                            request: ForwardObservationRequest::DEPTH_AND_IDENTITY,
                            depth: Some((&occ_depth_buf, 0)),
                            identity: Some((&occ_id_buf, 0)),
                        },
                        grants: &[ForwardIdentityGrant {
                            base_code: occ_code,
                            count: 2,
                        }],
                    }),
                )
                .unwrap();
            assert!(occ_res.selection.depth && occ_res.selection.identity);
            segments.push(occ_enc.finish());
            queue.submit(segments);
            drop(native_frame);
            let occ_depth_bytes =
                thrum_test_support::readback::buffer(&device, &queue, &occ_depth_buf, ..);
            let occ_id_bytes =
                thrum_test_support::readback::buffer(&device, &queue, &occ_id_buf, ..);
            assert!(
                (read_f32_pixel(&occ_depth_bytes, ROW_BYTES, p_front.0, p_front.1) - 0.8).abs()
                    < 1e-4,
                "{recipe_name}: occlusion+MetalFX front depth"
            );
            assert_eq!(
                read_u32_pixel(&occ_id_bytes, ROW_BYTES, p_front.0, p_front.1),
                occ_code,
                "{recipe_name}: occlusion+MetalFX front code"
            );
            assert_eq!(
                read_u32_pixel(&occ_id_bytes, ROW_BYTES, p_hole.0, p_hole.1),
                0,
                "{recipe_name}: occlusion+MetalFX cutout hole code"
            );
            assert!(
                (read_f32_pixel(&occ_depth_bytes, ROW_BYTES, p_hole.0, p_hole.1) - d_hole).abs()
                    < 1e-4,
                "{recipe_name}: occlusion+MetalFX cutout hole depth"
            );

            // 5. Legacy opaque contributor still draws on a refused identity request,
            //    while depth observation remains available.
            let mut legacy = GeneratedContributor::new(false);
            let mut prepared_legacy = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_day,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            prepared_legacy.set_contribution_passes(legacy.passes());
            let (legacy_surface, legacy_sel) = prepared_legacy.scene_surface_with_observation(
                &queue,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                &legacy,
            );
            assert!(legacy_surface.forward_identity.is_none());
            assert!(legacy_sel.depth && !legacy_sel.identity);
            assert_eq!(
                legacy_sel.identity_refusal,
                Some(ForwardObservationRefusal::UnsupportedOpaqueContributor)
            );
            legacy.rebuild(&legacy_surface).unwrap();
            assert!(legacy.identity_pipeline.is_none());

            let (mut target_legacy, target_legacy_sel) = OffscreenTarget::with_forward_observation(
                &device,
                &prepared_legacy,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
                ForwardObservationRequest::DEPTH_AND_IDENTITY,
                legacy.supports_forward_identity(),
            )
            .unwrap();
            assert!(target_legacy_sel.depth && !target_legacy_sel.identity);
            assert!(target_legacy.identity_texture().is_none());

            prepared_legacy
                .update_frame(&queue, &mut target_legacy, &scene_day, lighting, 1.0)
                .unwrap();
            let legacy_depth_buf = destination_buffer(&device, "wp20 legacy depth");
            let legacy_id_buf = destination_buffer(&device, "wp20 legacy identity");
            let mut legacy_enc =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let legacy_res = prepared_legacy
                .encode_with_forward_observation(
                    &mut legacy_enc,
                    generation,
                    &target_legacy,
                    None,
                    None,
                    Some(&mut legacy),
                    Some(ForwardObservationFrame {
                        destination: ForwardObservationDestination {
                            request: ForwardObservationRequest::DEPTH_AND_IDENTITY,
                            depth: Some((&legacy_depth_buf, 0)),
                            identity: Some((&legacy_id_buf, 0)),
                        },
                        grants: &[],
                    }),
                )
                .unwrap();
            assert!(legacy_res.selection.depth && !legacy_res.selection.identity);
            assert_eq!(
                legacy_res.selection.identity_refusal,
                Some(ForwardObservationRefusal::UnsupportedOpaqueContributor)
            );
            assert!(legacy_res.depth.is_some() && legacy_res.identity.is_none());
            assert_eq!(legacy.ordinary_draws.load(Ordering::Relaxed), 1);
            assert_eq!(legacy.identity_draws.load(Ordering::Relaxed), 0);

            queue.submit([legacy_enc.finish()]);
            let legacy_depth_bytes =
                thrum_test_support::readback::buffer(&device, &queue, &legacy_depth_buf, ..);
            let legacy_d_front =
                read_f32_pixel(&legacy_depth_bytes, ROW_BYTES, p_front.0, p_front.1);
            let legacy_d_hole = read_f32_pixel(&legacy_depth_bytes, ROW_BYTES, p_hole.0, p_hole.1);
            assert!(
                (legacy_d_front - 0.8).abs() < 1e-4,
                "{recipe_name}: legacy opaque contributor drew at depth={legacy_d_front}"
            );
            assert!(
                (legacy_d_hole - d_hole).abs() < 1e-4,
                "{recipe_name}: legacy cutout hole reveals built-in depth={legacy_d_hole}"
            );
        }
    });
}
