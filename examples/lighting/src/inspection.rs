//! Mac inspection through the normal presenter and the T2 submitted-image tap: paired
//! fixed stills with the bounce off and at `Screen`, and one realtime walk with it on.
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
    sky::{SkyGame, headless_device},
};
use thrum_render::runtime::{CaptureLimits, SubmittedImage};

use lighting_scene::Indirect;

const EXTENT: [u32; 2] = [1920, 1080];
const WAIT: Duration = Duration::from_secs(15);
/// Frames each fixed shot runs after its cut, so occlusion and bounce history settle.
const SETTLE: usize = 40;
type Scene = Offscreen<SkyGame>;

/// The named views: eye, yaw right of north, pitch down.
pub(crate) const VIEWS: [(&str, [f32; 3], f32, f32); 4] = [
    ("courtyard", [0.0, 1.7, 15.0], 0.0, 6.0),
    ("red", [-1.0, 1.7, -4.5], 90.0, 24.0),
    ("grey", [-1.0, 1.7, 4.5], 90.0, 24.0),
    ("porch", [0.0, 1.4, -2.5], 0.0, -12.0),
];
/// The two hours: Sun elevation and azimuth.
pub(crate) const HOURS: [(&str, f32, f32); 2] = [("noon", 60.0, 200.0), ("low", 22.0, 250.0)];

pub(super) fn run(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir(output)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "{:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe()
                .map_err(|error| format!("inspection recipe: {error:?}"))?
        ),
    )?;
    for (name, indirect) in [("off", Indirect::Off), ("screen", Indirect::Screen)] {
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
        if indirect == Indirect::Screen {
            realtime(&mut scene, &device, &output.join("walk"))?;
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
    fs::create_dir(output)?;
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

fn realtime(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir(output)?;
    let mut timestamps = ledger(output)?;
    let (_, elevation, azimuth) = HOURS[1];
    // Hold the start so occlusion and bounce settle, then walk north past the red wall
    // looking at it, and turn west until it leaves the screen.
    let at = |t: f32| {
        let walk = ((t - 0.5) / 4.0).clamp(0.0, 1.0);
        let turn = ((t - 3.5) / 2.0).clamp(0.0, 1.0);
        let smooth = |s: f32| s * s * (3.0 - 2.0 * s);
        let z = 7.0 - 11.0 * smooth(walk);
        let yaw = 35.0 - 125.0 * smooth(turn);
        format!(
            r#"{{"block.distance":4.5,"camera.x":-2.0,"camera.y":1.7,"camera.z":{z},"camera.yaw":{yaw},"camera.pitch":12,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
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
        if seconds >= 6.0 {
            break;
        }
    }
    if count < 60 {
        return Err(format!("walk submitted only {count} frames").into());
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
