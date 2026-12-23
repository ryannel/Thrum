//! The 2D scene variants whose compiled graphs are recorded: no interface, no light.

use crate::support::sprite_fixture as fixture;
use thrum_render::{
    sprite::{SpriteRect, SpriteRow, SpriteScene},
    synthetic::CaptureSource,
};
use thrum_test_support::record::GraphRecord;

pub(crate) fn record(gpu: &thrum_test_support::Gpu) -> GraphRecord {
    let mut record = GraphRecord::default();
    for recipe in fixture::RECIPES {
        let (_device, queue, caps) = fixture::metal(gpu, recipe, 1);
        for format in [fixture::FORMAT, fixture::FLOAT] {
            let extent = [16, 12];
            let sheet = fixture::sheet(
                [1, 1],
                &[255; 4],
                &[SpriteRect {
                    origin: [0; 2],
                    size: [1; 2],
                }],
            );
            let scene = SpriteScene::new(sheet, 1);
            let source = fixture::Scene::new(vec![SpriteRow::new(0, [0.0; 2])], 1);
            let mut host = fixture::host_for_format(&caps, &queue, extent, source, scene, format);
            for capture in [
                None,
                Some(CaptureSource::Sdr),
                Some(CaptureSource::SceneLinear),
            ] {
                if let Some(capture) = capture {
                    host.enable_submitted_capture_from(
                        1,
                        thrum_render::runtime::CaptureLimits::default(),
                        capture,
                    )
                    .expect("prepare the captured graph");
                }
                let graph = host
                    .scene_graph_variant(capture.is_some())
                    .expect("prepared 2D graph");
                assert!(graph.pass_names().all(|pass| !pass.contains("interface")));
                record.add(
                    &format!("{recipe} {format:?} capture={capture:?}"),
                    &graph,
                    &host.storage_report().to_string(),
                );
                let counts = host.creation_report();
                assert!(
                    counts
                        .rows
                        .iter()
                        .all(|row| !row.label.contains("interface"))
                );
                assert!(
                    counts
                        .pipelines
                        .iter()
                        .all(|row| !row.label.contains("interface"))
                );
                host.disable_submitted_capture();
            }
        }
    }
    record
}
