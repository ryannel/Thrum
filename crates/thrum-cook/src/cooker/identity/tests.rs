use std::{fs, path::Path};

use thrum_test_support::Scratch;

use super::*;
use crate::{CookConfig, Cooker, Durability, demo};

#[test]
fn cooker_identity_invalidates_exactly_the_affected_keys() {
    let source = [(PathBuf::from("fixture"), ContentHash::of(b"source bytes"))];
    let key = |kind, identity: &CookerIdentity<'_>| {
        identity.key(kind, Profile::Portable, Quality::Fast, false, &source)
    };
    let mesh = ProductKind::Mesh;
    let font = ProductKind::Font;
    let mesh_key = key(mesh, &COOKER_IDENTITY);
    assert_eq!(
        mesh_key,
        action_key(mesh, Profile::Portable, Quality::Fast, false, &source)
    );

    // Replace each locked library version independently through the same key writer.
    for library in COOKER_IDENTITY.libraries.split_whitespace() {
        let (name, _) = library.split_once('=').expect("locked library and version");
        let changed = COOKER_IDENTITY
            .libraries
            .replace(library, &format!("{name}=999.0.0"));
        let next_library = CookerIdentity {
            libraries: &changed,
            ..COOKER_IDENTITY
        };
        assert_ne!(mesh_key, key(mesh, &next_library), "{name}");
    }
    let next_format = CookerIdentity {
        container_format: COOKER_IDENTITY.container_format + 1,
        ..COOKER_IDENTITY
    };
    assert_ne!(mesh_key, key(mesh, &next_format));

    let mut versions = COOKER_IDENTITY.versions;
    versions.mesh = "changed";
    let next_mesh = CookerIdentity {
        versions,
        ..COOKER_IDENTITY
    };
    assert_ne!(mesh_key, key(mesh, &next_mesh));
    assert_eq!(key(font, &COOKER_IDENTITY), key(font, &next_mesh));
}

// Each row lists the published profiles in Profile::ALL order.
fn golden(kind: ProductKind, name: &str, fixture: impl FnOnce(&Path), pins: &[&str]) {
    golden_products(kind, &[(kind, name)], fixture, pins);
}

// Pins every product of a source whose importer has one version for all of them.
fn golden_products(
    kind: ProductKind,
    names: &[(ProductKind, &str)],
    fixture: impl FnOnce(&Path),
    pins: &[&str],
) {
    let version = COOKER_IDENTITY.versions.get(kind);
    assert_eq!(
        version,
        blake3::hash(pins.concat().as_bytes()).to_hex().as_str(),
        "{kind:?}: update the kind version and pin together"
    );

    let scratch = Scratch::new("cooker-golden");
    let source = scratch.join("source");
    fs::create_dir(&source).expect("fixture directory");
    fixture(&source);
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: scratch.join("store"),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker");
    let report = cooker.cook_all().expect("cook fixture");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.reused, 0);
    let store = cooker.store();
    let manifest = store
        .load_manifest(&report.published.expect("publication"))
        .expect("manifest");

    let mut products = manifest
        .entries()
        .filter_map(|entry| {
            let place = names.iter().position(|(_, name)| entry.name == *name)?;
            assert_eq!(entry.kind, names[place].0);
            Some((place, entry))
        })
        .collect::<Vec<_>>();
    products.sort_by_key(|(place, entry)| (*place, entry.profile.code()));
    for (_, entry) in &products {
        let bytes = store.map(&entry.product).expect("published product");
        assert_eq!(ContentHash::of(&bytes), entry.product);
    }
    let actual = products
        .iter()
        .map(|(_, entry)| entry.product.to_hex())
        .collect::<Vec<_>>();
    assert_eq!(actual, pins, "{kind:?} version {version}");
}

/// One texel that its sampler clamps across and mirrors down, with hard edges.
fn second_set_texture(model: &mut demo::ModelWriter) -> usize {
    let texture = model.texture(1, 1, |_, _| [200; 4]).expect("image");
    model
        .sampler(texture, r#"{"wrapS":33071,"wrapT":33648,"magFilter":9728}"#)
        .expect("sampler");
    texture
}

#[test]
fn cooker_identity_golden_mesh() {
    golden_products(
        ProductKind::Mesh,
        &[(ProductKind::Mesh, "mesh"), (ProductKind::Mesh, "dressed")],
        |source| {
            demo::write_grid_gltf(source, "mesh", 1, 0.125).expect("one mesh quad");
            let mut dressed = demo::ModelWriter::default();
            let shade = second_set_texture(&mut dressed);
            let material = dressed
                .material(&format!(
                    r#"{{"name":"enamel","doubleSided":true,"alphaMode":"MASK",
                        "occlusionTexture":{{"index":{shade},"texCoord":1}}}}"#
                ))
                .expect("material");
            let panel = demo::Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
                .second_texture(|[u, v]| [v, 2.0 * u]);
            dressed.part(panel.clone(), Some(material));
            dressed.part(panel, None);
            dressed
                .write_glb(&source.join("dressed.glb"))
                .expect("a material and the default one");
        },
        &[
            "66f19c80b4846f19d9e2d9fde75d021952c908c46a30bc852f5541ab415fdd45",
            "5615641c616ddaa12299cf36a378976c3fd4b5f641f2ca2ade089375ca98e358",
        ],
    );
}

#[test]
fn cooker_identity_golden_model_maps() {
    const RAMP: [u8; 4] = [0, 1, 2, 3];
    use crate::demo::{ModelWriter, Part, normal_texel};
    let pins = [
        "6a3c52ed2d16d70cd5a2bd05b4948c149531defa973c705e47e36472acbe0b64",
        "54ce2f85eec65d342494d97d317bf408bce108ea95ff3cd2ffb55d23e48ace0a",
        "1403749bcf95d9aa59ccc3d89616efad767c1570cb2c114bc55706a97b04a6e2",
        "5117e172536c454a118960baffed083291a8e542d89890809dd4d82cc911756e",
    ];
    assert_eq!(
        crate::material::MAP_VERSION,
        blake3::hash(pins.concat().as_bytes()).to_hex().as_str(),
        "update the map version and pins together"
    );
    let scratch = Scratch::new("cooker-golden");
    let mut model = ModelWriter::default();
    let mut image = |texel: fn(u32, u32) -> [u8; 4]| model.texture(4, 4, texel).expect("image");
    let leaf = image(|x, y| [60, 160, 40, if x > y { 255 } else { 0 }]);
    let relief = image(|x, _| normal_texel(if x < 2 { -0.5 } else { 0.5 }, 0.25));
    let shade = image(|x, y| [60 * RAMP[x as usize], 60 * RAMP[y as usize], 200, 255]);
    let glow = image(|x, _| [80 * RAMP[x as usize], 90, 20, 255]);
    let material = model
        .material(&format!(
            r#"{{"alphaMode":"MASK","alphaCutoff":0.25,"emissiveFactor":[1,1,1],
                "pbrMetallicRoughness":{{"baseColorTexture":{{"index":{leaf}}},"metallicRoughnessTexture":{{"index":{shade}}}}},
                "normalTexture":{{"index":{relief}}},"emissiveTexture":{{"index":{glow}}},
                "occlusionTexture":{{"index":{shade},"strength":0.5}}}}"#
        ))
        .expect("material");
    model.part(
        Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        Some(material),
    );
    fs::create_dir(scratch.join("source")).expect("fixture directory");
    model
        .write_glb(&scratch.join("source/model.glb"))
        .expect("model");
    let mut cooker = Cooker::open(CookConfig {
        source: scratch.join("source"),
        store: scratch.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker");
    let head = cooker.cook_all().expect("cook").published.expect("head");
    let manifest = cooker.store().load_manifest(&head).expect("manifest");
    let actual = ["colour", "normal", "surface", "emissive"].map(|role| {
        manifest
            .resolve(&format!("model#0.{role}"), &[Profile::Portable])
            .expect(role)
            .product
            .to_hex()
    });
    assert_eq!(actual, pins);
}

#[test]
fn cooker_identity_golden_model_rig() {
    use crate::demo::{Keys, ModelWriter, Node, Part};
    let pins = [
        "c90f1edf47e9cab5fe487df69864ddecd491f0292d91c86cca043aad98089dc6",
        "a05696f39f40ac31a1e05b9f033f09446d48e3676e1df39bb9c2f79f367c7aa1",
        "a3a419966d7583e5321674969a31b6aeaf0c77412fe7c55c3573c9a5a84f00d6",
    ];
    assert_eq!(
        crate::rig::VERSION,
        blake3::hash(pins.concat().as_bytes()).to_hex().as_str(),
        "update the rig version and pins together"
    );
    let mut model = ModelWriter::default();
    let post = model.node(Node::new("post", None, [0.5, 0.0, 0.0]));
    model.part(Part::cuboid([0.0; 3], [0.25, 1.0, 0.25]), None);
    let arm = model.node(Node::new("arm", Some(post), [0.0, 1.0, 0.0]));
    model.part(Part::cuboid([0.0; 3], [0.5, 0.125, 0.125]), None);
    let rise = vec![[0.0, 1.0, 0.0], [0.0, 1.5, 0.0]];
    model.animate("Rise", arm, &[0.0, 0.125], Keys::Move(rise));
    let scratch = Scratch::new("cooker-golden");
    fs::create_dir(scratch.join("source")).expect("fixture directory");
    model
        .write_glb(&scratch.join("source/model.glb"))
        .expect("model");
    let mut cooker = Cooker::open(CookConfig {
        source: scratch.join("source"),
        store: scratch.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker");
    let head = cooker.cook_all().expect("cook").published.expect("head");
    let manifest = cooker.store().load_manifest(&head).expect("manifest");
    let actual = ["skeleton", "skin", "clip.Rise"].map(|part| {
        manifest
            .resolve(&format!("model#{part}"), &[Profile::Portable])
            .expect(part)
            .product
            .to_hex()
    });
    assert_eq!(actual, pins);
}

#[test]
fn cooker_identity_golden_texture() {
    golden(
        ProductKind::Texture,
        "texture",
        |source| {
            let pixels = image::RgbaImage::from_fn(4, 4, |x, y| {
                let alpha = if x == y { 0 } else { 255 };
                image::Rgba([
                    [0, 53, 106, 159][x as usize],
                    [0, 37, 74, 111][y as usize],
                    77,
                    alpha,
                ])
            });
            pixels
                .save(source.join("texture.cutout.png"))
                .expect("one texture block");
        },
        &[
            "79eb33fb01bee1bbe744dc399894f584e39489fa617cd2155e00a56a2a084d22",
            "6b90980462be51df02b87ac116d3bc9c506ddaadc039509fc21d82da26bc4886",
            "636d771b0f652eb3eedb9fc194b538bea8e408e90a106837d1a3e123dbd691e1",
        ],
    );
}

#[test]
fn cooker_identity_golden_volume() {
    golden(
        ProductKind::Volume,
        "volume",
        |source| {
            demo::write_cloud_volume(&source.join("volume.tvol"), 4, 1).expect("one volume block");
        },
        &[
            "5e609ad9f46048034dac217c6005509acde4530b5c1842dc02f4281b00675fd2",
            "35801481e50d130cb183afd6446514266c802c19df7ec73bc80848e5d5b4d325",
            "5e609ad9f46048034dac217c6005509acde4530b5c1842dc02f4281b00675fd2",
        ],
    );
}

#[test]
fn cooker_identity_golden_sprite_sheet() {
    golden(
        ProductKind::SpriteSheet,
        "sprites",
        |source| {
            let folder = source.join("sprites");
            fs::create_dir(&folder).expect("sheet folder");
            fs::write(
                folder.join("sheet.json"),
                br#"{"kind":"smooth","density":1,"page_size":16}"#,
            )
            .expect("sheet");
            demo::write_checker_png(&folder.join("frame.png"), 4, [17, 91, 147])
                .expect("one sprite");
        },
        &[
            "41b0adc95f5e889d2d111501e2bbd3f625fbd35a23331376c97a284e93d9f1ee",
            "26fe54e02e9da62a3ee00f69a4d77e76805a3b6bd62b79e82abc40df3bb452e2",
            "7abaa4042c58ecc67e65de17603b8eab92b0f43efbd0382af7d5dc4b11a84817",
        ],
    );
}

#[test]
fn cooker_identity_golden_font() {
    golden(
        ProductKind::Font,
        "type",
        |source| {
            let folder = source.join("type");
            fs::create_dir(&folder).expect("font folder");
            let roboto = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/game-ui/font-source/type/Roboto-Regular.ttf");
            fs::copy(roboto, folder.join("font.ttf")).expect("licensed font test fixture");
            fs::write(
            folder.join("font.json"),
            br#"{"kind":"outline","file":"font.ttf","sizes":[{"points":12}],"scales":[1],"characters":"AV"}"#,
        )
        .expect("one strike with a kern pair");
        },
        &["fb3ef67ee05b39206456572e516a7edfbe23509ccc00d7874ddd7c76daf71860"],
    );
}

const SHORT: [i16; 5] = [0, 3000, -1000, 900, 0];
/// Neither end is silent, so what the cooker takes to stand beyond them is in the product.
const UNEVEN: [i16; 6] = [9000, 3000, -1000, 900, 4000, 7000];

fn write_wav(path: &Path, sample_rate: u32, frames: &[i16]) {
    let mut writer = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .expect("WAV");
    for &sample in frames {
        writer.write_sample(sample).expect("PCM sample");
    }
    writer.finalize().expect("finish WAV");
}

#[test]
fn cooker_identity_golden_sound() {
    golden_products(
        ProductKind::Sound,
        &[
            (ProductKind::Sound, "effect"),
            (ProductKind::Sound, "knock"),
            (ProductKind::Sound, "slower"),
            (ProductKind::Sound, "hum"),
        ],
        |source| {
            write_wav(&source.join("effect.wav"), 48_000, &SHORT);
            write_wav(&source.join("slower.wav"), 24_000, &UNEVEN);
            // It sounds at both of its ends, which meet, so it may be played round and round.
            let hum: Vec<_> = (0..1_024)
                .map(|at| 8_000 - (at % 64 - 32_i16).abs() * 400)
                .collect();
            write_wav(&source.join("hum.wav"), 24_000, &hum);
            fs::write(source.join("knock.standin.ron"), b"Knock()").expect("stand-in");
        },
        &[
            "23a186147c113c8fa19a3eed7d7f7fd08399c2c971b256308c72086dde1106f2",
            "35c584634e7b97f605adb5f763d9759b4e8666f0a9fee947e9b4295cbdb85b3d",
            "2447bf8bac3bd2184a38a3cde3402c3c8b7b3ee799e82c76562b6f0c60bcf5ae",
            "36bcf35a13307a02be14873967725846870124401d3930ebf4575d53fb7e9211",
        ],
    );
}

#[test]
fn cooker_identity_golden_music() {
    golden_products(
        ProductKind::Music,
        &[(ProductKind::Music, "theme"), (ProductKind::Music, "round")],
        |source| {
            write_wav(&source.join("theme.wav"), 48_000, &SHORT);
            fs::write(source.join("theme.music.json"), b"{}").expect("music settings");
            write_wav(&source.join("round.wav"), 24_000, &UNEVEN);
            fs::write(source.join("round.music.ron"), b"Music(loop_from: 0.0)").expect("music");
        },
        &[
            "b11273b02423e82303f6a719dfe5180cbd44ec13dc8552decf0744f5475b10c0",
            "9f48028d04315a3c71de41f282d7debf562ec5452c1f3a624940025ff00438d2",
        ],
    );
}

fn write_rig(source: &Path) {
    fs::write(
        source.join("rig.thanim"),
        br#"{
        "joints": [{"name": "root", "parent": null, "rest": [[0,0,0],[0,0,0,1],[1,1,1]]}],
        "vertices": [
            {"position":[0,0,0],"normal":[0,0,1],"uv":[0,0],"joints":[0,0,0,0],"weights":[1,0,0,0]},
            {"position":[1,0,0],"normal":[0,0,1],"uv":[1,0],"joints":[0,0,0,0],"weights":[1,0,0,0]},
            {"position":[0,1,0],"normal":[0,0,1],"uv":[0,1],"joints":[0,0,0,0],"weights":[1,0,0,0]}
        ],
        "triangles": [[0,1,2]],
        "convention": "in_place",
        "duration": 1,
        "poses": [[[[0,0,0],[0,0,0,1],[1,1,1]]], [[[0,0.25,0],[0,0,0,1],[1,1,1]]]]
    }"#,
    )
    .expect("one-joint rig with one skinned triangle and two poses");
}

#[test]
fn cooker_identity_golden_skeleton() {
    golden(
        ProductKind::Skeleton,
        "rig/skeleton",
        write_rig,
        &["16d228b1c58fda07f842ea84232525c795b0fe64c32ef49a9782874292015427"],
    );
}

#[test]
fn cooker_identity_golden_skin() {
    golden(
        ProductKind::Skin,
        "rig/skin",
        write_rig,
        &["409fc0ed0eff6f6150076a3c83a594df3e0b4497d34ce841d5d49a6553478291"],
    );
}

#[test]
fn cooker_identity_golden_animation_clip() {
    golden(
        ProductKind::AnimationClip,
        "rig/clip",
        write_rig,
        &["1c7d316bb4d63b01c444cd12328909c0c3738150ab4c5e85f74fc09a0f4871b5"],
    );
}

#[test]
fn cooker_identity_golden_locomotion_set() {
    golden(
        ProductKind::LocomotionSet,
        "rig/locomotion",
        |source| {
            write_rig(source);
            fs::write(source.join("rig.thloco"), br#"{
            "clips":{"idle":{"joints":["root"],"duration":1,"poses":[[[[0,0,0],[0,0,0,1],[1,1,1]]]]}},
            "idle":"idle","feet":[],"contacts":{}
        }"#).expect("one in-place idle");
        },
        &["682fe83bbaa299abaede7c2bccde9657c89c90b0ebe4a56462ab4ddf094b33c9"],
    );
}

#[test]
fn cooker_identity_golden_ragdoll_rig() {
    golden(
        ProductKind::RagdollRig,
        "rig/ragdoll",
        |source| {
            write_rig(source);
            fs::write(
                source.join("rig.thragdoll"),
                br#"{"total_mass":10.0,"bodies":[{"bone":"root","mass_share":1.0,"shape":{"kind":"sphere","radius":0.2}}]}"#,
            )
            .expect("one ragdoll body");
        },
        &["98247edc808c42269e35a18060a4c735228d2a7c1a562122535370f93f92040e"],
    );
}

#[test]
fn cooker_identity_golden_face_rig() {
    golden_products(
        ProductKind::FaceRig,
        &[
            (ProductKind::Skeleton, "rig/skeleton"),
            (ProductKind::Skin, "rig/skin"),
            (ProductKind::FaceRig, "rig/face"),
            (ProductKind::Skin, "dressed/skin"),
        ],
        |source| {
            let mut dressed = demo::ModelWriter::default();
            let shade = second_set_texture(&mut dressed);
            let material = dressed
                .material(&format!(
                    r#"{{"name":"skin","occlusionTexture":{{"index":{shade},"texCoord":1}}}}"#
                ))
                .expect("material");
            let panel = demo::Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
                .second_texture(|[u, v]| [v, 2.0 * u]);
            dressed.part(panel.clone(), Some(material));
            dressed.part(panel, None);
            dressed
                .write_skinned(source, "dressed")
                .expect("a head with a material and the default one");
            // One triangle on one joint, with a shape, a corrective and a weight channel. The
            // buffer is three positions (offset 0, also the normals and the shapes), three
            // influences (36) and two keys: their times (96) and weights (104).
            let floats: [f32; 30] = [
                0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 0.25,
            ];
            let bytes: Vec<u8> = floats.iter().flat_map(|v| v.to_le_bytes()).collect();
            fs::write(source.join("rig.bin"), bytes).expect("buffer");
            fs::write(
                source.join("rig.face.gltf"),
                br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1]}],
        "nodes":[{"name":"head"},{"name":"face","mesh":0,"skin":0}],"skins":[{"joints":[0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":0,"JOINTS_0":2,"WEIGHTS_0":1},
            "targets":[{"POSITION":0},{"POSITION":0}]}],
            "extras":{"targetNames":["smile","fix"],"correctives":[{"shape":"fix","drivers":["smile"]}]}}],
        "animations":[{"name":"act","channels":[{"sampler":0,"target":{"node":1,"path":"weights"}}],
            "samplers":[{"input":3,"output":4}]}],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,1],"max":[1,1,1]},
            {"bufferView":0,"byteOffset":36,"componentType":5126,"count":3,"type":"VEC4"},
            {"bufferView":0,"byteOffset":84,"componentType":5121,"count":3,"type":"VEC4"},
            {"bufferView":0,"byteOffset":96,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":0,"byteOffset":104,"componentType":5126,"count":4,"type":"SCALAR"}],
        "bufferViews":[{"buffer":0,"byteLength":120}],
        "buffers":[{"byteLength":120,"uri":"rig.bin"}]}"#,
            )
            .expect("one-triangle head");
        },
        &[
            "52777b72eceac78620521965ec0a77bcc6c44750910edb8877f836fee8862b7b",
            "08de7539b7e44396d3e7223b8929d50abb9b49e27d1053673552cf3f7e70394e",
            "da5d25cc37cc6ea48b8377cc786eef4954bd0e0c697c0d8cb69b4a25461aa06e",
            "5879f5542dcb15d2f94710da5423968e5de8c7f3ba2bb10a0a2a867ed4a97cbb",
        ],
    );
}

#[test]
fn cooker_identity_recooks_a_pre_wp12_action() {
    let scratch = Scratch::new("cooker-upgrade");
    let source = scratch.join("source");
    fs::create_dir(&source).expect("fixture directory");
    let path = source.join("prior.tvol");
    // Make valid but stale products so a wrong cache hit would pass the store's integrity check.
    fs::write(&path, crate::texture::encode_volume(2, 2, 2, &[255; 8])).unwrap();
    let config = CookConfig {
        source,
        store: scratch.join("store"),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    };
    let mut cooker = Cooker::open(config.clone()).unwrap();
    let first = cooker.cook_all().unwrap();
    assert_eq!((first.cooked, first.reused), (2, 0));
    let before = first.published.unwrap();
    drop(cooker);

    // These are the Apple and portable action keys written by the pre-WP12 cooker
    // for the source below. Plant the otherwise intact stale products under those keys.
    let actions = config.store.join("actions");
    let record = fs::read(
        fs::read_dir(&actions)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    fs::remove_dir_all(&actions).unwrap();
    fs::create_dir(&actions).unwrap();
    for legacy in [
        "8bc2fdb9eccf81f2925103b2004d2bd5ad1c5b2706c2b02aae7002bdda16a3ea",
        "9a743bd53cf2fb45efd49bb750f303b6ecf3d798c0d8a3332401820fccca23ae",
    ] {
        fs::write(actions.join(legacy), &record).unwrap();
    }
    fs::write(
        &path,
        crate::texture::encode_volume(2, 2, 2, &[0, 1, 2, 3, 4, 5, 6, 7]),
    )
    .unwrap();

    let mut cooker = Cooker::open(config.clone()).unwrap();
    let upgrade = cooker.cook_all().unwrap();
    assert!(upgrade.failed.is_empty(), "{:?}", upgrade.failed);
    assert_eq!((upgrade.cooked, upgrade.reused), (2, 0));
    assert_ne!(before.manifest, upgrade.published.unwrap().manifest);
    drop(cooker);

    let mut reopened = Cooker::open(config).unwrap();
    let repeat = reopened.cook_all().unwrap();
    assert_eq!((repeat.cooked, repeat.reused), (0, 2));
    assert!(repeat.published.is_none());
}
