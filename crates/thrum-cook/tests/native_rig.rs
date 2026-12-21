//! ANIMATION WP13.1: a small 20-joint human rig cooked from `.thanim` and `.thloco` sources
//! matches an independent second evaluator's joint samples to within 1 mm across bind pose,
//! chair rise, two planted steps and gaze, reports dropped skin weights and renormalises kept
//! weights, and converts Z-up sources with the conversion named in the report while refusing
//! unsupported handedness or up axes by name.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "small fixture joint and frame counts"
)]
use std::f32::consts::FRAC_PI_2;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use thrum_asset::animation::{
    JointTransform, LocomotionSet, LoopRole, ROOT_PARENT, Skeleton, Skin,
};
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

const ONE_MM: f32 = 0.001;

fn clearing(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/clearing")
        .join(relative)
}

#[derive(Deserialize)]
struct SampleFile {
    joints: Vec<String>,
    walk_stride: f32,
    bind: Vec<[f32; 3]>,
    clips: std::collections::BTreeMap<String, ClipSamples>,
}

#[derive(Deserialize)]
struct ClipSamples {
    duration: f32,
    samples: Vec<TimeSample>,
}

#[derive(Deserialize)]
struct TimeSample {
    time: f32,
    world_travel_x: f32,
    pelvis_y: f32,
    joints: Vec<[f32; 3]>,
}

struct Kitchen {
    root: PathBuf,
    source: PathBuf,
    store: PathBuf,
}

impl Kitchen {
    fn from_values(thanim: &Value, thloco: Option<&Value>) -> (Self, CookReport) {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("thrum-native-rig-{}-{id}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let source = root.join("src");
        let store = root.join("store");
        fs::create_dir_all(&source).expect("create source dir");
        fs::write(
            source.join("human.thanim"),
            serde_json::to_vec(thanim).expect("serialize thanim"),
        )
        .expect("write human.thanim");
        if let Some(loco) = thloco {
            fs::write(
                source.join("human.thloco"),
                serde_json::to_vec(loco).expect("serialize thloco"),
            )
            .expect("write human.thloco");
        }
        let kitchen = Self {
            root,
            source,
            store,
        };
        let report = kitchen.cook();
        (kitchen, report)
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

    fn open_products(&self) -> (Skeleton, Skin, Option<LocomotionSet>) {
        let store = AssetStore::new(&self.store);
        let head = store.read_head().expect("head").expect("published head");
        let manifest = store.load_manifest(&head).expect("manifest");
        let skel_entry = manifest
            .resolve("human/skeleton", &[Profile::Portable])
            .expect("human/skeleton");
        let skeleton =
            Skeleton::open(store.map(&skel_entry.product).expect("map skeleton")).expect("open");
        let skin_entry = manifest
            .resolve("human/skin", &[Profile::Portable])
            .expect("human/skin");
        let skin = Skin::open(store.map(&skin_entry.product).expect("map skin")).expect("open");
        let loco = manifest
            .resolve("human/locomotion", &[Profile::Portable])
            .map(|entry| {
                LocomotionSet::open(store.map(&entry.product).expect("map locomotion"))
                    .expect("open locomotion")
            });
        (skeleton, skin, loco)
    }
}

impl Drop for Kitchen {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn world_positions(skeleton: &Skeleton, locals: &[JointTransform], root_offset: Vec3) -> Vec<Vec3> {
    let joints = skeleton.joints();
    let mut globals = Vec::with_capacity(joints.len());
    for (i, joint) in joints.iter().enumerate() {
        let local = locals[i].matrix();
        let world = if joint.parent == ROOT_PARENT {
            Mat4::from_translation(root_offset) * local
        } else {
            globals[joint.parent as usize] * local
        };
        globals.push(world);
    }
    globals.into_iter().map(|m| m.w_axis.truncate()).collect()
}

fn sample_loop(
    set: &LocomotionSet,
    joints: usize,
    loop_index: usize,
    phase: f32,
) -> Vec<JointTransform> {
    let frames = set.frames(loop_index);
    let count = frames.len() / joints;
    let once = set.loops()[loop_index].role() == LoopRole::Once;
    let at = if once {
        phase.clamp(0.0, 1.0) * (count - 1) as f32
    } else {
        phase.rem_euclid(1.0) * count as f32
    };
    let first = (at as usize).min(count - 1);
    let next = if once {
        (first + 1).min(count - 1)
    } else {
        (first + 1) % count
    };
    let t = at - first as f32;
    (0..joints)
        .map(|j| {
            let a = frames[first * joints + j];
            let b = frames[next * joints + j];
            let qa = Quat::from_array(a.rotation).normalize();
            let mut qb = Quat::from_array(b.rotation).normalize();
            if qa.dot(qb) < 0.0 {
                qb = -qb;
            }
            JointTransform {
                translation: Vec3::from(a.translation)
                    .lerp(Vec3::from(b.translation), t)
                    .to_array(),
                rotation: qa.lerp(qb, t).normalize().to_array(),
                scale: Vec3::from(a.scale).lerp(Vec3::from(b.scale), t).to_array(),
            }
        })
        .collect()
}

fn load_sources() -> (Value, Value, SampleFile) {
    let thanim: Value =
        serde_json::from_slice(&fs::read(clearing("assets/human.thanim")).expect("human.thanim"))
            .expect("parse human.thanim");
    let thloco: Value =
        serde_json::from_slice(&fs::read(clearing("assets/human.thloco")).expect("human.thloco"))
            .expect("parse human.thloco");
    let samples: SampleFile =
        serde_json::from_slice(&fs::read(clearing("human-samples.json")).expect("samples"))
            .expect("parse human-samples.json");
    (thanim, thloco, samples)
}

#[test]
fn cooked_joints_pelvis_height_and_walk_travel_match_independent_samples() {
    let (thanim, thloco, samples) = load_sources();
    let (kitchen, report) = Kitchen::from_values(&thanim, Some(&thloco));
    assert!(
        report.failed.is_empty(),
        "unexpected cook failures: {:?}",
        report.failed
    );

    let (skeleton, _skin, loco) = kitchen.open_products();
    let loco = loco.expect("human/locomotion");
    assert_eq!(skeleton.joints().len(), 20);
    assert_eq!(samples.joints.len(), 20);

    // (1a) Bind pose within 1 mm of independent samples.
    let rest: Vec<JointTransform> = skeleton.joints().iter().map(|j| j.rest).collect();
    let cooked_bind = world_positions(&skeleton, &rest, Vec3::ZERO);
    for (i, (got, want)) in cooked_bind.iter().zip(&samples.bind).enumerate() {
        let err = got.distance(Vec3::from(*want));
        assert!(
            err < ONE_MM,
            "bind joint {i} ({}) error {err:.6} m >= 1 mm",
            samples.joints[i]
        );
    }

    // (1b) Four+ named times in chair-rise, walk (two steps) and gaze within 1 mm.
    let pelvis_idx = samples
        .joints
        .iter()
        .position(|n| n == "pelvis")
        .expect("pelvis joint");

    for (clip_name, clip_samples) in &samples.clips {
        assert!(
            clip_samples.samples.len() >= 4,
            "clip {clip_name} has fewer than 4 samples"
        );
        let loop_index = loco
            .loops()
            .iter()
            .position(|l| l.name() == clip_name)
            .unwrap_or_else(|| panic!("cooked locomotion set lacks clip '{clip_name}'"));

        for sample in &clip_samples.samples {
            let phase = sample.time / clip_samples.duration;
            let locals = sample_loop(&loco, skeleton.joints().len(), loop_index, phase);
            let got = world_positions(
                &skeleton,
                &locals,
                Vec3::new(sample.world_travel_x, 0.0, 0.0),
            );
            for (i, (g, w)) in got.iter().zip(&sample.joints).enumerate() {
                let err = g.distance(Vec3::from(*w));
                assert!(
                    err < ONE_MM,
                    "clip '{clip_name}' t={:.3}s joint {i} ({}) error {err:.6} m >= 1 mm",
                    sample.time,
                    samples.joints[i]
                );
            }
            // (2) Pelvis height through the chair rise within 1 mm at every sampled time.
            if clip_name == "chair-rise" {
                let pelvis_err = (got[pelvis_idx].y - sample.pelvis_y).abs();
                assert!(
                    pelvis_err < ONE_MM,
                    "chair-rise t={:.3}s pelvis height error {pelvis_err:.6} m >= 1 mm",
                    sample.time
                );
            }
        }
    }

    // Confirm chair-rise actually lifts the pelvis substantially (seated -> standing).
    let rise = &samples.clips["chair-rise"].samples;
    let rise_delta =
        rise.last().expect("last rise").pelvis_y - rise.first().expect("first rise").pelvis_y;
    assert!(
        rise_delta > 0.30,
        "expected pelvis lift > 0.30 m through chair rise, got {rise_delta:.4} m"
    );

    // (3) Over the two steps, ground travel equals source travel within 1 mm and is not twice it.
    let walk_idx = loco
        .loops()
        .iter()
        .position(|l| l.name() == "walk")
        .expect("walk loop");
    let cooked_stride = loco.loops()[walk_idx].cover;
    assert!(
        (cooked_stride - samples.walk_stride).abs() < ONE_MM,
        "cooked stride {cooked_stride:.6} m differs from source travel {:.6} m by >= 1 mm",
        samples.walk_stride
    );
    // Root stays in place (x = 0) at every frame of walk, so world travel is applied once.
    let start_locals = sample_loop(&loco, skeleton.joints().len(), walk_idx, 0.0);
    let end_locals = sample_loop(&loco, skeleton.joints().len(), walk_idx, 0.9999);
    let start_root = world_positions(&skeleton, &start_locals, Vec3::ZERO)[0];
    let end_root = world_positions(&skeleton, &end_locals, Vec3::new(cooked_stride, 0.0, 0.0))[0];
    let total_travel = end_root.x - start_root.x;
    assert!(
        (total_travel - samples.walk_stride).abs() < ONE_MM,
        "two-step ground travel {total_travel:.6} m != source {:.6} m",
        samples.walk_stride
    );
    assert!(
        (total_travel - 2.0 * samples.walk_stride).abs() > 0.5 * samples.walk_stride,
        "ground travel must not be doubled"
    );
}

#[test]
fn skin_weights_beyond_four_are_dropped_reported_and_renormalised() {
    let (mut thanim, _thloco, _samples) = load_sources();
    let vertices = thanim["vertices"].as_array_mut().expect("vertices array");
    // Vertex 0: 5 influences -> drops 1 (0.05).
    vertices[0]["joints"] = json!([1, 2, 3, 4, 5]);
    vertices[0]["weights"] = json!([0.45, 0.25, 0.15, 0.10, 0.05]);
    // Vertex 1: 6 influences -> drops 2 (0.08 and 0.04); largest dropped overall = 0.08.
    vertices[1]["joints"] = json!([1, 2, 3, 4, 5, 6]);
    vertices[1]["weights"] = json!([0.40, 0.22, 0.16, 0.10, 0.08, 0.04]);

    let (kitchen, report) = Kitchen::from_values(&thanim, None);
    assert!(report.failed.is_empty(), "cook failed: {:?}", report.failed);

    let anim_report = report
        .animations
        .iter()
        .find(|r| r.asset == "human")
        .expect("human animation cook report");
    assert_eq!(anim_report.dropped_skin_influences, 3);
    assert!(
        (anim_report.max_dropped_skin_weight - 0.08).abs() < 1e-6,
        "expected max dropped weight 0.08, got {}",
        anim_report.max_dropped_skin_weight
    );

    let (_skeleton, skin, _) = kitchen.open_products();
    let v0 = skin.vertices()[0];
    let v1 = skin.vertices()[1];
    let sum0: f32 = v0.weights.iter().sum();
    let sum1: f32 = v1.weights.iter().sum();
    assert!(
        (sum0 - 1.0).abs() < 1e-5,
        "v0 weights not normalised: {sum0}"
    );
    assert!(
        (sum1 - 1.0).abs() < 1e-5,
        "v1 weights not normalised: {sum1}"
    );
    assert!((v0.weights[0] - 0.45 / 0.95).abs() < 1e-5);
    assert!((v1.weights[0] - 0.40 / 0.88).abs() < 1e-5);
}

fn f32_at(arr: &[Value], index: usize) -> f32 {
    arr[index].as_f64().expect("float value") as f32
}

fn rotate_vec3_json(v: &Value, q: Quat) -> Value {
    let arr = v.as_array().expect("vec3");
    let vec = Vec3::new(f32_at(arr, 0), f32_at(arr, 1), f32_at(arr, 2));
    let out = q * vec;
    json!([out.x, out.y, out.z])
}

fn conjugate_transform_json(t: &Value, q: Quat) -> Value {
    let arr = t.as_array().expect("transform");
    let pos = arr[0].as_array().expect("pos");
    let rot = arr[1].as_array().expect("rot");
    let scl = arr[2].as_array().expect("scl");
    let p = q * Vec3::new(f32_at(pos, 0), f32_at(pos, 1), f32_at(pos, 2));
    let r = Quat::from_xyzw(
        f32_at(rot, 0),
        f32_at(rot, 1),
        f32_at(rot, 2),
        f32_at(rot, 3),
    )
    .normalize();
    let r_out = (q * r * q.inverse()).normalize();
    let s = [f32_at(scl, 0), f32_at(scl, 2), f32_at(scl, 1)];
    json!([
        [p.x, p.y, p.z],
        [r_out.x, r_out.y, r_out.z, r_out.w],
        [s[0], s[1], s[2]]
    ])
}

#[test]
fn z_up_source_converts_and_reports_while_bad_axes_are_refused_by_name() {
    let (thanim_y, thloco_y, _samples) = load_sources();
    let (kitchen_y, report_y) = Kitchen::from_values(&thanim_y, Some(&thloco_y));
    assert!(
        report_y.failed.is_empty(),
        "Y-up cook failed: {:?}",
        report_y.failed
    );
    let (skel_y, skin_y, loco_y) = kitchen_y.open_products();
    let loco_y = loco_y.expect("y-up locomotion");

    // Author the exact same rig in right-handed Z-up (+90 deg about +X from Y-up).
    let y_to_z = Quat::from_rotation_x(FRAC_PI_2);
    let mut thanim_z = thanim_y.clone();
    thanim_z["up_axis"] = json!("z");
    thanim_z["handedness"] = json!("right");
    for joint in thanim_z["joints"].as_array_mut().expect("joints") {
        joint["rest"] = conjugate_transform_json(&joint["rest"], y_to_z);
    }
    for vertex in thanim_z["vertices"].as_array_mut().expect("vertices") {
        vertex["position"] = rotate_vec3_json(&vertex["position"], y_to_z);
        vertex["normal"] = rotate_vec3_json(&vertex["normal"], y_to_z);
    }
    for frame in thanim_z["poses"].as_array_mut().expect("poses") {
        for transform in frame.as_array_mut().expect("frame") {
            *transform = conjugate_transform_json(transform, y_to_z);
        }
    }

    let mut thloco_z = thloco_y.clone();
    thloco_z["up_axis"] = json!("z");
    thloco_z["handedness"] = json!("right");
    for clip in thloco_z["clips"]
        .as_object_mut()
        .expect("clips")
        .values_mut()
    {
        for frame in clip["poses"].as_array_mut().expect("clip poses") {
            for transform in frame.as_array_mut().expect("clip frame") {
                *transform = conjugate_transform_json(transform, y_to_z);
            }
        }
    }

    let (kitchen_z, report_z) = Kitchen::from_values(&thanim_z, Some(&thloco_z));
    assert!(
        report_z.failed.is_empty(),
        "Z-up cook failed: {:?}",
        report_z.failed
    );

    let anim_z = report_z
        .animations
        .iter()
        .find(|r| r.asset == "human")
        .expect("Z-up animation report");
    assert_eq!(
        anim_z.axis_conversion.as_deref(),
        Some("Z-up to Y-up"),
        "expected Z-up conversion named in cook report"
    );

    let (skel_z, skin_z, loco_z) = kitchen_z.open_products();
    let loco_z = loco_z.expect("z-up locomotion");

    // Compare bind joint world positions and mesh vertices against the Y-up rig.
    let bind_y = world_positions(
        &skel_y,
        &skel_y.joints().iter().map(|j| j.rest).collect::<Vec<_>>(),
        Vec3::ZERO,
    );
    let bind_z = world_positions(
        &skel_z,
        &skel_z.joints().iter().map(|j| j.rest).collect::<Vec<_>>(),
        Vec3::ZERO,
    );
    for (i, (py, pz)) in bind_y.iter().zip(&bind_z).enumerate() {
        let err = py.distance(*pz);
        assert!(err < ONE_MM, "Z-up bind joint {i} differs by {err:.6} m");
    }
    for (i, (vy, vz)) in skin_y.vertices().iter().zip(skin_z.vertices()).enumerate() {
        let pos_err = Vec3::from(vy.position).distance(Vec3::from(vz.position));
        assert!(
            pos_err < ONE_MM,
            "Z-up vertex {i} pos differs by {pos_err:.6} m"
        );
        let n_dot = Vec3::from(vy.normal).dot(Vec3::from(vz.normal));
        assert!(n_dot > 0.999, "Z-up vertex {i} normal dot {n_dot}");
    }
    let walk_y = loco_y
        .loops()
        .iter()
        .find(|l| l.name() == "walk")
        .expect("y-up walk");
    let walk_z = loco_z
        .loops()
        .iter()
        .find(|l| l.name() == "walk")
        .expect("z-up walk");
    assert!(
        (walk_y.cover - walk_z.cover).abs() < ONE_MM,
        "Z-up stride {} differs from Y-up stride {}",
        walk_z.cover,
        walk_y.cover
    );

    // A `.thloco` that omits `up_axis` inherits its sibling Z-up `.thanim`'s conversion.
    let mut thloco_z_inherited = thloco_z.clone();
    thloco_z_inherited
        .as_object_mut()
        .expect("thloco obj")
        .remove("up_axis");
    thloco_z_inherited
        .as_object_mut()
        .expect("thloco obj")
        .remove("handedness");
    let (kitchen_z_inh, report_z_inh) = Kitchen::from_values(&thanim_z, Some(&thloco_z_inherited));
    assert!(
        report_z_inh.failed.is_empty(),
        "Z-up inherited cook failed: {:?}",
        report_z_inh.failed
    );
    let (_, _, loco_z_inh) = kitchen_z_inh.open_products();
    let walk_z_inh = loco_z_inh
        .expect("inherited loco")
        .loops()
        .iter()
        .find(|l| l.name() == "walk")
        .expect("inherited walk")
        .cover;
    assert!((walk_z_inh - walk_y.cover).abs() < ONE_MM);

    // Explicit axis mismatch between `.thanim` and `.thloco` is refused in both directions.
    let (_k_mismatch_1, report_m1) = Kitchen::from_values(&thanim_y, Some(&thloco_z));
    assert!(
        report_m1
            .failed
            .iter()
            .any(|(_, reason)| reason.contains("does not match sibling skeleton")),
        "expected Y-up thanim / Z-up thloco mismatch refusal, got {:?}",
        report_m1.failed
    );
    let mut thloco_y_explicit = thloco_y;
    thloco_y_explicit["up_axis"] = json!("y");
    let (_k_mismatch_2, report_m2) = Kitchen::from_values(&thanim_z, Some(&thloco_y_explicit));
    assert!(
        report_m2
            .failed
            .iter()
            .any(|(_, reason)| reason.contains("does not match sibling skeleton")),
        "expected Z-up thanim / Y-up thloco mismatch refusal, got {:?}",
        report_m2.failed
    );

    // Unsupported handedness and up-axis are refused by name.
    let mut left_handed = thanim_y.clone();
    left_handed["handedness"] = json!("left");
    let (_k_lh, report_lh) = Kitchen::from_values(&left_handed, None);
    assert!(
        report_lh
            .failed
            .iter()
            .any(|(_, reason)| reason.contains("handedness") && reason.contains("left")),
        "expected left-handed source refusal naming 'left', got {:?}",
        report_lh.failed
    );

    let mut x_up = thanim_y;
    x_up["up_axis"] = json!("x");
    let (_k_x, report_x) = Kitchen::from_values(&x_up, None);
    assert!(
        report_x
            .failed
            .iter()
            .any(|(_, reason)| reason.contains("up axis") && reason.contains('x')),
        "expected X-up source refusal naming 'x', got {:?}",
        report_x.failed
    );
}
