//! What a model is and what is wrong with it, for `thrum view` and `thrum inspect`: its size and the
//! way it faces, what it wears, its bones and clips, and each thing that will look wrong in a game
//! with what mends it.

use std::path::{Path, PathBuf};

use glam::Vec3;
use serde::Serialize;

use crate::{CookError, document::guarded, material::Model, mesh::Primitive, rig::Posed};
use surface::Surface;

mod body;
mod findings;
mod maps;
mod rays;
mod surface;
mod taken;
mod winding;

pub use taken::{Brought, BroughtCamera, BroughtLamp, BroughtMark, BroughtModel, Solidity};

/// What a model is, in metres and seconds.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Appraisal {
    /// The lowest corner of the box it fills as it stands in its file.
    pub low: [f32; 3],
    /// The highest corner of that box.
    pub high: [f32; 3],
    /// The way it faces.
    pub faces: Facing,
    /// How many triangles it has.
    pub triangles: usize,
    /// How many draws it takes: one for each part of a mesh that wears a material.
    pub draws: usize,
    /// What it wears, in the file's order.
    pub materials: Vec<Wears>,
    /// How many bones it has.
    pub bones: usize,
    /// What its bones are taken for.
    pub body: Vec<BodyPart>,
    /// What it plays, in the file's order.
    pub clips: Vec<Plays>,
    /// Why it cannot walk as a `Figure`, when its clips are named as if it should.
    pub cannot_walk: Option<String>,
    /// What will look wrong or needs a look, the gravest first.
    pub findings: Vec<Finding>,
    /// How solid it is in a game. Of a level each model says so.
    pub solid: Option<Solidity>,
    /// What it brings into a scene, for a level file.
    pub level: Option<Brought>,
    /// What a copy that stands is solid by, and the hulls of one that moves, each as a model file.
    #[serde(skip)]
    pub shapes: [Option<Vec<u8>>; 2],
    /// The folder that holds the model and every file it is read from, as a game's `assets` does.
    #[serde(skip)]
    pub root: PathBuf,
    /// The model itself, in that folder.
    #[serde(skip)]
    pub path: PathBuf,
    /// The files it is read from besides its own.
    #[serde(skip)]
    pub files: Vec<PathBuf>,
}

impl Appraisal {
    /// The box it fills as it stands: in its idle, or else in its file.
    fn stood(&self) -> ([f32; 3], [f32; 3]) {
        let idle = self.clips.iter().find(|clip| clip.used_as == "idle");
        idle.map_or((self.low, self.high), |idle| (idle.low, idle.high))
    }
}

/// The way a model faces, as an axis of its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Facing {
    /// `-z`, `+z`, `-x` or `+x`.
    pub way: &'static str,
    /// What says so: `gait`, `feet` or `sides`, or `nothing`, when it is taken to face ahead.
    pub from: &'static str,
}

/// One material that some of the model's triangles wear.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Wears {
    /// The author's name for it, or empty.
    pub name: String,
    /// The mean colour it shows, as `#rrggbb`.
    pub colour: String,
    /// 0 for cloth, wood and skin, 1 for bare metal.
    pub metalness: f32,
    /// 0 for a mirror, 1 for chalk.
    pub roughness: f32,
    /// Whether it shines by itself.
    pub glows: bool,
    /// Whether the back of its triangles is drawn.
    pub two_sided: bool,
    /// Whether its alpha cuts holes into it.
    pub cut_out: bool,
    /// How many triangles wear it.
    pub triangles: usize,
    /// Its pictures.
    pub maps: Vec<Picture>,
}

/// One picture of a material.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Picture {
    /// `colour`, `normal`, `surface` or `emissive`.
    pub role: &'static str,
    /// Its width and height in texels.
    pub size: [u32; 2],
    /// How many texels lie along a metre of the model, or `None` for a picture that is only a table
    /// of colours.
    pub per_metre: Option<f32>,
}

/// Bones that are taken for one part of a body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BodyPart {
    /// `leg`, `arm`, `hand`, `head`, `neck`, `spine`, `tail`, `wing` or `cloth`.
    pub part: &'static str,
    /// Its bones by name, from the body outwards.
    pub bones: Vec<String>,
    /// What it is taken for by: `shape` and gait, or `name`.
    pub from: &'static str,
}

/// One clip.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plays {
    /// Its name, as `ModelAsset` finds it.
    pub name: String,
    /// How long it is.
    pub seconds: f32,
    /// What a `Figure` uses it for, or `own clip`.
    pub used_as: String,
    /// How fast it goes as a gait, in metres a second.
    pub speed: Option<f32>,
    /// Whether its end leads back to its start.
    pub loops: bool,
    /// How high its lowest point is over the ground where it is lowest, for a model that stands.
    pub lowest: f32,
    /// The lowest corner of the box that it fills over its whole length.
    pub low: [f32; 3],
    /// The highest corner of that box.
    pub high: [f32; 3],
}

/// One thing that will look wrong, or that is worth a look.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    /// A word for it that does not change, such as `inside-out`.
    pub about: &'static str,
    /// Whether it is a fault. The others may be meant.
    pub fault: bool,
    /// What is seen, in one sentence.
    pub what: String,
    /// What mends it.
    pub mend: String,
    /// Where most of it is, in the model's own metres.
    pub at: Option<[f32; 3]>,
}

/// What the model at `path`, under the source root `root`, is and what is wrong with it.
///
/// # Errors
/// Reports a file that cannot be read as a model, or that has no triangle.
pub fn appraise(root: &Path, path: &Path) -> Result<Appraisal, CookError> {
    let bytes = crate::fs::read(path)?;
    guarded(|| {
        let model = Model::read(root, path.strip_prefix(root).unwrap_or(path), &bytes)?;
        let (document, buffers) = crate::mesh::open(path)?;
        let parts = crate::mesh::primitives(&document, &buffers, &model)?;
        if parts.is_empty() {
            return Err(CookError::Source("no triangle primitives".into()));
        }
        let posed = crate::rig::posed(path, &model)?;
        let surface = Surface::read(&parts);
        let studies = match &model.level {
            Some(outline) => outline.studies(&document, &buffers, &model, |_, _| None)?,
            None => vec![taken::study(&crate::mesh::everything(
                &document, &buffers, &model,
            )?)],
        };
        let seen = Seen {
            root,
            path,
            document: &document,
            model: &model,
            parts: &parts,
            surface: &surface,
            posed: posed.as_ref(),
            studies: &studies,
        };
        Ok(seen.appraisal())
    })
}

/// A model as it is looked at.
struct Seen<'m> {
    root: &'m Path,
    path: &'m Path,
    document: &'m gltf::Gltf,
    model: &'m Model,
    parts: &'m [Primitive],
    surface: &'m Surface,
    posed: Option<&'m Posed>,
    studies: &'m [crate::solid::Study],
}

impl Seen<'_> {
    fn appraisal(&self) -> Appraisal {
        let materials = self.materials();
        let (body, faces) = self.body();
        let clips = self.clips();
        let gaits = self.posed.and_then(|posed| posed.gaits.as_ref());
        let level = self.model.level.as_ref().map(|outline| &outline.level);
        let mut appraisal = Appraisal {
            low: self.surface.low.to_array(),
            high: self.surface.high.to_array(),
            faces,
            triangles: self.parts.iter().map(|part| part.indices.len() / 3).sum(),
            draws: self.parts.len(),
            materials: materials.iter().map(|(wears, _)| wears.clone()).collect(),
            bones: self
                .posed
                .map_or(0, |posed| posed.skeleton.names.len().saturating_sub(1)),
            body,
            clips,
            cannot_walk: gaits.and_then(|gaits| gaits.missing.clone()),
            findings: Vec::new(),
            solid: self
                .studies
                .first()
                .filter(|_| level.is_none())
                .map(Solidity::of),
            level: level.map(|level| Brought::of(level, self.studies)),
            shapes: taken::pictures(level, self.studies),
            root: self.root.to_owned(),
            path: self.path.to_owned(),
            files: self.files(),
        };
        appraisal.findings = self.findings(&appraisal, &materials);
        appraisal
    }

    fn files(&self) -> Vec<PathBuf> {
        let files = self.model.files();
        files.iter().map(|file| self.root.join(file)).collect()
    }

    /// The name of the node that draws a part, or of its mesh.
    fn drawn_by(&self, part: u32) -> String {
        let node = self.document.nodes().nth(self.parts[part as usize].node);
        node.and_then(|node| {
            let mesh = node.mesh();
            let mesh = mesh.as_ref().and_then(gltf::Mesh::name);
            node.name().or(mesh).map(|name| format!("'{name}'"))
        })
        .unwrap_or_else(|| format!("mesh {}", part + 1))
    }
}

/// The axis of the file that is nearest to `way`.
fn axis(way: Vec3) -> &'static str {
    match crate::figure::straight(way) {
        Vec3::Z => "+z",
        Vec3::X => "+x",
        Vec3::NEG_X => "-x",
        _ => "-z",
    }
}

#[cfg(test)]
mod tests;
