//! Browser-only reproducer (PLATFORM-RUNTIME-WEB WP3): timestamped frames of a Sun-shadowed
//! probe scene whose caster set changes between populated and empty, with the governor
//! active, traced by the engine's admission trace on hardware WebGPU.
use serde_json::json;
use std::time::Duration;
use thrum_app::sky::StillWorld;
use thrum_render::{
    abi::InstanceRecord,
    capabilities::{DeviceProfile, DeviceRecipe, OpenedDevice},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    governor::{DisplayRecord, ThermalState},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, SyntheticLight, SyntheticScene, SyntheticView},
};
use wasm_bindgen::prelude::*;

const EXTENT: [u32; 2] = [64, 64];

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

fn probe_scene(populated: bool) -> Result<SyntheticScene, JsValue> {
    let mut scene = SyntheticScene::grid(1).map_err(render_error)?;
    scene.view = SyntheticView::perspective(
        [0.0, 3.0, 6.0],
        [0.0, 1.0, -6.0],
        [0.0, 1.0, 0.0],
        1.0,
        1.0,
        0.1,
        200.0,
    )
    .map_err(render_error)?
    .with_reconstruction(true);
    scene.sun_shadows = true;
    if populated {
        let mut record = InstanceRecord::identity(0, 1);
        record.current[3][1] = 2.0;
        record.current[3][2] = -6.0;
        record.previous = record.current;
        scene.instances[0] = record;
    } else {
        scene.instances[0].deactivate();
    }
    Ok(scene)
}

/// Run `frames` timestamped frames per phase of `phases` (a comma-separated list of
/// `populated` and `empty`) and return the admission trace, timing totals and governor
/// observations as JSON. The scene is prepared populated or empty per `start`.
///
/// # Errors
/// Returns device, preparation, encoding or polling failures.
#[wasm_bindgen]
pub async fn run_shadow_timing_probe(
    start: String,
    phases: String,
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
    let populated = start == "populated";
    let scene = probe_scene(populated)?;
    let view = scene.view;
    let mut host = FrameHost::new(
        &capabilities,
        &queue,
        FrameConfig {
            render_extent: EXTENT,
            surface: Some(SurfaceProfile {
                format: wgpu::TextureFormat::Bgra8Unorm,
                extent: EXTENT,
            }),
        },
        StillWorld::default(),
        ProbeSource {
            view,
            light: SyntheticLight {
                direction_to_light: glam::Vec3::new(0.3, 1.0, 0.25).normalize().to_array(),
                irradiance: [1.0; 3],
            },
            populated,
        },
        scene,
        1.0,
    )
    .await
    .map_err(render_error)?;
    host.set_timing_requested(true);
    let governed = host.enable_governor(DisplayRecord {
        interval: Duration::from_secs_f64(1.0 / 60.0),
        thermal: ThermalState::Nominal,
    });
    host.trace_admission(20_000);
    let mut published = Vec::new();
    let mut tick = Duration::ZERO;
    for phase in phases.split(',') {
        host.source_mut().populated = phase == "populated";
        let mut submitted = 0;
        let mut spins = 0;
        while submitted < frames && spins < 20 * frames {
            spins += 1;
            let _ = device.poll(wgpu::PollType::Poll);
            while let Some(sample) = host.poll_completed().map_err(render_error)? {
                published.push(json!({
                    "phase": phase,
                    "submission": sample.submission_order,
                    "measured": sample.gpu_pass_ns.is_some(),
                    "fault": sample.timing_fault,
                    "passes": sample.gpu_pass_ns.as_ref().map(|t| t.passes().iter()
                        .map(|p| json!([p.name.as_ref(), p.nanoseconds])).collect::<Vec<_>>()),
                }));
            }
            tick += Duration::from_millis(16);
            let advanced = host.advance(tick).map_err(render_error)?;
            if advanced.can_acquire_serial() {
                let encoded = advanced.encode_scene().map_err(render_error)?;
                if encoded.submit(None).map_err(render_error)?.submitted {
                    submitted += 1;
                }
            } else {
                advanced.submit(None).map_err(render_error)?;
            }
            yield_tick().await?;
        }
    }
    for _ in 0..200 {
        let _ = device.poll(wgpu::PollType::Poll);
        while let Some(sample) = host.poll_completed().map_err(render_error)? {
            published.push(json!({
                "phase": "drain",
                "submission": sample.submission_order,
                "measured": sample.gpu_pass_ns.is_some(),
                "fault": sample.timing_fault,
            }));
        }
        if host.pending_frames() == 0 {
            break;
        }
        yield_tick().await?;
    }
    let (events, dropped) = host.take_admission_trace().unwrap_or_default();
    let stats = host.timing_stats();
    Ok(json!({
        "timestamps": timestamps,
        "governed": governed,
        "adapter": capabilities.adapter().name,
        "published": published,
        "stats": format!("{stats:?}"),
        "dropped": dropped,
        "trace": events.into_iter().map(super::admission::event).collect::<Vec<_>>(),
    })
    .to_string())
}
