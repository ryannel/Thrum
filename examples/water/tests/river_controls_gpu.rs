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

#[cfg(target_os = "macos")]
fn find_test_points(map: &thrum_water_model::Map) -> ([f64; 2], usize, [f64; 2], [f64; 2]) {
    let (origin, step, extent) = map.bed().lattice();
    let mut riffle = None;
    let mut lake = None;
    let mut sea = None;
    for iz in (0..extent[1]).step_by(4) {
        for ix in (0..extent[0]).step_by(4) {
            let p = [origin[0] + ix as f64 * step, origin[1] + iz as f64 * step];
            let Some(sample) = map.sample(p) else {
                continue;
            };
            if sample.depth < 0.15 {
                continue;
            }
            if riffle.is_none() && map.river_of(sample.body).is_some() {
                let g = map.flow_gains(sample.body, p);
                if g[0] > 0.05 || g[1] > 0.05 {
                    riffle = Some((p, sample.body));
                }
            } else if lake.is_none() && sample.body == 1 {
                lake = Some(p);
            } else if sea.is_none() && sample.body == 0 && sample.depth > 1.0 {
                sea = Some(p);
            }
            if let (Some((r, rb)), Some(l), Some(s)) = (riffle, lake, sea) {
                return (r, rb, l, s);
            }
        }
    }
    panic!("expected riffle, lake, and sea points on the river island");
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "query coordinates use GPU metres"
)]
fn gpu_query_points(
    fixture: &mut support::Fixture,
    query: &thrum_water::query::QueryMailbox,
    points: &[[f64; 2]],
) -> Vec<thrum_water::query::QueryAnswer> {
    use std::time::Duration;
    use thrum_render::runtime::FrameWorld;
    use thrum_water::query::{BodyQuery, QueryPoint};

    let current = fixture.host.world().source().tick;
    let use_tick = current + 1;
    query.post(
        fixture.endpoint(current),
        vec![BodyQuery {
            id: 707,
            generation: 1,
            points: points
                .iter()
                .map(|p| QueryPoint {
                    position: [p[0] as f32, p[1] as f32],
                    radius: 0.001,
                    use_tick,
                })
                .collect(),
        }],
    );
    fixture.finish_tick_queries();
    let answers = query
        .drain(
            fixture.endpoint(use_tick),
            Duration::from_secs_f64(1.0 / 60.0),
        )
        .into_iter()
        .find(|body| body.id == 707)
        .expect("gpu query answers for body 707");
    answers.points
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
        let query = scene.query;
        let (foam_tap, _) = scene.foam.expect("river foam tap");
        let (riffle_pt, riffle_body, lake_pt, sea_pt) =
            find_test_points(&map.lock().expect("river map"));
        let game = scene.game.with_fixed_update_endpoint(|_, _| {});
        let mut fixture = support::Fixture::from_game(&gpu, [160, 90], game, scene.report);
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

        // Toggle flow bands off: CPU gains and GPU body queries must both drop flow bands.
        fixture.parameters(r#"{"river.flow_bands":false}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        let calm_level = {
            let guard = map.lock().expect("river map");
            assert!(!guard.flow_bands_enabled());
            assert_eq!(guard.flow_gains(riffle_body, riffle_pt), [0.0, 0.0]);
            guard.sample(riffle_pt).expect("riffle still wet").row.level
        };
        assert_eq!(
            fixture.report.lock().expect("report").flow_bands_ran,
            Some(false)
        );
        let answers_no_flow = gpu_query_points(&mut fixture, &query, &[riffle_pt]);
        assert!(
            answers_no_flow[0].surface.wet
                && (answers_no_flow[0].surface.sample.height - calm_level).abs() < 2e-3,
            "disabling river.flow_bands must suppress flow-band height in GPU body queries: got {} vs calm {}",
            answers_no_flow[0].surface.sample.height,
            calm_level
        );

        fixture.parameters(r#"{"river.flow_bands":true}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(map.lock().expect("river map").flow_bands_enabled());
        assert_eq!(
            fixture.report.lock().expect("report").flow_bands_ran,
            Some(true)
        );

        // Toggle river.enabled off: river queries become dry while Lake (1) and Sea (0) stay wet.
        fixture.parameters(r#"{"river.enabled":false}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        {
            let guard = map.lock().expect("river map");
            assert!(!guard.rivers_enabled());
            assert!(guard.sample(riffle_pt).is_none(), "disabled river must be dry");
            assert_eq!(
                guard.sample(lake_pt).map(|s| s.body),
                Some(1),
                "Island lake must remain wet when river.enabled is false"
            );
            assert_eq!(
                guard.sample(sea_pt).map(|s| s.body),
                Some(0),
                "Sea must remain wet when river.enabled is false"
            );
        }
        let answers_off = gpu_query_points(&mut fixture, &query, &[riffle_pt, lake_pt, sea_pt]);
        assert!(
            !answers_off[0].surface.wet,
            "GPU query on disabled river must be dry"
        );
        assert!(
            answers_off[1].surface.wet,
            "GPU query on Island lake must stay wet"
        );
        assert!(
            answers_off[2].surface.wet,
            "GPU query on Sea must stay wet"
        );

        fixture.parameters(r#"{"river.enabled":true}"#);
        clock += 1.0 / 30.0;
        fixture.frame_without_timings(clock);
        assert!(map.lock().expect("river map").rivers_enabled());
        assert!(
            map.lock().expect("river map").sample(riffle_pt).is_some(),
            "re-enabled river must be wet again"
        );
        let answers_on = gpu_query_points(&mut fixture, &query, &[riffle_pt]);
        assert!(
            answers_on[0].surface.wet,
            "GPU query on re-enabled river must be wet"
        );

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
