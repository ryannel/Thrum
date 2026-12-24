//! What the cook finds in the third-person template's hero, and in models named for cloth.
use std::path::Path;

use glam::Vec3;
use serde_json::{Value, json};
use thrum_asset::ProductBytes;
use thrum_asset::animation::{ClothLevel, ClothLimb, ClothRig};
use thrum_test_support::Scratch;

use super::{ClothFound, LIMBS, fabric};
use crate::material::Model;

/// The file of the third-person template's hero, which `person.py` writes: its JSON, and the bytes
/// that it points into.
struct File {
    document: Value,
    data: Vec<u8>,
}

fn list<'a>(of: &'a mut Value, name: &str) -> &'a mut Vec<Value> {
    of[name].as_array_mut().expect(name)
}

impl File {
    fn person() -> Self {
        let assets = "../../tools/thrum-cli/templates/3d/assets/person.glb";
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(assets));
        let bytes = bytes.expect("person.glb");
        // A header of 12 bytes, and then two chunks: a length, a word and as many bytes.
        let long = u32::from_le_bytes(*bytes[12..].first_chunk().expect("a length")) as usize;
        let (json, rest) = bytes[20..].split_at(long);
        Self {
            document: serde_json::from_slice(json).expect("JSON"),
            data: rest[8..].to_vec(),
        }
    }

    fn write(mut self, path: &Path) {
        self.document["buffers"][0]["byteLength"] = json!(self.data.len());
        let mut json = serde_json::to_vec(&self.document).expect("JSON");
        json.resize(json.len().next_multiple_of(4), b' ');
        let length = |length: usize| u32::try_from(length).expect("a small file").to_le_bytes();
        let whole = length(28 + json.len() + self.data.len());
        let chunks = [&length(json.len())[..], b"JSON", &json];
        let binary = [&length(self.data.len())[..], b"BIN\0", &self.data];
        let head = [&b"glTF"[..], &length(2), &whole].concat();
        std::fs::write(path, [head, chunks.concat(), binary.concat()].concat()).expect("a file");
    }

    /// What the cook makes of it, whose meshes called `cloths` are cloth.
    fn cook(self, cloths: &[&str]) -> (Option<crate::rig::Rig>, Vec<ClothFound>) {
        let scratch = Scratch::new("cloth-cook");
        let path = scratch.join("person.glb");
        self.write(&path);
        let bytes = std::fs::read(&path).expect("what was written");
        let model = Model::read(Path::new(""), &path, &bytes).expect("glTF");
        assert_eq!(model.cloths, cloths);
        let found = crate::rig::found_cloths(&path, &model).expect("cooks");
        let rig = (!model.clips.is_empty()).then(|| crate::rig::cook(&path, &model));
        (rig.map(|rig| rig.expect("cooks")), found)
    }

    /// Add numbers to the data, and say which accessor reads them.
    fn numbers(&mut self, kind: &str, count: usize, component: u32, bytes: &[u8]) -> usize {
        let view = json!({"buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len()});
        self.data.extend(bytes);
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        let views = list(&mut self.document, "bufferViews");
        views.push(view);
        let view = views.len() - 1;
        let accessors = list(&mut self.document, "accessors");
        accessors.push(json!({
            "bufferView": view, "componentType": component, "count": count, "type": kind,
        }));
        accessors.len() - 1
    }

    fn floats<const N: usize>(&mut self, kind: &str, rows: &[[f32; N]]) -> usize {
        self.numbers(kind, rows.len(), 5126, bytemuck::cast_slice(rows))
    }

    /// Triangles, by their corners in threes, that go with one joint of the skin.
    fn triangles(&mut self, corners: &[Vec3], joint: u8) -> Value {
        let count = corners.len();
        let places: Vec<_> = corners.iter().map(Vec3::to_array).collect();
        let whole = vec![[1.0, 0.0, 0.0, 0.0]; count];
        let place = self.floats("VEC3", &places);
        let normal = self.floats("VEC3", &vec![[0.0, 0.0, -1.0]; count]);
        let weight = self.floats("VEC4", &whole);
        let joints = [joint, 0, 0, 0].repeat(count);
        let joints = self.numbers("VEC4", count, 5121, &joints);
        let ends = |most: fn(f32, f32) -> f32| {
            let ends = places
                .iter()
                .copied()
                .reduce(|a, b| [0, 1, 2].map(|x| most(a[x], b[x])));
            json!(ends)
        };
        let (low, high) = (ends(f32::min), ends(f32::max));
        let own = &mut list(&mut self.document, "accessors")[place];
        (own["min"], own["max"]) = (low, high);
        json!({"attributes": {
            "POSITION": place, "NORMAL": normal, "JOINTS_0": joints, "WEIGHTS_0": weight,
        }})
    }

    /// Add a mesh of its own on the person's skin.
    fn mesh(&mut self, name: &str, part: &Value) {
        let meshes = list(&mut self.document, "meshes");
        meshes.push(json!({"primitives": [part]}));
        let mesh = meshes.len() - 1;
        let nodes = list(&mut self.document, "nodes");
        nodes.push(json!({"name": name, "mesh": mesh, "skin": 0}));
        let node = nodes.len() - 1;
        list(&mut self.document["scenes"][0], "nodes").push(json!(node));
    }

    fn rename_clip(&mut self, from: &str, to: &str) {
        let mut clips = list(&mut self.document, "animations").iter_mut();
        let clip = clips.find(|clip| clip["name"] == from).expect(from);
        clip["name"] = json!(to);
    }

    /// Hang so many fingers from the left hand, each a joint with skin of its own.
    fn fingers(&mut self, count: u8) {
        let joints = list(&mut self.document["skins"][0], "joints").clone();
        let nodes = list(&mut self.document, "nodes");
        let hand = nodes.iter().position(|node| node["name"] == "hand_l");
        let hand = hand.expect("a hand");
        let own = joints.iter().position(|joint| *joint == json!(hand));
        let own = own.expect("a joint");
        let first = nodes.len();
        let fingers: Vec<_> = (first..first + usize::from(count)).collect();
        nodes.extend((0..count).map(|finger| json!({"name": format!("finger_{finger}")})));
        nodes[hand]["children"] = json!(fingers);
        list(&mut self.document["skins"][0], "joints").extend(fingers.iter().map(|&at| json!(at)));

        let whole = |of: &Value| usize::try_from(of.as_u64().unwrap_or(0)).expect("a place");
        let binds = whole(&self.document["skins"][0]["inverseBindMatrices"]);
        let view = whole(&self.document["accessors"][binds]["bufferView"]);
        let from = whole(&self.document["bufferViews"][view]["byteOffset"]);
        let read = |bytes: &[u8; 4]| f32::from_le_bytes(*bytes);
        let mut binds: Vec<[f32; 16]> = self.data[from..][..64 * joints.len()]
            .as_chunks::<4>()
            .0
            .as_chunks::<16>()
            .0
            .iter()
            .map(|bind| bind.map(|number| read(&number)))
            .collect();
        let bind = binds[own];
        binds.extend((0..count).map(|_| bind));
        let binds = self.floats("MAT4", &binds);
        self.document["skins"][0]["inverseBindMatrices"] = json!(binds);

        // No joint of the person is turned as it is bound.
        let palm = -Vec3::from([bind[12], bind[13], bind[14]]);
        for finger in 0..count {
            let long = 0.03 + 0.0002 * f32::from(finger);
            let corners = (0..12_u8).map(|corner| {
                let round = Vec3::new(f32::from(corner % 3), 0.0, f32::from(corner % 2)) * 0.004;
                palm + round - Vec3::Y * (0.14 + long * f32::from(corner / 3) / 3.0)
            });
            let joint = u8::try_from(joints.len()).expect("few") + finger;
            let part = self.triangles(&corners.collect::<Vec<_>>(), joint);
            list(&mut self.document["meshes"][0], "primitives").push(part);
        }
    }

    /// Strips that hang apart behind the back, as a cape called Cape.
    fn feathers(&mut self) {
        let corners = (0..450_u16).flat_map(|feather| {
            let at = Vec3::new(
                f32::from(feather % 15) * 0.03 - 0.2,
                1.4 - f32::from(feather / 15) * 0.03,
                -0.35,
            );
            [at, at + Vec3::X * 0.02, at - Vec3::Y * 0.02]
        });
        let part = self.triangles(&corners.collect::<Vec<_>>(), 2);
        self.mesh("Cape", &part);
    }
}

fn person() -> (crate::rig::Rig, Vec<ClothFound>) {
    let (rig, found) = File::person().cook(&["Cloak"]);
    (rig.expect("it moves"), found)
}

fn opened(rig: &crate::rig::Rig, part: usize) -> ClothRig {
    ClothRig::open(ProductBytes::copy_from(&rig.cloths[part].product)).expect("a cloth")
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
    let (rig, found) = person();
    let cloth = opened(&rig, 0);
    let [coarse, full] = [ClothLevel::Coarse, ClothLevel::Full].map(|level| cloth.points(level));
    assert!((90..=160).contains(&coarse), "{coarse}");
    assert!((200..=400).contains(&full), "{full}");
    let [found] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(
        (found.name.as_str(), found.held_by.as_str()),
        ("Cloak", "chest")
    );
    assert_eq!((found.points, &found.left), ([full, coarse], &None));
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

/// A change to the file.
type Change<'a> = &'a dyn Fn(&mut File);

/// A cape that is another part of the person, or nothing that can be a net, leaves the model and its
/// cloak as they are and says why.
#[test]
fn a_part_that_no_net_can_be_made_of_follows_the_bones() {
    let hair = |file: &mut File| {
        // The hair's own mesh: it would fall off the head, whatever its name.
        let materials = list(&mut file.document, "materials");
        let hair = materials.iter().position(|own| own["name"] == "hair");
        let body = list(&mut file.document["meshes"][0], "primitives");
        let own = body
            .iter()
            .position(|part| part["material"].as_u64() == hair.map(|at| at as u64));
        let own = body.remove(own.expect("hair"));
        file.mesh("Cape", &own);
    };
    let ribbon = |file: &mut File| {
        let at = Vec3::new(0.0, 1.4, -0.4);
        let part = file.triangles(&[at, at + Vec3::X * 0.3, at - Vec3::Y * 0.03], 2);
        file.mesh("Cape", &part);
    };
    let ways: [(Change<'_>, &str); 3] = [
        (&hair, "It lies on the body all over."),
        (&File::feathers, "It is 450 pieces that do not hang"),
        (&ribbon, "All of it is within 5 cm of its top"),
    ];
    for (change, why) in ways {
        let mut file = File::person();
        change(&mut file);
        let (rig, found) = file.cook(&["Cloak", "Cape"]);
        let rig = rig.expect("it moves");
        assert!(opened(&rig, 0).swings());
        let cape = opened(&rig, 1);
        assert_eq!((cape.name(), cape.swings()), ("Cape", false));
        assert_eq!((&found[0].left, found[1].points), (&None, [0; 2]));
        let left = found[1].left.as_ref().expect(why);
        assert!(left.starts_with(why), "{left}");
        let told =
            |note: &String| note.starts_with("its cloth 'Cape' follows") && note.contains(why);
        assert!(rig.notes.iter().any(told), "{:?}", rig.notes);
    }
}

/// Fingers and a face give a rig more joints with skin than a cloth keeps out of. The small ones go
/// with what they hang from.
#[test]
fn a_rig_of_many_joints_keeps_the_limbs_that_matter() {
    let limbs = |rig: &crate::rig::Rig| -> Vec<_> {
        let cloth = opened(rig, 0);
        cloth
            .limbs()
            .iter()
            .map(|limb| limb.name().to_owned())
            .collect()
    };
    let (plain, _) = person();
    let mut file = File::person();
    file.fingers(60);
    let (rig, found) = file.cook(&["Cloak"]);
    let rig = rig.expect("it moves");
    assert_eq!(found[0].left, None);
    assert!(opened(&rig, 0).swings());
    let [body, all] = [limbs(&plain), limbs(&rig)];
    assert_eq!(all.len(), LIMBS, "{all:?}");
    assert!(body.iter().all(|limb| all.contains(limb)), "{all:?}");
    // The longest are left. The hand reaches as far as those that went into it did.
    assert!(all.contains(&"finger_59".to_owned()), "{all:?}");
    let reaches = |rig: &crate::rig::Rig| {
        let cloth = opened(rig, 0);
        let hand = cloth.limbs().iter().find(|limb| limb.name() == "hand_l");
        let hand = hand.expect("a hand");
        let ends = hand.ends.iter().zip(hand.radii);
        ends.map(|(end, radius)| end[1] - radius)
            .fold(f32::MAX, f32::min)
    };
    assert!(reaches(&rig) < reaches(&plain) - 0.005);
}

/// The cloak of a model that cannot walk as a figure is named, with what the model lacks.
#[test]
fn a_cloak_on_a_model_that_cannot_walk_says_what_is_missing() {
    let why = |change: Change<'_>| {
        let mut file = File::person();
        change(&mut file);
        let (_, found) = file.cook(&["Cloak"]);
        assert_eq!((&*found[0].name, found[0].points), ("Cloak", [0; 2]));
        found[0].left.clone().expect("a reason")
    };
    let told = why(&|file| file.rename_clip("Idle", "Wave"));
    assert!(told.starts_with("Only a model that walks as a Figure has cloth so far"));
    assert!(told.contains("no clip called Idle"), "{told}");
    let told =
        why(&|file| list(&mut file.document, "animations").retain(|clip| clip["name"] == "Idle"));
    assert!(
        told.contains("no clip of a gait, such as Walk or Run"),
        "{told}"
    );
    let told = why(&|file| list(&mut file.document, "animations").clear());
    assert!(told.contains("it has no clips"), "{told}");
    // Gaits by name in which nobody moves a foot.
    let told = why(&|file| {
        let clips = list(&mut file.document, "animations");
        let idle = clips.iter().find(|clip| clip["name"] == "Idle").cloned();
        for clip in clips {
            let name = clip["name"].clone();
            clip.clone_from(idle.as_ref().expect("an idle"));
            clip["name"] = name;
        }
    });
    assert!(told.contains("no legs were found"), "{told}");
}

/// Whatever a cloak is like, the model with it is published.
#[test]
fn a_model_is_cooked_whatever_its_cloth_is_like() {
    let scratch = Scratch::new("cloth-cooker");
    let source = scratch.join("assets");
    std::fs::create_dir(&source).expect("a folder");
    let mut still = File::person();
    still.rename_clip("Idle", "Wave");
    still.write(&source.join("still.glb"));
    let mut birds = File::person();
    birds.feathers();
    birds.write(&source.join("birds.glb"));
    let mut cooker = crate::Cooker::open(crate::CookConfig {
        source,
        store: scratch.join("store"),
        profiles: vec![thrum_asset::Profile::Portable],
        quality: crate::Quality::Fast,
        durability: crate::Durability::Process,
    })
    .expect("a cooker");
    let report = cooker.cook_all().expect("a cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let told =
        |(asset, note): &(String, String)| asset.contains("birds") && note.contains("450 pieces");
    assert!(report.notes.iter().any(told), "{:?}", report.notes);
}
