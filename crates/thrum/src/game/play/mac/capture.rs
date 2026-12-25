use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use thrum_app::{
    Game as _, PointerEvent,
    offscreen::{Offscreen, open_device},
};
use thrum_render::capabilities::OpenedDevice;

use crate::Key;

use super::super::hosted::{DeviceEvent, ScreenEdits};
use super::{Hosted, settle, wait_frames};
use plan::{CapturePlan, Cue};

#[cfg(all(test, feature = "dev", feature = "sound"))]
mod hear_tests;
mod plan;

type Failure = Box<dyn std::error::Error>;

impl CapturePlan {
    fn apply(
        &mut self,
        frame: u32,
        span: [Duration; 2],
        arm: &super::super::hosted::SharedInput,
        inputs: &mut Vec<serde_json::Value>,
    ) -> Result<bool, Failure> {
        let mut discard = false;
        let [from, to] = span.map(|at| at.as_secs_f64());
        for (event, mut said) in self.between(from, to) {
            arm.lock().expect("capture input").push(event);
            said["frame"] = frame.into();
            inputs.push(said);
        }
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

/// A kept picture: its file, extent and pixels.
type Kept = (PathBuf, [u32; 2], Vec<u8>);

/// What is kept of a film.
#[derive(Clone, Copy)]
pub(super) enum Keep<'a> {
    /// Every picture, in a folder with a record of them.
    Film(&'a Path),
    /// The last picture, in a file.
    Last(&'a Path),
}

/// How a film is drawn.
#[derive(Clone, Copy)]
pub(super) struct Film<'a> {
    pub(super) keep: Keep<'a>,
    pub(super) realtime: bool,
    pub(super) plan: Option<&'a Path>,
    /// Whether a recording plays the game.
    pub(super) replays: bool,
    pub(super) extent: [u32; 2],
    /// Pixels to a point of the interface.
    pub(super) density: Option<f64>,
    /// Where to write what a player would have heard.
    pub(super) listen: Option<&'a Path>,
}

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
    fs::write(path, encode_png(extent, pixels)?)?;
    Ok(())
}

fn encode_png(extent: [u32; 2], pixels: &[u8]) -> Result<Vec<u8>, Failure> {
    use image::ImageEncoder as _;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut png,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(
        pixels,
        extent[0],
        extent[1],
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(png)
}

/// What a film's folder says of its pictures.
const RECORD: &str = "frames.json";

/// The file of a film's picture, counted from 0.
fn picture(nth: usize) -> String {
    format!("{nth:04}.png")
}

/// Make a folder ready for a film, so that it holds that film alone: a shorter one would otherwise
/// end in the rest of the one before. Pictures that no film is known to have left are not touched.
fn start_film(folder: &Path) -> Result<(), Failure> {
    fs::create_dir_all(folder)?;
    let record = folder.join(RECORD);
    let filmed = fs::read(&record)
        .ok()
        .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok())
        .is_some_and(|record| record["pictures"].is_array());
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let nth = name.strip_suffix(".png").and_then(|nth| nth.parse().ok());
        if nth.is_none_or(|nth| picture(nth) != name) {
            continue;
        }
        if !filmed {
            return Err(format!(
                "{} holds {name} and no {RECORD} of a film, so the pictures there are left alone. Film into another folder, or empty this one",
                folder.display()
            )
            .into());
        }
        fs::remove_file(entry.path())?;
    }
    // A film that is stopped on the way is known by this for what it is.
    fs::write(record, r#"{"pictures": []}"#)?;
    Ok(())
}

/// Read what a player does, if a file says so.
fn planned(file: Option<&Path>, replays: bool) -> Result<Option<CapturePlan>, Failure> {
    let Some(file) = file else {
        return Ok(None);
    };
    let refused = |why: String| format!("capture plan {}: {why}", file.display());
    let text = fs::read(file).map_err(|error| refused(error.to_string()))?;
    let plan = CapturePlan::read(&text).map_err(refused)?;
    if plan.plays() && replays {
        return Err("a recording brings its own input, so its film's plan has no script. Leave out the script or --replay".into());
    }
    Ok(Some(plan))
}

/// A recording that commits no tick for so long will commit none.
#[cfg(feature = "sound")]
const STANDS: Duration = Duration::from_secs(5);

/// Play the game without drawing it, and write what a player would have heard. It ends with the
/// plan, or else with the recording, or after ten seconds.
#[cfg(feature = "sound")]
pub(super) fn hear(
    hosted: Hosted,
    file: &Path,
    plan: Option<&Path>,
    replays: bool,
    extent: [u32; 2],
) -> Result<(), Failure> {
    let planned = planned(plan, replays)?;
    let to_its_end = planned.is_none() && replays;
    let mut plan = planned.unwrap_or_else(|| {
        let mut plan = CapturePlan::default();
        plan.frames = if replays { u32::MAX } else { plan.rate * 10 };
        plan
    });
    let arm = hosted.input();
    let mut unseen = hosted.unseen(extent)?;
    unseen.picture(Duration::ZERO)?;
    let (mut now, mut held) = (Duration::ZERO, false);
    let mut said = Vec::new();
    let mut stood = (unseen.tick(), now);
    for frame in 0..plan.frames {
        if to_its_end {
            if unseen.is_over() {
                break;
            }
            let tick = unseen.tick();
            if tick != stood.0 {
                stood = (tick, now);
            } else if now.saturating_sub(stood.1) > STANDS {
                return Err(format!(
                    "the recording stopped at tick {tick} before its end: no tick followed for {} s",
                    STANDS.as_secs()
                )
                .into());
            }
        }
        let before = now;
        now += plan.interval;
        let wants = plan.uses_mouse() && unseen.world().wants_pointer();
        if wants != held {
            held = wants;
            arm.lock()
                .expect("capture input")
                .push(DeviceEvent::Pointer(PointerEvent::Captured(held)));
        }
        plan.apply(frame, [before, now], &arm, &mut said)?;
        said.clear();
        unseen.picture(now)?;
    }
    Ok(unseen.world().write_heard(file)?)
}

pub(super) fn record(hosted: Hosted, film: Film<'_>) -> Result<(), Failure> {
    let Film {
        realtime, extent, ..
    } = film;
    // What is wrong with the plan is said before anything is made.
    let mut plan = planned(film.plan, film.replays)?.unwrap_or_default();
    if let Keep::Film(output) = film.keep {
        start_film(output)?;
    }
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&hosted))?;
    let arm = hosted.input();
    let hosted = if plan.every > 1 {
        hosted.still()
    } else {
        hosted.offscreen()
    };
    let mut offscreen = Offscreen::new(hosted, &device, &capabilities, &queue, extent)?;
    #[cfg(feature = "ui")]
    if let Some(density) = film.density {
        offscreen.interface_output(thrum_app::OutputMetrics {
            extent,
            density,
            insets: [0.0; 4],
        })?;
    }
    #[cfg(not(feature = "ui"))]
    let _ = film.density;
    settle(&mut offscreen, Duration::ZERO)?;
    let first = offscreen.last_submission().map_or(0, |index| index + 1);
    // Six readbacks in flight, as the engine's other Mac realtime captures keep, so a loaded
    // machine that is late with one readback does not lose a picture.
    offscreen.enable_capture_with_limits(
        1,
        thrum_render::runtime::CaptureLimits {
            staging_slots: 6,
            ..thrum_render::runtime::CaptureLimits::default()
        },
    )?;
    let interval = plan.interval;
    let start = Instant::now();
    let mut kept = Pictures::new(film.keep, usize::try_from(plan.every)?);
    let mut states = Vec::new();
    let mut inputs = Vec::new();
    let mut discarded = Vec::new();
    let mut fixed_time = Duration::ZERO;
    let mut shown = Duration::ZERO;
    let mut held = false;
    for frame in 0..plan.frames {
        let target = interval * (frame + 1);
        if realtime {
            std::thread::sleep(target.saturating_sub(start.elapsed()));
        }
        let now = if realtime {
            start.elapsed()
        } else {
            let skipped = plan
                .skipped_fixed_intervals
                .get(&frame)
                .copied()
                .unwrap_or_default();
            fixed_time += interval * skipped + interval;
            fixed_time
        };
        // A game that asks for the pointer has it, as in a window that the player has clicked.
        let wants = plan.uses_mouse() && offscreen.host().world().wants_pointer();
        if wants != held {
            held = wants;
            arm.lock()
                .expect("capture input")
                .push(DeviceEvent::Pointer(PointerEvent::Captured(held)));
        }
        let discard = plan.apply(frame, [shown, now], &arm, &mut inputs)?;
        shown = now;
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
        kept.drain(&mut offscreen)?;
    }
    wait_frames(&mut offscreen)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    let submitted = offscreen.last_submission().map_or(0, |index| index + 1) - first;
    while kept.seen < usize::try_from(submitted)? && Instant::now() < deadline {
        offscreen.completed()?;
        kept.drain(&mut offscreen)?;
        std::thread::sleep(Duration::from_millis(1));
    }
    let omissions = offscreen.omissions();
    if omissions > u64::try_from(discarded.len())? || kept.seen != usize::try_from(submitted)? {
        return Err(format!(
            "incomplete submitted-output capture: {} / {submitted}, {omissions} omissions",
            kept.seen
        )
        .into());
    }
    #[cfg(feature = "sound")]
    if let Some(file) = film.listen {
        offscreen.host().world().write_heard(file)?;
    }
    #[cfg(not(feature = "sound"))]
    let _ = film.listen;
    let Keep::Film(output) = film.keep else {
        return kept.finish().map(drop);
    };
    let pictures = kept.finish()?;
    let record = serde_json::json!({
        "mode": if realtime { "realtime" } else { "fixed" },
        "extent": extent,
        "rate": plan.rate,
        "device": capabilities.adapter().name,
        "passes": offscreen.scene_pass_names()?,
        "pictures": pictures,
        "world": states,
        "inputs": inputs,
        "dropped": discarded.first(),
        "discards": discarded,
        "tap_omissions": omissions,
    });
    fs::write(output.join(RECORD), serde_json::to_vec_pretty(&record)?)?;
    Ok(())
}

/// The pictures of a film as they come back from the GPU.
struct Pictures<'a> {
    keep: Keep<'a>,
    /// The last of this many is kept.
    every: usize,
    /// How many have come back.
    seen: usize,
    writer: Writer,
    rows: Vec<serde_json::Value>,
    last: Option<([u32; 2], Vec<u8>)>,
}

impl<'a> Pictures<'a> {
    fn new(keep: Keep<'a>, every: usize) -> Self {
        Self {
            keep,
            every,
            seen: 0,
            writer: Writer::new(),
            rows: Vec::with_capacity(128),
            last: None,
        }
    }

    fn drain(&mut self, offscreen: &mut Offscreen<Hosted>) -> Result<(), Failure> {
        while let Some(image) = offscreen.image()? {
            self.seen += 1;
            if !self.seen.is_multiple_of(self.every) && matches!(self.keep, Keep::Film(_)) {
                offscreen.recycle(image);
                continue;
            }
            let file = picture(self.rows.len());
            let output = match self.keep {
                Keep::Film(output) => output,
                Keep::Last(_) => {
                    self.last = Some((image.extent, image.rgba.clone()));
                    self.rows.push(serde_json::Value::Null);
                    offscreen.recycle(image);
                    continue;
                }
            };
            self.writer
                .write(output.join(&file), image.extent, image.rgba.clone())?;
            let edited_pixels = image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[0] > 155 && pixel[1] < 95 && pixel[2] > 155)
                .count();
            self.rows.push(serde_json::json!({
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

    fn finish(self) -> Result<Vec<serde_json::Value>, Failure> {
        self.writer.finish()?;
        if let (Keep::Last(file), Some((extent, pixels))) = (self.keep, self.last) {
            super::write_picture(file, &encode_png(extent, &pixels)?)?;
        }
        Ok(self.rows)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{RECORD, start_film};

    #[test]
    fn a_films_folder_holds_that_film_alone() {
        let folder = std::env::temp_dir().join(format!("thrum-film-{}", std::process::id()));
        let _left = fs::remove_dir_all(&folder);
        let held = || {
            let entries = fs::read_dir(&folder).unwrap();
            let mut names: Vec<_> = entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        // Stopped before its end, a film leaves a folder that the next one takes over.
        start_film(&folder).unwrap();
        for name in ["0000.png", "0001.png", "14399.png", "1.png", "film.mp4"] {
            fs::write(folder.join(name), name).unwrap();
        }
        start_film(&folder).unwrap();
        assert_eq!(held(), ["1.png", "film.mp4", RECORD]);
        // Pictures that came from elsewhere are somebody's.
        fs::write(folder.join("0000.png"), "mine").unwrap();
        fs::remove_file(folder.join(RECORD)).unwrap();
        let refused = start_film(&folder).unwrap_err().to_string();
        assert!(
            refused.contains("holds 0000.png and no frames.json"),
            "{refused}"
        );
        assert_eq!(held(), ["0000.png", "1.png", "film.mp4"]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
