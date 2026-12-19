//! Mac evidence through the kit's ordinary offscreen presenter and submitted-image tap, opened
//! on the device the game's window would open (`SkyGame::headless_device`).
//!
//! `fixed` saves exact stills at the named route times, `realtime` saves every submitted image
//! of the route walked at real opportunities while the Sun sweeps, and `cost` walks the route
//! capture-off and records completed frame timings (`THRUM_GROVE_TIMING=off` leaves GPU timing
//! unrequested). Every mode records each frame's ambient occlusion selection and AO GPU time.
use std::{
    error::Error,
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use thrum_app::{
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::{
        AmbientOcclusionObserver, AmbientOcclusionReport, ContentStatus, SkyGame,
        ambient_occlusion_gpu_ns,
    },
};
use thrum_render::runtime::{CaptureLimits, FrameSample, SubmittedImage};

use crate::scene::{self, Arm, EXTENT, ROUTE_SECONDS};

type Host = Offscreen<SkyGame>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const WAIT: Duration = Duration::from_secs(30);
/// Route time and Sun sweep of the fixed stills; `source/chrome.mjs` uses the same ones.
const STILLS: [(&str, f32, f32); 3] = [
    ("dawn", 1.0, 0.04),
    ("shade", 6.0, 0.45),
    ("sunlit", 11.0, 0.95),
];

pub(super) fn run(out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let arm = Arm::selected()?;
    let mode = scene::setting("mode").unwrap_or_else(|| "fixed".into());
    let game = scene::build(mode != "fixed")?;
    let observer = game.observe_ambient_occlusion();
    let (device, queue, caps) = pollster::block_on(game.headless_device())?;
    let mut host = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
    fs::write(
        out.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nHardware: {:?}\nExtent: {EXTENT:?}\nArm: {arm:?}\nMode: {mode}\nPrepared: {}\n",
            caps.adapter(),
            caps.recipe().map_err(|error| format!("{error:?}"))?,
            caps.hardware(),
            report_json(&observer.report()),
        ),
    )?;
    let warm = Instant::now();
    loop {
        host.step()?;
        wait(&device)?;
        while host.completed()?.is_some() {}
        match host.game().content_status() {
            Some(ContentStatus::Drawn(_)) => break,
            Some(ContentStatus::Failed(error)) => return Err(error.clone().into()),
            _ => {}
        }
        if warm.elapsed() >= WAIT {
            return Err("cooked placements did not draw".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    match mode.as_str() {
        "fixed" => fixed(&mut host, &device, out)?,
        "realtime" => walk(&mut host, &device, out, true)?,
        "cost" => walk(&mut host, &device, out, false)?,
        _ => return Err("expected fixed, realtime or cost mode".into()),
    }
    if host.omissions() != 0 {
        return Err(format!("{} submitted capture omissions", host.omissions()).into());
    }
    fs::write(out.join("ao.json"), report_json(&observer.report()) + "\n")?;
    Ok(())
}

/// One report as JSON.
pub(super) fn report_json(report: &AmbientOcclusionReport) -> String {
    let selection = report.selection;
    let number = |value: Option<f64>| value.map_or_else(|| "null".to_owned(), |v| v.to_string());
    format!(
        "{{\"prepared\":{},\"requested\":\"{:?}\",\"method\":{},\"radius\":{},\"fallback\":{},\"completed\":{},\"ao_gpu_ns\":{},\"frames\":{}}}",
        report.prepared,
        selection.requested,
        selection
            .method
            .map_or_else(|| "null".to_owned(), |method| format!("\"{method:?}\"")),
        number(selection.radius.map(f64::from)),
        selection
            .fallback
            .map_or_else(|| "null".to_owned(), |reason| format!("\"{reason:?}\"")),
        report
            .completed
            .map_or_else(|| "null".to_owned(), |order| order.to_string()),
        number(report.ao_gpu_ns),
        report.frames,
    )
}

/// Append the observer's report to `path` every quarter second, for a window or capture run.
pub(super) fn log_observations(path: &Path, slot: &Mutex<Option<AmbientOcclusionObserver>>) {
    let start = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let report = slot
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(AmbientOcclusionObserver::report));
        if let Some(report) = report {
            append(path, start.elapsed(), &report);
        }
    }
}

/// Append the final report once the runner returns.
pub(super) fn log_final(path: &Path, slot: &Arc<Mutex<Option<AmbientOcclusionObserver>>>) {
    let report = slot
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(AmbientOcclusionObserver::report));
    if let Some(report) = report {
        append(path, Duration::MAX, &report);
    }
}

fn append(path: &Path, elapsed: Duration, report: &AmbientOcclusionReport) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let seconds = if elapsed == Duration::MAX {
            "\"final\"".to_owned()
        } else {
            format!("{:.3}", elapsed.as_secs_f64())
        };
        drop(writeln!(
            file,
            "{{\"elapsed\":{seconds},\"report\":{}}}",
            report_json(report)
        ));
    }
}

fn wait(device: &wgpu::Device) -> Result<()> {
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(WAIT),
    })?;
    Ok(())
}

fn capture(host: &mut Host) -> Result<()> {
    host.enable_capture_with_limits(
        1,
        CaptureLimits {
            staging_slots: 1,
            cpu_buffers: 2,
            byte_allowance: 32 * 1024 * 1024,
        },
    )?;
    Ok(())
}

fn image(host: &mut Host) -> Result<SubmittedImage> {
    let deadline = Instant::now() + WAIT;
    loop {
        while host.completed()?.is_some() {}
        if let Some(image) = host.image()? {
            return Ok(image);
        }
        if Instant::now() >= deadline {
            return Err("submitted image did not arrive".into());
        }
        std::thread::yield_now();
    }
}

fn place(host: &mut Host, route: f64, sweep: f64) -> Result<()> {
    host.parameters(&format!(
        r#"{{"camera.route":{route:.3},"sun.sweep":{sweep:.4}}}"#
    ))?;
    Ok(())
}

/// The ambient occlusion selection and AO GPU time of one sample, as tab-separated columns.
fn ambient(sample: &FrameSample) -> String {
    let selection = sample.ambient_occlusion;
    format!(
        "{:?}\t{:?}\t{}\t{}",
        selection.method,
        selection.fallback,
        sample.timing_requested,
        ambient_occlusion_gpu_ns(sample).map_or_else(|| "none".into(), |ns| format!("{ns:.0}")),
    )
}

const AMBIENT: &str = "ao_method\tao_fallback\ttiming_requested\tao_gpu_ns";

fn fixed(host: &mut Host, device: &wgpu::Device, out: &Path) -> Result<()> {
    let mut ledger = ledger(out)?;
    for (name, route, sweep) in STILLS {
        place(host, f64::from(route), f64::from(sweep))?;
        host.invalidate_history();
        for _ in 0..24 {
            host.step()?;
            wait(device)?;
            while host.completed()?.is_some() {}
        }
        capture(host)?;
        if !host.step()?.submitted {
            return Err("fixed frame did not submit".into());
        }
        wait(device)?;
        save(host, out, name, f64::from(route), &mut ledger)?;
        host.host_mut().disable_submitted_capture();
    }
    Ok(())
}

fn ledger(out: &Path) -> Result<BufWriter<File>> {
    let mut ledger = BufWriter::new(File::create(out.join("images.tsv"))?);
    writeln!(
        ledger,
        "source\troute_s\tsubmission\telapsed_ns\thistory_epoch\thistory_current\thistory_previous\trender_extent\tjitter_phase\t{AMBIENT}"
    )?;
    Ok(ledger)
}

fn save(
    host: &mut Host,
    out: &Path,
    name: &str,
    time: f64,
    ledger: &mut impl Write,
) -> Result<bool> {
    let image = image(host)?;
    let filename = format!("{name}.rgba");
    fs::write(out.join(&filename), &image.rgba)?;
    writeln!(
        ledger,
        "{filename}\t{time:.6}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}\t{}",
        image.sample.submission_order,
        image.submitted_elapsed.as_nanos(),
        image.history_epoch,
        image.sample.history_identity[0],
        image.sample.history_identity[1],
        image.sample.render_extent,
        image.sample.jitter_phase,
        ambient(&image.sample),
    )?;
    let reconstructed =
        image.sample.history_identity[1] != 0 && image.sample.jitter_phase.is_some();
    host.recycle(image);
    Ok(reconstructed)
}

fn passes(sample: &FrameSample) -> String {
    sample
        .gpu_pass_ns
        .as_ref()
        .map_or_else(String::new, |graph| {
            graph
                .passes()
                .iter()
                .map(|pass| format!("{}={}", pass.name, pass.nanoseconds))
                .collect::<Vec<_>>()
                .join(";")
        })
}

fn walk(host: &mut Host, device: &wgpu::Device, out: &Path, readback: bool) -> Result<()> {
    place(host, 0.0, 0.0)?;
    host.invalidate_history();
    for _ in 0..24 {
        host.step()?;
        wait(device)?;
        while host.completed()?.is_some() {}
    }
    let mut record = if readback {
        capture(host)?;
        ledger(out)?
    } else {
        let timing = scene::setting("timing").as_deref() != Some("off");
        if timing {
            host.set_timing_requested(true);
        }
        let mut file = BufWriter::new(File::create(out.join("cost.tsv"))?);
        writeln!(
            file,
            "route_s\topportunity\tskipped\tsubmitted\twall_ms\trender_cpu_ms\tgraph_gpu_ms\t{AMBIENT}\tpasses"
        )?;
        file
    };
    let mut clock = OpportunityClock::new(
        Instant::now(),
        if readback { 30 } else { 120 },
        Timebase::Elapsed,
    )?;
    let mut count = 0;
    let mut reconstructed = 0;
    loop {
        let next = clock.next_opportunity();
        let time = next
            .scenario_time
            .as_secs_f64()
            .min(f64::from(ROUTE_SECONDS));
        place(host, time, time / f64::from(ROUTE_SECONDS))?;
        let report = host.step_for(&next)?;
        wait(device)?;
        if !readback {
            if let Some(sample) = host.completed()? {
                writeln!(
                    record,
                    "{time:.6}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{:.4}\t{}\t{}",
                    next.index,
                    next.skipped_before,
                    sample.submission_order,
                    sample.wall.as_secs_f64() * 1e3,
                    sample.render_cpu.as_secs_f64() * 1e3,
                    sample
                        .gpu_pass_ns
                        .as_ref()
                        .map_or(f64::NAN, |graph| graph.sum() / 1e6),
                    ambient(&sample),
                    passes(&sample),
                )?;
                count += 1;
            }
        } else if report.submitted {
            if save(host, out, &format!("{count:04}"), time, &mut record)? {
                reconstructed += 1;
            }
            count += 1;
        }
        if next.scenario_time.as_secs_f64() >= f64::from(ROUTE_SECONDS) {
            break;
        }
    }
    if readback && reconstructed + 2 < count {
        return Err(format!(
            "only {reconstructed}/{count} route images used a submitted predecessor"
        )
        .into());
    }
    if count < 60 {
        return Err(format!("route provided only {count} observations").into());
    }
    Ok(())
}
