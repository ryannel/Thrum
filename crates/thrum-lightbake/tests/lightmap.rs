//! WP3.3: Directional L1 SH lightmap baking with `CONTENT-LOOP`'s cooked meshes and `THRLML01`
//! lightmap layout: per-instance regions, directional normal response, chart-isolated denoising
//! and mip chains, baked vs hybrid coverage parity, and sample-count/layout revision invalidation.

use std::path::{Path, PathBuf};
use std::time::Duration;

use glam::{DMat4, DVec3};
use thrum_asset::lightmap_layout::LightmapLayout;
use thrum_asset::{AssetStore, ContentHash, Profile};
use thrum_cook::lightmap::{LayoutInstance, LayoutRequest, LayoutSettings, request_layout};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality};
use thrum_lightbake::{
    BAKE_SCENE_SCHEMA_VERSION, BakeConfig, BakeInstanceSpec, BakeLampKind, BakeLampSpec,
    BakeMaterial, BakeMeshSource, BakeMeshSpec, BakeMode, BakeRequest, BakeSceneSpec, BakeService,
    DiffuseTerm, JobState, LightSourceDecl, LightmapBakeSettings, LightmapProduct, ReceiverDecl,
    SceneBakePolicy, SceneInput, SceneLightingDecl, ShL1, SourceKind, WorkerMode,
    build_chart_isolated_mip_chain, denoise_atlas_chart_isolated,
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

struct CookedQuadLayout {
    _scratch: thrum_test_support::Scratch,
    mesh_file: PathBuf,
    layout_file: PathBuf,
    layout_bytes: Vec<u8>,
    inst_a_transform: [f64; 16],
    inst_b_transform: [f64; 16],
}

fn cook_two_instance_layout(texels_per_unit: f32) -> CookedQuadLayout {
    let scratch = thrum_test_support::Scratch::new("wp3-3-cook-layout");
    let source = scratch.join("source");
    let mesh_dir = source.join("meshes");
    std::fs::create_dir_all(&mesh_dir).expect("create mesh dir");
    write_gltf_quad(&mesh_dir, "quad", 2.0);

    let store_dir = scratch.join("cook-store");
    let config = CookConfig {
        source,
        store: store_dir.clone(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    };
    let report = Cooker::open(config)
        .expect("open cooker")
        .cook_all()
        .expect("cook quad");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let head = report.published.expect("published head");
    let store = AssetStore::new(&store_dir);
    let manifest = store.load_manifest(&head).expect("load manifest");
    let mesh_hash = manifest
        .resolve("meshes/quad", &[Profile::Portable])
        .expect("resolve quad")
        .product;

    // Two instances of the SAME cooked mesh:
    // - `panel_a`: floor at x in [0, 2], z in [0, 2], y = 0, facing +Y (lit directly by lamp)
    // - `panel_b`: floor at x in [6, 8], z in [0, 2], y = 0, facing +Y (shielded / differently lit)
    let inst_a_transform = DMat4::IDENTITY.to_cols_array();
    let inst_b_transform = DMat4::from_translation(DVec3::new(6.0, 0.0, 0.0)).to_cols_array();

    let cas = Cas::open(&store_dir, Durability::Process).expect("open cas");
    let layout_report = request_layout(
        &cas,
        &LayoutRequest {
            settings: LayoutSettings {
                texels_per_unit,
                atlas_limit: 256,
                max_levels: 3,
                padding: 1,
            },
            instances: vec![
                LayoutInstance {
                    id: "inst_a".to_owned(),
                    mesh: mesh_hash,
                    transform: inst_a_transform,
                },
                LayoutInstance {
                    id: "inst_b".to_owned(),
                    mesh: mesh_hash,
                    transform: inst_b_transform,
                },
            ],
        },
    )
    .expect("request CONTENT-LOOP lightmap layout");

    let mesh_bytes = store.map(&mesh_hash).expect("load cooked mesh bytes");
    let layout_bytes = store
        .map(&layout_report.product)
        .expect("load layout bytes");

    let export_dir = scratch.join("export");
    std::fs::create_dir_all(&export_dir).expect("create export dir");
    let mesh_file = export_dir.join("quad.mesh");
    let layout_file = export_dir.join("scene.lightmap_layout");
    std::fs::write(&mesh_file, mesh_bytes.as_ref()).expect("write mesh blob");
    std::fs::write(&layout_file, layout_bytes.as_ref()).expect("write layout blob");

    CookedQuadLayout {
        _scratch: scratch,
        mesh_file,
        layout_file,
        layout_bytes: layout_bytes.as_ref().to_vec(),
        inst_a_transform,
        inst_b_transform,
    }
}

fn run_bake_to_completion(
    service: &BakeService,
    input: SceneInput,
) -> (ContentHash, LightmapProduct) {
    let job_ref = service
        .request(BakeRequest {
            input,
            scratch_allowance_bytes: Some(16 * 1024 * 1024),
            worker_mode: WorkerMode::BakeLightmap {
                chunk_texels: 64,
                chunk_delay_ms: 0,
            },
        })
        .expect("request lightmap bake");

    let final_status =
        thrum_test_support::wait::until("lightmap bake timed out", Duration::from_secs(10), || {
            let status = service.status(&job_ref).expect("poll status");
            (status.state != JobState::Running && status.state != JobState::Pending)
                .then_some(status)
        });
    assert_eq!(
        final_status.state,
        JobState::Completed,
        "bake failed: {:?}",
        final_status.failure_reason
    );
    let rev = job_ref.revision_hash().expect("parse revision");
    let product = service
        .load_lightmap_product(rev)
        .expect("load lightmap product")
        .expect("lightmap product must exist");
    (rev, product)
}

fn make_two_instance_scene(
    cooked: &CookedQuadLayout,
    mode: BakeMode,
    samples_per_texel: u32,
) -> SceneInput {
    let placeholder_rev = ContentHash::of(b"placeholder");
    let mut decl = SceneLightingDecl::new("wp3_lightmap", placeholder_rev);
    decl.policy = SceneBakePolicy {
        mode,
        direct_diffuse_safe: true,
    };
    decl.receivers = vec![
        ReceiverDecl::static_receiver("inst_a"),
        ReceiverDecl::static_receiver("inst_b"),
    ];
    decl.sources = vec![LightSourceDecl::static_source(
        "side_lamp",
        SourceKind::Lamp,
    )];

    // Add a tall reflector wall beside inst_a (x = 0, y in [0, 3], z in [0, 2], facing +X) so
    // bounce light exists in both Baked and Hybrid modes, plus a divider at x = 4 blocking inst_b.
    let spec = BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "wp3_lightmap".to_owned(),
        materials: vec![
            BakeMaterial::diffuse("neutral", [0.8, 0.8, 0.8]),
            BakeMaterial::diffuse("warm_wall", [0.9, 0.45, 0.2]),
            BakeMaterial::diffuse("divider", [0.05, 0.05, 0.05]),
        ],
        meshes: vec![
            BakeMeshSpec {
                id: "quad".to_owned(),
                source: BakeMeshSource::CookedBlob {
                    logical_path: "meshes/quad.mesh".to_owned(),
                },
            },
            BakeMeshSpec {
                id: "reflector_wall".to_owned(),
                source: BakeMeshSource::Inline {
                    positions: vec![
                        [0.0, 0.0, 2.0],
                        [0.0, 0.0, 0.0],
                        [0.0, 3.0, 0.0],
                        [0.0, 3.0, 2.0],
                    ],
                    normals: vec![[1.0, 0.0, 0.0]; 4],
                    uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    indices: vec![0, 1, 2, 0, 2, 3],
                },
            },
            BakeMeshSpec {
                id: "divider_wall".to_owned(),
                source: BakeMeshSource::Inline {
                    positions: vec![
                        [4.0, 0.0, -2.0],
                        [4.0, 0.0, 4.0],
                        [4.0, 6.0, 4.0],
                        [4.0, 6.0, -2.0],
                    ],
                    normals: vec![[1.0, 0.0, 0.0]; 4],
                    uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    indices: vec![0, 1, 2, 0, 2, 3],
                },
            },
        ],
        instances: vec![
            BakeInstanceSpec {
                id: "inst_a".to_owned(),
                mesh_id: "quad".to_owned(),
                material_id: "neutral".to_owned(),
                transform: cooked.inst_a_transform,
                emissive_source_id: None,
                casts_shadow: true,
            },
            BakeInstanceSpec {
                id: "inst_b".to_owned(),
                mesh_id: "quad".to_owned(),
                material_id: "neutral".to_owned(),
                transform: cooked.inst_b_transform,
                emissive_source_id: None,
                casts_shadow: true,
            },
            BakeInstanceSpec {
                id: "reflector".to_owned(),
                mesh_id: "reflector_wall".to_owned(),
                material_id: "warm_wall".to_owned(),
                transform: DMat4::IDENTITY.to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
            BakeInstanceSpec {
                id: "divider".to_owned(),
                mesh_id: "divider_wall".to_owned(),
                material_id: "divider".to_owned(),
                transform: DMat4::IDENTITY.to_cols_array(),
                emissive_source_id: None,
                casts_shadow: true,
            },
        ],
        lamps: vec![BakeLampSpec {
            source_id: "side_lamp".to_owned(),
            kind: BakeLampKind::Point {
                // Side-lighting inst_a from +X at low elevation so tilting normal toward +X vs -X
                // shows clear directional SH response.
                position: [2.8, 0.8, 1.0],
                intensity: [24.0, 24.0, 24.0],
                radius: 0.0,
            },
        }],
        lighting_decl: decl,
        lightmap_layout_blob: Some("layout/scene.lightmap_layout".to_owned()),
        bake_settings: LightmapBakeSettings {
            samples_per_texel,
            max_bounces: 2,
            denoise: true,
            seed: 123,
        },
    };

    SceneInput::new("wp3_lightmap", "wp3-lightmap-v1")
        .with_metadata(spec.to_metadata_bytes().expect("encode spec"))
        .with_source_file("meshes/quad.mesh", &cooked.mesh_file)
        .with_source_file("layout/scene.lightmap_layout", &cooked.layout_file)
}

#[test]
fn directional_sh_per_instance_regions_baked_vs_hybrid_and_invalidation() {
    let cooked_low = cook_two_instance_layout(4.0);
    let layout = LightmapLayout::open(&cooked_low.layout_bytes).expect("open layout");

    let store_scratch = thrum_test_support::Scratch::new("wp3-3-bake-store");
    let service = BakeService::new(BakeConfig {
        store_root: store_scratch.join("bake-store"),
        worker_binary: worker_binary(),
        default_scratch_allowance_bytes: 16 * 1024 * 1024,
        default_chunk_bytes: 4096,
    })
    .expect("create bake service");

    // 1. Baked mode (direct diffuse safe): direct + indirect covered.
    let (rev_baked, baked_product) = run_bake_to_completion(
        &service,
        make_two_instance_scene(&cooked_low, BakeMode::Baked, 32),
    );
    assert!(
        baked_product
            .meta
            .coverage
            .covers("inst_a", "side_lamp", DiffuseTerm::DirectDiffuse)
    );
    assert!(baked_product.meta.coverage.covers(
        "inst_a",
        "side_lamp",
        DiffuseTerm::IndirectDiffuse
    ));

    // Two instances of the SAME mesh decode from their own regions with distinct illumination:
    // inst_a is lit; inst_b is behind the divider and dark.
    let irr_a = baked_product
        .sample_hit_irradiance(&layout, "inst_a", 0, [0.33, 0.33], 0, DVec3::Y)
        .expect("sample inst_a");
    let irr_b = baked_product
        .sample_hit_irradiance(&layout, "inst_b", 0, [0.33, 0.33], 0, DVec3::Y)
        .expect("sample inst_b");
    assert!(
        irr_a[0] > 1.0,
        "lit instance A must decode bright irradiance: {irr_a:?}"
    );
    assert!(
        irr_b[0] < 1e-4,
        "shielded instance B must read its own dark region: {irr_b:?}"
    );

    // 2. Directional L1 SH normal response at side-lit texel:
    // Lamp is at +X relative to inst_a. Tilting normal toward +X gives strictly more light than
    // tilting away toward -X.
    let n_toward = DVec3::new(0.6, 0.8, 0.0).normalize();
    let n_away = DVec3::new(-0.6, 0.8, 0.0).normalize();
    let irr_toward = baked_product
        .sample_hit_irradiance(&layout, "inst_a", 0, [0.33, 0.33], 0, n_toward)
        .expect("sample toward");
    let irr_away = baked_product
        .sample_hit_irradiance(&layout, "inst_a", 0, [0.33, 0.33], 0, n_away)
        .expect("sample away");
    assert!(
        irr_toward[0] > irr_away[0] * 1.25,
        "tilting shading normal toward side light must increase irradiance: toward={irr_toward:?}, away={irr_away:?}"
    );

    // 3. Hybrid mode: coverage contains ONLY indirect bounce (no direct), and irradiance is
    //    strictly lower than Baked while remaining nonzero from the warm reflector wall bounce.
    let (_rev_hybrid, hybrid_product) = run_bake_to_completion(
        &service,
        make_two_instance_scene(&cooked_low, BakeMode::Hybrid, 32),
    );
    assert!(!hybrid_product.meta.coverage.covers(
        "inst_a",
        "side_lamp",
        DiffuseTerm::DirectDiffuse
    ));
    assert!(hybrid_product.meta.coverage.covers(
        "inst_a",
        "side_lamp",
        DiffuseTerm::IndirectDiffuse
    ));
    let irr_hybrid = hybrid_product
        .sample_hit_irradiance(&layout, "inst_a", 0, [0.33, 0.33], 0, DVec3::Y)
        .expect("sample hybrid");
    assert!(
        irr_hybrid[0] > 0.02 && irr_hybrid[0] < irr_a[0] * 0.5,
        "hybrid must hold bounce only (nonzero, much smaller than baked direct+indirect): hybrid={irr_hybrid:?}, baked={irr_a:?}"
    );

    // 4. Changing sample count changes work done AND lighting revision.
    let (rev_more_spp, more_spp_product) = run_bake_to_completion(
        &service,
        make_two_instance_scene(&cooked_low, BakeMode::Baked, 64),
    );
    assert_ne!(rev_baked, rev_more_spp);
    assert!(
        more_spp_product.meta.total_samples_traced > baked_product.meta.total_samples_traced,
        "higher sample count must increase samples traced"
    );
    assert!(
        more_spp_product.meta.total_rays_traced > baked_product.meta.total_rays_traced,
        "higher sample count must increase rays traced"
    );

    // 5. A different layout (higher texel density) invalidates the old product at activation.
    let cooked_high = cook_two_instance_layout(6.0);
    let (rev_new_layout, _) = run_bake_to_completion(
        &service,
        make_two_instance_scene(&cooked_high, BakeMode::Baked, 32),
    );
    assert_ne!(rev_baked, rev_new_layout);
    assert!(
        service
            .activate("wp3_lightmap", rev_new_layout, rev_baked)
            .is_err(),
        "old layout product must be rejected once layout changes"
    );
    assert!(
        service
            .activate("wp3_lightmap", rev_new_layout, rev_new_layout)
            .is_ok()
    );
}

#[test]
fn denoising_reduces_variance_and_adjacent_chart_edits_never_bleed_through_denoise_or_mips() {
    let cooked = cook_two_instance_layout(4.0);
    let layout = LightmapLayout::open(&cooked.layout_bytes).expect("open layout");
    assert_eq!(layout.atlases().len(), 1);
    let atlas = layout.atlases()[0];
    let charts = layout.charts();
    assert!(charts.len() >= 2, "expected at least two distinct charts");

    let (w, h) = (atlas.width as usize, atlas.height as usize);
    let mut owner = vec![u32::MAX; w * h];
    let mut covered = vec![false; w * h];
    let mut positions = vec![DVec3::ZERO; w * h];
    let normals = vec![DVec3::Y; w * h];

    for (c_idx, chart) in charts.iter().enumerate() {
        let [ax, ay, aw, ah] = chart.allocation.map(|v| v as usize);
        for y in ay..ay + ah {
            for x in ax..ax + aw {
                owner[y * w + x] = u32::try_from(c_idx).expect("chart index fits u32");
            }
        }
        let [ix, iy, iw, ih] = chart.interior.map(|v| v as usize);
        for y in iy..iy + ih {
            for x in ix..ix + iw {
                let idx = y * w + x;
                covered[idx] = true;
                positions[idx] = DVec3::new((x - ix) as f64 * 0.25, 0.0, (y - iy) as f64 * 0.25);
            }
        }
    }

    // Fill chart 0 with noisy uniform irradiance (mean ~ 1.0, alternating +/- 0.25) and chart 1
    // with two very different values (0.1 vs 100.0).
    let make_input = |chart1_val: f32| {
        let mut sh = vec![ShL1::ZERO; w * h];
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if !covered[idx] {
                    continue;
                }
                let mut v = ShL1::ZERO;
                if owner[idx] == 0 {
                    let noise = if (x + y) % 2 == 0 { 0.25 } else { -0.25 };
                    v.add_directional([1.0 + noise; 3], DVec3::Y);
                } else {
                    v.add_directional([f64::from(chart1_val); 3], DVec3::Y);
                }
                sh[idx] = v;
            }
        }
        sh
    };

    let input_a = make_input(0.1);
    let input_b = make_input(100.0);

    let denoised_a =
        denoise_atlas_chart_isolated(w, h, &owner, &covered, &positions, &normals, &input_a);
    let denoised_b =
        denoise_atlas_chart_isolated(w, h, &owner, &covered, &positions, &normals, &input_b);

    // 1. Denoising strictly reduces variance on the noisy uniformly lit patch (chart 0).
    let variance = |buf: &[ShL1]| -> f64 {
        let vals: Vec<f64> = (0..w * h)
            .filter(|&i| owner[i] == 0 && covered[i])
            .map(|i| f64::from(buf[i].evaluate_irradiance(DVec3::Y)[0]))
            .collect();
        let mean = vals.iter().sum::<f64>() / vals.len() as f64;
        vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64
    };
    let var_before = variance(&input_a);
    let var_after = variance(&denoised_a);
    assert!(
        var_after < var_before * 0.25,
        "denoising must substantially reduce variance: before={var_before}, after={var_after}"
    );

    // 2. Changing only chart 1 leaves chart 0 bit-for-bit identical after denoising AND across
    //    every usable mip level (0..charts[0].levels).
    let mips_a = build_chart_isolated_mip_chain(
        atlas.width,
        atlas.height,
        atlas.levels,
        charts,
        &owner,
        &covered,
        &denoised_a,
    );
    let mips_b = build_chart_isolated_mip_chain(
        atlas.width,
        atlas.height,
        atlas.levels,
        charts,
        &owner,
        &covered,
        &denoised_b,
    );

    let chart0 = charts[0];
    for level in 0..chart0.levels as usize {
        let shift = level;
        let x0 = (chart0.allocation[0] as usize) >> shift;
        let y0 = (chart0.allocation[1] as usize) >> shift;
        let cw = (chart0.allocation[2] as usize) >> shift;
        let ch = (chart0.allocation[3] as usize) >> shift;
        let mw = mips_a[level].width as usize;
        for y in y0..y0 + ch {
            for x in x0..x0 + cw {
                let idx = y * mw + x;
                assert_eq!(
                    mips_a[level].texels[idx], mips_b[level].texels[idx],
                    "chart 0 texel ({x}, {y}) at mip {level} changed when only chart 1 changed"
                );
            }
        }
    }
}
