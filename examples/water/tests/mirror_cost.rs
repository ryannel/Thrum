//! Capture-off 1440p timing arms with identical scene inputs and view counts.
use serde_json::{Value, json};
use std::path::Path;
use thrum_render::runtime::{FrameWorld, SceneSource};
use water_scene::island::{self, Wind};

const EXTENT: [u32; 2] = [2560, 1440];

pub(super) fn run(gpu: &thrum_test_support::Gpu, output: &Path) {
    let views: Vec<_> = [
        ("lake", 15, Wind::Calm, [12.0, 0.0]),
        ("sea-under-island", 16, Wind::Trade, [0.0, 12.0]),
    ]
    .into_iter()
    .map(|(name, view, wind, levels)| {
        let prior = arm(gpu, view, wind, None);
        let arms: Vec<_> = (0..=2)
            .map(|count| arm(gpu, view, wind, Some(count)))
            .collect();
        assert!(arms.iter().all(|arm| arm["camera"] == prior["camera"]));
        json!({
            "name":name, "view":view, "wind":format!("{wind:?}"),
            "levels":levels, "prior":prior, "arms":arms
        })
    })
    .collect();
    let record = json!({
        "target": "mac-metal", "capture": false, "extent": EXTENT,
        "commit": std::env::var("THRUM_WATER_COMMIT").expect("cost revision"), "views": views,
    });
    std::fs::write(
        output.join("mirror-cost.json"),
        serde_json::to_vec_pretty(&record).expect("timing record"),
    )
    .expect("save paired mirror record");
}

fn arm(gpu: &thrum_test_support::Gpu, view: u32, wind: Wind, count: Option<u32>) -> Value {
    let build = if count.is_some() {
        island::build_mirror
    } else {
        island::build_mirror_reference
    };
    let (game, report, _, _) = build(wind).expect("mirror cost scene");
    let mut fixture = super::support::Fixture::from_game(gpu, EXTENT, game, report);
    fixture.parameters(&format!(r#"{{"camera.island":{view}}}"#));
    fixture.warm_cooked();
    if let Some(count) = count {
        let knob = fixture
            .host
            .quality_knobs()
            .into_iter()
            .find(|knob| knob.name.ends_with("water.mirror_view_count"))
            .expect("listed mirror count");
        fixture
            .host
            .set_quality_knob(&knob.name, count)
            .expect("mirror count");
    }
    for i in 0..8 {
        fixture.frame(1.0 + f64::from(i) / 120.0);
    }
    let frames: Vec<_> = (8..24)
        .map(|i| {
            let frame = fixture.frame(1.0 + f64::from(i) / 120.0);
            let mut row = super::sample_json(&frame);
            let report = fixture.report.lock().expect("water report");
            let draws = report.submitted_mirrors;
            assert_eq!(draws.is_some(), count.is_some());
            row["active_levels"] = json!(
                draws
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|view| view.level)
                    .collect::<Vec<_>>()
            );
            row["completion_upper_ms"] = json!(fixture.last_elapsed.as_secs_f64() * 1000.0);
            row
        })
        .collect();
    let camera = fixture
        .host
        .source()
        .frame(fixture.host.world().source(), 1.0, EXTENT, None)
        .expect("cost camera")
        .view;
    let resources = fixture
        .report
        .lock()
        .expect("water report")
        .resources
        .clone();
    json!({
        "count":count, "frames":frames, "resources":resources, "optics_enabled":true,
        "scene_mirror_enabled":count.is_some(),
        "camera":{"position":camera.camera_position(), "view_projection":camera.view_proj_columns()},
    })
}
