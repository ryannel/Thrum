//! Small levels written whole, as a modelling program exports them, for tests.

use serde_json::{Value, json};

use super::model::Part;

/// A level of upright boxes and gateways. `meshes` names each mesh with its parts, and `nodes` are
/// glTF's own, of which every one that hangs under no other is in the scene. `rest` is merged into
/// the document: its lamps, cameras and materials.
///
/// # Panics
/// `nodes` is no list, or `rest` no object.
#[must_use]
pub fn level_glb(meshes: &[(&str, Vec<Part>)], nodes: &Value, rest: &Value) -> Vec<u8> {
    let mut bin = Vec::new();
    let (mut views, mut accessors, mut written) = (Vec::new(), Vec::new(), Vec::new());
    let mut accessor = |bytes: &[u8], count: usize, kind: &str, component: u32, ends: Value| {
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
        bin.extend_from_slice(bytes);
        let mut own = json!({
            "bufferView": views.len() - 1, "componentType": component, "count": count, "type": kind
        });
        if let (Some(own), Value::Object(ends)) = (own.as_object_mut(), ends) {
            own.extend(ends);
        }
        accessors.push(own);
        accessors.len() - 1
    };
    for (name, parts) in meshes {
        let primitives: Vec<_> = parts
            .iter()
            .map(|part| {
                let end = |pick: fn(f32, f32) -> f32| {
                    let start = part.positions[0];
                    part.positions.iter().fold(start, |held, at| {
                        std::array::from_fn(|axis| pick(held[axis], at[axis]))
                    })
                };
                let count = part.positions.len();
                let ends = json!({"min": end(f32::min), "max": end(f32::max)});
                let places = bytemuck::cast_slice(&part.positions);
                let normals = bytemuck::cast_slice(&part.normals);
                let indices = bytemuck::cast_slice(&part.indices);
                json!({
                    "attributes": {
                        "POSITION": accessor(places, count, "VEC3", 5126, ends),
                        "NORMAL": accessor(normals, count, "VEC3", 5126, json!({})),
                    },
                    "indices": accessor(indices, part.indices.len(), "SCALAR", 5125, json!({})),
                })
            })
            .collect();
        written.push(json!({"name": name, "primitives": primitives}));
    }
    let hung: std::collections::BTreeSet<_> = nodes
        .as_array()
        .expect("a list of nodes")
        .iter()
        .flat_map(|node| node["children"].as_array().cloned().unwrap_or_default())
        .filter_map(|child| child.as_u64())
        .collect();
    let count = nodes.as_array().map_or(0, Vec::len) as u64;
    let roots: Vec<_> = (0..count).filter(|node| !hung.contains(node)).collect();
    let mut document = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": roots}],
        "nodes": nodes,
        "meshes": written,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    if written.is_empty() {
        for key in ["meshes", "accessors", "bufferViews", "buffers"] {
            document.as_object_mut().expect("an object").remove(key);
        }
    }
    let own = document.as_object_mut().expect("an object");
    own.extend(rest.as_object().expect("an object").clone());
    glb(&document, &bin)
}

pub(crate) fn glb(document: &Value, bin: &[u8]) -> Vec<u8> {
    let mut text = document.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let word = |value: usize| u32::try_from(value).expect("a small file").to_le_bytes();
    let whole = 28 + text.len() + bin.len();
    let mut out = Vec::with_capacity(whole);
    out.extend(b"glTF");
    out.extend(word(2));
    out.extend(word(whole));
    out.extend(word(text.len()));
    out.extend(b"JSON");
    out.extend(text);
    out.extend(word(bin.len()));
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}
