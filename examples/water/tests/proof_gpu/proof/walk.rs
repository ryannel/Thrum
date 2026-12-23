//! Submitted-motion and serial-completion driver. The GPU tap is off for measurements.
use crate::proof_gpu::{json, limits, proof_game, settings, support, take_image};
use std::{env, fs, path::Path, time::Instant};

pub(crate) fn run(gpu: &thrum_test_support::Gpu, directory: &Path) {
    let (game, report) = proof_game(true);
    let dock = matches!(settings(), crate::proof_gpu::Settings::Dock { .. });
    let extent = [960, 540];
    let mut fixture = support::Fixture::from_game(gpu, extent, game, report);
    let integer = |key, default| {
        env::var(key).map_or(default, |v| v.parse::<u32>().expect("positive frame count"))
    };
    let frames = integer("THRUM_WATER_FRAMES", 288);
    let fps = integer("THRUM_WATER_FPS", 24);
    let settle = integer("THRUM_WATER_SETTLE", 0);
    assert!(frames > 0 && fps > 0);
    let mode = env::var("THRUM_WATER_WALK_MODE").unwrap_or_else(|_| "motion".into());
    let profile = mode == "profile";
    let timing = profile || mode == "timing";
    assert!(timing || mode == "motion", "use motion, timing or profile");
    let inputs: Option<Vec<serde_json::Value>> =
        env::var_os("THRUM_WATER_WALK_INPUT").map(|source| {
            serde_json::from_slice(&fs::read(source).expect("motion controls"))
                .expect("one control object per frame")
        });
    if let Some(path) = &inputs {
        assert_eq!(path.len(), frames as usize);
    }
    let mut log = Vec::with_capacity(frames as usize);
    let mut prior = None;
    for frame in 0..settle + frames {
        let index = frame.saturating_sub(settle);
        if let Some(inputs) = &inputs {
            let input = &inputs[index as usize];
            if prior != Some(input) {
                fixture.parameters(&input.to_string());
                prior = Some(input);
            }
        }
        let tap = frame >= settle && !timing;
        if tap {
            fixture
                .host
                .enable_submitted_capture_with_limits(u64::from(index) + 2, limits())
                .expect("capture");
        }
        let seconds = f64::from(frame) / f64::from(fps);
        let begin = Instant::now();
        let sample = if profile {
            fixture.frame(seconds)
        } else {
            fixture.frame_without_timings(seconds)
        };
        let completion_ms = begin.elapsed().as_secs_f64() * 1000.0;
        if frame < settle {
            continue;
        }
        if tap {
            let image = take_image(&mut fixture);
            assert_eq!(image.sample.submission_order, sample.submission_order);
            assert_eq!(image.sample.history_identity, sample.history_identity);
            fs::write(directory.join(format!("{index:05}.rgba")), &image.rgba)
                .expect("submitted frame");
            fixture.host.disable_submitted_capture();
        }
        let gauges = (tap && dock).then(|| dock_gauges(&mut fixture));
        let report = fixture.report.lock().expect("water report");
        let mirrors = report
            .submitted_mirrors
            .map(|slots| slots.map(|slot| slot.map(|view| view.level)));
        let counters = profile.then(|| crate::proof_gpu::sample_json(&sample));
        let wake = report.interaction.as_ref().map(|r|json!({"solves":r.solves, "regions":r.regions,"labelling_ms":r.labelling_ms,"sums":r.source_sums,"reuses":r.source_reuses,"endpoints":r.endpoints}));
        log.push(json!({"index":index,"gauges":gauges,"profile":counters,"interaction":wake,"projection":format!("{:?}",report.caustic_projection),"seconds":seconds,"tick":sample.tick,"alpha":sample.presentation_alpha,
            "queued":sample.queued_ticks,"advanced":sample.completed_ticks,"history":sample.history_identity,
            "submission":sample.submission_order,"render_extent":sample.render_extent,"mirrors":mirrors,
            "jitter":sample.jitter_phase,"completion_ms":completion_ms,"tick_ms":sample.tick_cpu.as_secs_f64()*1000.0,
            "upload_ms":sample.upload_cpu.as_secs_f64()*1000.0,"drive_ms":sample.wall.as_secs_f64()*1000.0}));
    }
    let report = fixture.report.lock().expect("report");
    let quality = report
        .quality
        .as_ref()
        .map(|q| json!({"asked":q.asked.to_string(),"runs":q.runs.to_string()}));
    let weather = if matches!(settings(), crate::proof_gpu::Settings::Walk { .. }) {
        crate::proof_gpu::walk_clouds().map(|value| format!("{:?}", value.weather))
    } else {
        None
    };
    let record = json!({"extent":extent,"fps":fps,"settle":settle,"frames":log,"route":format!("{:?}",settings()),
        "weather":weather,
        "timing_only":timing,"profiled":profile,"controls":inputs,"backend":"Metal","kernel":report.kernel_path,
        "reconstruction":format!("{:?}",fixture.host.reconstruction()),"quality":quality});
    fs::write(directory.join("walk.json"), record.to_string()).expect("walk record");
}

// Sample the same readouts that a player sees, outside the timed interval.
// The gauges use the most recently completed simulation tick.
fn dock_gauges(fixture: &mut support::Fixture) -> serde_json::Value {
    use thrum_app::Game;
    drop(fixture.game.poll_status());
    let descriptor: serde_json::Value =
        serde_json::from_str(&fixture.game.controls().describe_json()).expect("player controls");
    let mut values = serde_json::Map::new();
    for spec in descriptor["controls"].as_array().expect("controls") {
        let key = spec["key"].as_str().expect("key");
        if key.starts_with("dock.") && spec["kind"] == "readout" {
            values.insert(key.to_owned(), spec["value"].clone());
        }
    }
    assert!(values.contains_key("dock.volume"));
    values.into()
}
