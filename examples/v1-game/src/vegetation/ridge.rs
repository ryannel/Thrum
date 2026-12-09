//! WP2 bank-to-ridge forest, overlook wind/Sun proof, equal-size audit and quiet level basin
//! mirror fixture, shared by Mac Metal and hardware Chrome WebGPU.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use thrum_asset::Profile;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, CookedSource, CrownImpostorBatch,
    CrownView, CrownViewTable, DetailThresholds, ExclusionBand, FoliageBatch, FoliageDetailBand,
    FoliageInstance, FoliageWind, MeshPlacement, PlantKind, PlantingSample, SeededStandConfig,
    derive_placements,
};
use thrum_water::{Optics, Profile as WaterProfile, Water, WaterReport};
use thrum_water_model::{Bed, Body, BodyKind, Map as WaterMap, Profile as BedProfile, Stage};

use crate::SceneCamera;

const CROWN_VIEWS_JSON: &str = include_str!("../../assets/forest-family-source/crown-views.json");
const EARTH_BIN: &[u8] = include_bytes!("../../assets/vegetation/meshes/earth.bin");
const EARTH_NX: usize = 185;
const EARTH_NZ: usize = 252;
const EARTH_STEP: f32 = 0.75;
const EARTH_X0: f32 = -69.0;
const EARTH_Z0: f32 = -100.5;

/// Water level of the quiet proving-ground basin in world metres.
pub(crate) const BASIN_LEVEL_M: f32 = 12.0;

#[derive(serde::Deserialize)]
struct RawView {
    direction: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    extent_m: [f32; 2],
    depth_m: [f32; 2],
    tile: [u32; 4],
}

#[derive(serde::Deserialize)]
struct RawCrownTable {
    pivot_m: [f32; 3],
    atlas_extent_px: [u32; 2],
    views: Vec<RawView>,
    triangles: Vec<[u32; 3]>,
}

/// Parse one crown's octahedral view table from the pinned FOREST-ASSETS WP2 `crown-views.json`.
pub(crate) fn load_crown_table(crown: &str) -> Result<Arc<CrownViewTable>, String> {
    let mut map: BTreeMap<String, RawCrownTable> =
        serde_json::from_str(CROWN_VIEWS_JSON).map_err(|e| e.to_string())?;
    let raw = map
        .remove(crown)
        .ok_or_else(|| format!("missing crown '{crown}' in crown-views.json"))?;
    let views = raw
        .views
        .into_iter()
        .map(|v| CrownView {
            direction: v.direction,
            right: v.right,
            up: v.up,
            extent_m: v.extent_m,
            depth_m: v.depth_m,
            tile: v.tile,
        })
        .collect();
    let table = CrownViewTable::new(raw.pivot_m, raw.atlas_extent_px, views, raw.triangles)
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(table))
}

/// Bilinearly sample the exact `meshes/earth` vertex height grid at world `(x, z)`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped grid indices within 185x252 earth heightfield"
)]
pub(crate) fn earth_height(x: f32, z: f32) -> Option<f32> {
    let gx = (x - EARTH_X0) / EARTH_STEP;
    let gz = (z - EARTH_Z0) / EARTH_STEP;
    if gx < 0.0 || gz < 0.0 || gx > (EARTH_NX - 1) as f32 || gz > (EARTH_NZ - 1) as f32 {
        return None;
    }
    let ix = (gx.floor() as usize).min(EARTH_NX - 2);
    let iz = (gz.floor() as usize).min(EARTH_NZ - 2);
    let fx = gx - ix as f32;
    let fz = gz - iz as f32;

    let sample = |cx: usize, cz: usize| -> f32 {
        // earth.bin stores (x, y, z) f32 triples in row-major order (iz * EARTH_NX + ix).
        let idx = (cz * EARTH_NX + cx) * 12 + 4;
        f32::from_le_bytes(
            EARTH_BIN[idx..idx + 4]
                .try_into()
                .expect("earth.bin height slice"),
        )
    };
    let h00 = sample(ix, iz);
    let h10 = sample(ix + 1, iz);
    let h01 = sample(ix, iz + 1);
    let h11 = sample(ix + 1, iz + 1);
    let h0 = h00 + (h10 - h00) * fx;
    let h1 = h01 + (h11 - h01) * fx;
    Some(h0 + (h1 - h0) * fz)
}

/// Prepared WP2 vegetation scene, optional basin water contribution and shared wind handle.
pub(crate) struct PreparedRidge {
    pub(crate) camera: SceneCamera,
    pub(crate) assets: CookedAssets,
    pub(crate) wind: FoliageWind,
    pub(crate) water: Option<(Water, Arc<Mutex<WaterReport>>)>,
}

/// True if `mode` selects one of the WP2 bank-to-ridge, basin, overlook or audit modes.
pub(crate) fn is_wp2_mode(mode: &str) -> bool {
    let base = mode.strip_suffix("-coverage").unwrap_or(mode);
    matches!(
        base,
        "ridge"
            | "ridge-off"
            | "inside-stand"
            | "inside-stand-off"
            | "crossover"
            | "crossover-off"
            | "grazing-ridge"
            | "grazing-ridge-off"
            | "basin"
            | "basin-off"
            | "basin-mirror-eye"
            | "overlook"
            | "audit-full"
            | "audit-reduced"
            | "audit-impostor"
            | "audit-full-above"
            | "audit-impostor-above"
    )
}

/// Build the quiet level basin water contribution (`y = 2.0 m`, `scene_mirror: true`, 1 slot).
pub(crate) fn build_basin_water() -> Result<(Water, Arc<Mutex<WaterReport>>), String> {
    // 11 x 11 grid covering x in [-20, 20], z in [-28, 12] at 4 m spacing.
    // Interior is sunken to y = 10.0 m; perimeter banks rise to y = 15.0 m, isolating one basin at y = 12.0 m.
    let nx = 11_usize;
    let nz = 11_usize;
    let mut heights = Vec::with_capacity(nx * nz);
    for iz in 0..nz {
        for ix in 0..nx {
            let rim = ix == 0 || ix == nx - 1 || iz == 0 || iz == nz - 1;
            heights.push(if rim { 15.0_f64 } else { 10.0_f64 });
        }
    }
    let map = WaterMap::prepare(
        Bed::new([-20.0, -28.0], 4.0, [nx, nz], heights).map_err(|e| format!("{e:?}"))?,
        vec![Body {
            kind: BodyKind::Basin { seed: [0.0, -8.0] },
            name: "forest-basin".into(),
            level: f64::from(BASIN_LEVEL_M),
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 80.0,
            gains: [0.0; 4],
        }],
        BedProfile {
            margin_height: 0.5,
            swash_ratio: 0.7,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let profile = WaterProfile {
        omit_waves: true,
        scene_mirror: true,
        optics: Some(Optics::default()),
        ..WaterProfile::default()
    };
    let water = Water::mapped(
        Arc::new(Mutex::new(map)),
        thrum_sea_model::Spectrum::still(),
        profile,
    )
    .map_err(|e| e.to_string())?;
    let report = water.report();
    Ok((water, report))
}

/// Prepare any WP2 vegetation proving-ground scene mode.
pub(crate) fn prepare(
    source: CookedSource,
    mode: &str,
    wind_name: &str,
) -> Result<PreparedRidge, String> {
    let (base_mode, coverage) = mode
        .strip_suffix("-coverage")
        .map_or((mode, false), |m| (m, true));
    let initial_wind = match wind_name {
        "still" => [0.0, 0.0],
        "crosswind" | "east" => [9.5, 2.5],
        "west" | "reversed" => [-9.5, -2.5],
        _ => return Err("vegetation wind must be still, crosswind, east, west or reversed".into()),
    };
    let live_wind = FoliageWind::new(initial_wind);
    let spruce_table = load_crown_table("close-spruce")?;
    let fir_table = load_crown_table("shoulder-fir")?;

    let material = |base_colour, roughness| CookedMaterial {
        base_colour,
        roughness,
        ..CookedMaterial::default()
    };

    let mut draws = vec![
        MeshPlacement::new("meshes/earth", "textures/forest-floor")
            .material(material([1.0, 1.0, 1.0, 1.0], 0.93)),
    ];
    let mut impostors = Vec::new();
    let mut water = None;

    let off = base_mode.ends_with("-off");

    match base_mode {
        "basin" | "basin-off" | "basin-mirror-eye" => {
            if base_mode != "basin-mirror-eye" {
                water = Some(build_basin_water()?);
            }
            if !off {
                // Asymmetric far crown rooted on the far bank at [0.0, 16.0, -24.0], strictly above
                // the main basin camera's upper frustum plane, so only the basin mirror sees it.
                let asymmetric_crown = FoliageInstance {
                    id: 0xBA51_0001,
                    root: [0.0, 16.0, -24.0],
                    scale: 1.05,
                    yaw_degrees: 15.0,
                };
                impostors.push(CrownImpostorBatch {
                    species: "shoulder-fir".into(),
                    colour_atlas: "textures/shoulder-fir-views".into(),
                    data_atlas: "textures/shoulder-fir-view-data".into(),
                    view_table: Arc::clone(&fir_table),
                    instances: vec![asymmetric_crown],
                    max_proj_px: 10_000.0,
                    hysteresis_px: 0.0,
                    transition_band_px: (0.0, 0.0),
                    colour_factor: [1.0, 1.0, 1.0, 1.0],
                    roughness: 0.84,
                    wind: initial_wind,
                    casts_shadows: true,
                });
            }
        }
        "audit-full"
        | "audit-reduced"
        | "audit-impostor"
        | "audit-full-above"
        | "audit-impostor-above" => {
            let root_y = earth_height(0.0, -14.0).unwrap_or(1.5);
            let specimen = FoliageInstance {
                id: 0xA0D1_0001,
                root: [0.0, root_y, -14.0],
                scale: 1.0,
                yaw_degrees: 0.0,
            };
            match base_mode {
                "audit-full" | "audit-full-above" => {
                    draws.push(
                        MeshPlacement::new("meshes/shoulder-fir-wood", "textures/crown-bark")
                            .material(material([1.0; 4], 0.84))
                            .foliage(FoliageBatch {
                                wind_mask: "textures/crown-wood-wind".into(),
                                wind: initial_wind,
                                cutout: false,
                                instances: vec![specimen],
                            }),
                    );
                    draws.push(
                        MeshPlacement::new(
                            "meshes/shoulder-fir-geometry",
                            "textures/shoulder-fir-geometry",
                        )
                        .material(material([1.0; 4], 0.84))
                        .foliage(FoliageBatch {
                            wind_mask: "textures/shoulder-fir-geometry-wind".into(),
                            wind: initial_wind,
                            cutout: false,
                            instances: vec![specimen],
                        }),
                    );
                }
                "audit-reduced" => {
                    draws.push(
                        MeshPlacement::new("meshes/shoulder-fir-wood", "textures/crown-bark")
                            .material(material([1.0; 4], 0.84))
                            .foliage(FoliageBatch {
                                wind_mask: "textures/crown-wood-wind".into(),
                                wind: initial_wind,
                                cutout: false,
                                instances: vec![specimen],
                            }),
                    );
                    draws.push(
                        MeshPlacement::new(
                            "meshes/shoulder-fir-reduced",
                            "textures/shoulder-fir-geometry",
                        )
                        .material(material([1.0; 4], 0.84))
                        .foliage(FoliageBatch {
                            wind_mask: "textures/shoulder-fir-geometry-wind".into(),
                            wind: initial_wind,
                            cutout: false,
                            instances: vec![specimen],
                        }),
                    );
                }
                _ => {
                    impostors.push(CrownImpostorBatch {
                        species: "shoulder-fir".into(),
                        colour_atlas: "textures/shoulder-fir-views".into(),
                        data_atlas: "textures/shoulder-fir-view-data".into(),
                        view_table: Arc::clone(&fir_table),
                        instances: vec![specimen],
                        max_proj_px: 10_000.0,
                        hysteresis_px: 0.0,
                        transition_band_px: (0.0, 0.0),
                        colour_factor: [1.0; 4],
                        roughness: 0.84,
                        wind: initial_wind,
                        casts_shadows: true,
                    });
                }
            }
        }
        _ => {
            if !off {
                populate_forest_stand(
                    &mut draws,
                    &mut impostors,
                    &spruce_table,
                    &fir_table,
                    initial_wind,
                );
            }
        }
    }

    let mut config = CookedConfig::new(source, draws);
    config.draw_path = CookedDrawPath::Direct;
    config.foliage_wind = Some(live_wind.clone());
    config.crown_impostors = impostors;
    if coverage {
        config.observe_foliage_coverage();
    }
    config.texture_preference = Some(vec![Profile::Portable]);

    let camera = camera_for_mode(base_mode)?;
    let assets = CookedAssets::new(config).map_err(|e| e.to_string())?;
    Ok(PreparedRidge {
        camera,
        assets,
        wind: live_wind,
        water,
    })
}

fn populate_forest_stand(
    draws: &mut Vec<MeshPlacement>,
    impostors: &mut Vec<CrownImpostorBatch>,
    spruce_table: &Arc<CrownViewTable>,
    fir_table: &Arc<CrownViewTable>,
    initial_wind: [f32; 2],
) {
    let stand_cfg = SeededStandConfig {
        seed: 0x2026_7702,
        origin: [-56.0, -94.0],
        extent: [112.0, 128.0],
        cell_size: 16.0,
        tree_spacing: 7.2,
        ground_cover_spacing: 3.0,
        min_planting_weight: 0.2,
        tree_scale: [0.88, 1.18],
        ground_cover_scale: [0.85, 1.25],
    };
    // Open walking sightline corridor from the bank (z = -6) up to the ridge (z = +32).
    let trail_exclusion = ExclusionBand::rect(-3.2, 3.2, -10.0, 34.0);

    let derived = derive_placements(
        &stand_cfg,
        |x, z| {
            let height_m = earth_height(x, z)?;
            // Keep rocky low creek bed dry of trees; plant lushly on bank and slopes.
            let planting_weight = if x.abs() < 2.2 && (-26.0..=-10.0).contains(&z) {
                0.0
            } else {
                0.9
            };
            Some(PlantingSample {
                height_m,
                planting_weight,
            })
        },
        &[trail_exclusion],
    );

    let thresholds = DetailThresholds {
        full_px: 210.0,
        transition_high_px: 165.0,
        transition_low_px: 125.0,
        hysteresis_px: 6.0,
    };

    let mat = |colour, roughness| CookedMaterial {
        base_colour: colour,
        roughness,
        ..CookedMaterial::default()
    };

    for ((kind, species, cell), instances) in derived.cells {
        match kind {
            PlantKind::Tree => {
                let (crown, table, colour) = if species == 0 {
                    (
                        "close-spruce",
                        Arc::clone(spruce_table),
                        [1.0, 1.0, 1.0, 1.0],
                    )
                } else {
                    (
                        "shoulder-fir",
                        Arc::clone(fir_table),
                        [0.96, 0.99, 0.94, 1.0],
                    )
                };
                let height_m = table.crown_height_m();
                let pivot_y = table.pivot_m[1];
                let full_band = FoliageDetailBand::full(thresholds, height_m, pivot_y);
                let reduced_band = FoliageDetailBand::reduced(thresholds, height_m, pivot_y);

                // Full detail: wood + alpha-tested cutout boughs.
                draws.push(
                    MeshPlacement::new(format!("meshes/{crown}-wood"), "textures/crown-bark")
                        .material(mat([1.0; 4], 0.84))
                        .foliage(FoliageBatch {
                            wind_mask: "textures/crown-wood-wind".into(),
                            wind: initial_wind,
                            cutout: false,
                            instances: instances.clone(),
                        })
                        .foliage_detail(full_band),
                );
                draws.push(
                    MeshPlacement::new(
                        format!("meshes/{crown}-cutout"),
                        format!("textures/{crown}-cutout"),
                    )
                    .material(mat(colour, 0.84))
                    .foliage(FoliageBatch {
                        wind_mask: format!("textures/{crown}-cutout-wind"),
                        wind: initial_wind,
                        cutout: true,
                        instances: instances.clone(),
                    })
                    .foliage_detail(full_band),
                );

                // Reduced detail: wood + reduced needle mesh (covers down to transition_low_px).
                draws.push(
                    MeshPlacement::new(format!("meshes/{crown}-wood"), "textures/crown-bark")
                        .material(mat([1.0; 4], 0.84))
                        .foliage(FoliageBatch {
                            wind_mask: "textures/crown-wood-wind".into(),
                            wind: initial_wind,
                            cutout: false,
                            instances: instances.clone(),
                        })
                        .foliage_detail(reduced_band),
                );
                let mut reduced_needles = MeshPlacement::new(
                    format!("meshes/{crown}-reduced"),
                    format!("textures/{crown}-geometry"),
                )
                .material(mat(colour, 0.84))
                .foliage(FoliageBatch {
                    wind_mask: format!("textures/{crown}-geometry-wind"),
                    wind: initial_wind,
                    cutout: false,
                    instances: instances.clone(),
                })
                .foliage_detail(reduced_band);
                // Wood trunks, full cutouts and impostor casters cover Sun depth without
                // rasterizing 299k-triangle needle meshes across all ten Sun cascades.
                reduced_needles.casts_shadows = false;
                draws.push(reduced_needles);

                // Far detail: relightable octahedral impostor (active <= transition_high_px).
                impostors.push(CrownImpostorBatch {
                    species: crown.into(),
                    colour_atlas: format!("textures/{crown}-views"),
                    data_atlas: format!("textures/{crown}-view-data"),
                    view_table: table,
                    instances,
                    max_proj_px: thresholds.transition_high_px,
                    hysteresis_px: thresholds.hysteresis_px,
                    transition_band_px: (
                        thresholds.transition_low_px,
                        thresholds.transition_high_px,
                    ),
                    colour_factor: colour,
                    roughness: 0.84,
                    wind: initial_wind,
                    casts_shadows: true,
                });
            }
            PlantKind::GroundCover => {
                // Keep ground cover on the bank and lower-to-mid slopes so it reads richly at
                // walking height without wasting draws beyond the far skyline.
                if cell.1 < -3 || cell.1 > 2 {
                    continue;
                }
                let (mesh, texture, mask, colour) = if species == 0 {
                    (
                        "meshes/woodland-fern",
                        "textures/woodland-fern",
                        "textures/woodland-fern-wind",
                        [1.0, 1.0, 1.0, 1.0],
                    )
                } else {
                    (
                        "meshes/grass",
                        "textures/needles",
                        "textures/wind",
                        [1.42, 1.28, 0.72, 1.0],
                    )
                };
                draws.push(
                    MeshPlacement::new(mesh, texture)
                        .material(mat(colour, 0.86))
                        .foliage(FoliageBatch {
                            wind_mask: mask.into(),
                            wind: initial_wind,
                            cutout: false,
                            instances,
                        }),
                );
            }
        }
    }
}

fn camera_for_mode(mode: &str) -> Result<SceneCamera, String> {
    let make = |eye: [f32; 3], target: [f32; 3], fov_deg: f32| {
        SceneCamera::perspective(eye, target, fov_deg.to_radians(), 0.15, 260.0)
            .map_err(|e| e.to_string())
    };
    match mode {
        "inside-stand" | "inside-stand-off" => {
            let y = earth_height(0.0, -4.0).unwrap_or(1.5) + 1.85;
            make([0.0, y, -4.0], [-1.5, y + 0.5, -24.0], 54.0)
        }
        "crossover" | "crossover-off" => {
            let y = earth_height(0.0, 12.0).unwrap_or(4.2) + 3.6;
            make([0.0, y, 12.0], [0.0, y - 0.3, -40.0], 52.0)
        }
        "grazing-ridge" | "grazing-ridge-off" | "ridge" | "ridge-off" => {
            let y = earth_height(0.0, 30.0).unwrap_or(9.3) + 4.4;
            make([0.0, y, 30.0], [0.0, y - 0.8, -60.0], 50.0)
        }
        "overlook" => {
            let y = earth_height(2.0, 22.0).unwrap_or(7.5) + 4.0;
            make([2.0, y, 22.0], [-4.0, y - 0.6, -55.0], 50.0)
        }
        "basin" | "basin-off" => {
            // Pitched down -33.7 deg so the far crown at [0, 16..27.6, -24] is strictly above the
            // top frustum plane while its reflection in y = 12.0 lands in the centre of the pool.
            make([0.0, 21.0, 10.0], [0.0, 12.0, -3.5], 46.0)
        }
        "basin-mirror-eye" => {
            // Exact reflection of [0, 21, 10] across y = 12.0 is [0, 3, 10], looking at the crown.
            make([0.0, 3.0, 10.0], [0.0, 21.56, -24.0], 46.0)
        }
        "audit-full" | "audit-reduced" | "audit-impostor" => {
            let y = earth_height(0.0, -14.0).unwrap_or(1.5) + 5.56;
            make([0.0, y, 14.0], [0.0, y, -14.0], 45.0)
        }
        "audit-full-above" | "audit-impostor-above" => {
            let y = earth_height(0.0, -14.0).unwrap_or(1.5) + 5.56;
            make([0.0, y + 19.8, 5.8], [0.0, y, -14.0], 45.0)
        }
        _ => Err(format!("unknown WP2 vegetation mode '{mode}'")),
    }
}

/// 8-second bank-to-ridge walk: bank understory -> crossover approach & orbit -> ridge skyline.
pub(crate) fn ridge_walk(seconds: f64) -> ([f32; 3], f32, f32) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded 0..=1 phase over 8-second walk"
    )]
    let t = ((seconds - 0.5) / 7.0).clamp(0.0, 1.0) as f32;
    let eased = t * t * (3.0 - 2.0 * t);

    // Move smoothly from bank floor (z = -4) up through the stand (z = +12) to the ridge (z = +30),
    // with a gentle lateral arc so near and mid crowns parallax cleanly across the far canopy.
    let z = -4.0 + 34.0 * eased;
    let x = 2.4 * (eased * std::f32::consts::PI).sin();
    let ground = earth_height(x, z).unwrap_or(1.8 + 7.5 * eased);
    let eye_h = 1.85 + 2.55 * eased;
    let eye = [x, ground + eye_h, z];

    // Look north toward the opposite ridge, with a subtle orbit sweep through crossover.
    let yaw = -0.10 * (eased * std::f32::consts::PI).sin();
    let pitch = 0.04 - 0.08 * eased;
    (eye, pitch, yaw)
}
