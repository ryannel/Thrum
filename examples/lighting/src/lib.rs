//! LIGHTING's example: a walled courtyard and a roofed room under the engine's sky.
//!
//! The courtyard runs north to south between a tall white wall on the west and a
//! lower wall on the east, red at the north half and grey of the same brightness
//! at the south half. With the Sun in the west the white wall shades the floor at
//! the east walls' feet while their faces stand in the Sun. At the north end a
//! roofed room opens through a doorway in a 0.2 m wall, under a porch roof that
//! the sunlit floor lights from below. A crate stands in the courtyard and a
//! block moves along it.

mod cargo;
mod fountain;
mod mover;
mod storeroom;

use std::{error::Error, time::Duration};
use thrum_app::sky::{
    AmbientOcclusionMethod, AmbientOcclusionRequest, Camera, CameraChainRequest, CameraEffects,
    ContentStatus, Controls, CookedMaterial, GlobalIlluminationRequest, MeshPlacement,
    ReflectionsRequest, SkyGame,
};
use thrum_render::synthetic::SyntheticPointLight;

const FOV: f32 = 60.0;
/// The occlusion radius, and so the bounce's reach, in metres.
pub const REACH: f32 = 2.0;
/// Linear base colour of the red wall.
pub const RED: [f32; 3] = [0.62, 0.09, 0.07];
/// A grey with the red wall's luminance.
pub const GREY: f32 = 0.2126 * RED[0] + 0.7152 * RED[1] + 0.0722 * RED[2];

/// Which indirect light the scene asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Indirect {
    /// Screen-space ambient occlusion alone.
    Off,
    /// Screen-space occlusion and the screen-space bounce.
    Screen,
    /// Screen-space occlusion, screen-space bounce and the cascaded probe volume.
    Probes,
}

/// Options for building the lighting example scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SceneOptions {
    /// Indirect lighting mode.
    pub indirect: Indirect,
    /// Whether the leaf cards, cloth panel and stand select the thin translucent closure.
    pub transmission: bool,
    /// Whether to include the 20,000-leaf-card canopy stand for WP3.5 cost measurement.
    pub stand: bool,
    /// Glossy screen-space reflections request.
    pub reflections: ReflectionsRequest,
}

impl SceneOptions {
    /// Standard courtyard, room, leaves, cloth and wet strip with transmission enabled.
    #[must_use]
    pub const fn new(indirect: Indirect) -> Self {
        Self {
            indirect,
            transmission: true,
            stand: false,
            reflections: ReflectionsRequest::Off,
        }
    }
}

/// Build the scene with `indirect`, thin translucent materials enabled, and bloom disabled.
///
/// # Errors
/// Returns invalid control declarations, scene data or cooked placements.
pub fn build_with(indirect: Indirect) -> Result<SkyGame, Box<dyn Error>> {
    build_with_options(SceneOptions::new(indirect))
}

/// Build the scene with `indirect` and optional bloom camera chain stage.
///
/// # Errors
/// Returns invalid control declarations, scene data or cooked placements.
pub fn build_with_bloom(indirect: Indirect, bloom: bool) -> Result<SkyGame, Box<dyn Error>> {
    build_with_options_and_bloom(SceneOptions::new(indirect), bloom)
}

/// Build the scene with explicit indirect, transmission and stand options, and bloom disabled.
///
/// # Errors
/// Returns invalid control declarations, scene data or cooked placements.
pub fn build_with_options(options: SceneOptions) -> Result<SkyGame, Box<dyn Error>> {
    build_with_options_and_bloom(options, false)
}

/// Build the scene with explicit indirect, transmission, stand and bloom options.
///
/// # Errors
/// Returns invalid control declarations, scene data or cooked placements.
pub fn build_with_options_and_bloom(
    options: SceneOptions,
    bloom: bool,
) -> Result<SkyGame, Box<dyn Error>> {
    build_journey(options, bloom, None)
}

/// Use the same lighting options and controls for a furnished visit or the original courtyard.
///
/// # Errors
/// Returns invalid journey, control, scene or cooked placement data.
pub fn build_journey(
    options: SceneOptions,
    bloom: bool,
    journey: Option<&str>,
) -> Result<SkyGame, Box<dyn Error>> {
    if matches!(journey, Some("fountain" | "fountain-calm")) {
        return fountain::build(journey == Some("fountain"));
    }
    let mut meshes = match journey {
        Some("cargo") => cargo::deck(),
        Some("store") | None => placements(options.transmission, options.stand),
        Some(name) => return Err(format!("unknown lighting journey {name}").into()),
    };
    let indirect = options.indirect;
    let mut controls = Controls::new();
    let x = controls
        .slider("camera.x", "Eye east", -20.0..=20.0)
        .default(0.0)
        .add()?;
    let y = controls
        .slider("camera.y", "Eye height", 0.3..=30.0)
        .default(1.7)
        .add()?;
    let z = controls
        .slider("camera.z", "Eye south", -20.0..=40.0)
        .default(15.0)
        .add()?;
    let yaw = controls
        .slider("camera.yaw", "Turn right", -180.0..=180.0)
        .default(0.0)
        .add()?;
    let pitch = controls
        .slider("camera.pitch", "Look down", -60.0..=89.0)
        .default(6.0)
        .add()?;
    let elevation = controls
        .slider("sun.elevation", "Sun elevation", -18.0..=89.0)
        .default(22.0)
        .add()?;
    let azimuth = controls
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(245.0)
        .add()?;
    let distance = controls
        .slider("block.distance", "Block travel", 0.0..=4.5)
        .default(4.5)
        .add()?;
    let bloom_intensity = controls
        .slider("bloom.intensity", "Bloom intensity", 0.0..=1.0)
        .default(if bloom { 0.05 } else { 0.0 })
        .add()?;
    let lamp = if journey == Some("store") {
        storeroom::furnish(&mut meshes, options.transmission)
    } else {
        SyntheticPointLight {
            position: [-2.8, 2.57, -3.2],
            radius: 14.0,
            candela: [2200.0, 1150.0, 380.0],
        }
    };
    let mut mover = mover::Mover::new(lamp.position);
    let travel = std::sync::Arc::clone(&mover.distance);
    let game = SkyGame::new(
        controls,
        camera([0.0, 1.7, 15.0], 0.0, 6.0),
        move |c, sky| {
            travel.store(
                c.get(distance).to_bits(),
                std::sync::atomic::Ordering::Relaxed,
            );
            sky.camera = camera([c.get(x), c.get(y), c.get(z)], c.get(yaw), c.get(pitch));
            sky.sun_elevation_degrees = c.get(elevation);
            sky.sun_azimuth_degrees = c.get(azimuth);
            // The eye moves continuously: keep occlusion and bounce history across its
            // edits rather than treating each one as a camera cut.
            sky.temporal_inputs = true;
        },
    )
    .with_ground(None)
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?
    .with_ambient_occlusion(AmbientOcclusionRequest::Radius {
        metres: REACH,
        preferred: AmbientOcclusionMethod::ScreenSpace,
    })?
    .with_global_illumination(match indirect {
        Indirect::Off => GlobalIlluminationRequest::Off,
        Indirect::Screen => GlobalIlluminationRequest::Screen { reach: REACH },
        Indirect::Probes => GlobalIlluminationRequest::Probes { reach: REACH },
    })?
    .with_camera_chain(if bloom {
        CameraChainRequest::NONE.with_bloom()
    } else {
        CameraChainRequest::NONE
    })?
    .with_camera_effects(CameraEffects {
        bloom_intensity: if bloom { 0.05 } else { 0.0 },
    })?
    .with_camera_effects_driver(move |c| CameraEffects {
        bloom_intensity: if bloom { c.get(bloom_intensity) } else { 0.0 },
    })
    .with_reflections(options.reflections);
    let game = if journey == Some("cargo") {
        let (game, motion) = cargo::Motion::attach(game);
        mover.load = Some(motion);
        game
    } else {
        game.with_local_lights(vec![lamp])
            .with_wetness(wet_strip_provider())
    };
    Ok(game
        .with_meshes(meshes)?
        .with_contribution(Box::new(mover), || ContentStatus::Drawn(1)))
}

const WET_STRIP_WGSL: &str = "fn wet_material(point: vec3<f32>, normal: vec3<f32>, base: vec3<f32>, roughness: f32, metalness: f32) -> vec4<f32> {
    if point.y > 0.008 || normal.y < 0.9 || metalness > 0.5 {
        return vec4<f32>(base, roughness);
    }
    let bounds = textureLoad(wetness_field, vec2<i32>(0, 0), 0);
    let params = textureLoad(wetness_field, vec2<i32>(1, 0), 0);
    let fade = max(params.z, 0.01);
    let wx = smoothstep(bounds.x, bounds.x + fade, point.x)
           * (1.0 - smoothstep(bounds.y - fade, bounds.y, point.x));
    let wz = smoothstep(bounds.z, bounds.z + fade, point.z)
           * (1.0 - smoothstep(bounds.w - fade, bounds.w, point.z));
    let wet = wx * wz;
    if wet <= 0.0 {
        return vec4<f32>(base, roughness);
    }
    let dark = base * mix(1.0, params.y, wet);
    let smooth_r = mix(roughness, min(roughness, params.x), wet);
    return vec4<f32>(dark, smooth_r);
}";

/// Read-only wetness provider that wets the courtyard's central strip (`x in [-2, 2], z in [-8.5, 8.5]`).
fn wet_strip_provider() -> thrum_render::wetness::WetnessProvider {
    thrum_render::wetness::WetnessProvider::new(
        WET_STRIP_WGSL,
        2,
        vec![[-2.0, 2.0, -8.5, 8.5], [0.18, 0.55, 0.30, 0.0]],
        Vec::new(),
    )
    .expect("valid wet strip provider")
}

/// A camera at `eye`, turned `yaw` degrees right of north and looking `pitch` degrees down.
#[must_use]
pub fn camera(eye: [f32; 3], yaw: f32, pitch: f32) -> Camera {
    let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
    Camera::look_at(
        eye,
        [
            eye[0] + 100.0 * yaw.sin() * pitch.cos(),
            eye[1] - 100.0 * pitch.sin(),
            eye[2] - 100.0 * yaw.cos() * pitch.cos(),
        ],
        FOV,
    )
}

fn paint(colour: [f32; 3], roughness: f32) -> CookedMaterial {
    CookedMaterial {
        base_colour: [colour[0], colour[1], colour[2], 1.0],
        roughness,
        metalness: 0.0,
    }
}

fn placements(transmission: bool, stand: bool) -> Vec<MeshPlacement> {
    let plaster = paint([0.8, 0.79, 0.76], 0.9);
    let red = paint(RED, 0.85);
    let grey = paint([GREY; 3], 0.85);
    let stone = paint([0.58, 0.57, 0.55], 0.92);
    let wood = paint([0.36, 0.25, 0.15], 0.8);
    let bark = paint([0.24, 0.17, 0.11], 0.88);
    let leaf = paint([0.22, 0.54, 0.14], 0.52);
    let cloth = paint([0.76, 0.30, 0.14], 0.85);
    let iron = CookedMaterial {
        base_colour: [0.10, 0.10, 0.11, 1.0],
        roughness: 0.45,
        metalness: 0.9,
    };
    let post_red = paint([0.72, 0.11, 0.09], 0.72);
    let post_ochre = paint([0.78, 0.56, 0.14], 0.72);
    let post_teal = paint([0.12, 0.52, 0.62], 0.72);
    let polished_floor = paint([0.20, 0.18, 0.16], 0.06);
    let chrome = CookedMaterial {
        base_colour: [0.95, 0.94, 0.92, 1.0],
        roughness: 0.06,
        metalness: 1.0,
    };
    let place = |mesh: &str, at: [f32; 3], material: CookedMaterial| {
        MeshPlacement::new(format!("meshes/{mesh}"), "textures/white")
            .at(at)
            .material(material)
    };
    let place_leaf = |at: [f32; 3], yaw: f32, scale: f32| {
        let p = MeshPlacement::new("meshes/leaf-card", "textures/white")
            .scale(scale)
            .yaw_degrees(yaw)
            .at(at)
            .material(leaf);
        if transmission {
            p.transmission(0.40, [0.68, 0.96, 0.24])
        } else {
            p
        }
    };
    let cloth_placement = {
        let p = place("cloth-panel", [1.55, 0.0, 14.0], cloth);
        if transmission {
            p.transmission(0.42, [0.95, 0.52, 0.22])
        } else {
            p
        }
    };
    let mut list = vec![
        place("ground", [0.0, 0.0, 0.0], stone),
        // The courtyard: inner faces at x = -4 and x = 4, from z = -9 to z = 9.
        place("west-wall", [-4.2, 0.0, -3.0], plaster),
        place("east-wall", [4.2, 0.0, -4.5], red),
        place("east-wall", [4.2, 0.0, 4.5], grey),
        // The room, x -4..4 and z -15..-9, its front a 0.2 m wall with a doorway.
        place("room-side", [4.2, 0.0, -12.0], plaster),
        place("room-back", [0.0, 0.0, -15.2], plaster),
        place("door-side", [-2.3, 0.0, -9.1], plaster),
        place("door-side", [2.3, 0.0, -9.1], plaster),
        place("lintel", [0.0, 2.2, -9.1], plaster),
        // The roof runs on over a porch to z = -6.8.
        place("roof", [0.0, 3.0, -11.1], plaster),
        // WP4: polished floor inside the room, posts standing on the wet strip, and chrome sphere.
        place("polished-floor", [0.0, 0.0, -12.0], polished_floor),
        place("post", [-1.0, 0.0, 1.8], post_red),
        place("post", [0.0, 0.0, -1.2], post_ochre),
        place("post", [1.0, 0.0, -4.2], post_teal),
        place("plinth", [-2.3, 0.0, 2.2], stone),
        place("metal-sphere", [-2.3, 0.45, 2.2], chrome),
        place("crate", [-2.0, 0.0, 5.5], wood),
        // WP3: row of thin leaf cards and a draped cloth panel in open sunlight at z = 14.
        place("stem", [-1.25, 0.0, 14.0], bark),
        place("stem", [-0.20, 0.0, 14.0], bark),
        place("stem", [0.35, 0.0, 13.85], bark),
        // Open sunlit hero leaf, companion leaf, partially shadowed leaf and its caster.
        place_leaf([-1.25, 0.92, 14.0], -8.0, 1.05),
        place_leaf([-0.78, 0.72, 14.12], 12.0, 0.90),
        place_leaf([-0.20, 0.95, 14.0], 4.0, 1.05),
        // Sits 0.55 m behind the shadowed leaf toward the north Sun so its shadow cuts across it.
        place_leaf([-0.02, 1.06, 13.45], -10.0, 1.05),
        place_leaf([0.35, 0.85, 13.85], 16.0, 0.95),
        // Draped terracotta cloth panel on a wooden frame.
        place("cloth-post", [0.92, 0.0, 14.0], wood),
        place("cloth-post", [2.18, 0.0, 14.0], wood),
        place("cloth-bar", [1.55, 2.08, 14.0], wood),
        cloth_placement,
        place("lamp-post", [-2.8, 0.0, -3.2], iron),
        place("metal-sphere", [-0.2, 0.0, 2.5], chrome),
    ];
    if stand {
        // WP3.5: 100 clusters x 200 leaf cards = 20,000 leaf cards filling the view.
        for row in 0..2 {
            for iy in 0..5 {
                for ix in 0..10 {
                    let x = -5.85 + (ix as f32) * 1.3 + (row as f32) * 0.45;
                    let y = 0.25 + (iy as f32) * 1.15;
                    let z = 9.5 + (row as f32) * 1.35 + ((ix + iy) % 3) as f32 * 0.22;
                    let yaw = ((ix * 37 + iy * 61 + row * 97) % 360) as f32;
                    let mut p = MeshPlacement::new("meshes/leaf-cluster", "textures/white")
                        .yaw_degrees(yaw)
                        .at([x, y, z])
                        .material(leaf);
                    if transmission {
                        p = p.transmission(0.40, [0.68, 0.96, 0.24]);
                    }
                    list.push(p);
                }
            }
        }
    }
    list
}
