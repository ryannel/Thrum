//! LIGHTING WP1/WP2: capture-off GPU timestamps for one held pose of the cooked valley or exit
//! scene at 1280 × 720, plus optional settled still capture for valley visual inspection.
//! The launch selects the arm through the proving ground's own `THRUM_AMBIENT_OCCLUSION`,
//! `THRUM_GLOBAL_ILLUMINATION` and `THRUM_RECIPE` values; the record names the occlusion gather,
//! bounce resolve, probe volume passes and forward pass, the frame's timed span, and when probes
//! are active, the rays traced per frame and bytes held by the volume.
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use thrum_render::{
    capabilities::{DeviceCapabilities, DeviceProfile, DeviceRecipe, HardwareRequest},
    present::SurfaceProfile,
    runtime::{CaptureLimits, FrameConfig, SurfaceOutput},
};
use v1_game::{GameHost as _, controls::GameControls};

const EXTENT: [u32; 2] = [1280, 720];
const SETTLED_FRAMES: usize = 96;

fn main() -> Result<(), String> {
    pollster::block_on(measure())
}

/// The named passes the record keeps; `--all` keeps every pass
/// for an investigation of the timed span.
fn timed(name: &str) -> bool {
    name.starts_with("screen-space ")
        || name.starts_with("probe volume ")
        || name == "synthetic forward opaque"
}

async fn open_metal_device(
    apple_tile: bool,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue, DeviceCapabilities), String> {
    let gpu = thrum_test_support::gpu("lighting cost", Some(wgpu::Backend::Metal))
        .ok_or("Metal unavailable")?;
    if apple_tile {
        let hardware = HardwareRequest::parse("ray-query").map_err(|e| format!("{e:?}"))?;
        let opened = DeviceRecipe {
            profile: DeviceProfile::Portable,
            generation: 1,
            hardware: &hardware,
            ..DeviceRecipe::default()
        }
        .open_admitted(&gpu.instance, &gpu.adapter)
        .await
        .map_err(|e| format!("open ray-query Metal device: {e:?}"))?;
        let caps = opened
            .capabilities
            .with_recipe_override("apple-tile")
            .map_err(|e| format!("apple-tile recipe: {e:?}"))?;
        Ok((gpu.adapter, opened.device, opened.queue, caps))
    } else {
        let (device, queue) = gpu.device(
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        );
        let adapter = gpu.adapter;
        let caps = DeviceCapabilities::capture(&adapter, &device, 1);
        Ok((adapter, device, queue, caps))
    }
}

#[expect(
    clippy::print_stdout,
    reason = "measurement executable emits a JSON record"
)]
async fn measure() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("expected a parameter file")?;
    let mut all = false;
    let mut apple_tile = false;
    let mut still_out: Option<PathBuf> = None;
    while let Some(flag) = args.next() {
        if flag == "--all" {
            all = true;
        } else if flag == "--apple-tile" {
            apple_tile = true;
        } else if flag == "--still" {
            let out = args.next().ok_or("expected output path after --still")?;
            still_out = Some(PathBuf::from(out));
        }
    }
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut controls = GameControls::new().map_err(|error| error.to_string())?;
    let report = controls
        .model_mut()
        .apply_file(&text)
        .map_err(|error| error.to_string())?;
    if !report.problems.is_empty() || controls.take_edits().paused != Some(true) {
        return Err(format!("parameter file refused: {report}"));
    }
    let state = controls.replay();
    let (adapter, device, queue, caps) = open_metal_device(apple_tile).await?;
    let profile = SurfaceProfile {
        format: wgpu::TextureFormat::Bgra8Unorm,
        extent: EXTENT,
    };
    let output = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lighting cost offscreen output"),
        size: wgpu::Extent3d {
            width: EXTENT[0],
            height: EXTENT[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: profile.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = output.create_view(&wgpu::TextureViewDescriptor::default());
    let surface = SurfaceOutput {
        view: &view,
        extent: EXTENT,
    };
    let mut host = v1_game::selected_setup()?
        .prepare(
            &device,
            &queue,
            &caps,
            FrameConfig {
                render_extent: EXTENT,
                surface: Some(profile),
            },
        )
        .await?;
    let content = v1_game::attach_cooked_scene(&mut host)?.ok_or("needs a cooked scene")?;
    host.world_mut().pause()?;
    host.set_time_of_day(state.time_of_day.ok_or("missing solar time")?)?;
    host.set_camera_yaw(state.camera_yaw.ok_or("missing yaw")?)?;
    host.set_camera_pitch(state.camera_pitch.ok_or("missing pitch")?)?;
    if still_out.is_some() {
        host.enable_submitted_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 2,
                byte_allowance: 32 * 1024 * 1024,
            },
        )
        .map_err(|error| error.to_string())?;
    }
    let mut frames = Vec::new();
    let mut resident_count = 0usize;
    let target_resident = if still_out.is_some() {
        48
    } else {
        SETTLED_FRAMES
    };
    for index in 0..1200_u32 {
        let elapsed = Duration::from_secs_f64(f64::from(index) / 60.0);
        let resident = {
            let stats = content.lock().map_err(|error| error.to_string())?;
            if !stats.errors.is_empty() {
                return Err(format!("cooked scene errors: {:?}", stats.errors));
            }
            stats.drawn.is_some()
        };
        let report = host
            .drive(elapsed, Some(&surface))
            .map_err(|error| error.to_string())?;
        if report.submitted {
            if !report.surface_presented {
                return Err("GPU submission omitted offscreen output".to_owned());
            }
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|error| error.to_string())?;
            while let Some(sample) = host.poll_completed().map_err(|error| error.to_string())? {
                if let Some(timings) = sample.gpu_pass_ns {
                    let pass_ns: BTreeMap<_, _> = timings
                        .passes()
                        .iter()
                        .filter(|pass| all || timed(&pass.name))
                        .map(|pass| (pass.name.to_string(), pass.nanoseconds))
                        .collect();
                    frames.push(serde_json::json!({
                        "resident": resident,
                        "frame_gpu_ns": timings.timed_pass_span_nanoseconds(),
                        "pass_gpu_ns": pass_ns,
                    }));
                }
            }
            if resident {
                resident_count += 1;
            }
            if let Some(out_path) = &still_out {
                while let Some(image) = host.try_submitted_image().map_err(|e| e.to_string())? {
                    if resident_count >= target_resident {
                        if let Some(parent) = out_path.parent() {
                            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        std::fs::write(out_path, &image.rgba).map_err(|e| e.to_string())?;
                        println!(
                            "{}",
                            serde_json::json!({
                                "still": out_path.display().to_string(),
                                "extent": EXTENT,
                                "recipe": format!("{:?}", caps.recipe().map_err(|e| format!("{e:?}"))?),
                                "global_illumination": format!("{:?}", host.global_illumination_selection()),
                                "probe_volume": host.probe_volume_stats().map(|(rays, bytes)| serde_json::json!({
                                    "rays_per_frame": rays,
                                    "memory_bytes": bytes,
                                })),
                            })
                        );
                        return Ok(());
                    }
                    host.recycle_submitted_image(image);
                }
            }
        }
        if still_out.is_none()
            && frames.iter().filter(|row| row["resident"] == true).count() >= target_resident
        {
            let [pitch, yaw] = host.camera_orientation();
            println!(
                "{}",
                serde_json::json!({
                    "completed": true, "backend": "Metal", "adapter": adapter.get_info().name,
                    "extent": EXTENT, "capture": false,
                    "reconstruction": format!("{:?}", host.reconstruction()),
                    "recipe": format!("{:?}", caps.recipe().map_err(|error| format!("{error:?}"))?),
                    "global_illumination": format!("{:?}", host.global_illumination_selection()),
                    "probe_volume": host.probe_volume_stats().map(|(rays, bytes)| serde_json::json!({
                        "rays_per_frame": rays,
                        "memory_bytes": bytes,
                    })),
                    "solar_hours": host.time_of_day() * 24.0,
                    "yaw": yaw.to_degrees(), "pitch": pitch.to_degrees(),
                    "frames": frames,
                })
            );
            return Ok(());
        }
        if !resident {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    Err("did not complete the cooked scene measurement".to_owned())
}
