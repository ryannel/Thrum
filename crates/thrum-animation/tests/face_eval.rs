//! ANIMATION WP14.2: the cooked head's vertices are where a second evaluator, which reads the
//! glTF source and shares no code with the engine, puts them (`examples/clearing/eval_head.py`),
//! and a weight a caller holds leaves every other weight on the clip.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::{Quat, Vec3};
use serde::Deserialize;
use thrum_animation::{Face, FaceError, FacePose, FaceSurface};
use thrum_asset::animation::{FaceRig, Skeleton, Skin};
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};

const TENTH_MM: f32 = 0.0001;

#[derive(Deserialize)]
struct Samples {
    moments: Vec<Moment>,
}

#[derive(Deserialize)]
struct Moment {
    name: String,
    clip: Option<String>,
    time: Option<f32>,
    /// Weights a caller sets.
    #[serde(default)]
    weights: BTreeMap<String, f32>,
    /// Joint turns a caller sets.
    #[serde(default)]
    rotations: BTreeMap<String, [f32; 4]>,
    /// Every shape's weight, correctives worked out.
    resolved: Vec<f32>,
    positions: Vec<[f32; 3]>,
}

fn clearing(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/clearing")
        .join(name)
}

fn moments() -> Vec<Moment> {
    let bytes = fs::read(clearing("head-samples.json")).expect("the evaluator's samples");
    serde_json::from_slice::<Samples>(&bytes)
        .expect("samples")
        .moments
}

fn cook_head() -> Face {
    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let scratch = std::env::temp_dir().join(format!("thrum-face-eval-{}-{id}", std::process::id()));
    drop(fs::remove_dir_all(&scratch));
    let source = scratch.join("src");
    fs::create_dir_all(&source).expect("source folder");
    fs::copy(clearing("head.face.gltf"), source.join("head.face.gltf")).expect("copy the head");
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: scratch.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker");
    let report = cooker.cook_all().expect("cook the head");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let store = AssetStore::new(scratch.join("store"));
    let head = store.read_head().expect("read").expect("a publication");
    let manifest = store.load_manifest(&head).expect("manifest");
    let map = |name: &str| {
        let entry = manifest
            .resolve(name, &[Profile::Portable])
            .expect("a published product");
        store.map(&entry.product).expect("map product")
    };
    let face = Face::new(
        Arc::new(Skeleton::open(map("head/skeleton")).expect("skeleton")),
        Arc::new(Skin::open(map("head/skin")).expect("skin")),
        Arc::new(FaceRig::open(map("head/face")).expect("face rig")),
    )
    .expect("products cooked together");
    drop(fs::remove_dir_all(&scratch));
    face
}

fn pose_at(face: &Face, moment: &Moment) -> FacePose {
    let mut pose = face.pose();
    if let (Some(name), Some(time)) = (&moment.clip, moment.time) {
        let clip = face.rig().clips().position(|clip| clip.name() == name);
        face.sample(&mut pose, clip.expect("a known clip"), time)
            .expect("sample the clip");
    }
    for (name, &value) in &moment.weights {
        face.hold(&mut pose, name, value).expect("a named weight");
    }
    for (name, &rotation) in &moment.rotations {
        let joint = face.rig().joints().position(|joint| joint == name);
        pose.joints_mut()[joint.expect("a named joint")].rotation = rotation;
    }
    pose
}

#[test]
fn the_cooked_head_is_where_its_source_says() {
    let face = cook_head();
    let mut surface = FaceSurface::default();
    let moments = moments();
    let named: Vec<_> = moments.iter().map(|moment| moment.name.as_str()).collect();
    assert_eq!(
        named[..4],
        [
            "neutral",
            "blink half closed",
            "smile and open jaw",
            "jaw joint turned"
        ]
    );
    for moment in &moments {
        face.deform(&pose_at(&face, moment), &mut surface);
        assert_eq!(surface.positions.len(), moment.positions.len());
        for (index, (&got, &expected)) in
            surface.positions.iter().zip(&moment.positions).enumerate()
        {
            let miss = got.distance(Vec3::from(expected));
            assert!(
                miss < TENTH_MM,
                "{}: vertex {index} is {miss} m from its sample",
                moment.name
            );
        }
        for (shape, (&got, &expected)) in face
            .rig()
            .shapes()
            .zip(surface.weights.iter().zip(&moment.resolved))
        {
            assert!(
                (got - expected).abs() < 1e-5,
                "{}: '{}' is {got}, not {expected}",
                moment.name,
                shape.name
            );
        }
        assert!(surface.normals.iter().all(|normal| normal.is_normalized()));
    }
}

/// The samples would pass an evaluator that left something out only if that made no difference.
#[test]
fn each_part_of_the_evaluation_moves_the_samples() {
    let face = cook_head();
    let moments = moments();
    let neutral = &moments[0].positions;
    for moment in &moments[1..] {
        let moved = neutral
            .iter()
            .zip(&moment.positions)
            .map(|(&a, &b)| Vec3::from(a).distance(Vec3::from(b)))
            .fold(0.0, f32::max);
        assert!(moved > 20.0 * TENTH_MM, "{} moves {moved} m", moment.name);
    }
    let corrective = face.rig().shape("smileJawOpen").expect("the corrective");
    let share = moments[2].resolved[corrective];
    let furthest = face
        .rig()
        .shapes()
        .nth(corrective)
        .expect("the corrective")
        .offsets
        .iter()
        .map(|offset| share * Vec3::from(offset.position).length())
        .fold(0.0, f32::max);
    assert!(
        furthest > 10.0 * TENTH_MM,
        "the corrective moves {furthest} m"
    );
}

#[test]
fn a_held_weight_leaves_the_others_on_the_clip_until_released() {
    let face = cook_head();
    let index = |name: &str| face.rig().shape(name).expect("a named weight");
    let (blink, smile, jaw, both) = (
        index("eyeBlinkLeft"),
        index("smile"),
        index("jawOpen"),
        index("smileJawOpen"),
    );
    let (mut held, mut free) = (face.pose(), face.pose());
    let (mut with, mut without) = (FaceSurface::default(), FaceSurface::default());
    let mut heads = Vec::new();
    face.hold(&mut held, "eyeBlinkLeft", 0.9).expect("hold");
    for tick in 0_u8..=20 {
        let seconds = f32::from(tick) * 0.1;
        if tick == 14 {
            face.release(&mut held, "eyeBlinkLeft").expect("release");
        }
        face.sample(&mut held, 0, seconds).expect("sample");
        face.sample(&mut free, 0, seconds).expect("sample");
        assert_eq!(held.joints(), free.joints());
        heads.push(Quat::from_array(held.joints()[0].rotation));
        face.deform(&held, &mut with);
        face.deform(&free, &mut without);
        if tick < 14 {
            assert_eq!(with.weights[blink].to_bits(), 0.9_f32.to_bits());
            with.weights[blink] = without.weights[blink];
            assert_eq!(with.weights, without.weights);
        } else {
            assert_eq!(with.weights, without.weights);
            assert_eq!(with.positions, without.positions);
        }
    }
    assert!(
        heads
            .windows(2)
            .any(|pair| pair[0].angle_between(pair[1]) > 0.01),
        "the head turns"
    );

    // A held driver carries into the corrective.
    face.hold(&mut held, "smile", 0.25).expect("hold");
    face.sample(&mut held, 0, 1.2).expect("sample");
    face.deform(&held, &mut with);
    assert_eq!(with.weights[smile].to_bits(), 0.25_f32.to_bits());
    assert!(with.weights[jaw] > 0.5);
    assert!((with.weights[both] - 0.25 * with.weights[jaw]).abs() < 1e-6);
}

#[test]
fn a_request_the_head_cannot_meet_is_refused_by_name() {
    let face = cook_head();
    let mut pose = face.pose();
    assert_eq!(
        face.hold(&mut pose, "frown", 1.0),
        Err(FaceError::UnknownWeight("frown".into()))
    );
    assert_eq!(
        face.hold(&mut pose, "smileJawOpen", 1.0),
        Err(FaceError::Corrective("smileJawOpen".into()))
    );
    assert_eq!(
        face.hold(&mut pose, "smile", f32::NAN),
        Err(FaceError::NotFinite("smile".into()))
    );
    assert_eq!(
        face.sample(&mut pose, 1, 0.0),
        Err(FaceError::UnknownClip(1))
    );
}
