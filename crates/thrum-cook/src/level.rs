//! A whole place from one glTF file: `village.level.glb` is the level `village`.
//!
//! Every object of the file becomes a thing with its name, its place and the properties its maker
//! gave it: a copy of a model, a lamp, a camera, or a mark where it is none of these. Objects that
//! share a mesh share one model, which is cooked once under `village#<mesh>`, so a street of two
//! hundred houses is a few models and two hundred places. An object that is mirrored or slanted
//! cannot be a turned and sized copy, so its mesh is cooked once more as it stands.
//!
//! The rules read the outline of a level from [`thrum_scenery`]. The pictures of its models are
//! cooked like any other model's.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use glam::{Mat3, Mat4, Quat, Vec3};
use gltf::Node;
use serde_json::Value as Json;
use thrum_asset::ContentHash;
use thrum_scenery::{Kind, Lamp, Level, LevelModel, Place, Solids, Thing, Value, Wish};

use crate::CookError;
use crate::material::Model;
use crate::mesh::{self, Primitive};
use crate::solid::{self, Form, Part, Role};

#[cfg(test)]
mod tests;

const LAMPS: &str = "KHR_lights_punctual";
const COPIES: &str = "EXT_mesh_gpu_instancing";
/// How far from a right angle or from its true size an exporter's rounding leaves an axis.
const ROUNDING: f32 = 1e-4;

/// Whether a file is a level, and not one model.
pub(crate) fn is_level(path: &Path) -> bool {
    let stem = path.file_stem().map(Path::new);
    crate::sheet::sdk::model::has_model_extension(path)
        && stem
            .and_then(Path::extension)
            .is_some_and(|kind| kind.eq_ignore_ascii_case("level"))
}

/// A path without its extension, and without what says that it is a level.
pub(crate) fn stem(path: &Path) -> PathBuf {
    let stem = path.with_extension("");
    if is_level(path) {
        stem.with_extension("")
    } else {
        stem
    }
}

/// One model of a level: a mesh of the file, as it is or as an object that cannot be a copy has it.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    /// What follows the level's name and `#` in the model's.
    pub(crate) name: String,
    mesh: usize,
    /// What a mirrored or slanted object does to the mesh.
    baked: Option<Mat4>,
    pub(crate) drawn: bool,
    /// Its geometry and what it wears, for the picture.
    pub(crate) print: ContentHash,
}

/// What a level file holds.
#[derive(Clone, Debug, Default)]
pub(crate) struct Outline {
    pub(crate) level: Level,
    pub(crate) pieces: Vec<Piece>,
    /// How solid each piece is, in their order.
    solids: Vec<Vec<Shape>>,
    /// What is left out or taken another way, one sentence each.
    pub(crate) notes: Vec<String>,
}

/// A shape that a piece is solid by: a mesh of the file, where it lies about the piece.
#[derive(Clone, Debug)]
struct Shape {
    mesh: usize,
    at: Mat4,
    role: Role,
}

/// An object that is only solid, while it is not known whose shape it is.
struct Unseen {
    name: String,
    whose: String,
    /// The thing it hangs under, where that is a model.
    parent: Option<usize>,
    mesh: usize,
    form: Form,
    world: Mat4,
    under: Vec<String>,
}

struct Reader<'a> {
    document: &'a gltf::Gltf,
    buffers: &'a [gltf::buffer::Data],
    out: Outline,
    /// The place of each piece in the list, by its mesh and what was baked into it.
    known: HashMap<(usize, Option<[u32; 9]>), u32>,
    /// Where each model stands, and the mesh's frame there, by the place of its thing.
    stands: BTreeMap<usize, Mat4>,
    unseen: Vec<Unseen>,
    lamps: Vec<Json>,
}

/// Read the level in a document. `model` is what the file says of its materials.
pub(crate) fn read(
    name: &str,
    document: &gltf::Gltf,
    buffers: &[gltf::buffer::Data],
    model: &Model,
) -> Result<Outline, CookError> {
    let lamps = document
        .extension_value(LAMPS)
        .and_then(|value| value.get("lights")?.as_array().cloned())
        .unwrap_or_default();
    let mut reader = Reader {
        document,
        buffers,
        out: Outline {
            level: Level {
                name: name.to_owned(),
                ..Level::default()
            },
            ..Outline::default()
        },
        known: HashMap::new(),
        stands: BTreeMap::new(),
        unseen: Vec::new(),
        lamps,
    };
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    for node in scene.iter().flat_map(gltf::Scene::nodes) {
        reader.walk(&node, Mat4::IDENTITY, &mut Vec::new(), None)?;
    }
    if document.animations().len() > 0 {
        reader.note(
            "its clips are left out, because a level stands still; give what moves a model file of \
             its own, and spawn it at a mark"
                .to_owned(),
        );
    }
    reader.whose()?;
    let mut out = reader.out;
    if out.level.things.is_empty() {
        return Err(CookError::Unreadable {
            reason: "there is no object in it".into(),
            remedy: "Export the objects of the scene, and not only what is selected",
        });
    }
    for (index, piece) in out.pieces.iter_mut().enumerate() {
        let primitives = piece.primitives(document, buffers, model)?;
        let corners = primitives.iter().flat_map(|part| {
            let corner = |&index: &u32| Vec3::from(part.vertices[index as usize].position);
            part.indices.iter().map(corner)
        });
        let (low, high) = corners.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        if !low.is_finite() || !high.is_finite() {
            return Err(CookError::Unreadable {
                reason: format!(
                    "a corner of the mesh '{}' lies endlessly far away",
                    piece.name
                ),
                remedy: "Move or delete that vertex, and export it again",
            });
        }
        piece.print = print(&primitives, model);
        out.level.models.push(LevelModel {
            name: format!("{name}#{}", piece.name),
            low: low.to_array(),
            high: high.to_array(),
            drawn: piece.drawn,
        });
        debug_assert_eq!(index + 1, out.level.models.len(), "a model for each piece");
    }
    Ok(out)
}

/// One number for geometry and what it wears.
fn print(primitives: &[Primitive], model: &Model) -> ContentHash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"level model v1\0");
    for part in primitives {
        hasher.update(&(part.vertices.len() as u64).to_le_bytes());
        hasher.update(bytemuck::cast_slice(&part.vertices));
        hasher.update(bytemuck::cast_slice(&part.indices));
        let worn = model.materials().get(part.material as usize);
        hasher.update(format!("{worn:?}").as_bytes());
    }
    ContentHash::from_bytes(*hasher.finalize().as_bytes())
}

impl Piece {
    fn primitives(
        &self,
        document: &gltf::Gltf,
        buffers: &[gltf::buffer::Data],
        model: &Model,
    ) -> Result<Vec<Primitive>, CookError> {
        let mesh = document.meshes().nth(self.mesh).expect("a mesh it named");
        let as_it_stands = self.baked.unwrap_or(Mat4::IDENTITY);
        mesh::of_mesh(&mesh, as_it_stands, buffers, model, Role::Looks)
    }

    /// Its picture, as any model's mesh product, which names only the materials it wears.
    pub(crate) fn cook(
        &self,
        document: &gltf::Gltf,
        buffers: &[gltf::buffer::Data],
        model: &Model,
    ) -> Result<Vec<u8>, CookError> {
        let mut primitives = self.primitives(document, buffers, model)?;
        let worn: std::collections::BTreeSet<_> =
            primitives.iter().map(|part| part.material).collect();
        for part in &mut primitives {
            let place = worn.range(..part.material).count();
            part.material = u32::try_from(place).expect("fewer materials than numbers");
        }
        mesh::build(primitives, &model.wearing(&worn))
    }
}

impl Outline {
    /// How solid each model of the level is, with what its maker may want to know. `known` finds
    /// what was worked out before, by what it was made from.
    pub(crate) fn studies<'k>(
        &self,
        document: &gltf::Gltf,
        buffers: &[gltf::buffer::Data],
        model: &Model,
        known: impl Fn(&str, u64) -> Option<&'k Solids> + Sync,
    ) -> Result<Vec<solid::Study>, CookError> {
        use rayon::prelude::*;
        self.solids
            .par_iter()
            .zip(&self.level.models)
            .map(|(shapes, named)| {
                let mut parts = Vec::new();
                let mut hasher = solid::printer();
                for shape in shapes {
                    let mesh = document.meshes().nth(shape.mesh).expect("a mesh it named");
                    let primitives = mesh::of_mesh(&mesh, shape.at, buffers, model, shape.role)?;
                    let mut own = Part::of(&primitives);
                    for part in &mut own {
                        part.axes = shape.at;
                    }
                    parts.extend(own);
                }
                solid::print(&mut hasher, &parts);
                let source = solid::printed(&hasher);
                if let Some(solids) = known(&named.name, source) {
                    return Ok(solid::Study::known(solids, source));
                }
                let mut study = solid::study(&named.name, &parts);
                study.solids.source = source;
                Ok(study)
            })
            .collect()
    }
}

impl Reader<'_> {
    fn note(&mut self, note: String) {
        if !self.out.notes.contains(&note) {
            self.out.notes.push(note);
        }
    }

    fn walk(
        &mut self,
        node: &Node<'_>,
        above: Mat4,
        under: &mut Vec<String>,
        parent: Option<usize>,
    ) -> Result<(), CookError> {
        let (role, odd) = solid::role(node);
        if let Some(odd) = odd {
            self.note(odd);
        }
        if role == Role::Out {
            return Ok(());
        }
        let world = above * Mat4::from_cols_array_2d(&node.transform().matrix());
        let name = node
            .name()
            .map_or_else(|| format!("object {}", node.index()), ToOwned::to_owned);
        if !world.is_finite() {
            return Err(CookError::Unreadable {
                reason: format!("the place of the object '{name}' is not a number"),
                remedy: "Clear its place, turn and scale in Blender, and set them again",
            });
        }
        let first = self.out.level.things.len();
        self.object(node, &name, role, world, under, parent)?;
        let made = self.out.level.things.get(first).map(|_| first);
        let holds = self.stands.contains_key(&first).then_some(first);
        // Older exporters turn a lamp by a node of its own, which has no name to its maker.
        let turned = made.is_none() && name.ends_with("_Orientation");
        if !turned {
            under.push(name);
        }
        for child in node.children() {
            self.walk(&child, world, under, holds.or(parent))?;
        }
        if !turned {
            under.pop();
        }
        Ok(())
    }

    fn object(
        &mut self,
        node: &Node<'_>,
        name: &str,
        role: Role,
        world: Mat4,
        under: &[String],
        parent: Option<usize>,
    ) -> Result<(), CookError> {
        let mesh = node.mesh();
        if let (Some(mesh), Role::Unseen(form)) = (&mesh, role) {
            self.unseen.push(Unseen {
                name: name.to_owned(),
                whose: solid::named(name).1.to_owned(),
                parent,
                mesh: mesh.index(),
                form,
                world,
                under: under.to_vec(),
            });
            return Ok(());
        }
        let values = self.values(node, name);
        let lamp = node
            .extension_value(LAMPS)
            .and_then(|value| usize::try_from(value.get("light")?.as_u64()?).ok());
        let mut found = false;
        if let Some(mesh) = &mesh {
            found = true;
            if node.skin().is_some() {
                self.note(format!(
                    "'{name}' has bones and is left out, because a level stands still; give it a \
                     model file of its own, and spawn it at a mark"
                ));
            } else {
                let wish = match role {
                    Role::Air => Wish::Nothing,
                    Role::Marked(Form::Box) => Wish::Box,
                    _ => Wish::AsItLooks,
                };
                for world in self.copies(node, name, world)? {
                    let Some((model, place)) = self.piece(mesh, name, world, role, true) else {
                        continue;
                    };
                    self.stands
                        .insert(self.out.level.things.len(), self.frame(model, place));
                    self.push(
                        name,
                        under,
                        place,
                        Kind::Model { model, solid: wish },
                        &values,
                    );
                }
            }
        }
        if let Some(lamp) = lamp {
            found = true;
            // The name of an older exporter's node for the turn alone means nothing.
            let (name, under) = match (name.strip_suffix("_Orientation"), under.split_last()) {
                (Some(own), Some((last, rest))) if own == last => (own, rest),
                _ => (name, under),
            };
            if let Some(lamp) = self.lamp(lamp, name) {
                let place = placed(world).unwrap_or_default();
                let under = under.to_vec();
                self.push(name, &under, place, Kind::Lamp(lamp), &values);
            }
        }
        if let Some(camera) = node.camera() {
            found = true;
            match camera.projection() {
                gltf::camera::Projection::Perspective(eye) => {
                    let kind = Kind::Camera {
                        tall: eye.yfov(),
                        near: eye.znear(),
                    };
                    self.push(
                        name,
                        under,
                        placed(world).unwrap_or_default(),
                        kind,
                        &values,
                    );
                }
                gltf::camera::Projection::Orthographic(_) => self.note(format!(
                    "the camera '{name}' sees without perspective and is left out; make it a \
                     perspective camera"
                )),
            }
        }
        let turns_a_lamp = name.ends_with("_Orientation")
            || node.children().any(|child| {
                child.extension_value(LAMPS).is_some()
                    && child.name() == Some(&format!("{name}_Orientation"))
            });
        if !found && !turns_a_lamp {
            let place = placed(world).unwrap_or_else(|| Place {
                at: world.w_axis.truncate().to_array(),
                ..Place::default()
            });
            self.push(name, under, place, Kind::Mark, &values);
        }
        Ok(())
    }

    fn push(
        &mut self,
        name: &str,
        under: &[String],
        place: Place,
        kind: Kind,
        values: &[(String, Value)],
    ) {
        self.out.level.things.push(Thing {
            name: name.to_owned(),
            under: under.to_vec(),
            place,
            kind,
            values: values.to_vec(),
        });
    }

    /// Where a piece's own frame lies for a thing that stands at `place`.
    fn frame(&self, model: u32, place: Place) -> Mat4 {
        let frame = Mat4::from_scale_rotation_translation(
            place.size.into(),
            Quat::from_array(place.turn),
            place.at.into(),
        );
        debug_assert!((model as usize) < self.out.pieces.len());
        frame
    }

    /// The model that a mesh is at a place in the world, and that place.
    fn piece(
        &mut self,
        mesh: &gltf::Mesh<'_>,
        object: &str,
        world: Mat4,
        role: Role,
        drawn: bool,
    ) -> Option<(u32, Place)> {
        let triangles = |primitive: &gltf::Primitive<'_>| {
            primitive.mode() == gltf::mesh::Mode::Triangles
                && primitive.get(&gltf::Semantic::Positions).is_some()
        };
        if !mesh.primitives().any(|primitive| triangles(&primitive)) {
            self.note(format!(
                "'{object}' has no triangles and is left out; give its mesh faces"
            ));
            return None;
        }
        let axes = Mat3::from_mat4(world);
        let sizes = [axes.x_axis, axes.y_axis, axes.z_axis].map(Vec3::length);
        if sizes.iter().any(|size| *size < 1e-6) {
            self.note(format!(
                "'{object}' has a scale of zero and is left out; give it a size"
            ));
            return None;
        }
        let (baked, place) = match placed(world) {
            Some(place) => (None, place),
            None => (
                Some(Mat4::from_mat3(axes)),
                Place {
                    at: world.w_axis.truncate().to_array(),
                    ..Place::default()
                },
            ),
        };
        // Rounding in the exporter is not another shape.
        let key = baked.map(|baked| {
            let axes = Mat3::from_mat4(baked).to_cols_array();
            axes.map(|value| ((value / ROUNDING).round() * ROUNDING).to_bits())
        });
        if let Some(&known) = self.known.get(&(mesh.index(), key)) {
            self.out.pieces[known as usize].drawn |= drawn;
            return Some((known, place));
        }
        let index = u32::try_from(self.out.pieces.len()).expect("fewer meshes than numbers");
        let own = mesh.name().unwrap_or(object);
        let name = (1..)
            .map(|copy| {
                if copy == 1 {
                    own.to_owned()
                } else {
                    format!("{own}~{copy}")
                }
            })
            .find(|name| self.out.pieces.iter().all(|piece| piece.name != *name))
            .expect("some number is free");
        self.known.insert((mesh.index(), key), index);
        self.out.pieces.push(Piece {
            name,
            mesh: mesh.index(),
            baked,
            drawn,
            print: ContentHash::of(b""),
        });
        // One marked as a box is as solid as it looks to any other copy of its mesh.
        let role = match role {
            Role::Marked(Form::Hull) | Role::Unseen(_) => role,
            _ => Role::Looks,
        };
        self.out.solids.push(vec![Shape {
            mesh: mesh.index(),
            at: baked.unwrap_or(Mat4::IDENTITY),
            role,
        }]);
        Some((index, place))
    }

    /// Give each shape that is only solid to the object it names or hangs under, and let what is
    /// left stand by itself.
    fn whose(&mut self) -> Result<(), CookError> {
        // The things that already lent their shapes to a model, whose other copies share them.
        let mut lent: HashMap<u32, usize> = HashMap::new();
        for shape in std::mem::take(&mut self.unseen) {
            let named = |name: &str| {
                let things = &self.out.level.things;
                self.stands
                    .keys()
                    .copied()
                    .find(|&thing| things[thing].name == name)
            };
            // `UCX_House.001` is of `House.001`, or a second shape of `House`; and so is Unreal's
            // `UCX_House_01`.
            let marked = &shape.name;
            let number = &marked[solid::plain(marked).len()..];
            let part = shape.whose.rsplit_once('_').and_then(|(whose, number)| {
                let digits = number.bytes().all(|byte| byte.is_ascii_digit());
                (digits && !number.is_empty()).then_some(whose)
            });
            let owner = named(&format!("{}{number}", shape.whose))
                .or_else(|| named(&format!("{}{number}", part?)))
                .or_else(|| named(&shape.whose))
                .or_else(|| named(part?))
                .or(shape.parent);
            let Some(owner) = owner else {
                let mesh = self.document.meshes().nth(shape.mesh).expect("its mesh");
                let role = Role::Unseen(shape.form);
                if let Some((model, place)) =
                    self.piece(&mesh, &shape.name, shape.world, role, false)
                {
                    let solid = Wish::Unseen;
                    self.push(
                        &shape.name,
                        &shape.under,
                        place,
                        Kind::Model { model, solid },
                        &[],
                    );
                }
                continue;
            };
            let Kind::Model { model, .. } = self.out.level.things[owner].kind else {
                continue;
            };
            if *lent.entry(model).or_insert(owner) != owner {
                continue;
            }
            let at = self.stands[&owner].inverse() * shape.world;
            let shapes = &mut self.out.solids[model as usize];
            shapes.retain(|own| matches!(own.role, Role::Unseen(_)));
            shapes.push(Shape {
                mesh: shape.mesh,
                at,
                role: Role::Unseen(shape.form),
            });
        }
        Ok(())
    }

    /// Where the copies of an object stand that an exporter wrote as one.
    fn copies(&mut self, node: &Node<'_>, name: &str, world: Mat4) -> Result<Vec<Mat4>, CookError> {
        let Some(copies) = node.extension_value(COPIES) else {
            return Ok(vec![world]);
        };
        let broken = || CookError::Unreadable {
            reason: format!("the places of the copies of '{name}' cannot be read"),
            remedy: "Export it again without GPU instances, or with its instances as objects",
        };
        let accessor = |what: &str| -> Result<Option<gltf::Accessor<'_>>, CookError> {
            let Some(index) = copies.get("attributes").and_then(|own| own.get(what)) else {
                return Ok(None);
            };
            let index = index.as_u64().and_then(|index| usize::try_from(index).ok());
            let found = index.and_then(|index| self.document.accessors().nth(index));
            found.map(Some).ok_or_else(broken)
        };
        let moved = accessor("TRANSLATION")?.map(|own| self.floats::<3>(own).ok_or_else(broken));
        let turned = accessor("ROTATION")?.map(|own| self.floats::<4>(own).ok_or_else(broken));
        let sized = accessor("SCALE")?.map(|own| self.floats::<3>(own).ok_or_else(broken));
        let (moved, turned, sized) = (moved.transpose()?, turned.transpose()?, sized.transpose()?);
        let count = [
            moved.as_ref().map(Vec::len),
            turned.as_ref().map(Vec::len),
            sized.as_ref().map(Vec::len),
        ];
        let count = count.into_iter().flatten().min().unwrap_or(1);
        Ok((0..count)
            .map(|copy| {
                let turn = turned.as_ref().map_or(Quat::IDENTITY, |own| {
                    Quat::from_array(own[copy]).normalize()
                });
                world
                    * Mat4::from_scale_rotation_translation(
                        sized.as_ref().map_or(Vec3::ONE, |own| own[copy].into()),
                        turn,
                        moved.as_ref().map_or(Vec3::ZERO, |own| own[copy].into()),
                    )
            })
            .collect())
    }

    /// The vectors of an accessor, whose whole numbers stand for shares of one.
    fn floats<const N: usize>(&self, accessor: gltf::Accessor<'_>) -> Option<Vec<[f32; N]>> {
        use gltf::accessor::DataType;
        let view = accessor.view()?;
        let bytes = &self.buffers.get(view.buffer().index())?.0;
        let size = accessor.data_type().size();
        let stride = view
            .stride()
            .unwrap_or(size * accessor.dimensions().multiplicity());
        let first = view.offset() + accessor.offset();
        if accessor.dimensions().multiplicity() != N {
            return None;
        }
        (0..accessor.count())
            .map(|entry| {
                let mut out = [0.0; N];
                for (axis, value) in out.iter_mut().enumerate() {
                    let at = first + entry * stride + axis * size;
                    let own = bytes.get(at..at + size)?;
                    *value = match accessor.data_type() {
                        DataType::F32 => f32::from_le_bytes(own.try_into().ok()?),
                        DataType::I16 => {
                            f32::from(i16::from_le_bytes(own.try_into().ok()?)) / 32_767.0
                        }
                        DataType::I8 => f32::from(i8::from_le_bytes([own[0]])) / 127.0,
                        _ => return None,
                    };
                }
                Some(out)
            })
            .collect()
    }

    fn lamp(&mut self, index: usize, name: &str) -> Option<Lamp> {
        let lamp = self.lamps.get(index)?.clone();
        let number = |of: &Json, what: &str| {
            #[expect(clippy::cast_possible_truncation, reason = "a brightness or an angle")]
            let value = of
                .get(what)
                .and_then(Json::as_f64)
                .map(|value| value as f32);
            value.filter(|value| value.is_finite())
        };
        let cone = match lamp.get("type").and_then(Json::as_str) {
            Some("point") => None,
            Some("spot") => {
                let spot = lamp.get("spot").cloned().unwrap_or_default();
                Some([
                    number(&spot, "innerConeAngle").unwrap_or(0.0),
                    number(&spot, "outerConeAngle").unwrap_or(std::f32::consts::FRAC_PI_4),
                ])
            }
            _ => {
                self.note(format!(
                    "'{name}' is a sun and is left out, because the scene has one; say where it \
                     stands with scene.sky(..)"
                ));
                return None;
            }
        };
        let colour = lamp.get("color").and_then(Json::as_array);
        let color = std::array::from_fn(|channel| {
            let own = colour.and_then(|own| own.get(channel)?.as_f64());
            #[expect(clippy::cast_possible_truncation, reason = "a colour's channel")]
            own.map_or(1.0, |own| own.clamp(0.0, 1.0) as f32)
        });
        Some(Lamp {
            color,
            candela: number(&lamp, "intensity").unwrap_or(1.0).max(0.0),
            reach: number(&lamp, "range").filter(|reach| *reach > 0.0),
            cone,
        })
    }

    /// The properties that an object's maker gave it. What a program keeps there for itself starts
    /// with a line.
    fn values(&mut self, node: &Node<'_>, name: &str) -> Vec<(String, Value)> {
        let Some(extras) = node.extras() else {
            return Vec::new();
        };
        match serde_json::from_str::<Json>(extras.get()) {
            Ok(Json::Object(own)) => own
                .iter()
                .filter(|(name, _)| !name.starts_with('_'))
                .filter_map(|(name, value)| Some((name.clone(), property(value, 0)?)))
                .collect(),
            _ => {
                self.note(format!(
                    "the properties of '{name}' are no names with values, and are left out"
                ));
                Vec::new()
            }
        }
    }
}

fn property(value: &Json, depth: usize) -> Option<Value> {
    if depth > 7 {
        return None;
    }
    Some(match value {
        Json::Null => return None,
        Json::Bool(is) => Value::Bool(*is),
        Json::Number(number) => match number.as_i64() {
            Some(whole) => Value::Whole(whole),
            None => Value::Number(number.as_f64()?),
        },
        Json::String(words) => Value::Words(words.clone()),
        Json::Array(list) => Value::List(
            list.iter()
                .filter_map(|value| property(value, depth + 1))
                .collect(),
        ),
        Json::Object(group) => Value::Group(
            group
                .iter()
                .filter_map(|(name, value)| Some((name.clone(), property(value, depth + 1)?)))
                .collect(),
        ),
    })
}

/// A place that puts a copy where a matrix does, or none where the matrix mirrors or slants.
fn placed(world: Mat4) -> Option<Place> {
    let axes = Mat3::from_mat4(world);
    let own = [axes.x_axis, axes.y_axis, axes.z_axis];
    let sizes = own.map(Vec3::length);
    if sizes.iter().any(|size| *size < 1e-6) || axes.determinant() <= 0.0 {
        return None;
    }
    let [x, y, z] = [0, 1, 2].map(|axis| own[axis] / sizes[axis]);
    if [x.dot(y), y.dot(z), z.dot(x)]
        .iter()
        .any(|lean| lean.abs() > ROUNDING * 10.0)
    {
        return None;
    }
    let turn = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
    let turn = if turn.w < 0.0 { -turn } else { turn };
    // Turning back what an exporter turned leaves a rest that is no turn.
    let turn = if turn.w > 1.0 - 1e-6 {
        Quat::IDENTITY
    } else {
        turn
    };
    let snapped = |size: f32| {
        if (size - 1.0).abs() < ROUNDING {
            1.0
        } else {
            size
        }
    };
    Some(Place {
        at: world.w_axis.truncate().to_array(),
        turn: turn.to_array(),
        size: sizes.map(snapped),
    })
}
