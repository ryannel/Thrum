//! Play a submitted-image sequence from the visual battery. The scene and its panel own
//! the movement. This tap supplies only the edits and the clock, as the page does.
use std::{
    error::Error,
    fs::File,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use thrum_render::synthetic::JITTER_FRAMES;

use super::{ContentStatus, SkyBuildError, SkyGame, headless_device_for};
use crate::offscreen::Offscreen;

/// Example launch setting for a fixed-clock motion review.
pub const REPLAY_VARIABLE: &str = "THRUM_SCENE_REPLAY";

/// Apply timed panel edits from `replay.json` in the given directory, writing one
/// submitted image per edit to `passage.rgba` and the submission record to `fixed.json`.
/// Like the window runner, report failures on standard error and exit unsuccessfully.
#[expect(
    clippy::print_stderr,
    reason = "report a refused capture to the caller"
)]
pub fn run_replay(
    name: &'static str,
    build: impl FnOnce() -> Result<SkyGame, SkyBuildError>,
    directory: &Path,
) {
    if let Err(error) = record(name, build, directory) {
        eprintln!("{name} replay failed at {}: {error}", directory.display());
        std::process::exit(1);
    }
}

fn record(
    name: &'static str,
    build: impl FnOnce() -> Result<SkyGame, SkyBuildError>,
    directory: &Path,
) -> Result<(), Box<dyn Error>> {
    let plan: Value = serde_json::from_reader(File::open(directory.join("replay.json"))?)?;
    let extent: [u32; 2] = serde_json::from_value(plan["extent"].clone())?;
    let step = plan["step"].as_u64().ok_or("missing tick interval")?;
    let edits = plan["edits"].as_array().ok_or("missing edits")?;
    if plan["game"] != name
        || !(1..=60).contains(&step)
        || !(1..=21601).contains(&edits.len())
        || extent.iter().any(|side| !(1..=4096).contains(side))
    {
        return Err("wrong scene, clock or dimensions".into());
    }
    let mut game = build()?;
    game.name = name;
    let (device, queue, caps) = pollster::block_on(headless_device_for(&game))?;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut scene = Offscreen::new(game, &device, &caps, &queue, extent)?;
    scene.set_timing_requested(false);
    // Prime the selected view while the simulation clock is held. Loading time must
    // never advance a storm, a character's gait or the observer.
    scene.parameters(&edits[0].to_string())?;
    let start = Instant::now();
    let mut submitted = 0;
    loop {
        submitted += u32::from(scene.step_at(Duration::ZERO)?.submitted);
        device.poll(wgpu::PollType::wait_indefinitely())?;
        while scene.completed()?.is_some() {}
        match scene.game().content_status() {
            // The passage starts at the first sample position with no history, so it does not depend
            // on how many pictures were drawn while the content loaded.
            Some(ContentStatus::Drawn(_)) | None => {
                if submitted.is_multiple_of(JITTER_FRAMES) {
                    break;
                }
            }
            Some(ContentStatus::Failed(message)) => return Err(message.clone().into()),
            Some(ContentStatus::Loading) if start.elapsed() > Duration::from_secs(40) => {
                return Err("cooked scene did not draw".into());
            }
            Some(ContentStatus::Loading) => {}
        }
    }
    scene.invalidate_history();
    scene.enable_capture(1)?;
    let mut raw = File::create(directory.join("passage.rgba"))?;
    let mut frames = Vec::with_capacity(edits.len());
    for (index, edit) in edits.iter().enumerate() {
        let tick = index as u64 * step;
        if index != 0 && !edit.as_object().ok_or("expected panel edits")?.is_empty() {
            scene.parameters(&edit.to_string())?;
        }
        let now = Duration::from_nanos(16_666_667 * tick);
        if !scene.step_at(now)?.submitted {
            return Err(format!("missed submission at tick {tick}").into());
        }
        device.poll(wgpu::PollType::wait_indefinitely())?;
        while scene.completed()?.is_some() {}
        let image = scene.image()?.ok_or("missing submitted image")?;
        let sample = &image.sample;
        if sample.tick != tick {
            return Err(format!("submitted tick {} instead of {tick}", sample.tick).into());
        }
        raw.write_all(&image.rgba)?;
        frames.push(json!({"tick":sample.tick,"phase":sample.display_phase,
            "submission":sample.submission_order,"exposure_words":image.exposure_gpu_words}));
        scene.recycle(image);
    }
    if let Some(error) = pollster::block_on(validation.pop()) {
        return Err(error.into());
    }
    serde_json::to_writer(
        File::create(directory.join("fixed.json"))?,
        &json!({"frames":frames,"omissions":scene.omissions(),"target":"mac-metal",
            "extent":extent,"game":name,"replay":plan,
            "look":scene.host().resolved_look().to_string(),
            "reconstructor":format!("{:?}", scene.host().resolved_reconstructor())}),
    )?;
    Ok(())
}
