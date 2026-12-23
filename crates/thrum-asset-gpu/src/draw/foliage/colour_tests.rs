//! Device-free tests for VEGETATION WP13: a planting's colour follows its ID through ordering,
//! culling, both representations, every view and a rebind, in lanes the instances already had.

use std::sync::Arc;

use glam::Vec3;
use thrum_render::contribution::material_hook_point;
use wgpu::naga;

use crate::FoliageStagingStats;
use crate::foliage::{
    DetailThresholds, FOLIAGE_REFERENCE_HEIGHT_PX, FoliageDetailBand, FoliageInstance,
    PlantColours, RadialView, WHITE, foliage_cull_volume,
};

use super::impostor::{ImpostorInstanceGpu, impostor_rest_box};
use super::select::{StageView, TierFrame};
use super::spatial::PreparedPlant;
use super::stage_state::{GeometryStageState, ImpostorStageState};
use super::staging_tests::{EXTENT, camera_vp, plant_box, test_crown_table};
use super::tier_fixture::{Ladder, geometry, impostor};
use super::{BATCH_MATERIAL, Instance, forward_source};

/// One staged plant: its root's X, its instance colour and its phase bits.
type Staged = (f32, u32, u32);

/// What one frame staged: geometry in the main view, its mirror, then the impostors' main,
/// mirror and Sun lists.
#[derive(Debug, PartialEq)]
struct Lists([Vec<Staged>; 5]);

fn plants() -> Vec<FoliageInstance> {
    // The first plant stands outside the view, so culling it shifts every later one's slot. The
    // next two stand in the crossover and the rest beyond it.
    [
        (11, -90.0, -20.0),
        (12, -3.0, -16.0),
        (13, 3.0, -16.0),
        (14, -4.0, -46.0),
        (15, 4.0, -46.0),
        (16, -9.0, -90.0),
        (17, 9.0, -90.0),
    ]
    .map(|(id, x, z)| FoliageInstance {
        id,
        root: [x, 0.0, z],
        scale: 1.0,
        yaw_degrees: 0.0,
    })
    .into()
}

/// Stage `plants` twice from one eye and return the first frame's lists, requiring the second
/// settled frame to write nothing.
fn stage(plants: &[FoliageInstance], colours: &PlantColours) -> Lists {
    let table = test_crown_table();
    let thresholds = DetailThresholds {
        full_px: 220.0,
        transition_high_px: 180.0,
        transition_low_px: 110.0,
        hysteresis_px: 6.0,
    };
    let (crown_m, pivot_m) = (table.crown_height_m(), table.pivot_m[1]);
    let band = FoliageDetailBand {
        min_proj_px: thresholds.transition_low_px,
        max_proj_px: f32::INFINITY,
        hysteresis_px: thresholds.hysteresis_px,
        crown_height_m: crown_m,
        crown_pivot_y_m: pivot_m,
    };
    let ladder = Ladder::new(&[
        (plants, geometry(band)),
        (plants, impostor(thresholds, crown_m, pivot_m)),
    ]);
    let half = table.max_half_extent_m();
    let mut geom = GeometryStageState::new(
        plants
            .iter()
            .map(|p| PreparedPlant::geometry(p, Some(plant_box(p))).coloured(colours.of(p.id)))
            .collect(),
        Some(band),
        true,
        1,
    );
    geom.set_tiers(ladder.tiers[0].clone(), &ladder.index);
    let mut imp = ImpostorStageState::new(
        plants
            .iter()
            .map(|p| {
                let rest = impostor_rest_box(p, table.pivot_m, half).expect("box");
                PreparedPlant::impostor(p, table.pivot_m, rest).coloured(colours.of(p.id))
            })
            .collect(),
        Arc::clone(&table),
        true,
        1,
    );
    imp.set_tiers(
        ladder.tiers[1].clone(),
        &ladder.index,
        vec![true; plants.len()],
    );

    let eyes = [Vec3::new(0.0, 3.0, 4.0), Vec3::new(0.0, -3.0, 4.0)];
    let views = eyes.map(|eye| {
        let vp = camera_vp(eye, 0.0, 0.0);
        (
            foliage_cull_volume(vp, EXTENT),
            RadialView::new(vp, FOLIAGE_REFERENCE_HEIGHT_PX, eye.to_array()),
        )
    });
    let sun = Vec3::new(0.6, 0.5, 0.6).normalize().to_array();
    let mut writes = Vec::new();
    // History turns valid on the second frame, so the third is the settled one.
    for frame in 0..3 {
        let mut stats = FoliageStagingStats::default();
        let staged = views.map(|(cull, radial)| StageView {
            cull,
            tiers: TierFrame::from_view(&ladder.index, radial),
            bypass_culling: false,
            pad: 0.0,
        });
        let main = geom.stage_main(staged[0], true, frame > 0, None, &mut stats);
        let (mirror, _) = geom.stage_secondary_slot(0, staged[1], true, &mut stats);
        let far = imp.stage_main(
            eyes[0],
            staged[0].cull,
            true,
            0.0,
            false,
            frame > 0,
            true,
            sun,
            None,
            staged[0].tiers,
            &mut stats,
        );
        let (far_mirror, _, _) = imp.stage_secondary_slot(
            0,
            eyes[1],
            staged[1].cull,
            true,
            0.0,
            false,
            staged[1].tiers,
            &mut stats,
        );
        writes.push([
            main.write_buffer,
            mirror,
            far.write_main,
            far_mirror,
            far.write_shadow,
        ]);
        geom.submitted(&mut stats);
        imp.submitted(&mut stats);
    }
    assert_eq!(writes[0], [true; 5], "the first frame writes every list");
    assert_eq!(writes[2], [false; 5], "a settled frame writes none");

    let near = |list: &[Instance]| -> Vec<Staged> {
        list.iter()
            .map(|i| (i.model[3][0], i.colour_history & WHITE, i.phase.to_bits()))
            .collect()
    };
    let far = |list: &[ImpostorInstanceGpu]| -> Vec<Staged> {
        list.iter()
            .map(|i| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a 24-bit colour stored as a whole number"
                )]
                let colour = i.view_weights[3] as u32;
                (i.model3[0], colour, i.phase_flags[0].to_bits())
            })
            .collect()
    };
    Lists([
        near(geom.main_uploaded_slice()),
        near(geom.secondary_uploaded_slice(0)),
        far(imp.main_uploaded_slice()),
        far(imp.secondary_uploaded_slice(0)),
        far(imp.shadow_uploaded_slice()),
    ])
}

fn assigned(colours: &[(u64, [f32; 3])]) -> PlantColours {
    let mut all = PlantColours::default();
    all.assign(colours.iter().copied()).expect("valid colours");
    all
}

#[test]
fn foliage_colour_follows_the_id_through_order_culling_views_and_rebind() {
    let plants = plants();
    let first = [
        (11, [1.0, 0.0, 0.0]),
        (12, [0.0, 1.0, 0.0]),
        (13, [0.0, 0.0, 1.0]),
        (14, [0.2, 0.4, 0.6]),
        (16, [0.0; 3]),
        (17, [0.8, 0.6, 0.4]),
    ];
    // Neighbours 12 and 13, and 16 and 17, change places. 15 stays unassigned.
    let second = first.map(|(id, colour)| {
        let id = match id {
            12 => 13,
            13 => 12,
            16 => 17,
            17 => 16,
            id => id,
        };
        (id, colour)
    });
    let (first, second) = (assigned(&first), assigned(&second));
    let before = stage(&plants, &first);
    let after = stage(&plants, &second);
    let id_at = |x: f32| {
        plants
            .iter()
            .find(|plant| plant.root[0].to_bits() == x.to_bits())
            .expect("a staged plant")
            .id
    };
    let drawn_by = |list: usize, id: u64| before.0[list].iter().any(|&(x, ..)| id_at(x) == id);
    assert!(
        [12, 13]
            .iter()
            .all(|&id| drawn_by(0, id) && drawn_by(2, id)),
        "the crossover pair draws as geometry and as impostors: {before:?}"
    );
    let mut reversed = plants.clone();
    reversed.reverse();
    let Lists(turned) = stage(&reversed, &first);

    for (list, ((before, after), mut turned)) in
        before.0.into_iter().zip(after.0).zip(turned).enumerate()
    {
        assert!(
            before.len() >= 2,
            "list {list} stages neighbours: {before:?}"
        );
        assert_eq!(before.len(), after.len());
        for (old, new) in before.iter().zip(&after) {
            let id = id_at(old.0);
            assert_eq!(old.1, first.of(id), "list {list} plant {id}");
            assert_eq!(new.1, second.of(id), "list {list} plant {id} rebound");
            assert_eq!((old.0, old.2), (new.0, new.2), "a rebind keeps the wind");
        }
        // The first plant leaves the views and still casts.
        if list == 1 || list == 2 || list == 3 {
            assert!(before.iter().all(|&(x, ..)| id_at(x) != 11), "list {list}");
        }
        turned.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut sorted = before;
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(sorted, turned, "list {list} in the reverse order");
    }
}

#[test]
fn foliage_colour_adds_no_instance_bytes() {
    assert_eq!(size_of::<Instance>(), 80);
    assert_eq!(size_of::<ImpostorInstanceGpu>(), 112);
}

/// A plant's material index carries its colour, so nothing but the replaced read may use it.
#[test]
fn foliage_colour_replaces_the_scenes_only_use_of_the_material_index() {
    let mut scenes = 0;
    for (name, source) in thrum_render::composed_sources() {
        if material_hook_point(&source).is_err() {
            continue;
        }
        assert_eq!(source.matches("input.material]").count(), 1, "{name}");
        assert_eq!(source.matches("input.material").count(), 1, "{name}");
        scenes += 1;
    }
    assert!(scenes > 0);
}

#[test]
fn foliage_colour_shaders_validate_and_multiply_after_the_material_read() {
    for (name, secondary) in [("Scene", false), ("SecondaryScene", true)] {
        let scene = thrum_render::composed_sources()
            .into_iter()
            .find_map(|(found, source)| (found == name).then_some(source))
            .expect("composed scene");
        let forward = forward_source(&scene, &crate::draw::cooked_vertex_source(&scene));
        assert!(forward.contains(&format!("return plant_coloured({BATCH_MATERIAL}, input);")));
        assert!(!forward.contains("materials[input.material]"));
        let mut far = format!("{scene}\n{}", super::impostor::IMPOSTOR_WGSL);
        if secondary {
            far.push_str(super::impostor::IMPOSTOR_SECONDARY_WGSL);
        }
        for (path, text) in [("mesh", forward), ("impostor", far)] {
            let module = naga::front::wgsl::parse_str(&text)
                .unwrap_or_else(|error| panic!("{name} {path}: {}", error.emit_to_string(&text)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{name} {path}: {}", error.emit_to_string(&text)));
        }
    }
}
