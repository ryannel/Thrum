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
pub(crate) const BASIN_LEVEL_M: f32 = 1.44;
/// Root of the basin's asymmetric fir on the pond's far bank, on the earth surface.
const BASIN_FIR_XZ: [f32; 2] = [36.0, -28.5];
/// Clearing over the pond and its near bank, so the basin camera sees open water.
const BASIN_CLEARING: [f32; 4] = [26.0, 46.0, -28.0, 4.0];
/// The mirror-eye reference holds only the fir, so it and the reflected eye rise together by this
/// much: the reflected eye would otherwise sit below the atmosphere's sea level.
const MIRROR_EYE_LIFT_M: f32 = 12.0;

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

/// One distant ridge: the proving-ground earth turned, tilted away from the valley and scaled,
/// so each farther layer rises above the one in front of it toward the skyline.
#[derive(Clone, Copy)]
struct FarLayer {
    scale: f32,
    flip: bool,
    tilt_degrees: f32,
    at: [f32; 3],
}

/// Receding layers north of the valley, with flanking copies to fill the view's width.
const FAR_LAYERS: [FarLayer; 12] = [
    // First forested ridge beyond the valley's north rim (crest about 8 deg above the grazing
    // ridge's eye), so its canopy shows through and above the near stand, and its flanks.
    FarLayer {
        scale: 3.0,
        flip: true,
        tilt_degrees: 10.0,
        at: [0.0, 30.0, -420.0],
    },
    FarLayer {
        scale: 3.4,
        flip: false,
        tilt_degrees: 10.0,
        at: [-420.0, 24.0, -340.0],
    },
    FarLayer {
        scale: 3.4,
        flip: false,
        tilt_degrees: 10.0,
        at: [420.0, 24.0, -340.0],
    },
    // Middle forested hills, crest about 11 deg.
    FarLayer {
        scale: 7.0,
        flip: false,
        tilt_degrees: 12.0,
        at: [0.0, 140.0, -1300.0],
    },
    FarLayer {
        scale: 7.5,
        flip: true,
        tilt_degrees: 12.0,
        at: [-980.0, 130.0, -1150.0],
    },
    FarLayer {
        scale: 7.5,
        flip: true,
        tilt_degrees: 12.0,
        at: [980.0, 130.0, -1150.0],
    },
    // Foothills of the far range: the mountain tiles again, lower and nearer, so a ray that
    // would pass under a mountain tile's open near edge meets a foothill slope, not the sky.
    FarLayer {
        scale: 18.0,
        flip: true,
        tilt_degrees: 26.0,
        at: [0.0, 220.0, -2700.0],
    },
    FarLayer {
        scale: 18.0,
        flip: true,
        tilt_degrees: 26.0,
        at: [-2440.0, 140.0, -2700.0],
    },
    FarLayer {
        scale: 18.0,
        flip: true,
        tilt_degrees: 26.0,
        at: [2440.0, 140.0, -2700.0],
    },
    // Far mountains on the skyline, crest 13 to 14.5 deg, softened by the valley's aerial
    // perspective. The tiles share depth, tilt and turn and overlap by 44 m; each flank sits
    // 80 m (more than the earth's edge relief at this scale) below the centre, so the edge a
    // flank turns toward the valley always lies under the centre tile's surface and no ray
    // slips between the two surfaces to the sky.
    FarLayer {
        scale: 18.0,
        flip: true,
        tilt_degrees: 26.0,
        at: [0.0, 520.0, -3300.0],
    },
    FarLayer {
        scale: 18.0,
        flip: true,
        tilt_degrees: 26.0,
        at: [-2440.0, 440.0, -3300.0],
    },
    FarLayer {
        scale: 18.0,
        flip: true,
        tilt_degrees: 26.0,
        at: [2440.0, 440.0, -3300.0],
    },
];

impl FarLayer {
    fn placement(self) -> MeshPlacement {
        let mut placement =
            MeshPlacement::new("meshes/earth", "textures/forest-floor").material(CookedMaterial {
                base_colour: [0.62, 0.70, 0.56, 1.0],
                roughness: 0.95,
                ..CookedMaterial::default()
            });
        if self.flip {
            placement = placement.yaw_degrees(180.0);
        }
        placement = placement
            .rotate_degrees([1.0, 0.0, 0.0], self.tilt_degrees)
            .scale(self.scale)
            .at(self.at);
        // Far ridges sit beyond the Sun cascades; keep them out of caster fitting.
        placement.casts_shadows = false;
        placement
    }

    /// World height of this layer's surface at `(x, z)`, if the layer covers that point.
    fn height(self, x: f32, z: f32) -> Option<f32> {
        let (sin, cos) = self.tilt_degrees.to_radians().sin_cos();
        let dx = x - self.at[0];
        let dz = z - self.at[2];
        // World z = y' sin + z' cos, with (y', z') the turned, scaled earth before the tilt.
        let mut raised = 0.0_f32;
        let mut along = dz / cos;
        for _ in 0..3 {
            along = (dz - raised * sin) / cos;
            let (lx, lz) = if self.flip {
                (-dx / self.scale, -along / self.scale)
            } else {
                (dx / self.scale, along / self.scale)
            };
            raised = earth_height(lx, lz)? * self.scale;
        }
        Some(self.at[1] + raised * cos - along * sin)
    }
}

/// True inside the proving-ground earth's own footprint.
fn on_near_earth(x: f32, z: f32) -> bool {
    (EARTH_X0..=EARTH_X0 + EARTH_STEP * (EARTH_NX - 1) as f32).contains(&x)
        && (EARTH_Z0..=EARTH_Z0 + EARTH_STEP * (EARTH_NZ - 1) as f32).contains(&z)
}

/// Highest far-layer surface at `(x, z)` outside the near earth.
fn far_height(x: f32, z: f32) -> Option<f32> {
    if on_near_earth(x, z) {
        return None;
    }
    FAR_LAYERS
        .iter()
        .filter_map(|layer| layer.height(x, z))
        .reduce(f32::max)
}

/// Smooth value noise in `[0, 1]` at `period` metres, a stand-in planting density for clumps
/// and clearings so the seeded grid does not read as rows.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "noise lattice coordinates are small signed integers"
)]
fn clump_noise(x: f32, z: f32, period: f32, seed: u32) -> f32 {
    let lattice = |ix: i32, iz: i32| {
        let mut h = (ix as u32).wrapping_mul(0x8da6_b343)
            ^ (iz as u32).wrapping_mul(0xd816_3841)
            ^ seed.wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        (h & 0xffff) as f32 / 65_535.0
    };
    let mut total = 0.0;
    let mut weight = 0.0;
    for (octave, amplitude) in [(1.0_f32, 0.65_f32), (2.7, 0.35)] {
        let gx = x / (period / octave);
        let gz = z / (period / octave);
        let (ix, iz) = (gx.floor() as i32, gz.floor() as i32);
        let (fx, fz) = (gx - gx.floor(), gz - gz.floor());
        let (sx, sz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
        let top = lattice(ix, iz) + (lattice(ix + 1, iz) - lattice(ix, iz)) * sx;
        let bottom = lattice(ix, iz + 1) + (lattice(ix + 1, iz + 1) - lattice(ix, iz + 1)) * sx;
        total += amplitude * (top + (bottom - top) * sz);
        weight += amplitude;
    }
    total / weight
}

/// Prepared WP2 vegetation scene, optional basin water contribution, shared wind and material reload handle.
pub(crate) struct PreparedRidge {
    pub(crate) camera: SceneCamera,
    pub(crate) assets: CookedAssets,
    pub(crate) wind: FoliageWind,
    pub(crate) water: Option<(Water, Arc<Mutex<WaterReport>>)>,
    pub(crate) material: Option<thrum_asset_gpu::MaterialReload>,
}

/// The WP2 mode behind a `-coloured` one, whose plants keep individual colours (VEGETATION WP13).
fn strip_coloured(mode: &str) -> Option<&str> {
    let base = mode.strip_suffix("-coloured")?;
    matches!(
        base,
        "ridge" | "inside-stand" | "crossover" | "grazing-ridge" | "basin"
    )
    .then_some(base)
}

/// True if `mode` selects one of the WP2 bank-to-ridge, basin, overlook or audit modes.
pub(crate) fn is_wp2_mode(mode: &str) -> bool {
    // The FOREST-ASSETS WP7 ground-kit audition shares this prepared-scene path.
    if super::ground_kit::is_mode(mode) {
        return true;
    }
    let base = mode.strip_suffix("-coverage").unwrap_or(mode);
    let base = strip_coloured(base).unwrap_or(base);
    if super::canopy::pose_of_mode(base).is_some()
        || super::walk::is_mode(base)
        || super::batch_material::is_mode(base)
        || super::planting_colour::is_mode(base)
        || super::staging_forest::is_mode(base)
    {
        return true;
    }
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

/// Build the quiet level basin water contribution: a pond in the earth's own hollow on the
/// east bank, filled to `BASIN_LEVEL_M` (`scene_mirror: true`, 1 slot).
pub(crate) fn build_basin_water() -> Result<(Water, Arc<Mutex<WaterReport>>), String> {
    // The bed samples the earth's height surface on its own 0.75 m grid over x in [18, 51.75],
    // z in [-32.25, -2.25]; the hollow below the level spans about x 30..44, z -24..-10.
    let (x0, z0, step) = (18.0_f32, -32.25_f32, EARTH_STEP);
    let nx = 46_usize;
    let nz = 41_usize;
    let mut heights = Vec::with_capacity(nx * nz);
    for iz in 0..nz {
        for ix in 0..nx {
            #[expect(clippy::cast_precision_loss, reason = "grid indices below 64")]
            let (x, z) = (x0 + step * ix as f32, z0 + step * iz as f32);
            let h = earth_height(x, z).ok_or("basin bed leaves the earth")?;
            heights.push(f64::from(h));
        }
    }
    let map = WaterMap::prepare(
        Bed::new(
            [f64::from(x0), f64::from(z0)],
            f64::from(step),
            [nx, nz],
            heights,
        )
        .map_err(|e| format!("{e:?}"))?,
        vec![Body {
            kind: BodyKind::Basin {
                seed: [37.5, -16.5],
            },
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
#[expect(
    clippy::too_many_lines,
    reason = "dispatches all WP2 vegetation proving-ground modes"
)]
pub(crate) fn prepare(
    source: CookedSource,
    mode: &str,
    wind_name: &str,
) -> Result<PreparedRidge, String> {
    if super::ground_kit::is_mode(mode) {
        return super::ground_kit::prepare(source, mode, wind_name);
    }
    let (base_mode, coverage) = mode
        .strip_suffix("-coverage")
        .map_or((mode, false), |m| (m, true));
    let (base_mode, coloured) =
        strip_coloured(base_mode).map_or((base_mode, false), |base| (base, true));
    if super::batch_material::is_mode(base_mode) {
        return super::batch_material::prepare(source, mode, wind_name);
    }
    if super::staging_forest::is_mode(base_mode) {
        return super::staging_forest::prepare(source, base_mode, wind_name);
    }
    let initial_wind = match wind_name {
        "still" => [0.0, 0.0],
        "crosswind" | "east" => [9.5, 2.5],
        "west" | "reversed" => [-9.5, -2.5],
        _ => return Err("vegetation wind must be still, crosswind, east, west or reversed".into()),
    };
    if super::planting_colour::is_mode(base_mode) {
        return super::planting_colour::prepare(source, base_mode, initial_wind);
    }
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
    let mut ground_cover = Vec::new();

    let off = base_mode.ends_with("-off");

    match base_mode {
        // VEGETATION WP20: the bank walk beside the pond, with three-tier trees.
        mode if super::walk::is_mode(mode) => {
            water = Some(build_basin_water()?);
            populate_walk(
                &mut draws,
                &mut impostors,
                &spruce_table,
                &fir_table,
                initial_wind,
            );
        }
        "basin" | "basin-off" | "basin-mirror-eye" => {
            if base_mode == "basin-mirror-eye" {
                // The reflected eye is below the ground, so this reference view holds only the
                // fir whose mirror image it checks.
                draws.clear();
            } else {
                water = Some(build_basin_water()?);
                draws.extend(FAR_LAYERS.iter().map(|layer| layer.placement()));
                if !off {
                    ground_cover = populate_forest_stand(
                        &mut draws,
                        &mut impostors,
                        &spruce_table,
                        &fir_table,
                        initial_wind,
                        false,
                    );
                }
            }
            if !off {
                // Asymmetric fir rooted on the earth at the pond's far bank, above the main
                // basin camera's upper frustum plane, so only the basin mirror shows it.
                let [x, z] = BASIN_FIR_XZ;
                let lift = if base_mode == "basin-mirror-eye" {
                    MIRROR_EYE_LIFT_M
                } else {
                    0.0
                };
                let root_y = earth_height(x, z).ok_or("basin fir leaves the earth")? + lift;
                let asymmetric_crown = FoliageInstance {
                    id: 0xBA51_0001,
                    root: [x, root_y, z],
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
            draws.extend(FAR_LAYERS.iter().map(|layer| layer.placement()));
            if !off {
                ground_cover = populate_forest_stand(
                    &mut draws,
                    &mut impostors,
                    &spruce_table,
                    &fir_table,
                    initial_wind,
                    false,
                );
                populate_far_canopy(&mut impostors, &spruce_table, &fir_table, initial_wind);
            }
        }
    }

    let mut config = CookedConfig::new(source, draws);
    config.draw_path = CookedDrawPath::Direct;
    config.foliage_wind = Some(live_wind.clone());
    config.crown_impostors = impostors;
    if coloured {
        super::planting_colour::colour_stand(&mut config, &ground_cover)?;
    }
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
        material: None,
    })
}

/// VEGETATION WP20: the bank walk's stand, three-tier trees, banded ground cover and far canopy.
fn populate_walk(
    draws: &mut Vec<MeshPlacement>,
    impostors: &mut Vec<CrownImpostorBatch>,
    spruce_table: &Arc<CrownViewTable>,
    fir_table: &Arc<CrownViewTable>,
    initial_wind: [f32; 2],
) {
    draws.extend(FAR_LAYERS.iter().map(|layer| layer.placement()));
    populate_forest_stand(
        draws,
        impostors,
        spruce_table,
        fir_table,
        initial_wind,
        true,
    );
    let stand = impostors.len();
    populate_far_canopy(impostors, spruce_table, fir_table, initial_wind);
    for batch in &mut impostors[stand..] {
        let (pivot, half) = (
            batch.view_table.pivot_m,
            batch.view_table.max_half_extent_m(),
        );
        batch
            .instances
            .retain(|plant| impostor_clear_of_mirror(plant, pivot, half));
    }
    super::walk::populate(draws, initial_wind);
    super::walk::register(draws, impostors);
}

/// Plant the seeded stand and return its ground cover.
fn populate_forest_stand(
    draws: &mut Vec<MeshPlacement>,
    impostors: &mut Vec<CrownImpostorBatch>,
    spruce_table: &Arc<CrownViewTable>,
    fir_table: &Arc<CrownViewTable>,
    initial_wind: [f32; 2],
    walk: bool,
) -> Vec<FoliageInstance> {
    let mut ground_cover = Vec::new();
    let stand_cfg = SeededStandConfig {
        seed: 0x2026_7702,
        origin: [-56.0, -94.0],
        extent: [112.0, 128.0],
        cell_size: 16.0,
        tree_spacing: 7.2,
        ground_cover_spacing: 3.0,
        min_planting_weight: 0.34,
        tree_scale: [0.82, 1.22],
        ground_cover_scale: [0.85, 1.25],
    };
    // Open walking sightline corridor from the bank (z = -6) up to the ridge (z = +32).
    let trail_exclusion = ExclusionBand::rect(-3.2, 3.2, -10.0, 34.0);

    let derived = derive_placements(
        &stand_cfg,
        |x, z| {
            let height_m = earth_height(x, z)?;
            // Keep rocky low creek bed dry of trees; plant lushly on bank and slopes.
            let [cx0, cx1, cz0, cz1] = BASIN_CLEARING;
            let in_clearing = (cx0..=cx1).contains(&x) && (cz0..=cz1).contains(&z);
            let near_fir = (x - BASIN_FIR_XZ[0]).hypot(z - BASIN_FIR_XZ[1]) < 4.0;
            let planting_weight = if (x.abs() < 2.2 && (-26.0..=-10.0).contains(&z))
                || on_orbit_path(x, z)
                || in_clearing
                || near_fir
            {
                0.0
            } else {
                // Clumps and small clearings break the seeded lattice into a natural stand.
                clump_noise(x, z, 22.0, 0x57A1)
            };
            Some(PlantingSample {
                height_m,
                planting_weight,
            })
        },
        &[trail_exclusion],
    );

    let mat = |colour, roughness| CookedMaterial {
        base_colour: colour,
        roughness,
        ..CookedMaterial::default()
    };

    for ((kind, species, cell), instances) in derived.cells {
        match kind {
            PlantKind::Tree => {
                let (crown, table) = if species == 0 {
                    ("close-spruce", spruce_table)
                } else {
                    ("shoulder-fir", fir_table)
                };
                if walk {
                    push_walk_tree_batches(draws, impostors, crown, table, instances, initial_wind);
                } else {
                    push_tree_batches(draws, impostors, crown, table, instances, initial_wind);
                }
            }
            // The walk plants its own banded ground cover.
            PlantKind::GroundCover if walk => {}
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
                ground_cover.extend_from_slice(&instances);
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
    ground_cover
}

/// Stand detail selection shared by every planted tree (in pixels of projected crown height).
/// The impostor holds a crown until it outgrows its 256-px octahedral view tile, so geometry
/// is drawn only where it out-resolves the atlas; a lower handoff put 44k-triangle cutout
/// crowns out to about 100 m and left the stand's main pass the frame's largest cost.
const STAND_THRESHOLDS: DetailThresholds = DetailThresholds {
    full_px: 290.0,
    transition_high_px: 240.0,
    transition_low_px: 200.0,
    hysteresis_px: 6.0,
};

/// Draw one cell of planted trees: wood and cutout geometry near, octahedral impostor far, with
/// a bounded overlap at the crossover.
fn push_tree_batches(
    draws: &mut Vec<MeshPlacement>,
    impostors: &mut Vec<CrownImpostorBatch>,
    crown: &str,
    table: &Arc<CrownViewTable>,
    instances: Vec<FoliageInstance>,
    initial_wind: [f32; 2],
) {
    let thresholds = STAND_THRESHOLDS;
    let colour = if crown == "shoulder-fir" {
        [0.96, 0.99, 0.94, 1.0]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    let mat = |colour, roughness| CookedMaterial {
        base_colour: colour,
        roughness,
        ..CookedMaterial::default()
    };
    // Geometry band: wood and alpha-tested cutout boughs from walking distance down to the low
    // edge of the crossover. The cutout clusters (44k spruce, 4k fir triangles) keep the crown's
    // branch openings at a fraction of the cooked reduced needles' cost (300k and 161k), which
    // made mid-distance crowns the stand's most expensive.
    let geometry_band = FoliageDetailBand::full(
        DetailThresholds {
            full_px: thresholds.transition_low_px,
            ..thresholds
        },
        table.crown_height_m(),
        table.pivot_m[1],
    );
    draws.push(
        MeshPlacement::new(format!("meshes/{crown}-wood"), "textures/crown-bark")
            .material(mat([1.0; 4], 0.84))
            .foliage(FoliageBatch {
                wind_mask: "textures/crown-wood-wind".into(),
                wind: initial_wind,
                cutout: false,
                instances: instances.clone(),
            })
            .foliage_detail(geometry_band),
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
        .foliage_detail(geometry_band),
    );
    // Far detail: relightable octahedral impostor (active <= transition_high_px).
    impostors.push(CrownImpostorBatch {
        species: crown.into(),
        colour_atlas: format!("textures/{crown}-views"),
        data_atlas: format!("textures/{crown}-view-data"),
        view_table: Arc::clone(table),
        instances,
        max_proj_px: thresholds.transition_high_px,
        hysteresis_px: thresholds.hysteresis_px,
        transition_band_px: (thresholds.transition_low_px, thresholds.transition_high_px),
        colour_factor: colour,
        roughness: 0.84,
        wind: initial_wind,
        casts_shadows: true,
    });
}

/// A far-canopy impostor clear of the basin mirror's render-scale border (see
/// [`super::walk::clear_of_mirror_border`]). Its culling box is the engine's impostor rest box, a
/// cube of half-size `sqrt(2) * 1.35 * half_extent * scale` about the placed crown pivot (the
/// crown billboard radius is 1.35), floored at the root.
fn impostor_clear_of_mirror(plant: &FoliageInstance, pivot: [f32; 3], half_extent: f32) -> bool {
    let r = std::f32::consts::SQRT_2 * 1.35 * half_extent * plant.scale;
    let [c, _] = super::walk::placed_box(plant, [pivot, pivot]);
    super::walk::clear_of_mirror_border([
        [c[0] - r, (c[1] - r).min(plant.root[1]), c[2] - r],
        [c[0] + r, c[1] + r, c[2] + r],
    ])
}

/// VEGETATION WP20: one cell of planted trees in three tiers. Full is wood and needle geometry
/// above [`super::walk::TREE_FULL_PX`], Reduced is wood and cutout sprays down to the impostor
/// band, and the impostor holds the crown below it, as in [`push_tree_batches`].
fn push_walk_tree_batches(
    draws: &mut Vec<MeshPlacement>,
    impostors: &mut Vec<CrownImpostorBatch>,
    crown: &str,
    table: &Arc<CrownViewTable>,
    instances: Vec<FoliageInstance>,
    initial_wind: [f32; 2],
) {
    let thresholds = STAND_THRESHOLDS;
    let colour = if crown == "shoulder-fir" {
        [0.96, 0.99, 0.94, 1.0]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    let mat = |colour| CookedMaterial {
        base_colour: colour,
        roughness: 0.84,
        ..CookedMaterial::default()
    };
    let tiers = DetailThresholds {
        full_px: super::walk::TREE_FULL_PX,
        ..thresholds
    };
    let full = FoliageDetailBand::full(tiers, table.crown_height_m(), table.pivot_m[1]);
    let reduced = FoliageDetailBand::reduced(tiers, table.crown_height_m(), table.pivot_m[1]);
    for (band, part, cutout) in [(full, "geometry", false), (reduced, "cutout", true)] {
        draws.push(
            MeshPlacement::new(format!("meshes/{crown}-wood"), "textures/crown-bark")
                .material(mat([1.0; 4]))
                .foliage(FoliageBatch {
                    wind_mask: "textures/crown-wood-wind".into(),
                    wind: initial_wind,
                    cutout: false,
                    instances: instances.clone(),
                })
                .foliage_detail(band),
        );
        draws.push(
            MeshPlacement::new(
                format!("meshes/{crown}-{part}"),
                format!("textures/{crown}-{part}"),
            )
            .material(mat(colour))
            .foliage(FoliageBatch {
                wind_mask: format!("textures/{crown}-{part}-wind"),
                wind: initial_wind,
                cutout,
                instances: instances.clone(),
            })
            .foliage_detail(band),
        );
    }
    impostors.push(CrownImpostorBatch {
        species: crown.into(),
        colour_atlas: format!("textures/{crown}-views"),
        data_atlas: format!("textures/{crown}-view-data"),
        view_table: Arc::clone(table),
        instances,
        max_proj_px: thresholds.transition_high_px,
        hysteresis_px: thresholds.hysteresis_px,
        transition_band_px: (thresholds.transition_low_px, thresholds.transition_high_px),
        colour_factor: colour,
        roughness: 0.84,
        wind: initial_wind,
        casts_shadows: true,
    });
}

/// Seeded far canopy on the distant ridges: impostor crowns only, beyond the Sun cascades.
fn populate_far_canopy(
    impostors: &mut Vec<CrownImpostorBatch>,
    spruce_table: &Arc<CrownViewTable>,
    fir_table: &Arc<CrownViewTable>,
    initial_wind: [f32; 2],
) {
    // (origin, extent, spacing, scale, seed): the first ridge line, then the middle hills.
    let regions = [
        (
            [-460.0_f32, -580.0_f32],
            [920.0_f32, 480.0_f32],
            8.0_f32,
            [0.95_f32, 1.45_f32],
            0x2026_7711_u64,
        ),
        (
            [-1240.0, -1700.0],
            [2480.0, 1120.0],
            13.0,
            [1.1, 1.7],
            0x2026_7712,
        ),
    ];
    for (index, (origin, extent, spacing, tree_scale, seed)) in regions.into_iter().enumerate() {
        let near_edge = origin[1] + extent[1];
        let config = SeededStandConfig {
            seed,
            origin,
            extent,
            cell_size: 160.0,
            tree_spacing: spacing,
            ground_cover_spacing: 0.0,
            min_planting_weight: 0.38,
            tree_scale,
            ground_cover_scale: [1.0, 1.0],
        };
        let derived = derive_placements(
            &config,
            |x, z| {
                // Each region plants only its own band of depth, so the two never overlap.
                if index == 1 && z > -560.0 || index == 0 && z > near_edge {
                    return None;
                }
                let height_m = far_height(x, z)?;
                Some(PlantingSample {
                    height_m,
                    planting_weight: clump_noise(
                        x,
                        z,
                        70.0,
                        if index == 0 { 0xFA2 } else { 0xFA3 },
                    ),
                })
            },
            &[],
        );
        for ((kind, species, _), instances) in derived.cells {
            if kind != PlantKind::Tree {
                continue;
            }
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
            impostors.push(CrownImpostorBatch {
                species: crown.into(),
                colour_atlas: format!("textures/{crown}-views"),
                data_atlas: format!("textures/{crown}-view-data"),
                view_table: table,
                instances,
                max_proj_px: 10_000.0,
                hysteresis_px: 0.0,
                transition_band_px: (0.0, 0.0),
                colour_factor: colour,
                roughness: 0.84,
                wind: initial_wind,
                casts_shadows: false,
            });
        }
    }
}

fn camera_for_mode(mode: &str) -> Result<SceneCamera, String> {
    let make = |eye: [f32; 3], target: [f32; 3], fov_deg: f32| {
        SceneCamera::perspective(eye, target, fov_deg.to_radians(), 0.15, 6000.0)
    };
    if let Some((eye, pitch, yaw)) = super::canopy::pose_of_mode(mode) {
        let forward = super::canopy::forward(pitch, yaw);
        return make(
            eye,
            std::array::from_fn(|axis| eye[axis] + 8.0 * forward[axis]),
            super::canopy::FOV_DEGREES,
        );
    }
    if let Some((eye, pitch, yaw)) = super::walk::pose_of_mode(mode) {
        let forward = super::canopy::forward(pitch, yaw);
        return make(
            eye,
            std::array::from_fn(|axis| eye[axis] + 8.0 * forward[axis]),
            super::walk::FOV_DEGREES,
        );
    }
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
            // From the near bank pitched down 39 deg: the top frustum plane sits at -16 deg,
            // above which the far-bank fir stands (-14.3 deg at its root), while its reflection
            // in the level spans -16 to -42 deg and falls on the pond, which fills the frame.
            make([36.0, 8.0, -4.0], [36.0, 8.0 - 6.293, -4.0 - 7.771], 46.0)
        }
        "basin-mirror-eye" => {
            // Exact reflection of the basin eye across the level, pitched up 39 deg, lifted with
            // the fir.
            let y = 2.0_f32.mul_add(BASIN_LEVEL_M, -8.0) + MIRROR_EYE_LIFT_M;
            make([36.0, y, -4.0], [36.0, y + 6.293, -4.0 - 7.771], 46.0)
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

/// Centre, radius and swept angle of the walk's orbit around the stand below the ridge.
const ORBIT_CENTRE: [f32; 2] = [0.0, -6.0];
const ORBIT_RADIUS_M: f32 = 16.0;
// 46 deg: the view turns from due north to north-west of the orbit centre, staying on the
// layered ridges.
const ORBIT_SWEEP: f32 = 0.8;

/// True where the orbit path runs, kept clear of trunks and crowns.
fn on_orbit_path(x: f32, z: f32) -> bool {
    let (dx, dz) = (x - ORBIT_CENTRE[0], z - ORBIT_CENTRE[1]);
    let angle = dx.atan2(dz);
    (dx.hypot(dz) - ORBIT_RADIUS_M).abs() < 3.5 && (-0.25..=ORBIT_SWEEP + 0.25).contains(&angle)
}

#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
fn smooth_phase(seconds: f64, start: f64, span: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded 0..=1 phase of a 20-second walk"
    )]
    let t = ((seconds - start) / span).clamp(0.0, 1.0) as f32;
    t * t * (3.0 - 2.0 * t)
}

/// 20-second walk: retreat from the bank floor up through the stand to the ridge (0.5..6.5 s),
/// hold the skyline (6.5..8 s), approach back down into the crossover (8..12.5 s), then orbit
/// the stand at walking height (12.5..19.5 s). The camera faces the far ridges throughout the
/// retreat and approach, and the orbit's centre during the orbit.
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
pub(crate) fn ridge_walk(seconds: f64) -> ([f32; 3], f32, f32) {
    let retreat = smooth_phase(seconds, 0.5, 6.0);
    let approach = smooth_phase(seconds, 8.0, 4.5);
    let orbit = smooth_phase(seconds, 12.5, 7.0);
    // Retreat from the bank (z = -4) to the ridge (z = +30) with a lateral arc so near and mid
    // crowns parallax across the far canopy; approach back to the orbit start (z = +10).
    let z = 20.0_f32.mul_add(-approach, 34.0_f32.mul_add(retreat, -4.0));
    let x = 2.4 * (retreat * std::f32::consts::PI).sin();
    let angle = ORBIT_SWEEP * orbit;
    let (eye_xz, yaw) = if orbit > 0.0 {
        let (sin, cos) = angle.sin_cos();
        (
            [
                ORBIT_CENTRE[0] + ORBIT_RADIUS_M * sin,
                ORBIT_CENTRE[1] + ORBIT_RADIUS_M * cos,
            ],
            -angle,
        )
    } else {
        ([x, z], -0.10 * (retreat * std::f32::consts::PI).sin())
    };
    let ground = earth_height(eye_xz[0], eye_xz[1]).unwrap_or(4.0);
    let eye_h = 1.85 + 2.55 * retreat - 0.9 * approach;
    let eye = [eye_xz[0], ground + eye_h, eye_xz[1]];
    let pitch = 0.04 - 0.08 * retreat + 0.02 * approach - 0.04 * orbit;
    (eye, pitch, yaw)
}

/// The seeded WP2 stand, for tests of proving grounds placed in it.
#[cfg(test)]
pub(crate) mod stand {
    use super::{FoliageInstance, load_crown_table, populate_forest_stand};

    /// Every tree of the seeded WP2 stand, with its crown species.
    pub(crate) fn seeded_trees() -> Vec<(String, FoliageInstance)> {
        let spruce = load_crown_table("close-spruce").expect("spruce table");
        let fir = load_crown_table("shoulder-fir").expect("fir table");
        let (mut draws, mut impostors) = (Vec::new(), Vec::new());
        populate_forest_stand(&mut draws, &mut impostors, &spruce, &fir, [0.0, 0.0], false);
        impostors
            .into_iter()
            .flat_map(|batch| {
                let species = batch.species;
                batch
                    .instances
                    .into_iter()
                    .map(move |plant| (species.clone(), plant))
            })
            .collect()
    }
}
