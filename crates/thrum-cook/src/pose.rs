//! What a cook makes of a model at one moment, in numbers and in the order of its file, for
//! `thrum inspect --out`.
//!
//! The answer is read out of the cooked products and posed by the runtime's own sampler, and
//! each vertex of the file is looked up in what it became. So a fault of the cook shows in it.

use std::{
    collections::BTreeSet,
    fmt,
    path::{Path, PathBuf},
};

use glam::{Mat3, Mat4, Vec3};
use serde::Serialize;
use thrum_asset::{MeshProduct, ProductBytes, animation::SkinVertex};

use crate::{
    cooker::{classify_source, supported_sources},
    document::guarded,
    inspect::{Bounds3, InspectError},
    mesh::{Read, normal_matrix, unpacked},
    rig,
    weld::Run,
};

/// A model at one moment: +Y up, right-handed and in the metres of the file, as glTF has it.
#[derive(Clone, Debug, Serialize)]
pub struct Pose {
    /// The moment of a clip, or `None` when the model stands as its file rests.
    pub moment: Option<Moment>,
    /// The box around every vertex that a triangle uses.
    pub bounds: Bounds3,
    /// How many vertices the file has, once for each node that draws them.
    pub vertex_count: usize,
    /// How many the cook keeps, after it joined equal ones and left out those of no triangle.
    pub cooked_vertices: usize,
    /// Where each primitive has its vertices, by node and then by primitive as the file has them.
    pub meshes: Vec<PosedMesh>,
    /// The nodes that move or bend something, each after its parent.
    pub joints: Vec<PosedJoint>,
    /// What the cook had to say.
    pub cook: CookWords,
    /// Where each vertex of the file is, primitive after primitive as `meshes` lists them.
    #[serde(skip)]
    pub positions: Vec<[f32; 3]>,
    /// Which way each faces, with a length of one.
    #[serde(skip)]
    pub normals: Vec<[f32; 3]>,
}

/// A moment of a clip, and what sampling the clip does to it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Moment {
    /// The clip's name in a game.
    pub clip: String,
    /// Seconds into the clip.
    pub time: f32,
    /// How many seconds the clip lasts.
    pub length: f32,
    /// The same moment on the clock of the file, whose first key need not lie at zero.
    pub time_in_file: f32,
    /// The samples on both sides of the moment, from 0.
    pub between: [usize; 2],
    /// How far the moment lies from the first of them to the second, from 0 to 1.
    pub along: f32,
    /// How many samples the clip was cooked into, spread evenly over its length.
    pub samples: usize,
    /// How far sampling alone puts the farthest joint, in metres, from where the file's own keys
    /// would put it if they were cooked at this very moment.
    pub joints_off: f32,
    /// The same for the farthest vertex.
    pub vertices_off: f32,
}

/// A node that moves or bends something, where it is at the moment.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PosedJoint {
    /// Its name in the file.
    pub name: Option<String>,
    /// Its index among the nodes of the file.
    pub node: usize,
    /// The joint that it hangs from, by its place in this list.
    pub parent: Option<usize>,
    /// Its place below its parent.
    pub translation: [f32; 3],
    /// Its turn below its parent, as a quaternion in XYZW order.
    pub rotation: [f32; 4],
    /// Its scale below its parent.
    pub scale: [f32; 3],
    /// From its own space to the model's, column after column.
    pub matrix: [f32; 16],
}

/// The vertices of one primitive as one node draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PosedMesh {
    /// The node's index in the file.
    pub node: usize,
    /// The node's name.
    pub node_name: Option<String>,
    /// The mesh's index in the file.
    pub mesh: usize,
    /// The mesh's name.
    pub mesh_name: Option<String>,
    /// The primitive's index in the mesh.
    pub primitive: usize,
    /// The material's index in the file, or `None` for glTF's default one.
    pub material: Option<usize>,
    /// The material's name.
    pub material_name: Option<String>,
    /// Its first vertex in the buffers.
    pub first_vertex: usize,
    /// How many vertices the file has for it.
    pub vertex_count: usize,
    /// How many of them no triangle uses, so that a game does not have them. They are posed all the
    /// same.
    pub unused: usize,
}

/// What the cook had to say of a file, one sentence each.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CookWords {
    /// What could not be cooked, so that a game goes without it.
    pub failed: Vec<String>,
    /// What the file has and the cook leaves out whole. It has no vertices here.
    pub refused: Vec<String>,
    /// What is drawn another way than the file asks for.
    pub notes: Vec<String>,
}

/// Why a model has no such pose.
#[derive(Debug)]
pub enum PoseError {
    /// The file cannot be read, or not as a model.
    File(InspectError),
    /// The file is of another kind than a model.
    NoModel {
        /// The file.
        path: PathBuf,
        /// What it is instead, by its name.
        is: &'static str,
        /// The patterns of the files that have a pose.
        supported: &'static [&'static str],
    },
    /// The model plays no clip by that name.
    NoClip {
        /// The name that was asked for.
        asked: String,
        /// The clips that it plays.
        clips: Vec<String>,
        /// The clips that its file has and that the cook leaves out.
        left_out: Vec<String>,
        /// Why the cook leaves them out, where that is what stands in the way.
        why: Vec<String>,
    },
    /// The moment is no moment of the clip.
    NoMoment {
        /// The clip.
        clip: String,
        /// The time that was asked for, in seconds.
        asked: f32,
        /// How long the clip is.
        length: f32,
    },
}

impl fmt::Display for PoseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(error) => error.fmt(f),
            Self::NoModel {
                path,
                is,
                supported,
            } => write!(
                f,
                "{} is {is}, and a pose needs a model: {}",
                path.display(),
                supported.join(" or ")
            ),
            Self::NoClip {
                asked,
                clips,
                left_out,
                why,
            } => {
                if left_out.contains(asked) {
                    write!(
                        f,
                        "the file has a clip '{asked}', and Thrum does not play it"
                    )?;
                } else {
                    write!(f, "there is no clip '{asked}'")?;
                }
                if !why.is_empty() {
                    write!(f, ": {}", why.join("; "))?;
                }
                match &clips[..] {
                    [] if left_out.is_empty() => f.write_str(". The file has none")?,
                    [] if !left_out.contains(asked) => {
                        write!(
                            f,
                            ". Thrum plays none of the file's: {}",
                            left_out.join(", ")
                        )?;
                    }
                    [] => {}
                    clips => return write!(f, ". The model has {}", clips.join(", ")),
                }
                f.write_str(". Leave the clip out for the model as it rests")
            }
            Self::NoMoment {
                clip,
                asked,
                length,
            } => write!(
                f,
                "the clip '{clip}' goes from 0 to {length:.3} s, and {asked} s is no moment of it"
            ),
        }
    }
}

impl std::error::Error for PoseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File(error) => Some(error),
            _ => None,
        }
    }
}

impl From<InspectError> for PoseError {
    fn from(error: InspectError) -> Self {
        Self::File(error)
    }
}

/// The model at `path` at a moment of a clip, by the clip's name and seconds, or else as its file
/// rests. It writes nothing.
///
/// # Errors
/// As [`Posable::open`] and [`Posable::pose`].
pub fn pose(path: &Path, clip: Option<(&str, f32)>) -> Result<Pose, PoseError> {
    Posable::open(path)?.pose(clip)
}

/// A model that was cooked once, to be posed at as many moments as anybody asks for.
pub struct Posable {
    read: Read,
    /// What moves it, or why that cannot be cooked. `None` for a model without a clip.
    rig: Option<Result<rig::Rig, String>>,
    words: CookWords,
}

impl fmt::Debug for Posable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Posable")
            .field("path", &self.read.path)
            .field("clips", &self.clips())
            .finish_non_exhaustive()
    }
}

impl Posable {
    /// Read and cook the model at `path`. It writes nothing.
    ///
    /// # Errors
    /// Reports a file that is no model, or that cannot be read as one.
    pub fn open(path: &Path) -> Result<Self, PoseError> {
        is_a_model(path)?;
        let opened = guarded(|| Ok(Self::cook(path)));
        opened.unwrap_or_else(|stopped| Err(invalid(path, &stopped).into()))
    }

    fn cook(path: &Path) -> Result<Self, PoseError> {
        let read = crate::mesh::read(path)?;
        let mut words = CookWords {
            notes: read.model.notes.clone(),
            ..CookWords::default()
        };
        let pictures = read.pictures_missing.iter();
        words.notes.extend(pictures.map(|picture| {
            let name = &picture.path;
            format!("its image {name} is missing, so what wears it is drawn without it")
        }));
        let moves = !read.model.clips.is_empty();
        let rig = moves.then(|| rig::cook(&read.path, &read.model));
        match &rig {
            None => {}
            Some(Ok(rig)) => words.notes.extend(rig.notes.iter().cloned()),
            Some(Err(why)) => words.failed.push(format!(
                "its clips cannot be cooked, so it only stands: {why}"
            )),
        }
        Ok(Self {
            read,
            rig: rig.map(|rig| rig.map_err(|why| why.to_string())),
            words,
        })
    }

    /// The names of its clips.
    #[must_use]
    pub fn clips(&self) -> Vec<&str> {
        self.read.model.clip_names()
    }

    /// The model at a moment of a clip, by the clip's name and seconds, or else as its file rests.
    ///
    /// # Errors
    /// Reports a clip that it lacks, a moment outside the clip, and what cannot be cooked.
    pub fn pose(&self, clip: Option<(&str, f32)>) -> Result<Pose, PoseError> {
        let posed = guarded(|| Ok(self.posed(clip)));
        posed.unwrap_or_else(|stopped| Err(invalid(&self.read.path, &stopped).into()))
    }

    fn posed(&self, clip: Option<(&str, f32)>) -> Result<Pose, PoseError> {
        let (joints, moment, vertices) = match clip {
            Some((name, at)) => self.in_clip(name, at)?,
            None => self.at_rest()?,
        };
        self.in_file_order(joints, moment, &vertices)
    }

    fn at_rest(&self) -> Result<Parts, InspectError> {
        let Read {
            path,
            document,
            model,
            ..
        } = &self.read;
        let (bytes, became) =
            crate::mesh::cook_told(path, model).map_err(|error| invalid(path, &error))?;
        let product = MeshProduct::open(ProductBytes::copy_from(&bytes))
            .map_err(|error| invalid(path, &error))?;
        let stored = product.positions().iter().zip(product.attributes());
        let stored = stored.map(|(at, own)| (Vec3::from(*at), unpacked(own.normal_oct)));
        let unused = became.unused.iter();
        let unused = unused.map(|v| (Vec3::from(v.position), Vec3::from(v.normal)));
        let vertices = Vertices {
            cooked: product.positions().len(),
            posed: stored.chain(unused).collect(),
            became: became.to,
            runs: became.runs,
        };
        Ok((rig::pose::at_rest(document, model), None, vertices))
    }

    fn in_clip(&self, name: &str, at: f32) -> Result<Parts, PoseError> {
        let Read {
            path,
            document,
            buffers,
            model,
            ..
        } = &self.read;
        let index = model.clips.iter().position(|clip| clip.name == name.trim());
        let (Some(index), Some(rig)) = (index, &self.rig) else {
            return Err(self.no_clip(name.trim()));
        };
        let rig = rig.as_ref().map_err(|why| invalid(path, why))?;
        let bent = rig::pose::in_clip((document, buffers), model, rig, (index, at))
            .map_err(|error| invalid(path, &error))?;
        let mut bent = bent.map_err(|length| PoseError::NoMoment {
            clip: model.clips[index].name.clone(),
            asked: at,
            length,
        })?;
        let skin = bent.product.skin().vertices();
        let every = || skin.iter().chain(&rig.became.unused);
        let posed: Vec<_> = every().map(|vertex| bend(vertex, &bent.palette)).collect();
        let keyed = every().map(|vertex| bend(vertex, &bent.keyed).0);
        let off = posed.iter().zip(keyed).map(|((at, _), by)| at.distance(by));
        bent.moment.vertices_off = off.fold(0.0, f32::max);
        let vertices = Vertices {
            runs: rig.became.runs.clone(),
            became: rig.became.to.clone(),
            cooked: skin.len(),
            posed,
        };
        Ok((bent.joints, Some(bent.moment), vertices))
    }

    /// The refusal of a clip that it does not play, with the cook's reason if the file has it.
    fn no_clip(&self, asked: &str) -> PoseError {
        let model = &self.read.model;
        let left_out = rig::clips_left_out(&self.read.document, &model.clips);
        let there = left_out.iter().any(|name| name == asked);
        let mut why = Vec::new();
        if there || model.clips.is_empty() {
            let notes = model.clip_notes.iter();
            let its = notes.filter(|note| note.clip.as_deref().is_none_or(|clip| clip == asked));
            why.extend(its.map(|note| note.why.clone()));
        }
        if there && !rig::draws_anything(&self.read.document) {
            let nothing = "it draws nothing, so its clips have no vertices to move. Ask for a \
                           model that borrows them";
            return invalid(&self.read.path, &nothing).into();
        }
        if there && why.is_empty() {
            why.push("it moves nothing".to_owned());
        }
        PoseError::NoClip {
            asked: asked.to_owned(),
            clips: self.clips().into_iter().map(str::to_owned).collect(),
            left_out,
            why,
        }
    }

    fn in_file_order(
        &self,
        joints: Vec<PosedJoint>,
        moment: Option<Moment>,
        vertices: &Vertices,
    ) -> Result<Pose, PoseError> {
        let (path, document) = (&self.read.path, &self.read.document);
        let mut words = self.words.clone();
        let runs = vertices.in_file_order();
        words.refused = left_out(document, &vertices.runs);
        let nowhere = |(at, _): &&(Vec3, Vec3)| !at.is_finite();
        let nowhere = vertices.posed.iter().filter(nowhere).count();
        if nowhere > 0 {
            words.notes.push(format!(
                "{nowhere} of its vertices lie at no number (NaN or infinite), and the box leaves \
                 them out; export the mesh again"
            ));
        }
        let used = vertices.posed[..vertices.cooked].iter();
        let bounds = Bounds3::from_points(used.map(|(at, _)| at.to_array()))
            .ok_or_else(|| invalid(path, &"no triangle primitives"))?;
        let mut answer = Pose {
            moment,
            bounds,
            vertex_count: vertices.became.len(),
            cooked_vertices: vertices.cooked,
            meshes: Vec::with_capacity(runs.len()),
            joints,
            cook: words,
            positions: Vec::with_capacity(vertices.became.len()),
            normals: Vec::with_capacity(vertices.became.len()),
        };
        let nodes: Vec<_> = document.nodes().collect();
        for (run, became) in runs {
            let mesh = nodes[run.node].mesh();
            let mut primitives = mesh.iter().flat_map(gltf::Mesh::primitives);
            let (Some(mesh), Some(primitive)) = (&mesh, primitives.nth(run.primitive)) else {
                continue;
            };
            let material = primitive.material();
            let owned = |name: Option<&str>| name.map(str::to_owned);
            answer.meshes.push(PosedMesh {
                node: run.node,
                node_name: owned(nodes[run.node].name()),
                mesh: mesh.index(),
                mesh_name: owned(mesh.name()),
                primitive: run.primitive,
                material: material.index(),
                material_name: owned(material.name()),
                first_vertex: answer.positions.len(),
                vertex_count: run.count,
                unused: became
                    .iter()
                    .filter(|&&vertex| vertex as usize >= vertices.cooked)
                    .count(),
            });
            for &vertex in became {
                let (at, normal) = vertices.posed[vertex as usize];
                answer.positions.push(at.to_array());
                answer.normals.push(normal.to_array());
            }
        }
        Ok(answer)
    }
}

/// Refuse what is no file, or no model by its name.
fn is_a_model(path: &Path) -> Result<(), PoseError> {
    crate::inspect::file(path)?;
    let kind = classify_source(path).map(|spec| spec.kind);
    let is = match kind {
        Some("mesh") => return Ok(()),
        Some("texture" | "soil") => "a picture",
        Some("animation_rig") => "a rig",
        Some("ragdoll_rig") => "a ragdoll",
        Some("locomotion_set") => "a set of walks",
        Some("face") => "a face head by its name (*.face.*), which stands by its shapes",
        Some("sprite_sheet") => "a sprite sheet",
        Some("volume") => "a volume",
        Some("font") => "a font",
        Some("sound" | "music") => "a sound",
        _ => "of another kind",
    };
    let models = supported_sources().into_iter();
    let models = models.filter(|spec| spec.kind == "mesh");
    Err(PoseError::NoModel {
        path: path.to_path_buf(),
        is,
        supported: models.map(|spec| spec.patterns).next().unwrap_or(&[]),
    })
}

fn invalid(path: &Path, reason: &dyn fmt::Display) -> InspectError {
    InspectError::InvalidSource {
        path: path.to_path_buf(),
        reason: reason.to_string(),
    }
}

/// The joints, the moment and the vertices of a pose.
type Parts = (Vec<PosedJoint>, Option<Moment>, Vertices);

/// The posed vertices of a product, and which of them each vertex of the file is.
struct Vertices {
    runs: Vec<Run>,
    became: Vec<u32>,
    /// How many the product has. Those behind them are the file's alone.
    cooked: usize,
    posed: Vec<(Vec3, Vec3)>,
}

impl Vertices {
    /// Each run with what its vertices became, by node and then by primitive.
    fn in_file_order(&self) -> Vec<(Run, &[u32])> {
        let mut rest = &self.became[..];
        let mut runs: Vec<_> = self
            .runs
            .iter()
            .map(|run| {
                let (own, others) = rest.split_at(run.count);
                rest = others;
                (*run, own)
            })
            .collect();
        runs.sort_by_key(|(run, _)| (run.node, run.primitive));
        runs
    }
}

/// Where a skin's vertex is and which way it faces, as the vertex stage works it out.
fn bend(vertex: &SkinVertex, palette: &[Mat4]) -> (Vec3, Vec3) {
    let shares = vertex.joints.iter().zip(vertex.weights);
    let by = shares.fold(Mat4::ZERO, |sum, (joint, weight)| {
        sum + palette[*joint as usize] * weight
    });
    let normal = Vec3::from(vertex.normal);
    let turned = normal_matrix(Mat3::from_mat4(by)) * normal;
    (
        by.transform_point3(vertex.position.into()),
        turned.normalize_or(normal),
    )
}

/// What of the file no run holds, and why.
fn left_out(document: &gltf::Gltf, runs: &[Run]) -> Vec<String> {
    let held: BTreeSet<_> = runs.iter().map(|run| (run.node, run.primitive)).collect();
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    let mut shown = BTreeSet::new();
    let mut open: Vec<_> = scene.iter().flat_map(gltf::Scene::nodes).collect();
    while let Some(node) = open.pop() {
        shown.insert(node.index());
        open.extend(node.children());
    }
    let label = |name: Option<&str>, index: usize| {
        name.map_or_else(|| index.to_string(), |name| format!("'{name}'"))
    };
    let mut told = Vec::new();
    let mut drawn = BTreeSet::new();
    for node in document.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        drawn.insert(mesh.index());
        let node_label = label(node.name(), node.index());
        if !shown.contains(&node.index()) {
            told.push(format!(
                "the mesh of node {node_label} is not in the file's scene"
            ));
            continue;
        }
        for primitive in mesh.primitives() {
            if held.contains(&(node.index(), primitive.index())) {
                continue;
            }
            let why = match primitive.mode() {
                gltf::mesh::Mode::Triangles => "it has no triangle".to_owned(),
                other => format!("it is made of {other:?}, and Thrum draws Triangles"),
            };
            told.push(format!(
                "primitive {} of node {node_label} is left out: {why}",
                primitive.index()
            ));
        }
    }
    for mesh in document.meshes() {
        if !drawn.contains(&mesh.index()) {
            let mesh = label(mesh.name(), mesh.index());
            told.push(format!("no node draws the mesh {mesh}"));
        }
    }
    told
}
