use serde_json::Value;

use super::*;
use crate::demo::{Keys, ModelWriter, Node, Part};
use thrum_test_support::Scratch;

/// What is said of the model that `make` writes, whose JSON `edit` may change.
fn told(
    name: &str,
    make: impl FnOnce(&mut ModelWriter),
    edit: impl FnOnce(&mut Value),
) -> Appraisal {
    let root = Scratch::new(&format!("appraisal-{name}"));
    let mut writer = ModelWriter::default();
    make(&mut writer);
    writer.write_gltf(root.path(), "it").expect("write");
    let path = root.join("it.gltf");
    let mut file = serde_json::from_slice(&crate::fs::read(&path).expect("read")).expect("JSON");
    edit(&mut file);
    crate::fs::write(&path, file.to_string()).expect("write");
    appraise(root.path(), &path).expect("a model")
}

fn abouts(appraisal: &Appraisal) -> Vec<&'static str> {
    appraisal
        .findings
        .iter()
        .map(|finding| finding.about)
        .collect()
}

const PAINT: &str = r#"{"name":"Paint","pbrMetallicRoughness":{"baseColorFactor":[0.5,0.2,0.1,1],"metallicFactor":0,"roughnessFactor":0.6}}"#;

/// A crate that stands on the ground, a metre wide.
fn sound(writer: &mut ModelWriter) {
    let paint = writer.material(PAINT).expect("material");
    writer.part(Part::cuboid([0.0, 0.5, 0.0], [0.5; 3]), Some(paint));
}

#[test]
fn a_sound_model_has_its_size_and_colour_told_and_nothing_found() {
    let told = told("sound", sound, |_| ());
    assert_eq!(told.findings, []);
    assert_eq!((told.low, told.high), ([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]));
    assert_eq!((told.triangles, told.draws, told.bones), (12, 1, 0));
    assert_eq!(told.faces.from, "nothing");
    let [paint] = &told.materials[..] else {
        panic!("one material: {:?}", told.materials);
    };
    // Half in linear light is 188 of 255 as a picture has it.
    assert_eq!((&*paint.name, &*paint.colour), ("Paint", "#bc7c59"));
}

#[test]
fn a_file_without_normals_or_a_material_says_so() {
    let bare = told(
        "bare",
        |writer| writer.part(Part::cuboid([0.0, 0.5, 0.0], [0.5; 3]), None),
        |file| {
            for primitive in file["meshes"][0]["primitives"]
                .as_array_mut()
                .expect("parts")
            {
                let attributes = primitive["attributes"].as_object_mut().expect("attributes");
                attributes.remove("NORMAL").expect("normals");
            }
        },
    );
    assert_eq!(abouts(&bare), ["no-normals", "metal"]);
    assert!(bare.findings.iter().all(|finding| finding.fault));
}

#[test]
fn a_box_wound_inwards_is_inside_out_unless_it_lines_another() {
    let wound = |writer: &mut ModelWriter| {
        let paint = writer.material(PAINT).expect("material");
        writer.part(
            Part::cuboid([0.0, 0.5, 0.0], [0.5; 3]).inside_out(),
            Some(paint),
        );
    };
    let turned = told("inside-out", wound, |_| ());
    assert_eq!(abouts(&turned), ["inside-out"]);
    assert!(turned.findings[0].what.starts_with("The whole model is"));
    let lining = |writer: &mut ModelWriter| {
        sound(writer);
        let half = Part::cuboid([0.0, 0.5, 0.0], [0.4; 3]);
        writer.part(half.inside_out(), Some(0));
    };
    assert_eq!(told("lining", lining, |_| ()).findings, []);
}

/// A ball half a metre round (0, 0.5, 0), whose triangles are turned the other way where `turns` says
/// so of their middle.
fn ball(turns: impl Fn(Vec3) -> bool) -> Part {
    const ROUND: u32 = 24;
    const UP: u32 = 12;
    let mut part = Part::default();
    for down in 0..=UP {
        for round in 0..=ROUND {
            let (sin, cos) = (std::f32::consts::PI * down as f32 / UP as f32).sin_cos();
            let (z, x) = (std::f32::consts::TAU * round as f32 / ROUND as f32).sin_cos();
            let out = Vec3::new(sin * x, cos, -sin * z);
            part.positions.push((out * 0.5 + Vec3::Y * 0.5).to_array());
            part.normals.push(out.to_array());
            part.uvs.push([0.0; 2]);
        }
    }
    for down in 0..UP {
        for round in 0..ROUND {
            let a = down * (ROUND + 1) + round;
            let b = a + ROUND + 1;
            for corners in [[a, b, a + 1], [a + 1, b, b + 1]] {
                let place = |at: u32| Vec3::from(part.positions[at as usize]);
                let [one, two, three] = corners;
                let turned = turns((place(one) + place(two) + place(three)) / 3.0);
                part.indices
                    .extend(if turned { [one, three, two] } else { corners });
            }
        }
    }
    part
}

#[test]
fn triangles_that_are_turned_inside_a_mesh_are_inside_out() {
    let turned = |name: &str, side: fn(Vec3) -> bool| {
        let make = |writer: &mut ModelWriter| {
            let paint = writer.material(PAINT).expect("material");
            writer.part(ball(side), Some(paint));
        };
        told(name, make, |_| ())
    };
    assert_eq!(turned("ball", |_| false).findings, []);
    // Two coats of one shape, of which a game shows either.
    let coats = |writer: &mut ModelWriter| {
        let paint = writer.material(PAINT).expect("material");
        for _ in 0..2 {
            let hill = Part::panel([0.0; 3], [0.5, 0.0, 0.0], [0.0, 0.0, -0.5]);
            writer.part(hill, Some(paint));
        }
    };
    assert_eq!(told("coats", coats, |_| ()).findings, []);
    // The normals are right, and the triangles alone are wrong.
    let some = turned("some-turned", |middle| middle.x > 0.2);
    assert_eq!(abouts(&some), ["inside-out"]);
    let what = &some.findings[0].what;
    assert!(
        what.starts_with("30% of it") || what.starts_with("31% of it"),
        "{what}"
    );
    let at = some.findings[0].at.expect("a place");
    assert!(at[0] > 0.4 && (at[1] - 0.5).abs() < 0.2, "{at:?}");
    // What faces inwards is told by the inside, though it is the larger part.
    let most = turned("most-turned", |middle| middle.x > -0.2);
    assert!(
        most.findings[0].what.starts_with('7'),
        "{:?}",
        most.findings
    );
    assert!(most.findings[0].at.expect("a place")[0] > 0.0);
}

#[test]
fn a_turned_face_of_an_open_sheet_is_the_smaller_part() {
    // Three floors in a row, of which the last is turned over.
    let floors = |writer: &mut ModelWriter| {
        let paint = writer.material(PAINT).expect("material");
        for (x, ahead) in [(0.0, -0.5), (1.0, -0.5), (2.0, 0.5)] {
            let floor = Part::panel([x - 1.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.0, ahead]);
            writer.part(floor, Some(paint));
        }
    };
    let told = told("floors", floors, |_| ());
    assert_eq!(abouts(&told), ["inside-out"]);
    assert!(told.findings[0].what.starts_with("33% of it"));
    assert!(told.findings[0].at.expect("a place")[0] > 0.5);
}

#[test]
fn a_model_beside_its_origin_is_told_how_far() {
    let at = |x: f32| {
        move |writer: &mut ModelWriter| {
            let paint = writer.material(PAINT).expect("material");
            writer.part(
                Part::cuboid([x, 0.5, -2.0 * x / 3.0], [0.5; 3]),
                Some(paint),
            );
        }
    };
    let off = told("off", at(3.0), |_| ());
    assert_eq!(abouts(&off), ["beside-its-origin"]);
    let what = &off.findings[0].what;
    assert!(
        what.contains("3.61 m") && what.contains("3.00 m to +x"),
        "{what}"
    );
    assert!(what.contains("2.00 m to -z"), "{what}");
    // A door turns about its edge.
    assert_eq!(told("hinge", at(0.5), |_| ()).findings, []);
}

#[test]
fn a_corner_that_is_no_number_is_told_and_measures_nothing() {
    for (name, wrong) in [("nan", f32::NAN), ("endless", f32::INFINITY)] {
        let told = told(
            name,
            |writer| {
                let paint = writer.material(PAINT).expect("material");
                let mut part = Part::cuboid([0.0, 0.5, 0.0], [0.5; 3]);
                part.positions[3][0] = wrong;
                writer.part(part, Some(paint));
            },
            |file| {
                for own in file["accessors"].as_array_mut().expect("accessors") {
                    if own["max"].is_array() {
                        (own["min"], own["max"]) =
                            (vec![-0.5, 0.0, -0.5].into(), vec![0.5; 3].into());
                    }
                }
            },
        );
        assert_eq!(told.findings[0].about, "no-number", "{:?}", told.findings);
        assert_eq!((told.low, told.high), ([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]));
    }
}

/// Leaf cards as a tree has them, with a back of their own or without one, by a closed trunk.
fn cards(writer: &mut ModelWriter, many: u32, backed: bool) {
    let paint = writer.material(PAINT).expect("material");
    let mut all = Part::default();
    let mut add = |part: &Part| {
        let from = u32::try_from(all.positions.len()).expect("few");
        all.positions.extend(&part.positions);
        all.normals.extend(&part.normals);
        all.uvs.extend(&part.uvs);
        all.indices
            .extend(part.indices.iter().map(|index| index + from));
    };
    for nth in 0..many {
        let (sin, cos) = (nth as f32 * 2.4).sin_cos();
        let off = 0.6 + 3.0 * (nth as f32 / many as f32).sqrt();
        let middle = [cos * off, 1.0 + (nth % 97) as f32 * 0.03, sin * off];
        let (right, up) = ([0.05 * sin, 0.0, -0.05 * cos], [0.0, 0.05, 0.0]);
        add(&Part::panel(middle, right, up));
        if backed {
            let middle = [middle[0] - 5e-4 * cos, middle[1], middle[2] - 5e-4 * sin];
            add(&Part::panel(middle, right.map(|axis| -axis), up));
        }
    }
    add(&Part::cuboid([0.0, 0.5, 0.0], [0.3, 0.5, 0.3]));
    writer.part(all, Some(paint));
}

#[test]
fn cards_are_backed_or_not_however_many_there_are() {
    let one = told("cards", |writer| cards(writer, 3000, false), |_| ());
    assert_eq!(abouts(&one), ["sheet"]);
    assert!(one.findings[0].what.starts_with("3000 sheets"));
    // The back is a hair off, so that it is a sheet of its own.
    assert_eq!(
        told("backed", |writer| cards(writer, 3000, true), |_| ()).findings,
        []
    );
}

#[test]
fn a_model_in_centimetres_is_told_what_it_should_be() {
    let huge = |writer: &mut ModelWriter| {
        let paint = writer.material(PAINT).expect("material");
        writer.part(
            Part::cuboid([0.0, 90.0, 0.0], [20.0, 90.0, 15.0]),
            Some(paint),
        );
    };
    let told = told("scale", huge, |_| ());
    assert_eq!(abouts(&told), ["scale"]);
    assert!(
        told.findings[0].mend.contains("1.80 m high"),
        "{}",
        told.findings[0].mend
    );
}

/// Four walls and no lid, standing, floating or lying in another box.
fn walls(writer: &mut ModelWriter, material: usize, up: f32, half: f32) {
    let middle = [0.0, up, 0.0];
    for (right, out) in [
        ([half, 0.0, 0.0], [0.0, 0.0, half]),
        ([0.0, 0.0, -half], [half, 0.0, 0.0]),
        ([-half, 0.0, 0.0], [0.0, 0.0, -half]),
        ([0.0, 0.0, half], [-half, 0.0, 0.0]),
    ] {
        let centre = std::array::from_fn(|axis| middle[axis] + out[axis]);
        writer.part(Part::panel(centre, right, [0.0, half, 0.0]), Some(material));
    }
}

#[test]
fn an_opening_is_told_unless_it_stands_on_it_or_is_tucked_away() {
    let open = told(
        "hole",
        |writer| {
            let paint = writer.material(PAINT).expect("material");
            walls(writer, paint, 0.5, 0.5);
        },
        |_| (),
    );
    assert_eq!(abouts(&open), ["hole"]);
    let hole = &open.findings[0];
    assert!(hole.what.contains("1 place is open"), "{}", hole.what);
    assert!(hole.what.contains("4.00 m round"), "{}", hole.what);
    assert_eq!(hole.at, Some([0.0, 1.0, 0.0]));
    let tucked = |writer: &mut ModelWriter| {
        sound(writer);
        walls(writer, 0, 0.5, 0.25);
    };
    assert_eq!(told("tucked", tucked, |_| ()).findings, []);
}

#[test]
fn a_sheet_of_one_side_is_a_fault_and_one_of_two_is_not() {
    let leaf = |two_sided: bool| {
        move |writer: &mut ModelWriter| {
            let paint = PAINT.replacen('{', &format!("{{\"doubleSided\":{two_sided},"), 1);
            let paint = writer.material(&paint).expect("material");
            let up = [0.0, 0.5, 0.0];
            writer.part(Part::panel(up, [0.3, 0.0, 0.0], up), Some(paint));
        }
    };
    let thin = told("sheet", leaf(false), |_| ());
    assert_eq!(abouts(&thin), ["sheet"]);
    assert!(thin.findings[0].fault);
    assert_eq!(told("leaf", leaf(true), |_| ()).findings, []);
    // A hillside faces up, and nobody comes under it.
    let hill = |writer: &mut ModelWriter| {
        let paint = writer.material(PAINT).expect("material");
        let slope = Part::panel([0.0, 0.1, 0.0], [0.5, 0.0, 0.0], [0.0, 0.1, -0.5]);
        writer.part(slope, Some(paint));
    };
    let hill = told("hill", hill, |_| ());
    assert_eq!(abouts(&hill), ["sheet"]);
    assert!(!hill.findings[0].fault);
}

#[test]
fn walls_that_do_not_quite_meet_are_a_crack() {
    let apart = |writer: &mut ModelWriter| {
        let paint = writer.material(PAINT).expect("material");
        writer.part(
            Part::cuboid([0.0, 0.5, 0.0], [0.5; 3]).without_side(2),
            Some(paint),
        );
        // The missing side, half a millimetre off.
        let side = Part::panel([0.5005, 0.5, 0.0], [0.0, 0.0, -0.5], [0.0, 0.5, 0.0]);
        writer.part(side, Some(paint));
    };
    let told = told("crack", apart, |_| ());
    assert_eq!(abouts(&told), ["crack"]);
}

#[test]
fn a_picture_is_judged_by_its_texels_on_the_model() {
    let picture = |side: u32, half: f32| {
        move |writer: &mut ModelWriter| {
            let texture = writer
                .texture(side, side, |x, _| {
                    [u8::try_from(x % 256).expect("a byte"), 80, 40, 255]
                })
                .expect("texture");
            let paint = writer
                .material(&format!(
                    r#"{{"name":"Bark","pbrMetallicRoughness":{{"baseColorTexture":{{"index":{texture}}},"metallicFactor":0}}}}"#
                ))
                .expect("material");
            writer.part(Part::cuboid([0.0, half, 0.0], [half; 3]), Some(paint));
        }
    };
    let coarse = told("coarse", picture(64, 1.0), |_| ());
    assert_eq!(abouts(&coarse), ["coarse-picture"]);
    let map = &coarse.materials[0].maps[0];
    assert_eq!((map.role, map.size), ("colour", [64, 64]));
    assert!((map.per_metre.expect("a picture") - 32.0).abs() < 0.1);
    let large = told("large", picture(1024, 0.05), |_| ());
    assert_eq!(abouts(&large), ["large-picture"]);
    let lost = told("no-uv", picture(64, 1.0), |file| {
        for primitive in file["meshes"][0]["primitives"]
            .as_array_mut()
            .expect("parts")
        {
            let attributes = primitive["attributes"].as_object_mut().expect("attributes");
            attributes.remove("TEXCOORD_0").expect("coordinates");
        }
    });
    assert_eq!(abouts(&lost), ["no-uv"]);
}

#[test]
fn a_clip_is_told_by_its_length_and_whether_it_comes_back() {
    let door = |ends: f32| {
        move |writer: &mut ModelWriter| {
            writer.node(Node::new("Box", None, [0.0; 3]));
            sound(writer);
            let hinge = writer.node(Node::new("Lid", None, [0.0, 1.0, 0.0]));
            writer.part(Part::cuboid([0.0, 0.05, 0.0], [0.5, 0.05, 0.5]), Some(0));
            let turns = [0.0, 0.5, ends].map(|by: f32| [by.sin(), 0.0, 0.0, by.cos()]);
            writer.animate("Idle", hinge, &[0.0, 0.5, 1.0], Keys::Turn(turns.to_vec()));
        }
    };
    let back = told("loops", door(0.0), |_| ());
    assert_eq!(back.bones, 1);
    let [idle] = &back.clips[..] else {
        panic!("one clip: {:?}", back.clips);
    };
    assert!((idle.seconds - 1.0).abs() < 1e-3 && idle.loops);
    assert!(idle.high[1] > back.high[1] + 0.3, "the lid opens: {idle:?}");
    let jumps = told("jumps", door(0.5), |_| ());
    assert!(!jumps.clips[0].loops);
    assert_eq!(abouts(&jumps), ["does-not-loop"]);
}

/// A crate whose picture is at `uri`, as the file that `folder` of `root` holds.
fn painted(root: &Path, folder: &str, uri: &str) -> PathBuf {
    let mut writer = ModelWriter::default();
    let texture = writer
        .texture(4, 4, |_, _| [200, 80, 40, 255])
        .expect("a texture");
    let paint = format!(
        r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{texture}}},"metallicFactor":0}}}}"#
    );
    let paint = writer.material(&paint).expect("material");
    writer.part(Part::cuboid([0.0, 0.5, 0.0], [0.5; 3]), Some(paint));
    let folder = root.join(folder);
    crate::fs::create_dir_all(&folder).expect("a folder");
    writer.write_gltf(&folder, "crate").expect("write");
    let path = folder.join("crate.gltf");
    let mut file: Value =
        serde_json::from_slice(&crate::fs::read(&path).expect("read")).expect("JSON");
    file["images"] = serde_json::json!([{ "uri": uri }]);
    crate::fs::write(&path, file.to_string()).expect("write");
    path
}

#[test]
fn a_model_is_read_with_the_files_that_a_game_finds_for_it() {
    let read = |path: &Path| {
        crate::inspect::inspect_path(path).map(|report| match report.details {
            crate::inspect::InspectDetails::Mesh(mesh) => mesh.model,
            other => panic!("a model: {other:?}"),
        })
    };
    let png = |path: PathBuf| {
        crate::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        let red = image::RgbImage::from_pixel(4, 4, image::Rgb([200, 80, 40]));
        red.save(path).expect("a picture");
    };
    // The picture lies in a folder beside the model's, and has a space in its name.
    let pack = Scratch::new("appraisal-pack");
    let root = std::path::absolute(pack.path()).expect("a path");
    let asked = painted(&root, "models", "../textures/my%20wood.png");
    let missing = read(&asked).expect_err("no picture yet").to_string();
    assert!(missing.contains("missing input"), "{missing}");
    png(root.join("textures/my wood.png"));
    let own = read(&asked).expect("a model");
    assert_eq!((&own.root, &own.path), (&root, &asked));
    assert_eq!(own.materials[0].maps.len(), 1);
    assert_eq!(own.files.last(), Some(&root.join("textures/my wood.png")));
    // Asked for from beside it, by a path with a step up.
    let round = root.join("textures/../models/crate.gltf");
    assert_eq!(read(&round).expect("a model").materials[0].maps.len(), 1);
    // A game reads its `assets` and nothing beside them.
    let game = Scratch::new("appraisal-game");
    let root = std::path::absolute(game.path()).expect("a path");
    crate::fs::write(root.join("Cargo.toml"), "").expect("write");
    png(root.join("source/wood.png"));
    let asked = painted(&root, "assets/props", "../../source/wood.png");
    let own = read(&asked).expect("a model");
    assert_eq!(own.root, root.join("assets"));
    assert_eq!(abouts(&own), ["left-out"]);
    assert!(own.findings[0].what.contains("outside the source tree"));
    assert!(own.findings[0].mend.contains("`assets`"));
}

/// The two people of the repository: one walks as a figure and faces the front of its file.
#[test]
fn a_person_is_told_by_its_limbs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/people");
    let told = appraise(&root, &root.join("mannequin.glb")).expect("a model");
    let of = |part: &str| told.body.iter().filter(|own| own.part == part).count();
    assert_eq!(
        (of("leg"), of("hand"), of("head")),
        (2, 2, 1),
        "{:?}",
        told.body
    );
    assert_ne!(told.faces.from, "nothing");
    assert!(
        told.clips
            .iter()
            .any(|clip| clip.used_as == "idle" && clip.loops)
    );
    let faults: Vec<_> = told
        .findings
        .iter()
        .filter(|finding| finding.fault)
        .collect();
    assert!(faults.is_empty(), "{faults:?}");
}
