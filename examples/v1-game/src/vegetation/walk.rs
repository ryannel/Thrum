//! VEGETATION WP20 proving ground: a walk across the basin's near bank through banded grass
//! tufts and two-tier understory shrubs, beside the seeded WP2 stand drawn as Full (wood and
//! needle geometry), Reduced (wood and cutout sprays) and Impostor trees, with the quiet basin
//! mirror ahead.
//!
//! Fixed arms `walk-<pose>` hold one pose of the route; the `walk` arm takes the moving route.
//! The route walks 6 m toward the pond, turns about, walks back and turns again, holding still
//! at both ends of each leg so a render-scale step can land on a held pose.

use std::sync::Mutex;

use thrum_asset_gpu::{
    CookedMaterial, CrownImpostorBatch, FoliageBatch, FoliageDetailBand, FoliageInstance,
    MeshPlacement,
};

/// Vertical field of view of the walk camera.
pub(crate) const FOV_DEGREES: f32 = 54.0;
const EYE_HEIGHT_M: f32 = 1.7;
/// Where the walk starts on the bank, west-north-west of the pond.
const START_XZ: [f32; 2] = [24.0, 1.0];
/// Facing south-east toward the pond (yaw 0 faces -Z).
const HEADING: f32 = 0.588;
/// Length of each leg of the walk.
const LEG_M: f32 = 6.0;
const PITCH: f32 = -0.14;
/// Seconds the moving route runs.
#[cfg(any(test, all(feature = "proving", target_os = "macos")))]
pub(crate) const ROUTE_SECONDS: f64 = 25.0;
/// Fixed poses: (name, route seconds), each inside a held stretch of the route or mid-leg.
pub(crate) const POSES: [(&str, f64); 4] =
    [("start", 0.5), ("mid", 3.5), ("bank", 7.0), ("back", 13.0)];

/// Foreground grass tufts (the WP1 grass clump at half size, 26 cm tall): one terminal band
/// whose 22 px floor falls near 8 m at a 720 px view and near 4 m at 360 px.
const TUFT_BAND: FoliageDetailBand = FoliageDetailBand {
    min_proj_px: 22.0,
    max_proj_px: f32::INFINITY,
    hysteresis_px: 2.0,
    crown_height_m: 0.512,
    crown_pivot_y_m: 0.25,
};
/// Understory shrubs: the woodland fern near, the plain WP1 fern below 110 px, sinking at 28 px.
const SHRUB_FULL: FoliageDetailBand = FoliageDetailBand {
    min_proj_px: 110.0,
    max_proj_px: f32::INFINITY,
    hysteresis_px: 4.0,
    crown_height_m: 0.8,
    crown_pivot_y_m: 0.35,
};
const SHRUB_REDUCED: FoliageDetailBand = FoliageDetailBand {
    min_proj_px: 28.0,
    max_proj_px: 110.0,
    ..SHRUB_FULL
};
/// Local bounds (`[min, max]`, the positions' box the engine culls by) of the tuft mesh and of
/// both shrub tiers' meshes, from their glTF accessors (`meshes/grass`, `meshes/woodland-fern`,
/// `meshes/fern`).
const TUFT_BOXES: &[[[f32; 3]; 2]] = &[[
    [-0.538_648, 0.0, -0.566_548],
    [0.532_935, 0.512_07, 0.575_981],
]];
const SHRUB_BOXES: &[[[f32; 3]; 2]] = &[
    [
        [-0.546_287, 0.0, -0.601_03],
        [0.737_34, 0.478_721, 0.484_161],
    ],
    [
        [-0.800_887, 0.0, -0.706_536],
        [1.110_475, 0.731_32, 0.857_831],
    ],
];

/// The engine's lateral wind pad for a held wind (`wind_displacement_bound`): 0.07 m per m/s up
/// to 12 m/s, plus 5 mm.
fn wind_pad(wind: [f32; 2]) -> f32 {
    0.07f32.mul_add(wind[0].hypot(wind[1]).min(12.0), 0.005)
}

/// Every pose the proof compares across render scales with the basin mirror active, with its
/// wind: the start, mid and bank fixed poses in still air, and the bank hold, where the stepped
/// walk first leaves 100%, in crosswind. Facing back (the back and home holds) the eye sees no
/// basin and the mirror is off.
const MATCHED: [(f64, [f32; 2]); 4] = [
    (0.5, [0.0, 0.0]),
    (3.5, [0.0, 0.0]),
    (7.0, [0.0, 0.0]),
    (7.0, [9.5, 2.5]),
];

/// Slack around a reproduced culling box, for rounding in the bounds above and the cook.
const BOX_SLACK_M: f32 = 0.02;

/// World box (`[min, max]`) of a local box placed like a foliage instance, as the engine bounds
/// it: the axis-aligned box of the eight transformed corners.
pub(crate) fn placed_box(plant: &FoliageInstance, local: [[f32; 3]; 2]) -> [[f32; 3]; 2] {
    let model = MeshPlacement::new("", "")
        .scale(plant.scale)
        .yaw_degrees(plant.yaw_degrees)
        .at(plant.root)
        .transform;
    let mut out = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    for corner in 0..8_usize {
        let p: [f32; 3] = std::array::from_fn(|i| local[corner >> i & 1][i]);
        for (row, value) in (0..3).map(|r| {
            let column = |c: usize| model[c][r];
            (
                r,
                column(0).mul_add(
                    p[0],
                    column(1).mul_add(p[1], column(2).mul_add(p[2], column(3))),
                ),
            )
        }) {
            out[0][row] = out[0][row].min(value);
            out[1][row] = out[1][row].max(value);
        }
    }
    out
}

/// True when no pose the proof compares could see the plant's culling box flip across the basin
/// mirror's side planes between render scales.
///
/// `WATERS` builds the mirror camera with the render extent's aspect, which `RenderScale`
/// rounds (858x482 at 67%, 0.13% wider than 16:9), so the mirror's side planes sit a sliver
/// further out at 67%. A plant whose culling box edge lies in that sliver is reflected at one
/// scale and not the other; the proving ground keeps its plants clear of it. `rest` is the
/// plant's unpadded culling box (`[min, max]`); each pose pads it by its wind, and the plant is
/// kept unless the box's extreme tangent toward a side plane, within the slack, can lie in the
/// sliver at some pose.
pub(crate) fn clear_of_mirror_border(rest: [[f32; 3]; 2]) -> bool {
    // Mirror half-height tangent: WATERS widens the main view's by 1.25; the foliage cull pads
    // the clip volume by 1/160 per axis.
    let half_v = 1.25 * (FOV_DEGREES.to_radians() * 0.5).tan() * (1.0 + 1.0 / 160.0);
    let edges = [1280.0_f32 / 720.0, 858.0 / 482.0].map(|aspect| aspect * half_v);
    let (lo, hi) = (
        edges[0].min(edges[1]) - 0.002,
        edges[0].max(edges[1]) + 0.002,
    );
    MATCHED.iter().all(|&(at, wind)| {
        let (eye, pitch, yaw) = route(at);
        let level = super::ridge::BASIN_LEVEL_M;
        let mirror_eye = [eye[0], 2.0f32.mul_add(level, -eye[1]), eye[2]];
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        // The mirror looks along the reflected forward, with no roll.
        let forward = [sy * cp, -sp, -cy * cp];
        let lateral = [cy, 0.0, sy];
        // Only the part in front of the eye projects; toward the eye plane a box's tangent
        // grows without bound, so its corners in front bound the extremes.
        let range = |grow: f32| {
            let pad = wind_pad(wind) + grow;
            let [lo_c, hi_c] = rest;
            let lo_c = [lo_c[0] - pad, lo_c[1] - grow, lo_c[2] - pad];
            let hi_c = [hi_c[0] + pad, hi_c[1] + grow, hi_c[2] + pad];
            let mut range: Option<(f32, f32)> = None;
            for corner in 0..8_usize {
                let p: [f32; 3] = std::array::from_fn(|i| {
                    if corner >> i & 1 == 0 {
                        lo_c[i]
                    } else {
                        hi_c[i]
                    }
                });
                let d: [f32; 3] = std::array::from_fn(|i| p[i] - mirror_eye[i]);
                let depth = d[0].mul_add(forward[0], d[1].mul_add(forward[1], d[2] * forward[2]));
                if depth > 0.05 {
                    let t = d[0].mul_add(lateral[0], d[2] * lateral[2]) / depth;
                    range = Some(range.map_or((t, t), |(a, b)| (a.min(t), b.max(t))));
                }
            }
            range
        };
        let Some((out_min, out_max)) = range(BOX_SLACK_M) else {
            return true;
        };
        // An inner box behind the eye bounds nothing: the true extreme may lie anywhere out to
        // the outer box's.
        let (in_min, in_max) = range(-BOX_SLACK_M).unwrap_or((f32::INFINITY, f32::NEG_INFINITY));
        let sliver = |a: f32, b: f32| a.min(b) <= hi && a.max(b) >= lo;
        !(sliver(out_min, in_min) || sliver(-out_max, -in_max))
    })
}

/// Trees: needle geometry above 600 px, cutout sprays down to the impostor band (240–200 px).
pub(crate) const TREE_FULL_PX: f32 = 600.0;

/// Tier label of each banded geometry placement (by index in the config's meshes) and each
/// crown impostor batch (by index in the config's impostors), for the walk's report.
static TIERS: Mutex<Option<TierLabels>> = Mutex::new(None);

/// Tier labels by geometry placement index (`None` for an untiered placement) and by impostor
/// batch index.
type TierLabels = (Vec<Option<&'static str>>, Vec<&'static str>);

/// True if `mode` names the moving walk or one of its fixed poses.
pub(crate) fn is_mode(mode: &str) -> bool {
    pose_of_mode(mode).is_some()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "route seconds are bounded by the 25-second walk"
)]
fn smooth(t: f64) -> f32 {
    let t = t.clamp(0.0, 1.0) as f32;
    t * t * (3.0 - 2.0 * t)
}

fn wrap(yaw: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (yaw + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

fn ground(x: f32, z: f32) -> f32 {
    super::ridge::earth_height(x, z).unwrap_or(1.6)
}

/// The route's eye, pitch and yaw at `seconds`.
///
/// 0–1 s hold, 1–6 s walk 6 m toward the pond, 6–8 s hold on the bank, 8–12 s turn about through
/// the east, 12–14 s hold facing back, 14–19 s walk back to the start, 19–21 s hold, 21–24 s turn
/// on through the west to face the pond again, then hold.
pub(crate) fn route(seconds: f64) -> ([f32; 3], f32, f32) {
    let pi = std::f32::consts::PI;
    let s = seconds;
    let (along, turn) = if s < 6.0 {
        (LEG_M * smooth((s - 1.0) / 5.0), 0.0)
    } else if s < 12.0 {
        (LEG_M, pi * smooth((s - 8.0) / 4.0))
    } else if s < 21.0 {
        (LEG_M * (1.0 - smooth((s - 14.0) / 5.0)), pi)
    } else {
        (0.0, pi.mul_add(smooth((s - 21.0) / 3.0), pi))
    };
    let (sin, cos) = HEADING.sin_cos();
    let (x, z) = (START_XZ[0] + along * sin, START_XZ[1] - along * cos);
    let eye = [x, ground(x, z) + EYE_HEIGHT_M, z];
    // Look a little higher while turning, toward the crowns.
    let lift = 0.06 * (turn * 2.0).sin().abs();
    (eye, PITCH + lift, wrap(HEADING + turn))
}

/// The pose of a fixed arm `walk-<pose>`, or of the moving `walk` arm's opening.
pub(crate) fn pose_of_mode(mode: &str) -> Option<([f32; 3], f32, f32)> {
    if mode == "walk" {
        return Some(route(0.0));
    }
    let name = mode.strip_prefix("walk-")?;
    POSES
        .iter()
        .find(|(pose, _)| *pose == name)
        .map(|&(_, at)| route(at))
}

/// The render scale of a walk arm at `seconds`: `native` (100%), `half` (50%), or `step`, which
/// steps 100% -> 67% -> 50% -> 100% in the middle of the bank, back and start holds.
#[cfg(any(
    test,
    all(feature = "proving", any(target_os = "macos", target_arch = "wasm32"))
))]
pub(crate) fn render_scale(
    arm: &str,
    seconds: f64,
) -> Option<thrum_render::synthetic::RenderScale> {
    use thrum_render::synthetic::RenderScale::{Half, Native, Percent67};
    Some(match arm {
        "native" => Native,
        "step" if seconds < 7.0 || seconds >= 20.0 => Native,
        "step" if seconds < 13.0 => Percent67,
        "half" | "step" => Half,
        _ => return None,
    })
}

/// A stable plant ID for the `index`th plant of a species `tag`, distinct from the stand's.
fn plant_id(tag: u64, index: usize) -> u64 {
    let mut x = (tag << 40) ^ index as u64 ^ 0x5745_2020_0000_0000;
    x = (x ^ (x >> 31)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x ^ (x >> 29)
}

/// A uniform value in `[0, 1)` from an integer seed.
#[expect(
    clippy::cast_precision_loss,
    reason = "24 hashed bits fit an f32 mantissa exactly"
)]
fn unit(seed: u64) -> f32 {
    let mut x = seed.wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^= x >> 32;
    x = x.wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^= x >> 32;
    (x >> 40) as f32 / 16_777_216.0
}

/// A jittered grid of plants over `[x0, x1] x [z0, z1]` on dry ground.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "small positive grid counts over a bounded patch"
)]
fn scatter(
    tag: u64,
    [x0, x1, z0, z1]: [f32; 4],
    spacing: f32,
    scale: [f32; 2],
    boxes: &[[[f32; 3]; 2]],
) -> Vec<FoliageInstance> {
    let (nx, nz) = (
        ((x1 - x0) / spacing) as usize,
        ((z1 - z0) / spacing) as usize,
    );
    let mut plants = Vec::new();
    for iz in 0..nz {
        for ix in 0..nx {
            let index = iz * nx + ix;
            let seed = plant_id(tag, index);
            let x = (ix as f32 + unit(seed)).mul_add(spacing, x0);
            let z = (iz as f32 + unit(seed ^ 0xA5)).mul_add(spacing, z0);
            let Some(y) = super::ridge::earth_height(x, z) else {
                continue;
            };
            // Keep the pond open, with a little dry margin; low ground outside the basin's bed
            // stays dry land.
            let in_bed = (18.0..=51.75).contains(&x) && (-32.25..=-2.25).contains(&z);
            if in_bed && y < super::ridge::BASIN_LEVEL_M + 0.06 {
                continue;
            }
            let plant = FoliageInstance {
                id: seed,
                root: [x, y, z],
                scale: (scale[1] - scale[0]).mul_add(unit(seed ^ 0x5C), scale[0]),
                yaw_degrees: 360.0 * unit(seed ^ 0x3F),
            };
            if boxes
                .iter()
                .all(|&local| clear_of_mirror_border(placed_box(&plant, local)))
            {
                plants.push(plant);
            }
        }
    }
    plants
}

fn material(base_colour: [f32; 4]) -> CookedMaterial {
    CookedMaterial {
        base_colour,
        roughness: 0.86,
        ..CookedMaterial::default()
    }
}

fn banded(
    mesh: &str,
    texture: &str,
    mask: &str,
    colour: [f32; 4],
    wind: [f32; 2],
    band: FoliageDetailBand,
    plants: &[FoliageInstance],
) -> impl Iterator<Item = MeshPlacement> {
    let (mesh, texture, mask) = (mesh.to_owned(), texture.to_owned(), mask.to_owned());
    cells(plants).into_values().map(move |instances| {
        MeshPlacement::new(mesh.clone(), texture.clone())
            .material(material(colour))
            .foliage(FoliageBatch {
                wind_mask: mask.clone(),
                wind,
                cutout: false,
                instances,
            })
            .foliage_detail(band)
    })
}

/// Plants grouped by 8 m ground cell, so the main view stages only the cells it sees.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded patch coordinates in small signed metre cells"
)]
fn cells(
    plants: &[FoliageInstance],
) -> std::collections::BTreeMap<(i32, i32), Vec<FoliageInstance>> {
    let mut cells = std::collections::BTreeMap::<_, Vec<_>>::new();
    for plant in plants {
        let [x, _, z] = plant.root;
        let cell = ((x / 8.0).floor() as i32, (z / 8.0).floor() as i32);
        cells.entry(cell).or_default().push(*plant);
    }
    cells
}

/// Add the walk's banded tufts and two-tier shrubs, on the bank and round the pond.
pub(crate) fn populate(draws: &mut Vec<MeshPlacement>, wind: [f32; 2]) {
    let tufts = scatter(1, [12.0, 48.0, -30.0, 12.0], 0.4, [0.42, 0.58], TUFT_BOXES);
    let shrubs = scatter(2, [8.0, 50.0, -30.0, 12.0], 2.3, [0.85, 1.3], SHRUB_BOXES);
    draws.extend(banded(
        "meshes/grass",
        "textures/needles",
        "textures/wind",
        [1.42, 1.28, 0.72, 1.0],
        wind,
        TUFT_BAND,
        &tufts,
    ));
    draws.extend(banded(
        "meshes/woodland-fern",
        "textures/woodland-fern",
        "textures/woodland-fern-wind",
        [1.0; 4],
        wind,
        SHRUB_FULL,
        &shrubs,
    ));
    draws.extend(banded(
        "meshes/fern",
        "textures/needles",
        "textures/wind",
        [1.28, 1.50, 0.81, 1.0],
        wind,
        SHRUB_REDUCED,
        &shrubs,
    ));
}

/// Record which tier each banded placement and impostor batch of the walk draws.
pub(crate) fn register(draws: &[MeshPlacement], impostors: &[CrownImpostorBatch]) {
    let geometry = draws
        .iter()
        .enumerate()
        .map(|(index, placement)| {
            let next = draws.get(index + 1).map_or("", |next| next.mesh.as_str());
            match placement.mesh.as_str() {
                "meshes/grass" => Some("tuft"),
                "meshes/woodland-fern" => Some("shrub-full"),
                "meshes/fern" => Some("shrub-reduced"),
                mesh if mesh.ends_with("-geometry") => Some("tree-full"),
                mesh if mesh.ends_with("-cutout") => Some("tree-reduced"),
                mesh if mesh.ends_with("-wood") && next.ends_with("-geometry") => Some("tree-full"),
                mesh if mesh.ends_with("-wood") && next.ends_with("-cutout") => {
                    Some("tree-reduced")
                }
                _ => None,
            }
        })
        .collect();
    let crowns = impostors
        .iter()
        .map(|batch| {
            if batch.casts_shadows {
                "tree-impostor"
            } else {
                "far-canopy"
            }
        })
        .collect();
    if let Ok(mut tiers) = TIERS.lock() {
        *tiers = Some((geometry, crowns));
    }
}

/// Staged instances of each walk tier in the last submitted frame, or `None` outside the walk.
#[cfg(feature = "proving")]
pub(crate) fn summary(draws: &thrum_asset_gpu::FoliageDraws) -> Option<serde_json::Value> {
    let tiers = TIERS.lock().ok()?;
    let (geometry, crowns) = tiers.as_ref()?;
    let mut out = serde_json::Map::new();
    for batch in &draws.batches {
        let label = if batch.impostor {
            crowns.get(batch.source).copied()
        } else {
            geometry.get(batch.source).copied().flatten()
        };
        let Some(label) = label else { continue };
        let entry = out.entry(label).or_insert_with(
            || serde_json::json!({"main": 0, "sun": 0, "mirror": 0, "fading": 0, "drops": 0}),
        );
        for (key, value) in [
            ("main", batch.main),
            ("sun", batch.sun_casters),
            ("mirror", batch.secondary),
            ("fading", batch.terminal_fading),
            ("drops", batch.whole_drops),
            ("double_sun", batch.sun_double_casts),
        ] {
            entry[key] = (entry[key].as_u64().unwrap_or(0) + value).into();
        }
    }
    Some(serde_json::json!({
        "tiers": out,
        "whole_drops": draws.whole_drops,
        "sun_double_casts": draws.sun_double_casts,
        "terminal_fading": draws.terminal_fading,
        "transition_overlap": draws.transition_overlap,
        "reference_height_px": draws.reference_height_px,
        "instances": draws.instances,
        "impostor_instances": draws.impostor_instances,
        "sun_casters": draws.sun_casters,
        "mirror_instances": draws.secondary_views.iter().map(|v| v.instances).sum::<u64>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_holds_still_where_its_render_scale_steps_and_stays_on_dry_ground() {
        for (name, at) in POSES {
            assert_eq!(pose_of_mode(&format!("walk-{name}")), Some(route(at)));
        }
        // Every step of the stepped arm lands inside a hold: the pose is the same either side.
        for step in [7.0, 13.0, 20.0] {
            assert_eq!(route(step - 0.4), route(step + 0.4), "{step}");
            assert_ne!(
                render_scale("step", step - 0.01),
                render_scale("step", step + 0.01)
            );
        }
        assert_eq!(route(0.0).0, route(ROUTE_SECONDS).0);
        for k in 0..=250_u32 {
            let (eye, pitch, yaw) = route(f64::from(k) / 10.0);
            assert!(eye.iter().all(|v| v.is_finite()));
            assert!(pitch.abs() < 0.3 && yaw.abs() <= std::f32::consts::PI);
            assert!(eye[1] > super::super::ridge::BASIN_LEVEL_M + 1.0);
        }
        let tufts = scatter(1, [12.0, 48.0, -30.0, 12.0], 0.4, [0.42, 0.58], TUFT_BOXES);
        let shrubs = scatter(2, [8.0, 50.0, -30.0, 12.0], 2.3, [0.85, 1.3], SHRUB_BOXES);
        assert!(
            tufts.len() > 3000 && shrubs.len() > 180,
            "{} {}",
            tufts.len(),
            shrubs.len()
        );
        let mut ids: Vec<_> = tufts.iter().chain(&shrubs).map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), tufts.len() + shrubs.len());
    }
}
