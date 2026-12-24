//! A scene without an interface builds nothing for one: the graphs it does build, and a live opt-in control.

mod interface_absent_snapshot;
mod interface_presented_snapshot;

#[test]
fn presented_metalfx_and_its_twin_match_their_record() {
    let Some(gpu) =
        thrum_test_support::gpu("no-interface 3D presentation", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    interface_presented_snapshot::record(&gpu).check(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/records/presented_3d.txt"
    ));
}

use crate::support::sprite_fixture as fixture;
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameError, FrameHost, SceneFrame, SceneSource, SpriteSceneRequests},
    sprite::{InterfaceConfig, NamedSheet, SpriteFrame, SpriteRect, SpriteScene},
    synthetic::FrameLighting,
};

#[test]
fn the_2d_graphs_match_their_record_and_only_the_control_allocates_interface_objects() {
    let Some(gpu) = thrum_test_support::gpu("no-interface closure", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    interface_absent_snapshot::record(&gpu).check(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/records/scene_2d.txt"
    ));
    for recipe in fixture::RECIPES {
        let (device, queue, caps) = fixture::metal(&gpu, recipe, 2);
        let sheet = || {
            fixture::sheet(
                [1, 1],
                &[255; 4],
                &[SpriteRect {
                    origin: [0; 2],
                    size: [1; 2],
                }],
            )
        };
        let settle = || {
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(queue.submit([])),
                    timeout: Some(std::time::Duration::from_secs(5)),
                })
                .expect("retire preparation uploads");
            device.get_internal_counters().hal.buffers.read()
        };
        let before = settle();
        let absent = fixture::configured_host(
            &caps,
            &queue,
            [16, 12],
            fixture::Scene::new(Vec::new(), 1),
            SpriteScene::new(sheet(), 1),
        );
        let without = settle() - before;
        drop(absent);
        let before = settle();
        let source = Active(
            fixture::Scene::new(Vec::new(), 1),
            InterfaceConfig {
                cooked: None,
                sheets: vec![NamedSheet::pixel("interface control", sheet())],
                row_capacity: 1,
                glyphs: false,
            },
        );
        let host = pollster::block_on(FrameHost::new_2d(
            &caps,
            &queue,
            fixture::scene_config([16, 12]),
            fixture::World::default(),
            source,
            SpriteScene::new(sheet(), 1),
            SpriteSceneRequests::default(),
        ))
        .expect("prepare the positive control");
        assert!(
            settle() - before > without,
            "the control adds row, order, frame and view buffers"
        );
        let graph = host.scene_graph().expect("compiled control");
        assert!(graph.pass_names().any(|pass| pass == "interface stage"));
        let creation = host.creation_report();
        assert!(
            creation
                .pipelines
                .iter()
                .any(|row| row.label == "interface" && row.render > 0)
        );
        assert!(creation.rows.iter().any(|row| row.label == "interface"
            && row.counts.texture_views > 0
            && row.counts.textures > 0));
    }
}

struct Active(fixture::Scene, InterfaceConfig);

impl SceneSource<SourceTick> for Active {
    fn extract(&self, extractor: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        self.0.extract(extractor, page)
    }

    fn frame(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        self.0.frame(source, alpha, extent, lighting)
    }

    fn sprites(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpriteFrame<'_>, FrameError> {
        self.0.sprites(source, alpha, extent)
    }

    fn interface_config(&self) -> Option<InterfaceConfig> {
        Some(self.1.clone())
    }
}
