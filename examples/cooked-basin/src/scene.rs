use std::{
    f32::consts::PI,
    sync::{Arc, Mutex},
};

use mirror_scene::{Pool, PoolPlane};
use thrum_app::sky::{
    Camera, ContentStatus, Controls, CookedMaterial, Look, MeshPlacement, SkyBuildError, SkyGame,
};
use thrum_asset_gpu::{CookedDrawPath, CookedStats, MeshLod, RigidCulling};

pub(super) const EXTENT: [u32; 2] = [1280, 720];
/// The free-exploration route: a turn in place over the basin, then a walk with a pan.
pub(super) const ROUTE_SECONDS: f32 = 12.0;
pub(super) const SUN: [f32; 2] = [9.0, 165.0];
const FOV: f32 = 55.0;
const EYE: f32 = 1.7;
const POOL: PoolPlane = PoolPlane {
    level: 0.025,
    min: [-4.5, -15.0],
    max: [4.5, -2.5],
};
const STONE: CookedMaterial = CookedMaterial {
    base_colour: [0.36, 0.33, 0.29, 1.0],
    roughness: 0.82,
    metalness: 0.0,
};
const FLOOR: CookedMaterial = CookedMaterial {
    base_colour: [0.42, 0.38, 0.31, 1.0],
    roughness: 0.93,
    metalness: 0.0,
};
/// Pillars: x, z, scale and whether the pillar is a single-level surface.
const PILLARS: [(f32, f32, f32, bool); 12] = [
    // Beyond the basin: above the top edge while looking down, reflected in the water.
    (-6.0, -19.0, 2.4, false),
    (-2.0, -19.5, 2.4, true),
    (2.0, -19.0, 2.4, false),
    (6.0, -19.5, 2.4, true),
    // Behind the route: never on screen, their low-Sun shadows cross the floor ahead.
    (-7.0, 7.0, 1.7, true),
    (-3.0, 9.0, 1.7, false),
    (1.0, 7.0, 1.7, true),
    (5.0, 9.0, 1.7, false),
    // Beside the route: they cross the side edges as the camera turns and walks.
    (-8.0, -2.0, 1.9, false),
    (-7.5, -6.0, 1.9, true),
    (7.5, -1.5, 1.9, true),
    (8.0, -6.5, 1.9, false),
];
/// Rocks: x, z, scale and yaw in degrees.
const ROCKS: [(f32, f32, f32, f32); 6] = [
    (-5.6, -9.0, 1.1, 30.0),
    (5.8, -12.0, 1.3, 140.0),
    (0.5, -17.0, 1.4, 75.0),
    (-2.0, 4.5, 1.2, 200.0),
    (4.0, 5.5, 1.0, 310.0),
    (9.5, -3.5, 0.9, 20.0),
];

/// The cooked draw path and main-view culling chosen for one proof arm.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arm {
    pub(super) path: CookedDrawPath,
    pub(super) culling: RigidCulling,
}

impl Arm {
    pub(super) fn selected() -> Result<Self, SkyBuildError> {
        let path = match setting("path").as_deref().unwrap_or("auto") {
            "auto" => CookedDrawPath::Auto,
            "indirect" => CookedDrawPath::Indirect,
            "direct" => CookedDrawPath::Direct,
            value => return Err(unknown("path", value, "auto, indirect or direct")),
        };
        let culling = match setting("culling").as_deref().unwrap_or("on") {
            "on" => RigidCulling::Enabled,
            "bypassed" => RigidCulling::Bypassed,
            value => return Err(unknown("culling", value, "on or bypassed")),
        };
        Ok(Self { path, culling })
    }
}

fn unknown(key: &str, value: &str, expected: &str) -> SkyBuildError {
    SkyBuildError::Scene(format!("unknown {key}={value}; use {expected}").into())
}

pub(super) fn setting(key: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return std::env::var(format!("THRUM_BASIN_{}", key.to_ascii_uppercase())).ok();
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

/// The floor, pillars and rocks, and a single-level surface for every marked pillar.
pub(super) fn structures() -> (Vec<MeshPlacement>, Vec<MeshLod>) {
    let mut meshes = vec![MeshPlacement::new("meshes/ground", "textures/white").material(FLOOR)];
    let mut lods = Vec::new();
    for (x, z, scale, surface) in PILLARS {
        if surface {
            let half = 0.18 * scale;
            lods.push(MeshLod {
                levels: vec![(meshes.len(), 0.0)],
                min: [x - half, 0.0, z - half],
                max: [x + half, 2.45 * scale, z + half],
                pixel_error: 1.0,
            });
        }
        meshes.push(
            MeshPlacement::new("meshes/post", "textures/white")
                .scale(scale)
                .at([x, 0.0, z])
                .material(STONE),
        );
    }
    for (x, z, scale, yaw) in ROCKS {
        meshes.push(
            MeshPlacement::new("meshes/rock", "textures/white")
                .scale(scale)
                .yaw_degrees(yaw)
                .at([x, 0.0, z])
                .on_ground()
                .material(STONE),
        );
    }
    (meshes, lods)
}

/// Build the scene for the selected arm. `temporal` keeps reconstruction on; fixed stills
/// turn it off to compare exact pixels.
pub(super) fn build(temporal: bool) -> Result<(SkyGame, Arc<Mutex<CookedStats>>), SkyBuildError> {
    let arm = Arm::selected()?;
    let mut controls = Controls::new();
    let elevation = controls
        .slider("sun.elevation", "Sun elevation", 3.0..=50.0)
        .default(SUN[0])
        .step(0.1)
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(SUN[1])
        .step(0.1)
        .add()?;
    let route = controls
        .slider("camera.route", "Route time", 0.0..=ROUTE_SECONDS)
        .default(0.0)
        .step(0.001)
        .add()?;
    let game = SkyGame::new(controls, camera(0.0), move |c, sky| {
        sky.sun_elevation_degrees = c.get(elevation);
        sky.sun_azimuth_degrees = c.get(azimuth);
        sky.temporal_inputs = temporal;
        sky.camera = camera(c.get(route));
    })
    .with_look(Look::reference())
    .with_ground(None)
    .with_temporal_sampling(temporal);
    let (meshes, lods) = structures();
    let (game, stats) = game.with_cooked_scene(meshes, None, |config| {
        config.mesh_lods = lods;
        config.draw_path = arm.path;
        config.rigid_culling = arm.culling;
    })?;
    let game = game.with_contribution(Box::new(Pool::new(POOL)), || ContentStatus::Drawn(1));
    Ok((game, stats))
}

/// The camera at `seconds` along the route. It turns in place over the basin for four seconds,
/// looking down at the water, then lifts its gaze and walks along the basin while panning.
pub(super) fn camera(seconds: f32) -> Camera {
    let t = seconds.clamp(0.0, ROUTE_SECONDS);
    let (x, yaw, pitch) = if t < 4.0 {
        (-4.0, 70.0 * (PI * t / 2.0).sin(), -36.0)
    } else {
        let walked = t - 4.0;
        let lift = (walked / 1.5).min(1.0);
        let ease = lift * lift * (3.0 - 2.0 * lift);
        (
            -4.0 + walked,
            50.0 * (PI * walked / 4.0).sin(),
            -36.0 + 22.0 * ease,
        )
    };
    let (sin_yaw, cos_yaw) = f32::to_radians(yaw).sin_cos();
    let (sin_pitch, cos_pitch) = f32::to_radians(pitch).sin_cos();
    let eye = [x, EYE, 1.0];
    Camera::look_at(
        eye,
        [
            eye[0] - 10.0 * sin_yaw * cos_pitch,
            eye[1] + 10.0 * sin_pitch,
            eye[2] - 10.0 * cos_yaw * cos_pitch,
        ],
        FOV,
    )
}
