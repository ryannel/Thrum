use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use mirror_scene::{Pool, PoolPlane};
use thrum_app::sky::{
    Camera, ContentStatus, Controls, CookedMaterial, MeshPlacement, SkyBuildError, SkyGame,
};
use thrum_asset_gpu::{CookedDrawPath, CookedStats};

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

/// The cooked draw path and whether the material hook is launched, for one proof arm.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arm {
    pub(super) path: CookedDrawPath,
    pub(super) hook: bool,
}

impl Arm {
    pub(super) fn selected() -> Result<Self, SkyBuildError> {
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
        Ok(Self { path, hook })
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

/// The floor and the two cards above the far end of the pool.
fn placements() -> Vec<MeshPlacement> {
    let mut meshes = vec![MeshPlacement::new("meshes/ground", "textures/white").material(FLOOR)];
    for [x, y, z] in CARDS {
        meshes.push(
            MeshPlacement::new("meshes/card", "textures/white")
                .at([x, y, z])
                .material(CARD),
        );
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
    .with_ground(None)
    .with_temporal_sampling(false)
    .with_tick_duration(TICK)
    .map_err(|error| SkyBuildError::Scene(error.into()))?;
    let hook = arm.hook.then_some(("cooked-scroll/scroll.wgsl", HOOK));
    let (game, stats) = game.with_cooked_scene(placements(), hook, |config| {
        config.draw_path = arm.path;
    })?;
    let game = game.with_contribution(Box::new(Pool::new(POOL)), || ContentStatus::Drawn(1));
    Ok((game, stats))
}

pub(super) fn camera() -> Camera {
    Camera::look_at(EYE, TARGET, FOV)
}
