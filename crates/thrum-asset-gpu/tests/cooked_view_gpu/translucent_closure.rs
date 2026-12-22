//! LIGHTING WP3.2 on Metal (`thrum-asset-gpu`): a cooked placement's transmission amount
//! and colour and a `cooked_surface` hook's `transmission` reach the light step, and a
//! placement that sets neither is the first closure.

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, Drawn, MaterialHook,
    MaterialOutcome, MeshPlacement, await_drawn, draw_endpoint,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::{
    capabilities::DeviceCapabilities,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};
use thrum_test_support::{Opened, Scratch, target::SIZE, wait};

use super::support::{World, camera};

const EXPOSURE: f32 = 1.0 / 25_000.0;
const CARD: &str = "meshes/card";
const WHITE: &str = "textures/white";

const HOOK_RED_TRANSMISSION: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.transmission = vec4(0.95, 0.25, 0.15, 0.6);
    return out;
}";

struct FixedLit(SyntheticView, Arc<Mutex<FrameLighting>>);

impl SceneSource<SourceTick> for FixedLit {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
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
            lighting: *self.1.lock().expect("lighting"),
        })
    }
}

fn cook_card(scratch: &Scratch) -> std::path::PathBuf {
    let source = scratch.join("source");
    fs::create_dir_all(source.join("meshes")).expect("mesh directory");
    fs::create_dir_all(source.join("textures")).expect("texture directory");
    // A flat grid in XZ (normal +Y), rotated upright by the placement.
    demo::write_grid_gltf(&source.join("meshes"), "card", 2, 0.8).expect("card mesh");
    demo::write_checker_png(&source.join("textures/white.png"), 4, [255, 255, 255])
        .expect("white texture");
    let store = AssetStore::new(scratch.join("store"));
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store.root().to_path_buf(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);
    store.root().to_path_buf()
}

fn render_card(
    queue: &wgpu::Queue,
    caps: &DeviceCapabilities,
    store: &Path,
    placement: MeshPlacement,
    hook: Option<&str>,
) -> Vec<u8> {
    // Camera looks straight down at the horizontal card (normal +Y) from above, while the Sun
    // shines from below (-Y), so the near side receives zero direct sunlight.
    let view = camera([0.0, 2.2, 0.01], [0.0, 0.0, 0.0]);
    let light = Arc::new(Mutex::new(FrameLighting::Photometric(
        PhotometricEnvironment {
            toward_sun: [0.0, -1.0, 0.0],
            sun_lux: 30_000.0,
            sun_colour: [1.0; 3],
            ambient_lux: [0.0; 3],
            background_radiance: [0.0; 3],
        },
    )));
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = view;
    scene.instances[0].deactivate();
    let mut host = pollster::block_on(FrameHost::new(
        caps,
        queue,
        FrameConfig {
            render_extent: [SIZE; 2],
            surface: None,
        },
        World,
        FixedLit(view, Arc::clone(&light)),
        scene,
        EXPOSURE,
    ))
    .expect("host");
    let mut config = CookedConfig::new(store.to_path_buf(), vec![placement]);
    config.draw_path = CookedDrawPath::Direct;
    let assets = CookedAssets::new(config).expect("cooked");
    let material = assets.material();
    let stats = assets.stats();
    host.set_scene_contribution(Box::new(assets))
        .expect("attach card");
    await_drawn(&mut host, &stats, Drawn::Any).expect("resident card");
    if let Some(source) = hook {
        let serial = material.request(MaterialHook {
            name: "translucent.wgsl".into(),
            source: source.into(),
        });
        let outcome = wait::until("translucent hook", Duration::from_secs(8), || {
            draw_endpoint(&mut host).expect("submit hook");
            material
                .take_outcomes()
                .into_iter()
                .find(|outcome| outcome.serial() == Some(serial))
        });
        assert!(
            matches!(outcome, MaterialOutcome::Promoted { .. }),
            "{outcome}"
        );
    }
    let mut pixels = Vec::new();
    for _ in 0..3 {
        pixels = host.capture_pixels().expect("pixels");
    }
    pixels
}

fn mean_rgb(pixels: &[u8]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    let mut count = 0_u32;
    let half = SIZE / 2;
    for y in (half - 8)..(half + 8) {
        for x in (half - 8)..(half + 8) {
            let i = (y * SIZE + x) as usize * 4;
            for c in 0..3 {
                sum[c] += f64::from(pixels[i + c]) / 255.0;
            }
            count += 1;
        }
    }
    let inv = 1.0 / f64::from(count);
    [sum[0] * inv, sum[1] * inv, sum[2] * inv]
}

pub(super) fn verify() {
    let Some(Opened {
        queue,
        capabilities,
        ..
    }) = thrum_test_support::open(
        "cooked translucent closure",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let scratch = Scratch::new("cooked-translucent-closure");
    let store = cook_card(&scratch);
    let base_card = || {
        MeshPlacement::new(CARD, WHITE).material(CookedMaterial {
            base_colour: [0.85, 0.85, 0.85, 1.0],
            roughness: 0.75,
            metalness: 0.0,
        })
    };

    // 1. A placement that sets neither transmission nor hook is the first closure (dark when backlit).
    let opaque_px = render_card(&queue, &capabilities, &store, base_card(), None);
    let opaque = mean_rgb(&opaque_px);
    assert!(
        opaque[0] < 0.01 && opaque[1] < 0.01 && opaque[2] < 0.01,
        "backlit opaque cooked placement must be dark: {opaque:?}"
    );

    // 2. A placement's transmission amount and colour reach the light step (glows green).
    let placed_px = render_card(
        &queue,
        &capabilities,
        &store,
        base_card().transmission(0.55, [0.25, 0.95, 0.20]),
        None,
    );
    let placed = mean_rgb(&placed_px);
    assert!(
        placed[1] > 0.35 && placed[1] > placed[0] * 1.4 && placed[1] > placed[2] * 1.4,
        "backlit placement with green transmission must glow green: {placed:?}"
    );

    // 3. A `cooked_surface` hook's `transmission` reaches the light step even when the base
    //    placement had none (glows red-orange).
    let hooked_px = render_card(
        &queue,
        &capabilities,
        &store,
        base_card(),
        Some(HOOK_RED_TRANSMISSION),
    );
    let hooked = mean_rgb(&hooked_px);
    assert!(
        hooked[0] > 0.35 && hooked[0] > hooked[1] * 1.4 && hooked[0] > hooked[2] * 1.5,
        "backlit cooked_surface hook setting red transmission must glow red: {hooked:?}"
    );
}
