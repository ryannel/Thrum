//! Capture-off timestamps for the authored portable temporal routes.
use crate::proof_gpu::{proof_game, sample_json, settings, support};
use serde_json::json;
use std::path::Path;
use thrum_render::synthetic::{Reconstruction, RenderScale};

pub(super) fn run(gpu: &thrum_test_support::Gpu, output: &Path) {
    let route = std::env::var("THRUM_WATER_ROUTE").expect("temporal timing route");
    assert!(matches!(
        route.as_str(),
        "beach-stability" | "lens-crossing" | "under-light"
    ));
    let present = std::env::var_os("THRUM_WATER_COST_ABSENT").is_none();
    let (game, report) = proof_game(present);
    let mut fixture =
        support::Fixture::from_game(gpu, [2560, 1440], game.with_temporal_sampling(true), report);
    assert_eq!(fixture.host.reconstruction(), Reconstruction::Taau);
    let scale = RenderScale::STEPS
        .into_iter()
        .find(|step| step.percent() == 50)
        .expect("half scale");
    fixture.host.set_render_scale(scale).expect("1280×720 draw");
    if std::env::var_os(thrum_app::sky::STORE_VARIABLE).is_some() {
        fixture.warm_cooked();
    }

    let number = |name: &str, default| {
        std::env::var(name).map_or(default, |value| {
            value.parse::<f64>().expect("finite camera control")
        })
    };
    if route == "beach-stability" {
        let camera = number("THRUM_WATER_ISLAND_CAMERA", 0.0);
        fixture.parameters(&json!({ "camera.island": camera }).to_string());
    } else {
        let (depth, pitch) = std::env::var("THRUM_WATER_DIVE_HOLD").map_or((0.0, 0.0), |hold| {
            let (depth, pitch) = hold.split_once(',').expect("dive depth,pitch");
            (depth.parse().expect("depth"), pitch.parse().expect("pitch"))
        });
        fixture.parameters(
            &json!({
                "camera.depth": depth,
                "camera.pitch": pitch,
                "camera.bearing": number("THRUM_WATER_DIVE_BEARING", 90.0),
                "camera.fov": number("THRUM_WATER_DIVE_FOV", 105.0),
                "camera.lateral": number("THRUM_WATER_DIVE_LATERAL", 0.0),
                "camera.surface_follow": 0.0,
                "camera.setback": number("THRUM_WATER_DIVE_SETBACK", 0.0),
                "sun.elevation": 60.0,
            })
            .to_string(),
        );
    }

    // Identical sample times on all arms, with both tick-advance and repeat
    // presentations. Warm the station before collecting GPU timestamps.
    let mut frames = Vec::new();
    for index in 0..32 {
        let sample = fixture.frame(1.0 + f64::from(index) / 120.0);
        assert_eq!(sample.render_extent, [1280, 720]);
        if index >= 8 {
            let mut row = sample_json(&sample);
            let report = fixture.report.lock().expect("water report");
            row["lens_admitted"] = json!(report.underwater_admitted);
            row["water_history_valid"] = json!(report.submitted_surface_history_valid);
            frames.push(row);
        }
    }

    assert!(
        frames
            .iter()
            .any(|frame| frame["whole_timed_gpu_ms"].is_number()),
        "GPU frame timestamps"
    );
    if present {
        assert!(
            frames
                .iter()
                .any(|frame| frame["water_history_valid"].as_bool() == Some(true)),
            "the water contribution submits reusable history"
        );
    }
    let commit = std::env::var("THRUM_WATER_COMMIT").expect("measured revision");
    let controls: std::collections::BTreeMap<_, _> = std::env::vars()
        .filter(|(key, _)| key.starts_with("THRUM_WATER_") && key != "THRUM_WATER_OUTPUT")
        .collect();
    let record = json!({
        "commit": commit, "target": "mac-metal", "water": present,
        "output_extent": [2560, 1440], "render_extent": [1280, 720],
        "capture": false, "route": route, "dive": settings().dive().map(|(_, site)| site.name()),
        "controls": controls, "frames": frames,
    });
    std::fs::write(
        output.join("temporal-cost.json"),
        serde_json::to_vec_pretty(&record).expect("timing JSON"),
    )
    .expect("save temporal timing record");
}
