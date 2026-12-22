//! Mac inspection through the normal presenter and the T2 submitted-image tap:
//! WP2.4 paired fixed stills at `Screen` and `Probes` (noon, low Sun, dusk; outside
//! the door, inside looking out, inside looking at the back wall, and courtyard
//! looking up at the porch roof's underside), plus two realtime sequences at `Probes`
//! (walking from the courtyard through the door to the back wall and out again, and
//! moving the Sun from noon to dusk at 60x speed from inside the room).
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
use thrum_render::runtime::{CaptureLimits, SubmittedImage};

use lighting_scene::Indirect;

const EXTENT: [u32; 2] = [1920, 1080];
const WAIT: Duration = Duration::from_secs(15);
/// Frames each fixed shot runs after its cut so probes, occlusion and bounce settle.
const SETTLE: usize = 64;
type Scene = Offscreen<SkyGame>;

/// Named WP2.4 views: eye, yaw right of north, pitch down.
/// Room: x in [-4, 4], z in [-15, -9], roof at y = 3.0 extending over porch to z = -6.8.
/// Doorway: x in [-1.0, 1.0], y in [0.0, 2.2] in the 0.2 m front wall at z = -9.1.
pub(crate) const VIEWS: [(&str, [f32; 3], f32, f32); 4] = [
    ("outside-door", [0.0, 1.6, -2.5], 0.0, 4.0),
    ("inside-out", [0.0, 1.6, -13.5], 180.0, 4.0),
    ("inside-back", [0.5, 1.6, -10.2], 0.0, 4.0),
    ("porch-roof", [0.0, 1.3, -2.5], 0.0, -16.0),
];
/// The three hours: Sun elevation and azimuth.
pub(crate) const HOURS: [(&str, f32, f32); 3] = [
    ("noon", 60.0, 200.0),
    ("low", 22.0, 235.0),
    ("dusk", 4.0, 255.0),
];

pub(super) fn run(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    // Open the ray-capable AppleTile headless device once using a Probes game so
    // both `Screen` and `Probes` arms run on the exact same device and recipe.
    let probe_template = lighting_scene::build_with(Indirect::Probes)?;
    let (device, queue, caps) = pollster::block_on(probe_template.headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "{:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe()
                .map_err(|error| format!("inspection recipe: {error:?}"))?
        ),
    )?;
    for (name, indirect) in [("screen", Indirect::Screen), ("probes", Indirect::Probes)] {
        let mut game = lighting_scene::build_with(indirect)?;
        let selection = game.observe_global_illumination();
        game.reload();
        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
        let warm_until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < warm_until {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }
        fs::write(
            output.join(format!("{name}-selection.txt")),
            format!("{:?}\n", selection.selection()),
        )?;
        scene.enable_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 2,
                byte_allowance: 64 * 1024 * 1024,
            },
        )?;
        fixed(&mut scene, &device, &output.join(name))?;
        if indirect == Indirect::Probes {
            realtime_walk(&mut scene, &device, &output.join("walk-door"))?;
            realtime_walk_noon(&mut scene, &device, &output.join("walk-noon"))?;
            realtime_sun(&mut scene, &device, &output.join("sun-dusk"))?;
            realtime_rest(
                &mut scene,
                &device,
                &output.join("rest-noon"),
                &VIEWS[2],
                &HOURS[0],
            )?;
            realtime_rest(
                &mut scene,
                &device,
                &output.join("rest-low"),
                &VIEWS[2],
                &HOURS[1],
            )?;
        }
        if scene.omissions() != 0 {
            return Err(format!("{} submitted capture omissions", scene.omissions()).into());
        }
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

fn pose(view: &(&str, [f32; 3], f32, f32), hour: &(&str, f32, f32)) -> String {
    let (_, [x, y, z], yaw, pitch) = *view;
    let (_, elevation, azimuth) = *hour;
    format!(
        r#"{{"block.distance":0,"camera.x":{x},"camera.y":{y},"camera.z":{z},"camera.yaw":{yaw},"camera.pitch":{pitch},"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
    )
}

fn fixed(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let mut time = Duration::from_secs(3);
    let mut index = 0;
    for hour in &HOURS {
        for view in &VIEWS {
            scene.parameters(&pose(view, hour))?;
            for _ in 0..SETTLE {
                let image = submitted(&mut time, scene, device)?;
                scene.recycle(image);
            }
            let image = submitted(&mut time, scene, device)?;
            save(
                &image,
                output,
                &format!("{}-{}", view.0, hour.0),
                &mut timestamps,
                index,
                0,
                0,
            )?;
            scene.recycle(image);
            index += 1;
        }
    }
    Ok(())
}

/// Realtime sequence 1: walk from the courtyard through the doorway to the back wall and out again.
fn realtime_walk(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let (_, elevation, azimuth) = HOURS[1];
    let smooth = |s: f32| s * s * (3.0 - 2.0 * s);
    let at = |t: f32| {
        // 0..3.5s: walk in from z = -2.0 to z = -13.5; 3.5..4.5s: turn around; 4.5..7.5s: walk back out to z = -2.0.
        let (z, yaw) = if t < 3.5 {
            let s = smooth((t / 3.5).clamp(0.0, 1.0));
            (-2.0 - 11.5 * s, 0.0)
        } else if t < 4.5 {
            let s = smooth(((t - 3.5) / 1.0).clamp(0.0, 1.0));
            (-13.5, 180.0 * s)
        } else {
            let s = smooth(((t - 4.5) / 3.0).clamp(0.0, 1.0));
            (-13.5 + 11.5 * s, 180.0)
        };
        format!(
            r#"{{"block.distance":0,"camera.x":0.0,"camera.y":1.6,"camera.z":{z},"camera.yaw":{yaw},"camera.pitch":5,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
        )
    };
    scene.parameters(&at(0.0))?;
    for _ in 0..SETTLE {
        scene.step()?;
        let image = frame(scene, device)?;
        scene.recycle(image);
    }
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0;
    loop {
        let next = clock.next_opportunity();
        let seconds = next.scenario_time.as_secs_f64();
        #[expect(clippy::cast_possible_truncation, reason = "seconds of a short take")]
        scene.parameters(&at(seconds as f32))?;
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
        if seconds >= 7.5 {
            break;
        }
    }
    if count < 60 {
        return Err(format!("walk-door submitted only {count} frames").into());
    }
    Ok(())
}

/// Walk from the courtyard into the room at noon and stop at `inside-back`, then hold 3 s,
/// to verify newly entered probes converge cleanly without static blotches.
fn realtime_walk_noon(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let (_, elevation, azimuth) = HOURS[0];
    let smooth = |s: f32| s * s * (3.0 - 2.0 * s);
    let at = |t: f32| {
        let s = smooth((t / 3.5).clamp(0.0, 1.0));
        let x = 0.5 * s;
        let z = -2.0 - 8.2 * s;
        format!(
            r#"{{"block.distance":0,"camera.x":{x},"camera.y":1.6,"camera.z":{z},"camera.yaw":0,"camera.pitch":4,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
        )
    };
    scene.parameters(&at(0.0))?;
    for _ in 0..SETTLE {
        scene.step()?;
        let image = frame(scene, device)?;
        scene.recycle(image);
    }
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0;
    loop {
        let next = clock.next_opportunity();
        let seconds = next.scenario_time.as_secs_f64();
        #[expect(clippy::cast_possible_truncation, reason = "seconds of a short take")]
        scene.parameters(&at(seconds as f32))?;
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
        if seconds >= 6.5 {
            break;
        }
    }
    if count < 60 {
        return Err(format!("walk-noon submitted only {count} frames").into());
    }
    Ok(())
}

/// Realtime sequence 2: Sun moving from noon (60 deg) to dusk (2 deg) at true 60x speed
/// (6 hours = 360 s) from inside the room, recorded in three 10-second windows (noon, mid, dusk).
fn realtime_sun(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    // 6 hours (noon to dusk) at 60x speed = 360 seconds.
    const SWEEP_SECONDS: f32 = 360.0;
    const WINDOWS: [f32; 3] = [0.0, 175.0, 350.0];
    const WINDOW_LEN: f64 = 10.0;
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let at = |t: f32| {
        let u = (t / SWEEP_SECONDS).clamp(0.0, 1.0);
        let elevation = 60.0 - 58.0 * u;
        let azimuth = 200.0 + 60.0 * u;
        format!(
            r#"{{"block.distance":0,"camera.x":-2.2,"camera.y":1.6,"camera.z":-12.8,"camera.yaw":125,"camera.pitch":6,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
        )
    };
    let mut count = 0;
    for window_start in WINDOWS {
        scene.parameters(&at(window_start))?;
        for _ in 0..SETTLE {
            scene.step()?;
            let image = frame(scene, device)?;
            scene.recycle(image);
        }
        let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
        loop {
            let next = clock.next_opportunity();
            let seconds = next.scenario_time.as_secs_f64();
            #[expect(clippy::cast_possible_truncation, reason = "seconds of a short take")]
            scene.parameters(&at(window_start + seconds as f32))?;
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
            if seconds >= WINDOW_LEN {
                break;
            }
        }
    }
    if count < 180 {
        return Err(format!("sun-dusk submitted only {count} frames").into());
    }
    Ok(())
}

/// Stationary 6-second rest hold of an interior view after settling, to verify zero flicker.
fn realtime_rest(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
    view: &(&str, [f32; 3], f32, f32),
    hour: &(&str, f32, f32),
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    scene.parameters(&pose(view, hour))?;
    for _ in 0..(SETTLE * 2) {
        scene.step()?;
        let image = frame(scene, device)?;
        scene.recycle(image);
    }
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0;
    loop {
        let next = clock.next_opportunity();
        let seconds = next.scenario_time.as_secs_f64();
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
        if seconds >= 6.0 {
            break;
        }
    }
    if count < 60 {
        return Err(format!("rest hold submitted only {count} frames").into());
    }
    Ok(())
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
