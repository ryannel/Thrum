//! A model's clips, played through the runtime's own sampler, put its vertices where glTF says.

use std::f32::consts::FRAC_1_SQRT_2;
use std::path::Path;

use glam::{Mat4, Vec3};
use thrum_asset::{
    MeshProduct, ProductBytes,
    animation::{Clip, Skeleton, Skin, SkinnedProduct},
};
use thrum_test_support::Scratch;

use super::{Rig, cook};
use crate::demo::{Keys, ModelWriter, Node, Part};
use crate::material::Model;

const QUARTER_Y: [f32; 4] = [0.0, FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2];
const STILL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn read(path: &Path) -> Model {
    let bytes = std::fs::read(path).expect("model");
    Model::read(Path::new(""), path, &bytes).expect("glTF")
}

fn write(writer: &ModelWriter, root: &Scratch) -> (std::path::PathBuf, Model) {
    let path = root.join("model.glb");
    writer.write_glb(&path).expect("write");
    let model = read(&path);
    (path, model)
}

fn assemble(rig: &Rig) -> SkinnedProduct {
    let open = |bytes: &[u8]| ProductBytes::copy_from(bytes);
    SkinnedProduct::with_clips(
        Skeleton::open(open(&rig.skeleton)).expect("skeleton"),
        Skin::open(open(&rig.skin)).expect("skin"),
        rig.clips
            .iter()
            .map(|clip| Clip::open(open(clip)).expect("clip"))
            .collect(),
    )
    .expect("one rig")
}

/// Model-space corners of the box around submesh `part` at a moment of a clip.
fn bounds(product: &SkinnedProduct, clip: usize, seconds: f32, part: usize) -> [Vec3; 2] {
    let (mut global, mut palette) = (Vec::new(), Vec::new());
    product.sample_clip_from_rest(clip, seconds, false, 1.0, &mut global, &mut palette);
    let skin = product.skin();
    let range = skin.submeshes()[part];
    let indices = &skin.indices()[range.index_offset as usize..][..range.index_count as usize];
    let mut found = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    for index in indices {
        let vertex = skin.vertices()[*index as usize];
        let matrix = vertex
            .joints
            .iter()
            .zip(vertex.weights)
            .fold(Mat4::ZERO, |sum, (joint, weight)| {
                sum + palette[*joint as usize] * weight
            });
        let at = matrix.transform_point3(vertex.position.into());
        found = [found[0].min(at), found[1].max(at)];
    }
    found
}

fn near(found: [Vec3; 2], low: [f32; 3], high: [f32; 3]) {
    assert!(
        found[0].abs_diff_eq(low.into(), 0.002) && found[1].abs_diff_eq(high.into(), 0.002),
        "{found:?} is not {low:?} to {high:?}"
    );
}

/// Every triangle's winding agrees with its normals.
fn faces_out(product: &SkinnedProduct) {
    let skin = product.skin();
    for corners in skin.indices().as_chunks::<3>().0 {
        let [a, b, c] = corners.map(|index| skin.vertices()[index as usize]);
        let at = |vertex: thrum_asset::animation::SkinVertex| Vec3::from(vertex.position);
        let face = (at(b) - at(a)).cross(at(c) - at(a));
        assert!(face.dot(a.normal.into()) > 0.0, "a face looks inward");
    }
}

/// A mill: a still tower, and a sail that hangs from a turning hub on its arm.
fn mill() -> ModelWriter {
    let mut mill = ModelWriter::default();
    let tower = mill.node(Node::new("tower", None, [0.0, 0.0, 0.0]));
    mill.part(Part::cuboid([0.0, 1.0, 0.0], [0.5, 1.0, 0.5]), None);
    let hub = mill.node(Node::new("hub", Some(tower), [0.0, 2.0, 0.0]));
    mill.node(Node::new("sail", Some(hub), [2.0, 0.0, 0.0]));
    mill.part(Part::cuboid([0.0; 3], [1.0, 0.1, 0.1]), None);
    let turns = vec![STILL, QUARTER_Y];
    mill.animate("turn", hub, &[0.5, 1.5], Keys::Turn(turns));
    let rise = Keys::Move(vec![[0.0, 2.0, 0.0], [0.0, 5.0, 0.0]]);
    mill.animate("rise", hub, &[0.0, 0.5], rise);
    mill
}

#[test]
fn a_part_that_hangs_from_a_moving_node_follows_its_clips() {
    let root = Scratch::new("rig-hung");
    let (path, model) = write(&mill(), &root);
    let names: Vec<_> = model.clips.iter().map(|clip| &clip.name).collect();
    assert_eq!(names, ["turn", "rise"]);
    assert!(model.notes.is_empty(), "{:?}", model.notes);

    let product = assemble(&cook(&path, &model).expect("rig"));
    // The origin, the tower and the hub it carries: the sail's own node moves nothing.
    assert_eq!(product.skeleton().joints().len(), 3);
    assert!((product.clips()[0].duration() - 1.0).abs() < 1e-5);
    let tower = ([-0.5, 0.0, -0.5], [0.5, 2.0, 0.5]);
    near(
        bounds(&product, 0, 0.0, 1),
        [1.0, 1.9, -0.1],
        [3.0, 2.1, 0.1],
    );
    near(
        bounds(&product, 0, 1.0, 1),
        [-0.1, 1.9, -3.0],
        [0.1, 2.1, -1.0],
    );
    near(bounds(&product, 0, 1.0, 0), tower.0, tower.1);
    near(
        bounds(&product, 1, 0.25, 1),
        [1.0, 3.4, -0.1],
        [3.0, 3.6, 0.1],
    );
    faces_out(&product);
}

#[test]
fn a_skin_bends_from_the_pose_it_was_bound_in() {
    let root = Scratch::new("rig-bent");
    let mut arm = ModelWriter::default();
    let armature = arm.node(Node {
        scale: [0.01; 3],
        ..Node::new("armature", None, [0.0; 3])
    });
    let upper = arm.node(Node::new("upper", Some(armature), [0.0; 3]));
    let lower = arm.node(Node::new("lower", Some(upper), [200.0, 0.0, 0.0]));
    let skin = arm.node(Node::new("skin", None, [0.0; 3]));
    arm.part(Part::cuboid([3.0, 0.0, 0.0], [1.0, 0.1, 0.1]), None);
    arm.skin(skin, vec![upper, lower], |_| [0.0, 1.0, 0.0, 0.0]);
    arm.animate(
        "bend",
        lower,
        &[0.0, 1.0],
        Keys::Turn(vec![STILL, QUARTER_Y]),
    );
    let (path, model) = write(&arm, &root);
    let product = assemble(&cook(&path, &model).expect("rig"));
    near(
        bounds(&product, 0, 0.0, 0),
        [2.0, -0.1, -0.1],
        [4.0, 0.1, 0.1],
    );
    near(
        bounds(&product, 0, 1.0, 0),
        [1.9, -0.1, -2.0],
        [2.1, 0.1, 0.0],
    );

    // The still mesh stands as the nodes rest, not as the skin was bound.
    let mesh = MeshProduct::open(ProductBytes::copy_from(
        &crate::mesh::cook(&path, &model).expect("mesh"),
    ))
    .expect("product");
    near(
        [mesh.meta().bounds_min.into(), mesh.meta().bounds_max.into()],
        [2.0, -0.1, -0.1],
        [4.0, 0.1, 0.1],
    );
}

#[test]
fn a_mirrored_half_moves_with_positive_scales_and_faces_out() {
    let root = Scratch::new("rig-mirror");
    let mut gate = ModelWriter::default();
    let far = gate.node(Node {
        scale: [-1.0, 1.0, 1.0],
        ..Node::new("far side", None, [0.0; 3])
    });
    let door = gate.node(Node::new("door", Some(far), [1.0, 0.0, 0.0]));
    gate.part(Part::cuboid([1.0, 0.0, 0.0], [1.0, 0.5, 0.1]), None);
    gate.animate(
        "open",
        door,
        &[0.0, 1.0],
        Keys::Turn(vec![STILL, QUARTER_Y]),
    );
    let (path, model) = write(&gate, &root);
    let product = assemble(&cook(&path, &model).expect("rig"));
    near(
        bounds(&product, 0, 0.0, 0),
        [-3.0, -0.5, -0.1],
        [-1.0, 0.5, 0.1],
    );
    // Unmirrored, a quarter turn about Y swings +X to -Z. The mirror changes X alone.
    near(
        bounds(&product, 0, 1.0, 0),
        [-1.1, -0.5, -2.0],
        [-0.9, 0.5, 0.0],
    );
    faces_out(&product);
}

#[test]
fn clips_keep_their_names_apart_and_what_cannot_play_is_said() {
    let root = Scratch::new("rig-names");
    let mut model = mill();
    model.animate("", 1, &[0.0], Keys::Stretch(vec![[1.0; 3]]));
    let (path, read) = write(&model, &root);
    let names: Vec<_> = read.clips.iter().map(|clip| &clip.name).collect();
    assert_eq!(names, ["turn", "rise", "clip 2"]);
    let rig = cook(&path, &read).expect("a clip of one key is a pose");
    assert_eq!(assemble(&rig).clips()[2].samples().len(), 3);

    let mut crowd = ModelWriter::default();
    for index in 0..thrum_asset::animation::MAX_JOINTS {
        let node = crowd.node(Node::new("part", None, [index as f32, 0.0, 0.0]));
        crowd.part(Part::cuboid([0.0; 3], [0.1; 3]), None);
        crowd.animate("jump", node, &[0.0], Keys::Move(vec![[0.0; 3]]));
    }
    let (_, read) = write(&crowd, &root);
    assert_eq!(read.clips.len(), 0);
    assert!(read.notes[0].contains("256 joints"), "{:?}", read.notes);
}
