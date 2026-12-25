//! Small glTF models written whole, with their own materials and images, for tests and pictures of
//! how a model draws.

use std::io::Cursor;
use std::path::Path;

use serde_json::{Value, json};

/// Builds one glTF model: textures, materials that use them, and flat parts that wear them.
///
/// Every part becomes a triangle primitive of one mesh, so cooked submeshes keep the order of the
/// parts. Images are PNG. A model of several nodes, which clips may move, has one mesh for each
/// node with parts.
#[derive(Default)]
pub struct ModelWriter {
    images: Vec<Vec<u8>>,
    /// The sampler of each texture, null for glTF's default one.
    samplers: Vec<Value>,
    materials: Vec<Value>,
    parts: Vec<(Part, Option<usize>)>,
    extensions: Vec<&'static str>,
    nodes: Vec<Node>,
    /// The node that each part hangs from.
    hung: Vec<usize>,
    skins: Vec<(usize, Vec<usize>, Weigh)>,
    clips: Vec<Clip>,
}

/// How much each vertex, by its position, follows the first four joints of its skin.
type Weigh = fn([f32; 3]) -> [f32; 4];

/// A named place in a model that parts hang from and clips move.
#[derive(Clone, Debug)]
pub struct Node {
    /// The name in the file.
    pub name: String,
    /// The node it hangs from, an earlier one.
    pub parent: Option<usize>,
    /// Where it is below its parent.
    pub at: [f32; 3],
    /// Its turn, as a quaternion in XYZW order.
    pub turn: [f32; 4],
    /// Its scale. A negative one mirrors.
    pub scale: [f32; 3],
}

impl Node {
    /// A node at the origin of the model or of its parent.
    #[must_use]
    pub fn new(name: &str, parent: Option<usize>, at: [f32; 3]) -> Self {
        Self {
            name: name.to_owned(),
            parent,
            at,
            turn: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        }
    }
}

/// One node's keys in a clip, one value for each time.
#[derive(Clone, Debug)]
pub enum Keys {
    /// Places below the parent.
    Move(Vec<[f32; 3]>),
    /// Turns as quaternions in XYZW order.
    Turn(Vec<[f32; 4]>),
    /// Scales.
    Stretch(Vec<[f32; 3]>),
}

struct Clip {
    name: String,
    tracks: Vec<(usize, Vec<f32>, Keys)>,
}

/// One part of a model: unshared vertices, normals facing out and counter-clockwise triangles.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) normals: Vec<[f32; 3]>,
    pub(crate) uvs: Vec<[f32; 2]>,
    /// `TEXCOORD_1`, or empty.
    second_uvs: Vec<[f32; 2]>,
    pub(crate) indices: Vec<u32>,
}

impl Part {
    /// A rectangle about `centre` spanned by the half extents `right` and `up`, facing
    /// `right` × `up`. The texture stands upright on it: U grows along `right` and V down.
    #[must_use]
    pub fn panel(centre: [f32; 3], right: [f32; 3], up: [f32; 3]) -> Self {
        let mut part = Self::default();
        part.add_panel(centre.into(), right.into(), up.into());
        part
    }

    /// The same rectangle laid with tiles, so many along `right` and `up`, each with corners of
    /// its own and the texture whole on it.
    #[must_use]
    pub fn tiles(centre: [f32; 3], right: [f32; 3], up: [f32; 3], counts: [u16; 2]) -> Self {
        let mut part = Self::default();
        let [across, along] = [(right, counts[0]), (up, counts[1])]
            .map(|(side, count)| glam::Vec3::from(side) / f32::from(count.max(1)));
        let place = |index: u16, count: u16| f32::from(index) * 2.0 + 1.0 - f32::from(count);
        for row in 0..counts[1] {
            for column in 0..counts[0] {
                let aside = across * place(column, counts[0]) + along * place(row, counts[1]);
                part.add_panel(glam::Vec3::from(centre) + aside, across, along);
            }
        }
        part
    }

    /// An upright box, its texture whole on each side.
    #[must_use]
    pub fn cuboid(centre: [f32; 3], half: [f32; 3]) -> Self {
        let mut part = Self::default();
        let [x, y, z] = glam::Mat3::from_diagonal(half.into())
            .to_cols_array_2d()
            .map(glam::Vec3::from);
        for (out, right, up) in [
            (z, x, y),
            (-z, -x, y),
            (x, -z, y),
            (-x, z, y),
            (y, x, -z),
            (-y, x, z),
        ] {
            part.add_panel(glam::Vec3::from(centre) + out, right, up);
        }
        part
    }

    /// The same surface facing the other way, as a mirrored part with its scale left on it does.
    #[must_use]
    pub fn inside_out(mut self) -> Self {
        for triangle in self.indices.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
        for normal in self.normals.as_flattened_mut() {
            *normal = -*normal;
        }
        self
    }

    /// An upright box without one of its sides, by its place in the order of its axes: `+z`, `-z`,
    /// `+x`, `-x`, `+y` and `-y`.
    #[must_use]
    pub fn without_side(mut self, side: usize) -> Self {
        let first = side * 6;
        if first + 6 <= self.indices.len() {
            self.indices.drain(first..first + 6);
        }
        self
    }

    /// Repeat the texture `times` across each side.
    #[must_use]
    pub fn tiled(mut self, times: f32) -> Self {
        for uv in self.uvs.as_flattened_mut() {
            *uv *= times;
        }
        self
    }

    /// Lay the texture on back to front, as a symmetric model reuses one half's texture.
    #[must_use]
    pub fn mirrored_texture(mut self) -> Self {
        for uv in &mut self.uvs {
            uv[0] = 1.0 - uv[0];
        }
        self
    }

    /// Give the part `TEXCOORD_1`, each coordinate made from the first set's.
    #[must_use]
    pub fn second_texture(mut self, place: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        self.second_uvs = self.uvs.iter().copied().map(place).collect();
        self
    }

    fn add_panel(&mut self, centre: glam::Vec3, right: glam::Vec3, up: glam::Vec3) {
        let base = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        let normal = right.cross(up).normalize_or(glam::Vec3::Z).to_array();
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            self.positions
                .push((centre + right * x + up * y).to_array());
            self.normals.push(normal);
            self.uvs.push([x * 0.5 + 0.5, 0.5 - y * 0.5]);
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
    }
}

impl ModelWriter {
    /// Add a `width`×`height` image from the code of each texel, X right and Y down, and return
    /// the texture index a material names.
    ///
    /// # Errors
    /// Encoding failure.
    pub fn texture(
        &mut self,
        width: u32,
        height: u32,
        texel: impl Fn(u32, u32) -> [u8; 4],
    ) -> std::io::Result<usize> {
        let image = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(texel(x, y)));
        let mut png = Cursor::new(Vec::new());
        image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(std::io::Error::other)?;
        Ok(self.encoded_texture(png.into_inner()))
    }

    /// Add an image file's bytes just as they are, readable or not, and return its texture index.
    pub fn encoded_texture(&mut self, image: Vec<u8>) -> usize {
        self.images.push(image);
        self.samplers.push(Value::Null);
        self.images.len() - 1
    }

    /// Sample `texture` through a glTF sampler written as JSON.
    ///
    /// # Errors
    /// `json` is not JSON.
    pub fn sampler(&mut self, texture: usize, json: &str) -> std::io::Result<()> {
        self.samplers[texture] = serde_json::from_str(json)?;
        Ok(())
    }

    /// Add a glTF material written as JSON, and return its index.
    ///
    /// # Errors
    /// `json` is not JSON.
    pub fn material(&mut self, json: &str) -> std::io::Result<usize> {
        self.materials.push(serde_json::from_str(json)?);
        Ok(self.materials.len() - 1)
    }

    /// Declare a glTF extension the materials use.
    pub fn extension(&mut self, name: &'static str) {
        self.extensions.push(name);
    }

    /// Add a part wearing `material`, or glTF's default material.
    pub fn part(&mut self, part: Part, material: Option<usize>) {
        self.parts.push((part, material));
        self.hung.push(self.nodes.len().saturating_sub(1));
    }

    /// Add a node and return its index. The parts added next hang from it.
    pub fn node(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// Bend the parts of `node` by up to four `joints` in the pose the nodes rest in: `weigh`
    /// gives how much a vertex at a position follows each.
    pub fn skin(&mut self, node: usize, joints: Vec<usize>, weigh: Weigh) {
        self.skins.push((node, joints, weigh));
    }

    /// Move `node` in the clip called `clip`: `keys` has one value for each of `times`, seconds.
    pub fn animate(&mut self, clip: &str, node: usize, times: &[f32], keys: Keys) {
        let index = self.clips.iter().position(|known| known.name == clip);
        let index = index.unwrap_or_else(|| {
            self.clips.push(Clip {
                name: clip.to_owned(),
                tracks: Vec::new(),
            });
            self.clips.len() - 1
        });
        self.clips[index].tracks.push((node, times.to_vec(), keys));
    }

    fn world(&self, node: usize) -> glam::Mat4 {
        let Node {
            parent,
            at,
            turn,
            scale,
            ..
        } = &self.nodes[node];
        let local = glam::Mat4::from_scale_rotation_translation(
            (*scale).into(),
            glam::Quat::from_array(*turn),
            (*at).into(),
        );
        parent.map_or(glam::Mat4::IDENTITY, |parent| self.world(parent)) * local
    }

    /// Put the primitives on the nodes that hold them, with their skins and clips.
    fn tree(&self, document: &mut Value, mut primitives: Vec<Value>, store: &mut Store) {
        let mut nodes = Vec::new();
        let mut meshes = Vec::new();
        for (index, node) in self.nodes.iter().enumerate() {
            let below: Vec<usize> = (0..self.nodes.len())
                .filter(|child| self.nodes[*child].parent == Some(index))
                .collect();
            let mut value = json!({
                "name": node.name, "translation": node.at, "rotation": node.turn,
                "scale": node.scale,
            });
            if !below.is_empty() {
                value["children"] = json!(below);
            }
            let skin = self
                .skins
                .iter()
                .position(|(skinned, ..)| *skinned == index);
            let mut held = Vec::new();
            for (part, primitive) in primitives.iter_mut().enumerate() {
                if self.hung[part] != index {
                    continue;
                }
                if let Some(skin) = skin {
                    let (_, joints, weigh) = &self.skins[skin];
                    let positions = &self.parts[part].0.positions;
                    let weights: Vec<[f32; 4]> = positions.iter().map(|at| weigh(*at)).collect();
                    let slots = [0_u8, 1, 2, 3].map(|slot| {
                        if usize::from(slot) < joints.len() {
                            slot
                        } else {
                            0
                        }
                    });
                    let slots = vec![slots; positions.len()];
                    primitive["attributes"]["JOINTS_0"] =
                        json!(store.accessor(&slots, 5121, "VEC4"));
                    primitive["attributes"]["WEIGHTS_0"] =
                        json!(store.accessor(&weights, 5126, "VEC4"));
                }
                held.push(primitive.take());
            }
            if !held.is_empty() {
                value["mesh"] = json!(meshes.len());
                meshes.push(json!({"primitives": held}));
            }
            if let Some(skin) = skin {
                value["skin"] = json!(skin);
            }
            nodes.push(value);
        }
        let roots: Vec<usize> = (0..self.nodes.len())
            .filter(|node| self.nodes[*node].parent.is_none())
            .collect();
        document["scenes"] = json!([{"nodes": roots}]);
        document["nodes"] = json!(nodes);
        document["meshes"] = json!(meshes);
        let skins: Vec<Value> = self
            .skins
            .iter()
            .map(|(node, joints, _)| {
                // The mesh is modelled where its node stands.
                let binds: Vec<[f32; 16]> = joints
                    .iter()
                    .map(|joint| self.world(*joint).inverse() * self.world(*node))
                    .map(|bind| bind.to_cols_array())
                    .collect();
                json!({
                    "joints": joints,
                    "inverseBindMatrices": store.accessor(&binds, 5126, "MAT4"),
                })
            })
            .collect();
        if !skins.is_empty() {
            document["skins"] = json!(skins);
        }
        let clips: Vec<Value> = self
            .clips
            .iter()
            .map(|clip| {
                let mut samplers = Vec::new();
                let mut channels = Vec::new();
                for (node, times, keys) in &clip.tracks {
                    let input = store.accessor(times, 5126, "SCALAR");
                    store.accessors[input]["min"] = json!([times.first()]);
                    store.accessors[input]["max"] = json!([times.last()]);
                    let (output, path) = match keys {
                        Keys::Move(keys) => (store.accessor(keys, 5126, "VEC3"), "translation"),
                        Keys::Turn(keys) => (store.accessor(keys, 5126, "VEC4"), "rotation"),
                        Keys::Stretch(keys) => (store.accessor(keys, 5126, "VEC3"), "scale"),
                    };
                    channels.push(json!({
                        "sampler": samplers.len(), "target": {"node": node, "path": path},
                    }));
                    samplers.push(json!({"input": input, "output": output}));
                }
                json!({"name": clip.name, "samplers": samplers, "channels": channels})
            })
            .collect();
        if !clips.is_empty() {
            document["animations"] = json!(clips);
        }
    }

    /// Write `path` as one self-contained `.glb`.
    ///
    /// # Errors
    /// I/O failure.
    pub fn write_glb(&self, path: &Path) -> std::io::Result<()> {
        let (mut document, mut bin) = self.document(None, false);
        bin.resize(bin.len().next_multiple_of(4), 0);
        document["buffers"] = json!([{"byteLength": bin.len()}]);
        let mut text = serde_json::to_vec(&document)?;
        text.resize(text.len().next_multiple_of(4), b' ');
        let length = |bytes: &[u8]| u32::try_from(bytes.len()).map_err(std::io::Error::other);
        let mut glb = Vec::new();
        let total = 12 + 8 + length(&text)? + 8 + length(&bin)?;
        for word in [0x4654_6c67, 2, total, length(&text)?, 0x4e4f_534a] {
            glb.extend_from_slice(&u32::to_le_bytes(word));
        }
        glb.extend_from_slice(&text);
        for word in [length(&bin)?, 0x004e_4942] {
            glb.extend_from_slice(&u32::to_le_bytes(word));
        }
        glb.extend_from_slice(&bin);
        crate::fs::write(path, glb)
    }

    /// Write `<name>.gltf` with its geometry in `<name>.bin` and each image in a file of its own,
    /// `<name> <index>.png`.
    ///
    /// # Errors
    /// I/O failure.
    pub fn write_gltf(&self, directory: &Path, name: &str) -> std::io::Result<()> {
        let (mut document, bin) = self.document(Some(name), false);
        document["buffers"] = json!([{"uri": format!("{name}.bin"), "byteLength": bin.len()}]);
        for (index, image) in self.images.iter().enumerate() {
            crate::fs::write(directory.join(format!("{name} {index}.png")), image)?;
        }
        crate::fs::write(directory.join(format!("{name}.bin")), bin)?;
        crate::fs::write(
            directory.join(format!("{name}.gltf")),
            serde_json::to_vec(&document)?,
        )
    }

    /// Write `<name>.face.gltf`, the same model skinned to one resting joint called `root`, with
    /// its buffer `<name>.bin` and images beside it.
    ///
    /// # Errors
    /// I/O failure.
    pub fn write_skinned(&self, directory: &Path, name: &str) -> std::io::Result<()> {
        let (mut document, bin) = self.document(Some(name), true);
        document["buffers"] = json!([{"uri": format!("{name}.bin"), "byteLength": bin.len()}]);
        for (index, image) in self.images.iter().enumerate() {
            crate::fs::write(directory.join(format!("{name} {index}.png")), image)?;
        }
        crate::fs::write(directory.join(format!("{name}.bin")), bin)?;
        crate::fs::write(
            directory.join(format!("{name}.face.gltf")),
            serde_json::to_vec(&document)?,
        )
    }

    /// The document without its buffer list, and the buffer: images are embedded unless `beside`
    /// names the files that hold them.
    fn document(&self, beside: Option<&str>, skinned: bool) -> (Value, Vec<u8>) {
        let mut store = Store::default();
        let images: Vec<Value> = self
            .images
            .iter()
            .enumerate()
            .map(|(index, image)| match beside {
                Some(name) => json!({"uri": format!("{name}%20{index}.png")}),
                None => json!({"bufferView": store.view(image), "mimeType": "image/png"}),
            })
            .collect();
        let mut samplers = Vec::new();
        let textures: Vec<Value> = self
            .samplers
            .iter()
            .enumerate()
            .map(|(index, sampler)| {
                let mut texture = json!({"source": index});
                if !sampler.is_null() {
                    texture["sampler"] = json!(samplers.len());
                    samplers.push(sampler.clone());
                }
                texture
            })
            .collect();
        let primitives: Vec<Value> = self
            .parts
            .iter()
            .map(|(part, material)| {
                let count = part.positions.len();
                let bounds = |pick: fn(f32, f32) -> f32| {
                    let start = part.positions.first().copied().unwrap_or_default();
                    part.positions.iter().fold(start, |a, b| {
                        std::array::from_fn(|axis| pick(a[axis], b[axis]))
                    })
                };
                let position = store.accessor(&part.positions, 5126, "VEC3");
                store.accessors[position]["min"] = json!(bounds(f32::min));
                store.accessors[position]["max"] = json!(bounds(f32::max));
                let mut primitive = json!({
                    "attributes": {
                        "POSITION": position,
                        "NORMAL": store.accessor(&part.normals, 5126, "VEC3"),
                        "TEXCOORD_0": store.accessor(&part.uvs, 5126, "VEC2"),
                    },
                    "indices": store.accessor(&part.indices, 5125, "SCALAR"),
                });
                if !part.second_uvs.is_empty() {
                    primitive["attributes"]["TEXCOORD_1"] =
                        json!(store.accessor(&part.second_uvs, 5126, "VEC2"));
                }
                if let Some(material) = material {
                    primitive["material"] = json!(material);
                }
                if skinned {
                    let still = store.accessor(&vec![[0.0_f32; 3]; count], 5126, "VEC3");
                    store.accessors[still]["min"] = json!([0.0, 0.0, 0.0]);
                    store.accessors[still]["max"] = json!([0.0, 0.0, 0.0]);
                    primitive["targets"] = json!([{"POSITION": still}]);
                    primitive["attributes"]["JOINTS_0"] =
                        json!(store.accessor(&vec![[0_u8; 4]; count], 5121, "VEC4"));
                    primitive["attributes"]["WEIGHTS_0"] =
                        json!(store.accessor(&vec![[1.0_f32, 0.0, 0.0, 0.0]; count], 5126, "VEC4"));
                }
                primitive
            })
            .collect();
        let mut document = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": if self.nodes.is_empty() { &primitives[..] } else { &[] }}],
        });
        if !self.nodes.is_empty() {
            self.tree(&mut document, primitives, &mut store);
        }
        if skinned {
            document["meshes"][0]["extras"] = json!({"targetNames": ["still"]});
            document["scenes"][0]["nodes"] = json!([0, 1]);
            document["nodes"] = json!([{"mesh": 0, "skin": 0}, {"name": "root"}]);
            // The bind matrix a `.thanim` rig with one resting joint cooks, down to the signs of its
            // zeros, so a clip of such a rig named `root` binds this skeleton.
            let bind = glam::Mat4::IDENTITY.inverse().to_cols_array();
            let bind = store.accessor(&[bind], 5126, "MAT4");
            document["skins"] = json!([{"joints": [1], "inverseBindMatrices": bind}]);
        }
        for (key, list) in [
            ("materials", &self.materials),
            ("images", &images),
            ("textures", &textures),
            ("samplers", &samplers),
        ] {
            if !list.is_empty() {
                document[key] = json!(list);
            }
        }
        if !self.extensions.is_empty() {
            document["extensionsUsed"] = json!(self.extensions);
        }
        document["accessors"] = json!(store.accessors);
        document["bufferViews"] = json!(store.views);
        (document, store.bin)
    }
}

/// The buffer under construction with the views and accessors into it.
#[derive(Default)]
struct Store {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Store {
    fn view(&mut self, bytes: &[u8]) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.views
            .push(json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len()}));
        self.bin.extend_from_slice(bytes);
        self.views.len() - 1
    }

    fn accessor<T: bytemuck::Pod>(&mut self, values: &[T], component: u32, kind: &str) -> usize {
        let view = self.view(bytemuck::cast_slice(values));
        self.accessors.push(json!({
            "bufferView": view, "componentType": component, "count": values.len(), "type": kind,
        }));
        self.accessors.len() - 1
    }
}

/// A linear tangent-space normal as glTF stores it: `right` along U and `up` against V.
#[must_use]
pub fn normal_texel(right: f32, up: f32) -> [u8; 4] {
    let unit = glam::vec3(right, up, 1.0).normalize();
    let [x, y, z] = unit
        .to_array()
        .map(|value| super::unit_byte((value * 127.0 + 128.0) / 255.0));
    [x, y, z, 255]
}

/// Write `path` as a stand of samples that shows each part of a glTF material at a glance.
///
/// From left to right, facing +Z: painted boards, embossed domes whose relief rises towards the
/// viewer, a gold plate that turns from rough to polished, a lit sign and a leaf cut out of its
/// card. A plain slab with no material of its own carries them.
///
/// # Errors
/// I/O or encoding failure.
pub fn write_material_samples(path: &Path) -> std::io::Result<()> {
    let mut model = ModelWriter::default();
    let boards = model.texture(64, 64, |x, y| {
        let gap = x % 16 == 0;
        let grain = u8::try_from((x * 7 + y / 4 * 13) % 24).unwrap_or(0);
        if gap {
            [40, 26, 18, 255]
        } else {
            [150 + grain, 92 + grain, 52, 255]
        }
    })?;
    let domes = model.texture(128, 128, |x, y| {
        let local = |value: u32| ((value % 64) as f32 + 0.5) / 32.0 - 1.0;
        let (right, down) = (local(x), local(y));
        let radius = right.hypot(down);
        if radius < 0.8 {
            let height = (1.0 - radius * radius).sqrt();
            normal_texel(right / height, -down / height)
        } else {
            normal_texel(0.0, 0.0)
        }
    })?;
    let hollows = model.texture(128, 128, |x, y| {
        let local = |value: u32| ((value % 64) as f32 + 0.5) / 32.0 - 1.0;
        let edge = (local(x).hypot(local(y)) - 0.8).abs();
        [super::unit_byte(0.35 + edge * 3.0), 0, 0, 255]
    })?;
    let polish = model.texture(64, 64, |x, _| {
        let rough = u8::try_from(250 - x * 3).unwrap_or(0);
        [0, rough, 255, 255]
    })?;
    let sign = model.texture(64, 64, |x, y| {
        let ring = ((x as f32 - 31.5).hypot(y as f32 - 31.5) - 20.0).abs() < 4.0;
        if ring {
            [255, 150, 40, 255]
        } else {
            [6, 6, 10, 255]
        }
    })?;
    let leaf = model.texture(128, 128, |x, y| {
        let (u, v) = ((x as f32 + 0.5) / 64.0 - 1.0, (y as f32 + 0.5) / 64.0 - 1.0);
        let inside = u.abs() < 0.62 * (1.0 - v * v) && v.abs() < 0.95;
        let vein = u.abs() < 0.03 || ((v + u.abs()) * 9.0).rem_euclid(2.0) < 0.2;
        match (inside, vein) {
            (false, _) => [0, 0, 0, 0],
            (true, true) => [140, 170, 80, 255],
            (true, false) => [54, 110, 34, 255],
        }
    })?;
    let materials = [
        format!(
            r#"{{"name":"boards","pbrMetallicRoughness":{{"baseColorTexture":{{"index":{boards}}},"metallicFactor":0,"roughnessFactor":0.8}}}}"#
        ),
        format!(
            r#"{{"name":"domes","pbrMetallicRoughness":{{"baseColorFactor":[0.55,0.52,0.48,1],"metallicFactor":0,"roughnessFactor":0.6}},"normalTexture":{{"index":{domes}}},"occlusionTexture":{{"index":{hollows},"strength":0.8}}}}"#
        ),
        format!(
            r#"{{"name":"gold","pbrMetallicRoughness":{{"baseColorFactor":[1.0,0.77,0.34,1],"metallicRoughnessTexture":{{"index":{polish}}}}}}}"#
        ),
        format!(
            r#"{{"name":"sign","pbrMetallicRoughness":{{"baseColorFactor":[0.02,0.02,0.03,1],"metallicFactor":0,"roughnessFactor":0.4}},"emissiveFactor":[1,1,1],"emissiveTexture":{{"index":{sign}}}}}"#
        ),
        format!(
            r#"{{"name":"leaf","pbrMetallicRoughness":{{"baseColorTexture":{{"index":{leaf}}},"metallicFactor":0,"roughnessFactor":0.7}},"alphaMode":"MASK","alphaCutoff":0.5,"doubleSided":true}}"#
        ),
    ];
    model.part(Part::cuboid([0.0, 0.1, 0.0], [2.9, 0.1, 0.5]), None);
    for (index, material) in materials.iter().enumerate() {
        let material = model.material(material)?;
        let x = index as f32 * 1.1 - 2.2;
        if index == 4 {
            model.part(
                Part::panel([x, 0.75, 0.25], [0.45, 0.0, 0.15], [0.0, 0.5, 0.0]),
                Some(material),
            );
        } else {
            model.part(
                Part::cuboid([x, 0.7, 0.0], [0.5, 0.5, 0.08]),
                Some(material),
            );
        }
    }
    model.write_glb(path)
}
