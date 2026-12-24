//! What the clearing measures besides its picture: the Sun's reach in the pool, and paired costs.
use std::{
    error::Error,
    fs::{self, File},
    io::Write,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use thrum_app::{
    offscreen::Offscreen,
    sky::{Look, SkyGame, headless_device},
};
use thrum_asset_gpu::CookedStats;

pub(super) mod cost;

const EXTENT: [u32; 2] = [1280, 720];
type Scene = Offscreen<SkyGame>;
type Outcome = Result<(), Box<dyn Error>>;

/// Check that the first submission after a change of mirror Sun reach already uses it.
pub(super) fn reach(output: &Path) -> Outcome {
    fs::create_dir_all(output)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    let (game, stats) = super::build(false)?;
    let mut scene = Offscreen::new(
        game.with_look(Look::reference()),
        &device,
        &caps,
        &queue,
        EXTENT,
    )?;
    warm(&mut scene, &device, &stats)?;
    shadow_reach(&mut scene, &device, &stats, output)
}

fn warm(scene: &mut Scene, device: &wgpu::Device, stats: &Mutex<CookedStats>) -> Outcome {
    let started = Instant::now();
    loop {
        scene.step()?;
        wait(device)?;
        while scene.completed()?.is_some() {}
        if stats
            .lock()
            .map_err(|_| "cook observation")?
            .drawn
            .is_some()
        {
            break;
        }
        if started.elapsed() > Duration::from_secs(12) {
            return Err(format!(
                "clearing not resident: {:?}",
                stats.lock().map_err(|_| "cook observation")?.errors
            )
            .into());
        }
    }
    Ok(())
}

fn parameters(scene: &mut Scene, shot: usize, time: f32) -> Outcome {
    scene.parameters(&format!(
        r#"{{"clearing.shot":{shot},"clearing.sample":{time}}}"#
    ))?;
    Ok(())
}

fn wait(device: &wgpu::Device) -> Outcome {
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(Duration::from_secs(12)),
    })?;
    Ok(())
}

/// Keep the world and camera fixed while varying only the mirror request.
/// Observe the first submitted sample after each change.
fn shadow_reach(
    scene: &mut Scene,
    device: &wgpu::Device,
    stats: &Mutex<CookedStats>,
    output: &Path,
) -> Outcome {
    let knob = scene
        .host()
        .quality_knobs()
        .into_iter()
        .find(|k| k.name.ends_with("view Sun reach metres"))
        .ok_or("pool reach control")?;
    let mut log = File::create(output.join("reach.txt"))?;
    let cascades = scene
        .host()
        .quality_knobs()
        .into_iter()
        .find(|k| k.name.ends_with("view Sun cascade count"))
        .ok_or("pool cascades control")?;
    scene
        .host_mut()
        .set_quality_knob(&cascades.name, 2)
        .map_err(|e| format!("{e:?}"))?;
    let mut witnessed = false;
    for time in [1., 5., 8.] {
        parameters(scene, 2, time)?;
        for (i, reach) in [512, 512, 16, 512, 32, 512, 64, 512, 128, 512]
            .into_iter()
            .enumerate()
        {
            scene
                .host_mut()
                .set_quality_knob(&knob.name, reach)
                .map_err(|e| format!("{e:?}"))?;
            let start = Instant::now();
            while !scene.step()?.submitted {
                wait(device)?;
                if start.elapsed() > Duration::from_secs(8) {
                    return Err("reach sample not submitted".into());
                }
            }
            wait(device)?;
            while scene.completed()?.is_some() {}
            let a = stats.lock().map_err(|_| "animation observation")?.animation;
            writeln!(
                log,
                "time {time} submission {:?} reach {reach} near {} mid {} far {} shadow-only change {:?}",
                scene.last_submission(),
                a.near_instances,
                a.mid_instances,
                a.far_instances,
                a.shadow_tier_change
            )?;
            witnessed |= i >= 2 && a.shadow_tier_change.is_some();
        }
    }
    if !witnessed {
        return Err("no shadow-only tier change on first submission".into());
    }
    Ok(())
}
