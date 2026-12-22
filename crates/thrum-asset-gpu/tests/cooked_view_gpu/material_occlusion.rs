//! Material occlusion on a cooked surface attenuates ambient light alone (C08): an ordinary
//! greyscale occlusion map (R = G = B = ao < 1), a placement factor and a hook's occlusion leave
//! direct sunlight, roughness and metalness unchanged in dry and wet forward shading, while
//! darkening the base colour instead dims the Sun as well.

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, Drawn, MaterialHook,
    MaterialOutcome, MaterialReload, MeshPlacement, await_drawn, draw_endpoint,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::{
    capabilities::DeviceCapabilities,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
    wetness::WetnessProvider,
};
use thrum_test_support::{Opened, Scratch, target::SIZE, wait};

use super::support::{World, camera};

const EXPOSURE: f32 = 0.0001;
const ROCK: &str = "meshes/rock";
const BASE: &str = "textures/base";
/// An ordinary greyscale ambient occlusion map: a checker of 64 and 235 in every channel.
const AO: &str = "textures/rock_ao";
const MATERIAL: CookedMaterial = CookedMaterial {
    base_colour: [0.8, 0.8, 0.8, 1.0],
    roughness: 0.5,
    metalness: 0.6,
};
const OCCLUDING_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.occlusion = 0.25;
    return out;
}";
/// A wet field that darkens and smooths whatever roughness it is given.
const WET: &str = "fn wet_material(point: vec3<f32>, normal: vec3<f32>, base: vec3<f32>,
    roughness: f32, metalness: f32) -> vec4<f32> {
    let wet = textureLoad(wetness_field, vec2<i32>(0, 0), 0).x;
    return vec4(base * mix(1.0, 0.7, wet), mix(roughness, roughness * 0.3, wet));
}";

fn lighting(sun_lux: f64, ambient_lux: f64) -> FrameLighting {
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: [0.3, 0.8, 0.5],
        sun_lux,
        sun_colour: [1.0; 3],
        ambient_lux: [ambient_lux; 3],
        background_radiance: [0.0; 3],
    })
}

/// Sun alone, sky ambient alone, and both.
const LIGHTS: [(&str, f64, f64); 3] = [
    ("sun", 50_000.0, 0.0),
    ("ambient", 0.0, 12_000.0),
    ("both", 50_000.0, 12_000.0),
];

/// The view and light the next frame draws.
type Look = Arc<Mutex<(SyntheticView, FrameLighting)>>;

struct Lit(Look);

impl SceneSource<SourceTick> for Lit {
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
        let (view, lighting) = *self.0.lock().expect("look");
        Ok(SceneFrame { view, lighting })
    }
}

/// A cooked grid rock, its base colour and a greyscale linear occlusion map.
fn cook(scratch: &Scratch) -> std::path::PathBuf {
    let source = scratch.join("source");
    fs::create_dir_all(source.join("meshes")).expect("mesh directory");
    fs::create_dir_all(source.join("textures")).expect("texture directory");
    demo::write_grid_gltf(&source.join("meshes"), "rock", 4, 0.25).expect("mesh");
    demo::write_checker_png(&source.join("textures/base.png"), 8, [235, 235, 235])
        .expect("base colour");
    demo::write_checker_png(&source.join("textures/rock_ao.linear.png"), 8, [64, 64, 64])
        .expect("greyscale occlusion");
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

/// Far enough apart that a camera looking at one rock sees none of the others.
const SPACING: f32 = 16.0;

fn spot(index: usize) -> f32 {
    SPACING * index as f32
}

fn look_at(index: usize) -> SyntheticView {
    let x = spot(index);
    camera([x, 1.6, 2.2], [x, 0.0, 0.0])
}

/// One resident scene whose rocks stand side by side, each looked at from the same relative eye.
/// Every rock draws through the one cooked mesh pipeline, so one host shows them all.
struct Rocks {
    host: FrameHost<World, Lit>,
    look: Look,
    material: MaterialReload,
}

impl Rocks {
    fn new(
        queue: &wgpu::Queue,
        caps: &DeviceCapabilities,
        store: &Path,
        rocks: Vec<MeshPlacement>,
        wet: bool,
    ) -> Self {
        let view = look_at(0);
        let look = Arc::new(Mutex::new((view, lighting(LIGHTS[0].1, LIGHTS[0].2))));
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.view = view;
        scene.instances[0].deactivate();
        if wet {
            scene.wetness = Some(
                WetnessProvider::new(WET, 1, vec![[1.0, 0.0, 0.0, 0.0]], Vec::new()).expect("wet"),
            );
        }
        let mut host = pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: [SIZE; 2],
                surface: None,
            },
            World,
            Lit(Arc::clone(&look)),
            scene,
            EXPOSURE,
        ))
        .expect("host");
        let rocks = rocks
            .into_iter()
            .enumerate()
            .map(|(index, rock)| rock.at([spot(index), 0.0, 0.0]).on_ground())
            .collect();
        let mut config = CookedConfig::new(store.to_path_buf(), rocks);
        config.draw_path = CookedDrawPath::Direct;
        let assets = CookedAssets::new(config).expect("cooked");
        let material = assets.material();
        let stats = assets.stats();
        host.set_scene_contribution(Box::new(assets))
            .expect("attach rocks");
        await_drawn(&mut host, &stats, Drawn::Any).expect("resident rocks");
        Self {
            host,
            look,
            material,
        }
    }

    fn promote(&mut self, source: &str) {
        let serial = self.material.request(MaterialHook {
            name: "occluding.wgsl".into(),
            source: source.into(),
        });
        let outcome = wait::until("occluding hook", Duration::from_secs(8), || {
            draw_endpoint(&mut self.host).expect("submit hook");
            self.material
                .take_outcomes()
                .into_iter()
                .find(|outcome| outcome.serial() == Some(serial))
        });
        assert!(
            matches!(outcome, MaterialOutcome::Promoted { .. }),
            "{outcome}"
        );
    }

    /// Each light's pixels for the rock at `index`.
    fn shade(&mut self, index: usize) -> Vec<Vec<u8>> {
        LIGHTS
            .iter()
            .map(|&(_, sun, ambient)| {
                *self.look.lock().expect("look") = (look_at(index), lighting(sun, ambient));
                let mut pixels = Vec::new();
                for _ in 0..3 {
                    pixels = self.host.capture_pixels().expect("pixels");
                }
                pixels
            })
            .collect()
    }
}

/// Largest channel difference and the mean luminance-ish sum over the rock's pixels.
fn compare(a: &[u8], b: &[u8]) -> (u8, f64) {
    let mut largest = 0;
    let mut delta = 0.0;
    for (a, b) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        for channel in 0..3 {
            largest = largest.max(a[channel].abs_diff(b[channel]));
            delta += f64::from(a[channel]) - f64::from(b[channel]);
        }
    }
    (largest, delta / (a.len() / 4 * 3) as f64)
}

fn mean(pixels: &[u8]) -> f64 {
    let rgb = pixels.as_chunks::<4>().0;
    rgb.iter()
        .map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]))
        .sum::<f64>()
        / (rgb.len() * 3) as f64
}

pub(super) fn an_ordinary_greyscale_occlusion_map_dims_ambient_light_alone() {
    let Some(Opened {
        queue,
        capabilities,
        ..
    }) = thrum_test_support::open(
        "cooked material occlusion",
        cfg!(target_os = "macos").then_some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let caps = capabilities.without_indirect_execution();
    let scratch = Scratch::new("material-occlusion");
    let store = cook(&scratch);
    let rock = || MeshPlacement::new(ROCK, BASE).material(MATERIAL);
    // The control: darkening the base colour dims sunlight as well, the painted ring.
    let mut dark = MATERIAL;
    dark.base_colour = [0.2, 0.2, 0.2, 1.0];
    for wet in [false, true] {
        let rocks = vec![
            rock(),
            rock().occlusion_texture(AO),
            rock().occlusion(0.25),
            MeshPlacement::new(ROCK, BASE).material(dark),
        ];
        let mut rocks = Rocks::new(&queue, &caps, &store, rocks, wet);
        let [plain, mapped, factor, albedo] = [0, 1, 2, 3].map(|index| rocks.shade(index));
        rocks.promote(OCCLUDING_HOOK);
        let hooked = rocks.shade(0);
        let state = if wet { "wet" } else { "dry" };
        assert!(mean(&plain[0]) > 20.0, "{state}: the Sun lights the rock");
        assert!(mean(&plain[1]) > 20.0, "{state}: the sky lights the rock");
        for (name, occluded) in [
            ("greyscale map", &mapped),
            ("factor", &factor),
            ("hook", &hooked),
        ] {
            // Direct sunlight, roughness and metalness are untouched: a map whose green and
            // blue scaled roughness and metalness would change the sunlit specular.
            let (largest, _) = compare(&plain[0], &occluded[0]);
            assert!(
                largest <= 2,
                "{state} {name}: sunlit pixels changed by up to {largest}"
            );
            // Ambient light is attenuated.
            let (_, dimmed) = compare(&plain[1], &occluded[1]);
            assert!(
                dimmed > 4.0,
                "{state} {name}: ambient light dimmed by only {dimmed:.2}"
            );
        }
        if wet {
            continue;
        }
        let (_, sun_loss) = compare(&plain[0], &albedo[0]);
        assert!(
            sun_loss > 10.0,
            "albedo darkening dims sunlight: {sun_loss:.2}"
        );
        assert!(
            mean(&mapped[2]) > mean(&albedo[2]) + 10.0,
            "material occlusion keeps sunlit contacts bright: {:.2} vs {:.2}",
            mean(&mapped[2]),
            mean(&albedo[2])
        );
    }
}
