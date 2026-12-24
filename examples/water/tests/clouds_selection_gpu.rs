//! The sea's opt-in weather state and contribution on the ordinary Metal route.
#[cfg(target_os = "macos")]
use crate::support;

#[test]
fn sea_front_uses_one_clock_and_the_trade_wind_in_both_shells() {
    use water_scene::{clouds::Selection, island::Wind};
    let read = |key: &str| match key {
        "THRUM_WATER_CLOUDS" => Some("front".into()),
        "THRUM_WATER_FRONT_TIME" => Some("680".into()),
        "THRUM_WATER_WEATHER_SPEED" => Some("60".into()),
        _ => None,
    };
    let choice = Selection::from_query("?clouds=front&weather-speed=60&front-time=680").unwrap();
    assert_eq!(Selection::from_variables(read), Some(choice));
    let spatial =
        Selection::from_query("?clouds=front&weather-speed=60&front-time=680&front-air=spatial")
            .unwrap();
    assert_ne!(choice, spatial);
    assert_eq!(
        Selection::from_variables(|key| match key {
            "THRUM_WATER_FRONT_AIR" => Some("spatial".into()),
            _ => read(key),
        }),
        Some(spatial)
    );
    assert_eq!(
        Selection::from_query("?clouds=front&weather-speed=60&front-time=680&front-air=average"),
        Some(choice)
    );
    for q in [
        "?clouds=front&weather-speed=61",
        "?clouds=front&front-time=-1",
        "?clouds=front&front-air=unavailable",
    ] {
        assert!(Selection::from_query(q).is_none());
    }
    let mut state = choice.state(None).unwrap();
    assert!((state.time() - 680.0).abs() < 1e-10);
    state.step(1, 1.0 / 60.0).unwrap();
    let [dx, dz] = state.travel();
    assert!((state.time() - 681.0).abs() < 1e-10);
    assert!((dx.hypot(dz) - Wind::Trade.forcing().wind_speed).abs() < 1e-10);
}

thrum_test_support::macos_gpu_test! {
fn sea_weather_is_opt_in_and_submitted_after_water() {
    use support::Fixture;
    use water_scene::{clouds::Selection, settings::Settings};

    let Some(gpu) = thrum_test_support::gpu("sea weather selection", Some(wgpu::Backend::Metal)) else { return };
    assert_eq!(Settings::from_query(""), Settings::OpenSea);
    assert!(Selection::from_query("").is_none());
    assert!(Selection::from_query("?clouds=off").is_none());
    let Some(selection) = Selection::from_query("?optics=trade&shade=1&clouds=fair") else {
        panic!("the selected weather replaces the stand-in");
    };
    assert_eq!(Selection::from_variables(|key| (key == "THRUM_WATER_CLOUDS").then(|| "fair".into())), Some(selection));
    let off = selection.build(false, false).expect("paired control");
    assert!(off.weather.is_none() && off.ground().is_none());
    let mut off = Fixture::from_game(&gpu, [48, 28], off.game.with_temporal_sampling(true), off.report);
    let first = off.frame_without_timings(0.0);
    assert!(off.host.scene_graph().expect("compiled graph").pass_names().all(|name| !name.contains("cloud ")));
    let enabled = selection.build(false, true).expect("weather scene");
    let tap = enabled.weather.expect("weather publication");
    let mut on = Fixture::from_game(&gpu, [48, 28], enabled.game, enabled.report);
    on.frame_without_timings(0.0);
    let sample = on.frame_without_timings(0.05);
    let passes = on.host.scene_graph().expect("compiled graph");
    let names: Vec<_> = passes.pass_names().collect();
    let position = |pass| names.iter().position(|name| name.ends_with(pass)).unwrap_or_else(|| panic!("{pass}: {names:?}"));
    assert!(position("water surface") < position("cloud trace"));
    assert!(position("cloud trace") < position("cloud compose"));
    assert!(position("cloud sky overlay") < position("water surface"));
    assert!(tap.weather_columns().is_some());
    assert!(tap.sky_products().is_some());
    assert!(sample.tick > first.tick);
}
}

thrum_test_support::macos_gpu_test! {
fn a_storm_front_keeps_its_parcels_and_pass_order_at_every_quality() {
    use support::Fixture;
    use thrum_water::quality::Preset;
    use water_scene::clouds::Selection;

    let Some(gpu) = thrum_test_support::gpu("storm front presets", Some(wgpu::Backend::Metal)) else { return };
    let original=water_scene::quality::launch();
    let mut parcels=None;
    for (preset, spatial, quality, extent) in [
        (Preset::High,false,2,[24,14]),
        (Preset::High,true,2,[24,14]),
        (Preset::Low,false,0,[15,9]),
        (Preset::Medium,true,1,[20,12]),
        (Preset::Ultra,true,2,[24,14]),
    ] {
        water_scene::quality::set_launch(preset.into());
        let query=if spatial {"?clouds=front&front-time=1330&front-air=spatial"} else {"?clouds=front&front-time=1330"};
        let front = Selection::from_query(query).unwrap()
            .build(false,true).expect("frontal sky");
        assert!(front.ground().is_none());
        let weather = front.weather.expect("storm publication");
        let mut scene = Fixture::from_game(&gpu,[48,28],front.game,front.report);
        scene.frame_without_timings(0.0);
        scene.frame_without_timings(0.05);
        assert_eq!(scene.host.view_volume_storage().is_some(),spatial);
        let report=weather.front_report().expect("submitted front");
        assert!(report.parcels>0 && report.upload_bytes>0);
        assert_eq!(report.quality,quality);
        assert_eq!(report.extent,extent);
        assert_eq!(*parcels.get_or_insert(report.parcels),report.parcels);
        assert!(report.rain > 0.0 && report.streaks > 0, "{report:?}");
        let graph=scene.host.scene_graph().expect("compiled graph");
        let names:Vec<_>=graph.pass_names().collect();
        let index=|label:&str|names.iter().position(|name|name.ends_with(label))
            .unwrap_or_else(|| panic!("{label}: {names:?}"));
        assert!(index("cloud front density")<index("cloud front shadow"));
        assert!(index("cloud front shadow")<index("cloud front lighting"));
        assert!(index("cloud front lighting")<index("cloud sky overlay"));
        assert!(index("cloud sky overlay")<index("water surface"));
        assert!(index("cloud front shadow")<index("water surface"));
        assert!(index("water surface")<index("cloud trace"));
        assert!(index("cloud trace")<index("cloud compose"));
    }
    water_scene::quality::set_launch(original);
}
}
