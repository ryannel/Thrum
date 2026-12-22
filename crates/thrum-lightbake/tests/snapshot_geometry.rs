//! WP3.1: Snapshot geometry two-level BVH (per-mesh BLAS + instance TLAS), closest-hit resolution,
//! off-view/uncharted blocker visibility, and missing geometry job failure.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use glam::{DMat4, DVec3};
use thrum_asset::ContentHash;
use thrum_lightbake::{
    BAKE_SCENE_SCHEMA_VERSION, BakeConfig, BakeInstanceSpec, BakeMaterial, BakeMeshSource,
    BakeMeshSpec, BakeRequest, BakeSceneSpec, BakeService, FailureReason, HitFace, JobState,
    LightmapBakeSettings, Ray, SceneInput, SceneLightingDecl, SnapshotGeometry, TraceScratch,
    WorkerMode,
};

use crate::job::JobScratch;

fn worker_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_thrum-lightbake-worker"))
}

fn unit_quad_mesh(id: &str) -> BakeMeshSpec {
    // 2x2 quad in XY plane at z = 0, facing +Z, with distinct non-trivial material UVs.
    BakeMeshSpec {
        id: id.to_owned(),
        source: BakeMeshSource::Inline {
            positions: vec![
                [-1.0, -1.0, 0.0],
                [1.0, -1.0, 0.0],
                [1.0, 1.0, 0.0],
                [-1.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: vec![[0.1, 0.2], [0.9, 0.2], [0.9, 0.8], [0.1, 0.8]],
            indices: vec![0, 1, 2, 0, 2, 3],
        },
    }
}

#[test]
fn two_transformed_instances_resolve_hit_attributes_and_faces() {
    let rev = ContentHash::of(b"wp3-1-instances");
    let inst_a_mat = DMat4::from_translation(DVec3::new(-3.0, 0.0, 0.0));
    let inst_b_mat = DMat4::from_translation(DVec3::new(3.0, 0.0, 0.0))
        * DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2);

    let spec = BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_instances".to_owned(),
        materials: vec![
            BakeMaterial::diffuse("mat_red", [0.8, 0.1, 0.1]),
            BakeMaterial::diffuse("mat_blue", [0.1, 0.2, 0.9]),
        ],
        meshes: vec![unit_quad_mesh("shared_quad")],
        instances: vec![
            BakeInstanceSpec {
                id: "inst_a".to_owned(),
                mesh_id: "shared_quad".to_owned(),
                material_id: "mat_red".to_owned(),
                transform: inst_a_mat.to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
            BakeInstanceSpec {
                id: "inst_b".to_owned(),
                mesh_id: "shared_quad".to_owned(),
                material_id: "mat_blue".to_owned(),
                transform: inst_b_mat.to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
        ],
        lamps: Vec::new(),
        lighting_decl: SceneLightingDecl::new("wp3_instances", rev),
        lightmap_layout_blob: None,
        bake_settings: LightmapBakeSettings::default(),
    };

    let geom = SnapshotGeometry::build(&spec, &BTreeMap::new()).expect("build snapshot geometry");
    assert_eq!(geom.meshes().len(), 1, "one shared BLAS for distinct mesh");
    assert_eq!(geom.instances().len(), 2);

    let mut scratch = TraceScratch::new();

    // Hit instance A front face on triangle 0 (lower-right half of quad: x = -2.5, y = -0.5, z = 0).
    let ray_a_front = Ray::new(
        DVec3::new(-2.5, -0.5, 2.0),
        DVec3::new(0.0, 0.0, -1.0),
        1e-4,
        100.0,
    );
    let hit_a = geom
        .closest_hit(ray_a_front, &mut scratch)
        .expect("hit inst_a front");
    assert_eq!(hit_a.instance_id, "inst_a");
    assert_eq!(hit_a.triangle_index, 0);
    assert_eq!(hit_a.face, HitFace::Front);
    assert_eq!(hit_a.material_id, "mat_red");
    assert!((hit_a.world_position - DVec3::new(-2.5, -0.5, 0.0)).length() < 1e-5);
    assert!((hit_a.geometric_normal - DVec3::Z).length() < 1e-5);
    // Local coords (0.5, -0.5) => normalized (0.75, 0.25) => UV (0.1 + 0.8*0.75 = 0.7, 0.2 + 0.6*0.25 = 0.35).
    assert!(
        (hit_a.material_uv[0] - 0.7).abs() < 1e-4,
        "uv.x={}",
        hit_a.material_uv[0]
    );
    assert!(
        (hit_a.material_uv[1] - 0.35).abs() < 1e-4,
        "uv.y={}",
        hit_a.material_uv[1]
    );

    // Hit instance A back face on triangle 1 (upper-left half: x = -3.5, y = 0.5, z = 0).
    let ray_a_back = Ray::new(
        DVec3::new(-3.5, 0.5, -2.0),
        DVec3::new(0.0, 0.0, 1.0),
        1e-4,
        100.0,
    );
    let hit_a_back = geom
        .closest_hit(ray_a_back, &mut scratch)
        .expect("hit inst_a back");
    assert_eq!(hit_a_back.instance_id, "inst_a");
    assert_eq!(hit_a_back.triangle_index, 1);
    assert_eq!(hit_a_back.face, HitFace::Back);
    assert_eq!(hit_a_back.material_id, "mat_red");
    assert!((hit_a_back.facing_geometric_normal() - (-DVec3::Z)).length() < 1e-5);

    // Hit instance B (rotated +90 deg around Y so local +Z becomes world +X, local +X becomes world -Z).
    // Hit at world (3.0, 0.5, 0.5) => local (-0.5, 0.5, 0.0) => triangle 1, UV (0.3, 0.65).
    let ray_b = Ray::new(
        DVec3::new(5.0, 0.5, 0.5),
        DVec3::new(-1.0, 0.0, 0.0),
        1e-4,
        100.0,
    );
    let hit_b = geom
        .closest_hit(ray_b, &mut scratch)
        .expect("hit inst_b front");
    assert_eq!(hit_b.instance_id, "inst_b");
    assert_eq!(hit_b.triangle_index, 1);
    assert_eq!(hit_b.face, HitFace::Front);
    assert_eq!(hit_b.material_id, "mat_blue");
    assert!((hit_b.world_position - DVec3::new(3.0, 0.5, 0.5)).length() < 1e-5);
    assert!((hit_b.geometric_normal - DVec3::X).length() < 1e-5);
    assert!(
        (hit_b.material_uv[0] - 0.3).abs() < 1e-4,
        "uv.x={}",
        hit_b.material_uv[0]
    );
    assert!(
        (hit_b.material_uv[1] - 0.65).abs() < 1e-4,
        "uv.y={}",
        hit_b.material_uv[1]
    );
}

#[test]
fn off_view_uncharted_blocker_cuts_and_restores_visibility() {
    let rev = ContentHash::of(b"wp3-1-blocker");
    let build_scene = |blocker_z: f64| BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_blocker".to_owned(),
        materials: vec![
            BakeMaterial::diffuse("wall_mat", [0.7, 0.7, 0.7]),
            BakeMaterial::emissive("panel_mat", [0.0; 3], [10.0, 10.0, 10.0]),
        ],
        meshes: vec![unit_quad_mesh("quad")],
        instances: vec![
            // Receiver at z = 0
            BakeInstanceSpec {
                id: "receiver".to_owned(),
                mesh_id: "quad".to_owned(),
                material_id: "wall_mat".to_owned(),
                transform: DMat4::IDENTITY.to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
            // Glowing panel at z = 6
            BakeInstanceSpec {
                id: "panel".to_owned(),
                mesh_id: "quad".to_owned(),
                material_id: "panel_mat".to_owned(),
                transform: (DMat4::from_translation(DVec3::new(0.0, 0.0, 6.0))
                    * DMat4::from_rotation_y(std::f64::consts::PI))
                .to_cols_array(),
                emissive_source_id: Some("panel_source".to_owned()),
                casts_shadow: true,
            },
            // Fixed blocker without any lightmap chart, outside camera view.
            BakeInstanceSpec {
                id: "uncharted_blocker".to_owned(),
                mesh_id: "quad".to_owned(),
                material_id: "wall_mat".to_owned(),
                transform: DMat4::from_translation(DVec3::new(0.0, 0.0, blocker_z)).to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
        ],
        lamps: Vec::new(),
        lighting_decl: SceneLightingDecl::new("wp3_blocker", rev),
        lightmap_layout_blob: None,
        bake_settings: LightmapBakeSettings::default(),
    };

    let receiver_pt = DVec3::new(0.0, 0.0, 0.01);
    let panel_pt = DVec3::new(0.0, 0.0, 5.99);
    let mut scratch = TraceScratch::new();

    // Blocker at z = 3.0 between receiver (z = 0) and panel (z = 6) cuts the segment.
    let blocked_geom =
        SnapshotGeometry::build(&build_scene(3.0), &BTreeMap::new()).expect("build blocked");
    assert!(
        !blocked_geom.is_segment_visible(receiver_pt, panel_pt, &mut scratch),
        "blocker between receiver and panel must cut visibility"
    );

    // Moving blocker beyond the panel (z = 9.0) restores visibility.
    let clear_geom =
        SnapshotGeometry::build(&build_scene(9.0), &BTreeMap::new()).expect("build clear");
    assert!(
        clear_geom.is_segment_visible(receiver_pt, panel_pt, &mut scratch),
        "moving blocker beyond panel must restore visibility"
    );
}

#[test]
fn missing_blocker_geometry_fails_job_without_publishing_product() {
    let scratch_dir = JobScratch::new("wp3-1-missing-blocker");
    let store_root = scratch_dir.join("bake-store");
    let rev = ContentHash::of(b"wp3-1-missing");

    // Scene references a cooked mesh blob for the blocker that is NOT present in the snapshot.
    let spec = BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_missing_blocker".to_owned(),
        materials: vec![BakeMaterial::diffuse("wall_mat", [0.7, 0.7, 0.7])],
        meshes: vec![
            unit_quad_mesh("receiver_quad"),
            BakeMeshSpec {
                id: "missing_blocker_mesh".to_owned(),
                source: BakeMeshSource::CookedBlob {
                    logical_path: "meshes/missing_blocker.mesh".to_owned(),
                },
            },
        ],
        instances: vec![
            BakeInstanceSpec {
                id: "receiver".to_owned(),
                mesh_id: "receiver_quad".to_owned(),
                material_id: "wall_mat".to_owned(),
                transform: DMat4::IDENTITY.to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
            BakeInstanceSpec {
                id: "blocker".to_owned(),
                mesh_id: "missing_blocker_mesh".to_owned(),
                material_id: "wall_mat".to_owned(),
                transform: DMat4::from_translation(DVec3::new(0.0, 0.0, 2.0)).to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
        ],
        lamps: Vec::new(),
        lighting_decl: SceneLightingDecl::new("wp3_missing_blocker", rev),
        lightmap_layout_blob: None,
        bake_settings: LightmapBakeSettings::default(),
    };

    // Direct build fails immediately.
    assert!(
        SnapshotGeometry::build(&spec, &BTreeMap::new()).is_err(),
        "missing blocker blob must fail SnapshotGeometry::build"
    );

    // Out-of-process worker job also fails cleanly without publishing any product.
    let service = BakeService::new(BakeConfig {
        store_root,
        worker_binary: worker_binary(),
        default_scratch_allowance_bytes: 1024 * 1024,
        default_chunk_bytes: 4096,
    })
    .expect("create bake service");

    let input = SceneInput::new("wp3_missing_blocker", "wp3-lightmap-v1")
        .with_metadata(spec.to_metadata_bytes().expect("encode scene spec"));
    let job_ref = service
        .request(BakeRequest {
            input,
            scratch_allowance_bytes: None,
            worker_mode: WorkerMode::BakeLightmap {
                chunk_texels: 16,
                chunk_delay_ms: 0,
            },
        })
        .expect("submit bake job");

    let final_status = thrum_test_support::wait::until(
        "worker did not finish in time",
        Duration::from_secs(5),
        || {
            let status = service.status(&job_ref).expect("read status");
            (status.state != JobState::Running && status.state != JobState::Pending)
                .then_some(status)
        },
    );

    assert_eq!(final_status.state, JobState::Failed);
    assert!(
        matches!(
            final_status.failure_reason,
            Some(FailureReason::SnapshotError(_))
        ),
        "expected SnapshotError, got {:?}",
        final_status.failure_reason
    );
    assert!(final_status.published_product_hash.is_none());
    assert!(
        service
            .current_product("wp3_missing_blocker")
            .expect("query current product")
            .is_none(),
        "no product may be published when blocker geometry is missing"
    );
}

#[test]
fn many_instances_deep_tlas_resolves_every_instance_and_visibility() {
    let rev = ContentHash::of(b"wp3-1-deep-tlas");
    let count = 32usize;
    let mut instances = Vec::with_capacity(count);
    for i in 0..count {
        let x = (i as f64) * 4.0;
        instances.push(BakeInstanceSpec {
            id: format!("inst_{i:02}"),
            mesh_id: "quad".to_owned(),
            material_id: "mat".to_owned(),
            transform: DMat4::from_translation(DVec3::new(x, 0.0, 0.0)).to_cols_array(),
            emissive_source_id: None,
            casts_shadow: true,
        });
    }
    let spec = BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_deep_tlas".to_owned(),
        materials: vec![BakeMaterial::diffuse("mat", [0.5, 0.5, 0.5])],
        meshes: vec![unit_quad_mesh("quad")],
        instances,
        lamps: Vec::new(),
        lighting_decl: SceneLightingDecl::new("wp3_deep_tlas", rev),
        lightmap_layout_blob: None,
        bake_settings: LightmapBakeSettings::default(),
    };
    let geom = SnapshotGeometry::build(&spec, &BTreeMap::new()).expect("build deep tlas");
    assert!(geom.tlas_node_count() > 8, "expected multi-level TLAS");
    let mut scratch = TraceScratch::new();
    for i in 0..count {
        let x = (i as f64) * 4.0;
        let hit = geom
            .closest_hit(
                Ray::new(
                    DVec3::new(x, 0.0, 2.0),
                    DVec3::new(0.0, 0.0, -1.0),
                    1e-4,
                    10.0,
                ),
                &mut scratch,
            )
            .unwrap_or_else(|| panic!("expected hit on inst_{i:02}"));
        assert_eq!(hit.instance_id, format!("inst_{i:02}"));
        assert!(
            !geom.is_segment_visible(
                DVec3::new(x, 0.0, 2.0),
                DVec3::new(x, 0.0, -2.0),
                &mut scratch
            ),
            "inst_{i:02} must block segment across z = 0"
        );
    }
}
