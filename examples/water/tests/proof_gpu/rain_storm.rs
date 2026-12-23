//! Matched submitted views of the bank and launches on the physical rain clock.
use super::{ground_inspection, support::Fixture};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use thrum_render::runtime::{FrameWorld, SceneSource};
use thrum_test_support::Gpu;
use water_scene::island::{Storm, build_slanted_shelter};

const EXTENT: [u32; 2] = [2560, 1440];
const STEP: f64 = 0.016_666_667;

pub(super) fn cost(gpu: &Gpu) -> Value {
    let arms =
        [("Off", 0), ("Medium", 2), ("Ultra", 4)].map(|(name, level)| measure(gpu, name, level));
    json!({"target":"mac-metal", "extent":EXTENT, "scene":"rain-slanted-shelter",
        "capture":false, "arms":arms})
}

fn measure(gpu: &Gpu, name: &str, level: u32) -> Value {
    let Storm {
        game,
        report,
        weather,
        tiles,
        ..
    } = build_slanted_shelter(true).expect("storm");
    let mut f = Fixture::from_game(gpu, EXTENT, game, report);
    f.warm_cooked_with_clock(|_| 0.0);
    let knob = f
        .host
        .quality_knobs()
        .into_iter()
        .find(|k| k.name.ends_with("water.rain_impacts"))
        .expect("impacts");
    f.host.set_quality_knob(&knob.name, level).expect("impacts");
    let mut views = Vec::new();
    let mut tick = 0;
    for (view, start) in [
        ("eave", 372_u32),
        ("peak", 900),
        ("paving", 1200),
        ("lake", 1632),
    ] {
        // Keep the entire front and all stores live between windows.
        // Give every tier the same history and six warm submissions.
        while tick < start - 3 {
            tick = (tick + 3).min(start - 3);
            f.host
                .advance_without_rendering(Duration::from_secs_f64(f64::from(tick) * STEP))
                .expect("advance committed rain");
        }
        let mut frames = Vec::new();
        for half in 1..=30 {
            let sample = f.frame((f64::from(tick) + 0.5 * f64::from(half)) * STEP);
            if half <= 6 {
                continue;
            }
            assert_eq!(sample.render_extent, EXTENT);
            assert_eq!(sample.queued_ticks, 0);
            let mut row = super::sample_json(&sample);
            row["tick_cpu_ms"] = json!(sample.tick_cpu.as_secs_f64() * 1000.0);
            row["upload_cpu_ms"] = json!(sample.upload_cpu.as_secs_f64() * 1000.0);
            row["completion_upper_ms"] = json!(f.last_elapsed.as_secs_f64() * 1000.0);
            let front = weather.front_report().expect("front frame");
            let report = f.report.lock().expect("submitted water");
            let rain = report.rain_impacts.expect("contact schedule");
            row["cloud_streaks"] = json!(front.streaks);
            row["bands"] = json!(report.rain_drops);
            row["events"] = json!([rain.streaks, rain.splashes, rain.rings]);
            frames.push(row);
        }
        tick += 15;
        let field = tiles.lock().expect("bank stores");
        let receipt = field.receipt();
        views.push(json!({"view":view,"start":start,"frames":frames,
            "incident":receipt.incident,"balance":receipt.balance_error(),
            "puddles":receipt.puddles, "lake":receipt.external_reservoir}));
    }
    let active = f
        .host
        .quality_knobs()
        .into_iter()
        .find(|k| k.name == knob.name)
        .expect("committed quality");
    assert_eq!(active.value, level);
    let water = f.report.lock().expect("water");
    let source = f.host.scene_shader_source().expect("forward shader");
    json!({"arm":name,"level":level, "views":views, "resources":water.resources,
        "forward_sampled_textures":ground_inspection::fragment_textures(source,"shadowed_fragment"),
        "surface_sampled_textures":water.surface_sampled_textures,
        "sampled_texture_limit":f.caps.limits().max_sampled_textures_per_shader_stage})
}

pub(super) fn fixed(gpu: &Gpu, directory: &Path) -> Value {
    let ticks: Vec<u32> = serde_json::from_str(include_str!("../fixtures/slanted-shelter.json"))
        .expect("same checkpoints as Chrome");
    let Storm {
        game,
        report,
        weather,
        tiles,
        ..
    } = build_slanted_shelter(true).expect("storm");
    let mut f = Fixture::from_game(gpu, EXTENT, game, report);
    f.warm_cooked_with_clock(|_| 0.0);
    let mut images = Vec::new();
    for tick in ticks {
        let mut image = ground_inspection::checkpoint_at(
            &mut f,
            f64::from(tick) * STEP,
            &format!("bank-{tick}"),
            directory,
        );
        assert_eq!(image["sample"]["tick"], tick);
        let front = weather.front_report().expect("submitted front");
        let water = f.report.lock().expect("submitted water");
        let rain = water.rain_impacts.expect("impact counts");
        let [fine, coarse] = water.rain_drops.expect("rain bands");
        let field = tiles.lock().expect("rain tiles");
        let receipt = field.receipt();
        assert_eq!(front.streaks, 0);
        assert!(receipt.balance_error().abs() < 1e-9);
        if tick == 0 || tick == 1920 {
            assert_eq!(rain, thrum_water::RainImpactReport::default());
        }
        if tick == 514 {
            assert!(rain.streaks > 0 && rain.splashes > 0 && rain.rings > 0);
            assert!(
                receipt.roofs > 0.0
                    && receipt.walls > 0.0
                    && receipt.puddles > 0.0
                    && receipt.external_reservoir > 0.0
            );
        }
        image["weather"] = json!({
            "eyeRain":front.rain, "cloudStreaks":front.streaks, "uploaded":front.upload_bytes,
            "quality":front.quality, "parcels":front.parcels, "x":front.extent[0], "y":front.extent[1],
        });
        image["rain"] = json!({
            "streaks":rain.streaks, "splashes":rain.splashes, "rings":rain.rings,
            "fine":fine, "coarse":coarse, "incident":receipt.incident, "roofs":receipt.roofs,
            "walls":receipt.walls, "puddles":receipt.puddles, "lake":receipt.external_reservoir,
            "balance":receipt.balance_error(),
        });
        images.push(image);
    }
    json!({"target":"mac-metal","commit":std::env::var("THRUM_WATER_COMMIT").ok(),
        "scene":"rain-slanted-shelter","mode":"fixed","extent":EXTENT,"images":images})
}

pub(super) fn launch_view() -> Option<String> {
    let name = std::env::var(water_scene::clouds::passage::VARIABLE).ok()?;
    assert!(
        matches!(name.as_str(), "tower.pair.at1450" | "tower.quarter.at1450"),
        "select the onboard or quartering rain passage"
    );
    assert!(
        matches!(super::settings(), super::Settings::OpenSea),
        "the launches select their own site"
    );
    Some(name)
}

pub(super) fn launches(view: &str) -> water_scene::clouds::Scene {
    view.parse::<water_scene::clouds::passage::Passage>()
        .expect("boat camera")
        .build(true)
        .expect("two launches beneath a front")
}

pub(super) fn boat_checkpoints(gpu: &Gpu, directory: &Path, view: &str) -> Value {
    let ticks: Vec<u32> = serde_json::from_str(include_str!("../fixtures/moving-boat.json"))
        .expect("same checkpoints as Chrome");
    let scene = launches(view);
    let weather = scene.weather.expect("storm");
    let mut f = Fixture::from_game(gpu, EXTENT, scene.game, scene.report);
    // The launches have no asynchronously cooked island. Match the browser's
    // eight stationary submissions before advancing the weather clock.
    for _ in 0..8 {
        f.frame_without_timings(0.);
    }
    let mut images = Vec::new();
    for tick in ticks {
        let mut image = ground_inspection::checkpoint_at(
            &mut f,
            f64::from(tick) * STEP,
            &format!("boat-{tick}"),
            directory,
        );
        assert_eq!(image["sample"]["tick"], tick);
        let front = weather.front_report().expect("submitted front");
        let water = f.report.lock().expect("submitted water");
        let rain = water.rain_impacts.expect("moving rain");
        let [fine, coarse] = water.rain_drops.expect("rain bands");
        assert_eq!(front.streaks, 0);
        if tick == 0 {
            assert_eq!(rain, thrum_water::RainImpactReport::default());
        }
        if matches!(tick, 124 | 358) {
            assert!(
                front.rain > 0.
                    && rain.moving_streaks > 0
                    && rain.moving_splashes > 0
                    && rain.intercepted > 0,
                "{view} at {tick}, {rain:?}"
            );
            assert!(rain.splashes > rain.moving_splashes && rain.rings > 0 && fine + coarse > 0);
        }
        image["weather"] = json!({
            "eyeRain":front.rain,"cloudStreaks":front.streaks,"uploaded":front.upload_bytes,
            "quality":front.quality,"parcels":front.parcels,"x":front.extent[0],"y":front.extent[1],
        });
        image["rain"] = json!({
            "streaks":rain.streaks,"splashes":rain.splashes,"rings":rain.rings,
            "fine":fine,"coarse":coarse,"movingStreaks":rain.moving_streaks,
            "movingSplashes":rain.moving_splashes,"intercepted":rain.intercepted,
        });
        images.push(image);
    }
    json!({"target":"mac-metal","commit":std::env::var("THRUM_WATER_COMMIT").ok(),
        "scene":view,"mode":"fixed","extent":EXTENT,"images":images})
}

pub(super) fn boat_cost(gpu: &Gpu) -> Value {
    // Match the camera, wave forcing and storm clock in each pair.
    let pairs = ["tower.pair.at1450", "tower.quarter.at1450"].map(|name| {
        let take = name
            .parse::<water_scene::clouds::passage::Passage>()
            .expect("boat camera");
        let arms = [false, true].map(|wet| boat_arm(gpu, take, wet));
        json!({"passage":name, "arms":arms})
    });
    json!({"target":"mac-metal","extent":EXTENT,"scene":"rain-moving-boat","capture":false,"pairs":pairs})
}

fn boat_arm(gpu: &Gpu, take: water_scene::clouds::passage::Passage, wet: bool) -> Value {
    let scene = if wet {
        take.build(true)
    } else {
        take.dry_launches()
    }
    .expect("boat front");
    let weather = scene.weather.expect("storm");
    let mut f = Fixture::from_game(gpu, EXTENT, scene.game, scene.report);
    f.frame_without_timings(0.);
    let mut tick = 0_u32;
    let mut views = Vec::new();
    for (view, start) in [("downwind", 124_u32), ("turn", 358), ("wake", 594)] {
        while tick < start - 3 {
            tick = (tick + 3).min(start - 3);
            f.host
                .advance_without_rendering(Duration::from_secs_f64(f64::from(tick) * STEP))
                .expect("advance both launches");
        }
        let mut frames = Vec::new();
        for half in 1..=30 {
            let sample = f.frame((f64::from(tick) + 0.5 * f64::from(half)) * STEP);
            if half <= 6 {
                continue;
            }
            assert_eq!(sample.render_extent, EXTENT);
            assert_eq!(sample.queued_ticks, 0);
            let mut row = super::sample_json(&sample);
            row["tick_cpu_ms"] = json!(sample.tick_cpu.as_secs_f64() * 1000.);
            row["render_cpu_ms"] = json!(sample.render_cpu.as_secs_f64() * 1000.);
            row["upload_cpu_ms"] = json!(sample.upload_cpu.as_secs_f64() * 1000.);
            row["completion_upper_ms"] = json!(f.last_elapsed.as_secs_f64() * 1000.);
            let eye = f
                .host
                .source()
                .frame(
                    f.host.world().source(),
                    sample.presentation_alpha,
                    f.extent,
                    None,
                )
                .expect("submitted boat camera")
                .view
                .camera_position();
            row["eye"] = json!(eye);
            let front = weather.front_report().expect("submitted front");
            let report = f.report.lock().expect("submitted water");
            assert_eq!(front.streaks, 0);
            assert_eq!(report.rain_impacts.is_some(), wet);
            let rain = report.rain_impacts.unwrap_or_default();
            row["front"] = json!([front.rain, front.parcels, front.quality, front.streaks]);
            row["bands"] = json!(report.rain_drops);
            row["events"] = json!([
                rain.streaks,
                rain.splashes,
                rain.rings,
                rain.moving_streaks,
                rain.moving_splashes,
                rain.intercepted
            ]);
            frames.push(row);
        }
        tick += 15;
        views.push(json!({"view":view,"start":start,"frames":frames}));
    }
    let source = f.host.scene_shader_source().expect("forward shader");
    let water = f.report.lock().expect("water");
    json!({"wet":wet,"views":views,"resources":water.resources,
                "forward_sampled_textures":ground_inspection::fragment_textures(source,"shadowed_fragment"),
                "surface_sampled_textures":water.surface_sampled_textures,
                "sampled_texture_limit":f.caps.limits().max_sampled_textures_per_shader_stage})
}
