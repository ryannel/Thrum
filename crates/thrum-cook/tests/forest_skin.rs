use std::{fs, path::Path};

use serde_json::json;
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

#[test]
fn forest_skin_cooks_in_place_and_refuses_invalid_replacements() {
    let source = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fauna/strip.thanim"),
    )
    .expect("authored twelve-joint fixture");
    let scratch = Scratch::new("forest-skin");
    let assets = scratch.join("assets");
    fs::create_dir(&assets).expect("source folder");
    let path = assets.join("strip.thanim");
    let mut pitched: serde_json::Value = serde_json::from_slice(&source).expect("valid fixture");
    for (i, pose) in pitched["poses"]
        .as_array_mut()
        .expect("poses")
        .iter_mut()
        .enumerate()
    {
        let half_angle: f64 = if i % 2 == 0 { -0.035 } else { 0.035 };
        pose[0][0][0] = json!(-0.0);
        pose[0][1] = json!([0.0, 0.0, half_angle.sin(), half_angle.cos()]);
    }
    fs::write(
        &path,
        serde_json::to_vec(&pitched).expect("pitched fixture"),
    )
    .expect("source");
    let root = scratch.join("store");
    let mut cooker = Cooker::open(CookConfig {
        source: assets,
        store: root.clone(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    let report = cooker.cook_all().expect("valid cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.cooked, 3);
    let head = report.published.expect("published rig");
    let store = AssetStore::new(root);
    let cases: [(&[&str], serde_json::Value, &str); 8] = [
        (&["joints", "1", "parent"], json!(2), "acyclic"),
        (
            &["vertices", "0", "joints", "0"],
            json!(12),
            "outside the palette",
        ),
        (
            &["vertices", "0", "weights", "1"],
            json!(-0.2),
            "invalid weight",
        ),
        (&["poses", "1", "0", "0", "0"], json!(0.7), "route travel"),
        (&["poses", "1", "0", "0", "2"], json!(-0.7), "route travel"),
        (
            &["poses", "1", "0", "1"],
            json!([0.0, 0.035, 0.0, 0.999_387_3]),
            "heading",
        ),
        (
            &["poses", "1", "0", "1"],
            json!([0.0, 0.0, 0.707_106_77, 0.707_106_77]),
            "heading",
        ),
        (
            &["convention"],
            json!("world_translation"),
            "root convention",
        ),
    ];
    for (keys, replacement, expected) in cases {
        let mut bad = pitched.clone();
        let mut value = &mut bad;
        for key in keys {
            value = match key.parse::<usize>() {
                Ok(index) => &mut value[index],
                Err(_) => &mut value[*key],
            };
        }
        *value = replacement;
        fs::write(&path, serde_json::to_vec(&bad).expect("JSON")).expect("new source");
        let report = cooker
            .cook_changed(std::slice::from_ref(&path))
            .expect("cook rejection");
        assert_eq!(report.failed.len(), 3, "{:?}", report.failed);
        assert!(
            report
                .failed
                .iter()
                .all(|(_, error)| error.contains(expected)),
            "{:?}",
            report.failed
        );
        assert_eq!(report.cooked, 0);
        assert_eq!(report.published, None);
        assert_eq!(store.read_head().expect("HEAD"), Some(head));
    }
}
