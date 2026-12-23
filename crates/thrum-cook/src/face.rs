//! A head from glTF (ANIMATION mechanism 12): its joints, named shape weights, correctives and
//! clip channels.
//!
//! `name.face.gltf` or `name.face.glb` cooks to `name/skeleton`, `name/skin` and `name/face`. Any
//! other glTF file stays a static mesh. The scene holds one skinned mesh. Its morph targets are
//! the shapes, named by the mesh's `extras.targetNames` as Blender, Maya and ARKit exporters
//! write them. glTF has no word for a corrective, so the same `extras` lists them:
//!
//! ```json
//! {"targetNames": ["smile", "jawOpen", "smileJawOpen"],
//!  "correctives": [{"shape": "smileJawOpen", "drivers": ["smile", "jawOpen"]}]}
//! ```
//!
//! A corrective's weight is always the product of its drivers' weights, so its own rest weight
//! and its column in a weight channel have no effect.
//!
//! The skin carries the head's own materials ([`crate::material`]), and its maps are published
//! under the skin's name.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use glam::{Mat4, Quat, Vec3};
use gltf::accessor::{DataType, Dimensions, Item, Iter};
use gltf::animation::util::ReadOutputs;
use gltf::{Accessor, Semantic, buffer};
use serde::Deserialize;
use thrum_asset::animation::{
    ChannelParts, ChannelTarget, ClipParts, FaceParts, FaceRig, Interpolation, Joint,
    JointTransform, MAX_JOINTS, MAX_SHAPES, MIN_JOINT_SCALE, ROOT_PARENT, SKIN_MAGIC, ShapeOffset,
    ShapeParts, Skeleton, Skin, SkinVertex,
};
use thrum_asset::layout::{Submesh, mesh_tag};
use thrum_asset::{ContentHash, ProductBytes, ProductKind};

use crate::animation::{AnimationCookReport, influences};
use crate::material::Model;
use crate::{CookError, mesh, write::ContainerWriter};

pub(crate) const KINDS: [(ProductKind, &str); 3] = [
    (ProductKind::Skeleton, "skeleton"),
    (ProductKind::Skin, "skin"),
    (ProductKind::FaceRig, "face"),
];

/// Largest element of `rest * inverse bind - identity`, as [`Skeleton::open`] allows.
const BIND_TOLERANCE: f32 = 0.002;

/// Whether `path` names a head: `*.face.gltf` or `*.face.glb`.
pub(crate) fn is_source(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            name.ends_with(".face.gltf") || name.ends_with(".face.glb")
        })
}

pub(crate) struct Cooked {
    skeleton: Vec<u8>,
    skin: Vec<u8>,
    face: Vec<u8>,
    pub(crate) report: AnimationCookReport,
}

impl Cooked {
    pub(crate) fn product(&self, kind: ProductKind) -> &[u8] {
        match kind {
            ProductKind::Skeleton => &self.skeleton,
            ProductKind::Skin => &self.skin,
            ProductKind::FaceRig => &self.face,
            _ => unreachable!("a head source produces only a skeleton, a skin and a face rig"),
        }
    }
}

fn reject(reason: impl std::fmt::Display) -> CookError {
    CookError::Source(format!("face: {reason}"))
}

pub(crate) fn cook(path: &Path, model: &Model) -> Result<Cooked, CookError> {
    let import = |source: gltf::Error| CookError::MeshImport {
        path: Some(path.into()),
        source,
    };
    let mut document = gltf::Gltf::open(path).map_err(import)?;
    let blob = document.blob.take();
    let buffers = gltf::import_buffers(&document, path.parent(), blob).map_err(import)?;
    let nodes = scene_nodes(&document)?;

    let mut meshes = nodes.iter().filter(|(node, _)| node.mesh().is_some());
    let (Some((head, _)), None) = (meshes.next(), meshes.next()) else {
        return Err(reject("the scene must hold exactly one mesh, the head"));
    };
    let (Some(source_mesh), Some(source_skin)) = (head.mesh(), head.skin()) else {
        return Err(reject(format!("mesh node {} has no skin", label(head))));
    };

    let rig = Rig::read(&nodes, &source_skin, &buffers)?;
    let mut shapes = read_shapes(head, &source_mesh)?;
    let mut report = AnimationCookReport::default();
    let Geometry {
        vertices,
        indices,
        submeshes,
        worn,
        material_uvs,
    } = read_geometry(
        &source_mesh,
        &buffers,
        &rig,
        model,
        &mut shapes,
        &mut report,
    )?;
    let materials = model.table(worn)?;
    let clips = read_clips(&document, &buffers, head.index(), &rig, &shapes)?;

    let skeleton = Skeleton::encode(&rig.joints);
    let opened = Skeleton::open(ProductBytes::copy_from(&skeleton))?;
    let mut skin = ContainerWriter::new(SKIN_MAGIC)
        .section(*b"BIND", &[*opened.binding().as_bytes()])
        .section(*b"VERT", &vertices)
        .section(*b"INDX", &indices);
    if materials.is_some() {
        skin = skin
            .section(mesh_tag::SUBMESHES, &submeshes)
            .materials(materials.as_ref(), &material_uvs);
    }
    let skin = skin.finish();
    let face = FaceRig::encode(&FaceParts {
        binding: opened.binding(),
        vertex_count: u32::try_from(vertices.len()).map_err(|_| reject("too many vertices"))?,
        joints: rig.names,
        shapes,
        clips,
    });
    FaceRig::open(ProductBytes::copy_from(&face))?
        .bind(&opened, &Skin::open(ProductBytes::copy_from(&skin))?)?;
    Ok(Cooked {
        skeleton,
        skin,
        face,
        report,
    })
}

fn label(node: &gltf::Node<'_>) -> String {
    node.name()
        .map_or_else(|| node.index().to_string(), |name| format!("'{name}'"))
}

/// The scene's nodes, each after its parent, with the parent's index.
fn scene_nodes(
    document: &gltf::Document,
) -> Result<Vec<(gltf::Node<'_>, Option<usize>)>, CookError> {
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or_else(|| reject("the file has no scene"))?;
    let mut stack: Vec<_> = scene.nodes().map(|node| (node, None)).collect();
    stack.reverse();
    let mut seen = HashSet::new();
    let mut ordered = Vec::new();
    while let Some((node, parent)) = stack.pop() {
        if !seen.insert(node.index()) {
            return Err(reject(format!("node {} has two parents", label(&node))));
        }
        let children: Vec<_> = node.children().collect();
        stack.extend(
            children
                .into_iter()
                .rev()
                .map(|child| (child, Some(node.index()))),
        );
        ordered.push((node, parent));
    }
    Ok(ordered)
}

/// What the nodes between a joint and its parent joint do to it. Only a move, a turn and an even
/// scale keep every keyed local transform of the joint a translation, rotation and scale.
#[derive(Clone, Copy)]
struct Frame {
    translation: Vec3,
    rotation: Quat,
    scale: f32,
}

impl Frame {
    const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: 1.0,
    };

    fn translation(self, local: Vec3) -> Vec3 {
        self.translation + self.rotation * (self.scale * local)
    }

    fn apply(self, local: JointTransform) -> JointTransform {
        JointTransform {
            translation: self.translation(local.translation.into()).to_array(),
            rotation: (self.rotation * Quat::from_array(local.rotation))
                .normalize()
                .to_array(),
            scale: local.scale.map(|s| s * self.scale),
        }
    }

    fn then(self, node: &gltf::Node<'_>) -> Result<Self, CookError> {
        let local = self.apply(local_transform(node)?);
        let [x, y, z] = local.scale;
        if (x - y).abs().max((x - z).abs()) > 1e-5 * x {
            return Err(reject(format!(
                "node {} scales the joints under it unevenly",
                label(node)
            )));
        }
        Ok(Self {
            translation: local.translation.into(),
            rotation: Quat::from_array(local.rotation),
            scale: x,
        })
    }
}

fn local_transform(node: &gltf::Node<'_>) -> Result<JointTransform, CookError> {
    let matrix = Mat4::from_cols_array_2d(&node.transform().matrix());
    let (translation, rotation, scale) = node.transform().decomposed();
    let rotation = Quat::from_array(rotation);
    let local = JointTransform {
        translation,
        rotation: rotation.normalize().to_array(),
        scale,
    };
    // A matrix may mirror or shear, which no translation, rotation and scale can say.
    if !matrix.is_finite()
        || !rotation.is_finite()
        || rotation.length_squared() < 1e-6
        || scale.iter().any(|&s| s < MIN_JOINT_SCALE)
        || !local.matrix().abs_diff_eq(matrix, 1e-4)
    {
        return Err(reject(format!(
            "node {} has a transform that is not a translation, unit rotation and positive scale",
            label(node)
        )));
    }
    Ok(local)
}

/// The skin's joints in palette order: each after its parent.
struct Rig {
    joints: Vec<Joint>,
    names: Vec<String>,
    frames: Vec<Frame>,
    /// Palette index of each joint node.
    by_node: HashMap<usize, u32>,
    /// Palette index of each entry of the source skin's joint list, which vertices name.
    by_slot: Vec<u32>,
}

impl Rig {
    fn read(
        nodes: &[(gltf::Node<'_>, Option<usize>)],
        skin: &gltf::Skin<'_>,
        buffers: &[buffer::Data],
    ) -> Result<Self, CookError> {
        let slots: Vec<usize> = skin.joints().map(|joint| joint.index()).collect();
        if !(1..=MAX_JOINTS).contains(&slots.len()) {
            return Err(reject(format!(
                "the skin must have 1 to {MAX_JOINTS} joints"
            )));
        }
        let inverse_binds = match skin.inverse_bind_matrices() {
            None => vec![Mat4::IDENTITY.to_cols_array_2d(); slots.len()],
            Some(accessor) => read_items(
                &accessor,
                buffers,
                Dimensions::Mat4,
                "inverse bind matrices",
            )?,
        };
        if inverse_binds.len() < slots.len() {
            return Err(reject(
                "the skin has fewer inverse bind matrices than joints",
            ));
        }
        let mut rig = Self {
            joints: Vec::new(),
            names: Vec::new(),
            frames: Vec::new(),
            by_node: HashMap::new(),
            by_slot: Vec::new(),
        };
        let mut worlds: Vec<Mat4> = Vec::new();
        // For each node seen, the joint it hangs from and the frame its children start in.
        let mut hangs: HashMap<usize, (Option<u32>, Frame)> = HashMap::new();
        for (node, parent) in nodes {
            let (joint, frame) = parent.map_or((None, Frame::IDENTITY), |parent| hangs[&parent]);
            let Some(slot) = slots.iter().position(|&slot| slot == node.index()) else {
                // Only what a joint hangs from has to be a frame.
                if leads_to_joint(node, &slots) {
                    hangs.insert(node.index(), (joint, frame.then(node)?));
                } else {
                    hangs.insert(node.index(), (joint, frame));
                }
                continue;
            };
            let name = node
                .name()
                .filter(|name| !name.is_empty())
                .ok_or_else(|| reject(format!("joint node {} has no name", node.index())))?;
            if rig.names.iter().any(|known| known == name) {
                return Err(reject(format!("two joints are called '{name}'")));
            }
            if joint.is_none() && !rig.joints.is_empty() {
                return Err(reject(format!(
                    "joint '{name}' and joint '{}' share no parent joint",
                    rig.names[0]
                )));
            }
            let rest = frame.apply(local_transform(node)?);
            let world =
                joint.map_or(Mat4::IDENTITY, |parent| worlds[parent as usize]) * rest.matrix();
            let inverse_bind = inverse_binds[slot];
            let bound = world * Mat4::from_cols_array_2d(&inverse_bind);
            if !bound.is_finite() || !bound.abs_diff_eq(Mat4::IDENTITY, BIND_TOLERANCE) {
                return Err(reject(format!(
                    "joint '{name}' does not rest where the skin binds it"
                )));
            }
            let index = u32::try_from(rig.joints.len()).map_err(reject)?;
            rig.joints.push(Joint {
                identity: *ContentHash::of(name.as_bytes()).as_bytes(),
                parent: joint.unwrap_or(ROOT_PARENT),
                rest,
                inverse_bind,
            });
            rig.names.push(name.to_owned());
            rig.frames.push(frame);
            rig.by_node.insert(node.index(), index);
            worlds.push(world);
            hangs.insert(node.index(), (Some(index), Frame::IDENTITY));
        }
        rig.by_slot = slots
            .iter()
            .map(|slot| {
                rig.by_node
                    .get(slot)
                    .copied()
                    .ok_or_else(|| reject(format!("joint node {slot} is not in the scene")))
            })
            .collect::<Result<_, _>>()?;
        Ok(rig)
    }
}

/// Whether a joint is under `node`. [`scene_nodes`] has already refused a cycle.
fn leads_to_joint(node: &gltf::Node<'_>, joints: &[usize]) -> bool {
    let mut stack: Vec<_> = node.children().collect();
    while let Some(node) = stack.pop() {
        if joints.contains(&node.index()) {
            return true;
        }
        stack.extend(node.children());
    }
    false
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Extras {
    target_names: Vec<Option<String>>,
    correctives: Vec<SourceCorrective>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceCorrective {
    shape: String,
    drivers: Vec<String>,
}

fn parse_extras(extras: &gltf::json::Extras, mesh: &str) -> Result<Extras, CookError> {
    extras.as_ref().map_or_else(
        || Ok(Extras::default()),
        |raw| {
            serde_json::from_str(raw.get())
                .map_err(|error| reject(format!("mesh {mesh} extras: {error}")))
        },
    )
}

/// The mesh's shapes with their names, rest weights and drivers, and no offsets yet.
fn read_shapes(head: &gltf::Node<'_>, mesh: &gltf::Mesh<'_>) -> Result<Vec<ShapeParts>, CookError> {
    let title = mesh
        .name()
        .map_or_else(|| mesh.index().to_string(), |name| format!("'{name}'"));
    let extras = parse_extras(mesh.extras(), &title)?;
    let count = mesh
        .primitives()
        .next()
        .map_or(0, |primitive| primitive.morph_targets().len());
    for primitive in mesh.primitives() {
        let targets = primitive.morph_targets().len();
        if targets != count {
            return Err(reject(format!(
                "the primitives of mesh {title} disagree about their targets: primitive {} has \
                 {targets} and primitive 0 has {count}",
                primitive.index()
            )));
        }
        // Some exporters name the targets on each primitive as well.
        let names = parse_extras(primitive.extras(), &title)?.target_names;
        if !names.is_empty() && names != extras.target_names {
            return Err(reject(format!(
                "the primitives of mesh {title} disagree about their targets: primitive {} \
                 names them differently from the mesh",
                primitive.index()
            )));
        }
    }
    if !(1..=MAX_SHAPES).contains(&count) {
        return Err(reject(format!(
            "mesh {title} has {count} targets; a head has 1 to {MAX_SHAPES}"
        )));
    }
    if extras.target_names.len() > count {
        return Err(reject(format!(
            "mesh {title} names {} targets but has {count}",
            extras.target_names.len()
        )));
    }
    let weights = head.weights().or_else(|| mesh.weights());
    if let Some(weights) = weights
        && weights.len() != count
    {
        return Err(reject(format!(
            "mesh {title} has {count} targets but {} rest weights",
            weights.len()
        )));
    }
    let mut shapes: Vec<ShapeParts> = Vec::with_capacity(count);
    for index in 0..count {
        let name = extras
            .target_names
            .get(index)
            .and_then(Option::as_deref)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| reject(format!("target {index} of mesh {title} has no name")))?;
        if shapes.iter().any(|shape| shape.name == name) {
            return Err(reject(format!(
                "two targets of mesh {title} are called '{name}'"
            )));
        }
        let rest_weight = weights.map_or(0.0, |weights| weights[index]);
        if !rest_weight.is_finite() {
            return Err(reject(format!("the rest weight of '{name}' is not finite")));
        }
        shapes.push(ShapeParts {
            name: name.to_owned(),
            rest_weight,
            ..ShapeParts::default()
        });
    }
    link_correctives(&extras.correctives, &mut shapes)?;
    Ok(shapes)
}

fn link_correctives(
    correctives: &[SourceCorrective],
    shapes: &mut [ShapeParts],
) -> Result<(), CookError> {
    let find = |shapes: &[ShapeParts], corrective: &str, name: &str| {
        shapes
            .iter()
            .position(|shape| shape.name == name)
            .ok_or_else(|| {
                reject(format!(
                    "corrective '{corrective}' names an unknown weight '{name}'"
                ))
            })
    };
    for SourceCorrective { shape, drivers } in correctives {
        let index = find(shapes, shape, shape)?;
        if !shapes[index].drivers.is_empty() {
            return Err(reject(format!("corrective '{shape}' is listed twice")));
        }
        if drivers.is_empty() {
            return Err(reject(format!(
                "corrective '{shape}' has no weight to drive it"
            )));
        }
        let mut linked = Vec::with_capacity(drivers.len());
        for driver in drivers {
            if correctives.iter().any(|other| other.shape == *driver) {
                return Err(reject(format!(
                    "corrective '{shape}' is driven by the corrective '{driver}'"
                )));
            }
            let driver_index = u32::try_from(find(shapes, shape, driver)?).map_err(reject)?;
            if linked.contains(&driver_index) {
                return Err(reject(format!(
                    "corrective '{shape}' names '{driver}' twice"
                )));
            }
            linked.push(driver_index);
        }
        shapes[index].drivers = linked;
    }
    Ok(())
}

/// Every element of a `f32` accessor of the given shape.
fn read_items<T: Item>(
    accessor: &Accessor<'_>,
    buffers: &[buffer::Data],
    dimensions: Dimensions,
    what: &str,
) -> Result<Vec<T>, CookError> {
    if accessor.data_type() != DataType::F32 || accessor.dimensions() != dimensions {
        return Err(reject(format!(
            "{what}: not 32-bit float {dimensions:?} values"
        )));
    }
    check_accessor(accessor, what)?;
    Iter::new(accessor.clone(), |buffer: gltf::Buffer<'_>| {
        data(buffers, &buffer)
    })
    .map(Iterator::collect)
    .ok_or_else(|| outside(what))
}

fn data<'a>(buffers: &'a [buffer::Data], buffer: &gltf::Buffer<'_>) -> Option<&'a [u8]> {
    buffers.get(buffer.index()).map(|data| &data.0[..])
}

fn outside(what: &str) -> CookError {
    reject(format!("{what}: the data is missing or outside its buffer"))
}

/// The importer's readers assume a count and a stride that hold at least one element.
fn check_accessor(accessor: &Accessor<'_>, what: &str) -> Result<(), CookError> {
    let packed = accessor
        .view()
        .and_then(|view| view.stride())
        .is_some_and(|stride| stride < accessor.size());
    if accessor.count() == 0 || packed || accessor.sparse().is_some_and(|s| s.count() == 0) {
        return Err(reject(format!(
            "{what}: the accessor holds no whole element"
        )));
    }
    Ok(())
}

fn check_type(
    accessor: &Accessor<'_>,
    dimensions: Dimensions,
    types: &[DataType],
    what: &str,
) -> Result<(), CookError> {
    if accessor.dimensions() != dimensions || !types.contains(&accessor.data_type()) {
        return Err(reject(format!(
            "{what}: {:?} {:?} values are not allowed",
            accessor.data_type(),
            accessor.dimensions()
        )));
    }
    check_accessor(accessor, what)
}

/// Every primitive's vertices and triangles in turn, with the range and material of each.
struct Geometry {
    vertices: Vec<SkinVertex>,
    indices: Vec<u32>,
    submeshes: Vec<Submesh>,
    worn: Vec<u32>,
    /// Texture coordinates of the materials' maps, or empty when they are the vertices' own.
    material_uvs: Vec<[f32; 2]>,
}

/// The skin's vertices and indices, every primitive in turn, filling in each shape's offsets.
fn read_geometry(
    mesh: &gltf::Mesh<'_>,
    buffers: &[buffer::Data],
    rig: &Rig,
    model: &Model,
    shapes: &mut [ShapeParts],
    report: &mut AnimationCookReport,
) -> Result<Geometry, CookError> {
    let mut vertices: Vec<SkinVertex> = Vec::new();
    let mut indices = Vec::new();
    let mut submeshes = Vec::new();
    let mut worn = Vec::new();
    let mut material_uvs = Vec::new();
    for primitive in mesh.primitives() {
        let at = |what: &str| format!("primitive {} {what}", primitive.index());
        if primitive.mode() != gltf::mesh::Mode::Triangles {
            return Err(reject(at("is not a list of triangles")));
        }
        let positions: Vec<[f32; 3]> = primitive
            .get(&Semantic::Positions)
            .ok_or_else(|| reject(at("has no positions")))
            .and_then(|a| read_items(&a, buffers, Dimensions::Vec3, &at("positions")))?;
        let count = positions.len();
        let own = read_indices(&primitive, buffers, count, &at("indices"))?;
        let normals = match primitive.get(&Semantic::Normals) {
            Some(a) => read_items(&a, buffers, Dimensions::Vec3, &at("normals"))?,
            None => mesh::smooth_normals(&positions, &own),
        };
        let (material, uv_set) = model.slot(&primitive.material());
        let read = |set| read_uvs(&primitive, buffers, set, count, &at("texture coordinates"));
        let uvs = read(0)?;
        material_uvs.extend(if uv_set == 0 {
            uvs.clone()
        } else {
            read(uv_set)?
        });
        let (joints, weights) = read_influences(&primitive, buffers, rig, &at("skin weights"))?;
        let sets = joints.len() / count;
        if normals.len() != count
            || uvs.len() != count
            || material_uvs.len() != vertices.len() + count
            || joints.len() != count * sets
            || weights.len() != joints.len()
        {
            return Err(reject(at("has attributes of different lengths")));
        }
        let base = u32::try_from(vertices.len()).map_err(reject)?;
        for (target, shape) in primitive.morph_targets().zip(&mut *shapes) {
            let what = at(&format!("shape '{}'", shape.name));
            let moved = |accessor: Option<Accessor<'_>>| -> Result<Vec<[f32; 3]>, CookError> {
                let offsets = accessor.map_or_else(
                    || Ok(vec![[0.0; 3]; count]),
                    |a| read_items(&a, buffers, Dimensions::Vec3, &what),
                )?;
                if offsets.len() != count {
                    return Err(reject(format!("{what} does not cover the vertices")));
                }
                if offsets.as_flattened().iter().any(|v| !v.is_finite()) {
                    return Err(reject(format!("{what} has an offset that is not finite")));
                }
                Ok(offsets)
            };
            let (positions, normals) = (moved(target.positions())?, moved(target.normals())?);
            shape.offsets.extend(
                (base..)
                    .zip(positions.into_iter().zip(normals))
                    .filter(|(_, moved)| *moved != ([0.0; 3], [0.0; 3]))
                    .map(|(vertex, (position, normal))| ShapeOffset {
                        vertex,
                        position,
                        normal,
                    }),
            );
        }
        for vertex in 0..count {
            let run = vertex * sets..(vertex + 1) * sets;
            let (joints, weights) = influences(
                &joints[run.clone()],
                &weights[run],
                rig.joints.len(),
                report,
            )
            .map_err(|reason| reject(at(&format!("vertex {vertex}: {reason}"))))?;
            vertices.push(SkinVertex {
                position: positions[vertex],
                normal: Vec3::from(normals[vertex]).normalize_or(Vec3::Y).to_array(),
                uv: uvs[vertex],
                joints,
                weights,
            });
        }
        submeshes.push(Submesh {
            index_offset: u32::try_from(indices.len()).map_err(reject)?,
            index_count: u32::try_from(own.len()).map_err(reject)?,
            ..Submesh::default()
        });
        worn.push(material);
        indices.extend(own.into_iter().map(|index| index + base));
    }
    Ok(Geometry {
        indices,
        submeshes,
        worn,
        material_uvs: crate::material::stored_uvs(vertices.iter().map(|v| v.uv), material_uvs),
        vertices,
    })
}

fn read_indices(
    primitive: &gltf::Primitive<'_>,
    buffers: &[buffer::Data],
    vertices: usize,
    what: &str,
) -> Result<Vec<u32>, CookError> {
    let indices: Vec<u32> = match primitive.indices() {
        None => (0..u32::try_from(vertices).map_err(reject)?).collect(),
        Some(accessor) => {
            let types = [DataType::U8, DataType::U16, DataType::U32];
            check_type(&accessor, Dimensions::Scalar, &types, what)?;
            primitive
                .reader(|buffer| data(buffers, &buffer))
                .read_indices()
                .ok_or_else(|| outside(what))?
                .into_u32()
                .collect()
        }
    };
    if !indices.len().is_multiple_of(3) || indices.iter().any(|&i| i as usize >= vertices) {
        return Err(reject(format!(
            "{what}: not whole triangles of its vertices"
        )));
    }
    Ok(indices)
}

fn read_uvs(
    primitive: &gltf::Primitive<'_>,
    buffers: &[buffer::Data],
    set: u32,
    vertices: usize,
    what: &str,
) -> Result<Vec<[f32; 2]>, CookError> {
    let Some(accessor) = primitive.get(&Semantic::TexCoords(set)) else {
        return Ok(vec![[0.0; 2]; vertices]);
    };
    let types = [DataType::U8, DataType::U16, DataType::F32];
    check_type(&accessor, Dimensions::Vec2, &types, what)?;
    primitive
        .reader(|buffer| data(buffers, &buffer))
        .read_tex_coords(set)
        .map(|uvs| uvs.into_f32().collect())
        .ok_or_else(|| outside(what))
}

/// Each vertex's palette joints and weights in turn, over every influence set.
fn read_influences(
    primitive: &gltf::Primitive<'_>,
    buffers: &[buffer::Data],
    rig: &Rig,
    what: &str,
) -> Result<(Vec<u32>, Vec<f32>), CookError> {
    let reader = primitive.reader(|buffer| data(buffers, &buffer));
    let mut sets = Vec::new();
    for set in 0.. {
        let pair = (
            primitive.get(&Semantic::Joints(set)),
            primitive.get(&Semantic::Weights(set)),
        );
        let (joints, weights) = match pair {
            (None, None) if set > 0 => break,
            (Some(joints), Some(weights)) => (joints, weights),
            _ => return Err(reject(format!("{what}: set {set} lacks joints or weights"))),
        };
        let types = [DataType::U8, DataType::U16];
        check_type(&joints, Dimensions::Vec4, &types, what)?;
        let types = [DataType::U8, DataType::U16, DataType::F32];
        check_type(&weights, Dimensions::Vec4, &types, what)?;
        let joints: Vec<[u16; 4]> = reader
            .read_joints(set)
            .map(|joints| joints.into_u16().collect())
            .ok_or_else(|| outside(what))?;
        let weights: Vec<[f32; 4]> = reader
            .read_weights(set)
            .map(|weights| weights.into_f32().collect())
            .ok_or_else(|| outside(what))?;
        sets.push((joints, weights));
    }
    let vertices = sets[0].0.len();
    if sets
        .iter()
        .any(|(joints, weights)| joints.len() != vertices || weights.len() != vertices)
    {
        return Err(reject(format!("{what}: sets of different lengths")));
    }
    let mut merged = (Vec::new(), Vec::new());
    for vertex in 0..vertices {
        for (joints, weights) in &sets {
            for (&slot, &weight) in joints[vertex].iter().zip(&weights[vertex]) {
                // An unused influence may name any slot; a used one outside the skin is refused.
                let joint = rig.by_slot.get(usize::from(slot)).copied();
                merged.0.push(joint.unwrap_or(u32::MAX));
                merged.1.push(weight);
            }
        }
    }
    Ok(merged)
}

fn read_clips(
    document: &gltf::Document,
    buffers: &[buffer::Data],
    head: usize,
    rig: &Rig,
    shapes: &[ShapeParts],
) -> Result<Vec<ClipParts>, CookError> {
    let mut clips: Vec<ClipParts> = Vec::new();
    for animation in document.animations() {
        let name = animation
            .name()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| reject(format!("animation {} has no name", animation.index())))?;
        if clips.iter().any(|clip| clip.name == name) {
            return Err(reject(format!("two clips are called '{name}'")));
        }
        let mut clip = ClipParts {
            name: name.to_owned(),
            channels: Vec::new(),
        };
        for channel in animation.channels() {
            let channel = read_channel(&channel, buffers, head, rig, shapes)
                .map_err(|reason| reject(format!("clip '{name}': {reason}")))?;
            if clip.channels.iter().any(|c| c.target == channel.target) {
                return Err(reject(format!(
                    "clip '{name}': two channels drive one target"
                )));
            }
            clip.channels.push(channel);
        }
        clips.push(clip);
    }
    Ok(clips)
}

fn read_channel(
    channel: &gltf::animation::Channel<'_>,
    buffers: &[buffer::Data],
    head: usize,
    rig: &Rig,
    shapes: &[ShapeParts],
) -> Result<ChannelParts, String> {
    use gltf::animation::{Interpolation as Source, Property};

    let node = channel.target().node();
    let property = channel.target().property();
    let title = match property {
        Property::Translation => format!("translation of {}", label(&node)),
        Property::Rotation => format!("rotation of {}", label(&node)),
        Property::Scale => format!("scale of {}", label(&node)),
        Property::MorphTargetWeights => format!("weights of {}", label(&node)),
    };
    let joint = rig.by_node.get(&node.index()).copied();
    let target = match (property, joint) {
        (Property::MorphTargetWeights, _) if node.index() == head => ChannelTarget::Weights,
        (Property::Translation, Some(joint)) => ChannelTarget::Translation(joint),
        (Property::Rotation, Some(joint)) => ChannelTarget::Rotation(joint),
        (Property::Scale, Some(joint)) => ChannelTarget::Scale(joint),
        _ => return Err(format!("{title}: neither a joint nor the head's weights")),
    };
    let interpolation = match channel.sampler().interpolation() {
        Source::Step => Interpolation::Step,
        Source::Linear => Interpolation::Linear,
        Source::CubicSpline => {
            return Err(format!(
                "{title}: CUBICSPLINE interpolation is not supported; use LINEAR or STEP"
            ));
        }
    };
    let named = |error: CookError| error.to_string();
    let times: Vec<f32> = read_items(
        &channel.sampler().input(),
        buffers,
        Dimensions::Scalar,
        &title,
    )
    .map_err(named)?;
    if times[0] < 0.0
        || times.iter().any(|time| !time.is_finite())
        || !times.is_sorted_by(|a, b| a < b)
    {
        return Err(format!("{title}: key times are not finite and ascending"));
    }
    let values = read_values(channel, buffers, &title).map_err(named)?;
    let values = match target {
        ChannelTarget::Weights => {
            if values.len() != times.len() * shapes.len() {
                return Err(format!(
                    "{title}: the key width is not the target count: {} values over {} keys, \
                     with {} targets",
                    values.len(),
                    times.len(),
                    shapes.len()
                ));
            }
            if let Some(at) = values.iter().position(|value| !value.is_finite()) {
                return Err(format!(
                    "{title}: the weight of '{}' at key {} is not finite",
                    shapes[at % shapes.len()].name,
                    at / shapes.len()
                ));
            }
            values
        }
        ChannelTarget::Translation(joint)
        | ChannelTarget::Rotation(joint)
        | ChannelTarget::Scale(joint) => {
            joint_values(target, rig.frames[joint as usize], &values, times.len())
                .map_err(|reason| format!("{title}: {reason}"))?
        }
    };
    Ok(ChannelParts {
        target,
        interpolation,
        times,
        values,
    })
}

/// A channel's output as the source gives it, normalized integers turned into floats.
fn read_values(
    channel: &gltf::animation::Channel<'_>,
    buffers: &[buffer::Data],
    what: &str,
) -> Result<Vec<f32>, CookError> {
    use gltf::animation::Property;

    let output = channel.sampler().output();
    let dimensions = match channel.target().property() {
        Property::Translation | Property::Scale => {
            return read_items::<[f32; 3]>(&output, buffers, Dimensions::Vec3, what)
                .map(Vec::into_flattened);
        }
        Property::Rotation => Dimensions::Vec4,
        Property::MorphTargetWeights => Dimensions::Scalar,
    };
    let types = [
        DataType::I8,
        DataType::U8,
        DataType::I16,
        DataType::U16,
        DataType::F32,
    ];
    check_type(&output, dimensions, &types, what)?;
    let reader = channel.reader(|buffer| data(buffers, &buffer));
    match reader.read_outputs() {
        Some(ReadOutputs::Rotations(turns)) => Ok(turns.into_f32().flatten().collect()),
        Some(ReadOutputs::MorphTargetWeights(weights)) => Ok(weights.into_f32().collect()),
        _ => Err(outside(what)),
    }
}

/// A joint channel's values, moved into the joint's parent joint.
fn joint_values(
    target: ChannelTarget,
    frame: Frame,
    values: &[f32],
    keys: usize,
) -> Result<Vec<f32>, &'static str> {
    if values.iter().any(|value| !value.is_finite()) {
        return Err("a value is not finite");
    }
    let width = if matches!(target, ChannelTarget::Rotation(_)) {
        4
    } else {
        3
    };
    if values.len() != keys * width {
        return Err("the values do not match the key times");
    }
    let mut moved = Vec::with_capacity(values.len());
    for key in values.chunks_exact(width) {
        match target {
            ChannelTarget::Rotation(_) => {
                let turn = Quat::from_slice(key);
                if (turn.length_squared() - 1.0).abs() > 0.05 {
                    return Err("a rotation is not a unit quaternion");
                }
                moved.extend((frame.rotation * turn.normalize()).normalize().to_array());
            }
            ChannelTarget::Scale(_) => {
                let scale = Vec3::from_slice(key) * frame.scale;
                if scale.min_element() < MIN_JOINT_SCALE {
                    return Err("a scale is not positive");
                }
                moved.extend(scale.to_array());
            }
            ChannelTarget::Translation(_) | ChannelTarget::Weights => {
                moved.extend(frame.translation(Vec3::from_slice(key)).to_array());
            }
        }
    }
    Ok(moved)
}
