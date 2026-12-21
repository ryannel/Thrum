//! VEGETATION WP12 proving ground: rigid, solid foliage and cutout foliage cards beside the
//! quiet proving-ground basin water mirror and a windy generated conifer/fern/grass stand.
//!
//! Modes:
//! - `batch-material-default`: unhooked default materials
//! - `batch-material-dark`: promoted dark base (`vec4(0.18, 0.28, 0.14, 1.0)`) + `roughness = 0.937`
//! - `batch-material-rough`: promoted roughness-only specular control (`roughness = 0.08`)
//! - `batch-material-height`: promoted world-height split (`at.world.y < 2.42`)
//! - `batch-material-tint`: promoted natural warm-moss tint for the realtime windy stand turn

use thrum_asset::Profile;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, CookedSource, FoliageBatch,
    FoliageDetailBand, FoliageInstance, FoliageWind, MaterialHook, MeshPlacement,
};

use super::ridge::{BASIN_LEVEL_M, PreparedRidge, build_basin_water, earth_height};
use crate::SceneCamera;

const CARD_SCALE: f32 = 1.4;
const CARD_Z: f32 = -12.5;
const CARDS_X: [f32; 4] = [33.2, 35.0, 36.8, 39.0];

const DARK_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.base_colour = vec4(0.10, 0.18, 0.08, 1.0);
    out.roughness = 0.937;
    return out;
}";

const ROUGH_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.roughness = 0.08;
    return out;
}";

/// Exact midpoint of the cards: root y = 1.44, local y in [0.2, 1.2], scale = 1.4 -> [1.72, 3.12].
const HEIGHT_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    if at.world.y < 2.42 {
        out.base_colour = vec4(0.08, 0.08, 0.10, 1.0);
    }
    return out;
}";

const TINT_HOOK: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.base_colour = vec4(
        surface.base_colour.r * 0.72,
        surface.base_colour.g * 0.92,
        surface.base_colour.b * 0.56,
        surface.base_colour.a,
    );
    return out;
}";

pub(crate) fn is_mode(mode: &str) -> bool {
    matches!(
        mode,
        "batch-material-default"
            | "batch-material-dark"
            | "batch-material-rough"
            | "batch-material-height"
            | "batch-material-tint"
    )
}

pub(crate) fn hook_for_mode(mode: &str) -> Option<MaterialHook> {
    let (name, source) = match mode {
        "batch-material-dark" => ("wp12/dark.wgsl", DARK_HOOK),
        "batch-material-rough" => ("wp12/rough.wgsl", ROUGH_HOOK),
        "batch-material-height" => ("wp12/height.wgsl", HEIGHT_HOOK),
        "batch-material-tint" => ("wp12/tint.wgsl", TINT_HOOK),
        _ => return None,
    };
    Some(MaterialHook {
        name: name.into(),
        source: source.into(),
    })
}

pub(crate) fn camera_pose() -> ([f32; 3], [f32; 3]) {
    ([36.0, 2.75, -18.8], [36.0, 1.65, CARD_Z])
}

/// Build the prepared WP12 scene (cards + basin mirror + windy conifer stand + optional hook).
pub(crate) fn prepare(
    source: CookedSource,
    mode: &str,
    wind_name: &str,
) -> Result<PreparedRidge, String> {
    let base_mode = mode.strip_suffix("-coverage").unwrap_or(mode);
    let coverage = mode.ends_with("-coverage");
    let initial_wind = match wind_name {
        "still" => [0.0, 0.0],
        "crosswind" | "east" => [9.5, 2.5],
        "west" | "reversed" => [-9.5, -2.5],
        _ => return Err("vegetation wind must be still, crosswind, east, west or reversed".into()),
    };
    let live_wind = FoliageWind::new(initial_wind);
    let water = Some(build_basin_water()?);
    let draws = placements(initial_wind);
    let mut config = CookedConfig::new(source, draws);
    config.draw_path = CookedDrawPath::Direct;
    config.foliage_wind = Some(live_wind.clone());
    if coverage {
        config.observe_foliage_coverage();
    }
    config.texture_preference = Some(vec![Profile::Portable]);
    let (eye, target) = camera_pose();
    let camera = SceneCamera::perspective(eye, target, 54.0_f32.to_radians(), 0.15, 6000.0)?;
    let assets = CookedAssets::new(config).map_err(|e| e.to_string())?;
    let material = hook_for_mode(base_mode).map(|hook| {
        let reload = assets.material();
        reload.request(hook);
        reload
    });
    Ok(PreparedRidge {
        camera,
        assets,
        wind: live_wind,
        water,
        material,
    })
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn yaw_toward(dx: f32, dz: f32) -> f32 {
    dx.atan2(-dz)
}

/// Realtime turn from the north pond bank across the sunlit front faces, moving 4-pane shadow
/// and reflection, then past edge-on around the east flank to view the smooth-shaded rear faces.
#[expect(
    clippy::cast_possible_truncation,
    reason = "elapsed phase only within a few seconds"
)]
pub(crate) fn route(seconds: f64) -> ([f32; 3], f32, f32) {
    let s = seconds as f32;
    let p = smooth((s - 0.6) / 7.8);
    // Sweep 145 degrees around the cards' centre from north-west (-155 deg) through north (-180 deg)
    // and east (-90 deg) to south-east (-10 deg), keeping both faces and the moving shadow in view.
    let centre = [36.8, 1.85, CARD_Z];
    let angle = (-155.0_f32 + 145.0 * p).to_radians();
    let radius = 6.6;
    let eye = [
        centre[0] + radius * angle.sin(),
        2.75 - 0.15 * p,
        centre[2] + radius * angle.cos(),
    ];
    let dx = centre[0] - eye[0];
    let dy = centre[1] - eye[1];
    let dz = centre[2] - eye[2];
    let horiz = dx.hypot(dz);
    (eye, dy.atan2(horiz), yaw_toward(dx, dz))
}

/// Build the WP12 proving-ground placements: earth, four north-facing (`-Z`, sunlit) comparison
/// cards + shadow pad at the pond edge, and a generated conifer/fern/grass stand on the south bank.
pub(crate) fn placements(wind: [f32; 2]) -> Vec<MeshPlacement> {
    let neutral = CookedMaterial {
        base_colour: [0.50, 0.50, 0.50, 1.0],
        roughness: 0.8,
        metalness: 0.0,
    };
    let mut draws = vec![
        MeshPlacement::new("meshes/earth", "textures/forest-floor").material(CookedMaterial {
            base_colour: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.93,
            metalness: 0.0,
        }),
        // Shadow-receiver pad south-east of Card 3 so the afternoon (-X, +Y, -Z) Sun casts
        // Card 3's moving 4-pane cutout shadow squarely onto the pad during crosswind turns.
        MeshPlacement::new("meshes/wp12_pad", "textures/wp12_white")
            .at([CARDS_X[3] + 1.4, BASIN_LEVEL_M + 0.04, CARD_Z + 1.6])
            .material(CookedMaterial {
                base_colour: [0.82, 0.80, 0.76, 1.0],
                roughness: 0.92,
                metalness: 0.0,
            }),
        // Card 0: Rigid white two-triangle quad facing north (-Z) toward the Sun and camera.
        MeshPlacement::new("meshes/wp12_card", "textures/wp12_white")
            .at([CARDS_X[0], BASIN_LEVEL_M, CARD_Z])
            .scale(CARD_SCALE)
            .yaw_degrees(180.0)
            .material(neutral),
        // Card 1: Solid foliage white two-triangle quad facing north (-Z).
        MeshPlacement::new("meshes/wp12_card", "textures/wp12_white")
            .material(neutral)
            .foliage(FoliageBatch {
                wind_mask: "textures/wp12_still".into(),
                wind: [0.0, 0.0],
                cutout: false,
                instances: vec![FoliageInstance {
                    id: 0x12_0101,
                    root: [CARDS_X[1], BASIN_LEVEL_M, CARD_Z],
                    scale: CARD_SCALE,
                    yaw_degrees: 180.0,
                }],
            }),
        // Card 2: Cutout foliage white two-triangle quad (banded) facing north (-Z).
        MeshPlacement::new("meshes/wp12_card", "textures/wp12_white")
            .material(neutral)
            .foliage(FoliageBatch {
                wind_mask: "textures/wp12_still".into(),
                wind: [0.0, 0.0],
                cutout: true,
                instances: vec![FoliageInstance {
                    id: 0x12_0102,
                    root: [CARDS_X[2], BASIN_LEVEL_M, CARD_Z],
                    scale: CARD_SCALE,
                    yaw_degrees: 180.0,
                }],
            })
            .foliage_detail(FoliageDetailBand {
                crown_height_m: 1.0,
                crown_pivot_y_m: 0.7,
                min_proj_px: 0.0,
                max_proj_px: f32::INFINITY,
                hysteresis_px: 4.0,
            }),
        // Card 3: Patterned cutout foliage card in crosswind casting shadow onto the pad.
        MeshPlacement::new("meshes/wp12_card", "textures/wp12_pattern")
            .material(neutral)
            .foliage(FoliageBatch {
                wind_mask: "textures/wp12_wind_grad".into(),
                wind,
                cutout: true,
                instances: vec![FoliageInstance {
                    id: 0x12_0103,
                    root: [CARDS_X[3], BASIN_LEVEL_M, CARD_Z],
                    scale: CARD_SCALE,
                    yaw_degrees: 180.0,
                }],
            }),
    ];

    // Seeded generated conifers, ferns and grass framing the south bank behind the cards.
    let tree_sites: &[(f32, f32, f32, f32)] = &[
        (28.5, -6.5, 1.05, 18.0),
        (31.8, -4.0, 1.15, 74.0),
        (35.5, -2.5, 1.20, 140.0),
        (39.4, -3.8, 1.10, 210.0),
        (43.2, -6.2, 1.00, 295.0),
        (26.5, -11.5, 0.92, 45.0),
        (45.5, -11.8, 0.96, 165.0),
        (33.2, 1.5, 1.25, 12.0),
        (38.0, 2.0, 1.22, 118.0),
        (41.5, 0.2, 1.08, 250.0),
    ];
    let mut tree_instances = Vec::with_capacity(tree_sites.len());
    for (idx, &(x, z, scale, yaw_degrees)) in tree_sites.iter().enumerate() {
        let y = earth_height(x, z).unwrap_or(BASIN_LEVEL_M);
        tree_instances.push(FoliageInstance {
            id: 0x12_1000 + idx as u64,
            root: [x, y, z],
            scale,
            yaw_degrees,
        });
    }
    draws.push(
        MeshPlacement::new("meshes/conifer-wood", "textures/bark")
            .material(CookedMaterial {
                base_colour: [1.0, 1.0, 1.0, 1.0],
                roughness: 0.92,
                metalness: 0.0,
            })
            .foliage(FoliageBatch {
                wind_mask: "textures/wind".into(),
                wind,
                cutout: false,
                instances: tree_instances.clone(),
            }),
    );
    draws.push(
        MeshPlacement::new("meshes/conifer-sprays", "textures/spray")
            .material(CookedMaterial {
                base_colour: [0.95, 0.97, 0.91, 1.0],
                roughness: 0.85,
                metalness: 0.0,
            })
            .foliage(FoliageBatch {
                wind_mask: "textures/cutout-wind".into(),
                wind,
                cutout: true,
                instances: tree_instances,
            }),
    );

    let fern_sites: &[(f32, f32, f32, f32)] = &[
        (30.0, -8.5, 1.1, 20.0),
        (32.5, -7.2, 1.0, 85.0),
        (35.0, -6.5, 1.15, 150.0),
        (37.5, -6.8, 1.05, 220.0),
        (40.8, -8.2, 1.1, 310.0),
        (28.0, -13.2, 0.95, 55.0),
        (43.5, -13.5, 1.0, 195.0),
    ];
    let fern_instances: Vec<_> = fern_sites
        .iter()
        .enumerate()
        .map(|(idx, &(x, z, scale, yaw_degrees))| FoliageInstance {
            id: 0x12_2000 + idx as u64,
            root: [x, earth_height(x, z).unwrap_or(BASIN_LEVEL_M), z],
            scale,
            yaw_degrees,
        })
        .collect();
    draws.push(
        MeshPlacement::new("meshes/fern", "textures/needles")
            .material(CookedMaterial {
                base_colour: [0.92, 0.96, 0.88, 1.0],
                roughness: 0.88,
                metalness: 0.0,
            })
            .foliage(FoliageBatch {
                wind_mask: "textures/wind".into(),
                wind,
                cutout: false,
                instances: fern_instances,
            }),
    );

    let mut grass_instances = Vec::new();
    for i in 0..18_usize {
        let frac = i as f32 / 17.0;
        let x = 28.5 + 15.0 * frac;
        let z = -8.8 + 2.4 * (frac * 5.0).sin().abs();
        grass_instances.push(FoliageInstance {
            id: 0x12_3000 + i as u64,
            root: [x, earth_height(x, z).unwrap_or(BASIN_LEVEL_M), z],
            scale: 1.0 + 0.25 * (i as f32 * 1.7).sin().abs(),
            yaw_degrees: (i as f32 * 37.0) % 360.0,
        });
    }
    draws.push(
        MeshPlacement::new("meshes/grass", "textures/needles")
            .material(CookedMaterial {
                base_colour: [0.90, 0.95, 0.82, 1.0],
                roughness: 0.90,
                metalness: 0.0,
            })
            .foliage(FoliageBatch {
                wind_mask: "textures/wind".into(),
                wind,
                cutout: false,
                instances: grass_instances,
            }),
    );

    draws
}
