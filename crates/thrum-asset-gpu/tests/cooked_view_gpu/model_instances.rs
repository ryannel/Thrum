//! A list of model copies replaced between pictures: each copy keeps its own place, look and
//! pose, and a thousand copies of one model take one draw for each of its materials in a pass.

use std::fs;

use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{
    CookedConfig, InstanceClip, InstanceClips, InstanceLook, InstancePose, InstancedModel,
    ModelInstance, ModelInstances,
};
use thrum_cook::demo::{Keys, ModelWriter, Node, Part};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_test_support::{Opened, Scratch};

use super::model_materials::{EXPOSURE, Models, Picture, SUN_LUX};

const OWN: InstanceLook = InstanceLook::Own([1.0; 3]);
/// Where the gate's red half is at rest, and one second into `Open`.
const SHUT: [f32; 3] = [1.0, 0.0, 0.0];
const OPEN: [f32; 3] = [1.0, 3.0, 0.0];

/// A green panel on the left and a red one on the right, which `Open` raises and `Away` lowers.
fn gate() -> ModelWriter {
    let mut model = ModelWriter::default();
    let mut paint = |colour: &str| {
        model
            .material(&format!(
                r#"{{"pbrMetallicRoughness":{{"baseColorFactor":[{colour},1],"metallicFactor":0}}}}"#
            ))
            .expect("material")
    };
    let (green, red) = (paint("0.05,0.6,0.05"), paint("0.8,0.03,0.03"));
    let panel = || Part::panel([0.0; 3], [0.9, 0.0, 0.0], [0.0, 0.9, 0.0]);
    model.node(Node::new("post", None, [-1.0, 0.0, 0.0]));
    model.part(panel(), Some(green));
    let door = model.node(Node::new("door", None, SHUT));
    model.part(panel(), Some(red));
    model.animate("Open", door, &[0.0, 1.0], Keys::Move(vec![SHUT, OPEN]));
    let below = [1.0, -3.0, 0.0];
    model.animate("Away", door, &[0.0, 1.0], Keys::Move(vec![below, below]));
    model
}

fn copy(at: [f32; 3], look: InstanceLook, pose: Option<InstancePose>) -> ModelInstance {
    ModelInstance {
        model: 0,
        key: 1,
        life: 1,
        transform: glam::Mat4::from_translation(at.into()).to_cols_array_2d(),
        look,
        pose,
        normals: None,
        casts_shadows: true,
    }
}

const fn at(clip: usize, seconds: f32) -> InstanceClip {
    InstanceClip {
        clip,
        seconds,
        looping: false,
    }
}

fn hue(picture: &Picture, point: [f32; 3]) -> &'static str {
    let [r, g, b] = picture.at(point);
    let clear = |a: f32, b: f32, c: f32| a > 50.0 && a > 1.5 * b.max(c);
    if clear(r, g, b) {
        "red"
    } else if clear(g, r, b) {
        "green"
    } else if clear(b, r, g) {
        "blue"
    } else {
        "none"
    }
}

#[test]
fn a_list_shows_each_copy_as_it_is_and_draws_a_thousand_at_once() {
    let Some(Opened {
        queue,
        capabilities,
        ..
    }) = thrum_test_support::open(
        "model instances",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let scratch = Scratch::new("model-instances");
    let source = scratch.join("source");
    fs::create_dir_all(&source).expect("source folder");
    gate().write_glb(&source.join("gate.glb")).expect("gate");
    let mut wall = ModelWriter::default();
    let blue =
        r#"{"pbrMetallicRoughness":{"baseColorFactor":[0.03,0.03,0.8,1],"metallicFactor":0}}"#;
    let blue = wall.material(blue).expect("material");
    wall.node(Node::new("wall", None, [0.0; 3]));
    wall.part(
        Part::panel([0.0; 3], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0]),
        Some(blue),
    );
    wall.write_glb(&source.join("wall.glb")).expect("wall");
    let store = AssetStore::new(scratch.join("store"));
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store.root().to_path_buf(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);

    let list = ModelInstances::new(vec![
        InstancedModel {
            name: "gate".into(),
            clips: vec!["Open".into(), "Away".into()],
            walks: false,
        },
        InstancedModel {
            name: "wall".into(),
            clips: Vec::new(),
            walks: false,
        },
    ]);
    list.keep([0]);
    let mut config = CookedConfig::new(store.root().to_path_buf(), Vec::new());
    config.instances = Some(list.clone());
    let mut models = Models::open(&queue, &capabilities, [EXPOSURE, SUN_LUX], config);
    let post = [-1.0, 0.0, 0.0];
    let mut seen = |copies: Vec<ModelInstance>| {
        list.show(copies);
        let picture = models.picture([0.0; 3], 14.0);
        [post, SHUT, OPEN].map(|point| hue(&picture, point))
    };
    assert_eq!(seen(Vec::new()), ["none"; 3], "an empty list shows nothing");
    let here = [0.0; 3];
    assert_eq!(
        seen(vec![copy(here, OWN, None)]),
        ["green", "red", "none"],
        "a copy wears the model's own materials"
    );
    let tint = InstanceLook::Own([1.0, 0.0, 1.0]);
    assert_eq!(
        seen(vec![copy(here, tint, None)]),
        ["none", "red", "none"],
        "a tint multiplies them"
    );
    let paint = InstanceLook::Painted {
        colour: [0.02, 0.02, 0.8],
        roughness: 0.8,
        metalness: 0.0,
        glow: [0.0; 3],
    };
    let open = InstanceClips {
        to: at(0, 1.0),
        from: None,
        blend: 1.0,
    };
    let pose = InstancePose::Clips(open);
    assert_eq!(
        seen(vec![copy(here, paint, Some(pose))]),
        ["blue", "none", "blue"],
        "paint covers a model that a clip moves"
    );
    // Half way from the door below to the door above, it is where it rests.
    let middle = InstanceClips {
        from: Some(at(1, 0.0)),
        blend: 0.5,
        ..open
    };
    assert_eq!(
        seen(vec![copy(here, OWN, Some(InstancePose::Clips(middle)))]),
        ["green", "red", "none"]
    );
    // The skeleton is the model's origin and the door, and the caller puts the door up.
    let joints = [here, OPEN].map(|place| glam::Mat4::from_translation(place.into()));
    let joints = joints.map(|joint| joint.to_cols_array_2d()).to_vec();
    let posed = copy(here, OWN, Some(InstancePose::Joints(0)));
    list.show_posed(vec![posed], joints.clone());
    let picture = models.picture(here, 14.0);
    assert_eq!(
        [post, SHUT, OPEN].map(|point| hue(&picture, point)),
        ["green", "none", "red"]
    );
    // Without all its joints a copy is drawn at rest.
    list.show_posed(vec![posed], joints[..1].to_vec());
    let picture = models.picture(here, 14.0);
    assert_eq!(hue(&picture, SHUT), "red");

    // Squeezed flat towards the camera, a copy is lit as the basis it is given says: as before with
    // its own, and otherwise with one that turns its faces from the Sun.
    let mut lit = |normals: glam::Mat3| {
        let flat = glam::Mat4::from_scale(glam::Vec3::new(1.0, 1.0, 0.01));
        list.show(vec![ModelInstance {
            transform: flat.to_cols_array_2d(),
            normals: Some(normals.to_cols_array_2d()),
            ..copy(here, OWN, None)
        }]);
        models.picture([0.0; 3], 14.0).at(post)[1]
    };
    let own = lit(glam::Mat3::IDENTITY);
    let away = lit(glam::Mat3::from_rotation_x(1.2));
    assert!(own > 1.5 * away, "{own} and {away}");

    let crowd = (0..1000_u16).map(|index| ModelInstance {
        key: index.into(),
        pose: (index % 2 == 1).then_some(pose),
        ..copy(
            [
                f32::from(index % 40) * 0.3 - 6.0,
                f32::from(index / 40) * 0.3 - 4.0,
                0.0,
            ],
            if index % 3 == 0 { OWN } else { tint },
            None,
        )
    });
    list.show(crowd.collect());
    models.picture([0.0; 3], 30.0);
    let stats = list.stats();
    assert_eq!((stats.shown, stats.in_view), (1000, 1000), "{stats:?}");
    assert_eq!(stats.poses, 1, "copies in one pose share its sample");
    // Two materials, at rest and moving.
    assert_eq!(stats.main_draws, 4, "{stats:?}");
    assert!(
        stats.draws.is_multiple_of(4) && stats.draws >= 8,
        "each pass takes as many: {stats:?}"
    );

    // Only the gate has been loaded. The wall comes when it is asked for, beside the gate, and the
    // gate's memory is given back once it is not.
    let wall = ModelInstance {
        model: 1,
        key: 2,
        ..copy([0.0, 0.0, -0.5], OWN, None)
    };
    list.show(vec![copy(here, OWN, None), wall]);
    let kept = |models: &mut Models, wanted: &[usize]| {
        let started = std::time::Instant::now();
        while list.resident().as_deref() != Some(wanted) {
            assert!(started.elapsed().as_secs() < 30, "{:?}", list.resident());
            models.picture(here, 14.0);
        }
        let picture = models.picture(here, 14.0);
        let bytes = models.stats.lock().expect("stats").mesh_buffer_bytes;
        (hue(&picture, post), hue(&picture, [0.0, 2.0, 0.0]), bytes)
    };
    let (gate, none, one) = kept(&mut models, &[0]);
    assert_eq!((gate, none), ("green", "none"));
    list.keep([1, 0, 7]);
    let (_, wall, both) = kept(&mut models, &[0, 1]);
    assert_eq!(wall, "blue");
    list.keep([1]);
    let (gate, wall, other) = kept(&mut models, &[1]);
    assert_eq!((gate, wall), ("blue", "blue"));
    assert_eq!(one + other, both, "each gives back what it took");
}
