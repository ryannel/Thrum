//! Clips that a model borrows from other files with its skeleton, as packs ship them.
//!
//! The joints' turns come from the file with the motion and their places from the model's own rest,
//! so a tall person and a short one walk by one clip. Only what carries the hips moves, by as much
//! more or less as the model's legs are longer or shorter.

use std::collections::BTreeMap;
use std::path::Path;

use glam::{Mat4, Quat, Vec3};

use super::{ClipName, Keys, Layout, Local, Track, unit};
use crate::CookError;
use crate::figure::file::{self, FigureFile};
use crate::figure::{NotThere, uses};
use crate::material::{Model, beside};

/// How far a bone's rest may turn from the motion's, in radians: five degrees.
const APART: f32 = 0.0873;
/// How many bones a refusal names.
const NAMED: usize = 3;

const SAME: &str = "Use a motion file made for this model's skeleton, or retarget its clips to it";

/// A file whose clips a model borrows, read.
pub(super) struct Lender {
    pub(super) document: gltf::Gltf,
    pub(super) buffers: Vec<gltf::buffer::Data>,
    /// What each of its nodes moves in the model.
    fits: BTreeMap<usize, Fit>,
}

/// How one bone of the motion becomes one of the model.
struct Fit {
    joint: usize,
    /// From the frame above the motion's bone to the one above the model's.
    turn: Quat,
    /// The motion's own rest and the model's, and how much further it goes in the model.
    carries: Option<(Vec3, Vec3, f32)>,
}

/// A bone's name without what tools write differently.
fn plain(name: &str) -> String {
    let name = name.rsplit(':').next().unwrap_or(name);
    let kept = name.chars().filter(|letter| letter.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// The nodes of a file at rest.
struct Tree {
    names: Vec<String>,
    parents: Vec<Option<usize>>,
    locals: Vec<Local>,
    worlds: Vec<Mat4>,
}

impl Tree {
    fn read(document: &gltf::Gltf) -> Self {
        let nodes: Vec<_> = document.nodes().collect();
        let mut tree = Self {
            names: nodes
                .iter()
                .map(|node| node.name().unwrap_or_default().trim().to_owned())
                .collect(),
            parents: vec![None; nodes.len()],
            locals: nodes.iter().map(Local::of).collect(),
            worlds: vec![Mat4::IDENTITY; nodes.len()],
        };
        let mut open: Vec<_> = super::scene_nodes(document)
            .map(|node| (node, None))
            .collect();
        while let Some((node, parent)) = open.pop() {
            let index = node.index();
            tree.parents[index] = parent;
            let above = parent.map_or(Mat4::IDENTITY, |parent: usize| tree.worlds[parent]);
            tree.worlds[index] = above * tree.locals[index].matrix();
            open.extend(node.children().map(|child| (child, Some(index))));
        }
        tree
    }

    /// The nearest node above `node` that `known` has.
    fn up(&self, node: usize, known: impl Fn(usize) -> bool) -> Option<usize> {
        let mut up = self.parents[node];
        while let Some(here) = up.filter(|here| !known(*here)) {
            up = self.parents[here];
        }
        up
    }

    fn turn(&self, node: Option<usize>) -> Quat {
        node.map_or(Quat::IDENTITY, |node| {
            unit(self.worlds[node].to_scale_rotation_translation().1)
        })
    }

    fn scale(&self, node: Option<usize>) -> f32 {
        node.map_or(1.0, |node| self.worlds[node].determinant().abs().cbrt())
    }

    /// The length of the leg over a foot: the two bones above it.
    fn leg(&self, foot: usize) -> Option<f32> {
        let shin = self.parents[foot]?;
        let thigh = self.parents[shin]?;
        let place = |node: usize| self.worlds[node].w_axis.truncate();
        Some(place(thigh).distance(place(shin)) + place(shin).distance(place(foot)))
    }
}

/// Which clips `model`, read from `document` at `path` under `root`, borrows as its `.figure.ron`
/// asks. The files it reads for them join the model's own.
pub(crate) fn borrow(
    root: &Path,
    path: &Path,
    document: &gltf::Gltf,
    model: &mut Model,
) -> Result<(), CookError> {
    let of = file::path(path);
    let place = root.join(&of);
    let text = match crate::fs::read_to_string(&place) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let figure = file::read(&place, &text)?;
    model.buffers.push(of);
    let refuse = |word: &str, reason: String, remedy: &str| {
        file::refuse(&place, &text, word, reason, remedy)
    };
    let own = model.clips.len();
    let mut clips = std::mem::take(&mut model.clips);
    let folder = path.parent().unwrap_or(Path::new(""));
    for (index, motion) in figure.motion.iter().enumerate() {
        let found = beside(folder, motion).filter(|found| root.join(found).is_file());
        let found = found.ok_or_else(|| {
            let reason = format!("it borrows motion from {motion:?}, and there is no such file");
            refuse(motion, reason, "Write its path from this file's folder")
        })?;
        if found == path {
            let reason = format!("{motion:?} is this model itself, whose clips it has already");
            return Err(refuse(motion, reason, "Take it out of `motion`"));
        }
        let (lender, _) = crate::mesh::open(&root.join(&found))?;
        for animation in lender.animations() {
            let name = animation.name().map_or("", str::trim);
            let known = clips.iter().any(|clip: &ClipName| clip.name == name);
            if !name.is_empty() && !known {
                clips.push(ClipName {
                    name: name.to_owned(),
                    animation: animation.index(),
                    from: Some(index),
                });
            }
        }
        model.buffers.push(found.clone());
        let folder = found.parent().unwrap_or(Path::new(""));
        for buffer in lender.buffers() {
            if let gltf::buffer::Source::Uri(uri) = buffer.source()
                && !uri.starts_with("data:")
            {
                model.buffers.extend(beside(folder, uri));
            }
        }
        model.motion.push(root.join(found));
    }
    let names: Vec<&str> = clips.iter().map(|clip| &*clip.name).collect();
    let nobody = |NotThere(clip): NotThere| {
        let has = if names.is_empty() {
            "It has none".to_owned()
        } else {
            format!("Name one of {}", names.join(", "))
        };
        let reason = format!("neither the model nor its motion files have a clip called {clip:?}");
        refuse(&clip, reason, &has)
    };
    let bones: Vec<&str> = document.nodes().filter_map(|node| node.name()).collect();
    for joint in figure.sockets.values() {
        if !bones.iter().any(|bone| bone.trim() == joint) {
            let reason = format!("the model has no joint called {joint:?}");
            return Err(refuse(
                joint,
                reason,
                "Name a joint as the model's file has it",
            ));
        }
    }
    let mut wanted: Vec<usize> = uses(&names, Some(&figure))
        .map_err(nobody)?
        .into_iter()
        .map(|(index, _)| index)
        .collect();
    for clip in &figure.clips {
        let index = names.iter().position(|name| name == clip);
        wanted.push(index.ok_or_else(|| nobody(NotThere(clip.clone())))?);
    }
    let mut index = 0;
    clips.retain(|_| {
        index += 1;
        index <= own || wanted.contains(&(index - 1))
    });
    model.clips = clips;
    model.figure = Some(figure);
    let layout = Layout::read(document, &model.clips);
    for index in 0..model.motion.len() {
        if model.clips.iter().any(|clip| clip.from == Some(index)) {
            let told = |figure: &FigureFile, why: Vec<String>| {
                let motion = &figure.motion[index];
                refuse(motion, apart(motion, &why), SAME)
            };
            let lender = Lender::open(&model.motion[index], document, &layout)?;
            if let (Err(why), Some(figure)) = (lender, &model.figure) {
                return Err(told(figure, why));
            }
        }
    }
    Ok(())
}

fn apart(motion: &str, why: &[String]) -> String {
    format!(
        "the motion in {motion:?} is for another skeleton: {}",
        why.join("; ")
    )
}

/// The files that `model` borrows from, each fitted to its joints.
pub(super) fn lenders(
    model: &Model,
    document: &gltf::Gltf,
    layout: &Layout,
) -> Result<Vec<Lender>, CookError> {
    let motion = model.motion.iter().map(|path| {
        Lender::open(path, document, layout)?
            .map_err(|why| CookError::Source(apart(&path.display().to_string(), &why)))
    });
    motion.collect()
}

impl Lender {
    /// The file at `path` for the model of `document`, or how their skeletons differ.
    fn open(
        path: &Path,
        document: &gltf::Gltf,
        layout: &Layout,
    ) -> Result<Result<Self, Vec<String>>, CookError> {
        let (lent, buffers) = crate::mesh::open(path)?;
        let (own, other) = (Tree::read(document), Tree::read(&lent));
        Ok(fits(layout, &own, &other).map(|fits| Self {
            document: lent,
            buffers,
            fits,
        }))
    }

    /// What `animation` of this file moves in the model.
    pub(super) fn tracks(&self, animation: &gltf::Animation<'_>) -> Vec<Track> {
        let joint = |node: usize| self.fits.get(&node).map(|fit| fit.joint);
        let fit_of: BTreeMap<usize, &Fit> =
            self.fits.values().map(|fit| (fit.joint, fit)).collect();
        super::tracks(animation, &self.buffers, joint)
            .into_iter()
            .filter_map(|mut track| {
                let fit = fit_of.get(&track.joint)?;
                // A cubic key is its value between two tangents, which have no place.
                let spline = track.how == gltf::animation::Interpolation::CubicSpline;
                match &mut track.keys {
                    Keys::Turn(keys) => {
                        for key in keys {
                            *key = fit.turn * *key;
                        }
                    }
                    Keys::Move(keys) => {
                        let (from, to, further) = fit.carries?;
                        for (index, key) in keys.iter_mut().enumerate() {
                            *key = if spline && index % 3 != 1 {
                                fit.turn * *key * further
                            } else {
                                to + fit.turn * (*key - from) * further
                            };
                        }
                    }
                    // The model keeps its own size.
                    Keys::Stretch(_) => return None,
                }
                Some(track)
            })
            .collect()
    }
}

/// Match the bones of two files by name, or say how they differ.
fn fits(layout: &Layout, own: &Tree, other: &Tree) -> Result<BTreeMap<usize, Fit>, Vec<String>> {
    let named: BTreeMap<String, usize> = other
        .names
        .iter()
        .enumerate()
        .filter(|(_, name)| !name.is_empty())
        .map(|(node, name)| (plain(name), node))
        .collect();
    // The model's node, the motion's and the joint, for each bone that both have.
    let mut pairs = BTreeMap::<usize, (usize, usize)>::new();
    let mut lost = Vec::new();
    for (index, bone) in layout.bones.iter().enumerate() {
        let name = &own.names[bone.node];
        match named.get(&plain(name)) {
            Some(&node) if !name.is_empty() => {
                pairs.insert(bone.node, (node, index + 1));
            }
            _ => lost.push(format!("it has no bone {name:?}")),
        }
    }
    if 2 * pairs.len() < layout.bones.len() {
        lost.truncate(NAMED);
        return Err(lost);
    }
    let lent: BTreeMap<usize, usize> = pairs.iter().map(|(own, (node, _))| (*node, *own)).collect();
    let foot = |node: &usize| {
        let name = plain(&own.names[*node]);
        name.contains("foot") || name.contains("ankle")
    };
    let feet: Vec<usize> = pairs.keys().copied().filter(foot).collect();
    let legs: Vec<f32> = feet
        .iter()
        .filter_map(|foot| Some(own.leg(*foot)? / other.leg(pairs[foot].0)?))
        .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
        .collect();
    let longer = if legs.is_empty() {
        1.0
    } else {
        legs.iter().sum::<f32>() / legs.len() as f32
    };
    // What carries the hips is over both feet.
    let over = |node: usize, foot: usize| {
        let mut up = own.parents[foot];
        while let Some(here) = up.filter(|here| *here != node) {
            up = own.parents[here];
        }
        up.is_some()
    };
    let mut fits = BTreeMap::new();
    let mut differ = Vec::new();
    for (&node, &(lender, joint)) in &pairs {
        let name = &own.names[node];
        let above = own.up(node, |up| pairs.contains_key(&up));
        let lent_above = other.up(lender, |up| lent.contains_key(&up));
        if above != lent_above.map(|up| lent[&up]) {
            let hangs = |tree: &Tree, up: Option<usize>| {
                up.map_or_else(
                    || "nothing".to_owned(),
                    |up| format!("{:?}", tree.names[up]),
                )
            };
            differ.push(format!(
                "its bone {name:?} hangs from {} and the model's from {}",
                hangs(other, lent_above),
                hangs(own, above)
            ));
            continue;
        }
        // From the nearest bone that both have to the node right over this one.
        let between = |tree: &Tree, node: usize, above: Option<usize>| {
            tree.turn(above).inverse() * tree.turn(tree.parents[node])
        };
        let turn = between(own, node, above).inverse() * between(other, lender, lent_above);
        let rests = (turn * unit(other.locals[lender].1)).angle_between(unit(own.locals[node].1));
        if rests > APART {
            differ.push(format!(
                "its bone {name:?} rests {:.0} degrees from the model's",
                rests.to_degrees()
            ));
            continue;
        }
        let carries = feet.is_empty() || feet.iter().all(|foot| over(node, *foot));
        let units = other.scale(other.parents[lender]) / own.scale(own.parents[node]).max(1e-9);
        let places = (other.locals[lender].0, own.locals[node].0, longer * units);
        fits.insert(
            lender,
            Fit {
                joint,
                turn: turn.normalize(),
                carries: carries.then_some(places),
            },
        );
    }
    if differ.is_empty() {
        Ok(fits)
    } else {
        differ.truncate(NAMED);
        Err(differ)
    }
}
