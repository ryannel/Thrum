use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use thrum_app::{Game as _, offscreen::Offscreen};
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use crate::Key;

use super::super::hosted::{DeviceEvent, ScreenEdits};
use super::{Hosted, wait_frames};

type Failure = Box<dyn std::error::Error>;

pub(super) fn record(
    hosted: Hosted,
    output: &Path,
    name: &str,
    realtime: bool,
    edit: Option<&Path>,
) -> Result<(), Failure> {
    fs::create_dir_all(output)?;
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let arm = hosted.input();
    let mut offscreen = Offscreen::new(hosted, &device, &capabilities, &queue, [640, 360])?;
    offscreen.enable_capture(1)?;
    let interval = Duration::from_nanos(16_666_667);
    let start = Instant::now();
    let mut pictures = Vec::with_capacity(128);
    let mut pixels = Vec::with_capacity(128);
    let mut states = Vec::new();
    let mut inputs = Vec::new();
    let mut dropped = None;
    let edit = edit.map(fs::read).transpose()?;
    let edit: Option<[std::path::PathBuf; 2]> =
        edit.as_deref().map(serde_json::from_slice).transpose()?;
    for frame in 0..128 {
        let target = interval * (frame + 1);
        if realtime {
            std::thread::sleep(target.saturating_sub(start.elapsed()));
        }
        let now = if realtime { start.elapsed() } else { target };
        if frame == 24
            && let Some([original, edited]) = &edit
        {
            let stage = original.with_extension("editing");
            fs::copy(edited, &stage)?;
            fs::rename(stage, original)?;
            inputs.push(
                serde_json::json!({"frame": frame, "asset": "roofs/roofs.png", "action": "save"}),
            );
        }
        let mut key = |code, down| {
            arm.lock()
                .expect("capture input")
                .push(DeviceEvent::Key(code, down));
            inputs.push(serde_json::json!({"frame":frame,"key":format!("{code:?}"),"down":down}));
        };
        let mut tap = |code| {
            key(code, true);
            key(code, false);
        };
        if name == "Skylark" {
            match frame {
                4 => key(Key::D, true),
                16 => tap(Key::Space),
                33 | 46 => tap(Key::Escape),
                53 | 64 => tap(Key::Tab),
                71 => tap(Key::R),
                99 => tap(Key::T),
                112 => tap(Key::M),
                _ => {}
            }
            if frame == 90 {
                arm.lock()
                    .expect("capture input")
                    .push(DeviceEvent::Rewind(22));
            }
        } else {
            match frame {
                8 => key(Key::D, true),
                38 => {
                    key(Key::D, false);
                    key(Key::A, true);
                }
                72 => key(Key::A, false),
                _ => {}
            }
        }

        if !realtime && name == "Skylark" && frame == 16 {
            let host = offscreen.host_mut();
            Hosted::apply(host, ScreenEdits)?;
            let report = host.advance(now)?.encode_scene()?.skip();
            if report.submitted || !report.dropped_view {
                return Err("the encoded jump picture did not drop".into());
            }
            let _ = Hosted::readback(host);
            dropped = Some(host.world().witness());
        } else {
            let report = offscreen.step_at(now)?;
            if !realtime && !report.submitted {
                return Err(format!("fixed frame {frame} did not submit: {report:?}").into());
            }
        }
        if realtime {
            offscreen.completed()?;
        } else {
            wait_frames(&mut offscreen)?;
        }
        states.push(offscreen.host().world().witness());
        drain(&mut offscreen, &mut pictures, &mut pixels)?;
    }
    wait_frames(&mut offscreen)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    let submitted = offscreen.last_submission().map_or(0, |index| index + 1);
    while pictures.len() < usize::try_from(submitted)? && Instant::now() < deadline {
        offscreen.completed()?;
        drain(&mut offscreen, &mut pictures, &mut pixels)?;
        std::thread::sleep(Duration::from_millis(1));
    }
    let omissions = offscreen.omissions();
    if omissions > u64::from(dropped.is_some()) || pictures.len() != usize::try_from(submitted)? {
        return Err(format!(
            "incomplete submitted-output capture: {} / {submitted}, {omissions} omissions",
            pictures.len()
        )
        .into());
    }
    for (picture, (extent, pixels)) in pictures.iter().zip(pixels) {
        let file = picture["file"].as_str().expect("capture file name");
        image::save_buffer_with_format(
            output.join(file),
            &pixels,
            extent[0],
            extent[1],
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )?;
    }
    let record = serde_json::json!({
        "mode": if realtime { "realtime" } else { "fixed" },
        "device": capabilities.adapter().name,
        "passes": offscreen.scene_pass_names()?,
        "pictures": pictures,
        "world": states,
        "inputs": inputs,
        "dropped": dropped,
        "tap_omissions": omissions,
    });
    fs::write(
        output.join("frames.json"),
        serde_json::to_vec_pretty(&record)?,
    )?;
    Ok(())
}

fn drain(
    offscreen: &mut Offscreen<Hosted>,
    pictures: &mut Vec<serde_json::Value>,
    pixels: &mut Vec<([u32; 2], Vec<u8>)>,
) -> Result<(), Failure> {
    while let Some(image) = offscreen.image()? {
        let file = format!("{:04}.png", pictures.len());
        pixels.push((image.extent, image.rgba.clone()));
        let edited_pixels = image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > 155 && pixel[1] < 95 && pixel[2] > 155)
            .count();
        pictures.push(serde_json::json!({
            "file": file,
            "tick": image.source.tick,
            "timeline": image.source.timeline,
            "alpha": image.sample.presentation_alpha,
            "submission": image.sample.submission_order,
            "observed_seconds": image.sample.observation.as_secs_f64(),
            "submitted_seconds": image.submitted_elapsed.as_secs_f64(),
            "rgba_hash": thrum_asset::ContentHash::of(&image.rgba).to_string(),
            "edited_pixels": edited_pixels,
        }));
        offscreen.recycle(image);
    }
    Ok(())
}
