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
    sky::{ReflectionsRequest, SkyGame},
};
use thrum_render::runtime::{CaptureLimits, SubmittedImage};

use lighting_scene::{Indirect, SceneOptions};

const EXTENT: [u32; 2] = [1920, 1080];
const WAIT: Duration = Duration::from_secs(15);
/// Frames each fixed shot runs after its cut so probes, occlusion and bounce settle.
const SETTLE: usize = 64;
pub(super) type Scene = Offscreen<SkyGame>;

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

pub(super) fn wait(device: &wgpu::Device) -> Result<(), String> {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(WAIT),
        })
        .map_err(|error| format!("wait for Metal: {error}"))?;
    Ok(())
}

pub(super) fn frame(scene: &mut Scene, device: &wgpu::Device) -> Result<SubmittedImage, String> {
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

pub(super) fn submitted(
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

pub(super) fn ledger(output: &Path) -> std::io::Result<BufWriter<File>> {
    let mut out = BufWriter::new(File::create(output.join("frames.csv"))?);
    writeln!(
        out,
        "file,opportunity,scenario_ns,skipped,submission,tick,phase,submitted_elapsed_ns,copy_gpu_ns"
    )?;
    Ok(out)
}

pub(super) fn save(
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

/// WP3.3 Mac inspection: paired `fixed` stills with transmission off and on (Sun behind,
/// beside and in front of the leaf row and cloth panel) plus a 6 s `realtime` sequence
/// circling the row of leaves at a low Sun.
pub(super) fn run_wp3(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let template = lighting_scene::build_with_options(SceneOptions {
        indirect: Indirect::Screen,
        transmission: true,
        stand: false,
        reflections: ReflectionsRequest::Off,
    })?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "{:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe()
                .map_err(|error| format!("inspection recipe: {error:?}"))?
        ),
    )?;
    // Sun behind (azimuth 10, elevation 18), beside (azimuth 92, elevation 22), in front (azimuth 190, elevation 24).
    let shots: [(&str, f32, f32); 3] = [
        ("behind", 18.0, 10.0),
        ("beside", 22.0, 92.0),
        ("front", 24.0, 190.0),
    ];
    for (arm, transmission) in [("off", false), ("on", true)] {
        let mut game = lighting_scene::build_with_options(SceneOptions {
            indirect: Indirect::Screen,
            transmission,
            stand: false,
            reflections: ReflectionsRequest::Off,
        })?;
        game.reload();
        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
        let warm_until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < warm_until {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }
        scene.enable_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 2,
                byte_allowance: 64 * 1024 * 1024,
            },
        )?;
        let arm_dir = output.join(arm);
        fs::create_dir_all(&arm_dir)?;
        let mut timestamps = ledger(&arm_dir)?;
        let mut time = Duration::from_secs(3);
        for (index, &(name, elevation, azimuth)) in shots.iter().enumerate() {
            let params = format!(
                r#"{{"block.distance":0,"camera.x":0.15,"camera.y":1.38,"camera.z":17.35,"camera.yaw":0.0,"camera.pitch":2.0,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
            );
            scene.parameters(&params)?;
            for _ in 0..SETTLE {
                let image = submitted(&mut time, &mut scene, &device)?;
                scene.recycle(image);
            }
            let image = submitted(&mut time, &mut scene, &device)?;
            save(
                &image,
                &arm_dir,
                name,
                &mut timestamps,
                u32::try_from(index).unwrap_or(0),
                0,
                0,
            )?;
            scene.recycle(image);
        }
        if transmission {
            realtime_circle_leaves(&mut scene, &device, &output.join("circle"))?;
        }
        if scene.omissions() != 0 {
            return Err(format!("{} submitted capture omissions", scene.omissions()).into());
        }
    }
    Ok(())
}

/// Realtime sequence: orbit 360 degrees around the row of leaves at a low Sun so the glow
/// rises and falls smoothly as the Sun passes behind the leaves.
fn realtime_circle_leaves(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let center = [-0.25_f32, 1.32_f32, 14.0_f32];
    let radius = 3.25_f32;
    let elevation = 18.0_f32;
    let azimuth = 10.0_f32;
    let at = |t: f32| {
        let theta = (t / 6.0).clamp(0.0, 1.0) * std::f32::consts::TAU;
        let x = center[0] + radius * theta.sin();
        let z = center[2] + radius * theta.cos();
        let yaw = (-theta.to_degrees()).rem_euclid(360.0);
        let yaw = if yaw > 180.0 { yaw - 360.0 } else { yaw };
        format!(
            r#"{{"block.distance":0,"camera.x":{x},"camera.y":1.42,"camera.z":{z},"camera.yaw":{yaw},"camera.pitch":2.0,"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
        )
    };
    scene.parameters(&at(0.0))?;
    for _ in 0..SETTLE {
        scene.step()?;
        let image = frame(scene, device)?;
        scene.recycle(image);
    }
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0_u32;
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
        return Err(format!("circle sequence submitted only {count} frames").into());
    }
    Ok(())
}

/// WP3.5 Metal cost record: 20,000 leaf cards filling the view at 1280 x 720, capture off,
/// measuring `synthetic forward opaque` and the frame's timed span with transmission off and on.
pub(super) fn run_wp3_cost(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    const COST_EXTENT: [u32; 2] = [1280, 720];
    const MEASURED_FRAMES: usize = 96;

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let template = lighting_scene::build_with_options(SceneOptions {
        indirect: Indirect::Screen,
        transmission: true,
        stand: true,
        reflections: ReflectionsRequest::Off,
    })?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    let pose = r#"{"block.distance":0,"camera.x":0.0,"camera.y":2.65,"camera.z":16.5,"camera.yaw":0.0,"camera.pitch":2.0,"sun.elevation":22.0,"sun.azimuth":10.0}"#;

    let mut runs = Vec::new();
    for (order, (arm, transmission)) in [("off", false), ("on", true), ("on", true), ("off", false)]
        .into_iter()
        .enumerate()
    {
        let mut game = lighting_scene::build_with_options(SceneOptions {
            indirect: Indirect::Screen,
            transmission,
            stand: true,
            reflections: ReflectionsRequest::Off,
        })?;
        game.reload();
        let mut scene = Offscreen::new(game, &device, &caps, &queue, COST_EXTENT)?;
        scene.parameters(pose)?;
        // Warm up residency and shaders (capture stays OFF).
        let warm_until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < warm_until {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }
        for _ in 0..16 {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }

        let load_before = loadavg();
        let mut spans_ms = Vec::with_capacity(MEASURED_FRAMES);
        let mut passes_ms: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut time = Duration::from_secs(3);
        while spans_ms.len() < MEASURED_FRAMES {
            scene.step_at(time)?;
            time += Duration::from_secs_f64(1.0 / 60.0);
            wait(&device)?;
            while let Some(sample) = scene.completed()? {
                if let Some(gpu) = sample.gpu_pass_ns {
                    if let Some(span) = gpu.timed_pass_span_nanoseconds() {
                        spans_ms.push(span / 1e6);
                    }
                    for pass in gpu.passes() {
                        passes_ms
                            .entry(pass.name.to_string())
                            .or_default()
                            .push(pass.nanoseconds / 1e6);
                    }
                }
            }
        }
        let load_after = loadavg();

        let mut medians = BTreeMap::new();
        medians.insert("timed span".to_owned(), median(&mut spans_ms));
        for (name, mut values) in passes_ms {
            medians.insert(name, median(&mut values));
        }
        runs.push((order, arm, load_before, load_after, medians));
    }

    let mut json = String::from("{\n");
    json.push_str("  \"target\": \"mac-metal\",\n");
    json.push_str("  \"extent\": [1280, 720],\n");
    json.push_str("  \"capture\": false,\n");
    json.push_str("  \"leaf_cards\": 20000,\n");
    json.push_str("  \"runs\": [\n");
    for (idx, (order, arm, lb, la, medians)) in runs.iter().enumerate() {
        let comma = if idx + 1 == runs.len() { "" } else { "," };
        json.push_str("    {\n");
        let _ = writeln!(json, "      \"order\": {order},");
        let _ = writeln!(json, "      \"arm\": \"{arm}\",");
        let _ = writeln!(
            json,
            "      \"load_before\": [{:.3}, {:.3}, {:.3}],",
            lb[0], lb[1], lb[2]
        );
        let _ = writeln!(
            json,
            "      \"load_after\": [{:.3}, {:.3}, {:.3}],",
            la[0], la[1], la[2]
        );
        json.push_str("      \"medians_ms\": {\n");
        for (p_idx, (name, value)) in medians.iter().enumerate() {
            let p_comma = if p_idx + 1 == medians.len() { "" } else { "," };
            let _ = writeln!(json, "        \"{name}\": {value:.4}{p_comma}");
        }
        json.push_str("      }\n");
        let _ = writeln!(json, "    }}{comma}");
    }
    json.push_str("  ],\n");
    json.push_str("  \"investigations\": {}\n");
    json.push_str("}\n");
    fs::write(output, json)?;
    Ok(())
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        f64::midpoint(values[mid - 1], values[mid])
    }
}

fn loadavg() -> [f64; 3] {
    let mut avg = [0.0_f64; 3];
    if let Ok(out) = std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for (slot, token) in avg
            .iter_mut()
            .zip(text.trim().trim_matches(['{', '}']).split_whitespace())
        {
            if let Ok(value) = token.parse::<f64>() {
                *slot = value;
            }
        }
    }
    avg
}

/// WP4.3 Mac inspection: paired `fixed` stills (`off` vs `screen`) of the wet strip with posts
/// and wall behind it, the polished floor in the room, and the metal sphere, at noon and at a
/// low Sun; plus a 6 s `realtime` sequence walking along the wet strip, turning, and looking
/// down until the wall leaves the screen, with the mover crossing.
pub(super) fn run_wp4(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let template = lighting_scene::build_with_options(SceneOptions {
        indirect: Indirect::Screen,
        transmission: true,
        stand: false,
        reflections: ReflectionsRequest::Screen,
    })?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "{:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe()
                .map_err(|error| format!("inspection recipe: {error:?}"))?
        ),
    )?;
    let views: [(&str, [f32; 3], f32, f32); 3] = [
        ("wet-strip", [0.0, 1.45, 7.2], 0.0, 10.0),
        ("polished-floor", [-1.4, 1.35, -13.6], 158.0, 12.0),
        ("metal-sphere", [-0.6, 1.25, 4.4], -38.0, 8.0),
    ];
    let hours: [(&str, f32, f32); 2] = [("noon", 60.0, 200.0), ("low", 22.0, 245.0)];
    for (arm, reflections) in [
        ("off", ReflectionsRequest::Off),
        ("screen", ReflectionsRequest::Screen),
    ] {
        let mut game = lighting_scene::build_with_options(SceneOptions {
            indirect: Indirect::Screen,
            transmission: true,
            stand: false,
            reflections,
        })?;
        let sel = game.observe_reflections();
        game.reload();
        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
        let warm_until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < warm_until {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }
        fs::write(
            output.join(format!("{arm}-selection.txt")),
            format!("{:?}\n", sel.selection()),
        )?;
        scene.enable_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 2,
                byte_allowance: 64 * 1024 * 1024,
            },
        )?;
        let dir = output.join(arm);
        fs::create_dir_all(&dir)?;
        let mut timestamps = ledger(&dir)?;
        let mut time = Duration::from_secs(3);
        let mut index = 0;
        for hour in &hours {
            for view in &views {
                scene.parameters(&pose(view, hour))?;
                for _ in 0..SETTLE {
                    let image = submitted(&mut time, &mut scene, &device)?;
                    scene.recycle(image);
                }
                let image = submitted(&mut time, &mut scene, &device)?;
                save(
                    &image,
                    &dir,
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
        if reflections == ReflectionsRequest::Screen {
            realtime_walk_wet(&mut scene, &device, &output.join("walk-wet"))?;
        }
        if scene.omissions() != 0 {
            return Err(format!("{} submitted capture omissions", scene.omissions()).into());
        }
    }
    Ok(())
}

fn realtime_walk_wet(
    scene: &mut Scene,
    device: &wgpu::Device,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let mut timestamps = ledger(output)?;
    let smooth = |s: f32| {
        let t = s.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let at = |t: f32| {
        // Walk north along the wet strip, turn right, then pitch down until the wall leaves the screen.
        let walk = smooth((t - 0.3) / 3.2);
        let turn = smooth((t - 2.2) / 1.8);
        let look_down = smooth((t - 3.6) / 2.0);
        let x = -0.3 + 0.5 * turn;
        let z = 7.0 - 5.5 * walk;
        let yaw = 24.0 * turn;
        let pitch = 10.0 + 38.0 * look_down;
        format!(
            r#"{{"block.distance":4.5,"camera.x":{x},"camera.y":1.45,"camera.z":{z},"camera.yaw":{yaw},"camera.pitch":{pitch},"sun.elevation":22.0,"sun.azimuth":245.0}}"#
        )
    };
    scene.parameters(&at(0.0))?;
    let mut warm = Duration::from_secs(3);
    for _ in 0..SETTLE {
        let image = submitted(&mut warm, scene, device)?;
        scene.recycle(image);
    }
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0_u32;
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
        return Err(format!("walk-wet submitted only {count} frames").into());
    }
    Ok(())
}

/// WP4.5 Metal cost record for the lighting example looking along the wet strip at 1280 x 720,
/// capture off, measuring `synthetic forward opaque`, `screen-space reflection frame copy` and
/// `timed span` with reflections off and at `Screen`.
pub(super) fn run_wp4_cost(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    const COST_EXTENT: [u32; 2] = [1280, 720];
    const MEASURED_FRAMES: usize = 96;

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let template = lighting_scene::build_with_options(SceneOptions {
        indirect: Indirect::Screen,
        transmission: true,
        stand: false,
        reflections: ReflectionsRequest::Screen,
    })?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    let pose = r#"{"block.distance":0,"camera.x":0.0,"camera.y":1.45,"camera.z":7.2,"camera.yaw":0.0,"camera.pitch":10.0,"sun.elevation":22.0,"sun.azimuth":245.0}"#;

    let mut runs = Vec::new();
    for (order, (arm, reflections)) in [
        ("off", ReflectionsRequest::Off),
        ("screen", ReflectionsRequest::Screen),
        ("screen", ReflectionsRequest::Screen),
        ("off", ReflectionsRequest::Off),
    ]
    .into_iter()
    .enumerate()
    {
        let mut game = lighting_scene::build_with_options(SceneOptions {
            indirect: Indirect::Screen,
            transmission: true,
            stand: false,
            reflections,
        })?;
        game.reload();
        let mut scene = Offscreen::new(game, &device, &caps, &queue, COST_EXTENT)?;
        scene.parameters(pose)?;
        let warm_until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < warm_until {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }
        for _ in 0..16 {
            scene.step_at(Duration::ZERO)?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }

        let load_before = loadavg();
        let mut spans_ms = Vec::with_capacity(MEASURED_FRAMES);
        let mut passes_ms: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut time = Duration::from_secs(3);
        while spans_ms.len() < MEASURED_FRAMES {
            scene.step_at(time)?;
            time += Duration::from_secs_f64(1.0 / 60.0);
            wait(&device)?;
            while let Some(sample) = scene.completed()? {
                if let Some(gpu) = sample.gpu_pass_ns {
                    if let Some(span) = gpu.timed_pass_span_nanoseconds() {
                        spans_ms.push(span / 1e6);
                    }
                    for pass in gpu.passes() {
                        passes_ms
                            .entry(pass.name.to_string())
                            .or_default()
                            .push(pass.nanoseconds / 1e6);
                    }
                }
            }
        }
        let load_after = loadavg();

        let mut medians = BTreeMap::new();
        medians.insert("timed span".to_owned(), median(&mut spans_ms));
        for (name, mut values) in passes_ms {
            medians.insert(name, median(&mut values));
        }
        runs.push((order, arm, load_before, load_after, medians));
    }

    let mut json = String::from("{\n");
    json.push_str("  \"scene\": \"wet-strip\",\n");
    json.push_str("  \"target\": \"mac-metal\",\n");
    json.push_str("  \"extent\": [1280, 720],\n");
    json.push_str("  \"capture\": false,\n");
    json.push_str("  \"runs\": [\n");
    for (idx, (order, arm, lb, la, medians)) in runs.iter().enumerate() {
        let comma = if idx + 1 == runs.len() { "" } else { "," };
        json.push_str("    {\n");
        let _ = writeln!(json, "      \"order\": {order},");
        let _ = writeln!(json, "      \"arm\": \"{arm}\",");
        let _ = writeln!(
            json,
            "      \"load_before\": [{:.3}, {:.3}, {:.3}],",
            lb[0], lb[1], lb[2]
        );
        let _ = writeln!(
            json,
            "      \"load_after\": [{:.3}, {:.3}, {:.3}],",
            la[0], la[1], la[2]
        );
        json.push_str("      \"medians_ms\": {\n");
        for (p_idx, (name, value)) in medians.iter().enumerate() {
            let p_comma = if p_idx + 1 == medians.len() { "" } else { "," };
            let _ = writeln!(json, "        \"{name}\": {value:.4}{p_comma}");
        }
        json.push_str("      }\n");
        let _ = writeln!(json, "    }}{comma}");
    }
    json.push_str("  ]\n");
    json.push_str("}\n");
    fs::write(output, json)?;
    Ok(())
}
