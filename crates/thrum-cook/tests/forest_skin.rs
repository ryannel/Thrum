use std::{fs, path::Path};

use glam::{Quat, Vec3};
use serde_json::json;
use thrum_asset::{
    AssetStore, Profile,
    animation::{
        Clip, LimbReach, MAX_BODY_DROP, MAX_REACH_CORRECTION, Skeleton, Skin, SkinnedProduct,
    },
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

#[test]
fn forest_skin_keeps_world_heading_through_keys_wrap_and_rest_blend() {
    let source = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fauna/strip.thanim"),
    )
    .expect("authored twelve-joint fixture");
    for (heading, keys) in [
        (0.0, [(25.0, 30.0); 2]),
        (0.7, [(-42.0, 70.0), (55.0, -40.0)]),
    ] {
        let scratch = Scratch::new("forest-root-tilt");
        let assets = scratch.join("assets");
        fs::create_dir(&assets).expect("source folder");
        let mut document: serde_json::Value = serde_json::from_slice(&source).expect("fixture");
        let heading = Quat::from_rotation_y(heading);
        document["joints"][0]["rest"][1] = json!(heading.to_array());
        for (pose, (pitch, roll)) in document["poses"]
            .as_array_mut()
            .expect("poses")
            .iter_mut()
            .zip(keys)
        {
            pose[0][1] = json!(
                (heading
                    * Quat::from_rotation_z(f32::to_radians(pitch))
                    * Quat::from_rotation_x(f32::to_radians(roll)))
                .to_array()
            );
        }
        fs::write(
            assets.join("strip.thanim"),
            serde_json::to_vec(&document).expect("JSON"),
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
        let report = cooker.cook_all().expect("cook");
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let store = AssetStore::new(root);
        let manifest = store
            .load_manifest(&report.published.expect("published rig"))
            .expect("manifest");
        let map = |name| {
            store
                .map(
                    &manifest
                        .resolve(name, &[Profile::Portable])
                        .expect("product")
                        .product,
                )
                .expect("map")
        };
        let product = SkinnedProduct::new(
            Skeleton::open(map("strip/skeleton")).expect("skeleton"),
            Skin::open(map("strip/skin")).expect("skin"),
            Clip::open(map("strip/clip")).expect("clip"),
        )
        .expect("admitted root tilt");
        let mut global = Vec::new();
        let mut palette = Vec::new();
        for time in [-0.125, 0.0, 0.125, 0.25, 0.5, 0.75, 0.875, 1.0, 1.125] {
            let phase = f32::rem_euclid(time, 1.0);
            let weight = 1.0 - (2.0 * phase - 1.0).abs();
            let expected = |a: f32, b: f32, blend: f32| (a + (b - a) * weight).to_radians() * blend;
            for blend in [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
                product.sample(time, blend, &mut global, &mut palette);
                let expected = heading
                    * Quat::from_rotation_z(expected(keys[0].0, keys[1].0, blend))
                    * Quat::from_rotation_x(expected(keys[0].1, keys[1].1, blend));
                for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                    let actual = global[0].transform_vector3(axis);
                    assert!(
                        actual.abs_diff_eq(expected * axis, 0.000_02),
                        "time={time}, blend={blend}, axis={axis:?}: {actual:?}"
                    );
                }
                assert!(
                    global[0]
                        .w_axis
                        .truncate()
                        .abs_diff_eq(Vec3::ZERO, 0.000_02)
                );
            }
        }
    }
}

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

/// A hanging leg made from the strip fixture: shoulder, knee, ankle and hoof tip below the root.
fn cooked_leg() -> SkinnedProduct {
    let source = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fauna/strip.thanim"),
    )
    .expect("authored twelve-joint fixture");
    let mut document: serde_json::Value = serde_json::from_slice(&source).expect("fixture");
    let leg = [
        (1, 0, [0.0, 0.5, 0.0]),
        (2, 1, [0.05, -0.2, 0.0]),
        (3, 2, [-0.05, -0.2, 0.0]),
        (4, 3, [0.0, -0.08, 0.0]),
    ];
    for (joint, parent, translation) in leg {
        document["joints"][joint]["parent"] = json!(parent);
        document["joints"][joint]["rest"][0] = json!(translation);
        for pose in document["poses"].as_array_mut().expect("poses") {
            pose[joint][0] = json!(translation);
        }
    }
    let scratch = Scratch::new("forest-leg-reach");
    let assets = scratch.join("assets");
    fs::create_dir(&assets).expect("source folder");
    fs::write(
        assets.join("strip.thanim"),
        serde_json::to_vec(&document).expect("JSON"),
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
    let report = cooker.cook_all().expect("cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let store = AssetStore::new(root);
    let manifest = store
        .load_manifest(&report.published.expect("published rig"))
        .expect("manifest");
    let map = |name| {
        store
            .map(
                &manifest
                    .resolve(name, &[Profile::Portable])
                    .expect("product")
                    .product,
            )
            .expect("map")
    };
    SkinnedProduct::new(
        Skeleton::open(map("strip/skeleton")).expect("skeleton"),
        Skin::open(map("strip/skin")).expect("skin"),
        Clip::open(map("strip/clip")).expect("clip"),
    )
    .expect("admitted leg")
}

#[test]
fn limb_reach_places_and_pins_the_hoof_while_keeping_bone_lengths() {
    let product = cooked_leg();
    let (mut global, mut palette) = (Vec::new(), Vec::new());
    product.sample(0.0, 1.0, &mut global, &mut palette);
    let pos = |global: &[glam::Mat4], joint: usize| global[joint].w_axis.truncate();
    let hoof = pos(&global, 4);
    assert!(
        hoof.abs_diff_eq(Vec3::new(0.0, 0.02, 0.0), 1e-5),
        "{hoof:?}"
    );
    let lengths = |global: &[glam::Mat4]| {
        [(1, 2), (2, 3), (3, 4)].map(|(a, b)| pos(global, a).distance(pos(global, b)))
    };
    let rest_lengths = lengths(&global);
    let lower = pos(&global, 4) - pos(&global, 3);

    // Raised ground: the hoof keeps the clip's 2 cm clearance above the plane y = 0.05.
    let raised = LimbReach {
        effector: 4,
        ground: [0.0, 1.0, 0.0, -0.05],
        pin: [0.0; 3],
        pin_weight: 0.0,
    };
    let (mut g, mut p) = (global.clone(), palette.clone());
    product.reach(&[raised], &mut g, &mut p);
    assert!(
        pos(&g, 4).abs_diff_eq(Vec3::new(0.0, 0.07, 0.0), 1e-4),
        "{:?}",
        pos(&g, 4)
    );
    assert!(
        pos(&g, 1).abs_diff_eq(pos(&global, 1), 1e-6),
        "the body stays"
    );

    // A held point beside the hoof: reached exactly, with rigid bones and the lower segment's
    // world orientation unchanged, and the palette refreshed from the new pose.
    let pinned = LimbReach {
        effector: 4,
        ground: [0.0, 1.0, 0.0, 0.0],
        pin: [0.06, 0.02, 0.03],
        pin_weight: 1.0,
    };
    let (mut g, mut p) = (global.clone(), palette.clone());
    product.reach(&[pinned], &mut g, &mut p);
    assert!(
        pos(&g, 4).abs_diff_eq(Vec3::new(0.06, 0.02, 0.03), 1e-4),
        "{:?}",
        pos(&g, 4)
    );
    for (now, rest) in lengths(&g).iter().zip(rest_lengths) {
        assert!((now - rest).abs() < 1e-4, "{now} vs {rest}");
    }
    assert!((pos(&g, 4) - pos(&g, 3)).abs_diff_eq(lower, 1e-4));
    assert_ne!(p[2], palette[2], "the palette follows the reached pose");

    // A held point below the leg's reach: the whole pose drops, bounded, and the hoof lands.
    let low = LimbReach {
        effector: 4,
        ground: [0.0, 1.0, 0.0, 0.0],
        pin: [0.0, -0.08, 0.0],
        pin_weight: 1.0,
    };
    let (mut g, mut p) = (global.clone(), palette.clone());
    product.reach(&[low], &mut g, &mut p);
    let drop = pos(&global, 0).y - pos(&g, 0).y;
    assert!(drop > 0.0 && drop <= MAX_BODY_DROP + 1e-6, "drop {drop}");
    assert!(
        pos(&g, 4).abs_diff_eq(Vec3::new(0.0, -0.08, 0.0), 1e-3),
        "{:?}",
        pos(&g, 4)
    );

    // A far target is limited to the largest correction.
    let far = LimbReach {
        effector: 4,
        ground: [0.0, 1.0, 0.0, 0.0],
        pin: [1.0, 0.02, 0.0],
        pin_weight: 1.0,
    };
    let (mut g, mut p) = (global.clone(), palette.clone());
    product.reach(&[far], &mut g, &mut p);
    assert!(pos(&g, 4).distance(hoof) <= MAX_REACH_CORRECTION + 1e-3);
}
