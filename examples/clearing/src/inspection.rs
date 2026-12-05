//! T2 capture through the ordinary Metal presenter submission tap.
use std::{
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
use thrum_asset_gpu::CookedStats;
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
            staging_slots: 1,
            cpu_buffers: 2,
            byte_allowance: 32 * 1024 * 1024,
        },
    )?;
    for (shot, name) in ["side", "silhouette", "mirror"].into_iter().enumerate() {
        let directory = output.join(format!("{name}-fixed"));
        fs::create_dir(&directory)?;
        let mut ledger = ledger(&directory)?;
        for (frame, time) in fixed_samples(shot).into_iter().enumerate() {
            parameters(&mut scene, shot, time)?;
            let requested = Instant::now();
            while !scene.step()?.submitted {
                if requested.elapsed() > Duration::from_secs(5) {
                    return Err("fixed frame did not submit".into());
                }
            }
            let image = submitted(&mut scene, &device)?;
            save(&directory, &mut ledger, &image, frame, time, 0, &stats)?;
            scene.recycle(image);
        }
        realtime(
            &mut scene,
            &device,
            &stats,
            &output.join(format!("{name}-realtime")),
            shot,
        )?;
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

fn fixed_samples(shot: usize) -> Vec<f32> {
    let start = if shot == 2 { 0.0 } else { 1.2 };
    let mut samples: Vec<_> = (0..=12).map(|i| start + i as f32 * 0.10).collect();
    if shot != 2 {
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
) -> Outcome {
    fs::create_dir(directory)?;
    let mut ledger = ledger(directory)?;
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0;
    loop {
        let next = clock.next_opportunity();
        let elapsed = next.scenario_time.as_secs_f32();
        let time = elapsed;
        parameters(scene, shot, time)?;
        if scene.step_for(&next)?.submitted {
            let image = submitted(scene, device)?;
            save(
                directory,
                &mut ledger,
                &image,
                next.index as usize,
                time,
                next.skipped_before,
                stats,
            )?;
            count += 1;
            scene.recycle(image);
        }
        if elapsed >= 2.8 {
            break;
        }
    }
    if count < 18 {
        return Err(format!("only {count} realtime submissions").into());
    }
    Ok(())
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
    stats: &Mutex<CookedStats>,
) -> Outcome {
    let animation = stats.lock().map_err(|_| "animation observation")?.animation;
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
