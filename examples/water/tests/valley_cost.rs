//! Pipelined, offscreen, submitted-frame valley replay. Keep the CPU
//! receipts with their submission until the matching GPU result arrives.
mod record;

use crate::support::Fixture;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use thrum_render::runtime::{FrameSample, SurfaceOutput};
use water_scene::shore::valley::{Arm, Bands, Reach, Surface, Weather};

const EXTENT: [u32; 2] = [1280, 720];
const SETTLE: u32 = 32;
const FRAMES: u32 = 191;
const STEP: u64 = 16_666_667;

fn arm(which: &str) -> Arm {
    let mut arm = Arm::default();
    match which {
        "full" | "repeat" | "play" | "cadence" | "no_mirror" | "sun" => {}
        "water" => arm.weather = Weather::Clear,
        "empty" => {
            arm.weather = Weather::Clear;
            arm.surface = Surface::Off;
        }
        "weather" => arm.surface = Surface::Off,
        "current" => arm.bands = Bands::Current,
        "zero" => arm.bands = Bands::Zero,
        "wide" => arm.wide = true,
        "rectangle" | "wide_rectangle" => {
            arm.wide = which == "wide_rectangle";
            arm.surface = Surface::Rectangle;
        }
        "raster" => arm.surface = Surface::Raster,
        "upper" | "upper_stride" => {
            arm.weather = Weather::Upper;
            arm.stride = (which == "upper_stride").then_some(4);
        }
        "ground" => arm.weather = Weather::Ground,
        "stride" => arm.stride = Some(4),
        _ => panic!("unknown valley comparison {which}"),
    }
    arm
}

// The pose sequence spans the bed for diagnosis. Walkers in the
// playable scene advance at eye height on the ordinary fixed clock.
fn pose(reach: Reach, i: u32, solar: bool) -> Value {
    let position = f64::from(i.saturating_sub(23).min(95)) / 95.;
    let turn = f64::from(i.saturating_sub(118).min(190 - i)) / 36.;
    let t = turn * turn * (3. - 2. * turn);
    let (azimuth, elevation) = match reach {
        Reach::Bend => (332., 29.),
        Reach::Gorge => (81., 9.),
    };
    let sun = if solar { f64::from(i) / 60. } else { 0. };
    json!({"walk.auto":false,"walk.progress":position,"walk.contact":false,
          "walk.pan":-11.+16.*t,"walk.tilt":-14.+83.*t,
          "sun.azimuth":azimuth+sun,"sun.elevation":elevation})
}

fn setup(f: &mut Fixture, which: &str) {
    crate::support::require_recipe(&f.host);
    f.host.set_timing_requested(true);
    if which == "play" {
        let knobs = f.host.quality_knobs();
        let k = knobs
            .iter()
            .find(|k| k.name.ends_with("river.depth_refinement"))
            .expect("river depth");
        f.host.set_quality_knob(&k.name, 0).expect("play");
    }
    for (suffix, value) in [
        (
            "river.flow_band_cadence",
            if which == "cadence" { 2 } else { 1 },
        ),
        (
            "water.mirror_view_count",
            if which == "no_mirror" { 0 } else { 2 },
        ),
    ] {
        let knobs = f.host.quality_knobs();
        if let Some(entry) = knobs.iter().find(|k| k.name.ends_with(suffix)) {
            f.host
                .set_quality_knob(&entry.name, value)
                .expect("comparison knob");
        } else {
            assert!(
                matches!(which, "weather" | "empty")
                    || (which == "current" && suffix.starts_with("river.")),
                "no {suffix}"
            );
        }
    }
}

fn complete(f: &mut Fixture) -> FrameSample {
    thrum_test_support::wait::until("delayed timestamp batch", Duration::from_secs(60), || {
        f.device.poll(wgpu::PollType::Poll).expect("poll");
        f.host.poll_completed().expect("frame completion")
    })
}

fn drain_one(f: &mut Fixture, pending: &mut VecDeque<(u64, Option<Value>)>, out: &mut Vec<Value>) {
    let (serial, row) = pending.pop_front().expect("pending receipt");
    let sample = complete(f);
    assert_eq!(serial, sample.submission_order);
    if let Some(mut row) = row {
        row["timing"] = record::delayed(&sample);
        out.push(row);
    }
}

pub(super) fn run(gpu: &thrum_test_support::Gpu, directory: &std::path::Path) {
    let env = |name| std::env::var(name).expect("valley replay identity");
    let run = env("THRUM_VALLEY_TAKE");
    let route = env("THRUM_WATER_WALK");
    let reach = match route.as_str() {
        "bend" => Reach::Bend,
        "gorge" => Reach::Gorge,
        _ => panic!("unknown reach"),
    };
    let name = env("THRUM_VALLEY_ARM");
    let which = name.strip_suffix("_work").unwrap_or(&name);
    let measured = which != name;
    let mut recipe = arm(which);
    recipe.count_work = measured;
    let replay = recipe.build(reach).expect("survey");
    let mut masks = measured.then(|| {
        std::io::BufWriter::new(
            std::fs::File::create(directory.join(format!("{route}-{name}.mask")))
                .expect("coverage mask"),
        )
    });
    let game = replay.scene.game.with_recipe_temporal_sampling();
    let mut f = Fixture::portable_from_game(gpu, EXTENT, game, replay.scene.report);
    setup(&mut f, which);
    if let Some(weather) = &replay.weather {
        weather.observe_cost_work();
    }
    let view = f
        .output
        .create_view(&wgpu::TextureViewDescriptor::default());
    let target = SurfaceOutput {
        view: &view,
        extent: EXTENT,
    };
    let mut pending = VecDeque::with_capacity(2);
    let mut rows = Vec::with_capacity(FRAMES as usize);
    let mut peak = 0;
    let mut start = Instant::now();
    for frame in 0..SETTLE + FRAMES {
        if pending.len() == 2 {
            drain_one(&mut f, &mut pending, &mut rows);
        }
        assert!(f.host.has_free_slot());
        let index = frame.saturating_sub(SETTLE);
        let controls = pose(reach, index, which == "sun");
        f.parameters(&controls.to_string());
        if frame == SETTLE {
            start = Instant::now();
        }
        let observation = Duration::from_nanos(u64::from(frame) * STEP);
        let draw = f
            .host
            .drive(observation, Some(&target))
            .expect("valley frame");
        assert!(draw.submitted && draw.surface_presented && !draw.dropped_view);
        assert!(draw.overload.is_none() && draw.queued_ticks == 0);
        assert!(
            f.host.contribution_error().is_none(),
            "{:?}",
            f.host.contribution_error()
        );
        let serial = f.host.last_submission().expect("render identity");
        let depth = f.host.pending_frames();
        assert!(depth <= 2);
        peak = peak.max(depth);
        let row = (frame >= SETTLE).then(|| {
            let mut r =
                record::submitted(&f, replay.weather.as_ref(), replay.publication.observed());
            r["run"] = json!(run);
            r["index"] = json!(index);
            if let Some(output) = &mut masks {
                r["fragments"] = record::fragments(
                    &f,
                    replay.scene.fragments.as_ref().expect("river tap"),
                    output,
                );
            }
            r["controls"] = controls;
            r["in_flight"] = json!(depth);
            r["host_ns"] = json!(start.elapsed().as_nanos());
            r
        });
        pending.push_back((serial, row));
    }
    while !pending.is_empty() {
        drain_one(&mut f, &mut pending, &mut rows);
    }
    if let Some(mut output) = masks {
        std::io::Write::flush(&mut output).expect("coverage write");
    }
    let end = start.elapsed();
    assert_eq!(f.host.pending_frames(), 0);
    assert_eq!(rows.len(), FRAMES as usize);
    let knobs: std::collections::BTreeMap<_, _> = f
        .host
        .quality_knobs()
        .into_iter()
        .map(|k| (k.name, k.value))
        .collect();
    let result = json!({
        "version":1,"run":run,"reach":route,"arm":name,"generation":f.caps.generation(),
        "adapter":f.caps.adapter().name,"backend":format!("{:?}",f.caps.adapter().backend),
        "recipe":format!("{:?}",f.caps.recipe().expect("recipe")),
        "reconstruction":format!("{:?}",f.host.reconstruction()),
        "settings":knobs,"quality":env("THRUM_WATER_QUALITY"),"extent":f.extent,"warmup":SETTLE,
        "policy":{"capacity":2,"readback":if measured {"fragment-copy"} else {"delayed-timestamps"},"images":false,
            "timing":f.host.timing_requested(),"work_counts":true,"instrumented_fragments":measured,"step_ns":STEP},
        "peak":peak,"elapsed_ns":end.as_nanos(),"rows":rows
    });
    let bytes = serde_json::to_vec(&result).expect("valley JSON");
    std::fs::write(directory.join(format!("{route}-{name}.json")), bytes).expect("valley receipt");
}
