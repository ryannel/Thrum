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

/// The runs of one cost pair: a name, the shot, whether the animals stand on the ground, and the
/// first scenario second of the 72 samples.
type Arm = (&'static str, usize, bool, f32);

/// WP1's pair: the pace take near and far, while both animals quicken from walk to trot.
const PACE: [Arm; 2] = [("near", 0, true, 5.4), ("far", 3, true, 5.4)];
/// WP2's pair: the ground take from the side with the ground layer on and off, while the first
/// animal crosses the step and the second the side slope.
const GROUND: [Arm; 2] = [("on", 5, true, 40.0), ("off", 5, false, 40.0)];

pub(crate) fn run(output: &Path) -> Outcome {
    // `THRUM_CLEARING_COST_PAIR=ground` records WP2's pair, otherwise WP1's.
    let herd = std::env::var("THRUM_CLEARING_COST_PAIR").is_ok_and(|p| p == "herd");
    let pair = if herd {
        [("tiers", 0, true, 1.), ("near", 0, false, 1.)]
    } else if std::env::var("THRUM_CLEARING_COST_PAIR").is_ok_and(|p| p == "ground") {
        GROUND
    } else {
        PACE
    };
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
    for (name, shot, grounded, from) in pair {
        let (game, stats) = if herd {
            crate::herd::build(true, grounded)?
        } else {
            crate::build_on(true, grounded)?
        };
        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
        scene.set_timing_requested(true);
        warm(&mut scene, &device, &stats)?;
        let mut out = BufWriter::new(File::create(output.join(format!("{name}.csv")))?);
        writeln!(
            out,
            "sample,seconds,submission,instances,joints,sampled_joints,locomotion_poses,legs_solved,ground_queries,animation_cpu_ns,palette_bytes,skinned_draw_gpu_ns,near,mid,far,record_bytes,far_poses,far_palette_bytes"
        )?;
        // Bring the bodies to the interval first, so its first sample does not replay the
        // routes up to it.
        for before in (1..=3).rev() {
            parameters(&mut scene, shot, from - before as f32 / 60.0)?;
            scene.step()?;
            wait(&device)?;
            while scene.completed()?.is_some() {}
        }
        for sample in 0..72 {
            let time = from + sample as f32 / 60.0;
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
            if animation.main_instances != if herd { 2000 } else { 2 }
                || frame.render_extent != EXTENT
            {
                return Err(
                    "diagnostic pair did not draw both fixtures at the fixed viewport".into(),
                );
            }
            writeln!(
                out,
                "{sample},{time},{order},{},{},{},{},{},{},{},{},{duration},{},{},{},{},{},{}",
                animation.instances,
                animation.joints,
                animation.sampled_joints,
                animation.locomotion_poses,
                animation.legs_solved,
                animation.ground_queries,
                animation.cpu_time.as_nanos(),
                animation.palette_bytes,
                animation.near_instances,
                animation.mid_instances,
                animation.far_instances,
                animation.record_bytes,
                animation.far_poses,
                animation.far_palette_bytes,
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
