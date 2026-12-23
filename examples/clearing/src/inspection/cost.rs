//! Matched near/far action interval on the same Metal device and render extent.
use super::{EXTENT, Outcome, Scene, parameters, wait, warm};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};
use thrum_app::{
    offscreen::Offscreen,
    sky::{Look, headless_device},
};
use thrum_asset_gpu::SkinningRequest;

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
    let pair_env = std::env::var("THRUM_CLEARING_COST_PAIR").ok();
    if matches!(
        pair_env.as_deref(),
        Some("skinning-views" | "skinning-herd")
    ) {
        return run_skinning_pair(output, pair_env.as_deref() == Some("skinning-herd"));
    }
    // `THRUM_CLEARING_COST_PAIR=ground` records WP2's pair, otherwise WP1's.
    let herd = pair_env.as_deref() == Some("herd");
    let pair = if herd {
        [("tiers", 0, true, 1.), ("near", 0, false, 1.)]
    } else if pair_env.as_deref() == Some("ground") {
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
            crate::herd::build(true, grounded, SkinningRequest::Auto)?
        } else {
            crate::build_on(true, grounded, SkinningRequest::Auto)?
        };
        let mut scene = Offscreen::new(
            game.with_look(Look::reference()),
            &device,
            &caps,
            &queue,
            EXTENT,
        )?;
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

fn is_skinned_draw_pass(name: &str, animation: &thrum_asset_gpu::AnimationStats) -> bool {
    name.ends_with(COST_NAME)
        || (animation.secondary_draws > 0 && name.contains("secondary view opaque"))
        || (animation.main_shadow_draws > 0
            && (name.contains("Sun shadow") || name.contains("air shadow heights")))
        || (animation.secondary_shadow_draws > 0 && name.contains("secondary view Sun cascade"))
}

fn run_skinning_pair(output: &Path, herd: bool) -> Outcome {
    fs::create_dir_all(output)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    let timer_resolution_ns = f64::from(queue.get_timestamp_period());
    fs::write(
        output.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nViewport: {}x{}\nTimerResolutionNs: {timer_resolution_ns}\nMode: WP4 skinning pair ({}), capture off\n",
            caps.adapter(),
            caps.recipe(),
            EXTENT[0],
            EXTENT[1],
            if herd { "herd" } else { "views" },
        ),
    )?;
    let arms = [
        ("vertex", SkinningRequest::Vertex),
        ("compute_once", SkinningRequest::ForceComputeOnce),
    ];
    let from = 1.0_f32;
    let shot = 0usize;
    for (name, request) in arms {
        let (game, stats) = if herd {
            crate::herd::build(true, true, request)?
        } else {
            crate::views::build(true, request)?
        };
        let mut scene = Offscreen::new(
            game.with_look(Look::reference()),
            &device,
            &caps,
            &queue,
            EXTENT,
        )?;
        scene.set_timing_requested(true);
        warm(&mut scene, &device, &stats)?;
        let mut out = BufWriter::new(File::create(output.join(format!("{name}.csv")))?);
        writeln!(
            out,
            "sample,seconds,submission,skinning_path,skin_compute_dispatches,instances,views,joints,sampled_joints,near,mid,far,main_draws,secondary_draws,main_shadow_draws,secondary_shadow_draws,skinning_pass_gpu_ns,skinned_draws_gpu_ns,frame_gpu_ns,frame_cpu_ns,animation_cpu_ns,timer_resolution_ns,palette_bytes,record_bytes"
        )?;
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
            let cpu_start = Instant::now();
            while !scene.step()?.submitted {
                wait(&device)?;
                while scene.completed()?.is_some() {}
                if start.elapsed() > Duration::from_secs(8) {
                    return Err("diagnostic frame did not submit".into());
                }
            }
            let frame_cpu_ns = cpu_start.elapsed().as_nanos();
            let order = scene.last_submission().ok_or("no submission order")?;
            let frame = complete(&mut scene, &device, order)?;
            let animation = stats.lock().map_err(|_| "animation observation")?.animation;
            let report = frame
                .gpu_pass_ns
                .as_ref()
                .ok_or("missing GPU pass timings")?;
            let skinning_pass_gpu_ns: f64 = report
                .passes()
                .iter()
                .filter(|pass| pass.name.contains("contribution compute"))
                .map(|pass| pass.nanoseconds)
                .sum();
            let skinned_draws_gpu_ns: f64 = report
                .passes()
                .iter()
                .filter(|pass| is_skinned_draw_pass(&pass.name, &animation))
                .map(|pass| pass.nanoseconds)
                .sum();
            let frame_gpu_ns = report.sum();
            let path = animation
                .skinning_path
                .map_or("none", thrum_asset_gpu::SkinningPath::as_str);
            let views = usize::from(animation.main_draws > 0)
                + usize::from(animation.secondary_draws > 0)
                + usize::from(animation.main_shadow_draws > 0)
                + usize::from(animation.secondary_shadow_draws > 0);
            if frame.render_extent != EXTENT {
                return Err("diagnostic pair changed render extent".into());
            }
            writeln!(
                out,
                "{sample},{time},{order},{path},{},{},{views},{},{},{},{},{},{},{},{},{},{skinning_pass_gpu_ns},{skinned_draws_gpu_ns},{frame_gpu_ns},{frame_cpu_ns},{},{timer_resolution_ns},{},{}",
                animation.skin_compute_dispatches,
                animation.instances,
                animation.joints,
                animation.sampled_joints,
                animation.near_instances,
                animation.mid_instances,
                animation.far_instances,
                animation.main_draws,
                animation.secondary_draws,
                animation.main_shadow_draws,
                animation.secondary_shadow_draws,
                animation.cpu_time.as_nanos(),
                animation.palette_bytes,
                animation.record_bytes,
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
