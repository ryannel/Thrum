//! VEGETATION WP5.3: generated forest with and without remote wholly-rejectable noncasting cover.
//!
//! Both `forest-reduced` and `forest-full` share the exact same local stand (a large multi-cell
//! casting tree batch, a basin far-bank tree with a mirror-only neighbour, and on-trail plus
//! resident off-trail noncasting near cover). `forest-full` adds 126,000 distant noncasting
//! 3-tier sites (378,000 tier entries, split into chunks of 42,000 below the 65,536 per-batch
//! limit, with chunk 0 appended directly into the local noncasting cover batches so a single
//! batch spans both local and remote cells). Total in `forest-full`: >= 126,620 distinct sites
//! and >= 379,900 tier entries.

use std::sync::Arc;

use thrum_asset::Profile;
#[cfg(target_os = "macos")]
use thrum_asset_gpu::FoliageDraws;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, CookedSource, CrownImpostorBatch,
    DetailThresholds, FoliageBatch, FoliageDetailBand, FoliageInstance, FoliageWind, MeshPlacement,
};

use super::ridge::{PreparedRidge, build_basin_water, earth_height, load_crown_table};
use crate::SceneCamera;

const REMOTE_CHUNKS: usize = 3;
const REMOTE_PER_CHUNK: usize = 42_000;
const SITE_ID_LOCAL_TREE: u64 = 0x0500_0000;
const SITE_ID_LOCAL_COVER: u64 = 0x0510_0000;
const SITE_ID_REMOTE_COVER: u64 = 0x0520_0000;

pub(crate) fn is_mode(mode: &str) -> bool {
    matches!(mode, "forest-full" | "forest-reduced" | "forest-off")
}

/// Starting held camera over the basin bank looking across the trail and pond mirror.
fn start_pose() -> ([f32; 3], f32, f32) {
    let ground = earth_height(34.0, 6.0).unwrap_or(2.2);
    ([34.0, ground + 2.2, 6.0], -0.10, -0.35)
}

/// Smoothstep in `[0, 1]`.
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
#[expect(
    clippy::cast_possible_truncation,
    reason = "value is clamped to [0.0, 1.0] before narrowing to f32"
)]
fn smooth(t: f64) -> f32 {
    let x = t.clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Route pose `(eye, pitch, yaw)` at `seconds` in `[0, 12]`:
/// - `0.0..=3.0`: held (history settles)
/// - `3.0..=6.0`: travelling along the trail across cell and band boundaries
/// - `6.0..=9.0`: off-trail turn revealing resident off-trail near cover at `x in [16, 36]`
/// - `9.0..=10.5`: return to start pose
/// - `10.5..=12.0`: final hold (history settles again)
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
pub(crate) fn route(seconds: f64) -> ([f32; 3], f32, f32) {
    let (s_eye, s_pitch, s_yaw) = start_pose();
    let mid_y = earth_height(10.0, -4.0).unwrap_or(2.2) + 2.2;
    let m_eye = [10.0, mid_y, -4.0];
    let (m_pitch, m_yaw) = (-0.08_f32, -0.55_f32);

    let off_y = earth_height(14.0, -6.0).unwrap_or(2.2) + 2.0;
    let o_eye = [14.0, off_y, -6.0];
    let (o_pitch, o_yaw) = (-0.18_f32, 1.35_f32);

    if seconds <= 3.0 {
        (s_eye, s_pitch, s_yaw)
    } else if seconds <= 6.0 {
        let t = smooth((seconds - 3.0) / 3.0);
        (
            [
                lerp(s_eye[0], m_eye[0], t),
                lerp(s_eye[1], m_eye[1], t),
                lerp(s_eye[2], m_eye[2], t),
            ],
            lerp(s_pitch, m_pitch, t),
            lerp(s_yaw, m_yaw, t),
        )
    } else if seconds <= 9.0 {
        let t = smooth((seconds - 6.0) / 2.0);
        (
            [
                lerp(m_eye[0], o_eye[0], t),
                lerp(m_eye[1], o_eye[1], t),
                lerp(m_eye[2], o_eye[2], t),
            ],
            lerp(m_pitch, o_pitch, t),
            lerp(m_yaw, o_yaw, t),
        )
    } else if seconds <= 10.5 {
        let t = smooth((seconds - 9.0) / 1.5);
        (
            [
                lerp(o_eye[0], s_eye[0], t),
                lerp(o_eye[1], s_eye[1], t),
                lerp(o_eye[2], s_eye[2], t),
            ],
            lerp(o_pitch, s_pitch, t),
            lerp(o_yaw, s_yaw, t),
        )
    } else {
        (s_eye, s_pitch, s_yaw)
    }
}

/// Phase label for `seconds` along the WP5.3 forest route.
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
pub(crate) fn phase_name(seconds: f64) -> &'static str {
    if seconds <= 3.0 {
        "held"
    } else if seconds <= 6.0 {
        "travelling"
    } else if seconds <= 9.0 {
        "off-trail"
    } else {
        "return"
    }
}

/// Compact per-frame staging summary for WP5.2 / WP5.3 logs.
#[cfg(target_os = "macos")]
pub(crate) fn summary(draws: &FoliageDraws) -> serde_json::Value {
    let s = draws.staging;
    serde_json::json!({
        "instances": draws.instances,
        "impostor_instances": draws.impostor_instances,
        "sun_casters": draws.sun_casters,
        "forward": draws.forward,
        "impostor_draws": draws.impostor_draws,
        "secondary_instances": draws.secondary_views.iter().map(|v| v.instances).sum::<u64>(),
        "plants_tested": s.plants_tested,
        "placements_derived": s.placements_derived,
        "instance_buffer_writes": s.instance_buffer_writes,
        "instance_bytes_written": s.instance_bytes_written,
        "main_buffer_writes": s.main_buffer_writes,
        "main_bytes_written": s.main_bytes_written,
        "sun_buffer_writes": s.sun_buffer_writes,
        "sun_bytes_written": s.sun_bytes_written,
        "secondary_buffer_writes": s.secondary_buffer_writes,
        "secondary_bytes_written": s.secondary_bytes_written,
        "staging_cpu_ns": s.staging_cpu_ns,
        "groups_visited": s.groups_visited,
        "distinct_entries_visited": s.distinct_entries_visited,
        "main_entry_visits": s.main_entry_visits,
        "secondary_entry_visits": s.secondary_entry_visits,
        "sun_entry_visits": s.sun_entry_visits,
        "history_entry_visits": s.history_entry_visits,
        "comparison_entry_visits": s.comparison_entry_visits,
    })
}

fn cover_bands() -> [FoliageDetailBand; 3] {
    let make = |min_proj_px, max_proj_px| FoliageDetailBand {
        min_proj_px,
        max_proj_px,
        hysteresis_px: 2.0,
        crown_height_m: 0.65,
        crown_pivot_y_m: 0.30,
    };
    [make(45.0, f32::INFINITY), make(18.0, 45.0), make(8.0, 18.0)]
}

fn push_cover_tiers(draws: &mut Vec<MeshPlacement>, instances: &[FoliageInstance], wind: [f32; 2]) {
    let material = CookedMaterial {
        base_colour: [1.18, 1.38, 0.78, 1.0],
        roughness: 0.85,
        ..CookedMaterial::default()
    };
    for band in cover_bands() {
        let mut placement = MeshPlacement::new("meshes/fern", "textures/needles")
            .material(material)
            .foliage(FoliageBatch {
                wind_mask: "textures/wind".into(),
                wind,
                cutout: false,
                instances: instances.to_vec(),
            })
            .foliage_detail(band);
        placement.casts_shadows = false;
        draws.push(placement);
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "grid indices stay below 42_000 and fit f32"
)]
fn generate_local_trees() -> Vec<FoliageInstance> {
    let mut out = Vec::with_capacity(122);
    let mut id = SITE_ID_LOCAL_TREE;
    // Large multi-cell stand spanning [-45, 45] x [-45, 45], avoiding the basin hollow.
    for gz in 0..10 {
        for gx in 0..12 {
            let x = -44.0 + gx as f32 * 8.0 + ((gz * 3 + gx) % 3) as f32 * 0.7;
            let z = -44.0 + gz as f32 * 8.5 + ((gx * 5 + gz) % 3) as f32 * 0.6;
            if (26.0..=46.0).contains(&x) && (-28.0..=4.0).contains(&z) {
                continue;
            }
            let y = earth_height(x, z).unwrap_or(2.0);
            out.push(FoliageInstance {
                id,
                root: [x, y, z],
                scale: 0.90 + ((id % 7) as f32) * 0.04,
                yaw_degrees: ((id * 53) % 360) as f32,
            });
            id += 1;
        }
    }
    // Casting tree on the basin far bank + mirror-only neighbour visible in basin mirror slot 0.
    for (x, z, scale, yaw) in [
        (36.0_f32, -28.5_f32, 1.12_f32, 18.0_f32),
        (39.5_f32, -29.0_f32, 1.05_f32, 142.0_f32),
    ] {
        let y = earth_height(x, z).unwrap_or(2.0);
        out.push(FoliageInstance {
            id,
            root: [x, y, z],
            scale,
            yaw_degrees: yaw,
        });
        id += 1;
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small deterministic local cover grid"
)]
fn generate_local_cover() -> Vec<FoliageInstance> {
    let mut out = Vec::with_capacity(500);
    let mut id = SITE_ID_LOCAL_COVER;
    // On-trail near cover along x in [-12, 12], z in [-24, 16].
    for gz in 0..25 {
        for gx in 0..10 {
            let x = -11.0 + gx as f32 * 2.4 + (gz % 2) as f32 * 0.4;
            let z = -23.0 + gz as f32 * 1.6;
            let y = earth_height(x, z).unwrap_or(2.0);
            out.push(FoliageInstance {
                id,
                root: [x, y, z],
                scale: 0.85 + ((id % 5) as f32) * 0.08,
                yaw_degrees: ((id * 37) % 360) as f32,
            });
            id += 1;
        }
    }
    // Off-trail near cover at x in [16, 36], z in [-16, 4] (hidden during held/trail, revealed off-trail).
    for gz in 0..25 {
        for gx in 0..10 {
            let x = 16.5 + gx as f32 * 1.9 + (gz % 2) as f32 * 0.35;
            let z = -15.5 + gz as f32 * 0.78;
            let y = earth_height(x, z).unwrap_or(2.0);
            out.push(FoliageInstance {
                id,
                root: [x, y, z],
                scale: 0.90 + ((id % 5) as f32) * 0.07,
                yaw_degrees: ((id * 41) % 360) as f32,
            });
            id += 1;
        }
    }
    out
}

#[expect(clippy::cast_precision_loss, reason = "remote grid indices fit f32")]
fn generate_remote_chunk(chunk: usize) -> Vec<FoliageInstance> {
    let mut out = Vec::with_capacity(REMOTE_PER_CHUNK);
    let base_id = SITE_ID_REMOTE_COVER + (chunk * REMOTE_PER_CHUNK) as u64;
    let x0 = 460.0 + (chunk as f32) * 180.0;
    let z0 = -920.0;
    let cols = 200_usize;
    for i in 0..REMOTE_PER_CHUNK {
        let gx = i % cols;
        let gz = i / cols;
        let id = base_id + i as u64;
        out.push(FoliageInstance {
            id,
            root: [x0 + gx as f32 * 0.85, 2.0, z0 + gz as f32 * 2.1],
            scale: 0.85 + ((i % 5) as f32) * 0.05,
            yaw_degrees: ((id * 29) % 360) as f32,
        });
    }
    out
}

pub(crate) fn prepare(
    source: CookedSource,
    mode: &str,
    wind_name: &str,
) -> Result<PreparedRidge, String> {
    let wind = match wind_name {
        "still" => [0.0, 0.0],
        "crosswind" | "east" => [9.5, 2.5],
        "west" | "reversed" => [-9.5, -2.5],
        _ => return Err("vegetation wind must be still, crosswind, east, west or reversed".into()),
    };
    let live_wind = FoliageWind::new(wind);
    let (water, water_report) = build_basin_water()?;
    let spruce_table = load_crown_table("close-spruce")?;

    let mut draws = vec![
        MeshPlacement::new("meshes/earth", "textures/forest-floor").material(CookedMaterial {
            base_colour: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.93,
            ..CookedMaterial::default()
        }),
    ];
    let mut impostors = Vec::new();

    if mode != "forest-off" {
        let trees = generate_local_trees();
        let thresholds = DetailThresholds {
            full_px: 260.0,
            transition_high_px: 190.0,
            transition_low_px: 150.0,
            hysteresis_px: 8.0,
        };
        let full_band = FoliageDetailBand::full(
            thresholds,
            spruce_table.crown_height_m(),
            spruce_table.pivot_m[1],
        );
        let reduced_band = FoliageDetailBand::reduced(
            thresholds,
            spruce_table.crown_height_m(),
            spruce_table.pivot_m[1],
        );
        let mat = CookedMaterial {
            base_colour: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.84,
            ..CookedMaterial::default()
        };
        // Full wood + Full cutout + Reduced cutout + paired Impostor for the multi-cell tree batch.
        draws.push(
            MeshPlacement::new("meshes/close-spruce-wood", "textures/crown-bark")
                .material(mat)
                .foliage(FoliageBatch {
                    wind_mask: "textures/crown-wood-wind".into(),
                    wind,
                    cutout: false,
                    instances: trees.clone(),
                })
                .foliage_detail(full_band),
        );
        draws.push(
            MeshPlacement::new("meshes/close-spruce-cutout", "textures/close-spruce-cutout")
                .material(mat)
                .foliage(FoliageBatch {
                    wind_mask: "textures/close-spruce-cutout-wind".into(),
                    wind,
                    cutout: true,
                    instances: trees.clone(),
                })
                .foliage_detail(full_band),
        );
        draws.push(
            MeshPlacement::new("meshes/close-spruce-cutout", "textures/close-spruce-cutout")
                .material(mat)
                .foliage(FoliageBatch {
                    wind_mask: "textures/close-spruce-cutout-wind".into(),
                    wind,
                    cutout: true,
                    instances: trees.clone(),
                })
                .foliage_detail(reduced_band),
        );
        impostors.push(CrownImpostorBatch {
            species: "close-spruce".into(),
            colour_atlas: "textures/close-spruce-views".into(),
            data_atlas: "textures/close-spruce-view-data".into(),
            view_table: Arc::clone(&spruce_table),
            instances: trees,
            max_proj_px: thresholds.transition_high_px,
            hysteresis_px: thresholds.hysteresis_px,
            transition_band_px: (thresholds.transition_low_px, thresholds.transition_high_px),
            colour_factor: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.84,
            wind,
            casts_shadows: true,
        });

        let mut cover0 = generate_local_cover();
        if mode == "forest-full" {
            // Chunk 0 shares the exact same batches as local cover (spanning local + remote cells).
            cover0.extend(generate_remote_chunk(0));
            push_cover_tiers(&mut draws, &cover0, wind);
            for chunk in 1..REMOTE_CHUNKS {
                let remote = generate_remote_chunk(chunk);
                push_cover_tiers(&mut draws, &remote, wind);
            }
        } else {
            push_cover_tiers(&mut draws, &cover0, wind);
        }
    }

    let mut config = CookedConfig::new(source, draws);
    config.draw_path = CookedDrawPath::Direct;
    config.texture_preference = Some(vec![Profile::Portable]);
    config.foliage_wind = Some(live_wind.clone());
    config.crown_impostors = impostors;

    let assets = CookedAssets::new(config).map_err(|e| e.to_string())?;
    let (eye, pitch, yaw) = start_pose();
    let target = [
        eye[0] + yaw.sin() * pitch.cos(),
        eye[1] + pitch.sin(),
        eye[2] - yaw.cos() * pitch.cos(),
    ];
    let camera = SceneCamera::perspective(eye, target, 58.0_f32.to_radians(), 0.05, 8_000.0)?;
    Ok(PreparedRidge {
        camera,
        assets,
        wind: live_wind,
        water: Some((water, water_report)),
        material: None,
    })
}
