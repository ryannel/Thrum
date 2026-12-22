//! WP3.3: Directional L1 SH lightmap baking with `CONTENT-LOOP`'s cooked meshes and `THRLML01`
//! lightmap layout: per-instance regions, directional normal response, chart-isolated denoising
//! and mip chains, baked vs hybrid coverage parity, and sample-count/layout revision invalidation.

use std::path::{Path, PathBuf};
use std::time::Duration;

use glam::{DMat4, DVec2, DVec3};
use thrum_asset::lightmap_layout::LightmapLayout;
use thrum_asset::{AssetStore, ContentHash, Profile};
use thrum_cook::lightmap::{LayoutInstance, LayoutRequest, LayoutSettings, request_layout};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality};
use thrum_lightbake::{
    BAKE_SCENE_SCHEMA_VERSION, BakeConfig, BakeInstanceSpec, BakeLampKind, BakeLampSpec,
    BakeMaterial, BakeMeshSource, BakeMeshSpec, BakeMode, BakeRequest, BakeSceneSpec, BakeService,
    DiffuseTerm, JobState, LightSourceDecl, LightmapBakeSession, LightmapBakeSettings,
    LightmapProduct, Ray, ReceiverDecl, SceneBakePolicy, SceneInput, SceneLightingDecl, ShL1,
    SnapshotGeometry, SourceKind, TraceScratch, TracedTexels, WorkerMode,
    build_chart_isolated_mip_chain, denoise_atlas_chart_isolated,
};

use crate::job::JobScratch;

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
    // Far enough apart that `inst_b` has light of its own.
    cook_quads_apart(texels_per_unit, 6.0)
}

fn cook_quads_apart(texels_per_unit: f32, inst_b_x: f64) -> CookedQuadLayout {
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
    // - `inst_a`: floor at x in [0, 2], z in [0, 2], y = 0, facing +Y
    // - `inst_b`: the same floor moved along x by `inst_b_x`
    let inst_a_transform = DMat4::IDENTITY.to_cols_array();
    let inst_b_transform = DMat4::from_translation(DVec3::new(inst_b_x, 0.0, 0.0)).to_cols_array();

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

    let store_scratch = JobScratch::new("wp3-3-bake-store");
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

    let texels = TracedTexels {
        width: w,
        height: h,
        owner: &owner,
        covered: &covered,
        positions: &positions,
        normals: &normals,
        offsets: &vec![DVec2::ZERO; w * h],
    };
    let (denoised_a, filled) = denoise_atlas_chart_isolated(&texels, 64, &input_a);
    let (denoised_b, _) = denoise_atlas_chart_isolated(&texels, 64, &input_b);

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
        &filled,
        &denoised_a,
    );
    let mips_b = build_chart_isolated_mip_chain(
        atlas.width,
        atlas.height,
        atlas.levels,
        charts,
        &owner,
        &filled,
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

/// An open floor of two `inst_a`/`inst_b` quads that meet at x = 2, plus whatever the case adds.
fn floor_scene(cooked: &CookedQuadLayout, samples_per_texel: u32, seed: u64) -> BakeSceneSpec {
    let mut decl = SceneLightingDecl::new("joined_floor", ContentHash::of(b"placeholder"));
    decl.policy = SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    };
    decl.receivers = ["inst_a", "inst_b"]
        .map(ReceiverDecl::static_receiver)
        .to_vec();
    let floor = |id: &str, transform| BakeInstanceSpec {
        id: id.to_owned(),
        mesh_id: "quad".to_owned(),
        material_id: "neutral".to_owned(),
        transform,
        emissive_source_id: None,
        casts_shadow: true,
    };
    BakeSceneSpec {
        schema_version: BAKE_SCENE_SCHEMA_VERSION,
        scene_id: "joined_floor".to_owned(),
        materials: vec![BakeMaterial::diffuse("neutral", [0.8, 0.8, 0.8])],
        meshes: vec![BakeMeshSpec {
            id: "quad".to_owned(),
            source: BakeMeshSource::CookedBlob {
                logical_path: "meshes/quad.mesh".to_owned(),
            },
        }],
        instances: vec![
            floor("inst_a", cooked.inst_a_transform),
            floor("inst_b", cooked.inst_b_transform),
        ],
        lamps: Vec::new(),
        lighting_decl: decl,
        lightmap_layout_blob: Some("layout/scene.lightmap_layout".to_owned()),
        bake_settings: LightmapBakeSettings {
            samples_per_texel,
            max_bounces: 1,
            denoise: true,
            seed,
        },
    }
}

fn add_inline_quad(
    spec: &mut BakeSceneSpec,
    id: &str,
    material: BakeMaterial,
    positions: [[f32; 3]; 4],
    emissive_source_id: Option<&str>,
) {
    spec.meshes.push(BakeMeshSpec {
        id: id.to_owned(),
        source: BakeMeshSource::Inline {
            positions: positions.to_vec(),
            normals: vec![[0.0, 1.0, 0.0]; 4],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
        },
    });
    spec.instances.push(BakeInstanceSpec {
        id: id.to_owned(),
        mesh_id: id.to_owned(),
        material_id: material.id.clone(),
        transform: DMat4::IDENTITY.to_cols_array(),
        emissive_source_id: emissive_source_id.map(str::to_owned),
        casts_shadow: true,
    });
    spec.materials.push(material);
}

fn bake_in_process(cooked: &CookedQuadLayout, spec: &BakeSceneSpec) -> LightmapProduct {
    let blobs = [
        ("meshes/quad.mesh", &cooked.mesh_file),
        ("layout/scene.lightmap_layout", &cooked.layout_file),
    ]
    .map(|(name, file)| (name.to_owned(), std::fs::read(file).expect("read blob")))
    .into();
    let mut session = LightmapBakeSession::prepare(spec, &blobs, ContentHash::of(b"in-process"))
        .expect("prepare bake");
    while session.trace_chunk(256) > 0 {}
    session.finish()
}

/// Upward irradiance the product gives the surface straight below `(x, 1, z)`.
fn light_below(
    geometry: &SnapshotGeometry,
    layout: &LightmapLayout<'_>,
    product: &LightmapProduct,
    level: usize,
    x: f64,
    z: f64,
) -> f64 {
    let down = Ray::new(DVec3::new(x, 1.0, z), DVec3::NEG_Y, 1e-6, 10.0);
    let hit = geometry
        .closest_hit(down, &mut TraceScratch::new())
        .expect("floor below");
    let irradiance = product
        .sample_hit_irradiance(
            layout,
            &hit.instance_id,
            hit.triangle_index as usize,
            hit.barycentric,
            level,
            DVec3::Y,
        )
        .expect("laid-out floor");
    f64::from(irradiance[0])
}

fn snapshot_geometry(cooked: &CookedQuadLayout, spec: &BakeSceneSpec) -> SnapshotGeometry {
    let mesh = std::fs::read(&cooked.mesh_file).expect("read mesh");
    SnapshotGeometry::build(spec, &[("meshes/quad.mesh".to_owned(), mesh)].into())
        .expect("snapshot geometry")
}

/// Direct light from a small lamp carries no noise, so any step at the join is the baker's own bias.
#[test]
fn charts_that_meet_agree_on_the_light_at_their_shared_edge() {
    // 6.2 texels per metre leaves each 2 m chart part-covered texels at its edges.
    let cooked = cook_quads_apart(6.2, 2.0);
    let layout = LightmapLayout::open(&cooked.layout_bytes).expect("open layout");
    let mut spec = floor_scene(&cooked, 4, 1);
    spec.lamps.push(BakeLampSpec {
        source_id: "lamp".to_owned(),
        kind: BakeLampKind::Point {
            // Off to one side, so the light is falling steeply where the charts meet.
            position: [0.8, 1.5, 1.0],
            intensity: [10.0; 3],
            radius: 0.0,
        },
    });
    spec.lighting_decl.sources = vec![LightSourceDecl::static_source("lamp", SourceKind::Lamp)];
    let geometry = snapshot_geometry(&cooked, &spec);
    let product = bake_in_process(&cooked, &spec);

    assert!(layout.charts().iter().all(|chart| chart.levels >= 2));
    // Averaging in place of fitting a plane steps by a quarter at level 0. Texels twice the size
    // follow the falling light less closely, as they do in a layout with half the density.
    for (level, limit) in [(0, 0.015), (1, 0.04)] {
        for z in [0.2, 0.6, 1.0, 1.4, 1.8] {
            let west = light_below(&geometry, &layout, &product, level, 2.0 - 1e-6, z);
            let east = light_below(&geometry, &layout, &product, level, 2.0 + 1e-6, z);
            let step = (east - west).abs() / f64::midpoint(east, west);
            assert!(
                step < limit,
                "step of {step:.4} at z {z}, level {level}: west {west}, east {east}"
            );
        }
    }
}

/// Two bakes that differ only in their random numbers must light a sheltered floor alike.
#[test]
fn independent_bakes_of_soft_light_agree() {
    let cooked = cook_quads_apart(3.3, 2.0);
    let layout = LightmapLayout::open(&cooked.layout_bytes).expect("open layout");
    let bake = |seed| {
        let mut spec = floor_scene(&cooked, 256, seed);
        // A ceiling panel seen past a hanging board: every floor texel is in part shadow.
        add_inline_quad(
            &mut spec,
            "panel",
            BakeMaterial::emissive("panel", [0.0; 3], [5.0; 3]),
            [
                [1.0, 2.5, 0.0],
                [3.0, 2.5, 0.0],
                [3.0, 2.5, 2.0],
                [1.0, 2.5, 2.0],
            ],
            Some("panel"),
        );
        add_inline_quad(
            &mut spec,
            "board",
            BakeMaterial::diffuse("board", [0.5; 3]),
            [
                [1.5, 1.5, 0.5],
                [1.5, 1.5, 1.5],
                [2.5, 1.5, 1.5],
                [2.5, 1.5, 0.5],
            ],
            None,
        );
        spec.lighting_decl.sources = vec![LightSourceDecl::static_source(
            "panel",
            SourceKind::EmissiveSurface,
        )];
        (
            snapshot_geometry(&cooked, &spec),
            bake_in_process(&cooked, &spec),
        )
    };
    let ((geometry, first), (_, second)) = (bake(1), bake(2));

    let mut total = 0.0;
    let mut count = 0.0;
    for xi in 1..20 {
        for zi in 1..10 {
            let (x, z) = (f64::from(xi) * 0.2 + 0.01, f64::from(zi) * 0.2);
            let a = light_below(&geometry, &layout, &first, 0, x, z);
            let b = light_below(&geometry, &layout, &second, 0, x, z);
            assert!(a > 0.05, "the floor must be lit at ({x}, {z}): {a}");
            total += 2.0 * (a - b).abs() / (a + b);
            count += 1.0;
        }
    }
    let mean = total / count;
    assert!(mean < 0.004, "mean difference between bakes: {mean:.5}");
}

/// Floor hidden under a closed box gets no light, and must not darken the floor around the box.
#[test]
fn floor_under_a_solid_prop_does_not_darken_the_floor_beside_it() {
    let cooked = cook_quads_apart(3.3, 2.0);
    let layout = LightmapLayout::open(&cooked.layout_bytes).expect("open layout");
    let mut spec = floor_scene(&cooked, 4, 1);
    // A box without a base over x in [0.5, 1.5], z in [0.5, 1.5], every face wound outwards.
    let (lo, hi, top) = (0.5, 1.5, 0.4);
    for (id, corners) in [
        (
            "west",
            [[lo, 0.0, lo], [lo, 0.0, hi], [lo, top, hi], [lo, top, lo]],
        ),
        (
            "east",
            [[hi, 0.0, hi], [hi, 0.0, lo], [hi, top, lo], [hi, top, hi]],
        ),
        (
            "north",
            [[hi, 0.0, lo], [lo, 0.0, lo], [lo, top, lo], [hi, top, lo]],
        ),
        (
            "south",
            [[lo, 0.0, hi], [hi, 0.0, hi], [hi, top, hi], [lo, top, hi]],
        ),
        (
            "top",
            [[lo, top, lo], [lo, top, hi], [hi, top, hi], [hi, top, lo]],
        ),
    ] {
        add_inline_quad(
            &mut spec,
            id,
            BakeMaterial::diffuse(id, [0.5; 3]),
            corners,
            None,
        );
    }
    spec.lamps.push(BakeLampSpec {
        source_id: "lamp".to_owned(),
        kind: BakeLampKind::Point {
            position: [-1.0, 2.0, 1.0],
            intensity: [10.0; 3],
            radius: 0.0,
        },
    });
    spec.lighting_decl.sources = vec![LightSourceDecl::static_source("lamp", SourceKind::Lamp)];
    let geometry = snapshot_geometry(&cooked, &spec);
    let product = bake_in_process(&cooked, &spec);

    // On the lamp's side nothing shades the floor, so it only gets darker with distance.
    let clear = light_below(&geometry, &layout, &product, 0, 0.1, 1.0);
    let foot = light_below(&geometry, &layout, &product, 0, 0.49, 1.0);
    assert!(foot > clear * 0.6, "foot {foot} against open floor {clear}");
}

/// The end of a wall, with lit floor in front of it and shaded floor along its side. The hidden
/// texel at the wall's corner borders both, and must not carry light into the shade.
#[test]
fn hidden_texel_between_light_and_shade_follows_the_shade() {
    const SIZE: usize = 8;
    let at = |i: usize| (i % SIZE, i / SIZE);
    let texels = SIZE * SIZE;
    // The wall hides x < 4, y < 4. Floor beside it (x >= 4, y < 4) is shaded, the rest is lit.
    let covered: Vec<bool> = (0..texels).map(|i| at(i).0 >= 4 || at(i).1 >= 4).collect();
    let input: Vec<ShL1> = (0..texels)
        .map(|i| {
            let mut sh = ShL1::ZERO;
            if covered[i] {
                let light = if at(i).1 < 4 { 0.1 } else { 1.0 };
                sh.add_directional([light; 3], DVec3::Y);
            }
            sh
        })
        .collect();
    let positions: Vec<DVec3> = (0..texels)
        .map(|i| DVec3::new(at(i).0 as f64 * 0.05, 0.0, at(i).1 as f64 * 0.05))
        .collect();
    let (denoised, filled) = denoise_atlas_chart_isolated(
        &TracedTexels {
            width: SIZE,
            height: SIZE,
            owner: &[0; SIZE * SIZE],
            covered: &covered,
            positions: &positions,
            normals: &[DVec3::Y; SIZE * SIZE],
            offsets: &[DVec2::ZERO; SIZE * SIZE],
        },
        1024,
        &input,
    );
    let corner = 3 * SIZE + 3;
    assert!(filled[corner]);
    let corner = denoised[corner].evaluate_irradiance(DVec3::Y)[0];
    let shade = input[3 * SIZE + 5].evaluate_irradiance(DVec3::Y)[0];
    assert!(corner < shade * 1.5, "corner {corner} beside shade {shade}");
}
