//! Live control edits change tick records while keeping the prepared water.
#[cfg(target_os = "macos")]
use crate::support;

thrum_test_support::macos_gpu_test! {
fn rain_controls_preserve_the_prepared_yard_and_elapsed_drop_history() {
    use water_scene::island::{Wind, build_rain_all};
    use std::time::Duration;
    let name = "rain_controls_gpu::rain_controls_preserve_the_prepared_yard_and_elapsed_drop_history";
    let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    support::island::with_cooked_island(name, || {
        let (game, report, map, _) = build_rain_all(Wind::Calm, true).expect("rain yard");
        let mut yard = support::Fixture::from_game(&gpu, [160, 90], game, report);
        yard.parameters(r#"{"rain.rate":0}"#);
        yard.warm_cooked();
        assert_eq!(streak_passes(&yard.frame(2.0)), 0);
        let before = yard.host.pipeline_creation_count().expect("creation counters");
        let resources = yard.report.lock().expect("report").resources.clone();
        let mut clock = 2.0;
        let mut advance = |yard: &mut support::Fixture, mut ticks: u32| {
            // Commit the intermediate history on the real world timeline.
            // Only the endpoint needs Metal to verify the submitted drop counts.
            while ticks > 3 {
                clock += 3.0 / 60.0;
                ticks -= 3;
                yard.host
                    .advance_without_rendering(Duration::from_secs_f64(clock))
                    .expect("commit rain history without an intermediate view");
            }
            clock += f64::from(ticks) / 60.0;
            streak_passes(&yard.frame(clock))
        };
        let rates = || {
            let map = map.lock().expect("display map");
            let history = map.rain().expect("rain bands").history();
            (history.last, (history.last - 60..=history.last).map(|tick| history.rate(tick)).collect::<Vec<_>>())
        };
        assert_eq!(yard_drops(&yard.report), Some([0; 2]));
        yard.parameters(include_str!("../rain.params.json"));
        yard.parameters(r#"{"camera.island":8}"#);
        assert_eq!(advance(&mut yard, 65), 1);
        assert!(rates().1.iter().all(|&rate| rate > 0.0));
        assert!(yard_drops(&yard.report).is_some_and(|count| count.iter().all(|&value| value > 0)));
        let report = std::sync::Arc::clone(&yard.report);
        let impacts = || report_counts(&report);
        assert!(impacts().is_some_and(|n| n.streaks > 0 && n.splashes > 0),
            "near rain must strike the yard, got {:?}", impacts());

        // The beach is twelve metres below the fallback lake. It must
        // keep its uniform shower, without an airborne layer of impacts.
        yard.parameters(r#"{"camera.island":7}"#);
        assert_eq!(advance(&mut yard, 2), 1);
        assert_eq!(impacts(), Some(thrum_water::RainImpactReport::default()));
        yard.parameters(r#"{"camera.island":8}"#);
        assert_eq!(advance(&mut yard, 2), 1);
        assert!(impacts().is_some_and(|n| n.splashes > 0));

        yard.parameters(r#"{"rain.enabled":false,"rain.drying":3}"#);
        assert_eq!(advance(&mut yard, 12), 0);
        assert!(yard_drops(&yard.report).is_some_and(|count| count.iter().any(|&value| value > 0)),
            "existing rings should finish");
        assert_eq!(rates().1[60].to_bits(), 0);
        assert_eq!(advance(&mut yard, 60), 0);
        let paused = rates();
        assert!(paused.1.iter().all(|&rate| rate == 0.0));
        assert_eq!(yard_drops(&yard.report), Some([0; 2]));
        assert_eq!(report_counts(&yard.report), Some(thrum_water::RainImpactReport::default()));

        yard.parameters(r#"{"rain.enabled":true,"rain.drying":0}"#);
        assert_eq!(advance(&mut yard, 8), 1);
        let restarted = rates();
        assert!(restarted.0 > paused.0);
        assert!(restarted.1[..52].iter().all(|&rate| rate == 0.0));
        assert!(restarted.1[55..].iter().all(|&rate| rate > 0.0));
        assert_eq!(yard.host.pipeline_creation_count(), Some(before));
        assert_eq!(yard.report.lock().expect("report").resources, resources);
    });
}
}

#[cfg(target_os = "macos")]
fn report_counts(report: &water_scene::SharedReport) -> Option<thrum_water::RainImpactReport> {
    report.lock().expect("rain report").rain_impacts
}

#[cfg(target_os = "macos")]
fn streak_passes(frame: &thrum_render::runtime::FrameSample) -> usize {
    frame
        .gpu_pass_ns
        .as_ref()
        .expect("Metal timing")
        .passes()
        .iter()
        .filter(|pass| pass.name.ends_with(thrum_water::RAIN_STREAKS_PASS))
        .count()
}

#[cfg(target_os = "macos")]
fn yard_drops(report: &water_scene::SharedReport) -> Option<[usize; 2]> {
    report.lock().expect("rain report").rain_drops
}
