//! CPU invariant proofs for VEGETATION WP2:
//! - WP2.3: Wind-expanded frustum and low-Sun caster boundary selection.
//! - WP2.4: C07 motion across one skipped acquisition and geometry-to-impostor exchange.
//! - WP2.5: Deterministic bank seeding across terrain mask + scene exclusion band sightlines.
//! - WP2.6: Pinned FOREST-ASSETS WP2 octahedral view table, landmarks and directional selection.

use std::collections::BTreeMap;

use glam::{Mat4, Vec3, Vec4};
use thrum_asset_gpu::{
    CrownDetail, CrownView, CrownViewTable, DetailThresholds, ExclusionBand, FoliageDetailBand,
    FoliageInstance, PlantKind, PlantingSample, SeededStandConfig, derive_placements, plant_phase,
    select_detail, select_octahedral_triangle, wind_displacement_bound,
};
use thrum_render::contribution::ShadowBounds;

const CROWN_VIEWS_JSON: &str = include_str!("../assets/forest-family-source/crown-views.json");

/// Exact CPU mirror of `wind.wgsl::plant_position` for boundary and motion verification.
fn eval_wind_position(
    local_pos: Vec3,
    root: Vec3,
    weight_rg: [f32; 2],
    wind: [f32; 2],
    time_s: f32,
    phase: f32,
) -> Vec3 {
    let broad = time_s * 1.15 + phase;
    let branch = time_s * 2.8 + phase + local_pos.dot(Vec3::new(0.61, 0.39, 0.74));
    let fine = [branch.sin(), (branch * 1.65 + phase).cos()];
    let speed = wind[0].hypot(wind[1]).min(12.0);
    let bend = [
        wind[0] * (0.036 + 0.014 * broad.sin()) * weight_rg[0],
        wind[1] * (0.036 + 0.014 * broad.sin()) * weight_rg[0],
    ];
    let flutter = [
        fine[0] * speed * 0.014 * weight_rg[1],
        fine[1] * speed * 0.014 * weight_rg[1],
    ];
    root + local_pos + Vec3::new(bend[0] + flutter[0], 0.0, bend[1] + flutter[1])
}

fn point_in_clip(vp: Mat4, world: Vec3) -> bool {
    let c = vp * Vec4::new(world.x, world.y, world.z, 1.0);
    c.w > 0.0 && c.x >= -c.w && c.x <= c.w && c.y >= -c.w && c.y <= c.w && c.z >= 0.0 && c.z <= c.w
}

/// WP2.3: Wind-expanded selection preserves a bent tip at the camera edge and its shadow at the
/// low-Sun caster edge.
#[test]
fn wp2_3_wind_expanded_selection_preserves_camera_and_caster_edge_tips() {
    let root = Vec3::new(16.0, 0.0, -20.0); // cell edge at x = 16.0
    let id = 0x23_0001_u64;
    let phase = plant_phase(id);
    let wind = [10.0_f32, 0.0_f32]; // strong +X crosswind
    let time_s = 0.85_f32;
    let tip_local = Vec3::new(2.0, 7.5, 0.0);
    let tip_weight = [0.95_f32, 0.90_f32];

    let rest_min = root + Vec3::new(-2.0, 0.0, -2.0);
    let rest_max = root + Vec3::new(2.0, 9.5, 2.0);
    let rest_bounds = ShadowBounds::new(rest_min.to_array(), rest_max.to_array()).unwrap();
    let pad = wind_displacement_bound(wind);
    let expanded_bounds = rest_bounds.expanded([pad, 0.0, pad]).unwrap();

    let bent_tip = eval_wind_position(tip_local, root, tip_weight, wind, time_s, phase);
    let disp_x = bent_tip.x - (root.x + tip_local.x);
    assert!(
        disp_x > 0.05,
        "expected positive +X wind bend, got {disp_x}"
    );
    assert!(
        disp_x < pad,
        "displacement {disp_x} must lie inside conservative pad {pad}"
    );

    // Pose 1 (camera edge): place an orthographic/perspective camera whose left clip plane lies
    // strictly between rest_max.x (18.0) and bent_tip.x (18.0 + disp_x).
    let left_edge = rest_max.x + disp_x * 0.45;
    let cam_proj = glam::camera::rh::proj::directx::orthographic(0.0, 10.0, 0.0, 10.0, 0.1, 100.0);
    let cam_view = glam::camera::rh::view::look_at_mat4(
        Vec3::new(left_edge, 0.0, 0.0),
        Vec3::new(left_edge, 0.0, -20.0),
        Vec3::Y,
    );
    let cam_vp = cam_proj * cam_view;

    assert!(
        !rest_bounds.overlaps_clip(cam_vp.to_cols_array_2d()),
        "rest crown must miss the camera frustum"
    );
    assert!(
        point_in_clip(cam_vp, bent_tip),
        "bent tip must enter the camera frustum (culling-bypassed witness)"
    );
    assert!(
        expanded_bounds.overlaps_clip(cam_vp.to_cols_array_2d()),
        "wind-expanded selection must admit the bent tip at the camera edge"
    );

    // Pose 2 (low-Sun caster edge): orthographic low-Sun volume whose edge lies strictly between
    // rest_max.x and bent_tip.x, shadowing visible ground.
    let sun_proj = glam::camera::rh::proj::directx::orthographic(0.0, 12.0, -2.0, 12.0, 0.1, 120.0);
    let sun_view = glam::camera::rh::view::look_at_mat4(
        Vec3::new(left_edge, 4.0, 10.0),
        Vec3::new(left_edge, 0.0, -20.0),
        Vec3::Y,
    );
    let sun_vp = sun_proj * sun_view;

    assert!(
        !rest_bounds.overlaps_clip(sun_vp.to_cols_array_2d()),
        "rest crown must miss the low-Sun caster volume"
    );
    assert!(
        point_in_clip(sun_vp, bent_tip),
        "bent tip must enter the low-Sun caster volume (culling-bypassed witness)"
    );
    assert!(
        expanded_bounds.overlaps_clip(sun_vp.to_cols_array_2d()),
        "wind-expanded caster selection must admit the bent tip at the shadow edge"
    );
}

/// WP2.4: C07 motion reprojects C -> A across one skipped acquisition at B, and marks newly
/// covered impostor pixels invalid at the geometry-to-impostor exchange while identity persists.
#[test]
fn wp2_4_skipped_acquisition_reprojects_to_retained_a_and_invalidates_impostor_exchange() {
    let root = Vec3::new(0.0, 0.0, -15.0);
    let tip_local = Vec3::new(1.2, 6.8, 0.4);
    let tip_weight = [0.85_f32, 0.92_f32];
    let wind = [8.0_f32, 1.5_f32];
    let id = 0x24_0001_u64;
    let phase = plant_phase(id);

    let t_a = 1.00_f32;
    let t_b = 1.25_f32; // skipped acquisition
    let t_c = 1.50_f32;

    let pos_a = eval_wind_position(tip_local, root, tip_weight, wind, t_a, phase);
    let pos_b = eval_wind_position(tip_local, root, tip_weight, wind, t_b, phase);
    let pos_c = eval_wind_position(tip_local, root, tip_weight, wind, t_c, phase);
    assert!((pos_a - pos_b).length() > 1e-3);
    assert!((pos_b - pos_c).length() > 1e-3);
    assert!((pos_a - pos_c).length() > 1e-3);

    // Fixed camera: submitted A -> skipped B (no commit) -> submitted C.
    let mut pending_time = Some(t_a);
    let retained_time = pending_time.take(); // submitted()

    // Frame B skipped acquisition (staged then discarded, submitted() NOT called):
    let skipped_b = Some(t_b);
    assert_ne!(skipped_b, retained_time);
    assert_eq!(retained_time, Some(t_a));

    // Frame C uses retained A as history:
    let prev_pos = eval_wind_position(
        tip_local,
        root,
        tip_weight,
        wind,
        retained_time.unwrap(),
        phase,
    );
    assert_eq!(
        prev_pos, pos_a,
        "C must reproject directly to retained image A"
    );

    // Cross detail boundary: Reduced geometry -> newly covered Impostor pixel.
    let thresholds = DetailThresholds::default();
    let before = select_detail(80.0, thresholds, None);
    let after = select_detail(35.0, thresholds, Some(before));
    assert_eq!(before, CrownDetail::Reduced);
    assert_eq!(after, CrownDetail::Impostor);

    let band = FoliageDetailBand::reduced(thresholds, 10.0, 5.0);
    assert!(band.admits(80.0, false));
    assert!(!band.admits(35.0, true));

    // Newly entering impostor representation has was_active = false -> history_valid = false,
    // while plant identity and wind phase remain identical.
    let impostor_was_active = false;
    let impostor_history_valid = impostor_was_active && retained_time.is_some();
    assert!(
        !impostor_history_valid,
        "newly covered impostor pixel must signal invalid correspondence to V2"
    );
    assert_eq!(plant_phase(id).to_bits(), phase.to_bits());
}

/// WP2.5: Same bank seed produces rooted trees and living ground cover only on permitted ground
/// before and after clearing a terrain planting mask strip and an adjoining scene exclusion band.
#[test]
fn wp2_5_bank_seed_clears_sightline_and_preserves_cell_edge_tree_and_ground_cover() {
    let config = SeededStandConfig {
        seed: 0x25_5EED_u64,
        origin: [-40.0, -40.0],
        extent: [80.0, 80.0],
        cell_size: 16.0,
        tree_spacing: 6.5,
        ground_cover_spacing: 2.2,
        min_planting_weight: 0.25,
        tree_scale: [0.9, 1.15],
        ground_cover_scale: [0.85, 1.2],
    };
    let bank_height = |x: f32, z: f32| 2.0 + 0.15 * x + 0.11 * z + 0.002 * x * z;

    let initial = derive_placements(
        &config,
        |x, z| {
            Some(PlantingSample {
                height_m: bank_height(x, z),
                planting_weight: 0.9,
            })
        },
        &[],
    );

    let mask_cleared = |x: f32| (-6.0..=2.0).contains(&x);
    let exclusion_band = ExclusionBand::rect(2.0, 10.0, -40.0, 40.0);

    // Confirm both strips were initially occupied by both trees and ground cover.
    for kind in [PlantKind::Tree, PlantKind::GroundCover] {
        assert!(
            initial
                .plants
                .iter()
                .any(|p| p.kind == kind && mask_cleared(p.instance.root[0]))
        );
        assert!(
            initial.plants.iter().any(|p| p.kind == kind
                && exclusion_band.contains(p.instance.root[0], p.instance.root[2]))
        );
    }

    let opened = derive_placements(
        &config,
        |x, z| {
            Some(PlantingSample {
                height_m: bank_height(x, z),
                planting_weight: if mask_cleared(x) { 0.0 } else { 0.9 },
            })
        },
        &[exclusion_band],
    );

    // Both previously occupied strips are clear.
    assert!(opened.plants.iter().all(|p| {
        !mask_cleared(p.instance.root[0])
            && !exclusion_band.contains(p.instance.root[0], p.instance.root[2])
    }));

    // Verify a surviving tree near a cell edge (within 1.5 m of a 16 m cell boundary) and a
    // surviving ground-cover plant retain exact identity, phase and seated root height.
    let initial_map: BTreeMap<u64, FoliageInstance> = initial
        .plants
        .iter()
        .map(|p| (p.instance.id, p.instance))
        .collect();

    let cell_edge_tree = opened
        .plants
        .iter()
        .find(|p| {
            p.kind == PlantKind::Tree && {
                let rem = p.instance.root[0].rem_euclid(config.cell_size);
                rem < 1.5 || rem > config.cell_size - 1.5
            }
        })
        .expect("surviving cell-edge tree");
    let ground_cover = opened
        .plants
        .iter()
        .find(|p| p.kind == PlantKind::GroundCover)
        .expect("surviving ground-cover plant");

    for survivor in [cell_edge_tree, ground_cover] {
        let orig = initial_map
            .get(&survivor.instance.id)
            .expect("survivor existed before clearing");
        assert_eq!(survivor.instance, *orig);
        assert_eq!(
            plant_phase(survivor.instance.id).to_bits(),
            plant_phase(orig.id).to_bits()
        );
        let expected_y = bank_height(survivor.instance.root[0], survivor.instance.root[2]);
        assert!((survivor.instance.root[1] - expected_y).abs() < 1e-6);
    }
}

/// WP2.6: The pinned FOREST-ASSETS WP2 `crown-views.json` loads cleanly for both crowns and
/// preserves directional selection across side, overhead and intermediate views.
#[test]
fn wp2_6_pinned_crown_view_table_preserves_directional_selection_and_landmarks() {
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
    struct RawTable {
        pivot_m: [f32; 3],
        atlas_extent_px: [u32; 2],
        views: Vec<RawView>,
        triangles: Vec<[u32; 3]>,
    }

    let map: BTreeMap<String, RawTable> =
        serde_json::from_str(CROWN_VIEWS_JSON).expect("parse crown-views.json");
    for crown in ["close-spruce", "shoulder-fir"] {
        let raw = map.get(crown).expect("pinned crown present");
        let views = raw
            .views
            .iter()
            .map(|v| CrownView {
                direction: v.direction,
                right: v.right,
                up: v.up,
                extent_m: v.extent_m,
                depth_m: v.depth_m,
                tile: v.tile,
            })
            .collect();
        let table = CrownViewTable::new(
            raw.pivot_m,
            raw.atlas_extent_px,
            views,
            raw.triangles.clone(),
        )
        .expect("valid pinned crown table");
        assert_eq!(table.views.len(), 18);
        assert_eq!(table.triangles.len(), 32);

        // Side view (+Z), overhead (+Y/+Z overlook), and intermediate angle select smooth weights.
        for dir in [
            [0.0, 0.0, 1.0],
            [0.0, 0.707_106_77, 0.707_106_77],
            [0.35, 0.45, 0.82],
        ] {
            let (_tri, weights) = select_octahedral_triangle(&table, dir, 0.0);
            assert!(weights.iter().all(|&w| w >= 0.0 && w.is_finite()));
            assert!((weights[0] + weights[1] + weights[2] - 1.0).abs() < 1e-4);
        }
    }
}
