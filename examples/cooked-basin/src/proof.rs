//! Mac evidence through the kit's ordinary offscreen presenter and submitted-image tap.
//!
//! `fixed` saves exact stills at the named route times, `realtime` saves every submitted image
//! of the route walked at real opportunities, and `cost` walks the route capture-off and records
//! completed frame timings. Every mode records the cooked main-view work of each frame.
use std::{
    error::Error,
    fs::{self, File},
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
    sky::{SkyGame, headless_device},
};
use thrum_asset_gpu::CookedStats;
use thrum_render::runtime::{CaptureLimits, FrameSample, SubmittedImage};

use crate::scene::{self, Arm, EXTENT, ROUTE_SECONDS, SUN};

type Host = Offscreen<SkyGame>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Stats = Arc<Mutex<CookedStats>>;
const WAIT: Duration = Duration::from_secs(30);
/// Route times of the fixed stills; `source/chrome.mjs` uses the same ones.
const STILLS: [(&str, f32); 3] = [("basin", 0.0), ("turned", 1.0), ("edge", 7.0)];

pub(super) fn run(out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    let arm = Arm::selected()?;
    let mode = scene::setting("mode").unwrap_or_else(|| "fixed".into());
    let (game, stats) = scene::build(mode != "fixed")?;
    let mut host = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
    fs::write(
        out.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\nArm: {arm:?}\nMode: {mode}\n",
            caps.adapter(),
            caps.recipe().map_err(|error| format!("{error:?}"))?,
        ),
    )?;
    let warm = Instant::now();
    loop {
        host.step()?;
        wait(&device)?;
        while host.completed()?.is_some() {}
        let stats = stats.lock().map_err(|_| "cooked stats unavailable")?;
        if let Some(error) = stats.errors.last() {
            return Err(error.clone().into());
        }
        if stats.drawn.is_some() {
            fs::write(out.join("products.txt"), format!("{stats:#?}"))?;
            break;
        }
        if warm.elapsed() >= WAIT {
            return Err("cooked placements did not submit".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    match mode.as_str() {
        "fixed" => fixed(&mut host, &device, &stats, out)?,
        "realtime" => walk(&mut host, &device, &stats, out, true)?,
        "cost" => walk(&mut host, &device, &stats, out, false)?,
        _ => return Err("expected fixed, realtime or cost mode".into()),
    }
    if host.omissions() != 0 {
        return Err(format!("{} submitted capture omissions", host.omissions()).into());
    }
    Ok(())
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

fn route(host: &mut Host, seconds: f64) -> Result<()> {
    host.parameters(&format!(
        r#"{{"camera.route":{seconds:.3},"sun.elevation":{},"sun.azimuth":{}}}"#,
        SUN[0], SUN[1]
    ))?;
    Ok(())
}

/// The cooked main-view counts of the latest submitted frame, as one tab-separated row.
fn counts(stats: &Stats) -> Result<String> {
    let stats = stats.lock().map_err(|_| "cooked stats unavailable")?;
    Ok(format!(
        "{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        stats.draw_path,
        stats.submitted_rigid_meshes,
        stats.culled_rigid_meshes,
        stats.submitted_rigid_triangles,
        stats.indexed_indirect_draws,
        stats.indexed_direct_draws,
        stats.main_meshlet_cull_dispatches,
        stats.meshlet_compute_cull,
        stats.secondary_draw_paths.len(),
        stats.last_frame_history.unwrap_or(false),
    ))
}

const COUNTS: &str = "draw_path\tsubmitted_rigid\tculled_rigid\tsubmitted_triangles\tindirect_draws\tdirect_draws\tmain_cull_dispatches\tcompute_cull\tsecondary_views\thistory";

fn fixed(host: &mut Host, device: &wgpu::Device, stats: &Stats, out: &Path) -> Result<()> {
    let mut ledger = ledger(out)?;
    for (name, seconds) in STILLS {
        route(host, f64::from(seconds))?;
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
        save(host, out, name, f64::from(seconds), stats, &mut ledger)?;
        host.host_mut().disable_submitted_capture();
    }
    Ok(())
}

fn ledger(out: &Path) -> Result<BufWriter<File>> {
    let mut ledger = BufWriter::new(File::create(out.join("images.tsv"))?);
    writeln!(
        ledger,
        "source\troute_s\tsubmission\telapsed_ns\thistory_epoch\thistory_current\thistory_previous\trender_extent\tjitter_phase\t{COUNTS}"
    )?;
    Ok(ledger)
}

fn save(
    host: &mut Host,
    out: &Path,
    name: &str,
    time: f64,
    stats: &Stats,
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
        counts(stats)?,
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

fn walk(
    host: &mut Host,
    device: &wgpu::Device,
    stats: &Stats,
    out: &Path,
    readback: bool,
) -> Result<()> {
    route(host, 0.0)?;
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
        host.set_timing_requested(true);
        let mut file = BufWriter::new(File::create(out.join("cost.tsv"))?);
        writeln!(
            file,
            "route_s\topportunity\tskipped\tsubmitted\twall_ms\trender_cpu_ms\tgraph_gpu_ms\tpasses\t{COUNTS}"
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
        let time = next.scenario_time.as_secs_f64();
        host.parameters(&format!(
            r#"{{"camera.route":{:.3}}}"#,
            time.min(f64::from(ROUTE_SECONDS))
        ))?;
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
                    passes(&sample),
                    counts(stats)?,
                )?;
                count += 1;
            }
        } else if report.submitted {
            if save(host, out, &format!("{count:04}"), time, stats, &mut record)? {
                reconstructed += 1;
            }
            count += 1;
        }
        if time >= f64::from(ROUTE_SECONDS) {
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
