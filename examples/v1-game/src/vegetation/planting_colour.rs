//! VEGETATION WP13 proving ground: plants that share a batch and keep their own colours.
//!
//! Two callers of [`CookedConfig::set_foliage_colours`]: [`mixed_age_stand`] and [`shaded_grove`]
//! colour the WP2 stand's trees and ground cover in its `-coloured` modes.
//!
//! `colour-swap-<frame>-<arm>` holds rows of spruces across the basin, three neighbours to a
//! batch. The `near` frame draws them as full needles, reduced needles and cutout sprays, and the
//! `far` frame as an overlap of cutout and impostor, then as impostors alone. The arms:
//! - `assigned`: the left neighbour wears [`RUST`], the middle one [`MOSS`], the right one none
//! - `swapped`: the left and middle colours change places
//! - `white`, `rust`, `moss`: every plant takes one colour from its material's factor
//! - `hook-` before any of them: the same under a hook that replaces the plants' base colour; the
//!   uniform arms put the colour in the hook

use std::collections::BTreeMap;
use std::sync::Arc;

use thrum_asset::Profile;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, CookedSource, CrownImpostorBatch,
    FoliageBatch, FoliageDetailBand, FoliageInstance, FoliageWind, MaterialHook, MeshPlacement,
};

use super::ridge::{PreparedRidge, build_basin_water, earth_height, load_crown_table};
use crate::SceneCamera;

type Colour = [f32; 3];

const WHITE: Colour = [1.0; 3];
const RUST: Colour = [1.0, 0.36, 0.14];
const MOSS: Colour = [0.24, 0.52, 0.16];
/// The base colour the hook replaces the material's with.
const HOOK_BASE: Colour = [0.80, 0.72, 0.62];

const EYE: [f32; 3] = [36.0, 2.75, -18.8];
const TARGET: [f32; 3] = [36.0, 1.95, -7.5];
const FOV_DEGREES: f32 = 54.0;
const SCALE: f32 = 0.35;

/// Position-independent pseudo-random fraction in `[0, 1)` from a planting's identity.
fn fraction(id: u64, salt: u64) -> f32 {
    let mut h = (id ^ salt).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 32;
    h = h.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^= h >> 32;
    #[expect(clippy::cast_precision_loss, reason = "sixteen bits")]
    let value = (h & 0xffff) as f32 / 65_536.0;
    value
}

fn mix(a: Colour, b: Colour, t: f32) -> Colour {
    std::array::from_fn(|c| (b[c] - a[c]).mul_add(t, a[c]).clamp(0.0, 1.0))
}

/// A mixed-age stand: young trees bright and yellow-green, old ones dark and blue-green, and a few
/// drying to straw.
fn mixed_age_stand(trees: &BTreeMap<u64, FoliageInstance>) -> Vec<(u64, Colour)> {
    const YOUNG: Colour = [1.0, 0.96, 0.50];
    const OLD: Colour = [0.36, 0.50, 0.50];
    const DRY: Colour = [1.0, 0.78, 0.46];
    trees
        .values()
        .map(|tree| {
            let age = 0.6f32.mul_add(
                fraction(tree.id, 1),
                0.4 * ((tree.scale - 0.8) / 0.5).clamp(0.0, 1.0),
            );
            let colour = if fraction(tree.id, 2) < 0.08 {
                DRY
            } else {
                mix(YOUNG, OLD, age)
            };
            (tree.id, colour)
        })
        .collect()
}

/// A shaded grove: ground cover deepens under the canopy, by how near the closest tree stands.
fn shaded_grove(
    cover: &[FoliageInstance],
    trees: &BTreeMap<u64, FoliageInstance>,
) -> Vec<(u64, Colour)> {
    const OPEN: Colour = [1.0, 0.96, 0.80];
    const SHADE: Colour = [0.46, 0.62, 0.50];
    cover
        .iter()
        .map(|plant| {
            let nearest = trees
                .values()
                .map(|tree| (tree.root[0] - plant.root[0]).hypot(tree.root[2] - plant.root[2]))
                .fold(f32::INFINITY, f32::min);
            let open = 0.25f32.mul_add(fraction(plant.id, 3) - 0.5, (nearest - 1.0) / 4.0);
            (plant.id, mix(SHADE, OPEN, open.clamp(0.0, 1.0)))
        })
        .collect()
}

/// Colour the WP2 stand: every tree has a crown impostor, and `cover` is its ground cover.
pub(crate) fn colour_stand(
    config: &mut CookedConfig,
    cover: &[FoliageInstance],
) -> Result<(), String> {
    let trees: BTreeMap<_, _> = config
        .crown_impostors
        .iter()
        .flat_map(|batch| &batch.instances)
        .map(|plant| (plant.id, *plant))
        .collect();
    config
        .set_foliage_colours(mixed_age_stand(&trees))
        .and_then(|()| config.set_foliage_colours(shaded_grove(cover, &trees)))
        .map_err(|error| error.to_string())
}

/// The factor a uniform arm multiplies in, at the eight bits an instance colour keeps.
fn quantized(colour: Colour) -> Colour {
    colour.map(|channel| (channel * 255.0).round() / 255.0)
}

/// The uniform colour an arm gives every plant, or `None` where instances carry their own.
fn uniform(arm: &str) -> Option<Colour> {
    match arm {
        "white" => Some(WHITE),
        "rust" => Some(RUST),
        "moss" => Some(MOSS),
        _ => None,
    }
}

/// `(near, hooked, arm)` of a `colour-swap-` mode.
fn parse(mode: &str) -> Option<(bool, bool, &str)> {
    let rest = mode.strip_prefix("colour-swap-")?;
    let (near, arm) = match rest.strip_prefix("near-") {
        Some(arm) => (true, arm),
        None => (false, rest.strip_prefix("far-")?),
    };
    let (hooked, arm) = match arm.strip_prefix("hook-") {
        Some(arm) => (true, arm),
        None => (false, arm),
    };
    let known = matches!(arm, "assigned" | "swapped") || uniform(arm).is_some();
    known.then_some((near, hooked, arm))
}

pub(crate) fn is_mode(mode: &str) -> bool {
    parse(mode).is_some()
}

fn material(colour: Colour) -> CookedMaterial {
    CookedMaterial {
        base_colour: [colour[0], colour[1], colour[2], 1.0],
        roughness: 0.84,
        ..CookedMaterial::default()
    }
}

/// Three neighbours of row group `group`, `spacing` metres apart along the bank.
fn neighbours(group: usize, groups: usize, spacing: f32) -> Result<Vec<FoliageInstance>, String> {
    (0..3_usize)
        .map(|slot| {
            let index = 3 * group + slot;
            #[expect(clippy::cast_precision_loss, reason = "a handful of plants")]
            let offset = index as f32 - 0.5 * (3 * groups - 1) as f32;
            // The camera looks along +Z, so screen left is +X.
            let x = offset.mul_add(-spacing, TARGET[0]);
            let y = earth_height(x, TARGET[2]).ok_or("colour row leaves the earth")?;
            Ok(FoliageInstance {
                id: 0x13_0000 + index as u64,
                root: [x, y, TARGET[2]],
                scale: SCALE,
                yaw_degrees: 0.0,
            })
        })
        .collect()
}

/// The hook that replaces the base colour, with a uniform arm's colour multiplied in.
fn hook(arm: &str) -> MaterialHook {
    let tint = quantized(uniform(arm).unwrap_or(WHITE));
    let [r, g, b]: Colour = std::array::from_fn(|c| HOOK_BASE[c] * tint[c]);
    MaterialHook {
        name: "wp13/replace-base.wgsl".into(),
        source: format!(
            "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {{
    // The earth is rougher than any plant and keeps its own colour.
    if surface.roughness > 0.9 {{ return surface; }}
    var out = surface;
    out.base_colour = vec4({r:?}, {g:?}, {b:?}, surface.base_colour.a);
    return out;
}}"
        ),
    }
}

/// Build a `colour-swap-` arm.
pub(crate) fn prepare(
    source: CookedSource,
    mode: &str,
    wind: [f32; 2],
) -> Result<PreparedRidge, String> {
    let (near, hooked, arm) = parse(mode).ok_or("unknown colour swap mode")?;
    let table = load_crown_table("close-spruce")?;
    // A hooked uniform arm carries its colour in the hook, so its materials stay white.
    let factor = quantized(uniform(arm).filter(|_| !hooked).unwrap_or(WHITE));
    let mut draws = vec![
        MeshPlacement::new("meshes/earth", "textures/forest-floor").material(CookedMaterial {
            roughness: 0.93,
            ..material(WHITE)
        }),
    ];
    let mut push = |part: &str, texture: &str, cutout, plants: &[FoliageInstance], band| {
        for (mesh, texture, mask, cutout) in [
            (
                "close-spruce-wood".to_owned(),
                "crown-bark".to_owned(),
                "crown-wood-wind".to_owned(),
                false,
            ),
            (
                format!("close-spruce-{part}"),
                format!("close-spruce-{texture}"),
                format!("close-spruce-{texture}-wind"),
                cutout,
            ),
        ] {
            draws.push(
                MeshPlacement::new(format!("meshes/{mesh}"), format!("textures/{texture}"))
                    .material(material(factor))
                    .foliage(FoliageBatch {
                        wind_mask: format!("textures/{mask}"),
                        wind,
                        cutout,
                        instances: plants.to_vec(),
                    })
                    .foliage_detail(band),
            );
        }
    };
    let band = |min_proj_px| FoliageDetailBand {
        min_proj_px,
        max_proj_px: f32::INFINITY,
        hysteresis_px: 0.0,
        crown_height_m: table.crown_height_m(),
        crown_pivot_y_m: table.pivot_m[1],
    };
    let mut impostors = Vec::new();
    let mut impostor = |plants: &[FoliageInstance], transition: (f32, f32), max_proj_px| {
        impostors.push(CrownImpostorBatch {
            species: "close-spruce".into(),
            colour_atlas: "textures/close-spruce-views".into(),
            data_atlas: "textures/close-spruce-view-data".into(),
            view_table: Arc::clone(&table),
            instances: plants.to_vec(),
            max_proj_px,
            hysteresis_px: 0.0,
            transition_band_px: transition,
            colour_factor: material(factor).base_colour,
            roughness: 0.84,
            wind,
            casts_shadows: true,
        });
    };
    let groups = if near {
        let groups = [0, 1, 2].map(|group| neighbours(group, 3, 1.95));
        let [full, reduced, cutout] = groups;
        let (full, reduced, cutout) = (full?, reduced?, cutout?);
        push("geometry", "geometry", false, &full, band(0.0));
        push("reduced", "geometry", false, &reduced, band(0.0));
        push("cutout", "cutout", true, &cutout, band(0.0));
        vec![full, reduced, cutout]
    } else {
        let (overlap, far) = (neighbours(0, 2, 2.6)?, neighbours(1, 2, 2.6)?);
        // Centre the crossover on the row's projected size, so both sides cover about half.
        let distance = TARGET[2] - EYE[2];
        let px = table.crown_height_m() * SCALE * 0.5 * 720.0
            / (distance * (0.5 * FOV_DEGREES).to_radians().tan());
        let transition = (0.7 * px, 1.3 * px);
        push("cutout", "cutout", true, &overlap, band(transition.0));
        impostor(&overlap, transition, transition.1);
        impostor(&far, (0.0, 0.0), 10_000.0);
        vec![overlap, far]
    };

    let mut config = CookedConfig::new(source, draws);
    config.draw_path = CookedDrawPath::Direct;
    let live_wind = FoliageWind::new(wind);
    config.foliage_wind = Some(live_wind.clone());
    config.crown_impostors = impostors;
    config.texture_preference = Some(vec![Profile::Portable]);
    let (left, middle) = match arm {
        "assigned" => (RUST, MOSS),
        "swapped" => (MOSS, RUST),
        _ => (WHITE, WHITE),
    };
    if uniform(arm).is_none() {
        config
            .set_foliage_colours(
                groups
                    .iter()
                    .flat_map(|plants| [(plants[0].id, left), (plants[1].id, middle)]),
            )
            .map_err(|error| error.to_string())?;
    }
    let camera = SceneCamera::perspective(EYE, TARGET, FOV_DEGREES.to_radians(), 0.15, 6000.0)?;
    let assets = CookedAssets::new(config).map_err(|error| error.to_string())?;
    let material = hooked.then(|| {
        let reload = assets.material();
        reload.request(hook(arm));
        reload
    });
    Ok(PreparedRidge {
        camera,
        assets,
        wind: live_wind,
        water: Some(build_basin_water()?),
        material,
    })
}
