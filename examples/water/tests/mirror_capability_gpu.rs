//! WATERS' mirror preparation and runtime knobs on Metal.
#[cfg(target_os = "macos")]
use support::mirrors;
#[cfg(target_os = "macos")]
mod support;

thrum_test_support::macos_gpu_test! {
fn omitted_capability_and_live_knob_endpoints() {
    use std::time::Duration;
    use thrum_app::sky::StillWorld;
    use thrum_render::{contribution::QualityInvalidation, runtime::FrameWorld};
    use thrum_water::query::{BodyQuery, QueryPoint};
    let Some(gpu) = thrum_test_support::gpu("water mirror capability", Some(wgpu::Backend::Metal)) else { return };
    let (mut off, report, _) = mirrors::fixture(&gpu, false);
    off.host.set_timing_requested(true);
    let sample = off.frame();
    if let Some(timing) = &sample.gpu_pass_ns {
        assert!(timing.passes().iter().all(|pass| !pass.name.contains("secondary view opaque")));
    }
    assert!(report.lock().expect("off report").resources.iter().all(|(name, _)| !name.starts_with("water mirror")));
    assert!(report.lock().expect("off report").submitted_mirrors.is_none());
    assert!(off.host.quality_knobs().iter().all(|knob| !knob.name.starts_with("water.mirror")));
    drop(off);

    use thrum_water::quality::Preset;
    let (mut rig, report, queries, control) = mirrors::fixture_at(&gpu, true, Preset::Low);
    rig.frame_at(Duration::ZERO);
    assert!(report.lock().expect("Low launch").submitted_mirrors.is_none());
    // Two eligible basins make a missing view observable even at the middle preset.
    for (preset, expected, split) in [
        (Preset::Ultra, 2, true),
        (Preset::Low, 0, true),
        (Preset::Medium, 1, false),
        (Preset::Low, 0, false),
        (Preset::High, 2, true),
    ] {
        control.request(preset);
        if split {
            rig.split_frame_at(Duration::ZERO);
        } else {
            rig.frame_at(Duration::ZERO);
        }
        assert!(rig.host.contribution_error().is_none());
        let state = report.lock().expect("mirror change");
        assert_eq!(state.quality.as_ref().expect("resolved").runs.preset(), Some(preset));
        let draws = state.submitted_mirrors.iter().flatten().flatten().count();
        assert_eq!(draws, expected, "{preset:?}, split={split}");
    }
    rig.host.set_timing_requested(true);
    let initial = rig.host.pipeline_creation_count().expect("creation counters");
    let knobs = rig.host.quality_knobs();
    let count = knobs.iter().find(|knob| knob.name == "water.mirror_view_count").expect("mirror count");
    let extent = knobs.iter().find(|knob| knob.name == "water.mirror_view_extent").expect("mirror extent");
    assert_eq!(count.range, 0..=2);
    assert_eq!(extent.range, 25..=50);
    assert_eq!(count.invalidation, QualityInvalidation::None);
    assert_eq!(extent.invalidation, QualityInvalidation::None);

    let mut baseline = None;
    for (count, percent, size) in [(0, 25, [40, 23]), (2, 25, [40, 23]), (2, 50, [80, 45])] {
        rig.host.set_quality_knob("water.mirror_view_count", count).expect("count knob");
        rig.host.set_quality_knob("water.mirror_view_extent", percent).expect("extent knob");
        let sample = rig.frame_at(Duration::ZERO);
        if let Some(timing) = &sample.gpu_pass_ns {
            let passes = timing.passes().iter().filter(|pass| pass.name.contains("secondary view opaque"));
            assert_eq!(passes.count(), count as usize);
        }
        let draws = report.lock().expect("water report").submitted_mirrors.expect("mirror report");
        assert_eq!(draws.iter().flatten().count(), count as usize);
        assert!(draws.iter().flatten().all(|draw| draw.extent == size));
        assert_eq!(rig.host.pipeline_creation_count(), Some(initial));
        let endpoint = <StillWorld as FrameWorld>::source(rig.host.world());
        // Clear the mailbox's accepted branch between repeated observations
        // of the same committed endpoint. The GPU still reads that endpoint.
        queries.post(thrum_render::extract::SourceTick { timeline: endpoint.timeline + 1, ..endpoint }, Vec::new());
        let next = thrum_render::extract::SourceTick { tick: endpoint.tick + 1, ..endpoint };
        queries.post(endpoint, vec![BodyQuery {
            id: 1, generation: 1,
            points: [[-6.0, 0.0], [6.0, 0.0]].map(|position| QueryPoint {
                position, radius: 0.0, use_tick: next.tick,
            }).into(),
        }]);
        rig.host.ask_tick_stage().expect("query at unchanged world tick");
        rig.device.poll(wgpu::PollType::wait_indefinitely()).expect("query readback");
        let answer = queries.drain(next, Duration::from_secs_f64(1.0/60.0)).pop().unwrap_or_else(|| panic!("submitted answers for mirror count {count}, extent {percent}: {:?}", queries.stats()));
        assert_eq!(answer.points.len(), 2);
        let sample = format!("{:?}", answer.points);
        assert_eq!(baseline.get_or_insert_with(|| sample.clone()), &sample);
    }
}
}
