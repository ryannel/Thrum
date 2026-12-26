//! Brushed metal that mirrors what lies close by, filmed while nothing moves.
use super::metalfx_motion_fixture::{film, light};
use std::io::Write;

use thrum_render::{
    abi::MaterialRecord,
    capabilities::ReflectionsRequest,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameError, SceneFrame, SceneSource},
    synthetic::{FrameLighting, Reconstruction, SyntheticLight, SyntheticScene, SyntheticView},
};

const EXTENT: [u32; 2] = [256, 160];
/// Shelves of 80 by 1 by 40 cm, 12 cm apart, each with a white strip along its front.
const SHELVES: u16 = 5;
const SHELF: [f32; 3] = [0.4, 0.005, 0.2];
const STRIP: [f32; 3] = [0.4, 0.005, 0.005];

struct Shelves(SyntheticView);

impl SceneSource<SourceTick> for Shelves {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            for shelf in 0..u32::from(SHELVES) {
                let height = 2.0 + 0.12 * f64::from(shelf);
                for (part, half, z) in [(0, SHELF, 0.0), (1, STRIP, 0.205)] {
                    let basis = [
                        [half[0], 0.0, 0.0],
                        [0.0, half[1], 0.0],
                        [0.0, 0.0, half[2]],
                    ];
                    let slot = 2 * shelf + part;
                    sink.push_placed(
                        slot,
                        1,
                        u128::from(slot) + 1,
                        [0.0, height, z],
                        basis,
                        u64::from(part),
                    );
                }
            }
        })
    }

    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: self.0,
            lighting: FrameLighting::Diagnostic(SyntheticLight {
                direction_to_light: [0.0, 0.0, 1.0],
                irradiance: [3.0; 3],
            }),
        })
    }
}

/// The underside of each shelf mirrors the white strip of the one below it, 12 cm away. One row of its pixels
/// lies centimetres behind the next, so whether a ray meets the strip hangs on where it starts. Nothing moves,
/// and the light of the shelves stays as it is, though the samples of each picture lie elsewhere.
pub(super) fn brushed_metal_keeps_its_light_beside_what_it_mirrors() {
    let Some(opened) = thrum_test_support::open(
        "brushed metal",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Native,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let caps = opened
        .capabilities
        .with_recipe_override("apple-tile")
        .expect("Apple tile recipe");
    let shown = |reflections| {
        let mut scene = SyntheticScene::grid(2 * u32::from(SHELVES)).expect("shelves");
        // Below the shelves, so that their undersides show, and a little to one side of their middle.
        scene.view = SyntheticView::perspective(
            [0.01, 0.35, 3.8],
            [0.01, 2.3, 0.0],
            [0.0, 1.0, 0.0],
            0.34,
            1.6,
            0.05,
            80.0,
        )
        .expect("a camera below the shelves")
        .with_metalfx();
        let material = |shade, surface| MaterialRecord {
            base_rgba: [shade, shade, shade, 1.0],
            surface,
            ..Default::default()
        };
        scene.materials = vec![
            material(0.5, [1.0, 0.2, 1.0, 0.0]),
            material(1.0, [1.0, 1.0, 0.0, 0.0]),
        ];
        scene.reflections = reflections;
        let source = Shelves(scene.view);
        let film = film(
            &caps,
            &opened.queue,
            Reconstruction::MetalFx,
            scene,
            source,
            EXTENT,
            48,
        );
        film[24..]
            .iter()
            .map(|image| mean(image))
            .collect::<Vec<_>>()
    };
    let bare = shown(ReflectionsRequest::Off)[23];
    let lights = shown(ReflectionsRequest::Screen);
    let whole = lights.iter().sum::<f64>() / lights.len() as f64;
    let step = lights
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .sum::<f64>()
        / (lights.len() - 1) as f64;
    let share = step / (whole - bare);
    writeln!(
        std::io::stdout().lock(),
        "the shelves give {whole:.4} of white, {bare:.4} of it with nothing mirrored; what they mirror changes by {:.1}% from picture to picture",
        100.0 * share
    )
    .expect("write target proof");
    assert!(whole > 1.2 * bare, "the shelves mirror one another");
    assert!(share < 0.07, "brushed metal pulses: {lights:.4?}");
}

/// The mean light of a picture, as a share of white.
fn mean(image: &[u8]) -> f64 {
    let pixels = image.as_chunks::<4>().0;
    pixels.iter().map(|pixel| light(pixel[1])).sum::<f64>() / pixels.len() as f64
}
