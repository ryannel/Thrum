//! T2 capture through the ordinary Metal presenter submission tap.
use std::{
    collections::BTreeMap,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use thrum_app::{
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::{SkyGame, headless_device},
};
use thrum_asset_gpu::{AnimationStats, CookedStats};
use thrum_render::runtime::{CaptureLimits, SubmittedImage};

pub(super) mod cost;

const EXTENT: [u32; 2] = [1280, 720];
type Scene = Offscreen<SkyGame>;
type Outcome = Result<(), Box<dyn Error>>;

pub(super) fn run(output: &Path) -> Outcome {
    fs::create_dir_all(output)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "T2 submitted SDR on {:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\nFeatures: {:?}\n",
            caps.adapter(),
            caps.recipe(),
            device.features()
        ),
    )?;
    let (game, stats) = super::build(false)?;
    let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
    warm(&mut scene, &device, &stats)?;
    scene.enable_capture_with_limits(
        1,
        CaptureLimits {
            staging_slots: 3,
            cpu_buffers: 4,
            byte_allowance: 32 * 1024 * 1024,
        },
    )?;
    for (shot, name, start) in [
        (0, "side", Some(0.0)),
        (1, "silhouette", Some(0.0)),
        (2, "mirror", Some(0.0)),
        (0, "departure", None),
        (0, "arrival", Some(8.7)),
    ] {
        let directory = output.join(format!("{name}-fixed"));
        fs::create_dir(&directory)?;
        let mut ledger = ledger(&directory)?;
        for (frame, time) in fixed_samples(name).into_iter().enumerate() {
            parameters(&mut scene, shot, time)?;
            let requested = Instant::now();
            while !scene.step()?.submitted {
                if requested.elapsed() > Duration::from_secs(5) {
                    return Err("fixed frame did not submit".into());
                }
            }
            let image = submitted(&mut scene, &device)?;
            save(
                &directory,
                &mut ledger,
                &image,
                frame,
                time,
                0,
                animation(&stats)?,
            )?;
            scene.recycle(image);
        }
        if let Some(start) = start {
            realtime(
                &mut scene,
                &device,
                &stats,
                &output.join(format!("{name}-realtime")),
                shot,
                start,
            )?;
        }
    }
    if scene.omissions() != 0 {
        return Err(format!("{} submitted images omitted", scene.omissions()).into());
    }
    Ok(())
}

fn warm(scene: &mut Scene, device: &wgpu::Device, stats: &Mutex<CookedStats>) -> Outcome {
    let started = Instant::now();
    loop {
        scene.step()?;
        wait(device)?;
        while scene.completed()?.is_some() {}
        if stats
            .lock()
            .map_err(|_| "cook observation")?
            .drawn
            .is_some()
        {
            break;
        }
        if started.elapsed() > Duration::from_secs(12) {
            return Err(format!(
                "clearing not resident: {:?}",
                stats.lock().map_err(|_| "cook observation")?.errors
            )
            .into());
        }
    }
    Ok(())
}

fn fixed_samples(shot: &str) -> Vec<f32> {
    let (start, step) = match shot {
        "mirror" => (0.0, 0.1),
        "departure" => (0.65, 0.125),
        "arrival" => (9.55, 0.15),
        _ => (2.4, 0.1),
    };
    let mut samples: Vec<_> = (0..=12).map(|i| start + i as f32 * step).collect();
    if matches!(shot, "side" | "silhouette") {
        samples.extend([0.0, 0.35, 7.3, 10.1]);
    }
    samples
}

fn realtime(
    scene: &mut Scene,
    device: &wgpu::Device,
    stats: &Mutex<CookedStats>,
    directory: &Path,
    shot: usize,
    start: f32,
) -> Outcome {
    fs::create_dir(directory)?;
    let mut ledger = ledger(directory)?;
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut pending = BTreeMap::new();
    let mut count = 0;
    loop {
        let next = clock.next_opportunity();
        let elapsed = next.scenario_time.as_secs_f32();
        drain(scene, directory, &mut ledger, &mut pending)?;
        // Leave headroom in the tap. A busy readback costs a real opportunity.
        if pending.len() < 3 {
            parameters(scene, shot, start + elapsed)?;
            if scene.step_for(&next)?.submitted {
                let order = scene.last_submission().ok_or("missing submission number")?;
                pending.insert(
                    order,
                    (
                        next.index as usize,
                        start + elapsed,
                        next.skipped_before,
                        animation(stats)?,
                    ),
                );
                count += 1;
            }
        }
        // Preserve the actual elapsed samples. Under contention, keep observing
        // complete loops before invoking the minimum visual coverage guard.
        if (elapsed >= 4.1 && count >= 18) || elapsed >= 8.2 {
            break;
        }
    }
    wait(device)?;
    let start = Instant::now();
    while !pending.is_empty() {
        drain(scene, directory, &mut ledger, &mut pending)?;
        if start.elapsed() > Duration::from_secs(8) {
            return Err("uncollected realtime submissions".into());
        }
        if !pending.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    if count < 18 {
        return Err(format!("only {count} realtime submissions").into());
    }
    Ok(())
}

type PendingImages = BTreeMap<u64, (usize, f32, u32, AnimationStats)>;

fn drain(
    scene: &mut Scene,
    directory: &Path,
    ledger: &mut BufWriter<File>,
    pending: &mut PendingImages,
) -> Outcome {
    while scene.completed()?.is_some() {}
    while let Some(image) = scene.image()? {
        let (index, time, skipped, animation) = pending
            .remove(&image.sample.submission_order)
            .ok_or("untracked realtime submission")?;
        save(directory, ledger, &image, index, time, skipped, animation)?;
        scene.recycle(image);
    }
    Ok(())
}

fn animation(stats: &Mutex<CookedStats>) -> Result<AnimationStats, Box<dyn Error>> {
    Ok(stats.lock().map_err(|_| "animation observation")?.animation)
}

fn parameters(scene: &mut Scene, shot: usize, time: f32) -> Outcome {
    scene.parameters(&format!(
        r#"{{"clearing.shot":{shot},"clearing.sample":{time}}}"#
    ))?;
    Ok(())
}

fn wait(device: &wgpu::Device) -> Outcome {
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(Duration::from_secs(12)),
    })?;
    Ok(())
}

fn submitted(scene: &mut Scene, device: &wgpu::Device) -> Result<SubmittedImage, Box<dyn Error>> {
    wait(device)?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(12) {
        while scene.completed()?.is_some() {}
        if let Some(image) = scene.image()? {
            return Ok(image);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Err("T2 submitted image timed out".into())
}

fn ledger(directory: &Path) -> std::io::Result<BufWriter<File>> {
    let mut ledger = BufWriter::new(File::create(directory.join("frames.csv"))?);
    writeln!(
        ledger,
        "file,opportunity,scenario_seconds,skipped,submission,tick,alpha,submitted_elapsed_ns,main,secondary,secondary_only,sampled_joints,palette_bytes"
    )?;
    Ok(ledger)
}

fn save(
    directory: &Path,
    ledger: &mut BufWriter<File>,
    image: &SubmittedImage,
    index: usize,
    time: f32,
    skipped: u32,
    animation: AnimationStats,
) -> Outcome {
    let file = format!("{index:04}.rgba");
    fs::write(directory.join(&file), &image.rgba)?;
    writeln!(
        ledger,
        "{file},{index},{time},{skipped},{},{},{},{},{},{},{},{},{}",
        image.sample.submission_order,
        image.sample.tick,
        image.sample.presentation_alpha,
        image.submitted_elapsed.as_nanos(),
        animation.main_instances,
        animation.secondary_instances,
        animation.secondary_only_instances,
        animation.sampled_joints,
        animation.palette_bytes,
    )?;
    Ok(())
}
