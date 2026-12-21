//! ANIMATION WP12.1: the clearing's two-legged fixture has a ragdoll source beside its
//! skeleton, cooking to deterministic product bytes with validated shapes, masses, limited
//! joints and non-colliding pairs, and refusing bad sources by name.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{Mat4, Vec3};
use serde_json::{Value, json};
use thrum_asset::animation::{ROOT_PARENT, RagdollRig, RagdollShapeKind, Skeleton};
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn clearing(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/clearing")
        .join(relative)
}

fn source(relative: &str) -> Value {
    serde_json::from_slice(&fs::read(clearing(relative)).expect("read clearing source"))
        .expect("parse json")
}

struct Kitchen {
    root: PathBuf,
    source: PathBuf,
    store: PathBuf,
}

impl Kitchen {
    fn new(ragdoll: &Value) -> (Self, CookReport) {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("thrum-ragdoll-{}-{id}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let source_dir = root.join("src");
        let store_dir = root.join("store");
        fs::create_dir_all(&source_dir).expect("create source dir");
        fs::copy(
            clearing("assets/walker.thanim"),
            source_dir.join("walker.thanim"),
        )
        .expect("copy walker.thanim");
        let kitchen = Self {
            root,
            source: source_dir,
            store: store_dir,
        };
        kitchen.write_ragdoll(ragdoll);
        let report = kitchen.cook();
        (kitchen, report)
    }

    fn write_ragdoll(&self, value: &Value) {
        fs::write(
            self.source.join("walker.thragdoll"),
            serde_json::to_vec_pretty(value).expect("serialize"),
        )
        .expect("write walker.thragdoll");
    }

    fn cook(&self) -> CookReport {
        let mut cooker = Cooker::open(CookConfig {
            source: self.source.clone(),
            store: self.store.clone(),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open cooker");
        cooker.cook_all().expect("cook")
    }

    fn published(&self) -> (RagdollRig, Skeleton, Vec<u8>) {
        let store = AssetStore::new(&self.store);
        let head = store.read_head().expect("head").expect("published head");
        let manifest = store.load_manifest(&head).expect("manifest");
        let rag_entry = manifest
            .resolve("walker/ragdoll", &[Profile::Portable])
            .expect("walker/ragdoll entry");
        let rag_bytes = store.map(&rag_entry.product).expect("map ragdoll");
        let raw = rag_bytes.to_vec();
        let ragdoll = RagdollRig::open(rag_bytes).expect("open ragdoll");
        let skel_entry = manifest
            .resolve("walker/skeleton", &[Profile::Portable])
            .expect("walker/skeleton entry");
        let skeleton = Skeleton::open(store.map(&skel_entry.product).expect("map skeleton"))
            .expect("open skeleton");
        (ragdoll, skeleton, raw)
    }
}

impl Drop for Kitchen {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn refusal(ragdoll: &Value) -> String {
    let (_, report) = Kitchen::new(ragdoll);
    assert!(
        !report.failed.is_empty(),
        "expected ragdoll cook to fail, but it succeeded"
    );
    report
        .failed
        .iter()
        .find(|(name, _)| name == "walker/ragdoll")
        .map_or_else(
            || format!("{:?}", report.failed),
            |(_, reason)| reason.clone(),
        )
}

fn bind_world(skeleton: &Skeleton) -> Vec<Mat4> {
    let mut world = Vec::with_capacity(skeleton.joints().len());
    for joint in skeleton.joints() {
        let local = joint.rest.matrix();
        let parent = if joint.parent == ROOT_PARENT {
            Mat4::IDENTITY
        } else {
            world[joint.parent as usize]
        };
        world.push(parent * local);
    }
    world
}

#[test]
fn walker_ragdoll_cooks_shapes_masses_joints_and_excludes() {
    let src = source("assets/walker.thragdoll");
    let (kitchen, report) = Kitchen::new(&src);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (rig, skeleton, _) = kitchen.published();
    assert!(rig.matches(&skeleton));
    assert_eq!(rig.bodies().len(), 17);
    assert_eq!(rig.joints().len(), 16);

    // (1) Every mapped bone has a valid shape (capsule, cuboid, sphere) and positive mass
    // summing to the declared total within 0.01%.
    let mut has_capsule = false;
    let mut has_cuboid = false;
    let mut has_sphere = false;
    let mut mass_sum = 0.0_f64;
    for body in rig.bodies() {
        assert!(body.mass > 0.0);
        mass_sum += f64::from(body.mass);
        match body.shape_kind().expect("valid shape kind") {
            RagdollShapeKind::Capsule => {
                has_capsule = true;
                assert!(body.params[0] > 0.0 && body.params[1] >= 0.0);
            }
            RagdollShapeKind::Cuboid => {
                has_cuboid = true;
                assert!(body.params[0] > 0.0 && body.params[1] > 0.0 && body.params[2] > 0.0);
            }
            RagdollShapeKind::Sphere => {
                has_sphere = true;
                assert!(body.params[0] > 0.0);
            }
        }
    }
    assert!(has_capsule && has_cuboid && has_sphere);
    let total = f64::from(rig.total_mass());
    assert!(
        (mass_sum - total).abs() <= total * 1e-4,
        "mass sum {mass_sum} differs from total {total} by more than 0.01%"
    );

    // (2) Every joint uses DYNAMICS-3D's names, and its two frames meet in bind pose within 1e-4.
    let world = bind_world(&skeleton);
    for joint in rig.joints() {
        let kind = joint.kind().expect("valid joint kind");
        assert!(matches!(
            kind.as_str(),
            "fixed" | "ball" | "hinge" | "slider" | "swing_twist"
        ));
        let p_body = &rig.bodies()[joint.parent_body as usize];
        let c_body = &rig.bodies()[joint.child_body as usize];
        let p_world = world[p_body.joint as usize].transform_point3(joint.parent_anchor_vec());
        let c_world = world[c_body.joint as usize].transform_point3(joint.child_anchor_vec());
        let gap = (p_world - c_world).length();
        assert!(
            gap <= 1e-4,
            "joint {} -> {} frames separated by {gap} in bind pose",
            p_body.name(),
            c_body.name()
        );
        // (3) Every jointed pair is in the non-colliding exclude list.
        assert!(
            rig.excludes_pair(joint.parent_body, joint.child_body),
            "jointed pair {} -> {} missing from excludes",
            p_body.name(),
            c_body.name()
        );
    }

    // Explicit extra excludes are also present.
    let (lt, _) = rig.body_by_name("leg-left/thigh").expect("left thigh");
    let (rt, _) = rig.body_by_name("leg-right/thigh").expect("right thigh");
    assert!(rig.excludes_pair(
        u32::try_from(lt).expect("body index"),
        u32::try_from(rt).expect("body index")
    ));
    assert!(rig.excludes().len() >= rig.joints().len() + 2);
}

#[test]
fn product_bytes_are_identical_on_recook_and_reordered_entries() {
    let src = source("assets/walker.thragdoll");
    let (k1, r1) = Kitchen::new(&src);
    assert!(r1.failed.is_empty(), "{:?}", r1.failed);
    let (_, _, bytes1) = k1.published();

    let (k2, r2) = Kitchen::new(&src);
    assert!(r2.failed.is_empty(), "{:?}", r2.failed);
    let (_, _, bytes2) = k2.published();
    assert_eq!(bytes1, bytes2, "second cook must produce identical bytes");

    let mut reordered = src;
    reordered["bodies"]
        .as_array_mut()
        .expect("bodies array")
        .reverse();
    reordered["joints"]
        .as_array_mut()
        .expect("joints array")
        .reverse();
    let excl = reordered["exclude"].as_array_mut().expect("exclude array");
    excl.reverse();
    for pair in excl.iter_mut() {
        pair.as_array_mut().expect("pair array").reverse();
    }
    let (k3, r3) = Kitchen::new(&reordered);
    assert!(r3.failed.is_empty(), "{:?}", r3.failed);
    let (_, _, bytes3) = k3.published();
    assert_eq!(
        bytes1, bytes3,
        "reordered source entries must produce identical product bytes"
    );
}

#[test]
fn bad_sources_are_refused_by_name() {
    let base = source("assets/walker.thragdoll");

    // 1. A bone the skeleton lacks.
    let mut bad = base.clone();
    bad["bodies"][0]["bone"] = json!("missing-tail");
    let msg = refusal(&bad);
    assert!(msg.contains("missing-tail"), "{msg}");

    // 2. A joint axis of no length.
    let mut bad = base.clone();
    let knee_idx = bad["joints"]
        .as_array()
        .expect("joints array")
        .iter()
        .position(|j| j["child"] == "leg-left/shin")
        .expect("left knee joint");
    bad["joints"][knee_idx]["axis"] = json!([0.0, 0.0, 0.0]);
    let msg = refusal(&bad);
    assert!(msg.contains("leg-left/shin"), "{msg}");

    // 3. A limit whose lower bound is above its upper (hinge and swing_twist).
    let mut bad = base.clone();
    bad["joints"][knee_idx]["limits"] = json!([0.5, -0.5]);
    let msg = refusal(&bad);
    assert!(msg.contains("leg-left/shin"), "{msg}");

    let mut bad = base.clone();
    let shoulder_idx = bad["joints"]
        .as_array()
        .expect("joints array")
        .iter()
        .position(|j| j["child"] == "arm-left/upper")
        .expect("left shoulder joint");
    bad["joints"][shoulder_idx]["twist"] = json!([1.0, -1.0]);
    let msg = refusal(&bad);
    assert!(msg.contains("arm-left/upper"), "{msg}");

    // 4. A shape of no size (capsule, cuboid, sphere).
    let mut bad = base.clone();
    let head_idx = bad["bodies"]
        .as_array()
        .expect("bodies array")
        .iter()
        .position(|b| b["bone"] == "head")
        .expect("head body");
    bad["bodies"][head_idx]["shape"]["radius"] = json!(0.0);
    let msg = refusal(&bad);
    assert!(msg.contains("head"), "{msg}");

    let mut bad = base.clone();
    bad["bodies"][0]["shape"]["half"] = json!([0.11, 0.0, 0.16]);
    let msg = refusal(&bad);
    assert!(msg.contains("pelvis"), "{msg}");

    let mut bad = base.clone();
    let thigh_idx = bad["bodies"]
        .as_array()
        .expect("bodies array")
        .iter()
        .position(|b| b["bone"] == "leg-left/thigh")
        .expect("left thigh body");
    bad["bodies"][thigh_idx]["shape"]["radius"] = json!(0.0);
    let msg = refusal(&bad);
    assert!(msg.contains("leg-left/thigh"), "{msg}");

    // 5. A total mass of zero.
    let mut bad = base.clone();
    bad["total_mass"] = json!(0.0);
    let msg = refusal(&bad);
    assert!(msg.contains("total_mass"), "{msg}");

    // 6. An excluded pair naming an unknown bone.
    let mut bad = base.clone();
    bad["exclude"]
        .as_array_mut()
        .expect("exclude array")
        .push(json!(["pelvis", "phantom-wing"]));
    let msg = refusal(&bad);
    assert!(msg.contains("phantom-wing"), "{msg}");
}

#[test]
fn refused_replacement_leaves_last_good_rig_in_use() {
    let base = source("assets/walker.thragdoll");
    let (kitchen, report) = Kitchen::new(&base);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (_, _, good_bytes) = kitchen.published();

    let mut bad = base;
    bad["total_mass"] = json!(0.0);
    kitchen.write_ragdoll(&bad);
    let second = kitchen.cook();
    assert!(
        !second.failed.is_empty(),
        "expected invalid replacement to fail"
    );
    let (_, _, after_bytes) = kitchen.published();
    assert_eq!(good_bytes, after_bytes);
}

#[test]
fn all_five_dynamics3d_joint_kinds_cook_and_open() {
    let mut src = source("assets/walker.thragdoll");
    let joints = src["joints"].as_array_mut().expect("joints array");
    // Replace a few joints with fixed, ball and slider to prove all five DYNAMICS-3D kinds.
    for j in joints.iter_mut() {
        match j["child"].as_str().expect("child name") {
            "neck" => {
                *j = json!({
                    "parent": "chest",
                    "child": "neck",
                    "kind": "fixed"
                });
            }
            "head" => {
                *j = json!({
                    "parent": "neck",
                    "child": "head",
                    "kind": "ball",
                    "axis": [0.0, 1.0, 0.0],
                    "swing_limit": 0.6
                });
            }
            "arm-left/hand" => {
                *j = json!({
                    "parent": "arm-left/lower",
                    "child": "arm-left/hand",
                    "kind": "slider",
                    "axis": [0.0, -1.0, 0.0],
                    "limits": [-0.02, 0.02]
                });
            }
            _ => {}
        }
    }
    let (kitchen, report) = Kitchen::new(&src);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (rig, _, _) = kitchen.published();
    let kinds: Vec<&str> = rig
        .joints()
        .iter()
        .map(|j| j.kind().expect("joint kind").as_str())
        .collect();
    for required in ["fixed", "ball", "hinge", "slider", "swing_twist"] {
        assert!(
            kinds.contains(&required),
            "expected joint kind '{required}' in {kinds:?}"
        );
    }
    // Check Vec3 import used in bind_world check above.
    let _ = Vec3::ZERO;
}
