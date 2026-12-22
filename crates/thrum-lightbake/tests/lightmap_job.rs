//! WP3.4: Real lightmap worker yielding across all 7 foreground signals without exposing a
//! partial lightmap, and superseding a paused job with an edited scene.

use std::path::{Path, PathBuf};
use std::time::Duration;

use glam::{DMat4, DVec3};
use thrum_asset::{AssetStore, ContentHash, Profile};
use thrum_cook::lightmap::{LayoutInstance, LayoutRequest, LayoutSettings, request_layout};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality};
use thrum_lightbake::{
    BAKE_SCENE_SCHEMA_VERSION, BakeConfig, BakeInstanceSpec, BakeLampKind, BakeLampSpec,
    BakeMaterial, BakeMeshSource, BakeMeshSpec, BakeMode, BakeRequest, BakeSceneSpec, BakeService,
    ForegroundSignalKind, JobState, LightSourceDecl, LightmapBakeSettings, ReceiverDecl,
    SceneBakePolicy, SceneInput, SceneLightingDecl, SourceKind, WorkerMode,
};

fn worker_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_thrum-lightbake-worker"))
}

fn write_gltf_quad(dir: &Path, name: &str, size: f32) {
    let positions: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, size],
        [size, 0.0, size],
        [size, 0.0, 0.0],
    ];
    let uvs: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];

    let mut bin = Vec::new();
    bin.extend_from_slice(bytemuck::cast_slice(&positions));
    let uv_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&uvs));
    let idx_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&indices));

    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2}}]}}],
"buffers":[{{"uri":"{name}.bin","byteLength":{len}}}],
"bufferViews":[
  {{"buffer":0,"byteOffset":0,"byteLength":{uv_offset}}},
  {{"buffer":0,"byteOffset":{uv_offset},"byteLength":{uv_len}}},
  {{"buffer":0,"byteOffset":{idx_offset},"byteLength":{idx_len}}}
],
"accessors":[
  {{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[{size},0,{size}]}},
  {{"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"}},
  {{"bufferView":2,"componentType":5125,"count":6,"type":"SCALAR"}}
]}}"#,
        len = bin.len(),
        uv_len = idx_offset - uv_offset,
        idx_len = bin.len() - idx_offset,
    );
    std::fs::write(dir.join(format!("{name}.bin")), &bin).expect("write bin");
    std::fs::write(dir.join(format!("{name}.gltf")), &json).expect("write gltf");
}

fn prepare_chunked_scene(
    scratch: &thrum_test_support::Scratch,
    scene_id: &str,
    lamp_intensity: [f32; 3],
) -> SceneInput {
    let source = scratch.join(format!("source-{scene_id}"));
    let mesh_dir = source.join("meshes");
    std::fs::create_dir_all(&mesh_dir).expect("create mesh dir");
    write_gltf_quad(&mesh_dir, "floor", 2.0);

    let cook_store = scratch.join(format!("cook-{scene_id}"));
    let report = Cooker::open(CookConfig {
        source,
        store: cook_store.clone(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker")
    .cook_all()
    .expect("cook floor");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let store = AssetStore::new(&cook_store);
    let head = report
        .published
        .or_else(|| store.read_head().expect("read head"))
        .expect("head");
    let manifest = store.load_manifest(&head).expect("manifest");
    let mesh_hash = manifest
        .resolve("meshes/floor", &[Profile::Portable])
        .expect("resolve floor")
        .product;

    let cas = Cas::open(&cook_store, Durability::Process).expect("open cas");
    let layout_report = request_layout(
        &cas,
        &LayoutRequest {
            settings: LayoutSettings {
                texels_per_unit: 4.0,
                atlas_limit: 256,
                max_levels: 3,
                padding: 1,
            },
            instances: vec![LayoutInstance {
                id: "floor".to_owned(),
                mesh: mesh_hash,
                transform: DMat4::IDENTITY.to_cols_array(),
            }],
        },
    )
    .expect("request layout");

    let export = scratch.join(format!("export-{scene_id}"));
    std::fs::create_dir_all(&export).expect("export dir");
    let mesh_file = export.join("floor.mesh");
    let layout_file = export.join("scene.lightmap_layout");
    std::fs::write(
        &mesh_file,
        store.map(&mesh_hash).expect("mesh bytes").as_ref(),
    )
    .expect("write mesh");
    std::fs::write(
        &layout_file,
        store
            .map(&layout_report.product)
            .expect("layout bytes")
            .as_ref(),
    )
    .expect("write layout");

    let mut decl = SceneLightingDecl::new(scene_id, ContentHash::of(b"placeholder"));
    decl.policy = SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    };
    decl.receivers = vec![ReceiverDecl::static_receiver("floor")];
    decl.sources = vec![LightSourceDecl::static_source("lamp", SourceKind::Lamp)];

    let spec = BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: scene_id.to_owned(),
        materials: vec![BakeMaterial::diffuse("neutral", [0.8, 0.8, 0.8])],
        meshes: vec![BakeMeshSpec {
            id: "floor_mesh".to_owned(),
            source: BakeMeshSource::CookedBlob {
                logical_path: "meshes/floor.mesh".to_owned(),
            },
        }],
        instances: vec![BakeInstanceSpec {
            id: "floor".to_owned(),
            mesh_id: "floor_mesh".to_owned(),
            material_id: "neutral".to_owned(),
            transform: DMat4::IDENTITY.to_cols_array(),
            emissive_source_id: None,
            casts_shadow: true,
        }],
        lamps: vec![BakeLampSpec {
            source_id: "lamp".to_owned(),
            kind: BakeLampKind::Point {
                position: [1.0, 1.5, 1.0],
                intensity: lamp_intensity,
                radius: 0.0,
            },
        }],
        lighting_decl: decl,
        lightmap_layout_blob: Some("layout/scene.lightmap_layout".to_owned()),
        bake_settings: LightmapBakeSettings {
            samples_per_texel: 16,
            max_bounces: 1,
            denoise: true,
            seed: 5,
        },
    };

    SceneInput::new(scene_id, "wp3-lightmap-v1")
        .with_metadata(spec.to_metadata_bytes().expect("encode spec"))
        .with_source_file("meshes/floor.mesh", mesh_file)
        .with_source_file("layout/scene.lightmap_layout", layout_file)
}

#[test]
fn real_worker_yields_on_all_seven_foreground_signals_without_exposing_partial_lightmap() {
    let scratch = thrum_test_support::Scratch::new("wp3-4-yield");
    let service = BakeService::new(BakeConfig {
        store_root: scratch.join("bake-store"),
        worker_binary: worker_binary(),
        default_scratch_allowance_bytes: 16 * 1024 * 1024,
        default_chunk_bytes: 4096,
    })
    .expect("create bake service");

    let input = prepare_chunked_scene(&scratch, "yield_scene", [12.0, 12.0, 12.0]);
    // 2m x 2m at 4 tpu = 64+ covered texels; chunk_texels = 4 yields ~16+ chunks.
    // Raise the first signal BEFORE starting so we step cleanly through all 7 signals.
    service
        .set_foreground_signal(ForegroundSignalKind::Input)
        .expect("set input signal");

    let job_ref = service
        .request(BakeRequest {
            input,
            scratch_allowance_bytes: Some(16 * 1024 * 1024),
            worker_mode: WorkerMode::BakeLightmap {
                chunk_texels: 4,
                chunk_delay_ms: 25,
            },
        })
        .expect("request bake");
    let rev = job_ref.revision_hash().expect("rev");

    for &signal in &ForegroundSignalKind::ALL {
        service
            .set_foreground_signal(signal)
            .expect("raise foreground signal");

        // Wait until the worker observes the signal and enters paused state at a chunk boundary.
        let paused_chunks = thrum_test_support::wait::until(
            &format!("worker did not pause for signal {signal:?}"),
            Duration::from_secs(4),
            || {
                let st = service.status(&job_ref).expect("status");
                assert_eq!(
                    st.state,
                    JobState::Running,
                    "job must stay running while paused"
                );
                assert!(
                    service
                        .current_product("yield_scene")
                        .expect("prod")
                        .is_none(),
                    "no partial lightmap may be exposed while paused for {signal:?}"
                );
                assert!(
                    service.load_lightmap_product(rev).expect("lm").is_none(),
                    "no partial binary lightmap may be exposed while paused for {signal:?}"
                );
                st.paused_for_foreground.then_some(st.chunks_completed)
            },
        );

        // Confirm progress stops completely while the signal stays raised.
        std::thread::sleep(Duration::from_millis(80));
        let still_paused = service.status(&job_ref).expect("status while paused");
        assert!(still_paused.paused_for_foreground);
        assert_eq!(
            still_paused.chunks_completed, paused_chunks,
            "chunks_completed must not advance while {signal:?} is active"
        );

        // Clear the signal and verify progress resumes by at least one chunk.
        service
            .clear_foreground_signal(signal)
            .expect("clear foreground signal");
        thrum_test_support::wait::until(
            &format!("worker did not resume after clearing {signal:?}"),
            Duration::from_secs(4),
            || {
                let st = service.status(&job_ref).expect("status after clear");
                (st.chunks_completed > paused_chunks || st.state == JobState::Completed)
                    .then_some(())
            },
        );
    }

    // Let the remaining chunks finish and verify a complete valid candidate is published.
    let final_status = thrum_test_support::wait::until(
        "job did not complete after signals cleared",
        Duration::from_secs(6),
        || {
            let st = service.status(&job_ref).expect("final status");
            (st.state != JobState::Running).then_some(st)
        },
    );
    assert_eq!(final_status.state, JobState::Completed);
    assert!(final_status.chunks_completed >= 7);
    let product = service
        .load_lightmap_product(rev)
        .expect("load final lightmap")
        .expect("complete candidate must be published");
    assert!(product.meta.total_texels_traced > 0);
    assert!(product.meta.total_rays_traced > 0);
}

#[test]
fn superseded_paused_job_cannot_become_current_when_released() {
    let scratch = thrum_test_support::Scratch::new("wp3-4-supersede");
    let service = BakeService::new(BakeConfig {
        store_root: scratch.join("bake-store"),
        worker_binary: worker_binary(),
        default_scratch_allowance_bytes: 16 * 1024 * 1024,
        default_chunk_bytes: 4096,
    })
    .expect("create bake service");

    let input_v1 = prepare_chunked_scene(&scratch, "supersede_scene", [10.0, 2.0, 2.0]);
    let input_v2 = prepare_chunked_scene(&scratch, "supersede_scene", [2.0, 2.0, 20.0]);

    // Pause job 1 at a chunk boundary via Save signal.
    service
        .set_foreground_signal(ForegroundSignalKind::Save)
        .expect("set save signal");
    let job_v1 = service
        .request(BakeRequest {
            input: input_v1,
            scratch_allowance_bytes: Some(16 * 1024 * 1024),
            worker_mode: WorkerMode::BakeLightmap {
                chunk_texels: 4,
                chunk_delay_ms: 20,
            },
        })
        .expect("request v1");
    let rev_v1 = job_v1.revision_hash().expect("rev v1");

    thrum_test_support::wait::until("v1 did not pause", Duration::from_secs(4), || {
        let st = service.status(&job_v1).expect("status v1");
        st.paused_for_foreground.then_some(())
    });

    // Supersede the paused v1 job with an edited v2 scene.
    let job_v2 = service
        .request(BakeRequest {
            input: input_v2,
            scratch_allowance_bytes: Some(16 * 1024 * 1024),
            worker_mode: WorkerMode::BakeLightmap {
                chunk_texels: 32,
                chunk_delay_ms: 0,
            },
        })
        .expect("request v2");
    let rev_v2 = job_v2.revision_hash().expect("rev v2");
    assert_ne!(rev_v1, rev_v2);

    // Release the foreground signal: v1 must end Superseded (never current), and v2 must be
    // promoted off the foreground path and publish as current.
    service
        .clear_foreground_signal(ForegroundSignalKind::Save)
        .expect("clear save signal");

    let (st1, st2) = thrum_test_support::wait::until(
        "jobs did not settle after clearing Save signal",
        Duration::from_secs(8),
        || {
            let s1 = service.status(&job_v1).expect("status v1");
            let s2 = service.status(&job_v2).expect("status v2");
            (s1.state != JobState::Running
                && s2.state != JobState::Running
                && s2.state != JobState::Pending)
                .then_some((s1, s2))
        },
    );

    assert_eq!(st1.state, JobState::Superseded);
    assert!(st1.published_product_hash.is_none());
    assert_eq!(st2.state, JobState::Completed);

    let current = service
        .current_product("supersede_scene")
        .expect("current product")
        .expect("v2 must be current");
    assert_eq!(current.lighting_revision, rev_v2.to_hex());
    assert!(
        service.activate("supersede_scene", rev_v2, rev_v1).is_err(),
        "old v1 revision must be refused at activation"
    );
    let lm_v2 = service
        .load_lightmap_product(rev_v2)
        .expect("load v2")
        .expect("v2 lightmap must exist");
    // Sanity check that v2 is blue-dominant (from its blue lamp), not v1's red lamp.
    let center_irr = lm_v2.sample_irradiance(0, 0, [0.5, 0.5], DVec3::Y);
    assert!(center_irr[2] >= center_irr[0]);
}
