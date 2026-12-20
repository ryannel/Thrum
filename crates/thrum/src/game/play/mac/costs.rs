//! `--thrum-costs FILE`: the cost record of RENDER-2D's sprite essentials through the SDK. It
//! draws the launched scene offscreen on Metal at `--thrum-shot-size` (1920x1080 by default) at
//! fixed times two pictures a tick, one that carries a new tick and one between ticks, waiting
//! for each to retire so no picture's CPU time overlaps another's. After `WARM` ticks it records
//! `TICKS` more: every picture's row (`play/costs.rs`), the world's digest at the 120th and the
//! last, the sprites the scene's limit refused, the compiled passes and, in a build with the
//! `creation-counters` feature, the GPU objects created after the warm pictures.

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::Hosted;

type Failure = Box<dyn std::error::Error>;

/// Ticks drawn before the record starts.
const WARM: u64 = 60;
/// Ticks recorded.
const TICKS: u64 = 240;

/// Draw the picture at `index` half-ticks and keep every frame that completes.
fn picture(
    offscreen: &mut Offscreen<Hosted>,
    index: u64,
    rate: u64,
    rows: &mut Vec<serde_json::Value>,
) -> Result<u64, Failure> {
    let now = Duration::from_nanos(index * 1_000_000_000 / (2 * rate));
    let report = offscreen.step_at(now)?;
    if !report.submitted {
        return Err(format!("picture {index} did not submit: {report:?}").into());
    }
    let started = Instant::now();
    while offscreen.pending_frames() != 0 {
        if let Some(sample) = offscreen.completed()? {
            rows.push(super::super::costs::row(&sample));
        } else {
            if started.elapsed() > Duration::from_secs(10) {
                return Err("a picture's GPU slot did not retire".into());
            }
            std::thread::sleep(Duration::from_micros(100));
        }
    }
    while let Some(sample) = offscreen.completed()? {
        rows.push(super::super::costs::row(&sample));
    }
    Ok(report.tick)
}

#[cfg(feature = "creation-counters")]
fn resources(offscreen: &Offscreen<Hosted>, device: &wgpu::Device) -> serde_json::Value {
    use thrum_render::runtime::CreationPhase;
    let report = offscreen.host().creation_report();
    let play = report.phase(CreationPhase::Play);
    let hal = device.get_internal_counters().hal;
    serde_json::json!({
        "renderer": {
            "instrumentation": format!("{:?}", report.instrumentation),
            "frames": report.frames,
            "pipelines": report.named_pipelines,
            "play_pipeline_events": report.pipeline_events(CreationPhase::Play),
            "violations": report.violations,
            "play": {"render_pipelines": play.render_pipelines, "compute_pipelines": play.compute_pipelines,
                     "shader_modules": play.shader_modules, "textures": play.textures,
                     "texture_views": play.texture_views, "bind_groups": play.bind_groups,
                     "samplers": play.samplers, "query_sets": play.query_sets},
        },
        "live": {
            "buffers": hal.buffers.read(), "textures": hal.textures.read(),
            "texture_views": hal.texture_views.read(), "bind_groups": hal.bind_groups.read(),
            "bind_group_layouts": hal.bind_group_layouts.read(), "buffer_memory": hal.buffer_memory.read(),
            "render_pipelines": hal.render_pipelines.read(),
            "compute_pipelines": hal.compute_pipelines.read(),
            "pipeline_layouts": hal.pipeline_layouts.read(), "samplers": hal.samplers.read(),
            "shader_modules": hal.shader_modules.read(), "query_sets": hal.query_sets.read(),
        },
    })
}

#[cfg(not(feature = "creation-counters"))]
fn resources(_: &Offscreen<Hosted>, _: &wgpu::Device) -> serde_json::Value {
    serde_json::json!({"renderer": {"instrumentation": "NotCounted: build without creation-counters"}})
}

pub(super) fn record(hosted: Hosted, output: &Path, extent: [u32; 2]) -> Result<(), Failure> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let rate = u64::from(hosted.rate());
    let mut offscreen = Offscreen::new(hosted, &device, &capabilities, &queue, extent)?;
    offscreen.set_timing_requested(true);
    let mut warm = Vec::new();
    for index in 1..=2 * WARM {
        picture(&mut offscreen, index, rate, &mut warm)?;
    }
    let settled = resources(&offscreen, &device);
    let start = offscreen.host().world().digest();
    let mut rows = Vec::with_capacity(usize::try_from(2 * TICKS)?);
    let mut digests = serde_json::Map::new();
    for index in 2 * WARM + 1..=2 * (WARM + TICKS) {
        let tick = picture(&mut offscreen, index, rate, &mut rows)?;
        let counted = tick.saturating_sub(WARM);
        if index % 2 == 0 && (counted == 120 || counted == TICKS) {
            digests.insert(
                counted.to_string(),
                serde_json::json!({"tick": tick, "digest": format!("{:016x}", offscreen.host().world().digest())}),
            );
        }
    }
    let record = serde_json::json!({
        "target": "mac-metal",
        "adapter": format!("{:?}", capabilities.adapter()),
        "extent": extent,
        "rate": rate,
        "warm_ticks": WARM,
        "ticks": TICKS,
        "passes": offscreen.scene_pass_names()?,
        "start_digest": format!("{start:016x}"),
        "digests": digests,
        "dropped_drawn": offscreen.host().source().dropped_drawn(),
        "resources": {"settled": settled, "finished": resources(&offscreen, &device)},
        "samples": rows,
    });
    fs::write(output, serde_json::to_vec_pretty(&record)?)?;
    Ok(())
}
