use std::path::Path;

use serde_json::{Value as Json, json};
use thrum_scenery::{By, Kind, Level, Scenery, Value, Wish};

use thrum_test_support::Scratch;

use crate::demo::{Part, level_glb};

/// A box on the ground, and a gateway of two posts and a lintel.
fn meshes() -> Vec<(&'static str, Vec<Part>)> {
    vec![
        (
            "House",
            vec![Part::cuboid([0.0, 1.0, 0.0], [1.0, 1.0, 1.5])],
        ),
        (
            "Gate",
            vec![
                Part::cuboid([-1.5, 1.5, 0.0], [0.5, 1.5, 0.25]),
                Part::cuboid([1.5, 1.5, 0.0], [0.5, 1.5, 0.25]),
                Part::cuboid([0.0, 3.5, 0.0], [2.0, 0.5, 0.25]),
            ],
        ),
    ]
}

struct Folder(Scratch);

impl Folder {
    fn new(name: &str) -> Self {
        Self(Scratch::new(name))
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.0.as_ref().join(name)
    }

    fn save(&self, name: &str, nodes: &Json, rest: &Json) {
        let file = self.path(name);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        std::fs::write(file, level_glb(&meshes(), nodes, rest)).expect("a level");
    }

    fn read(&self, known: &[u8]) -> (Scenery, crate::SceneryFound) {
        let found = crate::sdk_scenery(self.0.as_ref(), known).expect("a readable folder");
        (Scenery::from_bytes(&found.bytes).expect("a file"), found)
    }
}

fn names(level: &Level) -> Vec<(&str, &Kind)> {
    let things = level.things.iter();
    things.map(|thing| (&*thing.name, &thing.kind)).collect()
}

#[test]
fn a_file_brings_its_houses_lamps_cameras_marks_and_what_its_maker_wrote_on_them() {
    let folder = Folder::new("level-whole");
    folder.save(
        "town/village.level.glb",
        &json!([
            {"name": "Street", "children": [1, 2], "translation": [10, 0, 0]},
            {"name": "House", "mesh": 0},
            {"name": "House.001", "mesh": 0, "translation": [5, 0, 0], "scale": [1, 2, 1],
             "rotation": [0, 0.707_106_77, 0, 0.707_106_77]},
            {"name": "House.002", "mesh": 0, "scale": [-1, 1, 1]},
            {"name": "Lantern", "translation": [0, 3, 0],
             "extensions": {"KHR_lights_punctual": {"light": 0}}},
            {"name": "Sun", "extensions": {"KHR_lights_punctual": {"light": 1}}},
            {"name": "Over the square", "camera": 0, "translation": [0, 20, 0]},
            {"name": "Guard", "translation": [1, 0, 2],
             "extras": {"prefab": "guard", "courage": 0.5, "_own": 1, "round": [1, 2]}},
            {"name": "Scale man-noimp", "mesh": 0},
        ]),
        &json!({
            "cameras": [{"type": "perspective", "perspective": {"yfov": 0.8, "znear": 0.1}}],
            "extensionsUsed": ["KHR_lights_punctual"],
            "extensions": {"KHR_lights_punctual": {"lights": [
                {"type": "point", "intensity": 64, "color": [1, 0.5, 0.25]},
                {"type": "directional", "intensity": 3},
            ]}},
        }),
    );
    let (scenery, found) = folder.read(&[]);
    let [level] = &scenery.levels[..] else {
        panic!("one level");
    };
    assert_eq!(level.name, "town/village");
    let model = |model| Kind::Model {
        model,
        solid: Wish::AsItLooks,
    };
    let kinds = names(level);
    assert_eq!(
        kinds.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        [
            "Street",
            "House",
            "House.001",
            "House.002",
            "Lantern",
            "Over the square",
            "Guard"
        ]
    );
    assert_eq!(*kinds[0].1, Kind::Mark);
    assert_eq!((kinds[1].1, kinds[2].1), (&model(0), &model(0)));
    // The mirrored one cannot be a copy.
    assert_eq!(kinds[3].1, &model(1));
    let models: Vec<_> = level.models.iter().map(|model| &*model.name).collect();
    assert_eq!(models, ["town/village#House", "town/village#House~2"]);
    let second = &level.things[2];
    assert_eq!(second.under, ["Street"]);
    assert_eq!(second.place.at, [15.0, 0.0, 0.0]);
    assert_eq!(second.place.size, [1.0, 2.0, 1.0]);
    assert!((second.place.turn[1] - 0.707_106_77).abs() < 1e-6);
    let Kind::Lamp(lamp) = kinds[4].1 else {
        panic!("a lamp");
    };
    assert_eq!((lamp.color, lamp.candela), ([1.0, 0.5, 0.25], 64.0));
    assert!(matches!(kinds[5].1, Kind::Camera { .. }));
    assert_eq!(
        level.things[6].values,
        [
            ("courage".to_owned(), Value::Number(0.5)),
            ("prefab".to_owned(), Value::Words("guard".to_owned())),
            (
                "round".to_owned(),
                Value::List(vec![Value::Whole(1), Value::Whole(2)])
            ),
        ]
    );
    assert_eq!(found.notes, Vec::new());
    let (records, whole) = crate::sdk_catalog(folder.0.as_ref()).expect("a catalog");
    assert!(whole, "{records}");
    let records: Vec<Json> = serde_json::from_str(&records).expect("records");
    let own = records
        .iter()
        .find(|record| record["level"] == "town/village" && record["marks"].is_array());
    let own = own.expect("the level's own");
    assert_eq!(own["marks"], json!(["Guard", "Street"]));
    assert_eq!(own["cameras"], json!(["Over the square"]));
    let drawn = records.iter().filter(|record| record["model"].is_string());
    assert_eq!(drawn.count(), 2);
}

#[test]
fn a_shape_that_names_an_object_is_that_objects_and_any_other_stands_by_itself() {
    let folder = Folder::new("level-shapes");
    folder.save(
        "yard.level.glb",
        &json!([
            {"name": "Barn", "mesh": 0, "translation": [4, 0, 0]},
            {"name": "Barn.001", "mesh": 0, "translation": [9, 0, 0]},
            {"name": "UCX_Barn_01", "mesh": 1, "translation": [4, 0, 0], "scale": [0.5, 0.5, 0.5]},
            {"name": "UCX_Barn_01.001", "mesh": 1, "translation": [9, 0, 0]},
            {"name": "Arch", "mesh": 1, "children": [5]},
            {"name": "Shape-colonly", "mesh": 0},
            {"name": "Edge-colonly", "mesh": 0, "translation": [0, 0, 30]},
            {"name": "Bush", "mesh": 0, "extras": {"solid": false}},
            {"name": "Crate", "mesh": 0, "extras": {"solid": "box"}},
            {"name": "Odd", "mesh": 0, "extras": {"solid": "maybe"}},
        ]),
        &json!({}),
    );
    let (scenery, _) = folder.read(&[]);
    let level = &scenery.levels[0];
    let wish = |name: &str| {
        let thing = level.things.iter().find(|thing| thing.name == name);
        match &thing.expect("a thing").kind {
            Kind::Model { solid, .. } => *solid,
            kind => panic!("{name} is {kind:?}"),
        }
    };
    assert_eq!(wish("Edge-colonly"), Wish::Unseen);
    assert_eq!(wish("Bush"), Wish::Nothing);
    assert_eq!(wish("Crate"), Wish::Box);
    assert!(
        level
            .things
            .iter()
            .all(|thing| thing.name != "Shape-colonly")
    );
    let solids = |name: &str| {
        let own = scenery.models.iter().find(|model| model.model == name);
        own.unwrap_or_else(|| panic!("{name} in {:?}", level.models))
    };
    // The hull of a gateway half as large, for both barns.
    let barn = solids("yard#House");
    assert_eq!((barn.by, barn.hulls.len()), (By::Maker, 1));
    let tall = barn.hulls[0].corners.iter().map(|corner| corner[1]);
    assert!((tall.fold(0.0, f32::max) - 2.0).abs() < 1e-5);
    // The arch is as solid as the box that hangs under it.
    let arch = solids("yard#Gate");
    assert_eq!(arch.by, By::Maker);
    assert_eq!(arch.surface.as_ref().expect("a box").triangles.len(), 12);
    let outline = crate::material::Model::read(
        folder.0.as_ref(),
        Path::new("yard.level.glb"),
        &std::fs::read(folder.path("yard.level.glb")).expect("the file"),
    );
    let notes = outline.expect("a level").notes;
    assert!(
        notes
            .iter()
            .any(|note| note.contains("'Odd' has solid = \"maybe\"")),
        "{notes:?}"
    );
}

#[test]
fn a_level_saved_with_a_house_moved_works_nothing_out_again() {
    let folder = Folder::new("level-again");
    let save = |at: i32| {
        folder.save(
            "yard.level.glb",
            &json!([
                {"name": "House", "mesh": 0, "translation": [at, 0, 0]},
                {"name": "Gate", "mesh": 1},
            ]),
            &json!({}),
        );
    };
    save(3);
    let (before, first) = folder.read(&[]);
    assert_eq!(first.made, [2, 0]);
    save(7);
    let (after, second) = folder.read(&first.bytes);
    assert_eq!(second.made, [0, 2]);
    assert_eq!(before.models, after.models);
    assert_eq!(after.levels[0].things[0].place.at, [7.0, 0.0, 0.0]);

    let store = folder.path("store");
    let assets = folder.0.as_ref();
    let mut cooker = crate::Cooker::open(crate::CookConfig {
        source: assets.to_owned(),
        store,
        profiles: vec![thrum_asset::Profile::Portable],
        quality: crate::Quality::Fast,
        durability: crate::Durability::Process,
    })
    .expect("a cooker");
    let report = cooker.cook_all().expect("a cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.cooked, 2);
    let head = report.published.expect("a cook");
    let manifest = cooker.store().load_manifest(&head).expect("a manifest");
    for name in ["yard#House", "yard#Gate"] {
        assert!(
            manifest.resolve(name, &thrum_asset::Profile::ALL).is_some(),
            "{name}"
        );
    }
    save(9);
    let report = cooker.cook_all().expect("a cook");
    assert_eq!((report.cooked, report.reused), (0, 2));
}

#[test]
fn copies_that_an_exporter_wrote_as_one_object_each_have_a_place() {
    let folder = Folder::new("level-copies");
    // The places are the corners of the first box: four vectors of three numbers.
    folder.save(
        "wood.level.glb",
        &json!([{"name": "Tree", "mesh": 0, "extensions": {"EXT_mesh_gpu_instancing":
            {"attributes": {"TRANSLATION": 0}}}}]),
        &json!({
            "extensionsUsed": ["EXT_mesh_gpu_instancing"],
            "extensionsRequired": ["EXT_mesh_gpu_instancing"],
        }),
    );
    let (scenery, _) = folder.read(&[]);
    let level = &scenery.levels[0];
    assert_eq!((level.models.len(), level.things.len()), (1, 24));
}

#[test]
fn what_a_maker_may_not_have_meant_is_told_by_name() {
    let folder = Folder::new("level-told");
    folder.save(
        "yard.level.glb",
        &json!([
            {"name": "Alone", "mesh": 0},
            {"name": "UCX_Alnoe", "mesh": 0},
            {"name": "Edge-colonly", "mesh": 0, "translation": [9, 0, 0]},
            {"name": "Wide", "extensions": {"KHR_lights_punctual": {"light": 0}}},
            {"name": "Star", "extensions": {"KHR_lights_punctual": {"light": 1}}},
        ]),
        &json!({
            "extensionsUsed": ["KHR_lights_punctual"],
            "extensions": {"KHR_lights_punctual": {"lights": [
                {"type": "spot", "intensity": 9, "spot": {"outerConeAngle": 9}},
                {"type": "point", "intensity": 1e30},
            ]}},
        }),
    );
    let bytes = std::fs::read(folder.path("yard.level.glb")).expect("the file");
    let model =
        crate::material::Model::read(folder.0.as_ref(), Path::new("yard.level.glb"), &bytes);
    let notes = model.expect("a level").notes;
    for start in [
        "'UCX_Alnoe' is the shape of 'Alnoe'",
        "'Wide' is a spot of 1031 degrees",
        "'Star' shines with",
    ] {
        let told = notes.iter().any(|note| note.starts_with(start));
        assert!(told, "{start} in {notes:?}");
    }
    assert_eq!(notes.len(), 3, "{notes:?}");
    let (scenery, _) = folder.read(&[]);
    let mut things = scenery.levels[0].things.iter();
    let wide = things.find(|thing| thing.name == "Wide").expect("a lamp");
    assert!(matches!(&wide.kind, Kind::Lamp(lamp) if lamp.cone.is_some_and(|[_, end]| end < 1.6)));
}

#[test]
fn a_file_that_cannot_be_read_names_the_object_as_its_maker_does() {
    let folder = Folder::new("level-wrong");
    folder.save(
        "yard.level.glb",
        &json!([
            {"name": "House", "mesh": 0},
            {"name": "Flat", "mesh": 0, "scale": [1, 0, 1]},
            {"name": "Eye", "camera": 0},
        ]),
        &json!({"cameras": [{"type": "orthographic", "orthographic":
            {"xmag": 1, "ymag": 1, "zfar": 10, "znear": 0.1}}]}),
    );
    let bytes = std::fs::read(folder.path("yard.level.glb")).expect("the file");
    let model =
        crate::material::Model::read(folder.0.as_ref(), Path::new("yard.level.glb"), &bytes);
    let notes = model.expect("a level").notes;
    assert!(
        notes
            .iter()
            .any(|note| note.starts_with("'Flat' has a scale of zero")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.starts_with("the camera 'Eye'")),
        "{notes:?}"
    );
}

/// The file is Blender's own, made by `yard.py` beside it, which exports as the SDK's chapter says.
#[test]
fn a_place_that_blender_exported_comes_in_whole() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/places");
    let bytes = std::fs::read(root.join("yard.level.glb")).expect("the file");
    let required = br#""extensionsRequired":["KHR_lights_punctual"]"#;
    assert!(bytes.windows(required.len()).any(|own| own == required));
    let found = crate::sdk_scenery(&root, &[]).expect("a readable folder");
    let scenery = Scenery::from_bytes(&found.bytes).expect("a file");
    let level = &scenery.levels[0];
    // Blender applied the modifiers of each barrel and each house, and wrote a mesh for each.
    let models: Vec<_> = level.models.iter().map(|model| &*model.name).collect();
    assert_eq!(
        models,
        [
            "yard#Barrel",
            "yard#Chest",
            "yard#Lid",
            "yard#Gate",
            "yard#Ground",
            "yard#Walls"
        ]
    );
    let copies = |model: u32| {
        let own = |kind: &&Kind| matches!(kind, Kind::Model { model: own, .. } if *own == model);
        level
            .things
            .iter()
            .map(|thing| &thing.kind)
            .filter(own)
            .count()
    };
    assert_eq!([0, 1, 2, 3, 4, 5].map(copies), [4, 1, 1, 1, 1, 2]);
    let thing = |name: &str| {
        let found = level.things.iter().find(|thing| thing.name == name);
        found.unwrap_or_else(|| panic!("{name} in {level:?}"))
    };
    let Kind::Lamp(lamp) = &thing("Lantern").kind else {
        panic!("a lamp");
    };
    // 7.3 watts of light are 5,000 lumens.
    assert!((lamp.candela * 4.0 * std::f32::consts::PI - 5_000.0).abs() < 20.0);
    assert!(matches!(&thing("Spot").kind, Kind::Lamp(spot) if spot.cone.is_some()));
    assert!(matches!(thing("Overview").kind, Kind::Camera { .. }));
    assert_eq!(thing("Start").place.at, [0.0, 0.0, -8.0]);
    assert_eq!(thing("Lid").under, ["Chest"]);
    assert_eq!(
        thing("Chest").values,
        [
            ("gold".to_owned(), Value::Whole(12)),
            ("locked".to_owned(), Value::Bool(true)),
        ]
    );
    // The box that only cuts the gateway is hidden, and the way is open.
    assert!(level.things.iter().all(|thing| thing.name != "Cutter"));
    let solids = |name: &str| {
        let mut models = scenery.models.iter();
        models.find(|model| model.model == name).expect("a model")
    };
    assert_eq!(solids("yard#Gate").by, By::Triangles);
    assert!(solids("yard#Gate").hulls.len() >= 3);
}

#[test]
fn objects_that_look_alike_and_are_solid_alike_are_copies_of_one_model() {
    let folder = Folder::new("level-alike");
    let house = |name| (name, vec![Part::cuboid([0.0, 1.0, 0.0], [1.0; 3])]);
    let shape = |name| (name, vec![Part::cuboid([0.0, 2.0, 0.0], [1.0, 2.0, 1.0])]);
    let meshes = [
        house("House"),
        house("House"),
        house("Shed"),
        shape("Shape"),
        shape("Shape"),
    ];
    let nodes = json!([
        {"name": "House", "mesh": 0},
        {"name": "House.001", "mesh": 1, "translation": [5, 0, 0]},
        {"name": "House.002", "mesh": 1, "translation": [10, 0, 0], "scale": [-1, 1, 1]},
        {"name": "Shed", "mesh": 2, "translation": [15, 0, 0]},
        {"name": "UCX_House", "mesh": 3},
        {"name": "UCX_House.001", "mesh": 4, "translation": [5, 0, 0]},
    ]);
    let file = folder.path("row.level.glb");
    std::fs::write(file, level_glb(&meshes, &nodes, &json!({}))).expect("a level");
    let (scenery, _) = folder.read(&[]);
    let level = &scenery.levels[0];
    let models: Vec<_> = level.models.iter().map(|model| &*model.name).collect();
    // The mirrored one is another shape, and the shed has none that its maker made for it.
    assert_eq!(models, ["row#House", "row#House~2", "row#Shed"]);
    let of = level.things.iter().map(|thing| match thing.kind {
        Kind::Model { model, .. } => model,
        _ => panic!("a model"),
    });
    assert_eq!(of.collect::<Vec<_>>(), [0, 0, 1, 2]);
    let by: Vec<_> = scenery.models.iter().map(|model| model.by).collect();
    assert_eq!(by, [By::Maker, By::Triangles, By::Triangles]);
}
