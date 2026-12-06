//! Mac evidence through the kit's ordinary offscreen presenter and submitted-image tap.
use std::{
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use thrum_app::{
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::{ContentStatus, SkyGame, headless_device},
};
use thrum_asset_gpu::{CookedAssets, CookedConfig, MaterialHook, MaterialOutcome};
use thrum_render::runtime::{CaptureLimits, SubmittedImage};

use crate::scene::{self, Arm, EXTENT, WALK_SECONDS};

type Host = Offscreen<SkyGame>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const WAIT: Duration = Duration::from_secs(30);

pub(super) fn run(out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    let arm = Arm::selected()?;
    let store = PathBuf::from(std::env::var_os("THRUM_ASSET_STORE").ok_or("no cooked store")?);
    let assets = CookedAssets::new(CookedConfig::new(store, arm.placements()))?;
    let material = arm.hook().map(|(name, source)| {
        let material = assets.material();
        material.request(MaterialHook {
            name: name.into(),
            source: source.into(),
        });
        material
    });
    let stats = assets.stats();
    let status = Arc::clone(&stats);
    let mode = scene::setting("mode").unwrap_or_else(|| "fixed".into());
    let game = scene::sky()?
        .with_temporal_sampling(mode != "fixed")
        .with_contribution(Box::new(assets), move || {
            status.lock().map_or_else(
                |_| ContentStatus::Failed("cooked stats unavailable".into()),
                |stats| {
                    stats
                        .drawn
                        .map_or(ContentStatus::Loading, ContentStatus::Drawn)
                },
            )
        });
    let mut host = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
    fs::write(
        out.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe().map_err(|error| format!("{error:?}"))?,
        ),
    )?;
    let warm = Instant::now();
    loop {
        host.step()?;
        wait(&device)?;
        while host.completed()?.is_some() {}
        if let Some(hook) = &material {
            for event in hook.take_outcomes() {
                if !matches!(event, MaterialOutcome::Promoted { .. }) {
                    return Err(event.to_string().into());
                }
            }
        }
        let stats = stats.lock().map_err(|_| "cooked stats unavailable")?;
        if let Some(error) = stats.errors.last() {
            return Err(error.clone().into());
        }
        if stats.drawn.is_some()
            && material
                .as_ref()
                .is_none_or(|hook| hook.accepted().is_some())
        {
            fs::write(out.join("products.txt"), format!("{stats:#?}"))?;
            break;
        }
        if warm.elapsed() >= WAIT {
            return Err("cooked placement and material did not submit".into());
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

fn fixed(host: &mut Host, device: &wgpu::Device, out: &Path) -> Result<()> {
    let mut ledger = ledger(out)?;
    for (name, elevation, azimuth) in [("sun-a", 20, 108), ("sun-b", 9, 251)] {
        host.parameters(&format!(
            r#"{{"camera.walk":-1,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
        ))?;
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
        save(host, out, name, 0.0, &mut ledger)?;
        host.host_mut().disable_submitted_capture();
    }
    Ok(())
}

fn ledger(out: &Path) -> Result<BufWriter<File>> {
    let mut ledger = BufWriter::new(File::create(out.join("images.tsv"))?);
    writeln!(
        ledger,
        "source\troute_s\tsubmission\telapsed_ns\thistory_epoch\thistory_current\thistory_previous\trender_extent\tjitter_phase"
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
        "{filename}\t{time:.6}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}",
        image.sample.submission_order,
        image.submitted_elapsed.as_nanos(),
        image.history_epoch,
        image.sample.history_identity[0],
        image.sample.history_identity[1],
        image.sample.render_extent,
        image.sample.jitter_phase
    )?;
    let reconstructed =
        image.sample.history_identity[1] != 0 && image.sample.jitter_phase.is_some();
    host.recycle(image);
    Ok(reconstructed)
}

fn walk(host: &mut Host, device: &wgpu::Device, out: &Path, readback: bool) -> Result<()> {
    let start = if scene::setting("sun").as_deref() == Some("b") {
        r#"{"camera.walk":0,"sun.elevation":9,"sun.azimuth":251}"#
    } else {
        r#"{"camera.walk":0}"#
    };
    host.parameters(start)?;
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
            "route_s\topportunity\tskipped\tsubmitted\twall_ms\trender_cpu_ms\tgraph_gpu_ms"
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
            r#"{{"camera.walk":{:.3}}}"#,
            time.min(f64::from(WALK_SECONDS))
        ))?;
        let report = host.step_for(&next)?;
        wait(device)?;
        if !readback {
            if let Some(sample) = host.completed()? {
                writeln!(
                    record,
                    "{time:.6}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{:.4}",
                    next.index,
                    next.skipped_before,
                    sample.submission_order,
                    sample.wall.as_secs_f64() * 1e3,
                    sample.render_cpu.as_secs_f64() * 1e3,
                    sample
                        .gpu_pass_ns
                        .as_ref()
                        .map_or(f64::NAN, |graph| graph.sum() / 1e6)
                )?;
                count += 1;
            }
        } else if report.submitted {
            if save(host, out, &format!("{count:04}"), time, &mut record)? {
                reconstructed += 1;
            }
            count += 1;
        }
        if time >= f64::from(WALK_SECONDS) {
            break;
        }
    }
    if readback && reconstructed + 2 < count {
        return Err(format!(
            "only {reconstructed}/{count} walk images used a submitted predecessor"
        )
        .into());
    }
    if count < 60 {
        return Err(format!("walk provided only {count} observations").into());
    }
    Ok(())
}
