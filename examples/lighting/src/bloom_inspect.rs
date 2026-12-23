//! POST-PROCESS WP1 Mac Metal inspection and cost harness for the lighting courtyard.
//!
//! - `THRUM_BLOOM_INSPECT=<dir>`: paired `fixed` stills (bloom off & on, SDR & EDR) of the
//!   lamp at dusk, the metal sphere's highlight near and far and a high Sun, a `realtime` pan
//!   sequence across the lamp and sphere, and a `fixed` 60 Hz pan past the far sphere, whose
//!   highlight is a few pixels wide. `THRUM_BLOOM_RECONSTRUCTION` is `none` (the example's own
//!   default), `metalfx` or `taau`.
//! - `THRUM_BLOOM_COST=<dir>`: capture-off GPU pass timings at 1920x1080 and 3456x2234 on
//!   MetalFX and TAAU, with bloom off and on in alternated order.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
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
    present::SurfaceProfile,
    runtime::{CaptureLimits, SubmittedImage},
};

use lighting_scene::Indirect;

const EXTENT: [u32; 2] = [1920, 1080];
const FULLSCREEN_EXTENT: [u32; 2] = [3456, 2234];
const WAIT: Duration = Duration::from_secs(15);
const SETTLE: usize = 40;
const BLOOM_INTENSITY: f32 = 0.05;

type Scene = Offscreen<SkyGame>;

struct Shot {
    name: &'static str,
    eye: [f32; 3],
    yaw: f32,
    pitch: f32,
    elevation: f32,
    azimuth: f32,
}

const SHOTS: [Shot; 4] = [
    Shot {
        name: "lamp-dusk",
        eye: [1.5, 1.8, 3.8],
        yaw: -35.0,
        pitch: -5.0,
        elevation: -1.5,
        azimuth: 255.0,
    },
    Shot {
        name: "sphere-highlight",
        eye: [-0.2, 1.35, 5.2],
        yaw: 0.0,
        pitch: 18.0,
        elevation: 32.0,
        azimuth: 175.0,
    },
    Shot {
        name: "sphere-far",
        eye: [-0.2, 1.6, 13.0],
        yaw: 0.0,
        pitch: 5.0,
        elevation: 32.0,
        azimuth: 175.0,
    },
    Shot {
        name: "sun-high",
        eye: [1.5, 1.8, 12.0],
        yaw: 0.0,
        pitch: -25.0,
        elevation: 40.0,
        azimuth: 0.0,
    },
];

/// Frames of the far-sphere pan, at 60 Hz.
const FAR_PAN_FRAMES: usize = 90;
/// The part of each far-pan frame kept, centred on the picture.
const FAR_PAN_CROP: [u32; 2] = [800, 400];

/// The reconstruction a capture runs on.
#[derive(Clone, Copy)]
pub(super) enum Reconstruction {
    /// The example's own default.
    None,
    MetalFx,
    Taau,
}

impl std::str::FromStr for Reconstruction {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "none" => Ok(Self::None),
            "metalfx" => Ok(Self::MetalFx),
            "taau" => Ok(Self::Taau),
            other => Err(format!("expected none, metalfx or taau, not {other}")),
        }
    }
}

/// The lighting example on `reconstruction`.
fn courtyard(
    reconstruction: Reconstruction,
    bloom: bool,
) -> Result<SkyGame, Box<dyn std::error::Error>> {
    let game = lighting_scene::build_with_bloom(Indirect::Screen, bloom)?;
    Ok(match reconstruction {
        Reconstruction::None => game,
        Reconstruction::MetalFx => game.with_recipe_temporal_sampling(),
        Reconstruction::Taau => game.with_temporal_sampling(true),
    })
}

pub(super) fn run_inspect(
    output: &Path,
    reconstruction: Reconstruction,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let template = courtyard(reconstruction, true)?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "{:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\n",
            caps.adapter(),
            caps.recipe()
                .map_err(|error| format!("bloom inspection recipe: {error:?}"))?
        ),
    )?;

    for (arm, bloom) in [("off", false), ("on", true)] {
        // SDR surface stills + realtime pan (on bloom-on arm).
        let mut game = courtyard(reconstruction, bloom)?;
        let chain = game.observe_camera_chain();
        game.reload();
        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
        warm(&mut scene, &device)?;
        fs::write(
            output.join(format!("{arm}-selection.txt")),
            format!("{:?}\n", chain.selection()),
        )?;
        scene.enable_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 2,
                byte_allowance: 64 * 1024 * 1024,
            },
        )?;
        capture_sdr_stills(
            &mut scene,
            &device,
            bloom,
            &output.join(format!("sdr-{arm}")),
        )?;
        capture_far_pan(
            &mut scene,
            &device,
            bloom,
            &output.join(format!("pan-sphere-far-{arm}")),
        )?;
        if bloom {
            capture_realtime_pan(&mut scene, &device, &output.join("pan-lamp-sphere"))?;
        }
        if scene.omissions() != 0 {
            return Err(format!("{} submitted capture omissions", scene.omissions()).into());
        }
        drop(scene);

        // EDR surface (Rgba16Float) stills.
        let mut edr_game = courtyard(reconstruction, bloom)?;
        edr_game.reload();
        let mut edr_scene = Offscreen::with_surface(
            edr_game,
            &device,
            &caps,
            &queue,
            SurfaceProfile {
                format: wgpu::TextureFormat::Rgba16Float,
                extent: EXTENT,
            },
        )?;
        edr_scene.host_mut().set_display_headroom(4.0);
        warm(&mut edr_scene, &device)?;
        capture_edr_stills(
            &mut edr_scene,
            &device,
            &queue,
            bloom,
            &output.join(format!("edr-{arm}")),
        )?;
    }
    Ok(())
}

pub(super) fn run_cost(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(output)?;
    let template = lighting_scene::build_with_bloom(Indirect::Screen, true)?;
    let (device, queue, caps) = pollster::block_on(template.headless_device())?;
    let mut rows = Vec::new();

    for (extent_name, extent) in [("1080p", EXTENT), ("fullscreen", FULLSCREEN_EXTENT)] {
        for (recon_name, use_metalfx) in [("metalfx", true), ("taau", false)] {
            for (order, (arm, bloom)) in
                [("off", false), ("on", true), ("on", true), ("off", false)]
                    .into_iter()
                    .enumerate()
            {
                let base = lighting_scene::build_with_bloom(Indirect::Screen, bloom)?;
                let mut game = if use_metalfx {
                    base.with_recipe_temporal_sampling()
                } else {
                    base.with_temporal_sampling(true)
                };
                game.reload();
                let mut scene = Offscreen::new(game, &device, &caps, &queue, extent)?;
                warm(&mut scene, &device)?;
                let shot = &SHOTS[0];
                scene.parameters(&pose(
                    shot.eye,
                    shot.yaw,
                    shot.pitch,
                    shot.elevation,
                    shot.azimuth,
                    bloom,
                ))?;
                let mut time = Duration::from_secs(1);
                // Settle 24 frames, then record 64 timed frames.
                let mut frames = Vec::new();
                for i in 0..88usize {
                    let deadline = Instant::now() + WAIT;
                    while !scene.step_at(time)?.submitted {
                        if Instant::now() >= deadline {
                            return Err("cost frame was not submitted".into());
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    time += Duration::from_secs_f64(1.0 / 60.0);
                    wait(&device)?;
                    while let Some(sample) = scene.completed()? {
                        if i >= 24
                            && let Some(timings) = sample.gpu_pass_ns
                        {
                            let mut passes = BTreeMap::new();
                            for pass in timings.passes() {
                                if pass.name.starts_with("camera bloom ")
                                    || pass.name.as_ref() == "synthetic tone encode"
                                    || pass.name.as_ref() == "synthetic forward opaque"
                                {
                                    passes.insert(pass.name.to_string(), pass.nanoseconds);
                                }
                            }
                            let span = timings
                                .timed_pass_span_nanoseconds()
                                .unwrap_or_else(|| timings.sum());
                            frames.push((span, passes));
                        }
                    }
                }
                let mut json_frames = String::from("[");
                for (idx, (span, passes)) in frames.iter().enumerate() {
                    if idx > 0 {
                        json_frames.push(',');
                    }
                    let _ = write!(json_frames, "{{\"frame_gpu_ns\":{span},\"pass_gpu_ns\":{{");
                    for (pidx, (name, ns)) in passes.iter().enumerate() {
                        if pidx > 0 {
                            json_frames.push(',');
                        }
                        let _ = write!(json_frames, "\"{name}\":{ns}");
                    }
                    json_frames.push_str("}}");
                }
                json_frames.push(']');
                rows.push(format!(
                    "{{\"scene\":\"lighting\",\"extent_name\":\"{extent_name}\",\"extent\":[{},{}],\"reconstruction\":\"{recon_name}\",\"arm\":\"{arm}\",\"order\":{order},\"frames\":{json_frames}}}",
                    extent[0], extent[1]
                ));
            }
        }
    }
    let out_path = output.join("lighting-cost-mac-metal.json");
    let body = format!("{{\"runs\":[{}]}}\n", rows.join(","));
    fs::write(&out_path, body)?;
    Ok(())
}

fn warm(scene: &mut Scene, device: &wgpu::Device) -> Result<(), Box<dyn std::error::Error>> {
    let warm_until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < warm_until {
        scene.step_at(Duration::ZERO)?;
        wait(device)?;
        while scene.completed()?.is_some() {}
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

fn next_image(scene: &mut Scene, device: &wgpu::Device) -> Result<SubmittedImage, String> {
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

fn step_submitted(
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
    Ok(next_image(scene, device)?)
}

fn pose(eye: [f32; 3], yaw: f32, pitch: f32, elev: f32, azim: f32, bloom: bool) -> String {
    let intensity = if bloom { BLOOM_INTENSITY } else { 0.0 };
    format!(
        r#"{{"block.distance":0,"bloom.intensity":{intensity},"camera.x":{},"camera.y":{},"camera.z":{},"camera.yaw":{yaw},"camera.pitch":{pitch},"sun.elevation":{elev},"sun.azimuth":{azim}}}"#,
        eye[0], eye[1], eye[2]
    )
}

fn capture_sdr_stills(
    scene: &mut Scene,
    device: &wgpu::Device,
    bloom: bool,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    let mut time = Duration::ZERO;
    for shot in &SHOTS {
        scene.parameters(&pose(
            shot.eye,
            shot.yaw,
            shot.pitch,
            shot.elevation,
            shot.azimuth,
            bloom,
        ))?;
        let mut last = None;
        for _ in 0..SETTLE {
            if let Some(prev) = last.take() {
                scene.recycle(prev);
            }
            last = Some(step_submitted(&mut time, scene, device)?);
        }
        let image = last.ok_or("no settled SDR still")?;
        fs::write(dir.join(format!("{}.rgba", shot.name)), &image.rgba)?;
        scene.recycle(image);
    }
    Ok(())
}

fn capture_edr_stills(
    scene: &mut Scene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    bloom: bool,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    let mut time = Duration::ZERO;
    for shot in &SHOTS {
        scene.parameters(&pose(
            shot.eye,
            shot.yaw,
            shot.pitch,
            shot.elevation,
            shot.azimuth,
            bloom,
        ))?;
        for _ in 0..SETTLE {
            let deadline = Instant::now() + WAIT;
            while !scene.step_at(time)?.submitted {
                if Instant::now() >= deadline {
                    return Err("EDR frame was not submitted".into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            time += Duration::from_secs_f64(1.0 / 60.0);
            wait(device)?;
            while scene.completed()?.is_some() {}
        }
        let raw = readback_rgba16f(device, queue, scene.surface_texture(), EXTENT)?;
        fs::write(dir.join(format!("{}.rgba16f", shot.name)), &raw)?;
    }
    Ok(())
}

/// Pan at 4 degrees a second past the far sphere, whose highlight crosses the pixel grid.
fn capture_far_pan(
    scene: &mut Scene,
    device: &wgpu::Device,
    bloom: bool,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    let shot = &SHOTS[2];
    let mut raw = BufWriter::new(File::create(dir.join("frames.rgba"))?);
    let mut time = Duration::ZERO;
    let mut yaw = -3.0_f32;
    for frame in 0..SETTLE + FAR_PAN_FRAMES {
        scene.parameters(&pose(
            shot.eye,
            yaw,
            shot.pitch,
            shot.elevation,
            shot.azimuth,
            bloom,
        ))?;
        let image = step_submitted(&mut time, scene, device)?;
        if frame >= SETTLE {
            yaw += 4.0 / 60.0;
            let [width, height] = FAR_PAN_CROP;
            let first = ((EXTENT[1] - height) / 2) as usize;
            let left = ((EXTENT[0] - width) / 2 * 4) as usize;
            let (rows, _) = image.rgba.as_chunks::<{ EXTENT[0] as usize * 4 }>();
            for row in rows.iter().skip(first).take(height as usize) {
                raw.write_all(&row[left..left + width as usize * 4])?;
            }
        }
        scene.recycle(image);
    }
    raw.flush()?;
    Ok(())
}

fn capture_realtime_pan(
    scene: &mut Scene,
    device: &wgpu::Device,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    // Pan smoothly across the lamp at dusk and the metal sphere (4 seconds @ 30 Hz = 120 frames).
    let start_pose = pose([1.2, 1.65, 5.2], -40.0, 2.0, 5.0, 250.0, true);
    scene.parameters(&start_pose)?;
    let mut time = Duration::ZERO;
    for _ in 0..24 {
        let img = step_submitted(&mut time, scene, device)?;
        scene.recycle(img);
    }
    let mut raw = BufWriter::new(File::create(dir.join("frames.rgba"))?);
    let mut times = BufWriter::new(File::create(dir.join("times.tsv"))?);
    writeln!(times, "frame\tsubmission\ttick\tphase\telapsed_ms")?;
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut count = 0usize;
    loop {
        let next = clock.next_opportunity();
        let seconds = next.scenario_time.as_secs_f64();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "normalized 4 s pan parameter"
        )]
        let t = (seconds / 4.0).clamp(0.0, 1.0) as f32;
        let yaw = -40.0 + 48.0 * t;
        let pitch = 2.0 + 8.0 * t;
        scene.parameters(&pose([1.2, 1.65, 5.2], yaw, pitch, 5.0, 250.0, true))?;
        if scene.step_for(&next)?.submitted {
            let image = next_image(scene, device)?;
            raw.write_all(&image.rgba)?;
            writeln!(
                times,
                "{count}\t{}\t{}\t{:.3}\t{:.3}",
                image.sample.submission_order,
                image.sample.tick,
                image.sample.display_phase,
                image.submitted_elapsed.as_secs_f64() * 1000.0
            )?;
            scene.recycle(image);
            count += 1;
        }
        if seconds >= 4.0 {
            break;
        }
    }
    raw.flush()?;
    times.flush()?;
    Ok(())
}

fn readback_rgba16f(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    [width, height]: [u32; 2],
) -> Result<Vec<u8>, String> {
    let row_bytes = width * 8;
    let padded_row =
        row_bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bloom edr readback"),
        size: u64::from(padded_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let submission = queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(WAIT),
        })
        .map_err(|e| format!("edr readback poll: {e}"))?;
    rx.recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("edr map: {e}"))?;
    let mapped = slice
        .get_mapped_range()
        .map_err(|e| format!("edr range: {e}"))?;
    let mut out = Vec::with_capacity((row_bytes * height) as usize);
    for row in 0..height as usize {
        let start = row * padded_row as usize;
        out.extend_from_slice(&mapped[start..start + row_bytes as usize]);
    }
    drop(mapped);
    buffer.unmap();
    Ok(out)
}
