//! Matched near/far action interval on the same Metal device and render extent.
use super::{EXTENT, Outcome, Scene, parameters, wait, warm};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};
use thrum_app::{offscreen::Offscreen, sky::headless_device};

pub(in crate::inspection) const COST_NAME: &str = "skinned draw";

pub(crate) fn run(output: &Path) -> Outcome {
    fs::create_dir_all(output)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nViewport: {}x{}\nMode: isolated main-view cooked skin pass, capture off\n",
            caps.adapter(),
            caps.recipe(),
            EXTENT[0],
            EXTENT[1],
        ),
    )?;
    for (name, shot) in [("near", 0), ("far", 3)] {
        let (game, stats) = crate::build(true)?;
        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
        scene.set_timing_requested(true);
        warm(&mut scene, &device, &stats)?;
        let mut out = BufWriter::new(File::create(output.join(format!("{name}.csv")))?);
        writeln!(
            out,
            "sample,seconds,submission,instances,joints,sampled_joints,locomotion_poses,legs_solved,animation_cpu_ns,palette_bytes,skinned_draw_gpu_ns"
        )?;
        for sample in 0..72 {
            // Both animals quicken from walk to trot through this second.
            let time = 5.4 + sample as f32 / 60.0;
            parameters(&mut scene, shot, time)?;
            let start = Instant::now();
            while !scene.step()?.submitted {
                wait(&device)?;
                while scene.completed()?.is_some() {}
                if start.elapsed() > Duration::from_secs(8) {
                    return Err("diagnostic frame did not submit".into());
                }
            }
            let order = scene.last_submission().ok_or("no submission order")?;
            let frame = complete(&mut scene, &device, order)?;
            let animation = stats.lock().map_err(|_| "animation observation")?.animation;
            let duration = frame
                .gpu_pass_ns
                .as_ref()
                .and_then(|report| {
                    report
                        .passes()
                        .iter()
                        .find(|pass| pass.name.ends_with(COST_NAME))
                })
                .ok_or("missing isolated skinned draw GPU sample")?
                .nanoseconds;
            if animation.main_instances != 2 || frame.render_extent != EXTENT {
                return Err(
                    "diagnostic pair did not draw both fixtures at the fixed viewport".into(),
                );
            }
            writeln!(
                out,
                "{sample},{time},{order},{},{},{},{},{},{},{},{duration}",
                animation.instances,
                animation.joints,
                animation.sampled_joints,
                animation.locomotion_poses,
                animation.legs_solved,
                animation.cpu_time.as_nanos(),
                animation.palette_bytes,
            )?;
        }
    }
    Ok(())
}

fn complete(
    scene: &mut Scene,
    device: &wgpu::Device,
    order: u64,
) -> Result<thrum_render::runtime::FrameSample, Box<dyn std::error::Error>> {
    wait(device)?;
    let start = Instant::now();
    loop {
        if let Some(frame) = scene.completed()?
            && frame.submission_order == order
        {
            return Ok(frame);
        }
        if start.elapsed() > Duration::from_secs(8) {
            return Err("diagnostic submission does not have a completion".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
