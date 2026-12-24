//! Browser-only diagnostic probing Sun shadow depth clear/restore, concurrent
//! contribution shadows, and GPU-culled vs Direct parity on hardware WebGPU.
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};
use thrum_app::sky::StillWorld;
use thrum_render::{
    abi::InstanceRecord,
    contribution::{
        ContributionFrame, ContributionPasses, SceneContribution, SceneSurface, ShadowBounds,
    },
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{
        CullMode, FrameLighting, SyntheticLight, SyntheticMesh, SyntheticMeshChoice,
        SyntheticMeshes, SyntheticScene, SyntheticVertex, SyntheticView,
    },
};
use wasm_bindgen::prelude::*;

const EXTENT: [u32; 2] = [32, 32];

fn probe_config() -> FrameConfig {
    FrameConfig {
        render_extent: EXTENT,
        surface: Some(SurfaceProfile {
            format: wgpu::TextureFormat::Bgra8Unorm,
            extent: EXTENT,
        }),
    }
}

fn render_error(error: impl std::fmt::Debug) -> JsValue {
    JsValue::from_str(&format!("{error:?}"))
}

async fn yield_tick() -> Result<(), JsValue> {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            drop(window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0));
        } else {
            drop(resolve.call0(&JsValue::UNDEFINED));
        }
    });
    drop(wasm_bindgen_futures::JsFuture::from(promise).await?);
    Ok(())
}

struct ProbeSource {
    view: SyntheticView,
    light: SyntheticLight,
    populated: bool,
}

impl SceneSource<SourceTick> for ProbeSource {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            if self.populated {
                sink.push(0, 1, 1, [0.0, 2.0, -6.0], 0);
            }
        })
    }

    fn frame(
        &self,
        _source: SourceTick,
        _alpha: f32,
        _extent: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: self.view,
            lighting: lighting.unwrap_or(FrameLighting::Diagnostic(self.light)),
        })
    }
}

fn probe_light() -> SyntheticLight {
    let dir = glam::Vec3::new(0.3, 1.0, 0.25).normalize();
    SyntheticLight {
        direction_to_light: dir.to_array(),
        irradiance: [1.0; 3],
    }
}

fn probe_view() -> Result<SyntheticView, JsValue> {
    let view = SyntheticView::perspective(
        [0.0, 3.0, 6.0],
        [0.0, 1.0, -6.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        200.0,
    )
    .map_err(render_error)?
    .with_sun_shadow_profile(1, 32.0)
    .map_err(render_error)?
    .with_sun_shadow_readback();
    Ok(view)
}

fn caster_instance() -> InstanceRecord {
    let mut record = InstanceRecord::identity(0, 1);
    record.current[0][0] = 2.0;
    record.current[1][1] = 2.0;
    record.current[2][2] = 2.0;
    record.current[3][0] = 0.0;
    record.current[3][1] = 2.0;
    record.current[3][2] = -6.0;
    record.normal[0][0] = 0.5;
    record.normal[1][1] = 0.5;
    record.normal[2][2] = 0.5;
    record.previous = record.current;
    record
}

fn probe_scene(
    populated: bool,
    culling: CullMode,
    mesh_route: bool,
) -> Result<SyntheticScene, JsValue> {
    let mut scene = SyntheticScene::grid(1).map_err(render_error)?;
    scene.view = probe_view()?;
    scene.sun_shadows = true;
    scene.camera_culling = culling;
    if populated {
        scene.instances[0] = caster_instance();
    } else {
        scene.instances[0].deactivate();
    }
    if mesh_route {
        let v = |position, normal| SyntheticVertex {
            position,
            normal,
            uv: [0.0, 0.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
        };
        let vertices = vec![
            v([-1.0, -1.0, -1.0], [0.0, 0.0, -1.0]),
            v([1.0, -1.0, -1.0], [0.0, 0.0, -1.0]),
            v([1.0, 1.0, -1.0], [0.0, 0.0, -1.0]),
            v([-1.0, 1.0, -1.0], [0.0, 0.0, -1.0]),
            v([-1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
            v([1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
            v([1.0, 1.0, 1.0], [0.0, 0.0, 1.0]),
            v([-1.0, 1.0, 1.0], [0.0, 0.0, 1.0]),
        ];
        let indices = vec![
            0, 2, 1, 0, 3, 2, // back
            4, 5, 6, 4, 6, 7, // front
            0, 4, 7, 0, 7, 3, // left
            1, 2, 6, 1, 6, 5, // right
            3, 7, 6, 3, 6, 2, // top
            0, 1, 5, 0, 5, 4, // bottom
        ];
        #[expect(
            clippy::arc_with_non_send_sync,
            reason = "SyntheticScene::meshes takes Arc<SyntheticMeshes> across native and wasm"
        )]
        let meshes = Arc::new(SyntheticMeshes {
            updates: None,
            meshes: vec![SyntheticMesh { vertices, indices }],
            slots: vec![SyntheticMeshChoice::Mesh(0)],
        });
        scene.meshes = Some(meshes);
    }
    Ok(scene)
}

const CONTRIBUTION_WGSL: &str = "
struct ShadowView {
    light_view_proj: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> view: ShadowView;

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec3<f32>, 6>(
        vec3<f32>(-2.0, 3.0, -8.0),
        vec3<f32>( 2.0, 3.0, -8.0),
        vec3<f32>( 2.0, 3.0, -4.0),
        vec3<f32>(-2.0, 3.0, -8.0),
        vec3<f32>( 2.0, 3.0, -4.0),
        vec3<f32>(-2.0, 3.0, -4.0),
    );
    return view.light_view_proj * vec4<f32>(pos[idx], 1.0);
}
";

struct ProbeCasterContribution {
    pipeline: Option<wgpu::RenderPipeline>,
}

impl SceneContribution for ProbeCasterContribution {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: false,
            compute: false,
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let Some(shadow) = surface.shadow else {
            self.pipeline = None;
            return Ok(());
        };
        let shader = surface
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("sun shadow probe contribution"),
                source: wgpu::ShaderSource::Wgsl(CONTRIBUTION_WGSL.into()),
            });
        let layout = surface
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sun shadow probe contribution layout"),
                bind_group_layouts: &[Some(shadow.view_layout)],
                immediate_size: 0,
            });
        self.pipeline = Some(surface.device.create_render_pipeline(
            &wgpu::RenderPipelineDescriptor {
                label: Some("sun shadow probe contribution pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    unclipped_depth: shadow.unclipped_depth,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: shadow.depth_format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            },
        ));
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        ShadowBounds::new([-2.0, 2.5, -8.0], [2.0, 3.5, -4.0])
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(pipeline) = &self.pipeline {
            pass.set_pipeline(pipeline);
            pass.draw(0..6, 0..1);
        }
    }
}

const READ_CASCADE_WGSL: &str = "
@group(0) @binding(0) var shadow_maps: texture_depth_2d_array;
@group(0) @binding(1) var<uniform> query: vec4<u32>;
@group(0) @binding(2) var<storage, read_write> result: array<atomic<u32>, 6>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(shadow_maps);
    if (id.x >= dims.x || id.y >= dims.y) {
        return;
    }
    let d = textureLoad(shadow_maps, vec2<i32>(i32(id.x), i32(id.y)), 0, 0);
    let bits = bitcast<u32>(d);
    if (d > 0.0) {
        atomicAdd(&result[0], 1u);
        atomicMax(&result[1], bits);
        let packed = (id.y << 16u) | id.x;
        atomicMax(&result[2], packed);
        let mix = bits ^ (id.x * 2654435761u) ^ (id.y * 2246822519u);
        atomicAdd(&result[5], mix);
    }
    if (query.z != 0u && id.x == query.x && id.y == query.y) {
        atomicStore(&result[4], bits);
    }
}
";

#[derive(Clone, Copy)]
struct CascadeSummary {
    nonzero: u32,
    max_depth: f32,
    footprint_x: u32,
    footprint_y: u32,
    footprint_depth: f32,
    footprint_depth_bits: u32,
    hash: u32,
}

async fn read_cascade_summary(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::ComputePipeline,
    texture: &wgpu::Texture,
    footprint: Option<(u32, u32)>,
) -> Result<CascadeSummary, JsValue> {
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("sun shadow probe read view"),
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let query_data: [u32; 4] = match footprint {
        Some((x, y)) => [x, y, 1, 0],
        None => [0, 0, 0, 0],
    };
    let query_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sun shadow probe query"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let query_bytes: Vec<u8> = query_data.iter().flat_map(|v| v.to_le_bytes()).collect();
    queue.write_buffer(&query_buf, 0, &query_bytes);
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sun shadow probe result"),
        size: 24,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&out_buf, 0, &[0_u8; 24]);
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sun shadow probe readback"),
        size: 24,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sun shadow probe bind group"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: query_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: out_buf.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("sun shadow probe readback encoder"),
    });
    let size = texture.size();
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sun shadow probe read cascade 0"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
    }
    encoder.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, 24);
    queue.submit([encoder.finish()]);

    let slice = read_buf.slice(..);
    let done = Rc::new(RefCell::new(None));
    let signal = Rc::clone(&done);
    slice.map_async(wgpu::MapMode::Read, move |res| {
        *signal.borrow_mut() = Some(res);
    });
    loop {
        let _ = device.poll(wgpu::PollType::Poll);
        if let Some(res) = done.borrow_mut().take() {
            res.map_err(render_error)?;
            break;
        }
        yield_tick().await?;
    }
    let mapped = slice.get_mapped_range().map_err(render_error)?;
    let (chunks, _) = mapped.as_chunks::<4>();
    let mut words = [0_u32; 6];
    for (slot, chunk) in words.iter_mut().zip(chunks) {
        *slot = u32::from_le_bytes(*chunk);
    }
    drop(mapped);
    read_buf.unmap();
    let (footprint_x, footprint_y, footprint_depth_bits) = match footprint {
        Some((x, y)) => (x, y, words[4]),
        None => {
            let x = words[2] & 0xffff;
            let y = words[2] >> 16;
            (x, y, words[1])
        }
    };
    Ok(CascadeSummary {
        nonzero: words[0],
        max_depth: f32::from_bits(words[1]),
        footprint_x,
        footprint_y,
        footprint_depth: f32::from_bits(footprint_depth_bits),
        footprint_depth_bits,
        hash: words[5],
    })
}

async fn submit_host_frame(
    host: &mut FrameHost<StillWorld, ProbeSource>,
    device: &wgpu::Device,
) -> Result<String, JsValue> {
    let mut last_reason = String::new();
    for _ in 0..120 {
        let _ = device.poll(wgpu::PollType::Poll);
        drop(host.poll_completed());
        let advanced = host.advance(Duration::from_secs(3)).map_err(render_error)?;
        let encoded = advanced.encode_scene().map_err(render_error)?;
        let submitted = encoded.submit(None).map_err(render_error)?;
        if submitted.submitted {
            let tex = host
                .submitted_shadow_witness()
                .ok_or_else(|| JsValue::from_str("missing submitted shadow witness"))?;
            return Ok(format!("{:p}", std::ptr::from_ref(tex)));
        }
        last_reason = format!("not submitted: {submitted:?}");
        yield_tick().await?;
    }
    Err(JsValue::from_str(&format!(
        "frame submission timed out: {last_reason}"
    )))
}

async fn submit_on_target(
    host: &mut FrameHost<StillWorld, ProbeSource>,
    device: &wgpu::Device,
    expected_id: Option<&str>,
) -> Result<String, JsValue> {
    for _ in 0..4 {
        let id = submit_host_frame(host, device).await?;
        if expected_id.is_none_or(|want| want == id) {
            return Ok(id);
        }
    }
    Err(JsValue::from_str("could not hit the same shadow target"))
}

/// Run the WP26 hardware Chrome Sun shadow probe:
/// 1. Populated direct caster -> remove on same target -> restore on same target.
/// 2. Empty synthetic direct caster with concurrent populated contribution.
/// 3. GPU-culled (Frustum) populated caster compared against Direct.
///
/// # Errors
/// Returns WebGPU device, preparation, encoding or readback failures.
#[wasm_bindgen]
pub async fn run_sun_shadow_probe() -> Result<String, JsValue> {
    let (_instance, device, queue, caps) = super::effect_diagnostic_device().await?;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sun shadow probe compute"),
        source: wgpu::ShaderSource::Wgsl(READ_CASCADE_WGSL.into()),
    });
    let read_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("sun shadow probe read pipeline"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    // 1. Populated -> Removed -> Restored on the exact same target.
    let initial = probe_scene(true, CullMode::Direct, false)?;
    let view = initial.view;
    let mut host = FrameHost::new(
        &caps,
        &queue,
        probe_config(),
        StillWorld::default(),
        ProbeSource {
            view,
            light: probe_light(),
            populated: true,
        },
        initial,
        1.0,
    )
    .await
    .map_err(render_error)?;

    let pop_id = submit_on_target(&mut host, &device, None).await?;
    let pop_tex = host
        .submitted_shadow_witness()
        .ok_or_else(|| JsValue::from_str("missing populated shadow witness"))?
        .clone();
    let discovered = read_cascade_summary(&device, &queue, &read_pipeline, &pop_tex, None).await?;
    let footprint = (discovered.footprint_x, discovered.footprint_y);
    let populated =
        read_cascade_summary(&device, &queue, &read_pipeline, &pop_tex, Some(footprint)).await?;

    host.source_mut().populated = false;
    let rem_id = submit_on_target(&mut host, &device, Some(&pop_id)).await?;
    let rem_tex = host
        .submitted_shadow_witness()
        .ok_or_else(|| JsValue::from_str("missing removed shadow witness"))?
        .clone();
    let removed =
        read_cascade_summary(&device, &queue, &read_pipeline, &rem_tex, Some(footprint)).await?;

    host.source_mut().populated = true;
    let rest_id = submit_on_target(&mut host, &device, Some(&pop_id)).await?;
    let rest_tex = host
        .submitted_shadow_witness()
        .ok_or_else(|| JsValue::from_str("missing restored shadow witness"))?
        .clone();
    let restored =
        read_cascade_summary(&device, &queue, &read_pipeline, &rest_tex, Some(footprint)).await?;

    // 2. Concurrent populated contribution with empty synthetic direct draw.
    let empty_scene = probe_scene(false, CullMode::Direct, false)?;
    let mut contrib_host = FrameHost::new(
        &caps,
        &queue,
        probe_config(),
        StillWorld::default(),
        ProbeSource {
            view,
            light: probe_light(),
            populated: false,
        },
        empty_scene,
        1.0,
    )
    .await
    .map_err(render_error)?;
    contrib_host
        .set_scene_contribution(Box::new(ProbeCasterContribution { pipeline: None }))
        .map_err(render_error)?;
    drop(submit_on_target(&mut contrib_host, &device, None).await?);
    let contrib_tex = contrib_host
        .submitted_shadow_witness()
        .ok_or_else(|| JsValue::from_str("missing contribution shadow witness"))?
        .clone();
    let contribution =
        read_cascade_summary(&device, &queue, &read_pipeline, &contrib_tex, None).await?;

    // 3. GPU-culled (Frustum) populated caster compared against Direct.
    let direct_scene = probe_scene(true, CullMode::Direct, true)?;
    let mut direct_host = FrameHost::new(
        &caps,
        &queue,
        probe_config(),
        StillWorld::default(),
        ProbeSource {
            view,
            light: probe_light(),
            populated: true,
        },
        direct_scene,
        1.0,
    )
    .await
    .map_err(render_error)?;
    drop(submit_on_target(&mut direct_host, &device, None).await?);
    let direct_tex = direct_host
        .submitted_shadow_witness()
        .ok_or_else(|| JsValue::from_str("missing direct shadow witness"))?
        .clone();
    let direct_discovered =
        read_cascade_summary(&device, &queue, &read_pipeline, &direct_tex, None).await?;
    let direct_footprint = (direct_discovered.footprint_x, direct_discovered.footprint_y);
    let direct = read_cascade_summary(
        &device,
        &queue,
        &read_pipeline,
        &direct_tex,
        Some(direct_footprint),
    )
    .await?;

    let culled_scene = probe_scene(true, CullMode::Frustum, true)?;
    let mut culled_host = FrameHost::new(
        &caps,
        &queue,
        probe_config(),
        StillWorld::default(),
        ProbeSource {
            view,
            light: probe_light(),
            populated: true,
        },
        culled_scene,
        1.0,
    )
    .await
    .map_err(render_error)?;
    drop(submit_on_target(&mut culled_host, &device, None).await?);
    let culled_tex = culled_host
        .submitted_shadow_witness()
        .ok_or_else(|| JsValue::from_str("missing culled shadow witness"))?
        .clone();
    let culled = read_cascade_summary(
        &device,
        &queue,
        &read_pipeline,
        &culled_tex,
        Some((direct.footprint_x, direct.footprint_y)),
    )
    .await?;

    Ok(serde_json::json!({
        "same_target_ids": {
            "populated": pop_id,
            "removed": rem_id,
            "restored": rest_id,
            "all_equal": pop_id == rem_id && pop_id == rest_id,
        },
        "footprint": [footprint.0, footprint.1],
        "populated": {
            "nonzero": populated.nonzero,
            "max_depth": populated.max_depth,
            "footprint_depth": populated.footprint_depth,
            "footprint_depth_bits": populated.footprint_depth_bits,
            "hash": populated.hash,
        },
        "removed": {
            "nonzero": removed.nonzero,
            "max_depth": removed.max_depth,
            "footprint_depth": removed.footprint_depth,
            "footprint_depth_bits": removed.footprint_depth_bits,
            "hash": removed.hash,
        },
        "restored": {
            "nonzero": restored.nonzero,
            "max_depth": restored.max_depth,
            "footprint_depth": restored.footprint_depth,
            "footprint_depth_bits": restored.footprint_depth_bits,
            "hash": restored.hash,
        },
        "contribution_with_empty_direct": {
            "nonzero": contribution.nonzero,
            "max_depth": contribution.max_depth,
            "footprint_depth": contribution.footprint_depth,
            "hash": contribution.hash,
        },
        "direct_mesh_route": {
            "nonzero": direct.nonzero,
            "max_depth": direct.max_depth,
            "footprint": [direct.footprint_x, direct.footprint_y],
            "footprint_depth": direct.footprint_depth,
            "footprint_depth_bits": direct.footprint_depth_bits,
            "hash": direct.hash,
        },
        "culled_mesh_route": {
            "nonzero": culled.nonzero,
            "max_depth": culled.max_depth,
            "footprint": [culled.footprint_x, culled.footprint_y],
            "footprint_depth": culled.footprint_depth,
            "footprint_depth_bits": culled.footprint_depth_bits,
            "hash": culled.hash,
        },
    })
    .to_string())
}
