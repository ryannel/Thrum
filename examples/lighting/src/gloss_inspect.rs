//! Mac inspection of the gloss row: each view with the original reflection filter beside
//! the filtered chain, then the Sun moving at the game clock's rate and by a fast scrub
//! with the governor's chart refresh spread over four submissions.
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};
use thrum_app::{
    Game,
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::SkyGame,
};
use thrum_render::{
    governor::DisplayRecord,
    runtime::{CaptureLimits, SubmittedImage},
};

const EXTENT: [u32; 2] = [1920, 1080];
const SETTLE: usize = 24;
const WAIT: Duration = Duration::from_secs(15);
const FILTER: &str = "atmosphere.reflection filter";
const ARMS: [(&str, u32); 2] = [("full", 1), ("chain", 0)];
/// Sun elevation and azimuth. The camera looks north, so 180 puts the Sun behind it.
const HOURS: [(&str, f32, f32); 4] = [
    ("noon", 60.0, 200.0),
    ("low", 4.0, 180.0),
    ("twilight", -3.0, 180.0),
    ("twilight-side", -3.0, 270.0),
];
type Scene = Offscreen<SkyGame>;
type Failure = Box<dyn std::error::Error>;

/// `only` limits the run to one sky, `clear` or `cloud`.
pub(super) fn run(output: &Path, only: Option<&str>) -> Result<(), Failure> {
    fs::create_dir_all(output)?;
    let template = lighting_scene::gloss::build(false)?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "{:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe().map_err(|error| format!("{error:?}"))?
        ),
    )?;
    for (sky, clouds) in [("clear", false), ("cloud", true)] {
        if only.is_some_and(|only| only != sky) {
            continue;
        }
        for (arm, filter) in ARMS {
            let mut game = lighting_scene::gloss::build(clouds)?;
            game.reload();
            let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
            let warm_until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < warm_until {
                scene.step_at(Duration::ZERO)?;
                wait(&device)?;
                while scene.completed()?.is_some() {}
            }
            scene.host_mut().set_quality_knob(FILTER, filter)?;
            scene.enable_capture_with_limits(
                1,
                CaptureLimits {
                    staging_slots: 1,
                    cpu_buffers: 2,
                    byte_allowance: 64 * 1024 * 1024,
                },
            )?;
            fixed(&mut scene, &device, &output.join(format!("{sky}-{arm}")))?;
            // The cloud model runs too slowly offscreen for a realtime take.
            let takes: &[&str] = if clouds { &[] } else { &["clock", "scrub"] };
            for take in takes {
                motion(
                    &mut scene,
                    &device,
                    &output.join(format!("{sky}-{take}-{arm}")),
                    *take == "scrub",
                )?;
            }
            if scene.omissions() != 0 {
                return Err(format!("{} submitted capture omissions", scene.omissions()).into());
            }
        }
    }
    Ok(())
}

fn sun(elevation: f32, azimuth: f32) -> String {
    format!(r#"{{"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#)
}

fn fixed(scene: &mut Scene, device: &wgpu::Device, output: &Path) -> Result<(), Failure> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let mut time = Duration::from_secs(3);
    for (index, (name, elevation, azimuth)) in (0..).zip(HOURS) {
        scene.parameters(&sun(elevation, azimuth))?;
        for _ in 0..SETTLE {
            let image = submitted(&mut time, scene, device)?;
            scene.recycle(image);
        }
        let image = submitted(&mut time, scene, device)?;
        save(&image, output, name, &mut timestamps, index, 0, 0)?;
        scene.recycle(image);
    }
    Ok(())
}

/// The clock take crosses the horizon at 0.02 degrees a frame. The scrub steps the Sun 1.5
/// degrees a submission from day into night and back, holding at each end.
fn motion(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
    scrub: bool,
) -> Result<(), Failure> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let interval = Duration::from_secs(1) / 60;
    let display = DisplayRecord {
        interval,
        thermal: thrum_app::thermal_state(),
    };
    if !scene.host_mut().enable_governor(display) {
        return Err("the gloss row needs a governed scene".into());
    }
    let start = if scrub { 30.0 } else { 3.0 };
    scene.parameters(&sun(start, 180.0))?;
    for _ in 0..SETTLE {
        scene.step()?;
        let image = frame(scene, device)?;
        scene.recycle(image);
    }
    let mut clock = OpportunityClock::new(Instant::now(), 60, Timebase::Elapsed)?;
    let mut count = 0_u16;
    loop {
        let next = clock.next_opportunity();
        let seconds = next.scenario_time.as_secs_f32();
        let elevation = if scrub {
            // 30 steps down, a short hold, and 30 steps back.
            let step = f32::from(count % 90);
            30.0 - 1.5 * step.min(30.0) + 1.5 * (step - 45.0).clamp(0.0, 30.0)
        } else {
            start - 1.2 * seconds
        };
        scene.parameters(&sun(elevation, 180.0))?;
        // Hold the spread refresh, whatever tier this loaded machine would choose.
        let host = scene.host_mut();
        host.governor_display(display, true);
        host.set_quality_knob("atmosphere.chart cadence", 4)?;
        if scene.step_for(&next)?.submitted {
            let image = frame(scene, device)?;
            save(
                &image,
                output,
                &format!("{count:04}"),
                &mut timestamps,
                next.index,
                next.scenario_time.as_nanos(),
                next.skipped_before,
            )?;
            scene.recycle(image);
            count += 1;
        }
        if if scrub { count >= 180 } else { seconds >= 6.0 } {
            break;
        }
    }
    if count < 90 {
        return Err(format!("the Sun take submitted only {count} frames").into());
    }
    Ok(())
}

fn wait(device: &wgpu::Device) -> Result<(), String> {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(WAIT),
        })
        .map_err(|error| format!("wait for Metal: {error}"))?;
    Ok(())
}

fn frame(scene: &mut Scene, device: &wgpu::Device) -> Result<SubmittedImage, String> {
    wait(device)?;
    let deadline = Instant::now() + WAIT;
    loop {
        while scene.completed()?.is_some() {}
        if let Some(image) = scene.image()? {
            return Ok(image);
        }
        if Instant::now() >= deadline {
            return Err("submitted capture timed out".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn submitted(
    time: &mut Duration,
    scene: &mut Scene,
    device: &wgpu::Device,
) -> Result<SubmittedImage, Box<dyn std::error::Error>> {
    let deadline = Instant::now() + WAIT;
    while !scene.step_at(*time)?.submitted {
        if Instant::now() >= deadline {
            return Err("fixed frame was not submitted".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    *time += Duration::from_secs_f64(1.0 / 60.0);
    Ok(frame(scene, device)?)
}

fn ledger(output: &Path) -> std::io::Result<BufWriter<File>> {
    let mut out = BufWriter::new(File::create(output.join("frames.csv"))?);
    writeln!(
        out,
        "file,opportunity,scenario_ns,skipped,submission,tick,phase,submitted_elapsed_ns,copy_gpu_ns"
    )?;
    Ok(out)
}

fn save(
    image: &SubmittedImage,
    output: &Path,
    name: &str,
    ledger: &mut BufWriter<File>,
    index: u32,
    time: u128,
    skipped: u32,
) -> std::io::Result<()> {
    let file = format!("{name}.rgba");
    fs::write(output.join(&file), &image.rgba)?;
    writeln!(
        ledger,
        "{file},{index},{time},{skipped},{},{},{},{},{}",
        image.sample.submission_order,
        image.sample.tick,
        image.sample.display_phase,
        image.submitted_elapsed.as_nanos(),
        image.copy_gpu_ns.unwrap_or_default()
    )
}
