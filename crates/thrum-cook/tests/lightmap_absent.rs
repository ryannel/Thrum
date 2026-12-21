//! WP26.2: explicit-only layout caching, key invalidation on instance identity/transform/mesh
//! and settings, and proof that the ordinary cook's bytes, action cache keys and input scans are
//! untouched before, after and after deleting a layout product.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::{DMat4, DVec2, DVec3};
use thrum_asset::lightmap_layout::{LightmapLayout, TexelRect};
use thrum_asset::{AssetStore, ContentHash, MeshProduct, Profile};
use thrum_cook::lightmap::{
    LayoutInstance, LayoutRequest, LayoutSettings, layout_key, request_layout,
};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality, StatCache};

use super::cook_loop::Fixture;

fn write_square_gltf(directory: &Path, name: &str, side: f32) {
    let positions: [[f32; 3]; 4] = [
        [0., 0., 0.],
        [side, 0., 0.],
        [side, 0., side],
        [0., 0., side],
    ];
    let uvs: [[f32; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let mut bin = Vec::new();
    bin.extend_from_slice(bytemuck::cast_slice(&positions));
    let uv_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&uvs));
    let index_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&indices));
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2}}]}}],
"buffers":[{{"uri":"{name}.bin","byteLength":{len}}}],
"bufferViews":[
  {{"buffer":0,"byteOffset":0,"byteLength":{uv_offset}}},
  {{"buffer":0,"byteOffset":{uv_offset},"byteLength":{uv_len}}},
  {{"buffer":0,"byteOffset":{index_offset},"byteLength":{index_len}}}
],
"accessors":[
  {{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[{side},0,{side}]}},
  {{"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"}},
  {{"bufferView":2,"componentType":5125,"count":6,"type":"SCALAR"}}
]}}"#,
        len = bin.len(),
        uv_len = index_offset - uv_offset,
        index_len = bin.len() - index_offset,
    );
    std::fs::write(directory.join(format!("{name}.bin")), &bin).expect("write bin");
    std::fs::write(directory.join(format!("{name}.gltf")), &json).expect("write gltf");
}

fn rects_overlap(a: TexelRect, b: TexelRect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn assert_distinct_and_density(
    store: &AssetStore,
    layout: &LightmapLayout<'_>,
    expected_ids: [&str; 2],
    texels_per_unit: f32,
) {
    let instances: Vec<_> = layout.instances().collect();
    assert_eq!(instances.len(), 2);
    let ids: Vec<&str> = instances.iter().map(|i| i.id).collect();
    assert_eq!(ids, expected_ids);

    // Distinct regions.
    for ca in instances[0].charts {
        for cb in instances[1].charts {
            if ca.atlas == cb.atlas {
                assert!(
                    !rects_overlap(ca.allocation, cb.allocation),
                    "instances `{}` and `{}` share texels in atlas {}",
                    instances[0].id,
                    instances[1].id,
                    ca.atlas
                );
            }
        }
    }

    // WP26.1's 25% density bound on each square.
    let target_sq = f64::from(texels_per_unit).powi(2);
    for instance in &instances {
        let mesh = MeshProduct::open(store.map(&instance.mesh).expect("map mesh")).expect("mesh");
        let matrix = DMat4::from_cols_array(&instance.transform);
        let positions = mesh.positions();
        let indices = mesh.indices();
        let mut world_area = 0.0_f64;
        let mut texel_area = 0.0_f64;
        for (t, &global_chart) in instance.triangle_charts.iter().enumerate() {
            let chart = &layout.charts()[global_chart as usize];
            let atlas = &layout.atlases()[chart.atlas as usize];
            let dims = DVec2::new(f64::from(atlas.width), f64::from(atlas.height));
            let wp = [0, 1, 2].map(|k| {
                let p = positions[indices[t * 3 + k] as usize];
                matrix.transform_point3(DVec3::from(p.map(f64::from)))
            });
            world_area += (wp[1] - wp[0]).cross(wp[2] - wp[0]).length() * 0.5;
            let tp = [0, 1, 2].map(|k| {
                let [u, v] = instance.corners[t * 3 + k];
                DVec2::new(f64::from(u), f64::from(v)) * dims
            });
            texel_area += (tp[1] - tp[0]).perp_dot(tp[2] - tp[0]).abs() * 0.5;
        }
        let measured = texel_area / world_area;
        let rel_err = (measured - target_sq).abs() / target_sq;
        assert!(
            rel_err <= 0.25,
            "instance `{}`: density {measured:.3} vs target {target_sq:.3} (rel err {:.1}%)",
            instance.id,
            rel_err * 100.0
        );
    }
}

fn snapshot_actions(store_root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut entries = BTreeMap::new();
    let dir = store_root.join("actions");
    if let Ok(read) = std::fs::read_dir(&dir) {
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes = std::fs::read(entry.path()).expect("read action");
            entries.insert(name, bytes);
        }
    }
    entries
}

type ManifestSnapshot = (
    Vec<(String, Profile, ContentHash)>,
    BTreeMap<ContentHash, Vec<u8>>,
);

fn snapshot_manifest_and_products(store: &AssetStore) -> ManifestSnapshot {
    let head = store.read_head().expect("read head").expect("published");
    let manifest = store.load_manifest(&head).expect("load manifest");
    let mut list = Vec::new();
    let mut products = BTreeMap::new();
    for entry in manifest.entries() {
        list.push((entry.name.to_owned(), entry.profile, entry.product));
        let bytes = store.map(&entry.product).expect("map product");
        entry.product.verify(&bytes).expect("verify product");
        products.insert(entry.product, bytes.to_vec());
    }
    (list, products)
}

#[test]
fn cache_key_covers_identity_mesh_transform_and_settings() {
    let mesh_a = ContentHash::of(b"mesh-a");
    let mesh_b = ContentHash::of(b"mesh-b");
    let base = LayoutRequest {
        settings: LayoutSettings {
            texels_per_unit: 8.0,
            atlas_limit: 512,
            max_levels: 4,
            padding: 1,
        },
        instances: vec![
            LayoutInstance {
                id: "alpha".into(),
                mesh: mesh_a,
                transform: DMat4::IDENTITY.to_cols_array(),
            },
            LayoutInstance {
                id: "beta".into(),
                mesh: mesh_a,
                transform: DMat4::from_translation(DVec3::new(2., 0., 0.)).to_cols_array(),
            },
        ],
    };
    let base_key = layout_key(&base).expect("base key");

    // Reordering instances does not change the key.
    let mut reordered = base.clone();
    reordered.instances.reverse();
    assert_eq!(layout_key(&reordered).expect("reordered"), base_key);

    // Changing each covered field changes the key.
    let mut diff_id = base.clone();
    diff_id.instances[1].id = "gamma".into();
    assert_ne!(layout_key(&diff_id).expect("diff id"), base_key);

    let mut diff_mesh = base.clone();
    diff_mesh.instances[1].mesh = mesh_b;
    assert_ne!(layout_key(&diff_mesh).expect("diff mesh"), base_key);

    let mut diff_transform = base.clone();
    diff_transform.instances[1].transform =
        DMat4::from_scale(DVec3::new(2., 1., 2.)).to_cols_array();
    assert_ne!(
        layout_key(&diff_transform).expect("diff transform"),
        base_key
    );

    let mut diff_density = base.clone();
    diff_density.settings.texels_per_unit = 16.0;
    assert_ne!(layout_key(&diff_density).expect("diff density"), base_key);

    let mut diff_limit = base.clone();
    diff_limit.settings.atlas_limit = 256;
    assert_ne!(layout_key(&diff_limit).expect("diff limit"), base_key);

    let mut diff_levels = base.clone();
    diff_levels.settings.max_levels = 3;
    assert_ne!(layout_key(&diff_levels).expect("diff levels"), base_key);

    let mut diff_padding = base.clone();
    diff_padding.settings.padding = 2;
    assert_ne!(layout_key(&diff_padding).expect("diff padding"), base_key);
}

#[test]
fn identity_replacement_and_edge_doubling_edits_invalidate_cache() {
    let root = thrum_test_support::Scratch::new("lightmap-edits");
    let source = root.join("source");
    std::fs::create_dir_all(source.join("meshes")).expect("create source");
    write_square_gltf(&source.join("meshes"), "square", 1.0);

    let store_a_dir = root.join("store-cached");
    let store_b_dir = root.join("store-fresh-1");
    let store_c_dir = root.join("store-fresh-2");
    let cook_square = |store_dir: &Path| -> (Cas, ContentHash) {
        let report = Cooker::open(CookConfig {
            source: source.clone(),
            store: store_dir.to_path_buf(),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open cooker")
        .cook_all()
        .expect("cook square");
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let store = AssetStore::new(store_dir);
        let manifest = store
            .load_manifest(&report.published.expect("head"))
            .expect("manifest");
        let mesh = manifest
            .resolve("meshes/square", &[Profile::Portable])
            .expect("square entry")
            .product;
        (
            Cas::open(store_dir, Durability::Process).expect("cas"),
            mesh,
        )
    };

    let (cas_cached, mesh) = cook_square(&store_a_dir);
    let (cas_fresh_1, mesh_1) = cook_square(&store_b_dir);
    let (cas_fresh_2, mesh_2) = cook_square(&store_c_dir);
    assert_eq!(mesh, mesh_1);
    assert_eq!(mesh, mesh_2);

    let settings = LayoutSettings {
        texels_per_unit: 8.0,
        atlas_limit: 512,
        max_levels: 4,
        padding: 1,
    };
    let tx_a = DMat4::IDENTITY.to_cols_array();
    let tx_b = DMat4::from_translation(DVec3::new(3.0, 0., 0.)).to_cols_array();

    let base = LayoutRequest {
        settings,
        instances: vec![
            LayoutInstance {
                id: "sq_a".into(),
                mesh,
                transform: tx_a,
            },
            LayoutInstance {
                id: "sq_b".into(),
                mesh,
                transform: tx_b,
            },
        ],
    };
    let base_report = request_layout(&cas_cached, &base).expect("base layout");
    assert!(!base_report.reused);
    let base_repeat = request_layout(&cas_cached, &base).expect("base repeat");
    assert!(base_repeat.reused);
    assert_eq!(base_repeat.key, base_report.key);
    assert_eq!(base_repeat.product, base_report.product);

    // Edit 1: replace an instance with a new identity at the same transform.
    let edit_identity = LayoutRequest {
        settings,
        instances: vec![
            LayoutInstance {
                id: "sq_a".into(),
                mesh,
                transform: tx_a,
            },
            LayoutInstance {
                id: "sq_c".into(),
                mesh,
                transform: tx_b,
            },
        ],
    };
    let edit1_cached = request_layout(&cas_cached, &edit_identity).expect("edit 1 cached");
    assert_ne!(edit1_cached.key, base_report.key);
    assert!(!edit1_cached.reused);
    let edit1_fresh = request_layout(&cas_fresh_1, &edit_identity).expect("edit 1 fresh");
    assert_eq!(edit1_cached.key, edit1_fresh.key);
    assert_eq!(edit1_cached.product, edit1_fresh.product);
    for cas in [&cas_cached, &cas_fresh_1] {
        let bytes = cas.store().map(&edit1_cached.product).expect("map edit 1");
        let layout = LightmapLayout::open(&bytes).expect("open edit 1");
        assert_distinct_and_density(
            cas.store(),
            &layout,
            ["sq_a", "sq_c"],
            settings.texels_per_unit,
        );
    }

    // Edit 2: double both edges of one instance at the same identity (quadrupling its area).
    let tx_b_doubled = DMat4::from_scale_rotation_translation(
        DVec3::new(2.0, 1.0, 2.0),
        glam::DQuat::IDENTITY,
        DVec3::new(3.0, 0., 0.),
    )
    .to_cols_array();
    let edit_scaled = LayoutRequest {
        settings,
        instances: vec![
            LayoutInstance {
                id: "sq_a".into(),
                mesh,
                transform: tx_a,
            },
            LayoutInstance {
                id: "sq_b".into(),
                mesh,
                transform: tx_b_doubled,
            },
        ],
    };
    let edit2_cached = request_layout(&cas_cached, &edit_scaled).expect("edit 2 cached");
    assert_ne!(edit2_cached.key, base_report.key);
    assert_ne!(edit2_cached.key, edit1_cached.key);
    assert!(!edit2_cached.reused);
    let edit2_fresh = request_layout(&cas_fresh_2, &edit_scaled).expect("edit 2 fresh");
    assert_eq!(edit2_cached.key, edit2_fresh.key);
    assert_eq!(edit2_cached.product, edit2_fresh.product);
    for cas in [&cas_cached, &cas_fresh_2] {
        let bytes = cas.store().map(&edit2_cached.product).expect("map edit 2");
        let layout = LightmapLayout::open(&bytes).expect("open edit 2");
        assert_distinct_and_density(
            cas.store(),
            &layout,
            ["sq_a", "sq_b"],
            settings.texels_per_unit,
        );
        let insts: Vec<_> = layout.instances().collect();
        let area_a = insts[0].charts[0].interior[2] * insts[0].charts[0].interior[3];
        let area_b = insts[1].charts[0].interior[2] * insts[1].charts[0].interior[3];
        assert_eq!(
            area_b,
            area_a * 4,
            "doubling both edges quadruples interior texels"
        );
    }
}

#[test]
fn ordinary_cook_is_identical_before_after_and_after_deleting_layout() {
    let fixture = Fixture::new();
    let config = fixture.config();
    let store = fixture.store();

    let run_ordinary_scan = || {
        // Remove stat-cache.bin so each of the three cooks performs a full source input scan.
        let stat_path = config.store.join("stat-cache.bin");
        std::fs::remove_file(&stat_path).ok();
        let report = Cooker::open(config.clone())
            .expect("open cooker")
            .cook_all()
            .expect("cook all");
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let scanned: Vec<PathBuf> = StatCache::load(&stat_path).files().into_keys().collect();
        assert!(
            !scanned.iter().any(|p| {
                let s = p.to_string_lossy();
                s.contains("lightmap") || s.contains("layout")
            }),
            "ordinary input scan must not list a layout input: {scanned:?}"
        );
        let (manifest, products) = snapshot_manifest_and_products(&store);
        let actions = snapshot_actions(&config.store);
        (manifest, products, actions, scanned)
    };

    // 1. Before the first layout request.
    let before = run_ordinary_scan();

    // Run an explicit layout request on the cooked terrain mesh.
    let terrain_hash = before
        .0
        .iter()
        .find(|(name, profile, _)| name == "meshes/terrain" && *profile == Profile::Portable)
        .expect("terrain mesh")
        .2;
    let cas = Cas::open(&config.store, Durability::Process).expect("open cas");
    let layout_report = request_layout(
        &cas,
        &LayoutRequest {
            settings: LayoutSettings {
                texels_per_unit: 8.0,
                atlas_limit: 512,
                max_levels: 4,
                padding: 1,
            },
            instances: vec![LayoutInstance {
                id: "terrain".into(),
                mesh: terrain_hash,
                transform: DMat4::IDENTITY.to_cols_array(),
            }],
        },
    )
    .expect("request layout");
    drop(cas);
    assert!(!layout_report.reused);
    assert!(store.product_path(&layout_report.product).is_file());

    // 2. After the layout request.
    let after = run_ordinary_scan();
    assert_eq!(
        after.0, before.0,
        "manifest entries changed after layout request"
    );
    assert_eq!(
        after.1, before.1,
        "product bytes changed after layout request"
    );
    assert_eq!(
        after.2, before.2,
        "action cache keys changed after layout request"
    );
    assert_eq!(
        after.3, before.3,
        "scanned inputs changed after layout request"
    );

    // 3. After deleting the layout product.
    std::fs::remove_file(store.product_path(&layout_report.product))
        .expect("delete layout product");
    let after_delete = run_ordinary_scan();
    assert_eq!(
        after_delete.0, before.0,
        "manifest entries changed after deleting layout product"
    );
    assert_eq!(
        after_delete.1, before.1,
        "product bytes changed after deleting layout product"
    );
    assert_eq!(
        after_delete.2, before.2,
        "action cache keys changed after deleting layout product"
    );
    assert_eq!(
        after_delete.3, before.3,
        "scanned inputs changed after deleting layout product"
    );
}
