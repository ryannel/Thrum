//! Browser-only proof (PLATFORM-RUNTIME-WEB WP3): a governed engine scene with a visible
//! receiver, placement and impostor casters and a terrain ridge, run through full, partial,
//! zero, restored, terrain-shaded and restored cases on hardware WebGPU without draining
//! between cases, then a second host whose Sun shadow pass is omitted. Returns every
//! published sample and the engine's admission trace, including governor observations.
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};
use thrum_app::sky::StillWorld;
use thrum_render::{
    abi::InstanceRecord,
    capabilities::{DeviceCapabilities, DeviceProfile, DeviceRecipe, OpenedDevice},
    contribution::{
        ContributionFrame, ContributionPasses, SceneContribution, SceneSurface,
        SecondaryShadowCascade, ShadowBounds,
    },
    extract::{ExtractReport, RenderExtractor, SourceTick},
    governor::{DisplayRecord, ThermalState},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{
        CullMode, FrameLighting, SyntheticLight, SyntheticMeshChoice, SyntheticMeshes,
        SyntheticScene, SyntheticView,
    },
};
use wasm_bindgen::prelude::*;

const EXTENT: [u32; 2] = [640, 360];
/// Placement boxes (slots 0..3) and the terrain ridge (slot 3).
const BOXES: [([f32; 3], [f32; 3]); 4] = [
    ([-3.0, 1.0, -2.0], [1.0, 1.0, 1.0]),
    ([0.0, 1.0, -4.0], [1.0, 1.0, 1.0]),
    ([3.0, 1.0, -2.0], [1.0, 1.0, 1.0]),
    ([0.0, 3.0, -16.0], [20.0, 3.0, 1.5]),
];
const RIDGE: usize = 3;
const HIGH_SUN: [f32; 3] = [0.35, 1.0, -0.5];
const LOW_SUN: [f32; 3] = [0.0, 0.12, -1.0];

fn render_error(error: impl std::fmt::Debug) -> JsValue {
    JsValue::from_str(&format!("{error:?}"))
}

fn direction(v: [f32; 3]) -> [f32; 3] {
    glam::Vec3::from_array(v).normalize().to_array()
}

/// Wait for the next display callback, as the game's own loop does.
async fn next_frame() -> Result<f64, JsValue> {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            drop(window.request_animation_frame(&resolve));
        } else {
            drop(resolve.call0(&JsValue::UNDEFINED));
        }
    });
    let stamp = wasm_bindgen_futures::JsFuture::from(promise).await?;
    Ok(stamp.as_f64().unwrap_or_default())
}

/// Where the alpha-cut impostor (understory) cards stand, if they cast.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cards {
    Off,
    /// Beside the placements, near the camera.
    Near,
    /// In view, 60 m beyond the placements.
    Distant,
}

impl Cards {
    fn bounds(self) -> Option<ShadowBounds> {
        match self {
            Self::Off => None,
            Self::Near => ShadowBounds::new([-6.4, 0.0, 1.0], [6.4, 2.6, 1.0]),
            Self::Distant => ShadowBounds::new([-6.4, 0.0, -60.0], [6.4, 2.6, -60.0]),
        }
    }

    fn instances(self) -> std::ops::Range<u32> {
        match self {
            Self::Off => 0..0,
            Self::Near => 0..CARDS,
            Self::Distant => CARDS..2 * CARDS,
        }
    }
}

/// What the current case casts and where the Sun is.
#[derive(Clone, Copy)]
struct Case {
    placement: bool,
    understory: Cards,
    ridge: bool,
    sun: [f32; 3],
}

fn case(name: &str) -> Option<Case> {
    let full = Case {
        placement: true,
        understory: Cards::Near,
        ridge: true,
        sun: HIGH_SUN,
    };
    Some(match name {
        "warm" | "full" | "restored" | "unshaded" | "omitted" => full,
        "partial" => Case {
            understory: Cards::Off,
            ..full
        },
        "zero" => Case {
            placement: false,
            understory: Cards::Off,
            ridge: false,
            ..full
        },
        // Contribution-only casters, culled per Sun layer as cooked foliage is.
        "understory" => Case {
            placement: false,
            ridge: false,
            ..full
        },
        "distant" => Case {
            placement: false,
            ridge: false,
            understory: Cards::Distant,
            ..full
        },
        "shade" => Case {
            sun: LOW_SUN,
            ..full
        },
        _ => return None,
    })
}

struct ProofSource {
    view: SyntheticView,
    case: Case,
}

impl SceneSource<SourceTick> for ProofSource {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            for (slot, (position, _)) in BOXES.iter().enumerate() {
                let on = if slot == RIDGE {
                    self.case.ridge
                } else {
                    self.case.placement
                };
                if on {
                    let slot = u32::try_from(slot).expect("four proof slots");
                    sink.push(slot, 1, u128::from(slot) + 1, position.map(f64::from), 1);
                }
            }
        })
    }

    fn frame(
        &self,
        _source: SourceTick,
        _alpha: f32,
        _extent: [u32; 2],
        _lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: self.view,
            lighting: FrameLighting::Diagnostic(SyntheticLight {
                direction_to_light: direction(self.case.sun),
                irradiance: [1.0; 3],
            }),
        })
    }
}

fn proof_view() -> Result<SyntheticView, JsValue> {
    Ok(SyntheticView::perspective(
        [0.0, 6.0, 14.0],
        [0.0, 0.0, -4.0],
        [0.0, 1.0, 0.0],
        1.0,
        EXTENT[0] as f32 / EXTENT[1] as f32,
        0.1,
        200.0,
    )
    .map_err(render_error)?
    .with_reconstruction(true))
}

fn proof_scene(sun_shadows: bool, culled: bool) -> Result<SyntheticScene, JsValue> {
    let mut scene = SyntheticScene::grid(1).map_err(render_error)?;
    scene.view = proof_view()?;
    scene.sun_shadows = sun_shadows;
    if culled {
        // The shipped valley route: GPU frustum compaction and indirect caster draws.
        scene.camera_culling = CullMode::Frustum;
        // The scene shares its mesh set by `Arc`; browser GPU handles are single-threaded.
        #[cfg_attr(
            target_arch = "wasm32",
            expect(
                clippy::arc_with_non_send_sync,
                reason = "the scene's field type is an Arc"
            )
        )]
        let meshes = Arc::new(SyntheticMeshes {
            updates: None,
            meshes: Vec::new(),
            slots: vec![SyntheticMeshChoice::Cube; BOXES.len()],
        });
        scene.meshes = Some(meshes);
    }
    scene.instances = BOXES
        .iter()
        .enumerate()
        .map(|(slot, (position, scale))| {
            let mut record =
                InstanceRecord::identity(u32::try_from(slot).expect("four proof slots"), 1);
            for axis in 0..3 {
                record.current[axis][axis] = scale[axis];
                record.normal[axis][axis] = scale[axis].recip();
                record.current[3][axis] = position[axis];
            }
            record.previous = record.current;
            record
        })
        .collect();
    Ok(scene)
}

const GROUND_VERTEX: &str = r"
@vertex fn wp3_ground_vertex(@builtin(vertex_index) i: u32) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(vec2(-40.,-40.), vec2(40.,-40.), vec2(40.,40.),
        vec2(-40.,-40.), vec2(40.,40.), vec2(-40.,40.));
    let c = corners[i];
    let world = vec4(c.x, 0., c.y - 10., 1.);
    var o: VertexOutput;
    o.position = view.view_proj * world;
    o.current_clip = view.unjittered_view_proj * world;
    o.world_position = world.xyz;
    o.normal = vec3(0., 1., 0.);
    o.uv = c * 0.05;
    o.material = 0u;
    o.clip_delta = vec4(0.);
    o.history_valid = 0u;
    return o;
}";

const CARDS_WGSL: &str = r"
struct ShadowView { light_view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> view: ShadowView;
struct CardOut { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn card_vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) card: u32) -> CardOut {
    var q = array<vec2<f32>, 6>(vec2(0.,0.), vec2(1.,0.), vec2(1.,1.), vec2(0.,0.), vec2(1.,1.), vec2(0.,1.));
    let uv = q[i];
    let x = -5.0 + f32(card % 4u) * 3.3333;
    let z = select(1.0, -60.0, card >= 4u);
    let world = vec3(x + (uv.x - 0.5) * 2.4, uv.y * 2.6, z);
    var o: CardOut;
    o.position = view.light_view_proj * vec4(world, 1.0);
    o.uv = uv;
    return o;
}
// Alpha-cut impostor card: only the disc casts.
@fragment fn card_fragment(card: CardOut) {
    if length(card.uv - vec2(0.5)) > 0.5 { discard; }
}";

const CARDS: u32 = 4;

/// The visible ground receiver and the alpha-cut impostor (understory) casters,
/// which it culls to each exact Sun layer as cooked foliage and impostors do.
struct ProofContribution {
    understory: Rc<Cell<Cards>>,
    drew: Cell<bool>,
    ground: Option<wgpu::RenderPipeline>,
    cards: Option<wgpu::RenderPipeline>,
}

impl SceneContribution for ProofContribution {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: false,
            compute: false,
        }
    }

    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        let device = surface.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wp3 ground receiver"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{}\n{GROUND_VERTEX}", surface.shader_source).into(),
            ),
        });
        let targets = surface.color_formats.map(|format| Some(format.into()));
        self.ground = Some(device.render(&wgpu::RenderPipelineDescriptor {
            label: Some("wp3 ground receiver"),
            layout: Some(surface.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("wp3_ground_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(surface.fragment_entry),
                targets: &targets,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        }));
        self.cards = surface.shadow.map(|shadow| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("wp3 impostor casters"),
                source: wgpu::ShaderSource::Wgsl(CARDS_WGSL.into()),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("wp3 impostor casters"),
                bind_group_layouts: &[Some(shadow.view_layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("wp3 impostor casters"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("card_vertex"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("card_fragment"),
                    targets: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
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
            })
        });
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(ground) = &self.ground {
            pass.set_pipeline(ground);
            pass.draw(0..6, 0..1);
        }
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        self.cards.as_ref().and(self.understory.get().bounds())
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        let cards = self.understory.get();
        if let (Cards::Near | Cards::Distant, Some(pipeline)) = (cards, &self.cards) {
            pass.set_pipeline(pipeline);
            pass.draw(0..6, cards.instances());
        }
    }

    fn draw_main_shadow(&self, cascade: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        let drew = self
            .shadow_bounds()
            .is_some_and(|bounds| cascade.overlaps(bounds));
        self.drew.set(drew);
        if drew {
            self.draw_shadow(pass);
        }
    }

    fn main_shadow_drew(&self) -> bool {
        self.drew.get()
    }
}

fn sample_json(case: &str, sample: &thrum_render::runtime::FrameSample) -> Value {
    let timings = sample.gpu_pass_ns.as_ref();
    json!({
        "case": case,
        "submission": sample.submission_order,
        "measured": timings.is_some(),
        "fault": sample.timing_fault,
        "passes": timings.map(|t| t.passes().iter()
            .map(|p| json!([p.name.as_ref(), p.nanoseconds.to_string()])).collect::<Vec<_>>()),
        "cleared": timings.map(|t| t.cleared_passes().iter()
            .map(AsRef::<str>::as_ref).collect::<Vec<_>>()),
    })
}

struct Run {
    submitted: Vec<Value>,
    published: Vec<Value>,
    callbacks: u32,
}

/// Run one host through `cases`, `frames` callbacks each, then drain.
async fn run_cases(
    host: &mut FrameHost<StillWorld, ProofSource>,
    device: &wgpu::Device,
    understory: &Cell<Cards>,
    cases: &[&str],
    frames: u32,
) -> Result<Run, JsValue> {
    let mut run = Run {
        submitted: Vec::new(),
        published: Vec::new(),
        callbacks: 0,
    };
    // Samples are attributed to the case of their submission, not their arrival.
    let mut case_of = std::collections::BTreeMap::<u64, String>::new();
    let mut origin = None;
    let collect = |host: &mut FrameHost<StillWorld, ProofSource>,
                   case_of: &std::collections::BTreeMap<u64, String>,
                   run: &mut Run|
     -> Result<(), JsValue> {
        while let Some(sample) = host.poll_completed().map_err(render_error)? {
            let case = case_of
                .get(&sample.submission_order)
                .map_or("unknown", String::as_str);
            run.published.push(sample_json(case, &sample));
        }
        Ok(())
    };
    for name in cases {
        let control = case(name).ok_or_else(|| JsValue::from_str("unknown case"))?;
        host.source_mut().case = control;
        understory.set(control.understory);
        for _ in 0..frames {
            let stamp = next_frame().await?;
            run.callbacks += 1;
            let start = *origin.get_or_insert(stamp);
            let _ = device.poll(wgpu::PollType::Poll);
            collect(host, &case_of, &mut run)?;
            let now = Duration::from_secs_f64((stamp - start).max(0.0) / 1000.0);
            let advanced = host.advance(now).map_err(render_error)?;
            if advanced.can_acquire_serial() {
                let encoded = advanced.encode_scene().map_err(render_error)?;
                if encoded.submit(None).map_err(render_error)?.submitted
                    && let Some(order) = host.last_submission()
                {
                    case_of.insert(order, (*name).to_owned());
                    run.submitted.push(json!([name, order]));
                }
            } else {
                advanced.submit(None).map_err(render_error)?;
            }
        }
    }
    for _ in 0..600 {
        let _ = device.poll(wgpu::PollType::Poll);
        collect(host, &case_of, &mut run)?;
        if host.pending_frames() == 0 {
            break;
        }
        next_frame().await?;
    }
    Ok(run)
}

async fn proof_host(
    capabilities: &DeviceCapabilities,
    queue: &wgpu::Queue,
    (sun_shadows, culled): (bool, bool),
    understory: Rc<Cell<Cards>>,
) -> Result<FrameHost<StillWorld, ProofSource>, JsValue> {
    let mut host = FrameHost::new(
        capabilities,
        queue,
        FrameConfig {
            render_extent: EXTENT,
            surface: Some(SurfaceProfile {
                format: wgpu::TextureFormat::Bgra8Unorm,
                extent: EXTENT,
            }),
        },
        StillWorld::default(),
        ProofSource {
            view: proof_view()?,
            case: case("full").expect("full case"),
        },
        proof_scene(sun_shadows, culled)?,
        1.0,
    )
    .await
    .map_err(render_error)?;
    host.set_scene_contribution(Box::new(ProofContribution {
        understory,
        drew: Cell::new(false),
        ground: None,
        cards: None,
    }))
    .map_err(render_error)?;
    host.set_timing_requested(true);
    Ok(host)
}

fn host_json(host: &mut FrameHost<StillWorld, ProofSource>, governed: bool, run: &Run) -> Value {
    let (events, dropped) = host.take_admission_trace().unwrap_or_default();
    json!({
        "governed": governed,
        "callbacks": run.callbacks,
        "submitted": run.submitted,
        "published": run.published,
        "stats": format!("{:?}", host.timing_stats()),
        "dropped": dropped,
        "trace": events.into_iter().map(super::admission::event).collect::<Vec<_>>(),
    })
}

/// Run the WP3 Chrome proof: `cases` (comma-separated: full, partial, zero, restored,
/// shade, unshaded, understory, distant, warm) on a Sun-shadowed host with direct caster draws,
/// `omitted_cases` on a host prepared without Sun shadows and `culled_cases` on a Sun-shadowed
/// host with GPU-culled caster draws, `frames` display callbacks per case. Returns JSON.
///
/// # Errors
/// Returns device, preparation, encoding or polling failures.
#[wasm_bindgen]
pub async fn run_shadow_feedback_proof(
    cases: String,
    omitted_cases: String,
    culled_cases: String,
    frames: u32,
) -> Result<String, JsValue> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = DeviceRecipe {
        profile: DeviceProfile::Portable,
        ..Default::default()
    }
    .open(&instance, None)
    .await
    .map_err(render_error)?;
    let timestamps = capabilities
        .features()
        .contains(wgpu::Features::TIMESTAMP_QUERY);
    let display = DisplayRecord {
        interval: Duration::from_secs_f64(1.0 / 60.0),
        thermal: ThermalState::Nominal,
    };
    let mut hosts = Vec::new();
    for (route, sun_shadows, culled, list) in [
        ("direct", true, false, &cases),
        ("omitted", false, false, &omitted_cases),
        ("culled", true, true, &culled_cases),
    ] {
        let cases: Vec<&str> = list.split(',').filter(|c| !c.is_empty()).collect();
        if cases.is_empty() {
            continue;
        }
        let understory = Rc::new(Cell::new(Cards::Near));
        let mut host = proof_host(
            &capabilities,
            &queue,
            (sun_shadows, culled),
            Rc::clone(&understory),
        )
        .await?;
        let governed = host.enable_governor(display);
        host.trace_admission(40_000);
        let run = run_cases(&mut host, &device, &understory, &cases, frames).await?;
        let mut record = host_json(&mut host, governed, &run);
        record["sun_shadows"] = json!(sun_shadows);
        record["route"] = json!(route);
        record["cases"] = json!(cases);
        hosts.push(record);
    }
    Ok(json!({
        "timestamps": timestamps,
        "adapter": capabilities.adapter().name,
        "backend": format!("{:?}", capabilities.adapter().backend),
        "settings": {
            "extent": EXTENT,
            "frames_per_case": frames,
            "high_sun": direction(HIGH_SUN),
            "low_sun": direction(LOW_SUN),
            "profiler": false,
            "display_interval_ms": 1000.0 / 60.0,
        },
        "hosts": hosts,
    })
    .to_string())
}
