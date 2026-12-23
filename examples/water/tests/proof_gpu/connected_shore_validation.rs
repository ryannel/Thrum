//! The sea keeps covering the submerged bed where it meets the tidal chart.
use std::path::Path;

use serde_json::json;
use thrum_app::sky::ContentStatus;
use thrum_render::synthetic::Reconstruction;
use water_scene::{channel, island::Wind};

use super::support;

pub(super) fn run(gpu: &thrum_test_support::Gpu, directory: &Path) {
    let extent = [512, 288];
    let draw = |water| {
        let depth = support::depth::DepthTap::default();
        let scene = channel::build_connected(Wind::Trade, water).expect("tidal chart input");
        let game = scene
            .game
            .with_recipe_temporal_sampling()
            // These raster samples locate the former ribbon from the
            // channel's offshore-facing view, not the finished island shot.
            .with_presentation_camera(|_| channel::VIEWS[3])
            .with_contribution(Box::new(depth.contribution(extent)), || {
                ContentStatus::Drawn(1)
            });
        let (device, queue, caps) = support::device(gpu);
        let caps = caps
            .with_recipe_override("apple-tile")
            .expect("Apple recipe");
        let mut view = support::Fixture::prepare((device, queue, caps), extent, game, scene.report);
        assert_eq!(view.host.reconstruction(), Reconstruction::MetalFx);
        view.warm_cooked();
        view.parameters(r#"{"sun.elevation":6,"sea.stage":0.45}"#);
        for time in [10.0, 11.0] {
            view.frame_without_timings(time);
        }
        // Match the exact raster projection even if asset warmup drew for
        // different numbers of jitter phases in the two runs.
        view.host.invalidate_history();
        let sample = view.frame_without_timings(12.0);
        (
            depth.read(&view),
            depth.projection(),
            sample.tick,
            sample.presentation_alpha,
        )
    };
    let (wet, wet_view, tick, alpha) = draw(true);
    let (dry, dry_view, dry_tick, dry_alpha) = draw(false);
    assert_eq!(tick, dry_tick);
    assert_eq!(alpha.to_bits(), dry_alpha.to_bits());
    assert_eq!(
        wet_view.to_cols_array().map(f32::to_bits),
        dry_view.to_cols_array().map(f32::to_bits)
    );
    let samples = [
        (440, 167),
        (440, 195),
        (480, 200),
        (480, 218),
        (320, 159),
        (380, 165),
    ]
    .map(|(x, y): (usize, usize)| {
        let index = y * 512 + x;
        let (water, bed) = (wet[index], dry[index]);
        assert!(
            water > bed + 0.0001,
            "uncovered submerged chart-mouth bed at ({x}, {y}): water {water}, bed {bed}"
        );
        json!({"pixel": [x, y], "water_reverse_z": water, "terrain_reverse_z": bed})
    });
    let receipt = json!({
        "target": "mac-metal", "reconstructor": "MetalFx", "recipe": "apple-tile",
        "extent": extent, "tide_m": 0.45, "engine_time": 12.0, "tick": tick,
        "alpha": alpha, "raster_projection": wet_view.to_cols_array_2d(), "samples": samples,
    });
    std::fs::write(
        directory.join("connected-shore-depth.json"),
        serde_json::to_vec_pretty(&receipt).expect("depth receipt"),
    )
    .expect("write depth receipt");
}
