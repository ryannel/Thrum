//! `--thrum-costs FILE`: the cost record of RENDER-2D's sprite essentials through the SDK. It
//! draws the launched scene offscreen on Metal at `--thrum-shot-size` (1920x1080 by default) at
//! fixed times two pictures a tick, one that carries a new tick and one between ticks, waiting
//! for each to retire so no picture's CPU time overlaps another's. After `WARM` ticks it records
//! `TICKS` more: every picture's row (`play/costs.rs`), the world's digest at the 120th and the
//! last, the sprites the scene's limit refused, the compiled passes and, in a build with the
//! `creation-counters` feature, the GPU objects created after the warm pictures.

use std::{
    fs,
    io::{BufRead as _, Write as _},
    path::Path,
    time::{Duration, Instant},
};

use thrum_app::offscreen::{Offscreen, open_device};
use thrum_render::{capabilities::OpenedDevice, runtime::FrameSample, synthetic::RenderScale};

use super::Hosted;

type Failure = Box<dyn std::error::Error>;

/// Ticks drawn before the record starts.
const WARM: u64 = 60;
/// Ticks recorded.
const TICKS: u64 = 240;

/// Draw the picture at `index` half-ticks and hand over every frame that completes.
fn picture(
    offscreen: &mut Offscreen<Hosted>,
    index: u64,
    rate: u64,
    mut done: impl FnMut(&FrameSample),
) -> Result<u64, Failure> {
    let now = Duration::from_nanos(index * 1_000_000_000 / (2 * rate));
    let report = offscreen.step_at(now)?;
    if !report.submitted {
        return Err(format!("picture {index} did not submit: {report:?}").into());
    }
    let started = Instant::now();
    while offscreen.pending_frames() != 0 {
        if let Some(sample) = offscreen.completed()? {
            done(&sample);
        } else {
            if started.elapsed() > Duration::from_secs(10) {
                return Err("a picture's GPU slot did not retire".into());
            }
            std::thread::sleep(Duration::from_micros(100));
        }
    }
    while let Some(sample) = offscreen.completed()? {
        done(&sample);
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
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&hosted))?;
    let rate = u64::from(hosted.rate());
    let mut offscreen = Offscreen::new(hosted.offscreen(), &device, &capabilities, &queue, extent)?;
    super::settle(&mut offscreen, Duration::ZERO)?;
    offscreen.set_timing_requested(true);
    for index in 1..=2 * WARM {
        picture(&mut offscreen, index, rate, |_| ())?;
    }
    let settled = resources(&offscreen, &device);
    let start = offscreen.host().world().digest();
    let mut rows = Vec::with_capacity(usize::try_from(2 * TICKS)?);
    let mut digests = serde_json::Map::new();
    for index in 2 * WARM + 1..=2 * (WARM + TICKS) {
        let tick = picture(&mut offscreen, index, rate, |sample| {
            rows.push(super::super::costs::row(sample));
        })?;
        let counted = tick.saturating_sub(WARM);
        if index % 2 == 0 && (counted == 120 || counted == TICKS) {
            digests.insert(
                counted.to_string(),
                serde_json::json!({"tick": tick, "digest": format!("{:016x}", offscreen.host().world().digest())}),
            );
        }
    }
    let record = serde_json::json!({
        "shaders_edited": edited()?,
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

/// `--thrum-paired WALK`: draw the launched scene's pictures one at a time as `thrum-bench pairs`
/// asks for them, in turns with another build of the game (`docs/PAIRED-TIMING.md`).
pub(super) fn take_turns(hosted: Hosted) -> Result<(), Failure> {
    let answer = |reply: &serde_json::Value| {
        let mut out = std::io::stdout().lock();
        out.write_all(format!("paired-timing {reply}\n").as_bytes())?;
        out.flush()
    };
    let mut hosted = Some(hosted);
    let mut stage = None;
    for line in std::io::stdin().lock().lines() {
        let request: serde_json::Value = serde_json::from_str(&line?)?;
        let reply = if let Some(prepare) = request.get("prepare") {
            let hosted = hosted.take().ok_or("prepared twice")?;
            open_turns(hosted, prepare).map(|(turns, settings)| {
                stage = Some(turns);
                serde_json::json!({"prepared": {"frames": 2 * TICKS, "settings": settings}})
            })
        } else if let Some(frame) = request.get("draw").and_then(serde_json::Value::as_u64) {
            stage
                .as_mut()
                .ok_or_else(|| "draw came before prepare".into())
                .and_then(|turns: &mut Turns| turns.draw(frame))
        } else {
            return Ok(());
        };
        answer(&reply.unwrap_or_else(|why| serde_json::json!({"failed": why.to_string()})))?;
    }
    Ok(())
}

struct Turns {
    offscreen: Offscreen<Hosted>,
    rate: u64,
    output: [u32; 2],
    // The host's own handle does not keep the queue's submissions coming.
    _device: (wgpu::Device, wgpu::Queue),
}

/// How many shaders each edit of `--thrum-shader-edits` changed. One that no shader of the scene holds is
/// refused, because its time and its picture would be those without it.
#[cfg_attr(
    not(feature = "dev"),
    expect(clippy::unnecessary_wraps, reason = "a finished game edits no shader")
)]
pub(super) fn edited() -> Result<Option<String>, Failure> {
    #[cfg(feature = "dev")]
    {
        let shaders = thrum_render::live_shaders::edited().map_err(|error| error.to_string())?;
        if let Some(unused) = shaders.iter().position(|&shaders| shaders == 0) {
            let edit = unused + 1;
            return Err(
                format!("edit {edit} finds its text in none of the scene's shaders").into(),
            );
        }
        let shaders: Vec<_> = shaders.iter().map(ToString::to_string).collect();
        Ok((!shaders.is_empty()).then(|| shaders.join(", ")))
    }
    #[cfg(not(feature = "dev"))]
    Ok(None)
}

fn open_turns(
    hosted: Hosted,
    prepare: &serde_json::Value,
) -> Result<(Turns, serde_json::Value), Failure> {
    let output: [u32; 2] = serde_json::from_value(prepare["output"].clone())?;
    let percent = prepare["scale_percent"].as_u64().unwrap_or(100);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&hosted))?;
    let rate = u64::from(hosted.rate());
    let mut offscreen = Offscreen::new(hosted.offscreen(), &device, &capabilities, &queue, output)?;
    // The world waits for its files, and two programs would start it at different pictures.
    super::settle(&mut offscreen, Duration::ZERO)?;
    offscreen.set_timing_requested(true);
    let scale = RenderScale::STEPS
        .into_iter()
        .find(|step| u64::from(step.percent()) == percent)
        .ok_or("no render scale draws at that percentage")?;
    if scale != RenderScale::Native {
        offscreen.host_mut().set_render_scale(scale)?;
    }
    for index in 1..=2 * WARM {
        picture(&mut offscreen, index, rate, |_| ())?;
    }
    #[cfg_attr(
        not(feature = "dev"),
        expect(unused_mut, reason = "only a development build edits shaders")
    )]
    let mut settings = serde_json::json!({"recipe": format!("{:?}", capabilities.recipe())});
    #[cfg(feature = "dev")]
    if let Some(shaders) = edited()? {
        settings["shaders each edit changed"] = shaders.into();
    }
    Ok((
        Turns {
            offscreen,
            rate,
            output,
            _device: (device, queue),
        },
        settings,
    ))
}

impl Turns {
    fn draw(&mut self, frame: u64) -> Result<serde_json::Value, Failure> {
        let mut drawn = None;
        let index = 2 * WARM + 1 + frame;
        picture(&mut self.offscreen, index, self.rate, |sample| {
            drawn = Some(sample.clone());
        })?;
        let sample = drawn.ok_or("the picture did not complete")?;
        let gpu = sample
            .gpu_pass_ns
            .as_ref()
            .and_then(thrum_render::timing::SceneGpuTimings::timed_pass_span_nanoseconds)
            .filter(|_| !sample.timing_fault)
            .ok_or("the picture came back without its GPU time")?;
        Ok(serde_json::json!({"finished": {
            "frame": frame,
            "pose": [sample.tick, sample.presentation_alpha],
            "output": self.output,
            "drawn": sample.render_extent,
            "gpu_ms": gpu / 1e6,
            "cpu_ms": sample.wall.as_secs_f64() * 1e3,
        }}))
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use std::ops::ControlFlow;

    /// Every run without a window ends here, whatever it was asked to make.
    #[test]
    fn an_edit_that_no_shader_holds_is_refused_by_every_run() {
        let ends = || super::super::ended(ControlFlow::<_, ()>::Break(Ok(())));
        assert!(matches!(ends(), ControlFlow::Break(Ok(()))));
        thrum_render::live_shaders::try_edits("no shader says this\0nor this").unwrap();
        let ControlFlow::Break(Err(refused)) = ends() else {
            panic!("it was accepted");
        };
        assert_eq!(
            refused,
            "edit 1 finds its text in none of the scene's shaders"
        );
        thrum_render::live_shaders::try_edits("").unwrap();
    }
}
