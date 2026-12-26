//! glTF to meshlet mesh product.
//!
//! The default scene is flattened into one static mesh in glTF's metres, Y-up, right-handed frame
//! (which is Thrum's C01 convention, so no conversion is needed). Each triangle primitive becomes a
//! submesh. A node whose world transform mirrors (negative determinant) reverses its triangles'
//! winding, so the importer swaps two corners of each triangle to keep them counter-clockwise from
//! the front, and keeps normals on the same side. Vertices are welded, then each submesh is vertex-cache and overdraw optimized,
//! vertex fetch is reordered, and meshoptimizer splits it into meshlets with culling bounds. The
//! portable index buffer is emitted in meshlet order. The model's own materials travel in the same
//! product, one for each submesh ([`crate::material`]), with their texture coordinates when they use
//! another set than `TEXCOORD_0`, which textures a caller names always keep.

use std::path::{Path, PathBuf};

use glam::{Mat3, Mat4, Vec3};
use thrum_asset::ModelMaterials;
use thrum_asset::layout::{
    MESH_MAGIC, MeshMeta, Meshlet, MeshletBounds, Submesh, VertexAttributes, mesh_tag,
};

use crate::CookError;
use crate::inspect::{
    Bounds3, InspectError, MaterialSummary, MeshInspection, MissingInput, from_the_top,
    game_assets, shared_folder,
};
use crate::material::Model;
use crate::solid::Role;
use crate::weld::{Became, Run};
use crate::write::ContainerWriter;

/// Meshlet vertex limit; 64 suits mesh-shader hardware and compute-expanded portable culling.
pub(crate) const MESHLET_VERTICES: usize = 64;
/// Meshlet triangle limit; a multiple of four as meshoptimizer requires.
pub(crate) const MESHLET_TRIANGLES: usize = 124;
pub(crate) const CONE_WEIGHT: f32 = 0.25;
const OVERDRAW_THRESHOLD: f32 = 1.05;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    /// The first set, for the textures a caller names.
    uv: [f32; 2],
    /// The set the primitive's own material asks for.
    pub(crate) material_uv: [f32; 2],
}

/// One triangle primitive as the file has it, with every attribute the cook needs.
pub(crate) struct Part {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) normals: Vec<[f32; 3]>,
    /// The first set, for the textures a caller names.
    pub(crate) uvs: Vec<[f32; 2]>,
    /// The set its own material asks for.
    pub(crate) material_uvs: Vec<[f32; 2]>,
    pub(crate) indices: Vec<u32>,
    /// Table index of the material it wears.
    pub(crate) material: u32,
}

impl Part {
    /// Read a primitive, or `None` when it has no triangle. Corners short of one are left out.
    pub(crate) fn read(
        primitive: &gltf::Primitive<'_>,
        buffers: &[gltf::buffer::Data],
        model: &Model,
    ) -> Result<Option<Self>, CookError> {
        let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| &data.0[..]));
        let Some(positions) = reader.read_positions() else {
            return Ok(None);
        };
        let positions: Vec<[f32; 3]> = positions.collect();
        let mut indices: Vec<u32> = match reader.read_indices() {
            Some(indices) => indices.into_u32().collect(),
            None => (0..u32::try_from(positions.len()).unwrap_or(u32::MAX)).collect(),
        };
        indices.truncate(indices.len() / 3 * 3);
        if indices.is_empty() {
            return Ok(None);
        }
        if indices
            .iter()
            .any(|&index| index as usize >= positions.len())
        {
            return Err(CookError::Source("glTF index out of range".into()));
        }
        let mut normals: Vec<[f32; 3]> = match reader.read_normals() {
            Some(normals) => normals.collect(),
            None => smooth_normals(&positions, &indices),
        };
        normals.resize(positions.len(), [0.0, 1.0, 0.0]);
        let (material, uv_set) = model.slot(&primitive.material());
        let read_uvs = |set| {
            let mut uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(set)
                .map_or_else(Vec::new, |uv| uv.into_f32().collect());
            uvs.resize(positions.len(), [0.0; 2]);
            uvs
        };
        let uvs = read_uvs(0);
        let material_uvs = if uv_set == 0 {
            uvs.clone()
        } else {
            read_uvs(uv_set)
        };
        Ok(Some(Self {
            positions,
            normals,
            uvs,
            material_uvs,
            indices,
            material,
        }))
    }
}

impl Part {
    /// Its triangles where `place` puts each vertex, for an object with this part in what is drawn,
    /// this node and these axes.
    fn placed<'m>(
        self,
        place: impl Fn(usize) -> &'m Matrix,
        primitive: &gltf::Primitive<'_>,
        (role, node, axes): (Role, usize, Mat4),
    ) -> Primitive {
        let mut indices = self.indices;
        for triangle in indices.as_chunks_mut::<3>().0 {
            if determinant(place(triangle[0] as usize)) < 0.0 {
                // glTF: a negative determinant makes the primitive's front faces clockwise.
                triangle.swap(1, 2);
            }
        }
        let vertices = (0..self.positions.len())
            .map(|index| Vertex {
                position: transform_point(place(index), self.positions[index]),
                normal: transform_normal(place(index), self.normals[index]),
                uv: self.uvs[index],
                material_uv: self.material_uvs[index],
            })
            .collect();
        Primitive {
            vertices,
            indices,
            material: self.material,
            node,
            index: primitive.index(),
            own_normals: primitive.get(&gltf::Semantic::Normals).is_some(),
            role,
            axes,
        }
    }
}

/// One triangle primitive in the scene's frame, and the table index of the material it wears.
pub(crate) struct Primitive {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) material: u32,
    /// The node that draws it.
    pub(crate) node: usize,
    /// Its index in the node's mesh.
    pub(crate) index: usize,
    /// Whether the file has its normals, which are worked out from the triangles otherwise.
    pub(crate) own_normals: bool,
    /// Its object's part in what is drawn and what is solid.
    pub(crate) role: Role,
    /// Its object's own axes.
    pub(crate) axes: Mat4,
}

/// Every triangle primitive that the default scene draws, as the model stands at rest. What is there
/// only to be solid is left out.
pub(crate) fn primitives(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    model: &Model,
) -> Result<Vec<Primitive>, CookError> {
    let mut all = everything(document, buffers, model)?;
    all.retain(|primitive| primitive.role.drawn());
    Ok(all)
}

/// Every triangle primitive of the default scene, as the model stands at rest.
pub(crate) fn everything(
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    model: &Model,
) -> Result<Vec<Primitive>, CookError> {
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    let mut primitives = Vec::new();
    for node in scene.iter().flat_map(gltf::Scene::nodes) {
        gather(document, &node, IDENTITY, buffers, model, &mut primitives)?;
    }
    Ok(primitives)
}

/// The triangle primitives of one mesh of a file, as `world` places them.
pub(crate) fn of_mesh(
    mesh: &gltf::Mesh<'_>,
    world: Mat4,
    buffers: &[gltf::buffer::Data],
    model: &Model,
    role: Role,
) -> Result<Vec<Primitive>, CookError> {
    let by = world.to_cols_array_2d();
    let mut out = Vec::new();
    for primitive in mesh.primitives() {
        if primitive.mode() != gltf::mesh::Mode::Triangles {
            continue;
        }
        let Some(part) = Part::read(&primitive, buffers, model)? else {
            continue;
        };
        out.push(part.placed(|_| &by, &primitive, (role, usize::MAX, world)));
    }
    Ok(out)
}

/// Cook a glTF or GLB file into a meshlet mesh container.
pub(crate) fn cook(path: &Path, model: &Model) -> Result<Vec<u8>, CookError> {
    Ok(cook_told(path, model)?.0)
}

/// The same, with the vertex of the mesh that each of the file's became.
pub(crate) fn cook_told(
    path: &Path,
    model: &Model,
) -> Result<(Vec<u8>, Became<Vertex>), CookError> {
    let (document, buffers) = open(path)?;
    let primitives = primitives(&document, &buffers, model)?;
    if primitives.is_empty() {
        return Err(CookError::Source(format!(
            "{}: no triangle primitives",
            path.display()
        )));
    }
    build(primitives, model)
}

/// The names of a model's parts, in the order a cook writes them.
pub(crate) fn names(path: &Path) -> Result<Vec<crate::PartName>, CookError> {
    fn walk(node: &gltf::Node<'_>, out: &mut Vec<crate::PartName>) {
        let owned = |name: Option<&str>| name.map(str::to_owned);
        let (role, _) = crate::solid::role(node);
        if role == Role::Out {
            return;
        }
        if let Some(mesh) = node.mesh()
            && role.drawn()
        {
            out.extend(
                mesh.primitives()
                    .filter(is_part)
                    .map(|part| crate::PartName {
                        node: owned(node.name()),
                        mesh: owned(mesh.name()),
                        material: owned(part.material().name()),
                    }),
            );
        }
        for child in node.children() {
            walk(&child, out);
        }
    }
    let document = crate::document::open(path)?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    let mut out = Vec::new();
    for node in scene.iter().flat_map(gltf::Scene::nodes) {
        walk(&node, &mut out);
    }
    Ok(out)
}

/// Whether a cook makes a part of a primitive, as [`Part::read`] finds it.
fn is_part(primitive: &gltf::Primitive<'_>) -> bool {
    let positions = primitive.get(&gltf::Semantic::Positions);
    primitive.mode() == gltf::mesh::Mode::Triangles
        && positions.is_some_and(|positions| {
            let corners = primitive
                .indices()
                .map_or(positions.count(), |list| list.count());
            corners >= 3
        })
}

/// The corners of the box a model fills at rest, and the length of each of its clips.
pub(crate) struct Measure {
    pub(crate) low: [f32; 3],
    pub(crate) high: [f32; 3],
    pub(crate) seconds: Vec<f32>,
}

pub(crate) fn measure(path: &Path, model: &Model) -> Result<Measure, CookError> {
    let (document, buffers) = open(path)?;
    let primitives = primitives(&document, &buffers, model)?;
    let corners = primitives.iter().flat_map(|part| {
        part.indices
            .iter()
            .map(|&index| Vec3::from(part.vertices[index as usize].position))
    });
    let (low, high) = corners.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    if !low.is_finite() || !high.is_finite() {
        if document.animations().len() > 0 {
            return Err(CookError::Unreadable {
                reason: "it holds motion and nothing to draw".into(),
                remedy: "Name it under `motion` in the `.figure.ron` of each character that moves by \
                         it, or take it out of `assets/`",
            });
        }
        let reason = if primitives.iter().any(|part| !part.indices.is_empty()) {
            "a corner of it lies endlessly far away; move or delete that vertex"
        } else {
            "no triangle primitives"
        };
        return Err(CookError::Source(reason.into()));
    }
    Ok(Measure {
        low: low.to_array(),
        high: high.to_array(),
        seconds: crate::rig::seconds(&document, &buffers, model)?,
    })
}

/// A glTF file and its buffers.
pub(crate) fn open(path: &Path) -> Result<(gltf::Gltf, Vec<gltf::buffer::Data>), CookError> {
    let import = |source: gltf::Error| CookError::MeshImport {
        path: Some(path.into()),
        source,
    };
    let document = crate::document::open(path)?;
    let buffers =
        crate::document::buffers(&document, document.blob.clone(), path).map_err(import)?;
    Ok((document, buffers))
}

/// A model that was opened to be reported on, where it lies.
pub(crate) struct Read {
    pub(crate) path: PathBuf,
    /// The folder it is read from, as a game's `assets` is.
    pub(crate) root: PathBuf,
    pub(crate) document: gltf::Gltf,
    pub(crate) buffers: Vec<gltf::buffer::Data>,
    pub(crate) model: Model,
    /// The pictures that it names and that are not there.
    pub(crate) pictures_missing: Vec<MissingInput>,
}

/// Open the model at `path` without writing any files.
pub(crate) fn read(path: &Path) -> Result<Read, InspectError> {
    let path = from_the_top(path).map_err(|source| InspectError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let invalid = |reason: String| InspectError::InvalidSource {
        path: path.clone(),
        reason,
    };
    let document = crate::document::open(&path).map_err(|error| invalid(error.to_string()))?;

    let folder = path.parent().unwrap_or(Path::new(""));
    let missing = |kind: &str, uris: Vec<&str>| {
        let mut missing = Vec::new();
        for uri in uris.into_iter().filter(|uri| !uri.starts_with("data:")) {
            // One that lies outside the source tree is there, and is told when the model is read.
            let beside = crate::material::beside(folder, uri);
            let entry = MissingInput {
                kind: kind.into(),
                path: uri.to_owned(),
            };
            if beside.is_some_and(|file| !file.is_file()) && !missing.contains(&entry) {
                missing.push(entry);
            }
        }
        missing
    };
    let buffers = document
        .buffers()
        .filter_map(|buffer| match buffer.source() {
            gltf::buffer::Source::Uri(uri) => Some(uri),
            gltf::buffer::Source::Bin => None,
        });
    let mut buffers_missing = missing("buffer", buffers.collect());
    let pictures = document.images().filter_map(|image| match image.source() {
        gltf::image::Source::Uri { uri, .. } => Some(uri),
        gltf::image::Source::View { .. } => None,
    });
    let pictures_missing = missing("texture", pictures.collect());
    if !buffers_missing.is_empty() {
        buffers_missing.extend(pictures_missing);
        return Err(InspectError::MissingInputs {
            path,
            missing: buffers_missing,
        });
    }

    let buffers = crate::document::buffers(&document, document.blob.clone(), &path)
        .map_err(|error| invalid(error.to_string()))?;
    let bytes = crate::fs::read(&path).map_err(|error| invalid(error.to_string()))?;
    // A game reads what lies in its `assets`. Outside one, whatever the model names is read.
    let game = game_assets(&path);
    let within = game.unwrap_or(Path::new(""));
    let model = Model::read(within, path.strip_prefix(within).unwrap_or(&path), &bytes)
        .map_err(|error| invalid(error.to_string()))?;
    let root = game.map_or_else(|| shared_folder(&path, &model.files()), Path::to_owned);
    Ok(Read {
        path,
        root,
        document,
        buffers,
        model,
        pictures_missing,
    })
}

/// Inspect a glTF or GLB static model without writing any files.
pub(crate) fn inspect(path: &Path) -> Result<MeshInspection, InspectError> {
    let Read {
        path,
        root,
        document,
        buffers,
        model,
        pictures_missing,
    } = read(path)?;
    if !pictures_missing.is_empty() {
        return Err(InspectError::MissingInputs {
            path,
            missing: pictures_missing,
        });
    }
    let invalid = |reason: String| InspectError::InvalidSource {
        path: path.clone(),
        reason,
    };

    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    let mut node_count = 0usize;
    let mut mesh_count = 0usize;
    for node in scene.iter().flat_map(gltf::Scene::nodes) {
        count_nodes(&node, &mut node_count, &mut mesh_count);
    }
    let primitives =
        primitives(&document, &buffers, &model).map_err(|error| invalid(error.to_string()))?;

    if primitives.is_empty() {
        return Err(invalid("no triangle primitives".into()));
    }

    let primitive_count = primitives.len();
    let vertex_count: usize = primitives.iter().map(|part| part.vertices.len()).sum();
    let triangle_count: usize = primitives.iter().map(|part| part.indices.len() / 3).sum();
    let bounds = Bounds3::from_points(
        primitives
            .iter()
            .flat_map(|part| part.vertices.iter().map(|v| v.position)),
    )
    .ok_or_else(|| invalid("mesh has no vertices".into()))?;

    let materials: Vec<MaterialSummary> = document
        .materials()
        .enumerate()
        .map(|(index, material)| {
            let name = material
                .name()
                .map_or_else(|| format!("material_{index}"), ToOwned::to_owned);
            let mut textures = Vec::new();
            let mut record_texture = |texture: gltf::Texture<'_>| {
                let label = match texture.source().source() {
                    gltf::image::Source::Uri { uri, .. } => uri.to_owned(),
                    gltf::image::Source::View { .. } => "embedded".to_owned(),
                };
                if !textures.contains(&label) {
                    textures.push(label);
                }
            };
            let pbr = material.pbr_metallic_roughness();
            if let Some(info) = pbr.base_color_texture() {
                record_texture(info.texture());
            }
            if let Some(info) = pbr.metallic_roughness_texture() {
                record_texture(info.texture());
            }
            if let Some(info) = material.normal_texture() {
                record_texture(info.texture());
            }
            if let Some(info) = material.occlusion_texture() {
                record_texture(info.texture());
            }
            if let Some(info) = material.emissive_texture() {
                record_texture(info.texture());
            }
            MaterialSummary {
                index,
                name,
                textures,
            }
        })
        .collect();

    Ok(MeshInspection {
        node_count,
        mesh_count,
        primitive_count,
        vertex_count,
        triangle_count,
        bounds,
        material_count: materials.len(),
        materials,
        notes: model.notes,
        model: crate::appraise(&root, &path).map_err(|error| invalid(error.to_string()))?,
    })
}

fn count_nodes(node: &gltf::Node<'_>, nodes: &mut usize, meshes: &mut usize) {
    *nodes += 1;
    if node.mesh().is_some() {
        *meshes += 1;
    }
    for child in node.children() {
        count_nodes(&child, nodes, meshes);
    }
}

type Matrix = [[f32; 4]; 4];
const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|column| {
        std::array::from_fn(|row| (0..4).map(|k| a[k][row] * b[column][k]).sum())
    })
}

fn transform_point(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row])
}

/// Determinant of the upper 3×3: negative when the transform mirrors.
fn determinant(m: &Matrix) -> f32 {
    let c = |r: usize, k: usize| m[k][r];
    c(0, 0) * (c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1))
        - c(0, 1) * (c(1, 0) * c(2, 2) - c(1, 2) * c(2, 0))
        + c(0, 2) * (c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0))
}

fn transform_normal(m: &Matrix, n: [f32; 3]) -> [f32; 3] {
    let by = normal_matrix(Mat3::from_mat4(Mat4::from_cols_array_2d(m)));
    normalize((by * Vec3::from(n)).to_array())
}

/// What turns normals while `m` moves their surface: the inverse-transpose times the
/// determinant's size. The sign is kept out, since a mirroring transform would otherwise turn
/// every normal inward. The scale is left to a later normalization.
pub(crate) fn normal_matrix(m: Mat3) -> Mat3 {
    let side = if m.determinant() < 0.0 { -1.0 } else { 1.0 };
    let cofactor = Mat3::from_cols(
        m.y_axis.cross(m.z_axis),
        m.z_axis.cross(m.x_axis),
        m.x_axis.cross(m.y_axis),
    );
    cofactor * side
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 1e-20 {
        v.map(|x| x / length)
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn gather(
    document: &gltf::Gltf,
    node: &gltf::Node<'_>,
    parent: Matrix,
    buffers: &[gltf::buffer::Data],
    model: &Model,
    out: &mut Vec<Primitive>,
) -> Result<(), CookError> {
    let world = multiply(&parent, &node.transform().matrix());
    let (role, _) = crate::solid::role(node);
    if role == Role::Out {
        return Ok(());
    }
    if let Some(mesh) = node.mesh() {
        for primitive in mesh
            .primitives()
            .filter(|p| p.mode() == gltf::mesh::Mode::Triangles)
        {
            let Some(part) = Part::read(&primitive, buffers, model)? else {
                continue;
            };
            let count = part.positions.len();
            // A skinned mesh stands where its joints rest, wherever its own node is.
            let bent = crate::rig::at_rest(document, node, &primitive, buffers, count)?;
            let bent: Option<Vec<Matrix>> =
                bent.map(|by| by.iter().map(Mat4::to_cols_array_2d).collect());
            let place = |vertex: usize| bent.as_ref().map_or(&world, |by| &by[vertex]);
            let axes = Mat4::from_cols_array_2d(&world);
            out.push(part.placed(place, &primitive, (role, node.index(), axes)));
        }
    }
    for child in node.children() {
        gather(document, &child, world, buffers, model, out)?;
    }
    Ok(())
}

pub(crate) fn smooth_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut normals = vec![[0.0_f32; 3]; positions.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|corner| positions[triangle[corner] as usize]);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let face = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for &corner in triangle {
            for axis in 0..3 {
                normals[corner as usize][axis] += face[axis];
            }
        }
    }
    normals.into_iter().map(normalize).collect()
}

/// Octahedral unit-vector encoding (Cigolle et al. 2014) into signed normalized 16-bit.
pub(crate) fn octahedral(n: [f32; 3]) -> [i16; 2] {
    let sum = n[0].abs() + n[1].abs() + n[2].abs();
    let (mut x, mut y) = (n[0] / sum, n[1] / sum);
    if n[2] < 0.0 {
        let (ox, oy) = (x, y);
        x = (1.0 - oy.abs()) * ox.signum();
        y = (1.0 - ox.abs()) * oy.signum();
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "value is clamped to the i16 range before conversion"
    )]
    let quantize = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    [quantize(x), quantize(y)]
}

/// The unit vector that [`octahedral`] packed.
pub(crate) fn unpacked(oct: [i16; 2]) -> Vec3 {
    let [x, y] = oct.map(|v| (f32::from(v) / 32767.0).max(-1.0));
    let z = 1.0 - x.abs() - y.abs();
    let fold = (-z).max(0.0);
    Vec3::new(x - fold.copysign(x), y - fold.copysign(y), z).normalize()
}

struct Built {
    positions: Vec<[f32; 3]>,
    attributes: Vec<VertexAttributes>,
    /// Empty when every material uses the coordinates in `attributes`.
    material_uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    meshlets: Vec<Meshlet>,
    meshlet_vertices: Vec<u32>,
    meshlet_triangles: Vec<u8>,
    bounds: Vec<MeshletBounds>,
    submeshes: Vec<Submesh>,
}

pub(crate) fn build(
    primitives: Vec<Primitive>,
    model: &Model,
) -> Result<(Vec<u8>, Became<Vertex>), CookError> {
    // Concatenate, then weld identical vertices across the whole mesh.
    let mut vertices = Vec::new();
    let mut ranges = Vec::new();
    let mut indices = Vec::new();
    let mut worn = Vec::with_capacity(primitives.len());
    let mut runs = Vec::with_capacity(primitives.len());
    for primitive in primitives {
        runs.push(Run {
            node: primitive.node,
            primitive: primitive.index,
            count: primitive.vertices.len(),
        });
        let base = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        vertices.extend(primitive.vertices);
        let start = indices.len();
        indices.extend(primitive.indices.into_iter().map(|index| index + base));
        worn.push(primitive.material);
        ranges.push(start..indices.len());
    }
    let (unique, remap) = meshopt::generate_vertex_remap(&vertices, Some(&indices));
    let whole = std::mem::take(&mut vertices);
    let mut vertices = meshopt::remap_vertex_buffer(&whole, unique, &remap);
    let mut indices = meshopt::remap_index_buffer(Some(&indices), unique, &remap);
    for range in &ranges {
        let submesh = &mut indices[range.clone()];
        meshopt::optimize_vertex_cache_in_place(submesh, vertices.len());
        let adapter = adapter(&vertices);
        meshopt::optimize_overdraw_in_place(submesh, &adapter, OVERDRAW_THRESHOLD);
    }
    let became = Became::follow(runs, whole.into_iter(), (unique, &remap), &indices);
    meshopt::optimize_vertex_fetch_in_place(&mut indices, &mut vertices);

    let mut built = Built {
        positions: vertices.iter().map(|v| v.position).collect(),
        attributes: vertices
            .iter()
            .map(|v| VertexAttributes {
                normal_oct: octahedral(v.normal),
                uv: v.uv,
            })
            .collect(),
        material_uvs: crate::material::stored_uvs(
            vertices.iter().map(|v| v.uv),
            vertices.iter().map(|v| v.material_uv).collect(),
        ),
        indices: Vec::with_capacity(indices.len()),
        meshlets: Vec::new(),
        meshlet_vertices: Vec::new(),
        meshlet_triangles: Vec::new(),
        bounds: Vec::new(),
        submeshes: Vec::new(),
    };
    let adapter = adapter(&vertices);
    for (range, &material) in ranges.into_iter().zip(&worn) {
        let double_sided = model.double_sided(material);
        let meshlets = meshopt::build_meshlets(
            &indices[range],
            &adapter,
            MESHLET_VERTICES,
            MESHLET_TRIANGLES,
            CONE_WEIGHT,
        );
        let index_offset = built.indices.len();
        let meshlet_offset = built.meshlets.len();
        for (record, meshlet) in meshlets.meshlets.iter().zip(meshlets.iter()) {
            let b = meshopt::compute_meshlet_bounds(meshlet, &adapter);
            built.bounds.push(MeshletBounds {
                center: b.center,
                radius: b.radius,
                cone_apex: b.cone_apex,
                // The back of a double-sided triangle is visible, so no cone may cull it.
                cone_cutoff: if double_sided { 1.0 } else { b.cone_cutoff },
                cone_axis: b.cone_axis,
                reserved: 0.0,
            });
            built.meshlets.push(Meshlet {
                vertex_offset: u32::try_from(built.meshlet_vertices.len()).unwrap_or(u32::MAX),
                triangle_offset: u32::try_from(built.meshlet_triangles.len()).unwrap_or(u32::MAX),
                vertex_count: record.vertex_count,
                triangle_count: record.triangle_count,
            });
            built.indices.extend(
                meshlet
                    .triangles
                    .iter()
                    .map(|&local| meshlet.vertices[usize::from(local)]),
            );
            built.meshlet_vertices.extend_from_slice(meshlet.vertices);
            built.meshlet_triangles.extend_from_slice(meshlet.triangles);
        }
        built.submeshes.push(Submesh {
            index_offset: u32::try_from(index_offset).unwrap_or(u32::MAX),
            index_count: u32::try_from(built.indices.len() - index_offset).unwrap_or(u32::MAX),
            meshlet_offset: u32::try_from(meshlet_offset).unwrap_or(u32::MAX),
            meshlet_count: u32::try_from(built.meshlets.len() - meshlet_offset).unwrap_or(u32::MAX),
        });
    }
    Ok((encode(&built, model.table(worn)?.as_ref()), became))
}

fn adapter(vertices: &[Vertex]) -> meshopt::VertexDataAdapter<'_> {
    meshopt::VertexDataAdapter::new(bytemuck::cast_slice(vertices), size_of::<Vertex>(), 0)
        .expect("Vertex stride and position offset are valid by construction")
}

fn encode(built: &Built, materials: Option<&ModelMaterials>) -> Vec<u8> {
    let mut bounds_min = [f32::INFINITY; 3];
    let mut bounds_max = [f32::NEG_INFINITY; 3];
    for position in &built.positions {
        for axis in 0..3 {
            bounds_min[axis] = bounds_min[axis].min(position[axis]);
            bounds_max[axis] = bounds_max[axis].max(position[axis]);
        }
    }
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let meta = MeshMeta {
        bounds_min,
        vertex_count: count(built.positions.len()),
        bounds_max,
        index_count: count(built.indices.len()),
        meshlet_count: count(built.meshlets.len()),
        max_meshlet_vertices: count(MESHLET_VERTICES),
        max_meshlet_triangles: count(MESHLET_TRIANGLES),
        submesh_count: count(built.submeshes.len()),
    };
    ContainerWriter::new(MESH_MAGIC)
        .section(mesh_tag::META, &[meta])
        .section(mesh_tag::POSITION, &built.positions)
        .section(mesh_tag::ATTRIBUTES, &built.attributes)
        .section(mesh_tag::INDICES, &built.indices)
        .section(mesh_tag::MESHLETS, &built.meshlets)
        .section(mesh_tag::MESHLET_VERTICES, &built.meshlet_vertices)
        .section(mesh_tag::MESHLET_TRIANGLES, &built.meshlet_triangles)
        .section(mesh_tag::MESHLET_BOUNDS, &built.bounds)
        .section(mesh_tag::SUBMESHES, &built.submeshes)
        .materials(materials, &built.material_uvs)
        .finish()
}

#[cfg(test)]
mod tests {
    #[test]
    fn mesh_imports_keep_the_original_parser_and_file_errors() {
        use std::error::Error;
        let parse =
            Model::read(Path::new(""), Path::new("a.gltf"), b"{").expect_err("invalid glTF");
        assert!(matches!(
            parse,
            crate::CookError::MeshImport { path: None, .. }
        ));
        assert!(parse.source().expect("glTF parser").is::<gltf::Error>());

        let root = thrum_test_support::Scratch::new("mesh-error");
        let path = root.join("absent.gltf");
        let model = Model::default();
        let file = cook(&path, &model).expect_err("missing glTF");
        assert!(
            matches!(&file, crate::CookError::MeshImport { path: Some(actual), .. } if actual == &path)
        );
        let source = file
            .source()
            .expect("glTF importer")
            .downcast_ref::<gltf::Error>()
            .expect("original glTF error");
        assert!(
            matches!(source, gltf::Error::Io(error) if error.kind() == std::io::ErrorKind::NotFound)
        );
        std::fs::write(
            &path,
            r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"missing.bin","byteLength":4}]}"#,
        )
        .expect("glTF with missing external buffer");
        let buffers = cook(&path, &model).expect_err("external glTF buffer missing");
        let source = buffers
            .source()
            .expect("buffer importer source")
            .downcast_ref::<gltf::Error>()
            .expect("original glTF buffer error");
        assert!(
            matches!(source, gltf::Error::Io(error) if error.kind() == std::io::ErrorKind::NotFound)
        );
    }
    #[test]
    fn a_models_part_names_stand_in_the_order_of_its_cooked_parts() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../thrum/tests/fixtures/sprite_looks/looks/post.gltf");
        let model = Model::read(
            Path::new(""),
            &path,
            &std::fs::read(&path).expect("the post"),
        );
        let cooked = cook(&path, &model.expect("its materials")).expect("a cooked post");
        let product = MeshProduct::open(ProductBytes::copy_from(&cooked)).expect("a mesh");
        let names = super::names(&path).expect("its parts");
        assert_eq!(names.len(), product.submeshes().len());
        let materials: Vec<_> = names.iter().map(|part| part.material.as_deref()).collect();
        assert_eq!(materials, [Some("blue"), Some("red")]);
        assert_eq!(names[1].node.as_deref(), Some("post"));
    }

    use std::path::Path;

    use thrum_asset::{MeshProduct, ProductBytes};

    use super::{Model, cook, octahedral};

    /// One triangle, counter-clockwise from +Z in its own space, optionally with +Z normals,
    /// under `nodes` (a JSON node array whose first entry is the scene root and whose last
    /// holds the mesh).
    fn write_triangle(
        directory: &Path,
        nodes: &str,
        positions: [[f32; 3]; 3],
        normals: bool,
    ) -> std::path::PathBuf {
        let mut bin: Vec<u8> = bytemuck::cast_slice(&positions).to_vec();
        bin.extend_from_slice(bytemuck::cast_slice(&[[0.0_f32, 0.0, 1.0]; 3]));
        let normal_attribute = if normals { r#","NORMAL":1"# } else { "" };
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":{nodes},
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0{normal_attribute}}}}}]}}],
"buffers":[{{"uri":"triangle.bin","byteLength":72}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":36}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-1,-1,-1],"max":[1,1,1]}},
{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}}]}}"#
        );
        std::fs::write(directory.join("triangle.bin"), bin).expect("buffer");
        let path = directory.join("triangle.gltf");
        std::fs::write(&path, json).expect("glTF");
        path
    }

    /// Every cooked triangle faces +Z by its winding and by its stored normals.
    fn assert_faces_plus_z(product: &MeshProduct, case: &str) {
        let positions = product.positions();
        let front = octahedral([0.0, 0.0, 1.0]);
        for triangle in product.indices().as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|index| positions[index as usize]);
            let e1 = [b[0] - a[0], b[1] - a[1]];
            let e2 = [c[0] - a[0], c[1] - a[1]];
            assert!(
                e1[0] * e2[1] - e1[1] * e2[0] > 0.0,
                "{case}: triangle winds clockwise from +Z"
            );
        }
        for attribute in product.attributes() {
            assert_eq!(attribute.normal_oct, front, "{case}: normal leaves +Z");
        }
    }

    #[test]
    fn mirrored_nodes_keep_front_faces_counter_clockwise_and_normals_outward() {
        let root = thrum_test_support::Scratch::new("cook-mirror");
        let local = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        // The triangle authored mirrored in X, still counter-clockwise around its +Z normal, so
        // each mirroring node puts it back where the plain triangle is.
        let [a, b, c] = local.map(|[x, y, z]| [-x, y, z]);
        let mirrored = [a, c, b];
        let cases = [
            ("plain", r#"[{"mesh":0}]"#, local),
            ("mirrored", r#"[{"mesh":0,"scale":[-1,1,1]}]"#, mirrored),
            (
                "mirrored parent",
                r#"[{"children":[1],"scale":[1,-1,1]},{"mesh":0,"rotation":[0,0,1,0]}]"#,
                mirrored,
            ),
            (
                "two mirrors",
                r#"[{"children":[1],"scale":[-1,1,1]},{"mesh":0,"scale":[-1,1,1]}]"#,
                local,
            ),
        ];
        for (case, nodes, positions) in cases {
            for normals in [true, false] {
                let path = write_triangle(root.path(), nodes, positions, normals);
                let product = MeshProduct::open(ProductBytes::copy_from(
                    &cook(&path, &Model::default()).expect("cook"),
                ))
                .expect("mesh product");
                assert_faces_plus_z(&product, &format!("{case}, normals {normals}"));
            }
        }
    }
}
