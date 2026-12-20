use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use thrum_app::{Game as _, offscreen::Offscreen};
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use crate::Key;

use super::super::hosted::{DeviceEvent, ScreenEdits};
use super::{Hosted, wait_frames};

type Failure = Box<dyn std::error::Error>;

#[derive(serde::Deserialize)]
struct CapturePlan {
    cues: std::collections::BTreeMap<u32, Vec<Cue>>,
    #[serde(default)]
    frames: Option<u32>,
    #[serde(default)]
    skipped_fixed_intervals: std::collections::BTreeMap<u32, u32>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Cue {
    Key(String, bool),
    Rewind(usize),
    Edit {
        original: PathBuf,
        replacement: PathBuf,
        asset: String,
    },
    Discard,
}

impl CapturePlan {
    fn apply(
        &self,
        frame: u32,
        arm: &super::super::hosted::SharedInput,
        inputs: &mut Vec<serde_json::Value>,
    ) -> Result<bool, Failure> {
        let mut discard = false;
        for cue in self.cues.get(&frame).into_iter().flatten() {
            match cue {
                Cue::Key(name, down) => {
                    let code =
                        Key::named(name).ok_or_else(|| format!("unknown capture key {name}"))?;
                    arm.lock()
                        .expect("capture input")
                        .push(DeviceEvent::Key(code, *down));
                    inputs.push(serde_json::json!({"frame":frame,"key":name,"down":down}));
                }
                Cue::Rewind(ticks) => {
                    arm.lock()
                        .expect("capture input")
                        .push(DeviceEvent::Rewind(*ticks));
                    inputs.push(serde_json::json!({"frame":frame,"rewind":ticks}));
                }
                Cue::Edit {
                    original,
                    replacement,
                    asset,
                } => {
                    let stage = original.with_extension("editing");
                    fs::copy(replacement, &stage)?;
                    fs::rename(stage, original)?;
                    inputs.push(serde_json::json!({"frame":frame,"asset":asset,"action":"save"}));
                }
                Cue::Discard => discard = true,
            }
        }
        Ok(discard)
    }
}

/// The most pictures one capture keeps: a minute at 60 Hz.
const MOST_FRAMES: u32 = 3600;

/// A kept picture: its file, extent and pixels.
type Kept = (PathBuf, [u32; 2], Vec<u8>);

/// Writes each kept picture as a PNG on its own threads while the capture runs, so a long
/// capture at a large extent holds no more than a few pictures in memory.
struct Writer {
    send: Option<std::sync::mpsc::SyncSender<Kept>>,
    threads: Vec<std::thread::JoinHandle<Result<(), String>>>,
}

impl Writer {
    fn new() -> Self {
        let (send, receive) = std::sync::mpsc::sync_channel::<Kept>(16);
        let receive = std::sync::Arc::new(std::sync::Mutex::new(receive));
        let threads = (0..6)
            .map(|_| {
                let receive = std::sync::Arc::clone(&receive);
                std::thread::spawn(move || {
                    loop {
                        let next = receive.lock().map_err(|error| error.to_string())?.recv();
                        let Ok((path, extent, pixels)) = next else {
                            return Ok(());
                        };
                        write_png(&path, extent, &pixels)
                            .map_err(|error| format!("{}: {error}", path.display()))?;
                    }
                })
            })
            .collect();
        Self {
            send: Some(send),
            threads,
        }
    }

    fn write(&self, path: PathBuf, extent: [u32; 2], pixels: Vec<u8>) -> Result<(), Failure> {
        self.send
            .as_ref()
            .expect("an open writer")
            .send((path, extent, pixels))
            .map_err(|_| "the capture's PNG writer stopped".into())
    }

    fn finish(mut self) -> Result<(), Failure> {
        drop(self.send.take());
        for thread in self.threads.drain(..) {
            thread
                .join()
                .map_err(|_| "a capture PNG writer panicked")??;
        }
        Ok(())
    }
}

fn write_png(path: &Path, extent: [u32; 2], pixels: &[u8]) -> Result<(), Failure> {
    use image::ImageEncoder as _;
    let file = std::io::BufWriter::new(fs::File::create(path)?);
    image::codecs::png::PngEncoder::new_with_quality(
        file,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(
        pixels,
        extent[0],
        extent[1],
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(())
}

pub(super) fn record(
    hosted: Hosted,
    output: &Path,
    realtime: bool,
    plan: Option<&Path>,
    extent: [u32; 2],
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
    let mut offscreen = Offscreen::new(hosted, &device, &capabilities, &queue, extent)?;
    // Six readbacks in flight, as the engine's other Mac realtime captures keep, so a loaded
    // machine that is late with one readback does not lose a picture.
    offscreen.enable_capture_with_limits(
        1,
        thrum_render::runtime::CaptureLimits {
            staging_slots: 6,
            ..thrum_render::runtime::CaptureLimits::default()
        },
    )?;
    let interval = Duration::from_nanos(16_666_667);
    let start = Instant::now();
    let mut pictures = Vec::with_capacity(128);
    let writer = Writer::new();
    let mut states = Vec::new();
    let mut inputs = Vec::new();
    let mut discarded = Vec::new();
    let plan = plan.map(fs::read).transpose()?;
    let plan: Option<CapturePlan> = plan.as_deref().map(serde_json::from_slice).transpose()?;
    let frames = plan.as_ref().and_then(|plan| plan.frames).unwrap_or(128);
    if !(1..=MOST_FRAMES).contains(&frames) {
        return Err(format!("a capture plan must ask for 1 to {MOST_FRAMES} frames").into());
    }
    let mut fixed_time = Duration::ZERO;
    for frame in 0..frames {
        let target = interval * (frame + 1);
        if realtime {
            std::thread::sleep(target.saturating_sub(start.elapsed()));
        }
        let now = if realtime {
            start.elapsed()
        } else {
            let skipped = plan
                .as_ref()
                .and_then(|plan| plan.skipped_fixed_intervals.get(&frame))
                .copied()
                .unwrap_or_default();
            fixed_time += interval * skipped + interval;
            fixed_time
        };
        let discard = plan
            .as_ref()
            .map(|plan| plan.apply(frame, &arm, &mut inputs))
            .transpose()?
            .unwrap_or(false);
        if discard {
            let host = offscreen.host_mut();
            Hosted::apply(host, ScreenEdits::default())?;
            let report = host.advance(now)?.encode_scene()?.skip();
            if report.submitted || !report.dropped_view {
                return Err("the scheduled picture did not drop".into());
            }
            drop(Hosted::readback(host));
            discarded.push(host.world().witness());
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
        drain(&mut offscreen, &mut pictures, output, &writer)?;
    }
    wait_frames(&mut offscreen)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    let submitted = offscreen.last_submission().map_or(0, |index| index + 1);
    while pictures.len() < usize::try_from(submitted)? && Instant::now() < deadline {
        offscreen.completed()?;
        drain(&mut offscreen, &mut pictures, output, &writer)?;
        std::thread::sleep(Duration::from_millis(1));
    }
    let omissions = offscreen.omissions();
    if omissions > u64::try_from(discarded.len())? || pictures.len() != usize::try_from(submitted)?
    {
        return Err(format!(
            "incomplete submitted-output capture: {} / {submitted}, {omissions} omissions",
            pictures.len()
        )
        .into());
    }
    writer.finish()?;
    let record = serde_json::json!({
        "mode": if realtime { "realtime" } else { "fixed" },
        "extent": extent,
        "device": capabilities.adapter().name,
        "passes": offscreen.scene_pass_names()?,
        "pictures": pictures,
        "world": states,
        "inputs": inputs,
        "dropped": discarded.first(),
        "discards": discarded,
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
    output: &Path,
    writer: &Writer,
) -> Result<(), Failure> {
    while let Some(image) = offscreen.image()? {
        let file = format!("{:04}.png", pictures.len());
        writer.write(output.join(&file), image.extent, image.rgba.clone())?;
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
