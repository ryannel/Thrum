//! A model written as numbers is where glTF says it is: `thrum_cook::pose` beside a reader of glTF
//! that is written here from the specification, in `f64`, and shares nothing with the cook.
#![expect(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a small file that this test wrote or knows, and a failure names its line"
)]

use std::path::{Path, PathBuf};

use glam::{DMat3, DMat4, DQuat, DVec3};
use serde_json::{Value, json};
use thrum_cook::pose::{Posable, Pose, PoseError, pose};
use thrum_test_support::Scratch;

/// What is allowed at a sample, in metres: joints and vertices.
const JOINT: f64 = 0.000_01;
const VERTEX: f64 = 0.000_05;

/// A binary glTF file.
struct File {
    json: Value,
    bin: Vec<u8>,
}

impl File {
    fn open(path: &Path) -> Self {
        let bytes = std::fs::read(path).expect("glb");
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&bytes[..4], word(4)), (&b"glTF"[..], 2));
        let json = 20 + word(12);
        let bin = json + 8;
        Self {
            json: serde_json::from_slice(&bytes[20..json]).expect("JSON chunk"),
            bin: bytes[bin..bin + word(json)].to_vec(),
        }
    }

    /// The elements of an accessor.
    fn read(&self, accessor: &Value) -> Vec<Vec<f64>> {
        let accessor = &self.json["accessors"][whole(accessor)];
        let view = &self.json["bufferViews"][whole(&accessor["bufferView"])];
        let kind = whole(&accessor["componentType"]);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let many = match accessor["type"].as_str().unwrap() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            other => panic!("{other}"),
        };
        let normalized = accessor["normalized"] == true;
        let from = maybe(&view["byteOffset"]) + maybe(&accessor["byteOffset"]);
        let stride = view["byteStride"]
            .as_u64()
            .map_or(size * many, |by| by as usize);
        let number = |at: usize| {
            let b = &self.bin[at..at + size];
            let (value, most) = match kind {
                5120 => (f64::from(b[0].cast_signed()), 127.0),
                5121 => (f64::from(b[0]), 255.0),
                5122 => (f64::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                5123 => (f64::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                5125 => (f64::from(u32::from_le_bytes(b.try_into().unwrap())), 1.0),
                5126 => (f64::from(f32::from_le_bytes(b.try_into().unwrap())), 1.0),
                other => panic!("component type {other}"),
            };
            if normalized {
                (value / most).max(-1.0)
            } else {
                value
            }
        };
        (0..whole(&accessor["count"]))
            .map(|index| {
                let start = from + index * stride;
                (0..many).map(|part| number(start + part * size)).collect()
            })
            .collect()
    }

    fn list(&self, key: &str) -> &[Value] {
        self.json[key].as_array().map_or(&[], Vec::as_slice)
    }

    /// Each node's matrix in the scene, at a moment of a clip or at rest.
    fn worlds(&self, moment: Option<(&str, f64)>) -> Vec<Option<DMat4>> {
        let nodes = self.list("nodes");
        let mut parts: Vec<[Vec<f64>; 3]> = nodes
            .iter()
            .map(|node| {
                let part = |key: &str, still: &[f64]| {
                    let own = node[key].as_array();
                    own.map_or_else(|| still.to_vec(), |own| numbers(own))
                };
                [
                    part("translation", &[0.0; 3]),
                    part("rotation", &[0.0, 0.0, 0.0, 1.0]),
                    part("scale", &[1.0; 3]),
                ]
            })
            .collect();
        if let Some((name, at)) = moment {
            let named = |clip: &&Value| clip["name"] == name;
            let clip = self.list("animations").iter().find(named).expect("clip");
            for channel in clip["channels"].as_array().unwrap() {
                let sampler = &clip["samplers"][whole(&channel["sampler"])];
                let part = match channel["target"]["path"].as_str().unwrap() {
                    "translation" => 0,
                    "rotation" => 1,
                    "scale" => 2,
                    _ => continue,
                };
                let times = self.read(&sampler["input"]);
                let keys = self.read(&sampler["output"]);
                let how = sampler["interpolation"].as_str().unwrap_or("LINEAR");
                parts[whole(&channel["target"]["node"])][part] =
                    between(&times, &keys, how, part == 1, at);
            }
        }
        let mut worlds = vec![None; nodes.len()];
        let roots = &self.json["scenes"][maybe(&self.json["scene"])]["nodes"];
        let mut open: Vec<_> = roots
            .as_array()
            .unwrap()
            .iter()
            .map(|node| (whole(node), DMat4::IDENTITY))
            .collect();
        while let Some((node, above)) = open.pop() {
            let [at, turn, scale] = &parts[node];
            let world = above
                * DMat4::from_scale_rotation_translation(
                    DVec3::from_slice(scale),
                    DQuat::from_slice(turn).normalize(),
                    DVec3::from_slice(at),
                );
            worlds[node] = Some(world);
            for child in nodes[node]["children"].as_array().into_iter().flatten() {
                open.push((whole(child), world));
            }
        }
        worlds
    }

    /// Where the vertices of a primitive are and which way they face, as `node` draws it.
    fn vertices(&self, worlds: &[Option<DMat4>], node: usize, part: &Value) -> Vec<[DVec3; 2]> {
        let own = &self.list("nodes")[node];
        let attributes = &part["attributes"];
        let positions = self.read(&attributes["POSITION"]);
        let normals = self.read(&attributes["NORMAL"]);
        let palette = own["skin"].as_u64().map(|skin| {
            let skin = &self.list("skins")[skin as usize];
            let binds = self.read(&skin["inverseBindMatrices"]);
            let joints = skin["joints"].as_array().unwrap().iter().zip(binds);
            let palette = joints
                .map(|(joint, bind)| worlds[whole(joint)].unwrap() * DMat4::from_cols_slice(&bind));
            let palette: Vec<_> = palette.collect();
            let (slots, weights) = (
                self.read(&attributes["JOINTS_0"]),
                self.read(&attributes["WEIGHTS_0"]),
            );
            (palette, slots, weights)
        });
        let matrix = |vertex: usize| {
            palette.as_ref().map_or_else(
                || worlds[node].unwrap(),
                |(palette, slots, weights)| {
                    let shares = slots[vertex].iter().zip(&weights[vertex]);
                    shares.fold(DMat4::ZERO, |sum, (slot, weight)| {
                        sum + palette[*slot as usize] * *weight
                    })
                },
            )
        };
        (0..positions.len())
            .map(|vertex| {
                let by = matrix(vertex);
                let turned = DMat3::from_mat4(by).inverse().transpose();
                [
                    by.transform_point3(DVec3::from_slice(&positions[vertex])),
                    (turned * DVec3::from_slice(&normals[vertex])).normalize(),
                ]
            })
            .collect()
    }
}

fn whole(value: &Value) -> usize {
    usize::try_from(value.as_u64().expect("a whole number")).unwrap()
}

fn maybe(value: &Value) -> usize {
    value.as_u64().map_or(0, |value| value as usize)
}

fn numbers(list: &[Value]) -> Vec<f64> {
    list.iter().map(|value| value.as_f64().unwrap()).collect()
}

/// Appendix C of the specification: the value of a sampler at a time.
fn between(times: &[Vec<f64>], keys: &[Vec<f64>], how: &str, turn: bool, at: f64) -> Vec<f64> {
    let last = times.len() - 1;
    let value = |key: usize| {
        if how == "CUBICSPLINE" {
            &keys[3 * key + 1]
        } else {
            &keys[key]
        }
    };
    if at <= times[0][0] {
        return value(0).clone();
    }
    let Some(next) = times.iter().position(|time| time[0] > at) else {
        return value(last).clone();
    };
    let key = next - 1;
    let gap = times[next][0] - times[key][0];
    let t = (at - times[key][0]) / gap;
    match how {
        "STEP" => keys[key].clone(),
        "CUBICSPLINE" => {
            let (square, cube) = (t * t, t * t * t);
            let (arriving, leaving) = (&keys[3 * next], &keys[3 * key + 2]);
            (0..value(key).len())
                .map(|axis| {
                    (2.0 * cube - 3.0 * square + 1.0) * value(key)[axis]
                        + gap * (cube - 2.0 * square + t) * leaving[axis]
                        + (3.0 * square - 2.0 * cube) * value(next)[axis]
                        + gap * (cube - square) * arriving[axis]
                })
                .collect()
        }
        _ if turn => {
            let (a, b) = (value(key), value(next));
            let dot: f64 = a.iter().zip(b).map(|(a, b)| a * b).sum();
            let angle = dot.abs().min(1.0).acos();
            let (from, to) = if angle < 1e-6 {
                (1.0 - t, t)
            } else {
                let whole = angle.sin();
                (((1.0 - t) * angle).sin() / whole, (t * angle).sin() / whole)
            };
            let to = to * dot.signum();
            a.iter().zip(b).map(|(a, b)| a * from + b * to).collect()
        }
        _ => {
            let (a, b) = (value(key), value(next));
            a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect()
        }
    }
}

/// How far the farthest joint, vertex and normal of `posed` are from where the file puts them, the
/// last as a sine.
fn apart(file: &File, posed: &Pose) -> [f64; 3] {
    let moment = posed.moment.as_ref();
    let worlds = file.worlds(moment.map(|at| (&*at.clip, f64::from(at.time_in_file))));
    let mut joints: f64 = 0.0;
    for (index, joint) in posed.joints.iter().enumerate() {
        let node = &file.list("nodes")[joint.node];
        assert_eq!(node["name"].as_str(), joint.name.as_deref());
        let theirs = worlds[joint.node].unwrap();
        let ours = DMat4::from_cols_array(&joint.matrix.map(f64::from));
        joints = joints.max(ours.w_axis.distance(theirs.w_axis));
        for axis in 0..3 {
            let (ours, theirs) = (ours.col(axis), theirs.col(axis));
            assert!(ours.distance(theirs) < 1e-4 * theirs.length().max(1.0));
        }
        // The parts below the parent say the same as the matrix.
        let above = joint.parent.map_or(DMat4::IDENTITY, |parent| {
            assert!(parent < index, "a joint comes after its parent");
            DMat4::from_cols_array(&posed.joints[parent].matrix.map(f64::from))
        });
        let [at, scale] =
            [joint.translation, joint.scale].map(|own| DVec3::from_array(own.map(f64::from)));
        let turn = DQuat::from_array(joint.rotation.map(f64::from));
        let whole = above * DMat4::from_scale_rotation_translation(scale, turn, at);
        assert!(whole.abs_diff_eq(ours, 2e-5), "{:?}", joint.name);
    }
    let (mut vertices, mut normals): (f64, f64) = (0.0, 0.0);
    let mut next = 0;
    for mesh in &posed.meshes {
        assert_eq!(mesh.first_vertex, next, "the runs lie end to end");
        next += mesh.vertex_count;
        let node = &file.list("nodes")[mesh.node];
        assert_eq!(whole(&node["mesh"]), mesh.mesh);
        let part = &file.list("meshes")[mesh.mesh]["primitives"][mesh.primitive];
        assert_eq!(
            part["material"].as_u64().map(|own| own as usize),
            mesh.material
        );
        let theirs = file.vertices(&worlds, mesh.node, part);
        assert_eq!(theirs.len(), mesh.vertex_count);
        for (index, [at, normal]) in theirs.into_iter().enumerate() {
            let ours = |list: &[[f32; 3]]| {
                DVec3::from_array(list[mesh.first_vertex + index].map(f64::from))
            };
            vertices = vertices.max(ours(&posed.positions).distance(at));
            let faces = ours(&posed.normals);
            assert!(faces.dot(normal) > 0.0, "a normal is turned over");
            normals = normals.max(faces.cross(normal).length());
        }
    }
    assert_eq!((next, next), (posed.positions.len(), posed.normals.len()));
    [joints, vertices, normals]
}

/// Compare every clip of the file at some samples and between them. Returns the largest that
/// sampling is off between them in each clip, joints and vertices, in metres.
fn holds(path: &Path) -> Vec<[f64; 2]> {
    let file = File::open(path);
    let model = Posable::open(path).expect("model");
    let rest = model.pose(None).expect("rest");
    assert_eq!(rest.moment, None);
    let [joints, vertices, normals] = apart(&file, &rest);
    assert!(joints < JOINT && vertices < VERTEX, "{joints} {vertices}");
    assert!(normals < 0.001, "{normals}");

    let mut clips = Vec::new();
    for clip in file.list("animations") {
        let mut largest = [0.0_f64; 2];
        let name = clip["name"].as_str().unwrap();
        let start = model.pose(Some((name, 0.0))).expect(name);
        let start = start.moment.unwrap();
        let last = start.samples - 1;
        let step = start.length / last as f32;
        for sample in [0, 1, last / 3, last / 2, last] {
            let posed = model.pose(Some((name, sample as f32 * step))).expect(name);
            let [joints, vertices, normals] = apart(&file, &posed);
            let told = format!("{name} at sample {sample}: {joints} {vertices} {normals}");
            assert!(
                joints < JOINT && vertices < VERTEX && normals < 0.001,
                "{told}"
            );
            let moment = posed.moment.unwrap();
            assert!(
                moment.joints_off < 1e-5 && moment.vertices_off < 5e-5,
                "{told}"
            );
        }
        for sample in [0, last / 3, last - 1] {
            let posed = model
                .pose(Some((name, (sample as f32 + 0.5) * step)))
                .expect(name);
            let [joints, vertices, _] = apart(&file, &posed);
            let moment = posed.moment.unwrap();
            assert_eq!(moment.between, [sample, sample + 1]);
            assert!((moment.along - 0.5).abs() < 1e-3, "{moment:?}");
            // It says itself how far sampling moved it.
            let [said_joints, said_vertices] =
                [moment.joints_off, moment.vertices_off].map(f64::from);
            assert!((said_joints - joints).abs() < JOINT, "{moment:?} {joints}");
            assert!(
                (said_vertices - vertices).abs() < VERTEX,
                "{moment:?} {vertices}"
            );
            largest = [largest[0].max(joints), largest[1].max(vertices)];
        }
        clips.push(largest);
    }
    clips
}

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

#[test]
fn the_people_stand_and_move_where_their_files_put_them() {
    for path in [
        "tools/thrum-cli/templates/3d/assets/person.glb",
        "tests/fixtures/people/mannequin.glb",
        "tests/fixtures/people/reacher.glb",
        "tests/fixtures/people/brawler/Brawler.glb",
    ] {
        for [joints, vertices] in holds(&repository(path)) {
            assert!(
                joints < 1e-4 && vertices < 1e-4,
                "{path}: {joints} {vertices}"
            );
        }
    }
}

/// Writes a small file by hand.
#[derive(Default)]
struct Maker {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Maker {
    fn put(&mut self, kind: u32, shape: &str, count: usize, bytes: &[u8]) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.views.push(json!({
            "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len(),
        }));
        self.bin.extend_from_slice(bytes);
        self.accessors.push(json!({
            "bufferView": self.views.len() - 1, "componentType": kind, "type": shape,
            "count": count,
        }));
        self.accessors.len() - 1
    }

    fn floats<const N: usize>(&mut self, shape: &str, values: &[[f32; N]]) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let index = self.put(5126, shape, values.len(), &bytes);
        let ends = |pick: fn(f32, f32) -> f32| {
            let ends: Vec<f32> = (0..N)
                .map(|part| values.iter().map(|value| value[part]).reduce(pick).unwrap())
                .collect();
            json!(ends)
        };
        self.accessors[index]["min"] = ends(f32::min);
        self.accessors[index]["max"] = ends(f32::max);
        index
    }

    /// A ribbon along +x with a double of each vertex in its middle and one that no triangle uses,
    /// bent by `slots` when there are some.
    fn ribbon(&mut self, at: [f32; 3], material: Option<usize>, slots: Option<[u8; 4]>) -> Value {
        let (mut places, mut normals, mut weights) = (Vec::new(), Vec::new(), Vec::new());
        for along in [0.0_f32, 0.5, 0.5, 1.0] {
            for side in [-0.1_f32, 0.1] {
                places.push([at[0] + along, at[1] + side, at[2]]);
                normals.push([0.6_f32, 0.0, 0.8]);
                // Whole steps of a byte, as exporters write them, that add up to one.
                let share = (along * 255.0) as u8;
                weights.push([255 - share, share, 0, 0]);
            }
        }
        places.push([3.0, 0.0, 0.0]);
        normals.push([0.0, 0.0, 1.0]);
        weights.push([255, 0, 0, 0]);
        let indices: Vec<u8> = [0_u16, 2, 1, 1, 2, 3, 4, 6, 5, 5, 6, 7]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut part = json!({
            "attributes": {
                "POSITION": self.floats("VEC3", &places),
                "NORMAL": self.floats("VEC3", &normals),
            },
            "indices": self.put(5123, "SCALAR", 12, &indices),
        });
        if let Some(slots) = slots {
            let slots = vec![slots; places.len()].into_flattened();
            let joints = self.put(5121, "VEC4", places.len(), &slots);
            let weights = self.put(5121, "VEC4", places.len(), weights.as_flattened());
            self.accessors[weights]["normalized"] = true.into();
            part["attributes"]["JOINTS_0"] = joints.into();
            part["attributes"]["WEIGHTS_0"] = weights.into();
        }
        if let Some(material) = material {
            part["material"] = material.into();
        }
        part
    }

    fn write(self, mut document: Value, path: &Path) {
        document["asset"] = json!({"version": "2.0"});
        document["bufferViews"] = self.views.into();
        document["accessors"] = self.accessors.into();
        document["buffers"] = json!([{"byteLength": self.bin.len()}]);
        let mut text = serde_json::to_vec(&document).unwrap();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut bin = self.bin;
        bin.resize(bin.len().next_multiple_of(4), 0);
        let word = |of: usize| u32::try_from(of).unwrap().to_le_bytes();
        let glb = [
            &b"glTF"[..],
            &word(2),
            &word(28 + text.len() + bin.len()),
            &word(text.len()),
            b"JSON",
            &text,
            &word(bin.len()),
            b"BIN\0",
            &bin,
        ];
        std::fs::write(path, glb.concat()).unwrap();
    }
}

const TURNED: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// An arm in centimetres under a turned armature: two skinned meshes on its bones, a hat that hangs
/// from the hand, and a mirrored half. One clip has cubic keys and begins at half a second, one has
/// steps. A mesh of points and a mesh outside the scene are there too.
fn arm(path: &Path) {
    let mut file = Maker::default();
    let body = file.ribbon([0.0; 3], Some(1), Some([0, 1, 0, 0]));
    let sleeve = [
        file.ribbon([0.0, 0.3, 0.1], None, Some([1, 0, 0, 0])),
        file.ribbon([0.5, 0.3, 0.1], Some(0), Some([0, 1, 0, 0])),
    ];
    let hat = file.ribbon([0.0, 0.0, 0.2], Some(0), None);
    let mut dots = file.ribbon([0.0; 3], None, None);
    dots["mode"] = 0.into();
    // The bones rest a metre apart along x, in a frame that is a quarter turn about x and a
    // hundredth in size.
    let bind = |along: f32| {
        let world = glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::splat(0.01),
            glam::Quat::from_xyzw(TURNED, 0.0, 0.0, TURNED),
            glam::Vec3::new(along, 0.0, 0.0),
        );
        world.inverse().to_cols_array()
    };
    let binds = file.floats("MAT4", &[bind(0.0), bind(1.0)]);
    // The sleeve was modelled about an origin of its own.
    let own = glam::Mat4::from_translation(glam::Vec3::new(0.2, 0.0, 0.5));
    let sleeve_binds = [bind(0.0), bind(1.0)]
        .map(|bind| (glam::Mat4::from_cols_array(&bind) * own).to_cols_array());
    let sleeve_binds = file.floats("MAT4", &sleeve_binds);
    let times = file.floats("SCALAR", &[[0.5], [1.0], [1.75]]);
    let turns = |by: f32| [0.0, 0.0, (by / 2.0).sin(), (by / 2.0).cos()];
    let cubic = file.floats(
        "VEC4",
        &[
            [0.0; 4],
            turns(0.0),
            [0.0, 0.0, 1.5, 0.2],
            [0.0, 0.1, 0.4, -0.3],
            turns(1.2),
            [0.0, 0.1, 0.4, -0.3],
            [0.0, 0.0, -0.8, 0.1],
            turns(-0.4),
            [0.0; 4],
        ],
    );
    let slides = file.floats(
        "VEC3",
        &[
            [0.0; 3],
            [100.0, 0.0, 0.0],
            [30.0, 10.0, 0.0],
            [0.0; 3],
            [120.0, 20.0, 5.0],
            [0.0, -40.0, 0.0],
            [10.0, 0.0, 0.0],
            [90.0, 0.0, 0.0],
            [0.0; 3],
        ],
    );
    let steps = file.floats("SCALAR", &[[0.0], [0.5], [1.0]]);
    let lifts = file.floats("VEC3", &[[0.0, 1.0, 0.0], [0.0, 1.5, 0.0], [0.0, 1.0, 0.0]]);
    let still = [0.0, 0.0, 0.0, 1.0];
    let swings = file.floats("VEC4", &[still, [0.0, TURNED, 0.0, TURNED], still]);
    let document = json!({
        "scene": 0,
        "scenes": [{"name": "it", "nodes": [2, 0, 4, 6]}],
        "materials": [{"name": "cloth"}, {"name": "skin"}],
        "nodes": [
            {"name": "body", "mesh": 0, "skin": 0, "translation": [7.0, 7.0, 7.0]},
            {"name": "hand", "translation": [100.0, 0.0, 0.0], "children": [5]},
            {"name": "armature", "scale": [0.01, 0.01, 0.01], "children": [3],
                "rotation": [TURNED, 0.0, 0.0, TURNED]},
            {"name": "shoulder", "children": [1]},
            {"name": "sleeve", "mesh": 1, "skin": 1},
            {"name": "hat", "mesh": 2, "translation": [0.0, 20.0, 0.0],
                "scale": [50.0, 100.0, 100.0]},
            {"name": "other side", "scale": [-1.0, 1.0, 1.0], "children": [7],
                "translation": [0.0, 0.0, -1.0]},
            {"name": "door", "translation": [0.0, 1.0, 0.0], "children": [8]},
            {"name": "panel", "mesh": 2, "rotation": [0.0, 0.0, TURNED, TURNED],
                "scale": [1.0, 2.0, 1.0]},
            {"name": "spare", "mesh": 2},
        ],
        "meshes": [
            {"name": "body", "primitives": [body]},
            {"primitives": [sleeve[0], dots, sleeve[1]]},
            {"name": "hat", "primitives": [hat]},
        ],
        "skins": [
            {"joints": [3, 1], "inverseBindMatrices": binds},
            {"joints": [3, 1], "inverseBindMatrices": sleeve_binds},
        ],
        "animations": [
            {"name": "bend",
                "samplers": [
                    {"input": times, "output": cubic, "interpolation": "CUBICSPLINE"},
                    {"input": times, "output": slides, "interpolation": "CUBICSPLINE"},
                ],
                "channels": [
                    {"sampler": 0, "target": {"node": 1, "path": "rotation"}},
                    {"sampler": 1, "target": {"node": 1, "path": "translation"}},
                ]},
            {"name": "open",
                "samplers": [
                    {"input": steps, "output": lifts, "interpolation": "STEP"},
                    {"input": steps, "output": swings},
                ],
                "channels": [
                    {"sampler": 1, "target": {"node": 7, "path": "rotation"}},
                    {"sampler": 1, "target": {"node": 3, "path": "rotation"}},
                    {"sampler": 0, "target": {"node": 7, "path": "translation"}},
                ]},
        ],
    });
    file.write(document, path);
}

#[test]
fn skins_that_share_bones_hung_and_mirrored_parts_and_cubic_keys_are_where_the_file_puts_them() {
    let root = Scratch::new("pose-arm");
    let path = root.join("arm.glb");
    arm(&path);
    let [cubic, steps] = holds(&path)[..] else {
        panic!("two clips")
    };
    // Straight lines between samples stay by a cubic curve to some millimetres, even here where it
    // runs at metres a second. A key that jumps half a metre becomes a slide over one sample.
    assert!(cubic[0] < 0.002 && cubic[1] < 0.005, "{cubic:?}");
    assert!((steps[0] - 0.25).abs() < 1e-4, "{steps:?}");

    let posed = pose(&path, Some(("bend", 0.25))).unwrap();
    let moment = posed.moment.as_ref().unwrap();
    // The file's first key lies at half a second, and the clip begins there.
    assert!((moment.time_in_file - 0.75).abs() < 1e-6 && (moment.length - 1.25).abs() < 1e-6);
    let runs: Vec<_> = posed
        .meshes
        .iter()
        .map(|mesh| (mesh.node, mesh.primitive, mesh.vertex_count, mesh.unused))
        .collect();
    assert_eq!(
        runs,
        [
            (0, 0, 9, 1),
            (4, 0, 9, 1),
            (4, 2, 9, 1),
            (5, 0, 9, 1),
            (8, 0, 9, 1)
        ]
    );
    assert_eq!(posed.meshes[0].material_name.as_deref(), Some("skin"));
    assert_eq!(posed.meshes[1].material, None);
    // Of nine vertices two are doubles and one is in no triangle.
    assert_eq!((posed.vertex_count, posed.cooked_vertices), (45, 30));
    let refused = posed.cook.refused.join("\n");
    assert!(
        refused.contains("primitive 1 of node 'sleeve'"),
        "{refused}"
    );
    assert!(
        refused.contains("Points") && refused.contains("'spare'"),
        "{refused}"
    );
    // What no triangle uses lies far off, and is not in the box.
    assert!(
        posed.bounds.max.iter().all(|end| *end < 2.5),
        "{:?}",
        posed.bounds
    );
}

#[test]
fn a_model_without_a_skin_or_a_clip_stands_in_the_order_of_its_file() {
    let root = Scratch::new("pose-crate");
    let path = root.join("crate.glb");
    let mut file = Maker::default();
    let side = file.ribbon([0.0; 3], None, None);
    let document = json!({
        "scenes": [{"nodes": [1]}],
        "meshes": [{"primitives": [side]}],
        "nodes": [{"mesh": 0, "translation": [0.0, 0.5, 0.0], "scale": [1.0, 1.0, -2.0]},
            {"children": [0]}],
    });
    file.write(document, &path);
    holds(&path);
    let posed = pose(&path, None).unwrap();
    assert_eq!((posed.joints.len(), posed.meshes.len()), (0, 1));
    assert_eq!(posed.cook, thrum_cook::pose::CookWords::default());

    let refused = pose(&path, Some(("Walk", 0.0))).unwrap_err();
    assert!(refused.to_string().contains("no clip 'Walk'"), "{refused}");
}

/// A clip that the cook leaves out is refused with the cook's reason, and the file is not said to
/// lack it.
#[test]
fn a_clip_that_is_left_out_is_refused_with_the_reason() {
    let root = Scratch::new("pose-left-out");
    let path = root.join("many.glb");
    let clip = |name: &str, node: usize, path: &str, sampler: [usize; 2]| {
        json!({"name": name, "samplers": [{"input": sampler[0], "output": sampler[1]}],
            "channels": [{"sampler": 0, "target": {"node": node, "path": path}}]})
    };
    // The mesh is node 0 and bends by the joints behind it.
    let write = |joints: usize, names: &[&str]| {
        let mut file = Maker::default();
        let mut part = file.ribbon([0.0; 3], None, Some([0, 1, 0, 0]));
        let lifts = [[0.0; 3]; 9];
        part["targets"] = json!([{"POSITION": file.floats("VEC3", &lifts)}]);
        let times = file.floats("SCALAR", &[[0.0], [1.0]]);
        let moves = file.floats("VEC3", &[[0.0; 3], [0.0, 1.0, 0.0]]);
        let shares = file.floats("SCALAR", &[[0.0], [1.0]]);
        let clips = names.iter().map(|name| match *name {
            "smile" => clip(name, 0, "weights", [times, shares]),
            _ => clip(name, 1, "translation", [times, moves]),
        });
        let animations: Vec<_> = clips.collect();
        let mut nodes = vec![json!({"mesh": 0, "skin": 0})];
        nodes.extend((1..=joints).map(|joint| json!({"name": format!("joint {joint}")})));
        let document = json!({
            "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
            "meshes": [{"primitives": [part]}],
            "skins": [{"joints": (1..=joints).collect::<Vec<_>>()}],
            "nodes": nodes,
            "animations": animations,
        });
        file.write(document, &path);
    };
    let refused = |asked: &str| pose(&path, Some((asked, 0.0))).unwrap_err().to_string();

    write(300, &["lift", "smile"]);
    let notes = pose(&path, None).unwrap().cook.notes;
    let limit = notes.iter().find(|note| note.contains("move 300 joints"));
    let limit = limit.expect("the cook says why it stands still");
    let told = refused("lift");
    assert!(told.contains("the file has a clip 'lift'"), "{told}");
    assert!(told.contains(&**limit) && !told.contains("smile"), "{told}");
    let told = refused("lfit");
    assert!(told.contains("no clip 'lfit'"), "{told}");
    assert!(
        told.contains(&**limit) && told.contains("lift, smile"),
        "{told}"
    );

    write(2, &["lift", "smile"]);
    let told = refused("smile");
    assert!(told.contains("the file has a clip 'smile'"), "{told}");
    assert!(
        told.contains("morph targets") && told.contains("The model has lift"),
        "{told}"
    );
    let told = refused("lfit");
    assert_eq!(told, "there is no clip 'lfit'. The model has lift");

    write(2, &["smile"]);
    let told = refused("smile");
    assert!(told.contains("the file has a clip 'smile'") && told.contains("morph targets"));
    // A file of clips for others to borrow draws nothing itself.
    let mut file = Maker::default();
    let times = file.floats("SCALAR", &[[0.0], [1.0]]);
    let moves = file.floats("VEC3", &[[0.0; 3], [0.0, 1.0, 0.0]]);
    let document = json!({
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "hips"}],
        "animations": [clip("lift", 0, "translation", [times, moves])],
    });
    file.write(document, &path);
    assert!(refused("lift").contains("it draws nothing"));
    write(2, &[]);
    let told = refused("lift");
    assert!(
        told.contains("no clip 'lift'. The file has none."),
        "{told}"
    );
}

/// What the numbers leave out of a file at rest is said beside them.
#[test]
fn a_shape_at_rest_and_a_vertex_at_no_number_are_noted() {
    let root = Scratch::new("pose-shape");
    let path = root.join("face.glb");
    let notes = |of_mesh: f32, of_node: Option<f32>, hole: bool| {
        let mut file = Maker::default();
        let mut part = file.ribbon([0.0; 3], None, None);
        part["targets"] = json!([{"POSITION": file.floats("VEC3", &[[0.0, 0.0, 1.0]; 9])}]);
        if hole {
            let mut places = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].repeat(3);
            places[1][1] = f32::NAN;
            part["attributes"]["POSITION"] = file.floats("VEC3", &places).into();
        }
        let mut node = json!({"mesh": 0, "name": "head"});
        if let Some(weight) = of_node {
            node["weights"] = json!([weight]);
        }
        let document = json!({
            "scenes": [{"nodes": [0]}],
            "meshes": [{"primitives": [part], "weights": [of_mesh]}],
            "nodes": [node],
        });
        file.write(document, &path);
        pose(&path, None).unwrap().cook.notes
    };
    for (mesh, node) in [(1.0, None), (0.0, Some(0.5))] {
        let told = notes(mesh, node, false).join("\n");
        assert!(told.contains("'head'") && told.contains("shape"), "{told}");
    }
    // A node's own weights stand in for those of the mesh.
    assert!(notes(0.0, None, false).is_empty() && notes(1.0, Some(0.0), false).is_empty());
    let told = notes(0.0, None, true).join("\n");
    assert!(told.contains("1 of its vertices"), "{told}");
}

#[test]
fn what_cannot_be_posed_is_refused_in_words() {
    let root = Scratch::new("pose-no-model");
    for (name, is) in [
        ("pic.png", "a picture"),
        ("walk.thanim", "a rig"),
        ("fall.thragdoll", "a ragdoll"),
        ("host.face.glb", "a face head"),
        ("notes.json", "of another kind"),
    ] {
        let path = root.join(name);
        std::fs::write(&path, b"whatever").unwrap();
        let refused = pose(&path, None).unwrap_err();
        let told = refused.to_string();
        assert!(
            told.contains(&format!("{name} is {is}")) && told.ends_with("*.gltf or *.glb"),
            "{told}"
        );
        assert!(!told.contains("*.png"), "{told}");
    }

    let person = repository("tools/thrum-cli/templates/3d/assets/person.glb");
    let refused = pose(&person, Some(("Wlak", 0.0))).unwrap_err();
    assert!(matches!(&refused, PoseError::NoClip { clips, .. } if clips.contains(&"Walk".into())));
    for time in [99.0, -0.1, f32::NAN] {
        let refused = pose(&person, Some(("Walk", time))).unwrap_err();
        assert!(matches!(refused, PoseError::NoMoment { length, .. } if length > 0.5));
    }
    // The end itself, as the tool prints it, is a moment.
    let walk = pose(&person, Some(("Walk", 0.0))).unwrap().moment.unwrap();
    let printed: f32 = format!("{:.3}", walk.length).parse().unwrap();
    let end = pose(&person, Some(("Walk", printed)))
        .unwrap()
        .moment
        .unwrap();
    assert!((end.time - walk.length).abs() < 0.001);
}
