//! WP3.2: Snapshot path transport — panel-lit coloured wall tinting a sheltered neutral receiver
//! under the panel's identity, multi-bounce corner propagation, grey-wall/emitter-off controls,
//! and source-identity crediting (fixed lamp credited, carried lamp excluded).

use std::collections::BTreeMap;

use glam::{DMat4, DVec3};
use thrum_asset::ContentHash;
use thrum_lightbake::{
    BAKE_SCENE_SCHEMA_VERSION, BakeInstanceSpec, BakeLampKind, BakeLampSpec, BakeMaterial,
    BakeMeshSource, BakeMeshSpec, BakeMode, BakeSceneSpec, LightSourceDecl, LightmapBakeSettings,
    ReceiverDecl, SceneBakePolicy, SceneLightingDecl, SnapshotGeometry, SnapshotLightSources,
    SourceKind, TraceScratch, evaluate_eligibility, trace_surface_point,
};

fn quad_mesh(id: &str, corners: [[f32; 3]; 4], normal: [f32; 3]) -> BakeMeshSpec {
    BakeMeshSpec {
        id: id.to_owned(),
        source: BakeMeshSource::Inline {
            positions: corners.to_vec(),
            normals: vec![normal; 4],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
        },
    }
}

/// Build a small corner room with Sun/sky dark:
/// - Glowing panel on x = 0 facing +X (toward the coloured wall at x = 4).
/// - Coloured wall at x = 4 facing -X (lit directly by the panel).
/// - Neutral receiver floor at y = 0 facing +Y, sheltered from direct view of the panel by a
///   fixed baffle at x = 1.8.
fn build_coloured_corner_scene(
    wall_albedo: [f32; 3],
    panel_emissive: [f32; 3],
    include_baffle: bool,
    extra_lamps: Vec<(LightSourceDecl, BakeLampSpec)>,
) -> BakeSceneSpec {
    let rev = ContentHash::of(b"wp3-2-corner");
    let mut decl = SceneLightingDecl::new("wp3_corner", rev);
    decl.policy = SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    };
    decl.receivers = vec![
        ReceiverDecl::static_receiver("coloured_wall"),
        ReceiverDecl::static_receiver("neutral_floor"),
    ];
    decl.sources = vec![LightSourceDecl::static_source(
        "glowing_panel",
        SourceKind::EmissiveSurface,
    )];
    let mut lamps = Vec::new();
    for (src_decl, lamp_spec) in extra_lamps {
        decl.sources.push(src_decl);
        lamps.push(lamp_spec);
    }

    let mut meshes = vec![
        // Glowing panel on x = 0, y in [1.0, 2.5], z in [1.0, 3.0], facing +X
        quad_mesh(
            "panel_mesh",
            [
                [0.0, 1.0, 3.0],
                [0.0, 1.0, 1.0],
                [0.0, 2.5, 1.0],
                [0.0, 2.5, 3.0],
            ],
            [1.0, 0.0, 0.0],
        ),
        // Coloured wall on x = 4, y in [0, 3], z in [0, 4], facing -X
        quad_mesh(
            "wall_mesh",
            [
                [4.0, 0.0, 0.0],
                [4.0, 0.0, 4.0],
                [4.0, 3.0, 4.0],
                [4.0, 3.0, 0.0],
            ],
            [-1.0, 0.0, 0.0],
        ),
        // Neutral floor on y = 0, x in [0, 4], z in [0, 4], facing +Y
        quad_mesh(
            "floor_mesh",
            [
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 4.0],
                [4.0, 0.0, 4.0],
                [4.0, 0.0, 0.0],
            ],
            [0.0, 1.0, 0.0],
        ),
    ];

    let mut instances = vec![
        BakeInstanceSpec {
            id: "glowing_panel_inst".to_owned(),
            mesh_id: "panel_mesh".to_owned(),
            material_id: "panel_mat".to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: Some("glowing_panel".to_owned()),
            casts_shadow: true,
        },
        BakeInstanceSpec {
            id: "coloured_wall".to_owned(),
            mesh_id: "wall_mesh".to_owned(),
            material_id: "coloured_wall_mat".to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: None,
            casts_shadow: true,
        },
        BakeInstanceSpec {
            id: "neutral_floor".to_owned(),
            mesh_id: "floor_mesh".to_owned(),
            material_id: "neutral_mat".to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: None,
            casts_shadow: true,
        },
    ];

    if include_baffle {
        // Horizontal shelf/baffle at y = 1.0 from x = 0 to x = 2.6 that blocks direct sight from
        // the sheltered floor point (3.0, 0.0, 2.0) to the panel at x = 0, y in [1.0, 2.5], while
        // leaving the upper wall (x = 4, y in [1.0, 3.0]) lit by the panel and visible from the floor.
        meshes.push(quad_mesh(
            "baffle_mesh",
            [
                [1.5, 0.0, 0.0],
                [1.5, 0.0, 4.0],
                [1.5, 1.8, 4.0],
                [1.5, 1.8, 0.0],
            ],
            [1.0, 0.0, 0.0],
        ));
        // Extend baffle height to y = 2.6 only on x = 1.5? Wait: we want the panel (y in [1.0, 2.5])
        // to light the coloured wall (x = 4, y in [0, 3]) directly ABOVE the baffle, while blocking
        // direct sight from the floor near x = 2.8, y = 0.0 to the panel!
        // Line from floor (2.8, 0.0) to top of panel (0.0, 2.5) passes through x = 1.5 at y = 2.5 * (1.3 / 2.8) = 1.16!
        // And line from panel bottom (0.0, 1.0) to wall at x = 4, y = 2.6 passes through x = 1.5 at y = 1.6.
        // So a baffle at x = 1.5 with height y in [0.0, 1.4] blocks ALL direct rays from (2.8, 0.0, 2.0)
        // to the panel [y=1.0..2.5], while letting the panel directly illuminate the coloured wall above y=1.4!
        meshes.pop();
        meshes.push(quad_mesh(
            "baffle_mesh",
            [
                [1.5, 0.0, 0.0],
                [1.5, 0.0, 4.0],
                [1.5, 1.4, 4.0],
                [1.5, 1.4, 0.0],
            ],
            [1.0, 0.0, 0.0],
        ));
        instances.push(BakeInstanceSpec {
            id: "baffle".to_owned(),
            mesh_id: "baffle_mesh".to_owned(),
            material_id: "dark_baffle_mat".to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: None,
            casts_shadow: true,
        });
    }

    BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_corner".to_owned(),
        materials: vec![
            BakeMaterial::emissive("panel_mat", [0.0; 3], panel_emissive),
            BakeMaterial::diffuse("coloured_wall_mat", wall_albedo),
            BakeMaterial::diffuse("neutral_mat", [0.8, 0.8, 0.8]),
            BakeMaterial::diffuse("dark_baffle_mat", [0.05, 0.05, 0.05]),
        ],
        meshes,
        instances,
        lamps,
        lighting_decl: decl,
        lightmap_layout_blob: None,
        bake_settings: LightmapBakeSettings::default(),
    }
}

#[test]
fn panel_lights_coloured_wall_and_tints_sheltered_receiver_with_controls() {
    let red_wall = [0.85, 0.10, 0.08];
    let grey_wall = [0.50, 0.50, 0.50];
    let white_panel = [18.0, 18.0, 18.0];

    let spec_red = build_coloured_corner_scene(red_wall, white_panel, true, Vec::new());
    let geom_red = SnapshotGeometry::build(&spec_red, &BTreeMap::new()).expect("build red scene");
    let sources_red = SnapshotLightSources::build(&spec_red, &geom_red);
    let cov_red = evaluate_eligibility(&spec_red.lighting_decl).expect("evaluate coverage");
    let mut scratch = TraceScratch::new();

    // 1. Coloured wall receives direct illumination from the glowing panel.
    let wall_hit = trace_surface_point(
        &geom_red,
        &sources_red,
        Some(&cov_red),
        "coloured_wall",
        DVec3::new(4.0, 2.2, 2.0),
        DVec3::new(-1.0, 0.0, 0.0),
        64,
        2,
        11,
        &mut scratch,
    );
    assert!(
        wall_hit.direct_irradiance[0] > 0.5,
        "wall must receive direct light from panel: {:?}",
        wall_hit.direct_irradiance
    );

    // 2. Sheltered neutral floor has direct route blocked by the baffle, leaving red-tinted bounce
    //    credited under `glowing_panel`'s source identity.
    let floor_red = trace_surface_point(
        &geom_red,
        &sources_red,
        Some(&cov_red),
        "neutral_floor",
        DVec3::new(2.8, 0.0, 2.0),
        DVec3::Y,
        256,
        3,
        42,
        &mut scratch,
    );
    assert!(
        floor_red.direct_irradiance.iter().all(|&v| v < 1e-6),
        "baffle must block direct panel light to sheltered floor: {:?}",
        floor_red.direct_irradiance
    );
    assert!(
        floor_red.indirect_irradiance[0] > 0.05,
        "sheltered floor must receive bounced light: {:?}",
        floor_red.indirect_irradiance
    );
    assert!(
        floor_red.indirect_irradiance[0] > floor_red.indirect_irradiance[1] * 3.0
            && floor_red.indirect_irradiance[0] > floor_red.indirect_irradiance[2] * 3.0,
        "red wall must tint sheltered neutral floor red: {:?}",
        floor_red.indirect_irradiance
    );
    let panel_credit = floor_red
        .by_source
        .get("glowing_panel")
        .expect("glowing_panel must be credited");
    assert!(panel_credit.indirect_irradiance[0] > 0.05);

    // 3. Changing the reflecting wall to grey removes the red tint.
    let spec_grey = build_coloured_corner_scene(grey_wall, white_panel, true, Vec::new());
    let geom_grey =
        SnapshotGeometry::build(&spec_grey, &BTreeMap::new()).expect("build grey scene");
    let sources_grey = SnapshotLightSources::build(&spec_grey, &geom_grey);
    let cov_grey = evaluate_eligibility(&spec_grey.lighting_decl).expect("evaluate grey cov");
    let floor_grey = trace_surface_point(
        &geom_grey,
        &sources_grey,
        Some(&cov_grey),
        "neutral_floor",
        DVec3::new(2.8, 0.0, 2.0),
        DVec3::Y,
        256,
        3,
        42,
        &mut scratch,
    );
    assert!(floor_grey.indirect_irradiance[0] > 0.02);
    let rg_ratio = floor_grey.indirect_irradiance[0] / floor_grey.indirect_irradiance[1].max(1e-6);
    let rb_ratio = floor_grey.indirect_irradiance[0] / floor_grey.indirect_irradiance[2].max(1e-6);
    assert!(
        (rg_ratio - 1.0).abs() < 0.05 && (rb_ratio - 1.0).abs() < 0.05,
        "grey wall must remove tint: {:?} (rg={rg_ratio}, rb={rb_ratio})",
        floor_grey.indirect_irradiance
    );

    // 4. Switching off the sole emitter removes all light.
    let spec_off = build_coloured_corner_scene(red_wall, [0.0; 3], true, Vec::new());
    let geom_off = SnapshotGeometry::build(&spec_off, &BTreeMap::new()).expect("build off scene");
    let sources_off = SnapshotLightSources::build(&spec_off, &geom_off);
    let cov_off = evaluate_eligibility(&spec_off.lighting_decl).expect("evaluate off cov");
    let floor_off = trace_surface_point(
        &geom_off,
        &sources_off,
        Some(&cov_off),
        "neutral_floor",
        DVec3::new(2.8, 0.0, 2.0),
        DVec3::Y,
        64,
        3,
        42,
        &mut scratch,
    );
    assert_eq!(floor_off.direct_irradiance, [0.0; 3]);
    assert_eq!(floor_off.indirect_irradiance, [0.0; 3]);
}

#[test]
fn multi_bounce_path_reaches_around_successive_corners() {
    // Two-corner Z-corridor:
    // - Emitter on x = 0, z in [0, 2], y in [0, 2], facing +X -> lights wall A at x = 2, z in [0, 2]
    // - Wall A reflects light into the middle bay to wall B at z = 4, x in [1, 3]
    // - Partition 1 at z = 2, x in [0, 1.5] blocks emitter from seeing wall B directly? Even cleaner:
    //   Emitter is in Bay 1 (x in [0, 2], z in [0, 2]), facing +Z toward wall A (z = 2).
    //   Wait: let's build an exact 2-turn corridor where:
    //   - Bay 1: x in [0, 2], z in [0, 2]. Lamp at (0.5, 1.0, 0.5).
    //   - Partition P1 at x = 1.0, z in [0.0, 1.6] separates Bay 1's left half from x > 1.
    //   - Actually simplest 2-bounce proof:
    //     Two mirrors/diffuse reflectors A and B separated by an opaque divider D:
    //     - Lamp at (-2, 1, 0)
    //     - Divider wall D at x = 0, z in [-3, 1.5] blocks lamp from seeing receiver R at (2, 0, -1).
    //     - Wall A at z = 2.0, x in [-3, 3] (facing -Z) is visible to Lamp AND visible to Wall B.
    //     - Second divider D2 at x = 1.0, z in [0.0, 2.0] blocks Wall A from seeing Receiver R directly?
    //       Wait: if D2 is at z = 0.0, x in [0.0, 3.0], then Receiver R at (2.0, 0.0, -1.5) (facing +Y)
    //       can ONLY see Ceiling/Wall B at (2.0, 2.0, -0.5) and Wall C at x = 3.0, z in [-2, 1.0].
    //     Let's verify geometry explicitly with `is_segment_visible`!
    //
    //     Clean 3-bay corridor along X, with two staggered partitions:
    //     - Floor y = 0, Ceiling y = 2, Back wall z = 0, Front wall z = 2 (full box x in [0, 6], y in [0, 2], z in [0, 2])
    //     - Partition 1 at x = 2, z in [0.0, 1.3], y in [0, 2] (gap at z in [1.3, 2.0])
    //     - Partition 2 at x = 4, z in [0.7, 2.0], y in [0, 2] (gap at z in [0.0, 0.7])
    //     - Lamp at (0.5, 1.0, 0.5) (Bay 1, behind Partition 1)
    //     - Receiver point at (5.5, 0.0, 1.5) (Bay 3, behind Partition 2, facing +Y)
    //     Check visibility:
    //     - Lamp (0.5, 1, 0.5) cannot see Bay 3 (blocked by Partition 1 and Partition 2).
    //     - Can any 1-bounce surface in Bay 1/2 see BOTH Lamp (0.5, 1, 0.5) and Receiver (5.5, 0, 1.5)?
    //       Line from (0.5, 0.5) through Partition 1 gap (x=2, z>=1.3) has z >= 1.3 at x=2, and at x=4 has z >= 2.1 (outside box!).
    //       Line from (5.5, 1.5) through Partition 2 gap (x=4, z<=0.7) has z <= 0.7 at x=4, and at x=2 has z <= -0.37 (outside box!).
    //       So NO point in Bay 2 can see both the Lamp and the Receiver!
    //       Therefore:
    //         - Direct (0 bounces) = 0
    //         - 1 bounce = 0!
    //         - 2+ bounces > 0 (Lamp -> Bay 1/2 wall near (2.5, 1.0, 1.8) -> Bay 2/3 wall near (3.5, 1.0, 0.2) -> Receiver (5.5, 0, 1.5))!
    let rev = ContentHash::of(b"wp3-2-corridor");
    let mut decl = SceneLightingDecl::new("wp3_corridor", rev);
    decl.policy = SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    };
    decl.receivers = vec![ReceiverDecl::static_receiver("corridor_floor")];
    decl.sources = vec![LightSourceDecl::static_source(
        "bay1_lamp",
        SourceKind::Lamp,
    )];

    let meshes = vec![
        // Floor y = 0 (facing +Y)
        quad_mesh(
            "floor",
            [[0., 0., 0.], [0., 0., 2.], [6., 0., 2.], [6., 0., 0.]],
            [0., 1., 0.],
        ),
        // Ceiling y = 2 (facing -Y)
        quad_mesh(
            "ceiling",
            [[0., 2., 0.], [6., 2., 0.], [6., 2., 2.], [0., 2., 2.]],
            [0., -1., 0.],
        ),
        // Back wall z = 0 (facing +Z)
        quad_mesh(
            "wall_z0",
            [[0., 0., 0.], [6., 0., 0.], [6., 2., 0.], [0., 2., 0.]],
            [0., 0., 1.],
        ),
        // Front wall z = 2 (facing -Z)
        quad_mesh(
            "wall_z2",
            [[0., 0., 2.], [0., 2., 2.], [6., 2., 2.], [6., 0., 2.]],
            [0., 0., -1.],
        ),
        // Left cap x = 0 (facing +X)
        quad_mesh(
            "wall_x0",
            [[0., 0., 2.], [0., 0., 0.], [0., 2., 0.], [0., 2., 2.]],
            [1., 0., 0.],
        ),
        // Right cap x = 6 (facing -X)
        quad_mesh(
            "wall_x6",
            [[6., 0., 0.], [6., 0., 2.], [6., 2., 2.], [6., 2., 0.]],
            [-1., 0., 0.],
        ),
        // Partition 1 at x = 2, z in [0.0, 1.4]
        quad_mesh(
            "part1",
            [[2., 0., 0.], [2., 0., 1.4], [2., 2., 1.4], [2., 2., 0.]],
            [1., 0., 0.],
        ),
        // Partition 2 at x = 4, z in [0.6, 2.0]
        quad_mesh(
            "part2",
            [[4., 0., 0.6], [4., 0., 2.0], [4., 2., 2.0], [4., 2., 0.6]],
            [-1., 0., 0.],
        ),
    ];

    let instances = meshes
        .iter()
        .map(|m| BakeInstanceSpec {
            id: if m.id == "floor" {
                "corridor_floor".to_owned()
            } else {
                m.id.clone()
            },
            mesh_id: m.id.clone(),
            material_id: "white_plaster".to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: None,
            casts_shadow: true,
        })
        .collect();

    let spec = BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_corridor".to_owned(),
        materials: vec![BakeMaterial::diffuse("white_plaster", [0.85, 0.85, 0.85])],
        meshes,
        instances,
        lamps: vec![BakeLampSpec {
            source_id: "bay1_lamp".to_owned(),
            kind: BakeLampKind::Point {
                position: [0.4, 1.0, 0.4],
                intensity: [40.0, 40.0, 40.0],
                radius: 0.0,
            },
        }],
        lighting_decl: decl,
        lightmap_layout_blob: None,
        bake_settings: LightmapBakeSettings::default(),
    };

    let geom = SnapshotGeometry::build(&spec, &BTreeMap::new()).expect("build corridor");
    let sources = SnapshotLightSources::build(&spec, &geom);
    let cov = evaluate_eligibility(&spec.lighting_decl).expect("evaluate corridor cov");
    let mut scratch = TraceScratch::new();

    let receiver_pt = DVec3::new(5.5, 0.0, 1.6);

    // 1 bounce cannot reach around two staggered partitions.
    let one_bounce = trace_surface_point(
        &geom,
        &sources,
        Some(&cov),
        "corridor_floor",
        receiver_pt,
        DVec3::Y,
        256,
        1,
        99,
        &mut scratch,
    );
    assert!(
        one_bounce.direct_irradiance[0] < 1e-6 && one_bounce.indirect_irradiance[0] < 1e-6,
        "1 bounce must not reach around two successive corners: direct={:?} indirect={:?}",
        one_bounce.direct_irradiance,
        one_bounce.indirect_irradiance
    );

    // 4 diffuse bounces propagate around both corners and illuminate the sheltered point.
    let multi_bounce = trace_surface_point(
        &geom,
        &sources,
        Some(&cov),
        "corridor_floor",
        receiver_pt,
        DVec3::Y,
        512,
        4,
        99,
        &mut scratch,
    );
    assert!(
        multi_bounce.indirect_irradiance[0] > 1e-3,
        "multiple diffuse bounces must reach around successive corners: {:?}",
        multi_bounce.indirect_irradiance
    );
}

#[test]
fn fixed_lamp_is_credited_separately_and_carried_lamp_is_excluded() {
    let fixed_lamp_decl = LightSourceDecl::static_source("fixed_lamp", SourceKind::Lamp);
    let carried_lamp_decl = LightSourceDecl::movable_source("carried_lamp", SourceKind::Lamp);

    let fixed_lamp = BakeLampSpec {
        source_id: "fixed_lamp".to_owned(),
        kind: BakeLampKind::Point {
            position: [2.8, 2.0, 2.0],
            intensity: [0.0, 0.0, 12.0], // distinctly blue
            radius: 0.0,
        },
    };
    let carried_lamp = BakeLampSpec {
        source_id: "carried_lamp".to_owned(),
        kind: BakeLampKind::Point {
            position: [2.8, 1.0, 2.0],
            intensity: [0.0, 50.0, 0.0], // bright green — must be excluded!
            radius: 0.0,
        },
    };

    let spec = build_coloured_corner_scene(
        [0.85, 0.10, 0.08],
        [18.0, 18.0, 18.0],
        true,
        vec![
            (fixed_lamp_decl, fixed_lamp),
            (carried_lamp_decl, carried_lamp),
        ],
    );
    let geom = SnapshotGeometry::build(&spec, &BTreeMap::new()).expect("build scene");
    let sources = SnapshotLightSources::build(&spec, &geom);
    let cov = evaluate_eligibility(&spec.lighting_decl).expect("evaluate coverage");
    let mut scratch = TraceScratch::new();

    let res = trace_surface_point(
        &geom,
        &sources,
        Some(&cov),
        "neutral_floor",
        DVec3::new(2.8, 0.0, 2.0),
        DVec3::Y,
        128,
        3,
        7,
        &mut scratch,
    );

    assert!(
        res.by_source.contains_key("glowing_panel"),
        "panel must be credited"
    );
    let fixed_credit = res
        .by_source
        .get("fixed_lamp")
        .expect("fixed lamp must be credited separately");
    assert!(
        fixed_credit.direct_irradiance[2] > 1.0,
        "fixed blue lamp must contribute direct blue light: {:?}",
        fixed_credit.direct_irradiance
    );
    assert!(
        !res.by_source.contains_key("carried_lamp"),
        "carried movable lamp must be excluded from baked credits"
    );
    // Green channel must stay very low (no bright green carried lamp leaked in).
    assert!(
        res.direct_irradiance[1] < 1e-4,
        "carried green lamp must not contribute to direct irradiance: {:?}",
        res.direct_irradiance
    );
}
