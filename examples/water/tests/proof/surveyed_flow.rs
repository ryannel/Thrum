//! A game can author a fixed survey directly. Run both arms to see why
//! assigning a current on its own produces no local flow-band chop.
use crate::support::Fixture;
use serde_json::json;
use thrum_water::BandSupport;
use water_scene::shore::surveyed;

#[expect(
    clippy::print_stderr,
    reason = "opt-in survey prints the first probe and correction once per arm"
)]
pub(crate) fn run(gpu: &thrum_test_support::Gpu, out: &std::path::Path) {
    for registered in [false, true] {
        let scene = surveyed(registered).expect("fixed surveyed chart");
        let mut f = Fixture::from_game(gpu, [640, 360], scene.game, scene.report);
        f.parameters(r#"{"walk.auto":false,"walk.progress":0.14,"walk.contact":false}"#);
        f.warm_cooked();
        let mut frames = Vec::new();
        let mut evaluations = 0;
        for i in 0..120 {
            f.frame_without_timings(2.0 + f64::from(i) / 60.);
            let map = scene.map.lock().expect("displayed map");
            let report = f.report.lock().expect("submitted report");
            let probes = [[0., 0.], [-2., -10.]].map(|point| {
                let p = report
                    .surveyed_flow(&map, 0, point, scene.wind)
                    .expect("valid chart");
                let m = p.wet.expect("wet");
                assert_eq!(
                    p.support,
                    if registered {
                        BandSupport::Available
                    } else {
                        BandSupport::CurrentOnly
                    }
                );
                if i > 0 {
                    assert!(p.elapsed.is_some_and(|s| s > 0.0));
                }
                json!({"point":point,"body":p.body,"river_chart":p.registration,
                    "level_m":m.row.level,"depth_m":m.depth,"velocity_mps":m.row.current,
                    "input":p.input_gains,"limited":p.gains,"enabled":p.bands_enabled,
                    "support":format!("{:?}",p.support)})
            });
            if report.flow_bands_ran == Some(true) {
                evaluations += 1;
            }
            frames.push(json!({"frame":i,"water_seconds":report.water_seconds,"evaluated":report.flow_bands_ran,"probes":probes}));
        }
        let name = if registered {
            "registered"
        } else {
            "current-only"
        };
        let action = if registered {
            "registered"
        } else {
            "Call Map::add_river with the matching first sample before Water::mapped"
        };
        eprintln!(
            "{name} band evaluations {evaluations}/120. {action}. First view {}",
            frames[0]
        );
        std::fs::write(
            out.join(format!("{name}.json")),
            json!({"action":action,"wind_variance_m2":scene.wind,"frames":frames}).to_string(),
        )
        .expect("write flow observations");
        if registered {
            assert!(evaluations > 0);
        } else {
            assert!(evaluations <= 1);
        }
    }
}
