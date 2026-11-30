//! Capture-off 1440p timing arms with identical scene inputs and view counts.
use serde_json::json;
use std::path::Path;
use water_scene::island::{self, Wind};

const EXTENT: [u32; 2] = [2560, 1440];

pub(super) fn run(gpu: &thrum_test_support::Gpu, output: &Path) {
    let mut cases = Vec::new();
    for (name, view, wind) in [
        ("lake", 1, Wind::Calm),
        ("sea-under-island", 3, Wind::Trade),
    ] {
        let mut arms = Vec::new();
        for count in 0..=2 {
            let (game, report, _, _) = island::build_mirror(wind).expect("mirror cost scene");
            let mut fixture = super::support::Fixture::from_game(gpu, EXTENT, game, report);
            fixture.parameters(&format!(r#"{{"camera.island":{view}}}"#));
            fixture.warm_cooked();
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
            for i in 0..8 {
                fixture.frame(1.0 + f64::from(i) / 120.0);
            }
            let frames = (8..24)
                .map(|i| {
                    let frame = fixture.frame(1.0 + f64::from(i) / 120.0);
                    let mut row = super::sample_json(&frame);
                    let report = fixture.report.lock().expect("water report");
                    let draws = report.submitted_mirrors.expect("prepared mirrors");
                    row["active_levels"] = json!(
                        draws
                            .into_iter()
                            .flatten()
                            .map(|view| view.level)
                            .collect::<Vec<_>>()
                    );
                    row["completion_upper_ms"] = json!(fixture.last_elapsed.as_secs_f64() * 1000.0);
                    row
                })
                .collect::<Vec<_>>();
            let resources = fixture
                .report
                .lock()
                .expect("water report")
                .resources
                .clone();
            arms.push(json!({"count": count, "frames": frames, "resources":resources}));
        }
        cases.push(json!({"name":name, "view":view, "wind":format!("{wind:?}"), "arms":arms}));
    }
    let record = json!({
        "target": "mac-metal", "capture": false, "extent": EXTENT,
        "commit": std::env::var("THRUM_WATER_COMMIT").expect("cost revision"), "views": cases,
    });
    std::fs::write(
        output.join("mirror-cost.json"),
        serde_json::to_vec_pretty(&record).expect("timing record"),
    )
    .expect("save paired mirror record");
}
