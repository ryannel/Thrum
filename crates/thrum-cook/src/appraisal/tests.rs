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
    let mut file = serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("JSON");
    edit(&mut file);
    std::fs::write(&path, file.to_string()).expect("write");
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
