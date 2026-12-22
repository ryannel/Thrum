//! Mac evidence through the kit's ordinary offscreen presenter and submitted-image tap.
//!
//! `fixed` steps the world's 10 ms clock at explicit observation times: run `a` reaches tick 100,
//! pauses the world for fresh draws at later host times, resumes and reaches tick 200; run `b`
//! replays from tick zero on another draw schedule. Every submission is captured and its source
//! tick, submission and clock bits are recorded. `cost` builds the hooked and the unhooked scene
//! and draws both at each real opportunity with capture off, the arm named by `THRUM_SCROLL_LEAD`
//! first, so both arms meet the same load on a shared GPU; it records each arm's completed frame
//! timings in `hook-on/` and `hook-off/`.
use std::{
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use thrum_app::{
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::{SkyGame, headless_device},
};
use thrum_asset_gpu::CookedStats;
use thrum_render::runtime::{CaptureLimits, CreationPhase, CreationReport};

use crate::scene::{self, Arm, EXTENT, Suite};

type Host = Offscreen<SkyGame>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Stats = Arc<Mutex<CookedStats>>;
const WAIT: Duration = Duration::from_secs(30);

/// Observation times in milliseconds for each run; a `Hold` pauses the world first, a `Resume`
/// resumes it at the previous observation.
#[derive(Clone, Copy)]
enum Step {
    At(u64),
    Hold(u64),
    Resume,
}

fn schedule(run: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    if run == "a" {
        steps.extend((1..=20).map(|i| Step::At(50 * i)));
        steps.extend([1300, 2600, 4100, 6000].map(Step::Hold));
        steps.push(Step::Resume);
        steps.extend((1..=20).map(|i| Step::At(6000 + 50 * i)));
    } else {
        // A different cadence reaching the same endpoints, with skipped intermediate ticks.
        steps.extend([70, 140, 330, 410, 590, 770, 860, 930, 1000].map(Step::At));
        steps.extend([1130, 1290, 1370, 1610, 1740, 1880, 1960, 2000].map(Step::At));
    }
    steps
}

pub(super) fn run(out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    let arm = Arm::selected()?;
    let mode = scene::setting("mode").unwrap_or_else(|| "fixed".into());
    fs::write(
        out.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\nArm: {arm:?}\nMode: {mode}\n",
            caps.adapter(),
            caps.recipe().map_err(|error| format!("{error:?}"))?,
        ),
    )?;
    match mode.as_str() {
        "fixed" => {
            let mut ledger = BufWriter::new(File::create(out.join("frames.tsv"))?);
            writeln!(
                ledger,
                "run\tstep\tobservation_ms\tpaused\tfile\tsubmission\ttick\tclock_bits\tsubmitted_frames\tdraw_path\tindirect_draws\tdirect_draws\tsecondary_views\tswaps\tdrawn\trecorded_material\tfoliage_forward\tfoliage_cutout\tfoliage_instances\tfoliage_secondary_draws\tfoliage_secondary_instances"
            )?;
            let mut counts = BufWriter::new(File::create(out.join("creations.tsv"))?);
            writeln!(
                counts,
                "run\tframes\tplay_pipeline_events\tpipeline_events\tplay_shader_modules\tplay_render_pipelines\tplay_compute_pipelines\tviolations"
            )?;
            for run in ["a", "b"] {
                let (game, stats) = scene::build()?;
                let mut host = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
                warm(&mut host, &device, &stats, out, arm)?;
                fixed(
                    &mut host,
                    &device,
                    &stats,
                    out,
                    run,
                    &mut ledger,
                    &mut counts,
                )?;
                if host.omissions() != 0 {
                    return Err(format!("{} submitted capture omissions", host.omissions()).into());
                }
            }
        }
        "cost" => {
            let lead = scene::setting("lead").unwrap_or_else(|| "on".into());
            let mut arms = Vec::new();
            for hook in [lead == "on", lead != "on"] {
                let arm = Arm { hook, ..arm };
                let (game, stats) = scene::build_arm(arm)?;
                let mut host = Offscreen::new(game, &device, &caps, &queue, EXTENT)?;
                let folder = out.join(if hook { "hook-on" } else { "hook-off" });
                fs::create_dir_all(&folder)?;
                warm(&mut host, &device, &stats, &folder, arm)?;
                arms.push((host, stats, folder));
            }
            cost(&mut arms, &device)?;
        }
        _ => return Err("expected fixed or cost mode".into()),
    }
    Ok(())
}

fn wait(device: &wgpu::Device) -> Result<()> {
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(WAIT),
    })?;
    Ok(())
}

/// Draw at tick zero until the cards are resident and the hook, when launched, is drawn.
fn warm(host: &mut Host, device: &wgpu::Device, stats: &Stats, out: &Path, arm: Arm) -> Result<()> {
    let start = Instant::now();
    let mut settled = 0;
    // The launch's one hook request is recorded while it is held for promotion, then drawn.
    let mut candidate = None;
    loop {
        host.step_at(Duration::ZERO)?;
        wait(device)?;
        while host.completed()?.is_some() {}
        {
            let stats = stats.lock().map_err(|_| "cooked stats unavailable")?;
            if let Some(error) = stats.errors.last() {
                return Err(error.clone().into());
            }
            candidate = candidate.or(stats.recorded_material);
            let foliage_ready = arm.suite != Suite::Foliage
                || stats
                    .foliage_draws
                    .as_ref()
                    .is_some_and(|f| f.forward == 4 && f.cutout == 2 && f.instances == 4);
            if stats.drawn.is_some() && foliage_ready && (!arm.hook || candidate.is_some()) {
                settled += 1;
            }
            if settled == 24 {
                fs::write(
                    out.join("products.txt"),
                    format!("hook candidate {candidate:?}\n{stats:#?}"),
                )?;
                break;
            }
        }
        if start.elapsed() >= WAIT {
            return Err("cooked cards did not draw".into());
        }
    }
    Ok(())
}

fn totals(report: &CreationReport) -> String {
    let play = report.phase(CreationPhase::Play);
    let events: u64 = report
        .pipelines
        .iter()
        .map(|row| row.render + row.compute + row.mesh)
        .sum();
    format!(
        "{}\t{}\t{events}\t{}\t{}\t{}\t{}",
        report.frames,
        report.pipeline_events(CreationPhase::Play),
        play.shader_modules,
        play.render_pipelines,
        play.compute_pipelines,
        report.violations,
    )
}

fn fixed(
    host: &mut Host,
    device: &wgpu::Device,
    stats: &Stats,
    out: &Path,
    run: &str,
    ledger: &mut impl Write,
    counts: &mut impl Write,
) -> Result<()> {
    let folder = out.join(run);
    fs::create_dir_all(&folder)?;
    host.enable_capture_with_limits(
        1,
        CaptureLimits {
            staging_slots: 1,
            cpu_buffers: 2,
            byte_allowance: 32 * 1024 * 1024,
        },
    )?;
    // The tick-zero image, then the warmed sequence whose creations are counted.
    let mut observation = 0;
    let mut paused = false;
    let mut submit = |host: &mut Host, step: usize, observation: u64, paused: bool| -> Result<()> {
        if !host.step_at(Duration::from_millis(observation))?.submitted {
            return Err(format!("run {run} step {step} did not submit").into());
        }
        wait(device)?;
        let deadline = Instant::now() + WAIT;
        let image = loop {
            while host.completed()?.is_some() {}
            if let Some(image) = host.image()? {
                break image;
            }
            if Instant::now() >= deadline {
                return Err("submitted image did not arrive".into());
            }
            std::thread::yield_now();
        };
        let file = format!("{step:03}.rgba");
        fs::write(folder.join(&file), &image.rgba)?;
        let stats = stats.lock().map_err(|_| "cooked stats unavailable")?;
        let (f_fwd, f_cut, f_inst, sec_draws, sec_inst) =
            stats.foliage_draws.as_ref().map_or((0, 0, 0, 0, 0), |f| {
                let (sd, si) = f
                    .secondary_views
                    .first()
                    .map_or((0, 0), |v| (v.geometry_draws, v.instances));
                (f.forward, f.cutout, f.instances, sd, si)
            });
        writeln!(
            ledger,
            "{run}\t{step}\t{observation}\t{paused}\t{run}/{file}\t{}\t{}\t{:#010x}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{:?}\t{:?}\t{}\t{}\t{}\t{}\t{}",
            image.sample.submission_order,
            image.sample.tick,
            stats.submitted_clock_bits,
            stats.submitted_frames,
            stats.draw_path,
            stats.indexed_indirect_draws,
            stats.indexed_direct_draws,
            stats.secondary_draw_paths.len(),
            stats.swaps.len(),
            stats.drawn,
            stats.recorded_material,
            f_fwd,
            f_cut,
            f_inst,
            sec_draws,
            sec_inst,
        )?;
        drop(stats);
        host.recycle(image);
        Ok(())
    };
    submit(host, 0, 0, false)?;
    let before = host.host().creation_checkpoint();
    writeln!(counts, "{run}-before\t{}", totals(&before))?;
    for (index, step) in schedule(run).into_iter().enumerate() {
        match step {
            Step::At(at) => observation = at,
            Step::Hold(at) => {
                if !paused {
                    host.host_mut().world_mut().pause();
                    paused = true;
                }
                observation = at;
            }
            Step::Resume => {
                host.host_mut()
                    .world_mut()
                    .resume(Duration::from_millis(observation));
                paused = false;
                continue;
            }
        }
        submit(host, index + 1, observation, paused)?;
    }
    let after = host.host().creation_checkpoint();
    writeln!(counts, "{run}-after\t{}", totals(&after))?;
    host.host_mut().disable_submitted_capture();
    Ok(())
}

fn cost(arms: &mut [(Host, Stats, std::path::PathBuf)], device: &wgpu::Device) -> Result<()> {
    let mut files = Vec::new();
    for (host, _, folder) in arms.iter_mut() {
        host.set_timing_requested(true);
        let mut file = BufWriter::new(File::create(folder.join("cost.tsv"))?);
        writeln!(
            file,
            "seconds\topportunity\tskipped\tsubmission\ttick\twall_ms\trender_cpu_ms\tgraph_gpu_ms\tclock_bits\tcopy_bytes"
        )?;
        files.push((file, 0_u32));
    }
    let mut clock = OpportunityClock::new(Instant::now(), 120, Timebase::Elapsed)?;
    loop {
        let next = clock.next_opportunity();
        let seconds = next.scenario_time.as_secs_f64();
        for ((host, stats, _), (file, count)) in arms.iter_mut().zip(&mut files) {
            host.step_for(&next)?;
            wait(device)?;
            if let Some(sample) = host.completed()? {
                let stats = stats.lock().map_err(|_| "cooked stats unavailable")?;
                writeln!(
                    file,
                    "{seconds:.6}\t{}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{:.4}\t{:#010x}\t{}",
                    next.index,
                    next.skipped_before,
                    sample.submission_order,
                    sample.tick,
                    sample.wall.as_secs_f64() * 1e3,
                    sample.render_cpu.as_secs_f64() * 1e3,
                    sample
                        .gpu_pass_ns
                        .as_ref()
                        .map_or(f64::NAN, |graph| graph.sum() / 1e6),
                    stats.submitted_clock_bits,
                    stats.last_frame_copy_bytes,
                )?;
                *count += 1;
            }
        }
        if seconds >= 6.0 {
            break;
        }
    }
    if let Some((_, count)) = files.iter().find(|(_, count)| *count < 120) {
        return Err(format!("cost walk recorded only {count} frames for an arm").into());
    }
    Ok(())
}
