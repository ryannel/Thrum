use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use mirror_scene::{Pool, PoolPlane};
use thrum_app::sky::{
    Camera, ContentStatus, Controls, CookedMaterial, Look, MeshPlacement, SkyBuildError, SkyGame,
};
use thrum_asset_gpu::{
    CookedDrawPath, CookedStats, DetailThresholds, FoliageBatch, FoliageDetailBand, FoliageInstance,
};

pub(super) const EXTENT: [u32; 2] = [1280, 720];
/// One world tick: ticks 100 and 200 are one and two seconds.
pub(super) const TICK: Duration = Duration::from_millis(10);
pub(super) const SUN: [f32; 2] = [35.0, 165.0];
/// The hook the proof launches with; `source/chrome.mjs` and the verifier read the same file.
pub(super) const HOOK: &str = include_str!("../scroll.wgsl");
/// The fixed camera: eye, target and vertical field of view in degrees.
pub(super) const EYE: [f32; 3] = [0.0, 1.2, 2.0];
pub(super) const TARGET: [f32; 3] = [0.0, 0.0925, -9.0];
pub(super) const FOV: f32 = 40.0;
const POOL: PoolPlane = PoolPlane {
    level: 0.025,
    min: [-4.0, -8.0],
    max: [4.0, 0.5],
};
const POOL_FOLIAGE: PoolPlane = PoolPlane {
    level: 0.025,
    min: [-6.5, -8.0],
    max: [6.5, 0.5],
};
const FLOOR: CookedMaterial = CookedMaterial {
    base_colour: [0.42, 0.38, 0.31, 1.0],
    roughness: 0.93,
    metalness: 0.0,
};
const CARD: CookedMaterial = CookedMaterial {
    base_colour: [0.04, 0.045, 0.05, 1.0],
    roughness: 0.7,
    metalness: 0.0,
};
/// The scrolling card (left) and the stationary control (right): centre x, base y and z.
pub(super) const CARDS: [[f32; 3]; 2] = [[-1.1, 0.2, -9.0], [1.1, 0.2, -9.0]];
/// Solid and cutout foliage batches at full and reduced detail (x < 0, scrolling) alongside the
/// stationary rigid control at x = +1.1.
const FOLIAGE_CARDS: [(u64, [f32; 3], bool, bool); 4] = [
    (1, [-4.9, 0.2, -9.0], false, true),
    (2, [-3.5, 0.2, -9.0], false, false),
    (3, [-2.1, 0.2, -9.0], true, true),
    (4, [-0.7, 0.2, -9.0], true, false),
];

/// Which proof scene to build: WP5 rigid cards or WP6 solid/cutout foliage batches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Suite {
    Rigid,
    Foliage,
}

/// The cooked draw path, proof suite and whether the material hook is launched, for one arm.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arm {
    pub(super) suite: Suite,
    pub(super) path: CookedDrawPath,
    pub(super) hook: bool,
}

impl Arm {
    pub(super) fn selected() -> Result<Self, SkyBuildError> {
        let suite = match setting("suite").as_deref().unwrap_or("rigid") {
            "rigid" => Suite::Rigid,
            "foliage" => Suite::Foliage,
            value => return Err(unknown("suite", value, "rigid or foliage")),
        };
        let path = match setting("path").as_deref().unwrap_or("auto") {
            "auto" => CookedDrawPath::Auto,
            "indirect" => CookedDrawPath::Indirect,
            "direct" => CookedDrawPath::Direct,
            value => return Err(unknown("path", value, "auto, indirect or direct")),
        };
        let hook = match setting("hook").as_deref().unwrap_or("on") {
            "on" => true,
            "off" => false,
            value => return Err(unknown("hook", value, "on or off")),
        };
        Ok(Self { suite, path, hook })
    }
}

fn unknown(key: &str, value: &str, expected: &str) -> SkyBuildError {
    SkyBuildError::Scene(format!("unknown {key}={value}; use {expected}").into())
}

pub(super) fn setting(key: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return std::env::var(format!("THRUM_SCROLL_{}", key.to_ascii_uppercase())).ok();
    #[cfg(target_arch = "wasm32")]
    web_sys::window()?
        .location()
        .search()
        .ok()?
        .trim_start_matches('?')
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(name, value)| (name == key).then(|| value.to_owned()))
}

/// The floor and the cards above the far end of the pool.
fn placements(suite: Suite) -> Vec<MeshPlacement> {
    let mut meshes = vec![MeshPlacement::new("meshes/ground", "textures/white").material(FLOOR)];
    match suite {
        Suite::Rigid => {
            for [x, y, z] in CARDS {
                meshes.push(
                    MeshPlacement::new("meshes/card", "textures/white")
                        .at([x, y, z])
                        .material(CARD),
                );
            }
        }
        Suite::Foliage => {
            let thresholds = DetailThresholds::default();
            for (id, root, cutout, full) in FOLIAGE_CARDS {
                let texture = if cutout {
                    "textures/cutout"
                } else {
                    "textures/white"
                };
                // Full (2.4 m -> ~216 px >= 135 px) and reduced (1.0 m -> ~90 px in [44, 135))
                // stay cleanly inside their bands in both main and reflected views.
                let band = if full {
                    FoliageDetailBand::full(thresholds, 2.4, 1.2)
                } else {
                    FoliageDetailBand::reduced(thresholds, 1.0, 1.2)
                };
                meshes.push(
                    MeshPlacement::new("meshes/plant_card", texture)
                        .material(CARD)
                        .foliage(FoliageBatch {
                            wind_mask: "textures/still".into(),
                            wind: [0.0, 0.0],
                            cutout,
                            instances: vec![FoliageInstance {
                                id,
                                root,
                                scale: 1.0,
                                yaw_degrees: 0.0,
                            }],
                        })
                        .foliage_detail(band),
                );
            }
            meshes.push(
                MeshPlacement::new("meshes/card", "textures/white")
                    .at(CARDS[1])
                    .material(CARD),
            );
        }
    }
    meshes
}

/// The scene of the selected arm: a 10 ms world clock, fixed camera, Sun and exposure, no
/// temporal sampling, and the hook through the ordinary cooked launch.
pub(super) fn build() -> Result<(SkyGame, Arc<Mutex<CookedStats>>), SkyBuildError> {
    build_arm(Arm::selected()?)
}

/// The scene of `arm`.
pub(super) fn build_arm(arm: Arm) -> Result<(SkyGame, Arc<Mutex<CookedStats>>), SkyBuildError> {
    let mut controls = Controls::new();
    let elevation = controls
        .slider("sun.elevation", "Sun elevation", 3.0..=80.0)
        .default(SUN[0])
        .step(0.1)
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(SUN[1])
        .step(0.1)
        .add()?;
    let game = SkyGame::new(controls, camera(), move |c, sky| {
        sky.sun_elevation_degrees = c.get(elevation);
        sky.sun_azimuth_degrees = c.get(azimuth);
        sky.temporal_inputs = false;
        sky.camera = camera();
    })
    .with_look(Look::reference())
    .with_ground(None)
    .with_temporal_sampling(false)
    .with_tick_duration(TICK)
    .map_err(|error| SkyBuildError::Scene(error.into()))?;
    let hook = arm.hook.then_some(("cooked-scroll/scroll.wgsl", HOOK));
    let (game, stats) = game.with_cooked_scene(placements(arm.suite), hook, |config| {
        config.draw_path = arm.path;
    })?;
    let pool = match arm.suite {
        Suite::Rigid => POOL,
        Suite::Foliage => POOL_FOLIAGE,
    };
    let game = game.with_contribution(Box::new(Pool::new(pool)), || ContentStatus::Drawn(1));
    Ok((game, stats))
}

pub(super) fn camera() -> Camera {
    Camera::look_at(EYE, TARGET, FOV)
}
