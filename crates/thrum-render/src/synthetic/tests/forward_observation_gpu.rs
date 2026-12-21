//! Metal GPU proof for WP20.3: winning depth and identity, cutout/depth-loss
//! preservation, loaded scene/motion/reactive survival, legacy refusal, and
//! zero extra attachment/pipeline/copy when observation is disabled.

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
struct CodeUniform {
    base_code: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> code_u: CodeUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
    @location(1) @interpolate(flat) local_id: u32,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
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
    out.pos = vec4<f32>(x, y, z, 1.0);
    out.ndc = vec2<f32>(x, y);
    out.local_id = quad;
    return out;
}

struct FsIdentityOut {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
    @location(3) code: u32,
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
    return out;
}

struct FsLegacyOut {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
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
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forward observation contributor layout"),
            bind_group_layouts: &[Some(&bgl)],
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
            // Upload is driven via queue before encode, or zeroed if unset.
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
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..12, 0..1);
        }
    }

    fn draw_with_identity(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.identity_draws.fetch_add(1, Ordering::Relaxed);
        if let (Some(pipeline), Some(group)) = (&self.identity_pipeline, &self.code_group) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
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

fn test_scene(temporal_inputs: bool) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(1).unwrap();
    scene.view = SyntheticView::perspective(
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
    reason = "exercises disabled, admitted identity, survival and legacy refusal on both Metal recipes in one device test"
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
        // - Front covered by contributor Quad 0 (outside hole): x=18 (ndc.x=-0.42), y=32 (ndc.y=-0.015)
        // - Cutout hole in Quad 0 (over built-in cube): x=23 (ndc.x=-0.265), y=32 (ndc.y=-0.015)
        // - Behind built-in cube (Quad 1 loses depth test): x=40 (ndc.x=+0.265), y=32 (ndc.y=-0.015)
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

            // 1. Observation disabled: no identity texture, no identity pipeline, no copy pass,
            //    and Apple Tile keeps Memoryless day depth.
            let scene_day = test_scene(false);
            let prepared_disabled = PreparedSynthetic::prepare_with_capabilities(
                &capabilities,
                &queue,
                &scene_day,
                lighting,
                1.0,
            )
            .await
            .unwrap();
            let mut disabled_contrib = GeneratedContributor::new(true);
            let pipelines_before = device.get_internal_counters().hal.render_pipelines.read();
            let (disabled_surface, disabled_sel) = prepared_disabled
                .scene_surface_with_observation(
                    &queue,
                    ForwardObservationRequest::NONE,
                    &disabled_contrib,
                );
            assert!(disabled_surface.forward_identity.is_none());
            assert_eq!(disabled_sel, ForwardObservationSelection::default());
            disabled_contrib.rebuild(&disabled_surface).unwrap();
            let pipelines_after = device.get_internal_counters().hal.render_pipelines.read();
            assert_eq!(
                pipelines_after - pipelines_before,
                1,
                "disabled observation creates only the ordinary contributor pipeline"
            );
            assert!(disabled_contrib.identity_pipeline.is_none());

            let textures_before = device.get_internal_counters().hal.textures.read();
            let target_disabled = OffscreenTarget::with_capture_source(
                &device,
                &prepared_disabled,
                EXTENT,
                EXTENT,
                CaptureSource::SceneLinear,
            )
            .unwrap();
            assert!(target_disabled.identity_texture().is_none());
            assert_eq!(
                target_disabled.forward_observation_selection(),
                ForwardObservationSelection::default()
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
            let textures_disabled =
                device.get_internal_counters().hal.textures.read() - textures_before;
            assert!(textures_disabled > 0);

            // 2. Armed DepthAndIdentity on day: stored depth + transient day_depth on Apple Tile,
            //    winning depth & code, cutout hole and depth-loss revert to built-in depth & 0 code.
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

            prepared_obs
                .update_frame(&queue, &mut target_obs, &scene_day, lighting, 1.0)
                .unwrap();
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
            let scene_temporal = test_scene(true);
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

            // 4. Legacy opaque contributor still draws on a refused identity request,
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
