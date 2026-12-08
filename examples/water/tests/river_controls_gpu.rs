//! River typed controls, parameter file round-trip, and live edits without rebuilds or foam resets.
#[cfg(target_os = "macos")]
mod support;

#[test]
fn river_parameter_file_and_typed_controls_round_trip() {
    let raw = include_str!("../river.params.json");
    let parsed: serde_json::Value =
        serde_json::from_str(raw).expect("river.params.json must be valid JSON");
    let object = parsed
        .as_object()
        .expect("river.params.json must be an object");
    for (key, check) in [
        (
            "river.enabled",
            object
                .get("river.enabled")
                .and_then(serde_json::Value::as_bool)
                .is_some(),
        ),
        (
            "spring.stage",
            object
                .get("spring.stage")
                .and_then(serde_json::Value::as_f64)
                .is_some(),
        ),
        (
            "lake.stage",
            object
                .get("lake.stage")
                .and_then(serde_json::Value::as_f64)
                .is_some(),
        ),
        (
            "river.flow_bands",
            object
                .get("river.flow_bands")
                .and_then(serde_json::Value::as_bool)
                .is_some(),
        ),
        (
            "sky.solar_time",
            object
                .get("sky.solar_time")
                .and_then(serde_json::Value::as_f64)
                .is_some(),
        ),
    ] {
        assert!(check, "river.params.json missing typed control {key}");
    }
}

thrum_test_support::macos_gpu_test! {
fn river_controls_preserve_pipelines_resources_and_foam() {
    use std::time::Duration;
    use water_scene::{island::Wind, river};

    let name = "river_controls_preserve_pipelines_resources_and_foam";
    let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    support::island::with_cooked_island(name, || {
        let store = support::river_store();
        let scene = river::build(Wind::Calm, true, Some(&store)).expect("river scene");
        let map = scene.map;
        let (foam_tap, _) = scene.foam.expect("river foam tap");
        let mut fixture = support::Fixture::from_game(&gpu, [160, 90], scene.game, scene.report);
        fixture.parameters(r#"{"camera.river":4,"sun.elevation":48}"#);
        fixture.warm_cooked();

        let mut clock = 0.0;
        for _ in 0..12 {
            clock += 1.0 / 30.0;
            fixture.frame_without_timings(clock);
        }
        let before_pipelines = fixture
            .host
            .pipeline_creation_count()
            .expect("creation counters");
        let before_resources = fixture.report.lock().expect("report").resources.clone();
        let witness = foam_tap.latest().expect("river foam witness");
        let foam_total = |fixture: &support::Fixture| -> f64 {
            let stocks = support::foam_stocks(fixture, &witness);
            stocks
                .iter()
                .map(|cell| f64::from(cell[0] + cell[1] + cell[2]))
                .sum()
        };
        let initial_foam = foam_total(&fixture);
        assert!(
            initial_foam > 1.0,
            "stream foam must accumulate before live control edits: {initial_foam}"
        );

        // Load the saved parameter file: all typed river controls apply cleanly.
        fixture.parameters(include_str!("../river.params.json"));
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(map.lock().expect("river map").rivers_enabled());
        assert!(map.lock().expect("river map").flow_bands_enabled());

        // Move the stream's flow and lake's level: nothing rebuilds and foam is not reset.
        for edit in [
            r#"{"spring.stage":0.85,"lake.stage":0.85}"#,
            r#"{"spring.stage":0.25,"lake.stage":0.15}"#,
            r#"{"spring.stage":0.65,"lake.stage":0.60}"#,
        ] {
            fixture.parameters(edit);
            clock += 1.0 / 30.0;
            fixture.frame_without_timings(clock);
            let foam_now = foam_total(&fixture);
            assert!(
                foam_now > initial_foam * 0.25,
                "moving stream flow or lake stage reset foam: {foam_now} vs {initial_foam}"
            );
            assert_eq!(
                fixture.host.pipeline_creation_count(),
                Some(before_pipelines),
                "moving stream flow or lake stage rebuilt pipelines"
            );
            assert_eq!(
                fixture.report.lock().expect("report").resources,
                before_resources,
                "moving stream flow or lake stage rebuilt resources"
            );
        }

        // Toggle flow bands off and back on without rebuilding.
        fixture.parameters(r#"{"river.flow_bands":false}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(!map.lock().expect("river map").flow_bands_enabled());
        assert_eq!(
            fixture.report.lock().expect("report").flow_bands_ran,
            Some(false)
        );
        fixture.parameters(r#"{"river.flow_bands":true}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(map.lock().expect("river map").flow_bands_enabled());
        assert_eq!(
            fixture.report.lock().expect("report").flow_bands_ran,
            Some(true)
        );

        // Toggle the river selection off and back on without rebuilding.
        fixture.parameters(r#"{"river.enabled":false}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(!map.lock().expect("river map").rivers_enabled());
        fixture.parameters(r#"{"river.enabled":true}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(map.lock().expect("river map").rivers_enabled());

        // Solar time moves cleanly from dawn through noon to night.
        for hour in [6.5_f32, 12.0, 18.5, 0.0] {
            fixture.parameters(&format!(r#"{{"sky.solar_time":{hour}}}"#));
            clock += 1.0 / 30.0;
            fixture
                .host
                .advance_without_rendering(Duration::from_secs_f64(clock))
                .expect("advance solar time");
        }
        fixture.frame_without_timings(clock + 1.0 / 30.0);

        assert_eq!(
            fixture.host.pipeline_creation_count(),
            Some(before_pipelines),
            "typed river controls must not rebuild pipelines"
        );
        assert_eq!(
            fixture.report.lock().expect("report").resources,
            before_resources,
            "typed river controls must not rebuild water resources"
        );
    });
}
}
