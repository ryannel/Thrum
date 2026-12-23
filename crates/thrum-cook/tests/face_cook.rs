//! ANIMATION WP14.1: a small animated head cooks from glTF to a face rig that lists its joints,
//! named shape weights, correctives with their drivers and clip channels, and a head the cooker
//! cannot use is refused by name.
use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use thrum_asset::animation::{
    ChannelParts, ChannelTarget, ClipParts, FaceClip, FaceParts, FaceRig, Interpolation,
    ROOT_PARENT, ShapeOffset, ShapeParts, Skeleton, Skin,
};
use thrum_asset::{AssetStore, ContentHash, ProductBytes, Profile};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

const PRODUCTS: [&str; 3] = ["head/face", "head/skeleton", "head/skin"];

fn source() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/clearing/head.face.gltf");
    serde_json::from_slice(&fs::read(path).expect("the clearing's head")).expect("glTF JSON")
}

struct Kitchen {
    scratch: Scratch,
    cooker: Cooker,
}

impl Kitchen {
    fn new() -> Self {
        let scratch = Scratch::new("face-cook");
        fs::create_dir(scratch.join("src")).expect("source folder");
        let cooker = Cooker::open(CookConfig {
            source: scratch.join("src"),
            store: scratch.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open cooker");
        Self { scratch, cooker }
    }

    fn cook(&mut self, name: &str, source: &Value) -> CookReport {
        let bytes = serde_json::to_vec(source).expect("glTF JSON");
        fs::write(self.scratch.join("src").join(name), bytes).expect("write source");
        self.cooker.cook_all().expect("cook cycle")
    }

    fn names(&self) -> Vec<String> {
        let store = AssetStore::new(self.scratch.join("store"));
        let head = store.read_head().expect("read").expect("a publication");
        let manifest = store.load_manifest(&head).expect("manifest");
        let mut names: Vec<_> = manifest.entries().map(|e| e.name.to_owned()).collect();
        names.sort();
        names
    }

    fn open(&self) -> (Skeleton, Skin, FaceRig) {
        let store = AssetStore::new(self.scratch.join("store"));
        let head = store.read_head().expect("read").expect("a publication");
        let manifest = store.load_manifest(&head).expect("manifest");
        let map = |name: &str| {
            let entry = manifest
                .resolve(name, &[Profile::Portable])
                .expect("a published product");
            store.map(&entry.product).expect("map product")
        };
        (
            Skeleton::open(map("head/skeleton")).expect("skeleton"),
            Skin::open(map("head/skin")).expect("skin"),
            FaceRig::open(map("head/face")).expect("face rig"),
        )
    }
}

/// The reason all three products give for refusing `source`.
fn refusal(source: &Value) -> String {
    let report = Kitchen::new().cook("head.face.gltf", source);
    let names: Vec<_> = report
        .failed
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names, PRODUCTS, "{:?}", report.failed);
    assert_eq!(report.cooked, 0);
    report.failed[0].1.clone()
}

/// Replace accessor `index` with one over `values`, in a buffer of its own.
fn set_floats(source: &mut Value, index: usize, values: &[f32]) {
    use std::fmt::Write as _;

    let mut uri = String::from("data:application/octet-stream;base64,");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    let length = bytes.len();
    bytes.resize(length.next_multiple_of(3), 0);
    for &[a, b, c] in bytes.as_chunks::<3>().0 {
        let word = u32::from_be_bytes([0, a, b, c]);
        for shift in [18, 12, 6, 0] {
            let letter = alphabet[(word >> shift) as usize & 63];
            write!(uri, "{}", char::from(letter)).expect("write to a string");
        }
    }
    let push = |list: &mut Value, item: Value| {
        let list = list.as_array_mut().expect("a glTF list");
        list.push(item);
        list.len() - 1
    };
    let buffer = push(
        &mut source["buffers"],
        json!({"byteLength": length, "uri": uri}),
    );
    let view = push(
        &mut source["bufferViews"],
        json!({"buffer": buffer, "byteOffset": 0, "byteLength": length}),
    );
    let accessor = &mut source["accessors"][index];
    accessor["bufferView"] = view.into();
    let width = match accessor["type"].as_str() {
        Some("SCALAR") => 1,
        Some("VEC3") => 3,
        _ => 4,
    };
    accessor["count"] = (values.len() / width).into();
}

/// Index of the clip's weight sampler and of its output accessor.
fn weight_channel(source: &Value) -> (usize, usize) {
    let index = |value: &Value| {
        value
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .expect("a glTF index")
    };
    let clip = &source["animations"][0];
    let channel = clip["channels"]
        .as_array()
        .expect("channels")
        .iter()
        .find(|channel| channel["target"]["path"] == "weights")
        .expect("a weight channel");
    let sampler = index(&channel["sampler"]);
    (sampler, index(&clip["samplers"][sampler]["output"]))
}

#[test]
fn a_head_cooks_to_its_joints_weights_correctives_and_channels() {
    let mut kitchen = Kitchen::new();
    let report = kitchen.cook("head.face.gltf", &source());
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.cooked, 3);
    assert_eq!(kitchen.names(), PRODUCTS);
    assert_eq!(report.animations.len(), 1);
    assert_eq!(report.animations[0].asset, "head");
    assert_eq!(report.animations[0].dropped_skin_influences, 0);

    let (skeleton, skin, face) = kitchen.open();
    face.bind(&skeleton, &skin).expect("cooked together");
    assert_eq!(
        face.joints().collect::<Vec<_>>(),
        ["head", "jaw", "eyeLeft", "eyeRight"]
    );
    let parents: Vec<_> = skeleton.joints().iter().map(|joint| joint.parent).collect();
    assert_eq!(parents, [ROOT_PARENT, 0, 0, 0]);

    let shapes: Vec<_> = face.shapes().collect();
    let names: Vec<_> = shapes.iter().map(|shape| shape.name).collect();
    assert_eq!(
        names,
        [
            "eyeBlinkLeft",
            "eyeBlinkRight",
            "smile",
            "jawOpen",
            "smileJawOpen"
        ]
    );
    let driven: Vec<_> = shapes
        .iter()
        .filter(|shape| !shape.drivers.is_empty())
        .map(|shape| {
            let drivers: Vec<_> = shape
                .drivers
                .iter()
                .map(|&driver| names[driver as usize])
                .collect();
            (shape.name, drivers)
        })
        .collect();
    assert_eq!(driven, [("smileJawOpen", vec!["smile", "jawOpen"])]);
    for shape in &shapes {
        assert!(!shape.offsets.is_empty(), "{} moves nothing", shape.name);
        assert!(shape.offsets.len() < skin.vertices().len() / 2);
    }

    let clips: Vec<FaceClip<'_>> = face.clips().collect();
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].name(), "turn");
    assert!((clips[0].duration() - 2.0).abs() < 1e-6);
    let channels: Vec<_> = clips[0]
        .channels()
        .map(|channel| (channel.target, channel.interpolation, channel.times.len()))
        .collect();
    assert_eq!(
        channels,
        [
            (ChannelTarget::Rotation(0), Interpolation::Linear, 4),
            (ChannelTarget::Translation(0), Interpolation::Linear, 3),
            (ChannelTarget::Rotation(1), Interpolation::Linear, 3),
            (ChannelTarget::Rotation(2), Interpolation::Step, 3),
            (ChannelTarget::Rotation(3), Interpolation::Step, 3),
            (ChannelTarget::Weights, Interpolation::Linear, 5),
        ]
    );
    let weights = clips[0].channels().last().expect("the weight channel");
    assert_eq!(weights.values.len(), 5 * names.len());

    let again = kitchen.cook("head.face.gltf", &source());
    assert_eq!((again.cooked, again.reused), (0, 3));
}

#[test]
fn the_same_file_without_the_face_name_is_a_model_with_a_clip() {
    let mut kitchen = Kitchen::new();
    let report = kitchen.cook("head.gltf", &source());
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(
        kitchen.names(),
        ["head", "head#clip.turn", "head#skeleton", "head#skin"]
    );
}

#[test]
fn a_refused_head_keeps_its_last_good_products() {
    let mut kitchen = Kitchen::new();
    kitchen.cook("head.face.gltf", &source());
    let mut bad = source();
    bad["meshes"][0]["extras"]["targetNames"][2] = json!("");
    let report = kitchen.cook("head.face.gltf", &bad);
    assert_eq!(report.failed.len(), 3, "{:?}", report.failed);
    assert_eq!(kitchen.names(), PRODUCTS);
    let (.., face) = kitchen.open();
    assert_eq!(face.shape("smile"), Some(2));
}

#[track_caller]
fn assert_refused(edit: impl FnOnce(&mut Value), expected: &str) {
    let mut bad = source();
    edit(&mut bad);
    let reason = refusal(&bad);
    assert!(
        reason.contains(expected),
        "expected `{expected}` in `{reason}`"
    );
}

#[test]
fn primitives_that_disagree_about_their_targets_are_refused() {
    assert_refused(
        |g| {
            let targets = &mut g["meshes"][0]["primitives"][1]["targets"];
            targets.as_array_mut().expect("targets").pop();
        },
        "the primitives of mesh 'face' disagree about their targets: primitive 1 has 4",
    );
    assert_refused(
        |g| {
            g["meshes"][0]["primitives"][1]["extras"] = json!({"targetNames": ["eyeBlinkRight", "eyeBlinkLeft", "smile", "jawOpen", "smileJawOpen"]});
        },
        "disagree about their targets: primitive 1 names them differently",
    );
}

#[test]
fn a_target_with_no_name_is_refused() {
    assert_refused(
        |g| {
            let names = &mut g["meshes"][0]["extras"]["targetNames"];
            names.as_array_mut().expect("names").pop();
        },
        "target 4 of mesh 'face' has no name",
    );
    assert_refused(
        |g| g["meshes"][0]["extras"]["targetNames"][1] = Value::Null,
        "target 1 of mesh 'face' has no name",
    );
    assert_refused(
        |g| g["meshes"][0]["extras"]["targetNames"][1] = json!("smile"),
        "two targets of mesh 'face' are called 'smile'",
    );
}

#[test]
fn a_weight_channel_of_another_width_is_refused() {
    assert_refused(
        |g| {
            let (_, output) = weight_channel(g);
            set_floats(g, output, &[0.0; 5 * 4]);
        },
        "clip 'turn': weights of 'face': the key width is not the target count: 20 values over 5 \
         keys, with 5 targets",
    );
}

#[test]
fn an_unsupported_interpolation_is_refused() {
    assert_refused(
        |g| {
            let (sampler, output) = weight_channel(g);
            g["animations"][0]["samplers"][sampler]["interpolation"] = json!("CUBICSPLINE");
            set_floats(g, output, &[0.0; 5 * 5 * 3]);
        },
        "clip 'turn': weights of 'face': CUBICSPLINE interpolation is not supported",
    );
    assert_refused(
        |g| g["animations"][0]["samplers"][0]["interpolation"] = json!("CUBICSPLINE"),
        "clip 'turn': rotation of 'head': CUBICSPLINE interpolation is not supported",
    );
}

#[test]
fn a_weight_that_is_not_finite_is_refused() {
    for value in [f32::NAN, f32::INFINITY] {
        assert_refused(
            |g| {
                let mut values = [0.0; 5 * 5];
                values[2 * 5 + 3] = value;
                let (_, output) = weight_channel(g);
                set_floats(g, output, &values);
            },
            "clip 'turn': weights of 'face': the weight of 'jawOpen' at key 2 is not finite",
        );
    }
    // JSON has no infinity, but a number may be too large for a 32-bit weight.
    assert_refused(
        |g| g["meshes"][0]["weights"][2] = json!(1e39),
        "the rest weight of 'smile' is not finite",
    );
}

#[test]
fn a_corrective_that_names_an_unknown_weight_is_refused() {
    let correctives =
        |list: Value| move |g: &mut Value| g["meshes"][0]["extras"]["correctives"] = list;
    assert_refused(
        correctives(json!([{"shape": "smileJawOpen", "drivers": ["smile", "jawWide"]}])),
        "corrective 'smileJawOpen' names an unknown weight 'jawWide'",
    );
    assert_refused(
        correctives(json!([{"shape": "frown", "drivers": ["smile"]}])),
        "corrective 'frown' names an unknown weight 'frown'",
    );
    assert_refused(
        correctives(json!([{"shape": "smileJawOpen", "drivers": []}])),
        "corrective 'smileJawOpen' has no weight to drive it",
    );
    assert_refused(
        correctives(json!([{"shape": "smileJawOpen", "drivers": ["smile", "smileJawOpen"]}])),
        "corrective 'smileJawOpen' is driven by the corrective 'smileJawOpen'",
    );
}

#[test]
fn a_rig_the_engine_cannot_pose_is_refused() {
    assert_refused(
        |g| g["nodes"][2]["translation"] = json!([0, -3, 1]),
        "joint 'jaw' does not rest where the skin binds it",
    );
    assert_refused(
        |g| g["nodes"][0]["scale"] = json!([0.01, 0.02, 0.01]),
        "node 'rig' scales the joints under it unevenly",
    );
    assert_refused(
        |g| g["animations"][0]["channels"][0]["target"]["node"] = json!(0),
        "clip 'turn': rotation of 'rig': neither a joint nor the head's weights",
    );
}

type Break = fn(&mut FaceParts);

#[test]
fn a_face_rig_product_that_does_not_hold_together_does_not_open() {
    let good = || FaceParts {
        binding: ContentHash::of(b"skeleton"),
        vertex_count: 4,
        joints: vec!["head".into()],
        shapes: ["smile", "jawOpen", "both"]
            .map(|name| ShapeParts {
                name: name.into(),
                offsets: vec![ShapeOffset {
                    vertex: 3,
                    position: [0.1; 3],
                    normal: [0.0; 3],
                }],
                drivers: if name == "both" { vec![0, 1] } else { vec![] },
                ..ShapeParts::default()
            })
            .into(),
        clips: vec![ClipParts {
            name: "act".into(),
            channels: vec![ChannelParts {
                target: ChannelTarget::Weights,
                interpolation: Interpolation::Linear,
                times: vec![0.0, 1.0],
                values: vec![0.0; 6],
            }],
        }],
    };
    let open = |parts: &FaceParts| {
        FaceRig::open(ProductBytes::copy_from(&FaceRig::encode(parts))).map(|_| ())
    };
    open(&good()).expect("the unbroken rig");
    let breaks: [(&str, Break); 9] = [
        ("vertex out of range", |p| {
            p.shapes[0].offsets[0].vertex = 4;
        }),
        ("offset not finite", |p| {
            p.shapes[0].offsets[0].position[1] = f32::NAN;
        }),
        ("repeated name", |p| p.shapes[1].name = "smile".into()),
        ("driver out of range", |p| p.shapes[2].drivers[1] = 3),
        ("driven by itself", |p| p.shapes[2].drivers[1] = 2),
        ("short key", |p| {
            p.clips[0].channels[0].values.pop();
        }),
        ("key times out of order", |p| {
            p.clips[0].channels[0].times = vec![1.0, 0.0];
        }),
        ("unknown joint", |p| {
            p.clips[0].channels[0].target = ChannelTarget::Translation(1);
        }),
        ("no keys", |p| {
            p.clips[0].channels[0].times.clear();
            p.clips[0].channels[0].values.clear();
        }),
    ];
    for (name, edit) in breaks {
        let mut parts = good();
        edit(&mut parts);
        assert!(open(&parts).is_err(), "{name} opened");
    }
}
