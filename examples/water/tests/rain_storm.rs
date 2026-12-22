//! Matched submitted views of the bank on the physical rain clock.
use super::{ground_inspection, support::Fixture};
use serde_json::{Value, json};
use std::path::Path;
use thrum_test_support::Gpu;
use water_scene::island::{Storm, build_slanted_shelter};

const EXTENT: [u32; 2] = [2560, 1440];
const STEP: f64 = 0.016_666_667;

pub(super) fn fixed(gpu: &Gpu, directory: &Path) -> Value {
    let ticks: Vec<u32> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/puddles/slanted-shelter.json"
    ))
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
