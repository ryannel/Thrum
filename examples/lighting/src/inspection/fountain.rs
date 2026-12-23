//! Submitted images of one fountain take. The pause and resume use the
//! world's real clock, with the same render path for stills and motion.
use super::{frame, ledger, save, wait};
use std::{
    error::Error,
    fs,
    path::Path,
    time::{Duration, Instant},
};
use thrum_app::{
    Game,
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::ContentStatus,
};
use thrum_render::synthetic::Reconstruction;

pub(crate) fn run(out: &Path) -> Result<(), Box<dyn Error>> {
    let name = out
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("missing take")?;
    let (elevation, azimuth) = match name.strip_suffix("-calm").unwrap_or(name) {
        "noon" | "hold" | "fixed" => (51., 270.),
        "front" => (11., 162.),
        "back" => (11., 348.),
        "dusk" => (-2., 288.),
        _ => return Err(format!("unknown take {name}").into()),
    };
    let expected = match std::env::var("THRUM_RECIPE")?.as_str() {
        "apple-tile" => Reconstruction::MetalFx,
        "portable" => Reconstruction::Taau,
        _ => return Err("select apple-tile or portable".into()),
    };
    let mut game = lighting_scene::build_journey(
        lighting_scene::SceneOptions {
            indirect: lighting_scene::Indirect::Off,
            transmission: false,
            stand: false,
            reflections: thrum_app::sky::ReflectionsRequest::Off,
        },
        false,
        Some(if name.ends_with("-calm") {
            "fountain-calm"
        } else {
            "fountain"
        }),
    )?;
    let (device, queue, caps) = pollster::block_on(game.headless_device())?;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    game.reload();
    let extent = if name == "fixed" {
        [2560, 1440]
    } else {
        [1280, 720]
    };
    let mut scene = Offscreen::new(game, &device, &caps, &queue, extent)?;
    scene.set_timing_requested(false);
    scene.parameters(&format!(
        r#"{{"sun.elevation":{elevation},"sun.azimuth":{azimuth}}}"#
    ))?;
    let start = Instant::now();
    loop {
        scene.step_at(Duration::ZERO)?;
        wait(&device)?;
        while scene.completed()?.is_some() {}
        match scene.game().content_status() {
            Some(ContentStatus::Drawn(_)) => break,
            Some(ContentStatus::Failed(reason)) => return Err(reason.clone().into()),
            _ if start.elapsed() > Duration::from_secs(60) => {
                return Err("fountain did not load".into());
            }
            _ => {}
        }
    }
    for _ in 0..24 {
        scene.step_at(Duration::ZERO)?;
        wait(&device)?;
        while scene.completed()?.is_some() {}
    }
    if scene.host().reconstruction() != expected {
        return Err(format!(
            "expected {expected:?}, got {:?}",
            scene.host().reconstruction()
        )
        .into());
    }
    fs::create_dir(out)?;
    fs::write(
        out.join("target.txt"),
        format!(
            "Adapter {:?}\nRecipe {:?}\nReconstruction {expected:?}\nExtent {extent:?}\nSun {elevation} {azimuth}\n",
            caps.adapter(),
            caps.recipe()
        ),
    )?;
    let mut receipts = ledger(out)?;
    scene.enable_capture(1)?;
    if name == "fixed" {
        let step = Duration::from_secs_f64(1. / 60.);
        for tick in 1..=334 {
            let at = step * tick;
            if !scene.step_at(at)?.submitted {
                return Err("unsubmitted fixed frame".into());
            }
            let image = frame(&mut scene, &device)?;
            if image.sample.tick != u64::from(tick) {
                return Err("fixed clock drift".into());
            }
            if [74, 164, 203, 334].contains(&tick) {
                save(
                    &image,
                    out,
                    &format!("{tick:04}"),
                    &mut receipts,
                    tick,
                    at.as_nanos(),
                    0,
                )?;
            }
            scene.recycle(image);
        }
    } else {
        scene.host_mut().world_mut().pause();
        let now = scene.origin().elapsed();
        scene.host_mut().world_mut().resume(now);
        let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
        let mut paused = false;
        loop {
            let next = clock.next_opportunity();
            let elapsed = next.scenario_time.as_secs_f64();
            let hold = name == "hold" && (3.0..5.0).contains(&elapsed);
            if hold != paused {
                let now = scene.origin().elapsed();
                let world = scene.host_mut().world_mut();
                if hold {
                    world.pause();
                } else {
                    world.resume(now);
                }
                paused = hold;
            }
            if scene.step_for(&next)?.submitted {
                let image = frame(&mut scene, &device)?;
                save(
                    &image,
                    out,
                    &format!("{:04}", next.index),
                    &mut receipts,
                    next.index,
                    next.scenario_time.as_nanos(),
                    next.skipped_before,
                )?;
                scene.recycle(image);
            }
            if elapsed >= 8.0 {
                break;
            }
        }
    }
    if scene.omissions() != 0 {
        return Err("readback omissions".into());
    }
    if let Some(error) = pollster::block_on(validation.pop()) {
        return Err(error.into());
    }
    Ok(())
}
