//! What the cook finds in the third-person template's hero, and in models named for cloth.
use std::path::Path;

use serde_json::{Value, json};
use thrum_asset::ProductBytes;
use thrum_asset::animation::{ClothLevel, ClothLimb, ClothRig};

use super::{ClothFound, fabric};
use crate::material::Model;

/// The rig of the third-person template's hero, which `person.py` writes, once `change` has had
/// its file. Its meshes called `cloths` are cloth.
fn cooked(cloths: &[&str], change: impl FnOnce(&mut Value)) -> crate::rig::Rig {
    let assets = "../../tools/thrum-cli/templates/3d/assets/person.glb";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(assets);
    let bytes = std::fs::read(&path).expect("person.glb");
    // A header of 12 bytes, and then a length, a word and as many bytes of JSON.
    let long = u32::from_le_bytes(*bytes[12..].first_chunk().expect("a length")) as usize;
    let (json, rest) = bytes[20..].split_at(long);
    let mut document = serde_json::from_slice(json).expect("JSON");
    change(&mut document);
    let mut json = serde_json::to_vec(&document).expect("JSON");
    json.resize(json.len().next_multiple_of(4), b' ');
    let length = |length: usize| u32::try_from(length).expect("a small file").to_le_bytes();
    let whole = length(20 + json.len() + rest.len());
    let (own, word) = (length(json.len()), &bytes[16..20]);
    let bytes = [&bytes[..8], &whole, &own, word, &json, rest].concat();
    let model = Model::read(Path::new(""), &path, &bytes).expect("glTF");
    assert_eq!(model.cloths, cloths);
    crate::rig::cook(&path, &model).expect("cooks")
}

fn person() -> crate::rig::Rig {
    cooked(&["Cloak"], |_| {})
}

#[test]
fn a_mesh_is_cloth_by_a_whole_word_of_its_name() {
    for name in ["Cloak", "cape_01", "LongCape", "Hero|cloak2", "CAPE"] {
        assert_eq!(fabric(name), Some("WOOL"), "{name}");
    }
    for name in ["Clothes", "Escape", "Capelet", "body", ""] {
        assert_eq!(fabric(name), None, "{name}");
    }
}

/// A point every 10 cm for the coarse net and 6 for the full one, a limb for each joint that has
/// skin, and shapes that hang off the floor and stream behind a runner.
#[test]
fn the_template_s_cloak_is_two_nets_held_by_the_chest() {
    let rig = person();
    let cloth = ClothRig::open(ProductBytes::copy_from(&rig.cloths[0])).expect("a cloth");
    let [coarse, full] = [ClothLevel::Coarse, ClothLevel::Full].map(|level| cloth.points(level));
    assert!((90..=160).contains(&coarse), "{coarse}");
    assert!((200..=400).contains(&full), "{full}");
    let found = ClothFound::new(&rig.cloths[0], &rig.names).expect("a cloth");
    assert_eq!(
        (found.name.as_str(), found.held_by.as_str()),
        ("Cloak", "chest")
    );
    assert_eq!(found.points, [full, coarse]);
    // The file has its top edge at 1.475 m.
    let mut held = cloth
        .held()
        .iter()
        .map(|held| cloth.rest()[held.point as usize][1]);
    assert!(held.all(|height| (1.42..1.48).contains(&height)));
    // Faces close the sheet: no edge is of three, and each is a thread unless both ends are held.
    let held: Vec<_> = cloth.held().iter().map(|held| held.point).collect();
    for level in [ClothLevel::Coarse, ClothLevel::Full] {
        let mut sides = std::collections::BTreeMap::<[u32; 2], usize>::new();
        for &[a, b, c] in cloth.faces(level) {
            for [from, to] in [[a, b], [b, c], [c, a]] {
                *sides.entry([from.min(to), from.max(to)]).or_default() += 1;
            }
        }
        assert!(sides.values().all(|&faces| faces <= 2), "{level:?}");
        sides.retain(|ends, _| !ends.iter().all(|end| held.contains(end)));
        assert_eq!(sides.len(), cloth.threads(level).len(), "{level:?}");
    }
    let limbs: Vec<_> = cloth.limbs().iter().map(ClothLimb::name).collect();
    for limb in [
        "chest",
        "head",
        "upperarm_l",
        "forearm_r",
        "thigh_l",
        "shin_r",
        "foot_l",
    ] {
        assert!(limbs.contains(&limb), "{limbs:?}");
    }
    let shapes: std::collections::BTreeMap<_, _> = cloth
        .gaits()
        .zip(cloth.shapes().chunks_exact(coarse))
        .map(|(gait, shape)| {
            let least = |axis: usize| shape.iter().map(|at| at[axis]).fold(f32::MAX, f32::min);
            (gait, [least(1), least(2)])
        })
        .collect();
    // The hero faces +z, so what is behind is under zero.
    let ([_, stands], [low, runs]) = (shapes["Idle"], shapes["Run"]);
    assert!(low > 0.15 && runs < stands - 0.2, "{shapes:?}");
}

/// Hair that lies on the head all over would fall off it, whatever its name.
#[test]
fn a_part_that_lies_on_the_body_follows_the_bones() {
    let rig = cooked(&["Cloak", "Cape"], |document| {
        // The hair's own mesh, on the person's skeleton and called Cape.
        let materials = document["materials"].as_array().expect("materials");
        let hair = materials
            .iter()
            .position(|material| material["name"] == "hair");
        let body = document["meshes"][0]["primitives"]
            .as_array_mut()
            .expect("a body");
        let own = body
            .iter()
            .position(|part| part["material"].as_u64() == hair.map(|at| at as u64));
        let own = body.remove(own.expect("hair"));
        let meshes = document["meshes"].as_array_mut().expect("meshes");
        meshes.push(json!({"primitives": [own]}));
        let mesh = meshes.len() - 1;
        let nodes = document["nodes"].as_array_mut().expect("nodes");
        nodes.push(json!({"name": "Cape", "mesh": mesh, "skin": 0}));
        let node = nodes.len() - 1;
        document["scenes"][0]["nodes"]
            .as_array_mut()
            .expect("a scene")
            .push(json!(node));
    });
    let [cloak, cape] = [0, 1]
        .map(|part| ClothRig::open(ProductBytes::copy_from(&rig.cloths[part])).expect("a cloth"));
    assert!(cloak.swings());
    assert_eq!((cape.name(), cape.swings()), ("Cape", false));
}
