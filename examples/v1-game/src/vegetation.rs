//! The WP1 walking-height and WP2 bank-to-ridge proving grounds, shared by the V1 native and browser hosts.

pub(crate) mod batch_material;
pub(crate) mod canopy;
pub(crate) mod ground_kit;
pub(crate) mod planting_colour;
pub(crate) mod ridge;
pub(crate) mod staging_forest;
pub(crate) mod two_sided;
pub(crate) mod walk;

use thrum_asset::Profile;
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, CookedSource, FoliageBatch,
    FoliageInstance, MeshPlacement,
};

use crate::SceneCamera;

const PLANTINGS: &str = include_str!("../assets/vegetation/plantings.json");

type Plant = ([f32; 3], f32, f32);

#[derive(serde::Deserialize)]
struct Plantings {
    trees: Vec<Plant>,
    ferns: Vec<Plant>,
    grass: Vec<Plant>,
    rocks: Vec<Plant>,
    walking_crowns: WalkingCrowns,
}

#[derive(serde::Deserialize)]
struct WalkingCrowns {
    close_spruce: usize,
    shoulder_fir: usize,
    spruce_companions: Vec<usize>,
}

pub(crate) fn prepare(
    source: CookedSource,
    mode: &str,
    wind: &str,
) -> Result<(SceneCamera, CookedAssets), String> {
    // VEGETATION WP9: the stand's generated plants round the white two-sided card row.
    let (mode, two_sided) = mode
        .strip_prefix("two-sided-")
        .map_or((mode, false), |mode| (mode, true));
    let (mode, coverage) = mode
        .strip_suffix("-coverage")
        .map_or((mode, false), |mode| (mode, true));
    let wind = match wind {
        "still" => [0.0, 0.0],
        "crosswind" => [9.5, 2.5],
        _ => return Err("vegetation wind must be still or crosswind".into()),
    };
    let cutout = match mode {
        "cutout" => true,
        "off" if !two_sided => true,
        "geometry" => false,
        _ => return Err("vegetation path must be cutout, geometry or off".into()),
    };
    let plants: Plantings = serde_json::from_str(PLANTINGS).map_err(|error| error.to_string())?;
    let WalkingCrowns {
        close_spruce,
        shoulder_fir,
        spruce_companions,
    } = plants.walking_crowns;
    let mut crown_indices = std::collections::BTreeSet::new();
    for index in [close_spruce, shoulder_fir]
        .into_iter()
        .chain(spruce_companions.iter().copied())
    {
        if index >= plants.trees.len() || !crown_indices.insert(index) {
            return Err("invalid or duplicate walking crown planting".into());
        }
    }
    // The card row's store has no walking crowns; its specimens are the generated conifer.
    if two_sided {
        crown_indices.clear();
    }
    let spruce = plants.trees[close_spruce];
    let shoulder = plants.trees[shoulder_fir];
    let companions: Vec<_> = spruce_companions
        .into_iter()
        .map(|index| plants.trees[index])
        .collect();
    let (rear_trees, trees): (Vec<_>, Vec<_>) = plants
        .trees
        .into_iter()
        .enumerate()
        .filter_map(|(index, plant)| (!crown_indices.contains(&index)).then_some(plant))
        .partition(|(root, _, _)| root[0] < -22.0);
    let material = |base_colour, roughness| CookedMaterial {
        base_colour,
        roughness,
        ..CookedMaterial::default()
    };
    let mut draws = vec![
        MeshPlacement::new("meshes/earth", "textures/forest-floor")
            .material(material([1., 1., 1., 1.], 0.93)),
    ];
    draws.extend(plants.rocks.into_iter().map(|(root, scale, yaw)| {
        MeshPlacement::new("meshes/granite", "textures/granite")
            .scale(scale)
            .yaw_degrees(yaw)
            .at(root)
            .material(material([1., 1., 1., 1.], 0.94))
    }));
    if two_sided {
        draws.extend(two_sided::cards(cutout));
    }
    if mode != "off" {
        if !two_sided {
            draws.extend(crown_draws(
                "close-spruce",
                &[spruce],
                wind,
                cutout,
                [1.; 4],
            ));
            draws.extend(crown_draws(
                "shoulder-fir",
                &[shoulder],
                wind,
                cutout,
                [1.; 4],
            ));
            draws.extend(crown_draws(
                "close-spruce",
                &companions,
                wind,
                cutout,
                [0.95, 0.97, 0.91, 1.],
            ));
        }
        let (tree_mesh, tree_texture, tree_mask) = if cutout {
            ("conifer-sprays", "spray", "cutout-wind")
        } else {
            ("conifer-needles", "needles", "wind")
        };
        for (mesh, texture, mask, alpha, plants, colour) in [
            (
                "conifer-wood",
                "bark",
                "wind",
                false,
                &trees,
                [1., 1., 1., 1.],
            ),
            (
                tree_mesh,
                tree_texture,
                tree_mask,
                cutout,
                &trees,
                [1., 1., 1., 1.],
            ),
            ("conifer-wood", "bark", "wind", false, &rear_trees, [1.; 4]),
            (
                tree_mesh,
                tree_texture,
                tree_mask,
                cutout,
                &rear_trees,
                [1.53, 1.62, 1.73, 1.],
            ),
            (
                "fern",
                "needles",
                "wind",
                false,
                &plants.ferns,
                [1.28, 1.50, 0.81, 1.],
            ),
            (
                "grass",
                "needles",
                "wind",
                false,
                &plants.grass,
                [1.51, 1.33, 0.71, 1.],
            ),
        ] {
            // Fixed cells limit the main-view work without reallocating instance streams. Root
            // identity and the wind phase do not depend on which cell is visible this frame.
            let cells = cells(plants);
            for instances in cells.into_values() {
                draws.push(
                    MeshPlacement::new(format!("meshes/{mesh}"), format!("textures/{texture}"))
                        .material(material(colour, 0.84))
                        .foliage(FoliageBatch {
                            wind_mask: format!("textures/{mask}"),
                            wind,
                            cutout: alpha,
                            instances,
                        }),
                );
            }
        }
    }
    let mut config = CookedConfig::new(source, draws);
    config.draw_path = CookedDrawPath::Direct;
    if coverage {
        config.observe_foliage_coverage();
    }
    // Keep the paired mask bit-exact and make the representation comparison about geometry
    // and alpha, not about which compression family the two device recipes happened to pick.
    config.texture_preference = Some(vec![Profile::Portable]);
    let (eye, pitch, yaw) = if two_sided {
        two_sided::route("white-orbit", 0.0).ok_or("missing white orbit")?
    } else {
        orbit(3.9)
    };
    let forward = [
        pitch.cos() * yaw.sin(),
        pitch.sin(),
        -pitch.cos() * yaw.cos(),
    ];
    let camera = SceneCamera::perspective(
        eye,
        std::array::from_fn(|axis| eye[axis] + 8.0 * forward[axis]),
        58_f32.to_radians(),
        0.12,
        180.0,
    )?;
    let cooked = CookedAssets::new(config).map_err(|error| error.to_string())?;
    Ok((camera, cooked))
}

fn crown_draws<'a>(
    crown: &'a str,
    plants: &[Plant],
    wind: [f32; 2],
    cutout: bool,
    colour_factor: [f32; 4],
) -> impl Iterator<Item = MeshPlacement> + 'a {
    let foliage = if cutout { "cutout" } else { "geometry" };
    let parts = [
        (
            "wood",
            "crown-bark".to_string(),
            "crown-wood-wind".to_string(),
            false,
            [1.; 4],
        ),
        (
            foliage,
            format!("{crown}-{foliage}"),
            format!("{crown}-{foliage}-wind"),
            cutout,
            colour_factor,
        ),
    ];
    cells(plants).into_values().flat_map(move |instances| {
        parts
            .clone()
            .into_iter()
            .map(move |(part, colour, mask, alpha, base_colour)| {
                MeshPlacement::new(
                    format!("meshes/{crown}-{part}"),
                    format!("textures/{colour}"),
                )
                .material(CookedMaterial {
                    base_colour,
                    roughness: 0.84,
                    ..CookedMaterial::default()
                })
                .foliage(FoliageBatch {
                    wind_mask: format!("textures/{mask}"),
                    wind,
                    cutout: alpha,
                    instances: instances.clone(),
                })
            })
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "checked fixture coordinates are in small signed metre cells"
)]
fn cells(plants: &[Plant]) -> std::collections::BTreeMap<(i32, i32), Vec<FoliageInstance>> {
    let mut cells = std::collections::BTreeMap::<_, Vec<_>>::new();
    for &(root, scale, yaw_degrees) in plants {
        let [x, _, z] = root;
        let cell = ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32);
        let id = (u64::from(x.to_bits()) << 32) | u64::from(z.to_bits());
        cells.entry(cell).or_default().push(FoliageInstance {
            id,
            root,
            scale,
            yaw_degrees,
        });
    }
    cells
}

/// Walking-height path, led round one side of the specimen and into the ferns, then
/// looking back at the trunk and long cast shadows instead of rotating in place.
pub(crate) fn orbit(seconds: f64) -> ([f32; 3], f32, f32) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "taking elapsed phase only within [0,1]"
    )]
    let t = ((seconds - 1.0) / 5.4).clamp(0.0, 1.0) as f32;
    let eased = t * t * (3.0 - 2.0 * t);
    let angle = (2.12_f32).mul_add(eased, 0.10);
    let radius = 9.0 - 1.45 * eased;
    let (sin, cos) = angle.sin_cos();
    let eye = [
        radius * sin,
        3.27 + 0.24 * eased,
        (-4.8_f32).mul_add(1.0, radius * cos),
    ];
    // Look past the close spruce as the walk ends so the shoulder fir stays in
    // the held frame. The fixed comparison at 3.9 s keeps its original camera.
    let toward_shoulder = ((t - 0.55) / 0.45).clamp(0.0, 1.0);
    let look = toward_shoulder * toward_shoulder * (3.0 - 2.0 * toward_shoulder);
    let yaw = (-eye[0]).atan2(eye[2] + 4.8) + 0.59 * look;
    let pitch = (1.81 - 1.85 * eased).atan2(radius);
    (eye, pitch, yaw)
}

#[cfg(feature = "proving")]
pub(crate) fn report_with_extras(
    stats: &thrum_asset_gpu::CookedStats,
    eye: Option<[f32; 3]>,
    orientation: [f32; 2],
    water: Option<&std::sync::Arc<std::sync::Mutex<thrum_water::WaterReport>>>,
    wind: Option<&thrum_asset_gpu::FoliageWind>,
) -> serde_json::Value {
    let submitted_mirrors = water.and_then(|report| {
        let guard = report.lock().ok()?;
        let mirrors = guard.submitted_mirrors?;
        Some(
            mirrors
                .iter()
                .enumerate()
                .map(|(slot, entry)| {
                    entry.map(|draw| {
                        serde_json::json!({
                            "slot": slot,
                            "level": draw.level,
                            "extent": draw.extent,
                        })
                    })
                })
                .collect::<Vec<_>>(),
        )
    });
    serde_json::json!({
        "drawn": stats.drawn,
        "plantings_blake3": thrum_asset::ContentHash::of(PLANTINGS.as_bytes()).to_hex(),
        "crown_representation": stats.foliage_draws.as_ref().and_then(|draws| {
            if draws.forward > 0 || draws.impostor_draws > 0 {
                Some(if draws.impostor_draws > 0 && draws.forward == 0 {
                    "impostor"
                } else if draws.cutout > 0 {
                    "cutout"
                } else {
                    "geometry"
                })
            } else {
                None
            }
        }),
        "camera": {"eye": eye, "orientation": orientation},
        "cooked_root": stats.drawn_manifest_hash.map(|hash| hash.to_string()),
        "draw_path": format!("{:?}", stats.draw_path),
        "errors": stats.errors,
        "wind": wind.map(thrum_asset_gpu::FoliageWind::get),
        "submitted_mirrors": submitted_mirrors,
        "draws": stats.foliage_draws.as_ref().map(|draws| serde_json::json!({
            "forward": draws.forward,
            "cutout": draws.cutout,
            "caster": draws.sun,
            "instances": draws.instances,
            "triangles": draws.triangles,
            "cells_visible": draws.cells_visible,
            "impostor_draws": draws.impostor_draws,
            "impostor_instances": draws.impostor_instances,
            "impostor_sun": draws.impostor_sun,
            "sun_casters": draws.sun_casters,
            "transition_overlap": draws.transition_overlap,
            "terminal_fading": draws.terminal_fading,
            "whole_drops": draws.whole_drops,
            "reference_height_px": draws.reference_height_px,
            "resident_atlas_bytes": draws.resident_atlas_bytes,
            "secondary_views": draws.secondary_views.iter().map(|v| serde_json::json!({
                "slot": v.slot,
                "cells": v.cells,
                "instances": v.instances,
                "geometry_draws": v.geometry_draws,
                "impostor_draws": v.impostor_draws,
                "transition_overlap": v.transition_overlap,
            })).collect::<Vec<_>>(),
            "staging": staging_json(draws.staging),
        })),
        "walk": stats.foliage_draws.as_ref().and_then(walk::summary),
        "coverage": stats.foliage_coverage.map(|coverage| serde_json::json!({
            "extent": coverage.extent, "unique_pixels": coverage.covered_pixels,
            "raster_fragments": coverage.candidate_fragments, "shaded_fragments": coverage.covered_fragments,
        })),
    })
}

#[cfg(feature = "proving")]
fn staging_json(s: thrum_asset_gpu::FoliageStagingStats) -> serde_json::Value {
    serde_json::json!({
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
        "bind_cpu_ns": s.bind_cpu_ns,
        "prepared_bytes": s.prepared_bytes,
        "colour_bytes": s.colour_bytes,
        "index_bytes": s.index_bytes,
        "peak_scratch_bytes": s.peak_scratch_bytes,
        "gpu_instance_buffer_bytes": s.gpu_instance_buffer_bytes,
    })
}
