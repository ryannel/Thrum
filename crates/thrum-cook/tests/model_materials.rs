//! A glTF model keeps its own materials: every submesh's record, the maps published beside the
//! model, and a named note for whatever is left out.
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use thrum_asset::{
    AlphaMode, AssetStore, Ktx2, Ktx2Format, Manifest, MeshProduct, ModelMaterial, ModelMaterials,
    Profile, Sampling, Wrap, animation::Skin,
};
use thrum_cook::demo::{Keys, ModelWriter, Node, Part, normal_texel, write_material_samples};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

struct Kitchen {
    scratch: Scratch,
    cooker: Cooker,
}

impl Kitchen {
    fn new() -> Self {
        let scratch = Scratch::new("model-materials");
        fs::create_dir(scratch.join("src")).expect("source folder");
        let cooker = open(&scratch);
        Self { scratch, cooker }
    }

    /// Start over on the same folders, as another run of the cooker would.
    fn reopen(self) -> Self {
        let Self { scratch, cooker } = self;
        // The store has one owner at a time.
        drop(cooker);
        let cooker = open(&scratch);
        Self { scratch, cooker }
    }

    fn cook(&mut self) -> CookReport {
        let report = self.cooker.cook_all().expect("cook cycle");
        assert_eq!(report.failed, []);
        report
    }

    fn manifest(&self) -> (AssetStore, Manifest) {
        let store = AssetStore::new(self.scratch.join("store"));
        let head = store.read_head().expect("read").expect("a publication");
        let manifest = store.load_manifest(&head).expect("manifest");
        (store, manifest)
    }

    fn names(&self) -> Vec<String> {
        let (_, manifest) = self.manifest();
        let mut names: Vec<_> = manifest.entries().map(|e| e.name.to_owned()).collect();
        names.sort();
        names
    }

    fn product(&self, name: &str) -> MeshProduct {
        let (store, manifest) = self.manifest();
        let entry = manifest.resolve(name, &[Profile::Portable]).expect(name);
        MeshProduct::open(store.map(&entry.product).expect("map")).expect("mesh")
    }

    fn mesh(&self, name: &str) -> (usize, ModelMaterials) {
        let mesh = self.product(name);
        (mesh.submeshes().len(), mesh.materials().expect("materials"))
    }

    fn skin(&self, name: &str) -> Skin {
        let (store, manifest) = self.manifest();
        let entry = manifest.resolve(name, &[Profile::Portable]).expect(name);
        Skin::open(store.map(&entry.product).expect("map")).expect("skin")
    }

    fn source(&self, file: &str) -> PathBuf {
        self.scratch.join("src").join(file)
    }

    fn map(&self, name: &str) -> Ktx2 {
        let (store, manifest) = self.manifest();
        let entry = manifest.resolve(name, &[Profile::Portable]).expect(name);
        Ktx2::open(store.map(&entry.product).expect("map")).expect("texture")
    }
}

fn open(scratch: &Scratch) -> Cooker {
    Cooker::open(CookConfig {
        source: scratch.join("src"),
        store: scratch.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker")
}

#[test]
fn every_submesh_keeps_the_material_its_author_gave_it() {
    let mut kitchen = Kitchen::new();
    write_material_samples(&kitchen.scratch.join("src/samples.glb")).expect("model");
    let report = kitchen.cook();
    assert_eq!(report.notes, []);

    let (submeshes, table) = kitchen.mesh("samples");
    assert_eq!(submeshes, 6);
    let worn: Vec<_> = (0..submeshes)
        .map(|index| table.of_submesh(index).expect("a material").clone())
        .collect();
    let map = |name: &str| Some(name.to_owned());
    let plain = ModelMaterial::default();
    let expected = [
        plain.clone(),
        ModelMaterial {
            name: "boards".into(),
            metalness: 0.0,
            roughness: 0.8,
            colour_map: map("#0.colour"),
            ..plain.clone()
        },
        ModelMaterial {
            name: "domes".into(),
            base_colour: [0.55, 0.52, 0.48, 1.0],
            metalness: 0.0,
            roughness: 0.6,
            occlusion_strength: 0.8,
            normal_map: map("#1.normal"),
            surface_map: map("#1.surface"),
            ..plain.clone()
        },
        ModelMaterial {
            name: "gold".into(),
            base_colour: [1.0, 0.77, 0.34, 1.0],
            surface_map: map("#2.surface"),
            ..plain.clone()
        },
        ModelMaterial {
            name: "sign".into(),
            base_colour: [0.02, 0.02, 0.03, 1.0],
            metalness: 0.0,
            roughness: 0.4,
            emissive: [1.0; 3],
            emissive_map: map("#3.emissive"),
            ..plain.clone()
        },
        ModelMaterial {
            name: "leaf".into(),
            metalness: 0.0,
            roughness: 0.7,
            alpha: AlphaMode::Mask { cutoff: 0.5 },
            double_sided: true,
            colour_map: map("#4.colour"),
            ..plain
        },
    ];
    assert_eq!(worn, expected);

    // Colour is sRGB and everything else linear, each with its whole mip chain.
    for (name, format, levels) in [
        ("samples#0.colour", Ktx2Format::Rgba8Srgb, 7),
        ("samples#1.normal", Ktx2Format::Rgba8Unorm, 8),
        ("samples#1.surface", Ktx2Format::Rgba8Unorm, 8),
        ("samples#2.surface", Ktx2Format::Rgba8Unorm, 7),
        ("samples#3.emissive", Ktx2Format::Rgba8Srgb, 7),
        ("samples#4.colour", Ktx2Format::Rgba8Srgb, 8),
    ] {
        let texture = kitchen.map(name);
        assert_eq!(
            (texture.format(), texture.levels().len()),
            (format, levels),
            "{name}"
        );
    }
    // Occlusion at strength 0.8 lifts black to 0.2 and leaves roughness and metalness to factors.
    let surface = kitchen.map("samples#1.surface");
    let texels = surface.level_data(&surface.levels()[0]);
    let darkest = texels.as_chunks::<4>().0.iter().map(|texel| texel[0]).min();
    assert_eq!(darkest, Some(123), "0.35 occlusion at strength 0.8 is 0.48");
    assert!(
        texels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|texel| texel[1..] == [255; 3])
    );
}

/// Two materials that share one normal map and one whose images are files of their own.
fn tile(relief: f32) -> ModelWriter {
    let mut model = ModelWriter::default();
    let colour = model
        .texture(8, 8, |x, _| [200, if x < 4 { 20 } else { 140 }, 0, 255])
        .expect("colour");
    let normal = model
        .texture(8, 8, |_, _| normal_texel(0.5, 0.0))
        .expect("normal");
    for name in ["left", "right"] {
        let material = model
            .material(&format!(
                r#"{{"name":"{name}","pbrMetallicRoughness":{{"baseColorTexture":{{"index":{colour}}}}},"normalTexture":{{"index":{normal},"scale":0.5}}}}"#
            ))
            .expect("material");
        let part = Part::panel([0.0, 0.0, relief], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        model.part(part, Some(material));
    }
    model
}

#[test]
fn a_missing_image_is_named_and_left_out_until_it_appears() {
    let mut kitchen = Kitchen::new();
    let source = kitchen.scratch.join("src");
    tile(0.0).write_gltf(&source, "tile").expect("model");
    let image = source.join("tile 1.png");
    let bytes = fs::read(&image).expect("the normal image");
    fs::remove_file(&image).expect("lose it");
    let report = kitchen.cook();
    assert_eq!(
        report.notes,
        [(
            "tile".to_owned(),
            "map #0.normal is left out: its image tile 1.png is missing".to_owned()
        )]
    );
    let (_, table) = kitchen.mesh("tile");
    assert!(
        table
            .materials()
            .iter()
            .all(|material| material.normal_map.is_none())
    );

    fs::write(&image, bytes).expect("restore it");
    let report = kitchen.cook();
    assert_eq!(report.notes, []);
    let (_, table) = kitchen.mesh("tile");
    // One image worn alike by two materials is one map.
    assert_eq!(
        table
            .materials()
            .iter()
            .map(|m| m.normal_map.as_deref())
            .collect::<Vec<_>>(),
        [Some("#0.normal"); 2]
    );
    let maps: Vec<_> = kitchen
        .names()
        .into_iter()
        .filter(|name| name.contains('#'))
        .collect();
    assert_eq!(maps, ["tile#0.colour", "tile#0.normal"]);

    // A broken save keeps the whole model published, and moving geometry encodes no texture.
    fs::write(source.join("tile.gltf"), "{").expect("interrupted save");
    let broken = kitchen.cooker.cook_all().expect("cycle");
    assert_eq!(broken.failed.len(), 1);
    assert!(broken.published.is_none());
    tile(0.25)
        .write_glb(&source.join("tile.glb"))
        .expect("embedded");
    fs::remove_file(source.join("tile.gltf")).expect("replace the text file");
    let embedded = kitchen.cook();
    assert_eq!(
        (embedded.cooked, embedded.reused),
        (1, 4),
        "the images are known, and still textures of their own"
    );
    tile(0.5)
        .write_glb(&source.join("tile.glb"))
        .expect("moved");
    let report = kitchen.cook();
    assert_eq!((report.cooked, report.texture_preparations), (1, 0));
}

#[test]
fn what_thrum_does_not_draw_is_reported_by_name() {
    let mut kitchen = Kitchen::new();
    let mut model = ModelWriter::default();
    let image = model.texture(4, 4, |_, _| [255; 4]).expect("image");
    model.extension("KHR_materials_clearcoat");
    model.extension("KHR_texture_transform");
    model.extension("KHR_node_visibility");
    model.extension("ACME_glitter");
    let material = model
        .material(&format!(
            r#"{{"name":"glass","alphaMode":"BLEND","emissiveFactor":[1,0.5,0],
                "extensions":{{"KHR_materials_emissive_strength":{{"emissiveStrength":4}}}},
                "pbrMetallicRoughness":{{"baseColorFactor":[1,1,1,0.3],"baseColorTexture":{{"index":{image},"extensions":{{"KHR_texture_transform":{{"scale":[2,2]}}}}}}}},
                "occlusionTexture":{{"index":{image},"texCoord":1}}}}"#
        ))
        .expect("material");
    model.part(
        Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        Some(material),
    );
    let star = model
        .material(
            r#"{"name":"star","emissiveFactor":[1,0,1e-9],
                "extensions":{"KHR_materials_emissive_strength":{"emissiveStrength":1e39}}}"#,
        )
        .expect("material");
    model.part(
        Part::panel([2.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        Some(star),
    );
    model
        .write_glb(&kitchen.scratch.join("src/window.glb"))
        .expect("model");
    let report = kitchen.cook();
    let notes: Vec<_> = report.notes.iter().map(|(_, note)| note.as_str()).collect();
    assert_eq!(
        notes,
        [
            "ACME_glitter is ignored, so what it adds is not there; if you miss it, build it into \
             the meshes, textures or clips",
            "KHR_materials_clearcoat is ignored; the surface keeps its colour, roughness, metalness \
             and normals",
            "KHR_node_visibility is ignored, so its hidden nodes show; delete them, or export them \
             on their own",
            "material 'glass' blends, which Thrum does not draw; it is cut out at half alpha \
             instead, and all of it is fainter than that, so it does not show",
            "material 'glass': the base colour map ignores KHR_texture_transform; it is drawn \
             untransformed",
            "material 'glass': the occlusion map is left out: it uses texture coordinates 1 where \
             the material's other maps use 0",
        ]
    );
    let (_, table) = kitchen.mesh("window");
    let glass = table.of_submesh(0).expect("a material");
    assert_eq!(glass.alpha, AlphaMode::Blend);
    assert_eq!(glass.emissive, [4.0, 2.0, 0.0]);
    assert_eq!(glass.maps(), [Some("#0.colour"), None, None, None]);
    // A strength beyond every number the engine holds still shines, as bright as it can.
    let star = table.of_submesh(1).expect("a material");
    assert_eq!(star.emissive[..2], [65_504.0, 0.0]);
}

#[test]
fn a_model_with_clips_publishes_whole_and_owns_the_image_of_its_name() {
    let mut kitchen = Kitchen::new();
    let source = kitchen.scratch.join("src");
    let gate = |clips: &[&str]| {
        let mut gate = ModelWriter::default();
        let bar = gate.node(Node::new("bar", None, [0.0; 3]));
        gate.part(Part::cuboid([0.0; 3], [1.0, 0.1, 0.1]), None);
        for clip in clips {
            let rise = Keys::Move(vec![[0.0; 3], [0.0, 1.0, 0.0]]);
            gate.animate(clip, bar, &[0.0, 1.0], rise);
        }
        gate.write_glb(&source.join("gate.glb")).expect("model");
    };
    gate(&["Open", "Close"]);
    // An exporter's preview of the model, with the model's own name.
    image::RgbaImage::new(4, 4)
        .save(source.join("gate.png"))
        .expect("image");
    kitchen.cook();
    let whole = [
        "gate",
        "gate#clip.Close",
        "gate#clip.Open",
        "gate#skeleton",
        "gate#skin",
    ];
    assert_eq!(kitchen.names(), whole);
    let (submeshes, _) = kitchen.mesh("gate");
    assert_eq!(submeshes, 1);

    fs::write(source.join("gate.glb"), "glTF").expect("interrupted save");
    assert_eq!(kitchen.cooker.cook_all().expect("cycle").failed.len(), 1);
    assert_eq!(
        kitchen.names(),
        whole,
        "a broken save keeps the whole model"
    );
    gate(&["Open"]);
    kitchen.cook();
    assert_eq!(
        kitchen.names(),
        ["gate", "gate#clip.Open", "gate#skeleton", "gate#skin"]
    );
}

/// Write the bar that `Open` moves as `gate.gltf`, with `edit` made to its document.
fn write_gate(kitchen: &Kitchen, edit: impl FnOnce(&mut Value)) {
    let mut gate = ModelWriter::default();
    let bar = gate.node(Node::new("bar", None, [0.0; 3]));
    gate.part(Part::cuboid([0.0; 3], [1.0, 0.1, 0.1]), None);
    let rise = Keys::Move(vec![[0.0; 3], [0.0, 1.0, 0.0]]);
    gate.animate("Open", bar, &[0.0, 1.0], rise);
    let source = kitchen.scratch.join("src");
    gate.write_gltf(&source, "gate").expect("model");
    let path = source.join("gate.gltf");
    let mut document = serde_json::from_slice(&fs::read(&path).expect("read")).expect("JSON");
    edit(&mut document);
    fs::write(&path, document.to_string()).expect("write");
}

/// Two channels beside the one that `write_gate` makes: one as `KHR_animation_pointer` writes it,
/// which names no node, and one with a node and a path nobody knows.
fn add_unknown_channels(document: &mut Value) {
    let channels = document["animations"][0]["channels"].as_array_mut();
    let extension = json!({"KHR_animation_pointer": {"pointer": "/materials/0/emissiveFactor"}});
    channels.expect("channels").extend([
        json!({"sampler": 0, "target": {"path": "pointer", "extensions": extension}}),
        json!({"sampler": 0, "target": {"node": 0, "path": "pointer"}}),
    ]);
    document["extensionsUsed"] = json!(["KHR_animation_pointer"]);
}

#[test]
fn a_channel_of_a_kind_thrum_does_not_know_is_left_out_and_named_once() {
    let mut kitchen = Kitchen::new();
    write_gate(&kitchen, add_unknown_channels);
    assert_eq!(
        kitchen.cook().notes,
        [(
            "gate".to_owned(),
            "Thrum plays only what moves, turns or scales a node, so what else clip 'Open' changes \
             is left out; animate a node instead"
                .to_owned()
        )]
    );
    let clip = "gate#clip.Open".to_owned();
    assert!(kitchen.names().contains(&clip), "what moves its node plays");
}

/// Hang what `write_gate` makes below a chain of this many nodes.
fn hang_below(file: &mut Value, links: usize) {
    let link = |node| json!({"children": [node + 1]});
    let mut chain: Vec<_> = (0..links).map(link).collect();
    chain.push(file["nodes"][0].take());
    file["animations"][0]["channels"][0]["target"]["node"] = json!(links);
    file["nodes"] = json!(chain);
}

type Edit = fn(&mut Value);

#[test]
fn a_file_that_breaks_its_format_is_refused_and_the_last_good_model_stays() {
    let mut kitchen = Kitchen::new();
    // A chain this long still draws, though it has too many joints for its clip.
    write_gate(&kitchen, |file| hang_below(file, 500));
    kitchen.cook();
    assert_eq!(kitchen.names(), ["gate"]);
    write_gate(&kitchen, |_| {});
    kitchen.cook();
    let whole = kitchen.names();
    let broken: [(Edit, &str); 6] = [
        (
            |file| file["animations"][0]["channels"][0]["target"]["node"] = json!(99),
            "clip 'Open' moves node 99, and the file has 1 nodes",
        ),
        (
            |file| file["nodes"][0]["children"] = json!([0]),
            "the node 'bar' hangs below itself",
        ),
        (|file| hang_below(file, 512), "too deep below others"),
        (
            |file| file["accessors"][0]["count"] = json!(0),
            "its importer stopped",
        ),
        (
            |file| {
                file["images"] = json!([{"uri": "bar.webp"}]);
                file["textures"] = json!([{"extensions": {"EXT_texture_webp": {"source": 0}}}]);
                file["extensionsUsed"] = json!(["EXT_texture_webp"]);
            },
            "WebP images, which Thrum does not read. Export it again with its images as PNG or JPEG",
        ),
        (
            |file| file["extensionsRequired"] = json!(["EXT_texture_webp"]),
            "its textures are WebP images",
        ),
    ];
    for (edit, reason) in broken {
        write_gate(&kitchen, edit);
        let report = kitchen.cooker.cook_all().expect("the cooker goes on");
        assert!(
            report.failed.iter().any(|(_, why)| why.contains(reason)),
            "{reason}: {:?}",
            report.failed
        );
        assert_eq!(kitchen.names(), whole, "{reason}");
    }
}

#[test]
fn a_model_keeps_a_name_that_ends_in_linear() {
    let mut kitchen = Kitchen::new();
    tile(0.0)
        .write_glb(&kitchen.source("rock.linear.glb"))
        .expect("model");
    kitchen.cook();
    assert_eq!(
        kitchen.names(),
        [
            "rock.linear",
            "rock.linear#0.colour",
            "rock.linear#0.normal"
        ]
    );
}

#[test]
fn a_head_carries_its_materials_in_its_skin() {
    let mut kitchen = Kitchen::new();
    tile(0.0)
        .write_skinned(&kitchen.scratch.join("src"), "head")
        .expect("model");
    kitchen.cook();
    let skin = kitchen.skin("head/skin");
    let ranges: Vec<_> = skin
        .submeshes()
        .iter()
        .map(|part| (part.index_offset, part.index_count))
        .collect();
    assert_eq!(ranges, [(0, 6), (6, 6)]);
    let table = skin.materials().expect("materials");
    assert_eq!(table.submeshes(), [0, 1]);
    assert_eq!(table.materials()[1].name, "right");
    assert_eq!(table.materials()[1].normal_scale, 0.5);
    assert!(kitchen.names().contains(&"head/skin#0.normal".to_owned()));
}

/// Two panels: one whose only map reads `TEXCOORD_1`, and one that wears no material.
#[test]
fn a_second_texture_set_leaves_the_first_to_named_textures() {
    let mut kitchen = Kitchen::new();
    let panel = || {
        Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
            .second_texture(|[u, v]| [u + 5.0, 2.0 * v])
    };
    let mut model = ModelWriter::default();
    model.part(panel(), None);
    model
        .write_glb(&kitchen.source("bare.glb"))
        .expect("without a material");
    let mut model = ModelWriter::default();
    let shade = model.texture(4, 4, |_, _| [90; 4]).expect("image");
    let shaded = model
        .material(&format!(
            r#"{{"occlusionTexture":{{"index":{shade},"texCoord":1}}}}"#
        ))
        .expect("material");
    model.part(panel(), Some(shaded));
    model
        .write_glb(&kitchen.source("shaded.glb"))
        .expect("rigid");
    model
        .write_skinned(&kitchen.scratch.join("src"), "head")
        .expect("skin");
    let report = kitchen.cook();
    assert_eq!(report.notes, []);

    let first = |mesh: &MeshProduct| mesh.attributes().iter().map(|a| a.uv).collect::<Vec<_>>();
    let (bare, shaded) = (kitchen.product("bare"), kitchen.product("shaded"));
    assert_eq!(first(&shaded), first(&bare));
    assert_eq!(bare.material_uvs(), None);
    let moved = |uvs: Vec<[f32; 2]>| uvs.iter().map(|[u, v]| [u + 5.0, 2.0 * v]).collect();
    let expected: Vec<_> = moved(first(&bare));
    assert_eq!(shaded.material_uvs(), Some(&expected[..]));

    let head = kitchen.skin("head/skin");
    let own: Vec<_> = head.vertices().iter().map(|vertex| vertex.uv).collect();
    assert_eq!(own, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
    let expected: Vec<_> = moved(own);
    assert_eq!(head.material_uvs(), Some(&expected[..]));
}

#[test]
fn an_unreadable_image_costs_only_its_own_map() {
    let mut kitchen = Kitchen::new();
    let source = kitchen.scratch.join("src");
    let whole = tile(0.0);
    whole.write_gltf(&source, "tile").expect("model");
    whole.write_skinned(&source, "head").expect("head");
    let image = source.join("tile 0.png");
    let good = fs::read(&image).expect("the colour image");
    let cut = &good[..good.len() / 2];
    // A type the cooker does not read, beside the model and named by it.
    let gltf = fs::read_to_string(source.join("tile.gltf")).expect("glTF");
    fs::write(
        source.join("tile.gltf"),
        gltf.replace("tile%200.png", "tile.webp"),
    )
    .expect("another image");
    fs::write(source.join("tile.webp"), b"RIFF\x10\0\0\0WEBPVP8 ").expect("WebP");
    // An image cut short inside a model of its own.
    let mut torn = ModelWriter::default();
    let texture = torn.encoded_texture(cut.to_vec());
    let material = torn
        .material(&format!(
            r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{texture}}}}}}}"#
        ))
        .expect("material");
    torn.part(
        Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        Some(material),
    );
    torn.write_glb(&source.join("torn.glb")).expect("torn");

    let report = kitchen.cook();
    let notes: Vec<_> = report
        .notes
        .iter()
        .map(|(asset, note)| format!("{asset}: {note}"))
        .collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes[0]
            .starts_with("tile: map #0.colour is left out: its image tile.webp cannot be used: ")
            && notes[1].starts_with("torn: map #0.colour is left out: its image cannot be used: "),
        "{notes:?}"
    );
    let named = |kitchen: &Kitchen, name: &str| {
        let (_, table) = kitchen.mesh(name);
        table.materials()[0]
            .maps()
            .map(|map| map.map(str::to_owned))
    };
    let relief = Some("#0.normal".to_owned());
    assert_eq!(named(&kitchen, "tile"), [None, relief.clone(), None, None]);
    assert_eq!(named(&kitchen, "torn"), [None, None, None, None]);
    assert!(!kitchen.names().contains(&"tile#0.colour".to_owned()));
    // Reopening the store settles on the same models without cooking their geometry again.
    let mut kitchen = kitchen.reopen();
    let again = kitchen.cook();
    assert_eq!((again.cooked, again.published), (0, None));

    // Once an image has drawn, a torn save of it keeps the last good one, as any texture does.
    fs::write(source.join("tile.webp"), &good).expect("a PNG under any name");
    kitchen.cook();
    let whole = [Some("#0.colour".to_owned()), relief, None, None];
    assert_eq!(named(&kitchen, "tile"), whole);
    let texels = |kitchen: &Kitchen| {
        let map = kitchen.map("tile#0.colour");
        map.level_data(&map.levels()[0]).to_vec()
    };
    let drawn = texels(&kitchen);
    fs::write(source.join("tile.webp"), cut).expect("torn save");
    fs::write(source.join("head 0.png"), cut).expect("torn save");
    let report = kitchen.cooker.cook_all().expect("cycle");
    let failed: Vec<_> = report
        .failed
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(failed, ["head 0", "head/skin#0.colour", "tile#0.colour"]);
    assert_eq!(named(&kitchen, "tile"), whole);
    assert_eq!(texels(&kitchen), drawn);
    let head = kitchen.skin("head/skin");
    assert_eq!(
        head.materials().expect("materials").materials()[0]
            .colour_map
            .as_deref(),
        Some("#0.colour")
    );
}

#[test]
fn a_material_keeps_how_its_maps_wrap_and_filter() {
    let mut kitchen = Kitchen::new();
    let mut model = ModelWriter::default();
    let mut texture = |sampler: Option<&str>| {
        let index = model.texture(4, 4, |_, _| [255; 4]).expect("image");
        if let Some(sampler) = sampler {
            model.sampler(index, sampler).expect("sampler");
        }
        index
    };
    let pixels = texture(Some(
        r#"{"wrapS":33071,"wrapT":33648,"magFilter":9728,"minFilter":9728}"#,
    ));
    let plain = texture(None);
    for (name, colour, glow) in [("sprite", pixels, pixels), ("mixed", plain, pixels)] {
        let material = model
            .material(&format!(
                r#"{{"name":"{name}","pbrMetallicRoughness":{{"baseColorTexture":{{"index":{colour}}}}},
                    "emissiveFactor":[1,1,1],"emissiveTexture":{{"index":{glow}}}}}"#
            ))
            .expect("material");
        let part = Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        model.part(part, Some(material));
    }
    model
        .write_glb(&kitchen.source("sprite.glb"))
        .expect("model");
    let report = kitchen.cook();
    let notes: Vec<_> = report.notes.iter().map(|(_, note)| note.as_str()).collect();
    assert_eq!(
        notes,
        [
            "material 'mixed': the emissive map wraps and filters as the material's other maps do, \
             not as its own sampler asks"
        ]
    );
    let (_, table) = kitchen.mesh("sprite");
    let sampling: Vec<_> = table.materials().iter().map(|m| m.sampling).collect();
    let sprite = Sampling {
        wrap: [Wrap::Clamp, Wrap::Mirror],
        hard_texels: true,
    };
    assert_eq!(sampling, [sprite, Sampling::default()]);
}
