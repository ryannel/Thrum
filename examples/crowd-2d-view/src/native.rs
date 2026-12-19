use std::{
    env,
    fs::{self, File},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use crowd_2d_view::{Arm, CrowdView, proof};
use serde_json::json;
use thrum_app::{
    InlineWorld,
    capture_writer::{ImageWriter, SpoolEncoding},
    offscreen::Offscreen,
};
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    runtime::CaptureLimits,
};

mod band;

type Failure = Box<dyn std::error::Error>;

pub(super) fn proof() -> Result<(), Failure> {
    let [action, count, width, height, view, output]: [String; 6] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "expected ACTION COUNT WIDTH HEIGHT whole|close OUTPUT")?;
    let count = count.parse()?;
    let extent = [width.parse()?, height.parse()?];
    let output = Path::new(&output);
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    if capabilities.adapter().backend != wgpu::Backend::Metal {
        return Err("Crowd requires a Metal adapter".into());
    }
    let game = CrowdView::new(count, view == "close")?;
    if matches!(action.as_str(), "fixed" | "realtime") {
        let mut runtime = Offscreen::new(game, &device, &capabilities, &queue, extent)?;
        return capture(&mut runtime, &action, output);
    }
    if action == "band" {
        return band::record(&device, &queue, &capabilities, output);
    }
    if let Some(arm) = action.strip_prefix("essentials-") {
        let arm = Arm::parse(arm).ok_or("expected essentials-plain, -dressed or -drawn")?;
        let game = game.exact_steps().two_pictures_per_tick().with_arm(arm);
        return essentials(game, count, &device, &capabilities, &queue, extent, output);
    }
    let costs = match action.as_str() {
        "crowd" => false,
        "crowd-costs" => true,
        _ => return Err(format!("unknown Crowd action {action}").into()),
    };
    let run_id = env::var("THRUM_CROWD_RUN_ID")?;
    let mut runtime = Offscreen::new(game.exact_steps(), &device, &capabilities, &queue, extent)?;
    runtime.set_timing_requested(costs);
    let passes = proof::passes(runtime.host())?;
    let ticks = if costs {
        240
    } else if count == 10_000 {
        36_000
    } else {
        3600
    };
    let mut publications = Vec::with_capacity(ticks);
    let mut samples = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let report = runtime.step()?;
        if !report.submitted {
            return Err(format!("missing submission at tick {}", report.tick).into());
        }
        let digest = !costs || report.tick.is_multiple_of(120);
        let mut publication = proof::publication(runtime.host(), digest);
        publication["run_id"] = json!(run_id);
        publication["submission"] = json!(runtime.last_submission());
        publications.push(publication);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(sample) = runtime.completed()? {
                let mut sample = proof::sample(&sample);
                sample["run_id"] = json!(run_id);
                samples.push(sample);
                break;
            }
            if Instant::now() >= deadline {
                return Err(format!("tick {} did not retire", report.tick).into());
            }
            thread::sleep(Duration::from_micros(200));
        }
    }
    fs::write(
        output,
        serde_json::to_vec(&json!({
            "workload": "retained Crowd", "target": "mac-metal", "count": count, "extent": extent,
            "run_id": run_id, "passes": passes, "adapter": format!("{:?}", capabilities.adapter()),
            "recipe": format!("{:?}", capabilities.recipe()), "features": format!("{:?}", device.features()), "publications": publications, "samples": samples,
        }))?,
    )?;
    Ok(())
}

fn capture(runtime: &mut Offscreen<CrowdView>, mode: &str, output: &Path) -> Result<(), Failure> {
    fs::create_dir_all(output)?;
    let realtime = mode == "realtime";
    let writer = ImageWriter::start_with_frame_limit(
        File::create(output.join("frames.spool"))?,
        24,
        4 * 1024 * 1024 * 1024,
        SpoolEncoding::ZstdDelta,
        1600,
    )?;
    runtime.set_timing_requested(false);
    if !realtime {
        // Select the same held motion phase for both viewpoints.
        runtime.step_at(Duration::ZERO)?;
        for tick in 1..=360 {
            runtime.step_at(Duration::from_nanos(tick * 16_666_667))?;
        }
        runtime.host_mut().world_mut().pause()?;
        while runtime.pending_frames() > 0 {
            runtime.completed()?;
            thread::sleep(Duration::from_micros(200));
        }
    }
    runtime.enable_capture_with_limits(
        1,
        CaptureLimits {
            staging_slots: if realtime { 6 } else { 1 },
            cpu_buffers: if realtime { 24 } else { 2 },
            byte_allowance: 512 * 1024 * 1024,
        },
    )?;
    let start = Instant::now();
    let mut frames = Vec::new();
    let mut opportunities = Vec::new();
    let mut rejected = 0;
    let interval = Duration::from_nanos(16_666_667);
    let opportunities_count = if realtime { 1321 } else { 1 };
    for index in 0..opportunities_count {
        let target = start + interval * index;
        while Instant::now() < target
            || runtime
                .capture_usage()
                .is_some_and(|(gpu, cpu)| gpu >= 5 || cpu >= 22)
        {
            drain(runtime, &writer, &mut frames, &mut rejected)?;
            thread::sleep(Duration::from_micros(350));
            if start.elapsed() > Duration::from_secs(90) {
                return Err("capture admission deadline".into());
            }
        }
        let now = start.elapsed();
        let report = if realtime {
            runtime.step_at(now)?
        } else {
            runtime.step_at(Duration::from_nanos(360 * 16_666_667))?
        };
        opportunities.push(json!({"request_ns": now.as_nanos(), "submitted": report.submitted,
            "submission": report.submitted.then(|| runtime.last_submission()).flatten(), "tick": report.tick,
            "overload": report.overload}));
        drain(runtime, &writer, &mut frames, &mut rejected)?;
    }
    let expected = opportunities
        .iter()
        .filter(|row| row["submitted"] == true)
        .count();
    let deadline = Instant::now() + Duration::from_secs(15);
    while frames.len() < expected && Instant::now() < deadline {
        drain(runtime, &writer, &mut frames, &mut rejected)?;
        thread::sleep(Duration::from_millis(1));
    }
    let writer = writer.finish(Duration::from_secs(30))?;
    let omitted = runtime.omissions();
    let hashes = writer.frame_hashes;
    fs::write(
        output.join("runtime.json"),
        serde_json::to_vec(&json!({
            "target": "mac-metal", "workload": "retained Crowd", "mode": mode,
            "clock": "monotonic elapsed host time", "encoding": "ZstdDelta",
            "images": frames, "hashes": hashes, "opportunities": opportunities, "omissions": omitted,
            "writer_omissions": rejected, "expected": expected,
        }))?,
    )?;
    if expected == 0
        || frames.len() != expected
        || hashes.len() != expected
        || omitted != 0
        || rejected != 0
    {
        return Err("not every submitted image was retained".into());
    }
    Ok(())
}

fn drain(
    runtime: &mut Offscreen<CrowdView>,
    writer: &ImageWriter,
    frames: &mut Vec<serde_json::Value>,
    rejected: &mut usize,
) -> Result<(), Failure> {
    while runtime.completed()?.is_some() {}
    while let Some(image) = writer.recycled() {
        runtime.recycle(image);
    }
    while let Some(image) = runtime.image()? {
        frames.push(proof::image_sample(&image));
        if let Some(image) = writer.submit(image) {
            *rejected += 1;
            runtime.recycle(image);
        }
    }
    Ok(())
}

/// One take of an arm of the sprite essentials' cost record: 240 replay ticks,
/// each drawn by a picture that carries the tick and one between ticks.
fn essentials(
    game: CrowdView,
    count: u32,
    device: &wgpu::Device,
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
    queue: &wgpu::Queue,
    extent: [u32; 2],
    output: &Path,
) -> Result<(), Failure> {
    const TICKS: u64 = 240;
    const SETTLED: usize = 20;
    let run_id = env::var("THRUM_CROWD_RUN_ID")?;
    let mut runtime = Offscreen::new(game, device, capabilities, queue, extent)?;
    runtime.set_timing_requested(true);
    let passes = proof::passes(runtime.host())?;
    let mut publications = Vec::new();
    let mut samples = Vec::new();
    let mut settled = None;
    let mut tick = 0;
    while tick < TICKS || publications.len() % 2 == 1 {
        let report = runtime.step()?;
        if !report.submitted {
            return Err(format!("missing submission at tick {}", report.tick).into());
        }
        let new_tick = report.tick != tick;
        tick = report.tick;
        let mut publication = proof::publication(runtime.host(), new_tick && tick % 120 == 0);
        publication["run_id"] = json!(run_id);
        publication["new_tick"] = json!(new_tick);
        publication["submission"] = json!(runtime.last_submission());
        publications.push(publication);
        samples.push(retire(&mut runtime, tick, &run_id)?);
        if publications.len() == SETTLED {
            settled = Some(resources(&runtime, device));
        }
    }
    let settled = settled.ok_or("the take ended before its first pictures settled")?;
    let finished = resources(&runtime, device);
    fs::write(
        output,
        serde_json::to_vec(&json!({
            "workload": "retained Crowd", "target": "mac-metal", "count": count,
            "extent": extent, "run_id": run_id, "passes": passes,
            "adapter": format!("{:?}", capabilities.adapter()), "recipe": format!("{:?}", capabilities.recipe()),
            "publications": publications, "samples": samples,
            "resources": {"settled_after_pictures": SETTLED, "settled": settled, "finished": finished},
        }))?,
    )?;
    Ok(())
}

fn retire(
    runtime: &mut Offscreen<CrowdView>,
    tick: u64,
    run_id: &str,
) -> Result<serde_json::Value, Failure> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(sample) = runtime.completed()? {
            let mut sample = proof::sample(&sample);
            sample["run_id"] = json!(run_id);
            return Ok(sample);
        }
        if Instant::now() >= deadline {
            return Err(format!("tick {tick} did not retire").into());
        }
        thread::sleep(Duration::from_micros(200));
    }
}

/// Live GPU objects on the device, read with every submission retired, and the
/// renderer's own count of pipelines and play-time creations.
fn resources(runtime: &Offscreen<CrowdView>, device: &wgpu::Device) -> serde_json::Value {
    let hal = device.get_internal_counters().hal;
    json!({
        "renderer": creations(runtime.host()),
        "live": {
            "buffers": hal.buffers.read(), "textures": hal.textures.read(),
            "texture_views": hal.texture_views.read(), "bind_groups": hal.bind_groups.read(),
            "bind_group_layouts": hal.bind_group_layouts.read(),
            "render_pipelines": hal.render_pipelines.read(),
            "compute_pipelines": hal.compute_pipelines.read(),
            "pipeline_layouts": hal.pipeline_layouts.read(), "samplers": hal.samplers.read(),
            "shader_modules": hal.shader_modules.read(), "query_sets": hal.query_sets.read(),
            "buffer_memory": hal.buffer_memory.read(), "texture_memory": hal.texture_memory.read(),
        },
    })
}

/// Pipelines and live-object deltas the generation has counted in play, when
/// the build counts them (`creation-counters`).
fn creations(
    host: &thrum_render::runtime::FrameHost<crowd_2d_view::CrowdWorld, crowd_2d_view::CrowdScene>,
) -> serde_json::Value {
    use thrum_render::runtime::CreationPhase;
    let report = host.creation_report();
    let play = report.phase(CreationPhase::Play);
    json!({
        "instrumentation": format!("{:?}", report.instrumentation), "frames": report.frames,
        "pipelines": report.named_pipelines, "play_pipeline_events": report.pipeline_events(CreationPhase::Play),
        "violations": report.violations,
        "play": {"render_pipelines": play.render_pipelines, "compute_pipelines": play.compute_pipelines,
                 "shader_modules": play.shader_modules, "textures": play.textures,
                 "texture_views": play.texture_views, "bind_groups": play.bind_groups,
                 "samplers": play.samplers, "query_sets": play.query_sets},
    })
}
